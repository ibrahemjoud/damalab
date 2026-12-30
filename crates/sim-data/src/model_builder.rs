//! Automatic element-driven model assembly from per-source thermodynamic
//! catalogs.
//!
//! The builder never silently invents data: selected elements without catalog
//! records return an explicit error, and omitted/unsupported records are
//! reported. The generated model slice is recorded with a
//! [`crate::schema::ModelSelectionRecord`].

use std::collections::{BTreeMap, BTreeSet};

use crate::catalog::{CatalogKind, CatalogReaction, CatalogSpecies, ThermoCatalog};
use crate::equilibrium::{
    PHREEQC_GAS_STANDARD_STATE_NOTE, phreeqc_gas_log_k_to_bar, prepare_equilibrium_pack,
};
use crate::formula::normalize_element_symbol;
use crate::schema::{
    AccuracyLabel, ActivityModelRecord, DataPack, EquilibriumGasRecord, EquilibriumLogKRecord,
    EquilibriumModel, EquilibriumPhaseRecord, EquilibriumValue, GasCondensedSpeciesRecord,
    GasEquilibriumModel, GasThermoIntervalRecord, Log10KModelRecord, ModelSelectionRecord, Origin,
    PackMetadata, Phase, PitzerModelRecord, PitzerParameterRecord, REFERENCE_PRESSURE_PA,
    REFERENCE_TEMPERATURE_K, ReactionRecord, ReferenceState, SUPPORTED_SCHEMA_VERSION, Source,
    SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty, WaterPropertyModelRecord,
};
use crate::validate::validate_pack;

/// Redox handling policy for automatic model assembly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedoxPolicy {
    /// Source-faithful equilibrium redox using the source O2/H2O electron
    /// reference; if electron elimination is impossible for a reaction, the
    /// builder falls back by omitting that redox pathway with an explicit note.
    SourceFaithfulWithFallback,
    /// Exclude all electron-transfer reactions entirely (frozen valence pools
    /// where no redox coupling exists).
    FrozenRedox,
}

/// Options for automatic model assembly.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelBuildOptions {
    /// Redox policy.
    pub redox_policy: RedoxPolicy,
    /// Include pure solid phases when their elements and dissolution species
    /// are available.
    pub include_solids: bool,
    /// Include gas components when available.
    pub include_gases: bool,
    /// Override the catalog default activity model (`davies` or `pitzer`).
    pub activity_model_override: Option<String>,
}

impl Default for ModelBuildOptions {
    fn default() -> Self {
        Self {
            redox_policy: RedoxPolicy::SourceFaithfulWithFallback,
            include_solids: true,
            include_gases: true,
            activity_model_override: None,
        }
    }
}

/// Result of automatic model assembly.
#[derive(Debug, Clone)]
pub struct BuiltModel {
    /// Validated solver-ready pack.
    pub pack: DataPack,
    /// Catalog id used.
    pub catalog_id: String,
    /// Selected element symbols (canonical).
    pub selected_elements: Vec<String>,
    /// Records omitted with reasons.
    pub omitted: Vec<String>,
    /// Model mode description.
    pub mode: String,
}

fn generated_assumption_source() -> Source {
    Source {
        id: "damalab-auto-model-assumptions".to_owned(),
        title: "DamaLab automatic model-builder assumptions".to_owned(),
        version: "1".to_owned(),
        licence: "GPL-3.0-or-later".to_owned(),
        accessed: "2026-12-29".to_owned(),
        origin: Origin::Generated,
        reference: "DamaLab automatic model builder: Davies ionic-strength warning threshold 0.5 mol/kg (project specification); IAPWS SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97 static dielectric constant for source-derived Debye-Huckel A(T) and Pitzer A_phi(T); universal Pitzer b = 1.2; Pitzer interaction parameters from the approved pitzer.dat catalog.".to_owned(),
        attribution: "DamaLab automatic model-builder assumption parameters.".to_owned(),
        upstream_version: None,
        dataset_id: None,
        url: None,
        notes: Some(
            "Assumption source for model-parameter values required by the activity-model equations; imported source data retain their own sources and licences.".to_owned(),
        ),
    }
}

const ESTIMATED_TEMP_MIN_K: f64 = 273.15;
/// Conservative upper cap below the 0.1 MPa liquid-water boiling point
/// (~372.7 K). DamaLab assumes 0.1 MPa and does not model pressure or
/// vapor-liquid phase equilibrium, so automatic aqueous models must stay in
/// the liquid regime below boiling.
const ESTIMATED_TEMP_MAX_K: f64 = 372.7;

fn widen_aqueous_log_k(
    log_k: &mut EquilibriumLogKRecord,
    reaction_enthalpy: Option<&EquilibriumValue>,
    reaction_label: &str,
    constant_without_enthalpy: &mut usize,
) {
    let range = TemperatureRange::Valid {
        min_k: ESTIMATED_TEMP_MIN_K,
        max_k: ESTIMATED_TEMP_MAX_K,
    };
    let existing_note = log_k.note.clone().unwrap_or_default();
    match &log_k.model {
        Log10KModelRecord::Constant { log10_k } => {
            if let Some(enthalpy) = reaction_enthalpy
                && {
                    let delta_h = enthalpy.unit.to_si(enthalpy.value);
                    delta_h.is_finite()
                }
            {
                let delta_h = enthalpy.unit.to_si(enthalpy.value);
                log_k.model = Log10KModelRecord::VanTHoff {
                    log10_k_298: *log10_k,
                    delta_h_j_per_mol: delta_h,
                };
                log_k.note = Some(format!(
                    "{existing_note} Temperature dependence estimated from source reaction enthalpy via constant-enthalpy van't Hoff over 273.15-372.7 K (source does not state per-record range; 298.15 K is the calibrated reference; capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented). Reaction `{reaction_label}`."
                ));
            } else {
                *constant_without_enthalpy += 1;
                log_k.note = Some(format!(
                    "{existing_note} No source reaction enthalpy for `{reaction_label}`; logK held constant as an estimated approximation outside 298.15 K."
                ));
            }
            log_k.temperature_range = range;
        }
        Log10KModelRecord::Analytical { .. } => {
            log_k.temperature_range = range;
            log_k.note = Some(format!(
                "{existing_note} PHREEQC analytical expression evaluated over 273.15-372.7 K as an estimated extrapolation (source does not state per-record range; 298.15 K is calibrated reference; capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented). Reaction `{reaction_label}`."
            ));
        }
        Log10KModelRecord::VanTHoff { .. } => {
            log_k.temperature_range = range;
            log_k.note = Some(format!(
                "{existing_note} Constant-enthalpy van't Hoff model evaluated over 273.15-372.7 K as estimated extrapolation for `{reaction_label}` (capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented)."
            ));
        }
        Log10KModelRecord::NasaPolynomial { .. } => {}
    }
}

fn dimensionless_value(value: f64, source: &str, note: &str) -> EquilibriumValue {
    EquilibriumValue {
        value,
        unit: crate::units::Unit::Dimensionless,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: REFERENCE_TEMPERATURE_K,
            max_k: REFERENCE_TEMPERATURE_K,
        },
        source: source.to_owned(),
        accuracy: AccuracyLabel::Estimated,
        note: Some(note.to_owned()),
    }
}

fn normalize_elements(elements: &[String]) -> Result<Vec<String>, String> {
    let mut result = BTreeSet::new();
    for raw in elements {
        let symbol = normalize_element_symbol(raw)
            .ok_or_else(|| format!("unknown element symbol `{raw}`"))?;
        result.insert(symbol.to_owned());
    }
    if result.is_empty() {
        return Err("select at least one element".to_owned());
    }
    Ok(result.into_iter().collect())
}

fn to_analytic_six(model: &Log10KModelRecord) -> Result<Vec<f64>, String> {
    match model {
        Log10KModelRecord::Constant { log10_k } => Ok(vec![*log10_k, 0.0, 0.0, 0.0, 0.0, 0.0]),
        Log10KModelRecord::VanTHoff {
            log10_k_298,
            delta_h_j_per_mol,
        } => {
            let factor = delta_h_j_per_mol
                / (sim_core::equilibrium::GAS_CONSTANT_J_PER_MOL_K * std::f64::consts::LN_10);
            Ok(vec![
                log10_k_298 + factor / REFERENCE_TEMPERATURE_K,
                0.0,
                -factor,
                0.0,
                0.0,
                0.0,
            ])
        }
        Log10KModelRecord::Analytical { coefficients } => {
            let mut values = coefficients.clone();
            values.resize(6, 0.0);
            while values.len() > 1 && values.last().is_some_and(|value| *value == 0.0) {
                values.pop();
            }
            Ok(values)
        }
        Log10KModelRecord::NasaPolynomial { .. } => Err(
            "cannot combine NASA polynomial logK model with PHREEQC aqueous electron elimination"
                .to_owned(),
        ),
    }
}

fn combine_log_k_models(
    first: &Log10KModelRecord,
    reference: &Log10KModelRecord,
    factor: f64,
) -> Result<Log10KModelRecord, String> {
    let mut left = to_analytic_six(first)?;
    let right = to_analytic_six(reference)?;
    left.resize(6, 0.0);
    for (index, value) in right.iter().enumerate() {
        left[index] -= factor * value;
    }
    while left.len() > 1 && left.last().is_some_and(|value| *value == 0.0) {
        left.pop();
    }
    Ok(Log10KModelRecord::Analytical { coefficients: left })
}

fn positive_negative_terms(
    terms: &[(String, f64)],
) -> (Vec<StoichiometricTerm>, Vec<StoichiometricTerm>) {
    let mut lhs = Vec::new();
    let mut rhs = Vec::new();
    for (species, coefficient) in terms {
        if *coefficient < -1.0e-12 {
            lhs.push(StoichiometricTerm {
                species: species.clone(),
                coefficient: -coefficient,
            });
        } else if *coefficient > 1.0e-12 {
            rhs.push(StoichiometricTerm {
                species: species.clone(),
                coefficient: *coefficient,
            });
        }
    }
    (lhs, rhs)
}

fn combine_terms(terms: &[crate::catalog::CatalogTerm]) -> Vec<(String, f64)> {
    terms
        .iter()
        .map(|term| (term.species.clone(), term.coefficient))
        .collect()
}

fn add_linear_terms(target: &mut BTreeMap<String, f64>, terms: &[(String, f64)], factor: f64) {
    for (species, coefficient) in terms {
        if species == "e-" {
            continue;
        }
        *target.entry(species.clone()).or_insert(0.0) += factor * coefficient;
    }
}

fn selected_species_for_aqueous<'a>(
    catalog: &'a ThermoCatalog,
    selected: &BTreeSet<String>,
) -> Vec<&'a CatalogSpecies> {
    catalog
        .species
        .iter()
        .filter(|species| {
            !species.is_electron
                && !species.composition.is_empty()
                && species
                    .composition
                    .keys()
                    .all(|element| selected.contains(element))
        })
        .collect()
}

fn build_aqueous_model(
    catalog: &ThermoCatalog,
    requested_elements: &[String],
    options: &ModelBuildOptions,
) -> Result<BuiltModel, String> {
    let mut selected = BTreeSet::new();
    for symbol in requested_elements {
        selected.insert(symbol.clone());
    }
    selected.insert("H".to_owned());
    selected.insert("O".to_owned());
    let mut omitted = Vec::new();
    // Validate requested elements are represented in the catalog.
    let catalog_elements: BTreeSet<String> = catalog.elements.iter().cloned().collect();
    let missing: Vec<&str> = requested_elements
        .iter()
        .filter(|element| !catalog_elements.contains(*element))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "catalog `{}` has no approved thermodynamic species for element(s): {}. Available elements: {}",
            catalog.catalog.id,
            missing.join(", "),
            catalog.elements.join(", ")
        ));
    }
    let selected_species: Vec<&CatalogSpecies> = selected_species_for_aqueous(catalog, &selected)
        .into_iter()
        .filter(|species| {
            if species.id == "H2" {
                omitted.push(
                    "species `H2` (aqueous electron-gauge trace species) omitted from default aqueous slice"
                        .to_owned(),
                );
                false
            } else {
                true
            }
        })
        .collect();
    if selected_species.is_empty() {
        return Err("no species match the selected elements".to_owned());
    }
    let selected_ids: BTreeSet<String> = selected_species
        .iter()
        .map(|species| species.id.clone())
        .collect();
    if !selected_ids.contains("H2O") {
        return Err("PHREEQC catalog has no H2O solvent species".to_owned());
    }
    if !selected_ids.contains("H+") {
        return Err("PHREEQC catalog has no H+ species".to_owned());
    }
    let mut basis: Vec<String> = vec!["H2O".to_owned(), "H+".to_owned()];
    for element in &selected {
        if let Some(master) = catalog.primary_master_species.get(element) {
            if selected_ids.contains(master) && !basis.contains(master) {
                basis.push(master.clone());
            }
        } else if element != "H" && element != "O" {
            return Err(format!(
                "catalog has no primary master species for selected element `{element}`"
            ));
        }
    }
    let has_o2 = selected_ids.contains("O2");

    // Collect reactions whose non-electron participants are all selected.
    let mut raw_reactions: Vec<&CatalogReaction> = Vec::new();
    for reaction in &catalog.reactions {
        let all_selected = reaction
            .terms
            .iter()
            .all(|term| term.species == "e-" || selected_ids.contains(&term.species));
        if all_selected {
            raw_reactions.push(reaction);
        }
    }
    // Locate the O2/H2O electron reference reaction.
    let mut electron_reference: Option<&CatalogReaction> = None;
    let mut has_electron_reactions = false;
    for reaction in &raw_reactions {
        let electron_coeff: f64 = reaction
            .terms
            .iter()
            .filter(|term| term.species == "e-")
            .map(|term| term.coefficient)
            .sum();
        if electron_coeff.abs() > 1.0e-12 {
            has_electron_reactions = true;
            let allowed: BTreeSet<&str> = reaction
                .terms
                .iter()
                .map(|term| term.species.as_str())
                .collect();
            if allowed
                .iter()
                .all(|id| matches!(*id, "H2O" | "H+" | "O2" | "e-"))
                && allowed.contains("O2")
                && allowed.contains("H2O")
            {
                electron_reference = Some(reaction);
                break;
            }
        }
    }
    if has_electron_reactions
        && electron_reference.is_none()
        && options.redox_policy == RedoxPolicy::SourceFaithfulWithFallback
    {
        omitted.push(
            "No O2/H2O electron reference reaction was available; falling back to frozen-redox filtering.".to_owned(),
        );
    }
    // Frozen-redox filtering (explicit or fallback) omits the isolated O2
    // basis species: without an O2/H2O redox relation it could create/consume
    // O2 without representing an electron sink.
    let frozen_redox_filtering = options.redox_policy == RedoxPolicy::FrozenRedox
        || (has_electron_reactions && electron_reference.is_none());
    if has_o2 && !frozen_redox_filtering && !basis.contains(&"O2".to_owned()) {
        basis.push("O2".to_owned());
    }

    type DerivedReaction = (
        String,
        Vec<(String, f64)>,
        EquilibriumLogKRecord,
        ReactionRecord,
    );
    let mut derived_reactions: Vec<DerivedReaction> = Vec::new();
    for reaction in &raw_reactions {
        if electron_reference.is_some_and(|reference| std::ptr::eq(reference, *reaction)) {
            // Reference reaction defines O2 basis relative to the electron
            // gauge and is not included as a formation reaction.
            continue;
        }
        let electron_coeff: f64 = reaction
            .terms
            .iter()
            .filter(|term| term.species == "e-")
            .map(|term| term.coefficient)
            .sum();
        let mut terms = combine_terms(&reaction.terms);
        let mut model = reaction.log_k.model.clone();
        if electron_coeff.abs() > 1.0e-12 {
            if options.redox_policy == RedoxPolicy::FrozenRedox {
                omitted.push(format!(
                    "reaction `{}` omitted by frozen-redox policy",
                    reaction.id
                ));
                continue;
            }
            let Some(reference) = electron_reference else {
                omitted.push(format!(
                    "electron reaction `{}` omitted: no O2/H2O reference available",
                    reaction.id
                ));
                continue;
            };
            let reference_electron_coeff: f64 = reference
                .terms
                .iter()
                .filter(|term| term.species == "e-")
                .map(|term| term.coefficient)
                .sum();
            if reference_electron_coeff.abs() < 1.0e-12 {
                omitted.push(format!(
                    "electron reaction `{}` omitted: reference reaction has no electron term",
                    reaction.id
                ));
                continue;
            }
            let factor = electron_coeff / reference_electron_coeff;
            let mut adjusted: BTreeMap<String, f64> = BTreeMap::new();
            add_linear_terms(&mut adjusted, &terms, 1.0);
            let reference_terms = combine_terms(&reference.terms);
            add_linear_terms(&mut adjusted, &reference_terms, -factor);
            terms = adjusted
                .into_iter()
                .filter(|(_, coefficient)| coefficient.abs() > 1.0e-12)
                .collect();
            model =
                combine_log_k_models(&model, &reference.log_k.model, factor).map_err(|error| {
                    format!(
                        "cannot eliminate electron from reaction `{}`: {error}",
                        reaction.id
                    )
                })?;
        }
        // Remove species that are now absent as participants.
        terms.retain(|(species, _)| selected_ids.contains(species));
        let (lhs, rhs) = positive_negative_terms(&terms);
        if lhs.is_empty() || rhs.is_empty() {
            // Identity/empty reaction from electron combination; skip.
            continue;
        }
        let mut log_k = reaction.log_k.clone();
        log_k.reaction = reaction.id.clone();
        log_k.model = model;
        if electron_coeff.abs() > 1.0e-12 {
            log_k.note = Some(format!(
                "Derived from source reaction `{}` by eliminating electron with O2/H2O reference `{}` (factor {factor:.6}); only 298.15 K validated.",
                reaction.id,
                reference_id_label(electron_reference, catalog),
                factor = electron_coeff
                    / electron_reference
                        .and_then(|reference| {
                            reference
                                .terms
                                .iter()
                                .filter(|term| term.species == "e-")
                                .map(|term| term.coefficient)
                                .sum::<f64>()
                                .into()
                        })
                        .unwrap_or(1.0)
            ));
            log_k.reaction_enthalpy = None;
        }
        let reaction_record = ReactionRecord {
            id: reaction.id.clone(),
            name: reaction.name.clone(),
            lhs,
            rhs,
            source: reaction.source.clone(),
            properties: BTreeMap::new(),
            note: reaction.note.clone(),
            metadata: None,
        };
        derived_reactions.push((reaction.id.clone(), terms, log_k, reaction_record));
    }

    // Species closure: start from basis species and enable reactions whose
    // reactant terms are all already active, adding their product species.
    // This keeps secondary species that depended on disabled electron
    // reactions (for example frozen-redox Fe(III) species) out of the model.
    let mut active_ids: BTreeSet<String> = basis.iter().cloned().collect();
    let mut enabled_reactions = vec![false; derived_reactions.len()];
    loop {
        let mut changed = false;
        for (index, (_, terms, _, _)) in derived_reactions.iter().enumerate() {
            if enabled_reactions[index] {
                continue;
            }
            let reactants: Vec<&String> = terms
                .iter()
                .filter(|(_, coefficient)| *coefficient < -1.0e-12)
                .map(|(species, _)| species)
                .collect();
            if reactants.is_empty() {
                continue;
            }
            if reactants
                .iter()
                .all(|species| active_ids.contains(*species))
            {
                enabled_reactions[index] = true;
                for (species, coefficient) in terms {
                    if *coefficient > 1.0e-12 && selected_ids.contains(species) {
                        active_ids.insert(species.clone());
                    }
                }
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Omit selected species not reachable from any kept reaction (excluding basis).
    for species in &selected_species {
        if !active_ids.contains(&species.id) {
            omitted.push(format!(
                "species `{}` omitted: not reachable from selected basis species after reaction filtering",
                species.id
            ));
        }
    }
    let active_species: Vec<&CatalogSpecies> = selected_species
        .iter()
        .copied()
        .filter(|species| active_ids.contains(&species.id))
        .collect();
    // Ensure all basis species are active.
    for basis_id in &basis {
        if !active_species.iter().any(|species| &species.id == basis_id) {
            return Err(format!(
                "basis species `{basis_id}` is not available in selected species"
            ));
        }
    }
    // Keep reactions whose participants remain active and whose logK is in derived.
    let default_activity = catalog
        .default_activity_model
        .clone()
        .unwrap_or_else(|| "davies".to_owned());
    let activity_choice = options
        .activity_model_override
        .clone()
        .unwrap_or(default_activity);
    let active_pitzer_parameters: Vec<PitzerParameterRecord> = catalog
        .pitzer_parameters
        .iter()
        .filter(|parameter| {
            parameter
                .components
                .iter()
                .all(|component| active_ids.contains(component))
        })
        .cloned()
        .collect();
    let pitzer_all_temperature_dependent = !active_pitzer_parameters.is_empty()
        && active_pitzer_parameters
            .iter()
            .all(|parameter| parameter.values.len() >= 2);
    let allow_estimated_temperature = activity_choice == "davies"
        || (activity_choice == "pitzer" && pitzer_all_temperature_dependent);
    let mut constant_without_enthalpy = 0usize;
    let mut final_reactions: Vec<(EquilibriumLogKRecord, ReactionRecord)> = Vec::new();
    for (index, (_, terms, log_k, record)) in derived_reactions.into_iter().enumerate() {
        if enabled_reactions[index]
            && terms
                .iter()
                .all(|(species, _)| active_ids.contains(species))
        {
            let mut log_k = log_k;
            if allow_estimated_temperature {
                let reaction_enthalpy = log_k.reaction_enthalpy.clone();
                widen_aqueous_log_k(
                    &mut log_k,
                    reaction_enthalpy.as_ref(),
                    &record.id,
                    &mut constant_without_enthalpy,
                );
            }
            final_reactions.push((log_k, record));
        }
    }

    // Activity model.
    let assumption_source = generated_assumption_source();
    let activity_model = match activity_choice.as_str() {
        "davies" => ActivityModelRecord::Davies {
            water_properties: WaterPropertyModelRecord::Iapws,
            temperature_range: TemperatureRange::Valid {
                min_k: ESTIMATED_TEMP_MIN_K,
                max_k: ESTIMATED_TEMP_MAX_K,
            },
            accuracy: AccuracyLabel::Calculated,
            ionic_strength_warning_threshold: EquilibriumValue {
                value: 0.5,
                unit: crate::units::Unit::MolPerKilogram,
                uncertainty: Uncertainty::NotStated,
                temperature_range: TemperatureRange::NotApplicable {
                    reason: "Ionic-strength warning threshold is a model-usage threshold independent of temperature.".to_owned(),
                },
                source: assumption_source.id.clone(),
                accuracy: AccuracyLabel::Estimated,
                note: Some("Warn above 0.5 mol/kg ionic strength.".to_owned()),
            },
            note: Some("Davies approximate activity model with source-derived A(T) from IAPWS SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97 static dielectric constant; declared range 273.15-372.7 K, capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented; 298.15 K is the reference point.".to_owned()),
        },
        "pitzer" => {
            let mut pitzer_accuracy = AccuracyLabel::Calculated;
            pitzer_accuracy = pitzer_accuracy.weakest(AccuracyLabel::Estimated);
            for parameter in &active_pitzer_parameters {
                pitzer_accuracy = pitzer_accuracy.weakest(parameter.accuracy);
            }
            let pitzer_range = if pitzer_all_temperature_dependent {
                TemperatureRange::Valid {
                    min_k: ESTIMATED_TEMP_MIN_K,
                    max_k: ESTIMATED_TEMP_MAX_K,
                }
            } else {
                TemperatureRange::Valid {
                    min_k: REFERENCE_TEMPERATURE_K,
                    max_k: REFERENCE_TEMPERATURE_K,
                }
            };
            let note = if pitzer_all_temperature_dependent {
                "Pitzer model with IAPWS-derived A_phi(T), universal b = 1.2, and multi-coefficient source Pitzer parameter records using the approved PHREEQC temperature form over the declared 273.15-372.7 K range (capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented); Etheta unsymmetric-mixing correction is not implemented."
            } else {
                "Pitzer model with IAPWS-derived A_phi(T) and source Pitzer parameters; one or more active single-value parameter records are valid at 298.15 K only, so the model is restricted to 298.15 K. Etheta unsymmetric-mixing correction is not implemented."
            };
            ActivityModelRecord::Pitzer {
                model: PitzerModelRecord {
                    water_properties: WaterPropertyModelRecord::Iapws,
                    temperature_range: pitzer_range,
                    accuracy: pitzer_accuracy,
                    b: dimensionless_value(
                        1.2,
                        &assumption_source.id,
                        "Universal Pitzer b = 1.2 kg^1/2 mol^-1/2 parameter used by the Pitzer equations (Pitzer 1973/1991).",
                    ),
                    ionic_strength_warning_threshold: None,
                    parameters: active_pitzer_parameters,
                    note: Some(note.to_owned()),
                },
            }
        }
        other => {
            return Err(format!(
                "unsupported activity model `{other}`; supported values are `davies` and `pitzer`"
            ));
        }
    };

    // Convert species records.
    let mut pack_species = Vec::new();
    for species in &active_species {
        pack_species.push(SpeciesRecord {
            id: species.id.clone(),
            name: species.name.clone(),
            formula: species.formula.clone(),
            charge: species.charge,
            phase: Phase::Aqueous,
            properties: BTreeMap::new(),
            note: species.note.clone(),
            structure: None,
        });
    }

    // Phases and gases from catalog.
    let mut pack_phases = Vec::new();
    let mut pack_gases = Vec::new();
    for phase in &catalog.phases {
        if phase.phase == Phase::Gas && !options.include_gases {
            continue;
        }
        if phase.phase != Phase::Gas && !options.include_solids {
            continue;
        }
        if !phase
            .composition
            .keys()
            .all(|element| selected.contains(element))
        {
            continue;
        }
        let terms: Vec<(String, f64)> = phase
            .terms
            .iter()
            .map(|term| (term.species.clone(), term.coefficient))
            .collect();
        if !terms
            .iter()
            .all(|(species, _)| active_ids.contains(species))
        {
            continue;
        }
        if phase.formula == "H2O" && phase.phase == Phase::Gas {
            omitted.push(format!(
                "gas phase `{}` omitted: water vapour is not included in the fixed-volume ideal-gas model",
                phase.name
            ));
            continue;
        }
        if terms.is_empty() {
            omitted.push(format!(
                "phase `{}` omitted: empty dissolution reaction",
                phase.name
            ));
            continue;
        }
        let (lhs, rhs) = positive_negative_terms(&terms);
        if rhs.is_empty() {
            omitted.push(format!(
                "phase `{}` omitted: dissolution reaction has no positive aqueous product terms",
                phase.name
            ));
            continue;
        }
        let mut log_k = phase.log_k.clone();
        log_k.reaction = phase.id.clone();
        if allow_estimated_temperature {
            widen_aqueous_log_k(
                &mut log_k,
                phase.reaction_enthalpy.as_ref(),
                &phase.id,
                &mut constant_without_enthalpy,
            );
        }
        if phase.phase == Phase::Gas {
            let gas_id = format!(
                "{}_gas",
                phase.formula.to_ascii_lowercase().replace(['(', ')'], "")
            );
            let gas_model = phreeqc_gas_log_k_to_bar(&log_k.model)?;
            let gas_note = format!(
                "{} {}",
                log_k.note.as_deref().unwrap_or(""),
                PHREEQC_GAS_STANDARD_STATE_NOTE
            )
            .trim()
            .to_owned();
            pack_gases.push(EquilibriumGasRecord {
                id: gas_id,
                name: phase.name.clone(),
                formula: phase.formula.clone(),
                lhs,
                rhs,
                model: gas_model,
                uncertainty: log_k.uncertainty,
                temperature_range: log_k.temperature_range,
                source: log_k.source,
                accuracy: log_k.accuracy,
                source_line: log_k.source_line,
                note: Some(gas_note),
                reaction_enthalpy: phase.reaction_enthalpy.clone(),
            });
        } else {
            pack_phases.push(EquilibriumPhaseRecord {
                id: phase.id.clone(),
                name: phase.name.clone(),
                formula: phase.formula.clone(),
                lhs,
                rhs,
                model: log_k.model,
                uncertainty: log_k.uncertainty,
                temperature_range: log_k.temperature_range,
                source: log_k.source,
                accuracy: log_k.accuracy,
                source_line: log_k.source_line,
                note: log_k.note,
                reaction_enthalpy: phase.reaction_enthalpy.clone(),
            });
        }
    }

    let mut sources = catalog.sources.clone();
    if !sources
        .iter()
        .any(|source| source.id == assumption_source.id)
    {
        sources.push(assumption_source.clone());
    }
    let mut pack_reactions = Vec::new();
    let mut log_k_models = Vec::new();
    for (log_k, record) in &final_reactions {
        pack_reactions.push(record.clone());
        log_k_models.push(log_k.clone());
    }
    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: format!("damalab-auto-{}-{}", catalog.catalog.id, short_selection_hash(&selected, options)),
            name: format!(
                "DamaLab auto model from {} ({})",
                catalog.catalog.id,
                selected.iter().cloned().collect::<Vec<_>>().join(" ")
            ),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(format!(
                "Automatically assembled from catalog `{}` ({}) for selected elements [{}]; no hand-curated species list. Imported sources retain their own licences.",
                catalog.catalog.id,
                catalog.catalog.name,
                requested_elements.join(", ")
            )),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources,
        elements: Vec::new(),
        species: pack_species,
        reactions: pack_reactions,
        source_models: Vec::new(),
        transformations: catalog.transformations.clone(),
        equilibrium: Some(EquilibriumModel {
            id: format!("auto-model-{}", short_selection_hash(&selected, options)),
            name: format!(
                "Automatic aqueous model for {} elements ({})",
                selected.len(),
                if activity_choice == "pitzer" { "Pitzer" } else { "Davies" }
            ),
            solvent_species: "H2O".to_owned(),
            solvent_molar_mass: EquilibriumValue {
                value: 0.018_015_28,
                unit: crate::units::Unit::KilogramPerMole,
                uncertainty: Uncertainty::NotStated,
                temperature_range: TemperatureRange::Valid {
                    min_k: REFERENCE_TEMPERATURE_K,
                    max_k: REFERENCE_TEMPERATURE_K,
                },
                source: catalog
                    .sources
                    .iter()
                    .find(|source| source.origin == Origin::Imported)
                    .map(|source| source.id.clone())
                    .unwrap_or_else(|| assumption_source.id.clone()),
                accuracy: AccuracyLabel::Estimated,
                note: Some("Water molar mass used for molality/water-activity conversion (0.01801528 kg/mol).".to_owned()),
            },
            basis_species: basis.clone(),
            activity_model,
            water_activity_model: crate::schema::WaterActivityModelRecord::IdealMoleFraction,
            log_k_models,
            phases: pack_phases,
            gases: pack_gases,
            redox_couples: Vec::new(),
            solvent_heat_capacity: None,
            species_components: BTreeMap::new(),
            standard_state_note: format!("Aqueous solute standard state: hypothetical ideal 1 mol/kg at 1 bar; water activity: ideal mole-fraction x_w; pure solid phases unit activity; ideal gas f = p/(1 bar) in a fixed-volume headspace; pH = -log10(a_H+); {}.", if allow_estimated_temperature { "298.15 K is the validated reference; 273.15-372.7 K is allowed within the declared model ranges (capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented) using source logK expressions/van't Hoff where available and IAPWS-derived water-property activity parameters; missing-enthalpy logK held constant is an estimated approximation" } else { "temperature restricted to 298.15 K (single-value Pitzer parameters are valid at 298.15 K only)" }),
            note: Some(format!(
                "Auto-generated from catalog {}; omitted {} records. Source-faithful thermodynamic equilibrium; kinetics/timing remain Unknown.{}{}",
                catalog.catalog.id,
                omitted.len(),
                if options.redox_policy == RedoxPolicy::FrozenRedox { " Redox reactions excluded by policy; input oxidation states are preserved and inputs requiring an unrepresented oxidation state are refused." } else if omitted.iter().any(|item| item.contains("falling back to frozen-redox")) { " Electron reference unavailable; fell back to frozen-redox filtering." } else { " Source-faithful redox via O2/H2O electron elimination; kinetics not implied." },
                if allow_estimated_temperature {
                    format!(
                        " Temperature: 298.15 K validated reference; 273.15-372.7 K allowed within declared model ranges (capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented). Activity model: {} with IAPWS water properties. LogK: source analytical/van't Hoff expressions used where available, with {constant_without_enthalpy} reaction(s) lacking source enthalpy held constant in T as an estimated approximation.",
                        if activity_choice == "pitzer" { "Pitzer (all active interaction parameters have multi-coefficient source expressions; Etheta not implemented)" } else { "Davies (source-derived A(T))" }
                    )
                } else {
                    format!(
                        " Temperature restricted to 298.15 K because {}.",
                        if activity_choice == "pitzer" { "one or more active Pitzer parameter records are single-value (298.15 K only)" } else { "the activity model declares 298.15 K only" }
                    )
                }
            )),
        }),
        kinetics: None,
        gas_equilibrium: None,
        model_selection: Some(ModelSelectionRecord {
            catalog_id: catalog.catalog.id.clone(),
            catalog_version: catalog.catalog.version.clone(),
            selected_elements: requested_elements.to_vec(),
            mode: "aqueous".to_owned(),
            redox_policy: format!("{:?}", options.redox_policy),
            activity_model: activity_choice,
            omitted_records: omitted.len(),
            note: Some(format!(
                "{}{}",
                if omitted.is_empty() {
                    "No records omitted.".to_owned()
                } else {
                    format!("Omitted records: {}", omitted.join("; "))
                },
                if allow_estimated_temperature {
                    " Heating allowed only within the declared 273.15-372.7 K model range (capped below the 0.1 MPa boiling point because no pressure/vapor-liquid phase model is implemented); 298.15 K is the validated reference."
                } else {
                    " Heating restricted to the declared 298.15 K model range (single-value Pitzer parameters)."
                }
            )),
        }),
    };
    let report = validate_pack(&pack);
    if !report.is_ok() {
        return Err(format!(
            "automatically assembled model failed validation:\n{report}"
        ));
    }
    if let Err(error) = prepare_equilibrium_pack(&pack) {
        return Err(format!(
            "automatically assembled model failed solver preparation: {error}"
        ));
    }
    Ok(BuiltModel {
        pack,
        catalog_id: catalog.catalog.id.clone(),
        selected_elements: requested_elements.to_vec(),
        omitted,
        mode: "aqueous".to_owned(),
    })
}

fn reference_id_label<'a>(
    reference: Option<&'a CatalogReaction>,
    catalog: &'a ThermoCatalog,
) -> String {
    if let Some(reference) = reference {
        reference.id.clone()
    } else {
        format!("none (catalog {})", catalog.catalog.id)
    }
}

fn short_selection_hash(elements: &BTreeSet<String>, options: &ModelBuildOptions) -> String {
    let mut text = String::new();
    for element in elements {
        text.push_str(element);
        text.push(',');
    }
    text.push_str(match options.redox_policy {
        RedoxPolicy::SourceFaithfulWithFallback => "sf",
        RedoxPolicy::FrozenRedox => "fr",
    });
    text.push_str(options.activity_model_override.as_deref().unwrap_or("auto"));
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Build a solver-ready gas/condensed model from a NASA CEA catalog.
fn build_gas_model(
    catalog: &ThermoCatalog,
    requested_elements: &[String],
    _options: &ModelBuildOptions,
) -> Result<BuiltModel, String> {
    let catalog_elements: BTreeSet<String> = catalog.elements.iter().cloned().collect();
    let missing: Vec<&str> = requested_elements
        .iter()
        .filter(|element| !catalog_elements.contains(*element))
        .map(String::as_str)
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "catalog `{}` has no approved NASA CEA species for element(s): {}. Available elements: {}",
            catalog.catalog.id,
            missing.join(", "),
            catalog.elements.join(", ")
        ));
    }
    let selected: BTreeSet<String> = requested_elements.iter().cloned().collect();
    let mut omitted = Vec::new();
    let mut model_species = Vec::new();
    let mut active_ids = BTreeSet::new();
    for species in &catalog.species {
        let composition_selected = if species.composition.is_empty() {
            species.is_electron
        } else {
            species
                .composition
                .keys()
                .all(|element| selected.contains(element))
        };
        if !composition_selected {
            continue;
        }
        if species.charge != 0 {
            omitted.push(format!(
                "species `{}` (charge {}) omitted: charged gas species are not enabled in the neutral ideal-gas solver slice",
                species.id, species.charge
            ));
            continue;
        }
        if species.nasa_intervals.is_empty() {
            omitted.push(format!(
                "species `{}` omitted: no NASA Gibbs polynomial intervals",
                species.id
            ));
            continue;
        }
        active_ids.insert(species.id.clone());
        model_species.push(GasCondensedSpeciesRecord {
            id: species.id.clone(),
            name: species.name.clone(),
            formula: species.formula.clone(),
            charge: species.charge,
            phase: species.phase,
            composition: species.composition.clone(),
            intervals: species
                .nasa_intervals
                .iter()
                .map(|interval| GasThermoIntervalRecord {
                    temperature_low_k: interval.temperature_low_k,
                    temperature_high_k: interval.temperature_high_k,
                    coefficients: interval.coefficients.clone(),
                })
                .collect(),
            source: species.source.clone(),
            source_line: species.source_line,
            accuracy: species.accuracy,
            note: species.note.clone(),
        });
    }
    if model_species.is_empty() {
        return Err("no NASA CEA species match the selected elements".to_owned());
    }
    for element in requested_elements {
        if !model_species
            .iter()
            .any(|species| species.composition.get(element).copied().unwrap_or(0) > 0)
        {
            return Err(format!(
                "selected element `{element}` has no usable species in catalog `{}`",
                catalog.catalog.id
            ));
        }
    }
    let mut sources = catalog.sources.clone();
    let assumption_source = generated_assumption_source();
    if !sources
        .iter()
        .any(|source| source.id == assumption_source.id)
    {
        sources.push(assumption_source);
    }
    let id_hash = short_selection_hash(&selected, &ModelBuildOptions::default());
    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: format!("damalab-auto-gas-{}-{id_hash}", catalog.catalog.id),
            name: format!(
                "DamaLab auto gas/condensed model from {} ({})",
                catalog.catalog.id,
                requested_elements.join(" ")
            ),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(format!(
                "Automatically assembled NASA CEA ideal-gas/pure-condensed model from catalog `{}` for selected elements [{}]. No hand-curated species list; raw NASA source retains its Apache-2.0 licence and NOTICE.",
                catalog.catalog.id,
                requested_elements.join(", ")
            )),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources,
        elements: Vec::new(),
        species: Vec::new(),
        reactions: Vec::new(),
        source_models: Vec::new(),
        transformations: catalog.transformations.clone(),
        equilibrium: None,
        kinetics: None,
        gas_equilibrium: Some(GasEquilibriumModel {
            id: format!("auto-gas-{id_hash}"),
            name: format!(
                "Automatic ideal-gas/condensed model for {} element(s) (NASA CEA)",
                requested_elements.len()
            ),
            species: model_species,
            standard_state_note: "Ideal gas mixture with standard-state pressure 1 bar; pure condensed phases have unit activity; NASA-9 Gibbs polynomials are evaluated within each species' stated temperature intervals; charge neutrality enforced when charged gas species are present.".to_owned(),
            note: Some(format!(
                "Auto-generated from catalog {} ({} species); omitted {}. Kinetics/timing remain Unknown and transport data are not used.",
                catalog.catalog.id,
                active_ids.len(),
                omitted.len()
            )),
        }),
        model_selection: Some(ModelSelectionRecord {
            catalog_id: catalog.catalog.id.clone(),
            catalog_version: catalog.catalog.version.clone(),
            selected_elements: requested_elements.to_vec(),
            mode: "gas_condensed".to_owned(),
            redox_policy: "not_applicable".to_owned(),
            activity_model: "ideal_gas_pure_condensed".to_owned(),
            omitted_records: omitted.len(),
            note: Some(if omitted.is_empty() {
                "No records omitted.".to_owned()
            } else {
                format!("Omitted records: {}", omitted.join("; "))
            }),
        }),
    };
    let report = validate_pack(&pack);
    if !report.is_ok() {
        return Err(format!(
            "automatically assembled gas model failed validation:\n{report}"
        ));
    }
    Ok(BuiltModel {
        pack,
        catalog_id: catalog.catalog.id.clone(),
        selected_elements: requested_elements.to_vec(),
        omitted,
        mode: "gas_condensed".to_owned(),
    })
}

/// Automatically assemble a solver-ready model from a catalog and selected
/// elements.
pub fn build_model_from_catalog(
    catalog: &ThermoCatalog,
    requested_elements: &[String],
    options: &ModelBuildOptions,
) -> Result<BuiltModel, String> {
    let elements = normalize_elements(requested_elements)?;
    match catalog.catalog.kind {
        CatalogKind::AqueousPhreeqc => build_aqueous_model(catalog, &elements, options),
        CatalogKind::GasCondensedNasa => build_gas_model(catalog, &elements, options),
        CatalogKind::OrganicAqueousChnosz => Err(format!(
            "CHNOSZ catalog `{}` is a molecule-lookup catalog and does not define a standalone solvent equilibrium model",
            catalog.catalog.id
        )),
    }
}
