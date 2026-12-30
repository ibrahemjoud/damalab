//! Solver-ready aqueous equilibrium model preparation and curation.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::AccuracyLabel as CoreAccuracyLabel;
use sim_core::equilibrium::{
    ActivityModel, AqueousModel, AqueousSpecies, DaviesActivity, EquilibriumInput,
    GAS_CONSTANT_J_PER_MOL_K, GasSpecies, Log10KModel, ReactionEquilibrium, SolidPhase,
};
use sim_core::oxidation::{OxidationStateAmount, add_oxidation_amount, element_oxidation_states};

use crate::chnosz::{ChnoszAqueousSpecies, parse_chnosz_organic_aq};
use crate::digest::sha256_hex;
use crate::formula::{Formula, element_symbol};
use crate::import::{FileRole, ImportRecord};
use crate::models::{
    PhreeqcMasterSection, PhreeqcOption, PhreeqcSpeciesSection, SourceModelRecord,
    TransformationRecord,
};
use crate::schema::{
    AccuracyLabel, ActivityModelRecord, DataPack, EquilibriumGasRecord, EquilibriumLogKRecord,
    EquilibriumModel, EquilibriumPhaseRecord, EquilibriumRedoxCoupleRecord, EquilibriumValue,
    Log10KModelRecord, Origin, PackMetadata, Phase, REFERENCE_PRESSURE_PA, REFERENCE_TEMPERATURE_K,
    ReactionRecord, RedoxCoupleStatus, ReferenceState, SUPPORTED_SCHEMA_VERSION, Source,
    SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty, WaterActivityModelRecord,
    WaterPropertyModelRecord,
};
use crate::units::Unit;
use crate::validate::{validate_import_record, validate_pack};

const THERMOCHEMICAL_CALORIE_J: f64 = 4.184;

/// Exact conversion factor: 1 atm = 1.01325 bar.
const ATM_TO_BAR: f64 = 1.01325;

/// PHREEQC gas log K values use the 1 atm gas standard state (PHREEQC
/// manual: gas activity is partial pressure in atm). DamaLab uses fugacity
/// `f = p / (1 bar)`. For `a = K_atm f_atm = K_bar f_bar` and
/// `f_bar = 1.01325 f_atm`, the conversion is
/// `log10 K_bar = log10 K_atm - log10(1.01325)`.
pub(crate) fn phreeqc_gas_log_k_to_bar(
    model: &Log10KModelRecord,
) -> Result<Log10KModelRecord, String> {
    let shift = -ATM_TO_BAR.log10();
    match model {
        Log10KModelRecord::Constant { log10_k } => Ok(Log10KModelRecord::Constant {
            log10_k: log10_k + shift,
        }),
        Log10KModelRecord::VanTHoff {
            log10_k_298,
            delta_h_j_per_mol,
        } => Ok(Log10KModelRecord::VanTHoff {
            log10_k_298: log10_k_298 + shift,
            delta_h_j_per_mol: *delta_h_j_per_mol,
        }),
        Log10KModelRecord::Analytical { coefficients } => {
            let mut converted = coefficients.clone();
            let constant = converted.first_mut().ok_or_else(|| {
                "PHREEQC analytical gas log K has no constant coefficient".to_owned()
            })?;
            *constant += shift;
            Ok(Log10KModelRecord::Analytical {
                coefficients: converted,
            })
        }
        Log10KModelRecord::NasaPolynomial { .. } => Err(
            "cannot apply PHREEQC atm-to-bar gas conversion to a NASA polynomial log K".to_owned(),
        ),
    }
}

/// Documentation string for PHREEQC gas log K standard-state conversion.
pub(crate) const PHREEQC_GAS_STANDARD_STATE_NOTE: &str = "PHREEQC gas log K uses the 1 atm gas standard state (gas activity = partial pressure in atm); converted to DamaLab's 1 bar standard state by log10 K_bar = log10 K_atm - log10(1.01325); NASA CEA gas data use the 1 bar standard state directly.";

/// Summary of one data source shown in equilibrium reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquilibriumSourceSummary {
    /// Source identifier.
    pub id: String,
    /// Source title.
    pub title: String,
    /// Source version.
    pub version: String,
    /// Source licence.
    pub licence: String,
    /// Required attribution text.
    pub attribution: String,
}

/// Validated solver-ready equilibrium model with pack metadata.
pub struct PreparedEquilibrium {
    /// Core aqueous model.
    pub model: AqueousModel,
    /// Activity model implementation.
    pub activity: Box<dyn ActivityModel>,
    /// Pack identifier.
    pub pack_id: String,
    /// Pack name.
    pub pack_name: String,
    /// Pack version.
    pub pack_version: String,
    /// Pack licence.
    pub pack_licence: String,
    /// Equilibrium model identifier.
    pub equilibrium_id: String,
    /// Source summaries.
    pub sources: Vec<EquilibriumSourceSummary>,
}

impl std::fmt::Debug for PreparedEquilibrium {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreparedEquilibrium")
            .field("model", &self.model)
            .field("activity", &self.activity.name())
            .field("pack_id", &self.pack_id)
            .field("equilibrium_id", &self.equilibrium_id)
            .finish_non_exhaustive()
    }
}

/// Convert neutral reagent additions (formula and moles) into a solver input.
///
/// Formulas must parse with [`Formula`]; elements not present in the curated
/// model are rejected by the core solver with an explicit error.
pub fn build_aqueous_input(
    temperature_k: f64,
    pressure_pa: f64,
    water_mass_kg: f64,
    additions: &[(String, f64)],
) -> Result<EquilibriumInput, String> {
    build_aqueous_input_full(
        temperature_k,
        pressure_pa,
        water_mass_kg,
        additions,
        &[],
        0.0,
        &[],
    )
}

/// Convert neutral reagent additions and optional initial solid amounts into
/// a solver input.
pub fn build_aqueous_input_with_solids(
    temperature_k: f64,
    pressure_pa: f64,
    water_mass_kg: f64,
    additions: &[(String, f64)],
    initial_solids: &[(String, f64)],
) -> Result<EquilibriumInput, String> {
    build_aqueous_input_full(
        temperature_k,
        pressure_pa,
        water_mass_kg,
        additions,
        initial_solids,
        0.0,
        &[],
    )
}

/// Convert neutral reagents, optional initial solids, and an optional
/// fixed-volume gas phase into a solver input.
#[allow(clippy::too_many_arguments)]
pub fn build_aqueous_input_full(
    temperature_k: f64,
    pressure_pa: f64,
    water_mass_kg: f64,
    additions: &[(String, f64)],
    initial_solids: &[(String, f64)],
    gas_volume_m3: f64,
    initial_gases: &[(String, f64)],
) -> Result<EquilibriumInput, String> {
    let mut added_elements_mol: BTreeMap<String, f64> = BTreeMap::new();
    let mut added_oxidation_state_amounts: BTreeMap<String, Vec<OxidationStateAmount>> =
        BTreeMap::new();
    for (index, (formula_text, amount_mol)) in additions.iter().enumerate() {
        if !amount_mol.is_finite() || *amount_mol < 0.0 {
            return Err(format!(
                "addition {index} amount must be finite and non-negative"
            ));
        }
        let formula = Formula::parse(formula_text).map_err(|error| {
            format!("addition {index} formula `{formula_text}` is invalid: {error}")
        })?;
        for (number, count) in formula.iter() {
            let symbol = element_symbol(number).ok_or_else(|| {
                format!("addition {index} contains invalid atomic number {number}")
            })?;
            let contribution = f64::from(count) * amount_mol;
            if !contribution.is_finite() {
                return Err(format!(
                    "addition {index} contribution for element {symbol} is not finite"
                ));
            }
            *added_elements_mol.entry(symbol.to_owned()).or_insert(0.0) += contribution;
        }
        merge_formula_oxidation_states(&formula, *amount_mol, &mut added_oxidation_state_amounts);
    }
    let mut initial_solids_mol = BTreeMap::new();
    for (index, (phase, amount_mol)) in initial_solids.iter().enumerate() {
        if phase.trim().is_empty() {
            return Err(format!("initial solid {index} phase id must not be empty"));
        }
        if !amount_mol.is_finite() || *amount_mol < 0.0 {
            return Err(format!(
                "initial solid {index} amount must be finite and non-negative"
            ));
        }
        *initial_solids_mol.entry(phase.clone()).or_insert(0.0) += *amount_mol;
    }
    let mut initial_gases_mol = BTreeMap::new();
    for (index, (gas, amount_mol)) in initial_gases.iter().enumerate() {
        if gas.trim().is_empty() {
            return Err(format!("initial gas {index} id must not be empty"));
        }
        if !amount_mol.is_finite() || *amount_mol < 0.0 {
            return Err(format!(
                "initial gas {index} amount must be finite and non-negative"
            ));
        }
        *initial_gases_mol.entry(gas.clone()).or_insert(0.0) += *amount_mol;
    }
    Ok(EquilibriumInput {
        temperature_k,
        pressure_pa,
        water_mass_kg,
        added_elements_mol,
        initial_solids_mol,
        gas_volume_m3,
        initial_gases_mol,
        added_oxidation_state_amounts,
        initial_reagent_species_mol: BTreeMap::new(),
        initial_reagent_source_note: None,
        initial_reagent_heat_unavailable_reason: None,
        heat_mode: sim_core::equilibrium::HeatMode::Isothermal,
    })
}

fn formula_component_map(formula: &Formula) -> BTreeMap<String, u32> {
    let mut map = BTreeMap::new();
    for (number, count) in formula.iter() {
        if let Some(symbol) = element_symbol(number) {
            map.insert(symbol.to_owned(), count);
        }
    }
    map
}

fn merge_formula_oxidation_states(
    formula: &Formula,
    amount_mol: f64,
    target: &mut BTreeMap<String, Vec<OxidationStateAmount>>,
) -> Option<()> {
    let composition = formula_component_map(formula);
    let states = element_oxidation_states(&composition, 0)?;
    for (element, state) in states {
        let count = composition.get(&element).copied().unwrap_or(0);
        if count == 0 {
            continue;
        }
        add_oxidation_amount(
            target.entry(element).or_default(),
            state,
            f64::from(count) * amount_mol,
        );
    }
    Some(())
}

fn format_oxidation_state(state: f64) -> String {
    if (state - state.round()).abs() < 1.0e-6 {
        format!("{:+}", state.round() as i32)
    } else {
        format!("{state:+.3}")
    }
}

fn pack_is_frozen_redox(pack: &DataPack) -> bool {
    if pack
        .model_selection
        .as_ref()
        .is_some_and(|selection| selection.redox_policy.eq_ignore_ascii_case("frozenredox"))
    {
        return true;
    }
    pack.equilibrium.as_ref().is_some_and(|equilibrium| {
        equilibrium.note.as_deref().is_some_and(|note| {
            note.contains("Redox reactions excluded by policy")
                || note.contains("frozen-redox")
                || note.contains("Frozen-redox")
        })
    })
}

fn model_available_oxidation_states(pack: &DataPack) -> BTreeMap<String, Vec<f64>> {
    let mut available: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let Some(equilibrium) = &pack.equilibrium else {
        return available;
    };
    for species in &pack.species {
        let Ok(formula) = Formula::parse(&species.formula) else {
            continue;
        };
        let composition = formula_component_map(&formula);
        if let Some(states) = element_oxidation_states(&composition, species.charge) {
            for (element, state) in states {
                let entry = available.entry(element).or_default();
                if !entry
                    .iter()
                    .any(|existing| (existing - state).abs() <= 1.0e-6)
                {
                    entry.push(state);
                }
            }
        }
    }
    for phase in &equilibrium.phases {
        let Ok(formula) = Formula::parse(&phase.formula) else {
            continue;
        };
        let composition = formula_component_map(&formula);
        if let Some(states) = element_oxidation_states(&composition, 0) {
            for (element, state) in states {
                let entry = available.entry(element).or_default();
                if !entry
                    .iter()
                    .any(|existing| (existing - state).abs() <= 1.0e-6)
                {
                    entry.push(state);
                }
            }
        }
    }
    for states in available.values_mut() {
        states.sort_by(f64::total_cmp);
    }
    available
}

fn check_frozen_redox_oxidation_state(
    pack: &DataPack,
    formula_text: &str,
    formula: &Formula,
    index: usize,
) -> Result<(), String> {
    if !pack_is_frozen_redox(pack) {
        return Ok(());
    }
    let composition = formula_component_map(formula);
    let Some(input_states) = element_oxidation_states(&composition, 0) else {
        return Err(format!(
            "addition {index} `{formula_text}`: frozen-redox model cannot determine the input oxidation state; refusing input to avoid a silent oxidation-state change. Rebuild without --frozen-redox for source-faithful redox or use a reagent with an unambiguous oxidation state."
        ));
    };
    let available = model_available_oxidation_states(pack);
    for (element, state) in input_states {
        let Some(model_states) = available.get(&element) else {
            continue;
        };
        if !model_states
            .iter()
            .any(|existing| (existing - state).abs() <= 1.0e-6)
        {
            let model_list: BTreeSet<String> = model_states
                .iter()
                .map(|value| format_oxidation_state(*value))
                .collect();
            let model_text = model_list.into_iter().collect::<Vec<_>>().join(", ");
            return Err(format!(
                "addition {index} `{formula_text}` supplies {element} in oxidation state {}, but this frozen-redox model represents only {element} oxidation state(s) {model_text}. A frozen-redox model cannot silently change {element} oxidation state; use a reagent in a represented oxidation state or rebuild without --frozen-redox for source-faithful redox.",
                format_oxidation_state(state)
            ));
        }
    }
    Ok(())
}

fn supported_components_for_pack(pack: &DataPack) -> BTreeMap<String, ()> {
    let mut supported = BTreeMap::new();
    if let Some(equilibrium) = &pack.equilibrium {
        for species in &pack.species {
            if let Some(override_map) = equilibrium.species_components.get(&species.id) {
                for component in override_map.keys() {
                    supported.insert(component.clone(), ());
                }
                continue;
            }
            if let Ok(parsed) = Formula::parse(&species.formula) {
                for (number, _) in parsed.iter() {
                    if let Some(symbol) = element_symbol(number) {
                        supported.insert(symbol.to_owned(), ());
                    }
                }
            }
        }
        for phase in &equilibrium.phases {
            if let Ok(parsed) = Formula::parse(&phase.formula) {
                for (number, _) in parsed.iter() {
                    if let Some(symbol) = element_symbol(number) {
                        supported.insert(symbol.to_owned(), ());
                    }
                }
            }
        }
    }
    supported
}

fn approved_inorganic_carbon_formulas() -> Vec<BTreeMap<String, u32>> {
    [
        "CO2",
        "H2CO3",
        "Na2CO3",
        "NaHCO3",
        "K2CO3",
        "KHCO3",
        "CaCO3",
        "Ca(HCO3)2",
    ]
    .iter()
    .filter_map(|text| Formula::parse(text).ok())
    .map(|formula| formula_component_map(&formula))
    .collect()
}

fn addition_components_for_pack(
    pack: &DataPack,
    formula_text: &str,
) -> Result<BTreeMap<String, u32>, String> {
    let parsed = Formula::parse(formula_text)
        .map_err(|error| format!("formula `{formula_text}` is invalid: {error}"))?;
    let parsed_map = formula_component_map(&parsed);
    if let Some(equilibrium) = &pack.equilibrium {
        for species in &pack.species {
            if species.charge != 0 || species.phase != Phase::Aqueous {
                continue;
            }
            let Ok(species_formula) = Formula::parse(&species.formula) else {
                continue;
            };
            if formula_component_map(&species_formula) != parsed_map {
                continue;
            }
            if let Some(override_map) = equilibrium.species_components.get(&species.id) {
                return Ok(override_map.clone());
            }
            if parsed_map.contains_key("C") {
                return Ok(parsed_map);
            }
        }
    }
    if parsed_map.contains_key("C") && !approved_inorganic_carbon_formulas().contains(&parsed_map) {
        return Err(format!(
            "carbon-bearing reagent `{formula_text}` is not represented in the curated lab model; only the approved organic acid (CH3COOH/CH3COO-, conserved as organic carbon C_org) and approved inorganic C(+4) reagents (CO2, H2CO3, Na2CO3, NaHCO3, K2CO3, KHCO3, CaCO3, Ca(HCO3)2) are supported. No thermodynamic data are invented for other carbon compounds."
        ));
    }
    let supported = supported_components_for_pack(pack);
    let unsupported: Vec<&str> = parsed_map
        .keys()
        .filter(|component| !supported.contains_key(component.as_str()))
        .map(String::as_str)
        .collect();
    if !unsupported.is_empty() {
        let mut available: Vec<&str> = supported.keys().map(String::as_str).collect();
        available.sort_unstable();
        return Err(format!(
            "element(s) {} in `{formula_text}` have no approved thermodynamic data in this lab model (available components: {}). DamaLab does not invent missing species or element values.",
            unsupported.join(", "),
            available.join(", ")
        ));
    }
    Ok(parsed_map)
}

#[derive(Debug, Clone)]
struct IonCandidate {
    id: String,
    composition: BTreeMap<String, u32>,
    charge: i32,
}

#[allow(clippy::too_many_arguments)]
fn search_ionic_decomposition(
    index: usize,
    remaining: &mut BTreeMap<String, u32>,
    charge_sum: i32,
    coefficient_sum: u32,
    used: &mut BTreeMap<String, u32>,
    candidates: &[IonCandidate],
    best: &mut Option<(u32, BTreeMap<String, u32>)>,
    calls: &mut u32,
) {
    if remaining.values().all(|count| *count == 0) {
        if charge_sum == 0
            && best
                .as_ref()
                .is_none_or(|(best_sum, _)| coefficient_sum > *best_sum)
        {
            *best = Some((coefficient_sum, used.clone()));
        }
        return;
    }
    if index >= candidates.len() {
        return;
    }
    *calls += 1;
    if *calls > 200_000 {
        return;
    }
    let candidate = &candidates[index];
    let Some(max_coefficient) = candidate
        .composition
        .iter()
        .map(|(element, count)| {
            remaining
                .get(element)
                .map_or(0, |available| available / count)
        })
        .min()
    else {
        return;
    };
    for coefficient in (0..=max_coefficient).rev() {
        if coefficient > 0 {
            for (element, count) in &candidate.composition {
                if let Some(value) = remaining.get_mut(element) {
                    *value -= coefficient * count;
                }
            }
            *used.entry(candidate.id.clone()).or_insert(0) += coefficient;
        }
        search_ionic_decomposition(
            index + 1,
            remaining,
            charge_sum + candidate.charge * i32::try_from(coefficient).unwrap_or(i32::MAX),
            coefficient_sum + coefficient,
            used,
            candidates,
            best,
            calls,
        );
        if coefficient > 0 {
            for (element, count) in &candidate.composition {
                if let Some(value) = remaining.get_mut(element) {
                    *value += coefficient * count;
                }
            }
            let mut remove = false;
            if let Some(entry) = used.get_mut(&candidate.id) {
                *entry -= coefficient;
                remove = *entry == 0;
            }
            if remove {
                used.remove(&candidate.id);
            }
        }
    }
}

fn decompose_reagent_formula(pack: &DataPack, formula: &Formula) -> Option<BTreeMap<String, f64>> {
    let target = formula_component_map(formula);
    if target.is_empty() {
        return None;
    }
    if let Some(equilibrium) = &pack.equilibrium {
        // Prefer an exact neutral basis component (for example CH3COOH).
        for basis_id in &equilibrium.basis_species {
            let Some(species) = pack.species.iter().find(|species| &species.id == basis_id) else {
                continue;
            };
            if species.phase != Phase::Aqueous || species.charge != 0 {
                continue;
            }
            let Ok(species_formula) = Formula::parse(&species.formula) else {
                continue;
            };
            if formula_component_map(&species_formula) == target {
                return Some(BTreeMap::from([(basis_id.clone(), 1.0)]));
            }
        }
        // Otherwise find a conservative integer decomposition into charged
        // aqueous ions, preferring maximal ionic dissociation.
        let mut candidates = Vec::new();
        for species in &pack.species {
            if species.phase != Phase::Aqueous || species.charge == 0 {
                continue;
            }
            let Ok(species_formula) = Formula::parse(&species.formula) else {
                continue;
            };
            let composition = formula_component_map(&species_formula);
            if composition.is_empty()
                || composition.iter().any(|(element, count)| {
                    target
                        .get(element)
                        .is_none_or(|available| count > available)
                })
            {
                continue;
            }
            candidates.push(IonCandidate {
                id: species.id.clone(),
                composition,
                charge: species.charge,
            });
        }
        candidates.sort_by(|left, right| {
            let left_atoms: u32 = left.composition.values().sum();
            let right_atoms: u32 = right.composition.values().sum();
            left_atoms
                .cmp(&right_atoms)
                .then_with(|| left.id.cmp(&right.id))
        });
        let mut remaining = target;
        let mut used = BTreeMap::new();
        let mut best = None;
        let mut calls = 0u32;
        search_ionic_decomposition(
            0,
            &mut remaining,
            0,
            0,
            &mut used,
            &candidates,
            &mut best,
            &mut calls,
        );
        if let Some((_, solution)) = best {
            return Some(
                solution
                    .into_iter()
                    .map(|(id, coefficient)| (id, f64::from(coefficient)))
                    .collect(),
            );
        }
    }
    None
}

fn reagent_enthalpy_source_note(pack: &DataPack, mapping: &BTreeMap<String, f64>) -> String {
    let mapped = mapping
        .iter()
        .map(|(species, amount)| format!("{species}={amount:.6e} mol"))
        .collect::<Vec<_>>()
        .join(", ");
    let enthalpy_sources: BTreeSet<String> = pack
        .equilibrium
        .as_ref()
        .into_iter()
        .flat_map(|equilibrium| equilibrium.log_k_models.iter())
        .filter_map(|record| {
            record
                .reaction_enthalpy
                .as_ref()
                .map(|enthalpy| enthalpy.source.clone())
        })
        .collect();
    let source_text = pack
        .sources
        .iter()
        .filter(|source| enthalpy_sources.contains(&source.id))
        .map(|source| format!("{} [{}]", source.title, source.id))
        .collect::<Vec<_>>();
    format!(
        "initial reagent species mapped from neutral formula decomposition ({mapped}); standard enthalpies derived from sourced reaction enthalpy records in pack {} from source(s): {}",
        pack.pack.id,
        if source_text.is_empty() {
            "none declared".to_owned()
        } else {
            source_text.join("; ")
        }
    )
}

/// Convert neutral reagent additions, optional initial solids and an optional
/// fixed-volume gas phase into a solver input, using the equilibrium pack's
/// optional species-component overrides when a neutral reagent formula matches
/// an overridden neutral aqueous species (for example organic carbon pools).
#[allow(clippy::too_many_arguments)]
pub fn build_aqueous_input_for_pack(
    pack: &DataPack,
    temperature_k: f64,
    pressure_pa: f64,
    water_mass_kg: f64,
    additions: &[(String, f64)],
    initial_solids: &[(String, f64)],
    gas_volume_m3: f64,
    initial_gases: &[(String, f64)],
) -> Result<EquilibriumInput, String> {
    let mut added_elements_mol: BTreeMap<String, f64> = BTreeMap::new();
    let mut added_oxidation_state_amounts: BTreeMap<String, Vec<OxidationStateAmount>> =
        BTreeMap::new();
    let mut initial_reagent_species_mol: BTreeMap<String, f64> = BTreeMap::new();
    let mut initial_reagent_heat_unavailable_reason: Option<String> = None;
    for (index, (formula_text, amount_mol)) in additions.iter().enumerate() {
        if !amount_mol.is_finite() || *amount_mol < 0.0 {
            return Err(format!(
                "addition {index} amount must be finite and non-negative"
            ));
        }
        let formula = Formula::parse(formula_text).map_err(|error| {
            format!("addition {index} formula `{formula_text}` is invalid: {error}")
        })?;
        check_frozen_redox_oxidation_state(pack, formula_text, &formula, index)?;
        let components = addition_components_for_pack(pack, formula_text)
            .map_err(|error| format!("addition {index}: {error}"))?;
        for (component, count) in components {
            let contribution = f64::from(count) * amount_mol;
            if !contribution.is_finite() {
                return Err(format!(
                    "addition {index} contribution for component {component} is not finite"
                ));
            }
            *added_elements_mol.entry(component).or_insert(0.0) += contribution;
        }
        merge_formula_oxidation_states(&formula, *amount_mol, &mut added_oxidation_state_amounts);
        if *amount_mol > 0.0 {
            match decompose_reagent_formula(pack, &formula) {
                Some(parts) => {
                    for (species, coefficient) in parts {
                        *initial_reagent_species_mol.entry(species).or_insert(0.0) +=
                            coefficient * amount_mol;
                    }
                }
                None => {
                    if initial_reagent_heat_unavailable_reason.is_none() {
                        initial_reagent_heat_unavailable_reason = Some(format!(
                            "initial reagent additions cannot be mapped to initial aqueous species for heat: formula `{formula_text}` has no unique dissociated-ion/basis decomposition in this model; reaction heat is not calculated"
                        ));
                    }
                }
            }
        }
    }
    if initial_reagent_heat_unavailable_reason.is_some() {
        initial_reagent_species_mol.clear();
    }
    let initial_reagent_source_note = if initial_reagent_heat_unavailable_reason.is_none()
        && !initial_reagent_species_mol.is_empty()
    {
        Some(reagent_enthalpy_source_note(
            pack,
            &initial_reagent_species_mol,
        ))
    } else {
        None
    };
    let mut initial_solids_mol = BTreeMap::new();
    for (index, (phase, amount_mol)) in initial_solids.iter().enumerate() {
        if phase.trim().is_empty() {
            return Err(format!("initial solid {index} phase id must not be empty"));
        }
        if !amount_mol.is_finite() || *amount_mol < 0.0 {
            return Err(format!(
                "initial solid {index} amount must be finite and non-negative"
            ));
        }
        *initial_solids_mol.entry(phase.clone()).or_insert(0.0) += *amount_mol;
    }
    let mut initial_gases_mol = BTreeMap::new();
    for (index, (gas, amount_mol)) in initial_gases.iter().enumerate() {
        if gas.trim().is_empty() {
            return Err(format!("initial gas {index} id must not be empty"));
        }
        if !amount_mol.is_finite() || *amount_mol < 0.0 {
            return Err(format!(
                "initial gas {index} amount must be finite and non-negative"
            ));
        }
        *initial_gases_mol.entry(gas.clone()).or_insert(0.0) += *amount_mol;
    }
    Ok(EquilibriumInput {
        temperature_k,
        pressure_pa,
        water_mass_kg,
        added_elements_mol,
        initial_solids_mol,
        gas_volume_m3,
        initial_gases_mol,
        added_oxidation_state_amounts,
        initial_reagent_species_mol,
        initial_reagent_source_note,
        initial_reagent_heat_unavailable_reason,
        heat_mode: sim_core::equilibrium::HeatMode::Isothermal,
    })
}

fn convert_log10_k_model(model: &Log10KModelRecord) -> Log10KModel {
    match model {
        Log10KModelRecord::Constant { log10_k } => Log10KModel::Constant(*log10_k),
        Log10KModelRecord::VanTHoff {
            log10_k_298,
            delta_h_j_per_mol,
        } => Log10KModel::VanTHoff {
            log10_k_298: *log10_k_298,
            delta_h_j_per_mol: *delta_h_j_per_mol,
        },
        Log10KModelRecord::Analytical { coefficients } => Log10KModel::Analytical {
            coefficients: coefficients.clone(),
        },
        Log10KModelRecord::NasaPolynomial { intervals } => Log10KModel::NasaPolynomial {
            intervals: intervals
                .iter()
                .map(|interval| sim_core::equilibrium::NasaLogKInterval {
                    temperature_low_k: interval.temperature_low_k,
                    temperature_high_k: interval.temperature_high_k,
                    coefficients: interval.coefficients.clone(),
                })
                .collect(),
        },
    }
}

/// Build a validated core equilibrium model from a schema v5 data pack.
pub fn prepare_equilibrium_pack(pack: &DataPack) -> Result<PreparedEquilibrium, String> {
    let report = validate_pack(pack);
    if !report.is_ok() {
        return Err(format!("data pack is invalid:\n{report}"));
    }
    let _ = crate::reaction_network::reaction_network_from_pack(pack)?;
    let equilibrium = pack
        .equilibrium
        .as_ref()
        .ok_or_else(|| "data pack contains no equilibrium model".to_owned())?;
    let mut species_index = BTreeMap::new();
    for (index, record) in pack.species.iter().enumerate() {
        species_index.insert(record.id.as_str(), index);
    }
    let solvent_index = *species_index
        .get(equilibrium.solvent_species.as_str())
        .ok_or_else(|| {
            format!(
                "equilibrium solvent `{}` is not declared in species",
                equilibrium.solvent_species
            )
        })?;

    let mut model_accuracy = CoreAccuracyLabel::Measured;
    let evaluated_source_basis = pack.pack.origin == Origin::Generated
        && pack
            .sources
            .iter()
            .any(|source| source.origin == Origin::Imported)
        && pack
            .sources
            .iter()
            .all(|source| source.origin != Origin::SyntheticFixture);
    let result_label = |accuracy: AccuracyLabel, note: Option<&str>| -> CoreAccuracyLabel {
        if accuracy == AccuracyLabel::Unknown && evaluated_source_basis {
            if note.is_some_and(|text| text.to_ascii_lowercase().contains("estimated")) {
                CoreAccuracyLabel::Estimated
            } else {
                CoreAccuracyLabel::Calculated
            }
        } else {
            accuracy.to_core()
        }
    };
    let mut result_accuracy_basis = CoreAccuracyLabel::Measured;
    let mut species = Vec::with_capacity(pack.species.len());
    for record in &pack.species {
        if record.phase != Phase::Aqueous {
            return Err(format!(
                "equilibrium species `{}` is not aqueous; M3 supports aqueous species only",
                record.id
            ));
        }
        let formula = Formula::parse(&record.formula)
            .map_err(|error| format!("species `{}` formula error: {error}", record.id))?;
        let mut composition = BTreeMap::new();
        for (number, count) in formula.iter() {
            let symbol = element_symbol(number)
                .ok_or_else(|| format!("invalid atomic number {number} in `{}`", record.id))?;
            composition.insert(symbol.to_owned(), count);
        }
        let composition = equilibrium
            .species_components
            .get(record.id.as_str())
            .map(|override_map| {
                override_map
                    .iter()
                    .map(|(component, count)| (component.clone(), *count))
                    .collect()
            })
            .unwrap_or(composition);
        species.push(AqueousSpecies {
            id: record.id.clone(),
            name: record.name.clone(),
            charge: record.charge,
            composition,
            is_solvent: species_index[record.id.as_str()] == solvent_index,
            standard_enthalpy_j_per_mol: None,
        });
    }

    let log_k_by_reaction: BTreeMap<&str, &EquilibriumLogKRecord> = equilibrium
        .log_k_models
        .iter()
        .map(|record| (record.reaction.as_str(), record))
        .collect();
    let mut reactions = Vec::with_capacity(pack.reactions.len());
    let mut reaction_nets: Vec<Vec<(usize, f64)>> = Vec::with_capacity(pack.reactions.len());
    for reaction in &pack.reactions {
        let log_k_record = log_k_by_reaction
            .get(reaction.id.as_str())
            .ok_or_else(|| format!("missing logK model for reaction `{}`", reaction.id))?;
        let log10_k = convert_log10_k_model(&log_k_record.model);
        let temperature_range = match log_k_record.temperature_range {
            TemperatureRange::Valid { min_k, max_k } => (min_k, max_k),
            TemperatureRange::NotApplicable { .. } => {
                return Err(format!(
                    "logK model for `{}` requires a valid temperature range",
                    reaction.id
                ));
            }
        };
        let mut net: BTreeMap<usize, f64> = BTreeMap::new();
        for term in &reaction.lhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "reaction `{}` references unknown species `{}`",
                    reaction.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) -= term.coefficient;
        }
        for term in &reaction.rhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "reaction `{}` references unknown species `{}`",
                    reaction.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) += term.coefficient;
        }
        let terms: Vec<(usize, f64)> = net
            .into_iter()
            .filter(|(_, coefficient)| coefficient.abs() > 1.0e-12)
            .collect();
        reaction_nets.push(terms.clone());
        let accuracy = log_k_record.accuracy.to_core();
        model_accuracy = model_accuracy.weakest(accuracy);
        result_accuracy_basis = result_accuracy_basis.weakest(result_label(
            log_k_record.accuracy,
            log_k_record.note.as_deref(),
        ));
        reactions.push(ReactionEquilibrium {
            id: reaction.id.clone(),
            terms,
            log10_k,
            temperature_range,
            accuracy,
        });
    }

    let mut phases = Vec::with_capacity(equilibrium.phases.len());
    for phase in &equilibrium.phases {
        let formula = Formula::parse(&phase.formula)
            .map_err(|error| format!("phase `{}` formula error: {error}", phase.id))?;
        let mut composition = BTreeMap::new();
        for (number, count) in formula.iter() {
            let symbol = element_symbol(number)
                .ok_or_else(|| format!("invalid atomic number {number} in phase `{}`", phase.id))?;
            composition.insert(symbol.to_owned(), count);
        }
        let log10_k = convert_log10_k_model(&phase.model);
        let temperature_range = match phase.temperature_range {
            TemperatureRange::Valid { min_k, max_k } => (min_k, max_k),
            TemperatureRange::NotApplicable { .. } => {
                return Err(format!(
                    "phase `{}` requires a valid temperature range",
                    phase.id
                ));
            }
        };
        let mut net: BTreeMap<usize, f64> = BTreeMap::new();
        for term in &phase.lhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "phase `{}` references unknown species `{}`",
                    phase.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) -= term.coefficient;
        }
        for term in &phase.rhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "phase `{}` references unknown species `{}`",
                    phase.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) += term.coefficient;
        }
        let terms: Vec<(usize, f64)> = net
            .into_iter()
            .filter(|(_, coefficient)| coefficient.abs() > 1.0e-12)
            .collect();
        let accuracy = phase.accuracy.to_core();
        model_accuracy = model_accuracy.weakest(accuracy);
        result_accuracy_basis =
            result_accuracy_basis.weakest(result_label(phase.accuracy, phase.note.as_deref()));
        phases.push(SolidPhase {
            id: phase.id.clone(),
            name: phase.name.clone(),
            formula: phase.formula.clone(),
            composition,
            terms,
            log10_k,
            temperature_range,
            accuracy,
            standard_enthalpy_j_per_mol: None,
        });
    }

    let mut gases = Vec::with_capacity(equilibrium.gases.len());
    for gas in &equilibrium.gases {
        let formula = Formula::parse(&gas.formula)
            .map_err(|error| format!("gas `{}` formula error: {error}", gas.id))?;
        let mut composition = BTreeMap::new();
        for (number, count) in formula.iter() {
            let symbol = element_symbol(number)
                .ok_or_else(|| format!("invalid atomic number {number} in gas `{}`", gas.id))?;
            composition.insert(symbol.to_owned(), count);
        }
        let log10_k = convert_log10_k_model(&gas.model);
        let temperature_range = match gas.temperature_range {
            TemperatureRange::Valid { min_k, max_k } => (min_k, max_k),
            TemperatureRange::NotApplicable { .. } => {
                return Err(format!(
                    "gas `{}` requires a valid temperature range",
                    gas.id
                ));
            }
        };
        let mut net: BTreeMap<usize, f64> = BTreeMap::new();
        for term in &gas.lhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "gas `{}` references unknown species `{}`",
                    gas.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) -= term.coefficient;
        }
        for term in &gas.rhs {
            let index = *species_index.get(term.species.as_str()).ok_or_else(|| {
                format!(
                    "gas `{}` references unknown species `{}`",
                    gas.id, term.species
                )
            })?;
            *net.entry(index).or_insert(0.0) += term.coefficient;
        }
        let terms: Vec<(usize, f64)> = net
            .into_iter()
            .filter(|(_, coefficient)| coefficient.abs() > 1.0e-12)
            .collect();
        let accuracy = gas.accuracy.to_core();
        model_accuracy = model_accuracy.weakest(accuracy);
        result_accuracy_basis =
            result_accuracy_basis.weakest(result_label(gas.accuracy, gas.note.as_deref()));
        gases.push(GasSpecies {
            id: gas.id.clone(),
            name: gas.name.clone(),
            formula: gas.formula.clone(),
            composition,
            terms,
            log10_k,
            temperature_range,
            accuracy,
            standard_enthalpy_j_per_mol: None,
        });
    }

    let mut basis_species = Vec::with_capacity(equilibrium.basis_species.len());
    for id in &equilibrium.basis_species {
        let index = *species_index
            .get(id.as_str())
            .ok_or_else(|| format!("basis species `{id}` is not declared"))?;
        basis_species.push(index);
    }

    // Derive species enthalpies relative to the declared basis-species gauge
    // (basis species enthalpy = 0) from sourced reaction enthalpies.
    let mut species_enthalpy: Vec<Option<f64>> = vec![None; species.len()];
    for &index in &basis_species {
        species_enthalpy[index] = Some(0.0);
    }
    let reaction_enthalpies: Vec<Option<f64>> = pack
        .reactions
        .iter()
        .map(|reaction| {
            log_k_by_reaction
                .get(reaction.id.as_str())
                .and_then(|record| record.reaction_enthalpy.as_ref())
                .map(|value| value.unit.to_si(value.value))
                .filter(|value| value.is_finite())
        })
        .collect();
    let mut changed = true;
    while changed {
        changed = false;
        for (net, enthalpy) in reaction_nets.iter().zip(reaction_enthalpies.iter()) {
            let Some(delta_h) = enthalpy else {
                continue;
            };
            let unknown: Vec<(usize, f64)> = net
                .iter()
                .filter(|(index, coefficient)| {
                    coefficient.abs() > 1.0e-12 && species_enthalpy[*index].is_none()
                })
                .copied()
                .collect();
            if unknown.len() != 1 {
                continue;
            }
            let (unknown_index, unknown_coefficient) = unknown[0];
            let mut known_sum = 0.0;
            let mut known_ok = true;
            for &(index, coefficient) in net {
                if index == unknown_index || coefficient.abs() <= 1.0e-12 {
                    continue;
                }
                match species_enthalpy[index] {
                    Some(value) => known_sum += coefficient * value,
                    None => {
                        known_ok = false;
                        break;
                    }
                }
            }
            if !known_ok {
                continue;
            }
            let value = (delta_h - known_sum) / unknown_coefficient;
            if value.is_finite() {
                species_enthalpy[unknown_index] = Some(value);
                changed = true;
            }
        }
    }
    for (item, enthalpy) in species.iter_mut().zip(species_enthalpy.iter()) {
        item.standard_enthalpy_j_per_mol = *enthalpy;
    }
    for (phase, record) in phases.iter_mut().zip(equilibrium.phases.iter()) {
        let Some(delta_h) = record
            .reaction_enthalpy
            .as_ref()
            .map(|value| value.unit.to_si(value.value))
            .filter(|value| value.is_finite())
        else {
            continue;
        };
        let mut aqueous_enthalpy = 0.0;
        let mut complete = true;
        for &(species_index, coefficient) in &phase.terms {
            match species_enthalpy.get(species_index).copied().flatten() {
                Some(value) => aqueous_enthalpy += coefficient * value,
                None => {
                    complete = false;
                    break;
                }
            }
        }
        if complete {
            let solid_enthalpy = aqueous_enthalpy - delta_h;
            if solid_enthalpy.is_finite() {
                phase.standard_enthalpy_j_per_mol = Some(solid_enthalpy);
            }
        }
    }
    for (gas, record) in gases.iter_mut().zip(equilibrium.gases.iter()) {
        let Some(delta_h) = record
            .reaction_enthalpy
            .as_ref()
            .map(|value| value.unit.to_si(value.value))
            .filter(|value| value.is_finite())
        else {
            continue;
        };
        let mut aqueous_enthalpy = 0.0;
        let mut complete = true;
        for &(species_index, coefficient) in &gas.terms {
            match species_enthalpy.get(species_index).copied().flatten() {
                Some(value) => aqueous_enthalpy += coefficient * value,
                None => {
                    complete = false;
                    break;
                }
            }
        }
        if complete {
            let gas_enthalpy = aqueous_enthalpy - delta_h;
            if gas_enthalpy.is_finite() {
                gas.standard_enthalpy_j_per_mol = Some(gas_enthalpy);
            }
        }
    }
    let solvent_molar_heat_capacity_j_per_mol_k = equilibrium
        .solvent_heat_capacity
        .as_ref()
        .map(|value| value.unit.to_si(value.value))
        .filter(|value| value.is_finite());

    model_accuracy = model_accuracy.weakest(equilibrium.solvent_molar_mass.accuracy.to_core());
    result_accuracy_basis = result_accuracy_basis.weakest(result_label(
        equilibrium.solvent_molar_mass.accuracy,
        equilibrium.solvent_molar_mass.note.as_deref(),
    ));
    let solvent_molar_mass = equilibrium
        .solvent_molar_mass
        .unit
        .to_si(equilibrium.solvent_molar_mass.value);
    if !solvent_molar_mass.is_finite() || solvent_molar_mass <= 0.0 {
        return Err("solvent molar mass is not a finite positive value".to_owned());
    }

    let activity: Box<dyn ActivityModel> = match &equilibrium.activity_model {
        ActivityModelRecord::Davies {
            water_properties: WaterPropertyModelRecord::Iapws,
            temperature_range,
            accuracy,
            ionic_strength_warning_threshold,
            note,
            ..
        } => {
            let range = match temperature_range {
                TemperatureRange::Valid { min_k, max_k } => (*min_k, *max_k),
                TemperatureRange::NotApplicable { .. } => {
                    return Err(
                        "Davies activity model requires an explicit valid temperature range"
                            .to_owned(),
                    );
                }
            };
            let threshold = ionic_strength_warning_threshold
                .unit
                .to_si(ionic_strength_warning_threshold.value);
            model_accuracy = model_accuracy.weakest(accuracy.to_core());
            result_accuracy_basis =
                result_accuracy_basis.weakest(result_label(*accuracy, note.as_deref()));
            Box::new(
                DaviesActivity::new(range, threshold, accuracy.to_core())
                    .map_err(|error| format!("invalid Davies activity data: {error}"))?,
            )
        }
        ActivityModelRecord::Pitzer { model } => {
            let range = match model.temperature_range {
                TemperatureRange::Valid { min_k, max_k } => (min_k, max_k),
                TemperatureRange::NotApplicable { .. } => {
                    return Err(
                        "Pitzer activity model requires an explicit valid temperature range"
                            .to_owned(),
                    );
                }
            };
            let b = model.b.unit.to_si(model.b.value);
            let threshold = model
                .ionic_strength_warning_threshold
                .as_ref()
                .map(|value| value.unit.to_si(value.value));
            let interactions: Vec<sim_core::pitzer::PitzerInteraction> = model
                .parameters
                .iter()
                .map(|record| sim_core::pitzer::PitzerInteraction {
                    kind: record.kind.clone(),
                    components: record.components.clone(),
                    coefficients: record.values.clone(),
                })
                .collect();
            let charges: BTreeMap<String, i32> = pack
                .species
                .iter()
                .map(|species| (species.id.clone(), species.charge))
                .collect();
            model_accuracy = model_accuracy.weakest(model.accuracy.to_core());
            result_accuracy_basis =
                result_accuracy_basis.weakest(result_label(model.accuracy, model.note.as_deref()));
            Box::new(
                sim_core::pitzer::PitzerActivity::new(
                    b,
                    &interactions,
                    &charges,
                    threshold,
                    model.accuracy.to_core(),
                    range,
                )
                .map_err(|error| format!("invalid Pitzer activity data: {error}"))?,
            )
        }
    };

    match equilibrium.water_activity_model {
        WaterActivityModelRecord::IdealMoleFraction => {}
    }

    let mut model = AqueousModel::new(
        equilibrium.id.clone(),
        equilibrium.name.clone(),
        species,
        reactions,
        phases,
        gases,
        basis_species,
        solvent_index,
        solvent_molar_mass,
        solvent_molar_heat_capacity_j_per_mol_k,
        model_accuracy,
        equilibrium.standard_state_note.clone(),
    )
    .map_err(|error| format!("invalid equilibrium model: {error}"))?;
    model.result_accuracy_basis = result_accuracy_basis;

    let sources = pack
        .sources
        .iter()
        .map(|source| EquilibriumSourceSummary {
            id: source.id.clone(),
            title: source.title.clone(),
            version: source.version.clone(),
            licence: source.licence.clone(),
            attribution: source.attribution.clone(),
        })
        .collect();

    Ok(PreparedEquilibrium {
        model,
        activity,
        pack_id: pack.pack.id.clone(),
        pack_name: pack.pack.name.clone(),
        pack_version: pack.pack.version.clone(),
        pack_licence: pack.pack.licence.clone(),
        equilibrium_id: equilibrium.id.clone(),
        sources,
    })
}

fn iapws_davies_model(
    threshold_source: &str,
    temperature_range: (f64, f64),
    note: &str,
) -> ActivityModelRecord {
    ActivityModelRecord::Davies {
        water_properties: WaterPropertyModelRecord::Iapws,
        temperature_range: TemperatureRange::Valid {
            min_k: temperature_range.0,
            max_k: temperature_range.1,
        },
        accuracy: AccuracyLabel::Calculated,
        ionic_strength_warning_threshold: EquilibriumValue {
            value: 0.5,
            unit: Unit::MolPerKilogram,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::NotApplicable {
                reason: "Ionic-strength warning threshold is a model-usage threshold independent of temperature."
                    .to_owned(),
            },
            source: threshold_source.to_owned(),
            accuracy: AccuracyLabel::Estimated,
            note: Some(
                "Project-specification warning threshold: warn above 0.5 mol/kg ionic strength."
                    .to_owned(),
            ),
        },
        note: Some(note.to_owned()),
    }
}

/// Build the complete curated M3 acid/base equilibrium pack from the
/// approved PHREEQC source-model pack and the approved CHNOSZ organic
/// aqueous-species CSV.
///
/// PHREEQC `phreeqc.dat` supplies water autoprotolysis, HCl association and
/// the Na+ spectator ion. CHNOSZ `organic_aq.csv` supplies aqueous acetic
/// acid and acetate Gibbs energies; the acetic-acid dissociation `log10 K`
/// is derived explicitly from those values. Source values are not silently
/// modified and source lines/hashes are retained.
pub fn curate_m3_equilibrium_pack(
    source_pack: &DataPack,
    chnosz_import: &ImportRecord,
    chnosz_organic_csv: &[u8],
) -> Result<DataPack, String> {
    let report = validate_pack(source_pack);
    if !report.is_ok() {
        return Err(format!("source pack is invalid:\n{report}"));
    }
    if source_pack.pack.origin != Origin::Generated {
        return Err("source pack must be a generated source-model pack".to_owned());
    }
    let import_report = validate_import_record(chnosz_import);
    if !import_report.is_ok() {
        return Err(format!("CHNOSZ import record is invalid:\n{import_report}"));
    }
    if !chnosz_import.check.owner_approved {
        return Err("CHNOSZ import record is not owner-approved".to_owned());
    }
    let csv_file = chnosz_import
        .files
        .iter()
        .find(|file| file.path == "organic_aq.csv" && file.role == FileRole::Data)
        .ok_or_else(|| "CHNOSZ import record does not list organic_aq.csv as data".to_owned())?;
    let chnosz_csv_hash = sha256_hex(chnosz_organic_csv);
    if chnosz_csv_hash != csv_file.sha256 {
        return Err(format!(
            "CHNOSZ organic_aq.csv SHA-256 mismatch: import record has {}, supplied bytes have {chnosz_csv_hash}",
            csv_file.sha256
        ));
    }
    let chnosz_records = parse_chnosz_organic_aq(chnosz_organic_csv)
        .map_err(|error| format!("CHNOSZ organic_aq.csv parse error: {error}"))?;

    let water_record = find_phreeqc_species(source_pack, "H2O = OH- + H+")?;
    let hcl_record = find_phreeqc_species(source_pack, "H+ + Cl- = HCl")?;
    let sodium_record = find_phreeqc_species(source_pack, "Na+ = Na+")?;
    let (water_source, water_line, water_options) = match water_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => (source, source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC species record".to_owned()),
    };
    let (hcl_source, hcl_line, hcl_options) = match hcl_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => (source, source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC species record".to_owned()),
    };
    let (sodium_source, sodium_line) = match sodium_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            ..
        } => (source, source_line),
        _ => return Err("internal curation error: expected a PHREEQC species record".to_owned()),
    };
    if water_source != hcl_source || water_source != sodium_source {
        return Err("selected PHREEQC records come from different sources".to_owned());
    }
    let phreeqc_source_id = water_source.clone();
    let phreeqc_source = source_pack
        .sources
        .iter()
        .find(|source| source.id == phreeqc_source_id)
        .cloned()
        .ok_or_else(|| format!("source `{phreeqc_source_id}` is missing from source pack"))?;
    if phreeqc_source.origin != Origin::Imported {
        return Err("selected PHREEQC source must be an imported source".to_owned());
    }

    let (h_gfw, h_line) = find_master_gfw(source_pack, "H", "H+")?;
    let (o_gfw, o_line) = find_master_gfw(source_pack, "O", "H2O")?;
    let water_molar_mass_kg_per_mol = (2.0 * h_gfw + o_gfw) * 1.0e-3;
    if !water_molar_mass_kg_per_mol.is_finite() || water_molar_mass_kg_per_mol <= 0.0 {
        return Err("computed H2O molar mass is not finite and positive".to_owned());
    }

    let water_log_k = selected_log_k(water_options, "H2O = OH- + H+")?;
    let hcl_log_k = selected_log_k(hcl_options, "H+ + Cl- = HCl")?;
    let water_reaction_enthalpy = phreeqc_reaction_enthalpy(
        water_options,
        "H2O = OH- + H+",
        &phreeqc_source_id,
        *water_line,
        &water_log_k.model,
    )?;
    let hcl_reaction_enthalpy = phreeqc_reaction_enthalpy(
        hcl_options,
        "H+ + Cl- = HCl",
        &phreeqc_source_id,
        *hcl_line,
        &hcl_log_k.model,
    )?;
    let hcl_precedence_note = if hcl_options.iter().any(|option| option.name == "log_k") {
        "; source also lists -log_k, superseded by -analytical_expression per PHREEQC precedence"
    } else {
        ""
    };

    let acetic_acid = find_chnosz_species(&chnosz_records, "acetic acid", "C2H4O2", 0.0)?;
    let acetate = find_chnosz_species(&chnosz_records, "acetate", "C2H3O2-", -1.0)?;
    let acetic_acid_g = acetic_acid
        .numeric("G")
        .ok_or_else(|| "CHNOSZ acetic acid record has no numeric G value".to_owned())?;
    let acetate_g = acetate
        .numeric("G")
        .ok_or_else(|| "CHNOSZ acetate record has no numeric G value".to_owned())?;
    if acetic_acid.energy_unit != "cal" || acetate.energy_unit != "cal" {
        return Err("CHNOSZ acetic acid/acetate records must use calorie energy units".to_owned());
    }
    let delta_g_cal_per_mol = acetate_g - acetic_acid_g;
    let log10_k_acetic = -delta_g_cal_per_mol
        / ((GAS_CONSTANT_J_PER_MOL_K / THERMOCHEMICAL_CALORIE_J)
            * REFERENCE_TEMPERATURE_K
            * std::f64::consts::LN_10);
    if !delta_g_cal_per_mol.is_finite() || !log10_k_acetic.is_finite() {
        return Err("derived acetic-acid log10 K is not finite".to_owned());
    }

    let assumptions_id = "damalab-m3-model-assumptions".to_owned();
    let assumptions_source = Source {
        id: assumptions_id.clone(),
        title: "DamaLab M3 model assumptions (project specification, not an imported dataset)"
            .to_owned(),
        version: "m3-1".to_owned(),
        licence: "GPL-3.0-or-later".to_owned(),
        accessed: "2026-12-28".to_owned(),
        origin: Origin::Generated,
        reference: "DamaLab Build Specification (2026-12-28), Science requirements: Activity (Davies equation, A about 0.509 at 25 C, warn above 0.5 mol/kg) and Equilibrium (ideal dilute aqueous standard state, 1 bar reference)."
            .to_owned(),
        attribution: "DamaLab project model assumptions; no third-party dataset values are contained in this source entry."
            .to_owned(),
        upstream_version: Some("m3-1".to_owned()),
        dataset_id: None,
        url: None,
        notes: Some(
            "Used only for model-assumption parameters (ionic-strength warning threshold); Davies A(T) is derived from IAPWS water properties and imported PHREEQC and CHNOSZ data retain their own source, licence, and accuracy labels."
                .to_owned(),
        ),
    };

    let chnosz_source_id = chnosz_import.dataset_id.clone();
    let chnosz_source = Source {
        id: chnosz_source_id.clone(),
        title: format!("Imported dataset {chnosz_source_id}"),
        version: chnosz_import.upstream_version.clone(),
        licence: chnosz_import.licence.clone(),
        accessed: chnosz_import.accessed.clone(),
        origin: Origin::Imported,
        reference: chnosz_import
            .references
            .iter()
            .map(|reference| reference.citation.as_str())
            .collect::<Vec<_>>()
            .join(" | "),
        attribution: chnosz_import.attribution.clone(),
        upstream_version: Some(chnosz_import.upstream_version.clone()),
        dataset_id: Some(chnosz_source_id.clone()),
        url: Some(chnosz_import.upstream_location.clone()),
        notes: Some(format!(
            "Import record: data/imported/{chnosz_source_id}/import-record.toml"
        )),
    };

    let species = vec![
        aqueous_species(
            "H2O",
            "Water",
            "H2O",
            0,
            "Solvent; PHREEQC master species for O and H2O.",
        ),
        aqueous_species(
            "H+",
            "Hydrogen ion",
            "H",
            1,
            "PHREEQC master species H+; pH = -log10(a_H+).",
        ),
        aqueous_species(
            "OH-",
            "Hydroxide ion",
            "OH",
            -1,
            "Product of PHREEQC water autoprotolysis reaction.",
        ),
        aqueous_species(
            "Cl-",
            "Chloride ion",
            "Cl",
            -1,
            "PHREEQC master species Cl-.",
        ),
        aqueous_species(
            "HCl",
            "Hydrogen chloride (aqueous)",
            "HCl",
            0,
            "Aqueous HCl complex from PHREEQC reaction H+ + Cl- = HCl.",
        ),
        aqueous_species(
            "Na+",
            "Sodium ion",
            "Na",
            1,
            &format!(
                "PHREEQC phreeqc.dat solution species Na+ = Na+ line {sodium_line}; spectator basis ion for strong-base NaOH scenarios."
            ),
        ),
        aqueous_species(
            "CH3COOH",
            "Acetic acid (aqueous)",
            "C2H4O2",
            0,
            &format!(
                "CHNOSZ OBIGT organic_aq.csv line {} (Shock, 1995): G = {acetic_acid_g} cal/mol; neutral basis species for acetic-acid dissociation.",
                acetic_acid.source_line
            ),
        ),
        aqueous_species(
            "CH3COO-",
            "Acetate ion",
            "C2H3O2",
            -1,
            &format!(
                "CHNOSZ OBIGT organic_aq.csv line {} (Shock, 1995): G = {acetate_g} cal/mol; conjugate base of acetic acid.",
                acetate.source_line
            ),
        ),
    ];

    let species_terms = |items: &[(&str, f64)]| -> Vec<StoichiometricTerm> {
        items
            .iter()
            .map(|(species, coefficient)| StoichiometricTerm {
                species: (*species).to_owned(),
                coefficient: *coefficient,
            })
            .collect()
    };

    let water_reaction_note = format!(
        "PHREEQC phreeqc.dat line {water_line}: {}.",
        water_log_k.note
    );
    let hcl_reaction_note = format!(
        "PHREEQC phreeqc.dat line {hcl_line}: {}{hcl_precedence_note}.",
        hcl_log_k.note
    );
    let acetic_reaction_note = format!(
        "CHNOSZ OBIGT organic_aq.csv lines {} (acetic acid) and {} (acetate): CH3COOH(aq) = H+(aq) + CH3COO-(aq), with G(H+,aq) = 0 standard-state convention.",
        acetic_acid.source_line, acetate.source_line
    );
    let reactions = vec![
        ReactionRecord {
            id: "water_autoprotolysis".to_owned(),
            name: Some("Water autoprotolysis".to_owned()),
            lhs: species_terms(&[("H2O", 1.0)]),
            rhs: species_terms(&[("H+", 1.0), ("OH-", 1.0)]),
            source: phreeqc_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(water_reaction_note),
            metadata: None,
        },
        ReactionRecord {
            id: "hcl_association".to_owned(),
            name: Some("Aqueous HCl association".to_owned()),
            lhs: species_terms(&[("H+", 1.0), ("Cl-", 1.0)]),
            rhs: species_terms(&[("HCl", 1.0)]),
            source: phreeqc_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(hcl_reaction_note),
            metadata: None,
        },
        ReactionRecord {
            id: "acetic_acid_dissociation".to_owned(),
            name: Some("Acetic acid dissociation".to_owned()),
            lhs: species_terms(&[("CH3COOH", 1.0)]),
            rhs: species_terms(&[("H+", 1.0), ("CH3COO-", 1.0)]),
            source: chnosz_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(acetic_reaction_note),
            metadata: None,
        },
    ];

    let log_k_models = vec![
        EquilibriumLogKRecord {
            reaction: "water_autoprotolysis".to_owned(),
            model: water_log_k.model.clone(),
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(*water_line),
            note: Some(format!(
                "{}; source does not state a per-reaction validity temperature range; only 298.15 K is validated in M3. Values are copied unchanged from the source tokens.",
                water_log_k.note
            )),
            reaction_enthalpy: water_reaction_enthalpy,
        },
        EquilibriumLogKRecord {
            reaction: "hcl_association".to_owned(),
            model: hcl_log_k.model.clone(),
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(*hcl_line),
            note: Some(format!(
                "{}{}; source does not state a per-reaction validity temperature range; only 298.15 K is validated in M3. Values are copied unchanged from the source tokens.",
                hcl_log_k.note, hcl_precedence_note
            )),
            reaction_enthalpy: hcl_reaction_enthalpy,
        },
        EquilibriumLogKRecord {
            reaction: "acetic_acid_dissociation".to_owned(),
            model: Log10KModelRecord::Constant {
                log10_k: log10_k_acetic,
            },
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: chnosz_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(acetic_acid.source_line),
            note: Some(format!(
                "Derived log10 K = -Delta G0/(R T ln 10) at 298.15 K from CHNOSZ organic_aq.csv: G(CH3COOH,aq) = {acetic_acid_g} cal/mol (line {}), G(CH3COO-,aq) = {acetate_g} cal/mol (line {}), G(H+,aq) = 0 standard-state convention; Delta G0 = {delta_g_cal_per_mol} cal/mol; R = {GAS_CONSTANT_J_PER_MOL_K} J/(mol K), 1 cal = {THERMOCHEMICAL_CALORIE_J} J; result = {log10_k_acetic:.15}. Original source values are unchanged in the imported CSV; only 298.15 K is validated in M3 and CHNOSZ states no per-record uncertainty.",
                acetic_acid.source_line, acetate.source_line
            )),
            reaction_enthalpy: None,
        },
    ];

    let equilibrium = EquilibriumModel {
        id: "m3-aqueous-acid-base-davies-25c".to_owned(),
        name: "M3 aqueous acid/base model (water, HCl, NaOH, acetic acid; Davies, 25 C)".to_owned(),
        solvent_species: "H2O".to_owned(),
        solvent_molar_mass: EquilibriumValue {
            value: water_molar_mass_kg_per_mol,
            unit: Unit::KilogramPerMole,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::NotApplicable {
                reason: "Molar mass of H2O is treated as temperature independent for this calculation."
                    .to_owned(),
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(format!(
                "Computed as 2*H gfw + O gfw from phreeqc.dat master-species records H={h_gfw} g/mol (line {h_line}) and O={o_gfw} g/mol (line {o_line}); upstream source records carry accuracy unknown and no uncertainty."
            )),
        },
        basis_species: vec![
            "H2O".to_owned(),
            "H+".to_owned(),
            "Cl-".to_owned(),
            "Na+".to_owned(),
            "CH3COOH".to_owned(),
        ],
        activity_model: iapws_davies_model(
            &assumptions_id,
            (REFERENCE_TEMPERATURE_K, REFERENCE_TEMPERATURE_K),
            "Davies activity model with source-derived IAPWS A(T) (IAPWS SR6-08(2011) liquid-water density at 0.1 MPa + IAPWS R8-97 static dielectric constant); this curated M3 pack remains restricted to its declared 298.15 K range because the curated logK/source records are validated at 298.15 K.",
        ),
        water_activity_model: WaterActivityModelRecord::IdealMoleFraction,
        log_k_models,
        phases: Vec::new(),
        gases: Vec::new(),
        redox_couples: Vec::new(),
        solvent_heat_capacity: None,
        species_components: BTreeMap::new(),
        standard_state_note: "Aqueous solute standard state: hypothetical ideal 1 mol/kg at 1 bar; water activity: ideal mole-fraction x_w; pH = -log10(a_H+); T = 298.15 K only in M3 because the curated source logK records declare 298.15 K ranges; Davies A(T) itself is available from IAPWS water properties within its declared range."
            .to_owned(),
        note: Some(
            "Acetic acid/acetate thermodynamics come from CHNOSZ v2.3.0 OBIGT organic_aq.csv (Shock, 1995); the dissociation log10 K is derived explicitly from the source Gibbs energies. PHREEQC and CHNOSZ-derived records retain accuracy unknown because the upstream files supply no per-record accuracy labels."
                .to_owned(),
        ),
    };

    let transformation = source_pack
        .transformations
        .iter()
        .find(|record| record.source == phreeqc_source_id)
        .ok_or_else(|| {
            "source pack has no transformation record for the PHREEQC source".to_owned()
        })?
        .clone();
    let phreeqc_curation = TransformationRecord {
        source: phreeqc_source_id.clone(),
        input_file: transformation.input_file.clone(),
        input_sha256: transformation.input_sha256.clone(),
        method: "DamaLab M3 PHREEQC aqueous curation v1".to_owned(),
        reason: "Select specific phreeqc.dat species/reactions (water autoprotolysis, HCl association, Na+ spectator) into a validated solver-ready aqueous equilibrium model at 298.15 K; source values are parsed without changing them and source lines are retained."
            .to_owned(),
        original_retained: true,
    };
    let chnosz_curation = TransformationRecord {
        source: chnosz_source_id.clone(),
        input_file: "organic_aq.csv".to_owned(),
        input_sha256: chnosz_csv_hash,
        method: "DamaLab M3 CHNOSZ OBIGT curation v1".to_owned(),
        reason: "Select aqueous acetic acid and acetate from the unmodified CHNOSZ organic_aq.csv and derive acetic-acid dissociation log10 K from their source Gibbs energies with explicit standard-state convention and source lines; the original CSV is retained."
            .to_owned(),
        original_retained: true,
    };

    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "damalab-m3-aqueous-davies-25c".to_owned(),
            name: "DamaLab M3 curated aqueous acid/base model (25 C)".to_owned(),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(
                "Generated solver-ready curation of specific USGS phreeqc.dat records (water autoprotolysis, HCl association, Na+ spectator), CHNOSZ v2.3.0 acetic acid/acetate records (Shock, 1995), and explicit DamaLab model assumptions. Source licences and attribution are preserved separately."
                    .to_owned(),
            ),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources: vec![phreeqc_source, chnosz_source, assumptions_source],
        elements: Vec::new(),
        species,
        reactions,
        source_models: Vec::new(),
        transformations: vec![phreeqc_curation, chnosz_curation],
        equilibrium: Some(equilibrium),
        kinetics: None,
        gas_equilibrium: None,
        model_selection: None,
    };
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(format!("curated pack failed validation:\n{report}"))
    }
}

fn find_chnosz_species<'a>(
    records: &'a [ChnoszAqueousSpecies],
    name: &str,
    expected_formula: &str,
    expected_charge: f64,
) -> Result<&'a ChnoszAqueousSpecies, String> {
    let matches: Vec<&ChnoszAqueousSpecies> = records
        .iter()
        .filter(|record| record.name == name)
        .collect();
    let record = match matches.as_slice() {
        [single] => *single,
        [] => {
            return Err(format!(
                "CHNOSZ organic_aq.csv does not contain required species `{name}`"
            ));
        }
        _ => {
            return Err(format!(
                "CHNOSZ organic_aq.csv contains multiple species named `{name}`"
            ));
        }
    };
    if record.state != "aq" {
        return Err(format!(
            "CHNOSZ species `{name}` must have state aq, found `{}`",
            record.state
        ));
    }
    if record.formula != expected_formula {
        return Err(format!(
            "CHNOSZ species `{name}` has formula `{}`, expected `{expected_formula}`",
            record.formula
        ));
    }
    let charge = record
        .numeric("z.T")
        .ok_or_else(|| format!("CHNOSZ species `{name}` has no numeric z.T charge"))?;
    if (charge - expected_charge).abs() > 1.0e-12 {
        return Err(format!(
            "CHNOSZ species `{name}` has charge {charge}, expected {expected_charge}"
        ));
    }
    Ok(record)
}

/// Build the M4 Ag/AgCl precipitation model from the approved source-faithful
/// `wateq4f.dat` pack.
///
/// Selected species are aqueous H+/OH-, Ag+, Na+, Cl-, NO3-, silver-chloride
/// and silver-nitrate/hydroxide complexes, plus the Cerargyrite (AgCl) pure
/// solid phase. Source `-gamma` parameters are deliberately not used: the
/// curated M4 solver applies the declared Davies activity model to all ions,
/// and this choice is recorded in the notes.
pub fn curate_m4_agcl_pack(source_pack: &DataPack) -> Result<DataPack, String> {
    let report = validate_pack(source_pack);
    if !report.is_ok() {
        return Err(format!("source pack is invalid:\n{report}"));
    }
    if source_pack.pack.origin != Origin::Generated {
        return Err("source pack must be a generated source-model pack".to_owned());
    }
    let water_record = find_phreeqc_species(source_pack, "H2O = OH- + H+")?;
    let (phreeqc_source_id, water_line, _water_options) = match water_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => (source.clone(), *source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC species record".to_owned()),
    };
    let phreeqc_source = source_pack
        .sources
        .iter()
        .find(|source| source.id == phreeqc_source_id)
        .cloned()
        .ok_or_else(|| format!("source `{phreeqc_source_id}` is missing from source pack"))?;
    if phreeqc_source.origin != Origin::Imported {
        return Err("selected PHREEQC source must be an imported source".to_owned());
    }

    let species_source_lines = |reaction: &str| -> Result<u32, String> {
        match find_phreeqc_species(source_pack, reaction)? {
            SourceModelRecord::PhreeqcSpecies { source_line, .. } => Ok(*source_line),
            _ => Err("internal curation error: expected a PHREEQC species record".to_owned()),
        }
    };
    let ag_line = species_source_lines("Ag+ = Ag+")?;
    let na_line = species_source_lines("Na+ = Na+")?;
    let cl_line = species_source_lines("Cl- = Cl-")?;
    let no3_line = species_source_lines("NO3- = NO3-")?;
    let (h_gfw, h_line) = find_master_gfw(source_pack, "H", "H+")?;
    let (o_gfw, o_line) = find_master_gfw(source_pack, "O", "H2O")?;
    let water_molar_mass_kg_per_mol = (2.0 * h_gfw + o_gfw) * 1.0e-3;

    let assumptions_id = "damalab-m4-model-assumptions".to_owned();
    let assumptions_source = Source {
        id: assumptions_id.clone(),
        title: "DamaLab M4 model assumptions (project specification, not an imported dataset)"
            .to_owned(),
        version: "m4-1".to_owned(),
        licence: "GPL-3.0-or-later".to_owned(),
        accessed: "2026-12-28".to_owned(),
        origin: Origin::Generated,
        reference: "DamaLab Build Specification (2026-12-28), Science requirements: Activity (Davies equation, A about 0.509 at 25 C, warn above 0.5 mol/kg) and Equilibrium (pure solid unit activity, 1 bar reference)."
            .to_owned(),
        attribution: "DamaLab project model assumptions; no third-party dataset values are contained in this source entry."
            .to_owned(),
        upstream_version: Some("m4-1".to_owned()),
        dataset_id: None,
        url: None,
        notes: Some(
            "Used for model-assumption parameters only; imported PHREEQC data retain their own source, licence, and accuracy labels. Source PHREEQC -gamma parameters are not used; Davies is applied to all ions."
                .to_owned(),
        ),
    };

    let species = vec![
        aqueous_species(
            "H2O",
            "Water",
            "H2O",
            0,
            &format!(
                "PHREEQC wateq4f.dat master species for O (line {o_line}) and solvent H2O (PHREEQC master H line {h_line})."
            ),
        ),
        aqueous_species(
            "H+",
            "Hydrogen ion",
            "H",
            1,
            &format!("PHREEQC wateq4f.dat master species H+ line {h_line}; pH = -log10(a_H+)."),
        ),
        aqueous_species(
            "OH-",
            "Hydroxide ion",
            "OH",
            -1,
            &format!("PHREEQC wateq4f.dat water autoprotolysis product line {water_line}."),
        ),
        aqueous_species(
            "Ag+",
            "Silver ion",
            "Ag",
            1,
            &format!(
                "PHREEQC wateq4f.dat solution species Ag+ line {ag_line}; Davies activity applied."
            ),
        ),
        aqueous_species(
            "Na+",
            "Sodium ion",
            "Na",
            1,
            &format!(
                "PHREEQC wateq4f.dat solution species Na+ line {na_line}; source -gamma (4, 0.075) not used; Davies applied."
            ),
        ),
        aqueous_species(
            "Cl-",
            "Chloride ion",
            "Cl",
            -1,
            &format!(
                "PHREEQC wateq4f.dat solution species Cl- line {cl_line}; source -gamma (3.5, 0.015) not used; Davies applied."
            ),
        ),
        aqueous_species(
            "NO3-",
            "Nitrate ion",
            "NO3",
            -1,
            &format!(
                "PHREEQC wateq4f.dat solution species NO3- line {no3_line}; source -gamma (3, 0) not used; Davies applied."
            ),
        ),
        aqueous_species(
            "AgCl(aq)",
            "Silver chloride (aqueous)",
            "AgCl",
            0,
            "PHREEQC wateq4f.dat reaction Ag+ + Cl- = AgCl; neutral aqueous complex.",
        ),
        aqueous_species(
            "AgCl2-",
            "Dichloroargentate(I)",
            "AgCl2",
            -1,
            "PHREEQC wateq4f.dat reaction Ag+ + 2 Cl- = AgCl2-.",
        ),
        aqueous_species(
            "AgCl3-2",
            "Trichloroargentate(I)",
            "AgCl3",
            -2,
            "PHREEQC wateq4f.dat reaction Ag+ + 3 Cl- = AgCl3-2.",
        ),
        aqueous_species(
            "AgCl4-3",
            "Tetrachloroargentate(I)",
            "AgCl4",
            -3,
            "PHREEQC wateq4f.dat reaction Ag+ + 4 Cl- = AgCl4-3.",
        ),
        aqueous_species(
            "AgNO3",
            "Silver nitrate (aqueous)",
            "AgNO3",
            0,
            "PHREEQC wateq4f.dat reaction Ag+ + NO3- = AgNO3.",
        ),
        aqueous_species(
            "AgOH",
            "Silver hydroxide (aqueous)",
            "AgOH",
            0,
            "PHREEQC wateq4f.dat reaction Ag+ + H2O = AgOH + H+.",
        ),
        aqueous_species(
            "Ag(OH)2-",
            "Silver dihydroxide anion",
            "Ag(OH)2",
            -1,
            "PHREEQC wateq4f.dat reaction Ag+ + 2 H2O = Ag(OH)2- + 2 H+.",
        ),
    ];

    let species_terms = |items: &[(&str, f64)]| -> Vec<StoichiometricTerm> {
        items
            .iter()
            .map(|(id, coefficient)| StoichiometricTerm {
                species: (*id).to_owned(),
                coefficient: *coefficient,
            })
            .collect()
    };

    #[allow(clippy::type_complexity)]
    let reaction_specs: [(&str, &str, &[(&str, f64)], &[(&str, f64)], &str); 8] = [
        (
            "water_autoprotolysis",
            "Water autoprotolysis",
            &[("H2O", 1.0)],
            &[("H+", 1.0), ("OH-", 1.0)],
            "H2O = OH- + H+",
        ),
        (
            "agcl_aqueous",
            "Aqueous silver chloride complex",
            &[("Ag+", 1.0), ("Cl-", 1.0)],
            &[("AgCl(aq)", 1.0)],
            "Ag+ + Cl- = AgCl",
        ),
        (
            "agcl2_aqueous",
            "Dichloroargentate(I) formation",
            &[("Ag+", 1.0), ("Cl-", 2.0)],
            &[("AgCl2-", 1.0)],
            "Ag+ + 2 Cl- = AgCl2-",
        ),
        (
            "agcl3_aqueous",
            "Trichloroargentate(I) formation",
            &[("Ag+", 1.0), ("Cl-", 3.0)],
            &[("AgCl3-2", 1.0)],
            "Ag+ + 3 Cl- = AgCl3-2",
        ),
        (
            "agcl4_aqueous",
            "Tetrachloroargentate(I) formation",
            &[("Ag+", 1.0), ("Cl-", 4.0)],
            &[("AgCl4-3", 1.0)],
            "Ag+ + 4 Cl- = AgCl4-3",
        ),
        (
            "agno3_aqueous",
            "Aqueous silver nitrate complex",
            &[("Ag+", 1.0), ("NO3-", 1.0)],
            &[("AgNO3", 1.0)],
            "Ag+ + NO3- = AgNO3",
        ),
        (
            "agoh_aqueous",
            "Silver hydroxide formation",
            &[("Ag+", 1.0), ("H2O", 1.0)],
            &[("AgOH", 1.0), ("H+", 1.0)],
            "Ag+ + H2O = AgOH + H+",
        ),
        (
            "agoh2_aqueous",
            "Silver dihydroxide anion formation",
            &[("Ag+", 1.0), ("H2O", 2.0)],
            &[("Ag(OH)2-", 1.0), ("H+", 2.0)],
            "Ag+ + 2 H2O = Ag(OH)2- + 2 H+",
        ),
    ];

    let mut reactions = Vec::with_capacity(reaction_specs.len());
    let mut log_k_models = Vec::with_capacity(reaction_specs.len());
    for (id, name, lhs, rhs, source_reaction) in reaction_specs {
        let record = find_phreeqc_species(source_pack, source_reaction)?;
        let (source, line, options) = match record {
            SourceModelRecord::PhreeqcSpecies {
                source,
                source_line,
                options,
                ..
            } => (source, *source_line, options),
            _ => {
                return Err("internal curation error: expected a PHREEQC species record".to_owned());
            }
        };
        if source != &phreeqc_source_id {
            return Err("selected PHREEQC records come from different sources".to_owned());
        }
        let selected = selected_log_k(options, source_reaction)?;
        let note = format!(
            "PHREEQC wateq4f.dat line {line}: {}; source reaction `{source_reaction}`. Source -gamma parameters (if any) are not used; Davies is applied.",
            selected.note
        );
        reactions.push(ReactionRecord {
            id: id.to_owned(),
            name: Some(name.to_owned()),
            lhs: species_terms(lhs),
            rhs: species_terms(rhs),
            source: phreeqc_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(note),
            metadata: None,
        });
        log_k_models.push(EquilibriumLogKRecord {
            reaction: id.to_owned(),
            model: selected.model,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(line),
            note: Some(format!(
                "{}; only 298.15 K is validated in M4 precipitation stage and source lacks per-record uncertainty.",
                selected.note
            )),
            reaction_enthalpy: None,
        });
    }

    let phase_record = {
        let matches: Vec<&SourceModelRecord> = source_pack
            .source_models
            .iter()
            .filter(|record| match record {
                SourceModelRecord::PhreeqcPhase { name, reaction, .. } => {
                    name.starts_with("Cerargyrite") && reaction == "AgCl = Ag+ + Cl-"
                }
                _ => false,
            })
            .collect();
        match matches.as_slice() {
            [single] => *single,
            [] => {
                return Err(
                    "source pack does not contain the wateq4f Cerargyrite (AgCl) phase".to_owned(),
                );
            }
            _ => {
                return Err("source pack contains multiple Cerargyrite (AgCl) records".to_owned());
            }
        }
    };
    let (phase_source_name, phase_line, phase_options) = match phase_record {
        SourceModelRecord::PhreeqcPhase {
            name,
            source_line,
            options,
            ..
        } => (name.clone(), *source_line, options),
        _ => {
            return Err("internal curation error: expected a PHREEQC phase record".to_owned());
        }
    };
    let phase_log_k = selected_log_k(phase_options, "AgCl = Ag+ + Cl-")?;
    let phase_id = "cerargyrite".to_owned();
    let phase = EquilibriumPhaseRecord {
        id: phase_id.clone(),
        name: "Cerargyrite (AgCl)".to_owned(),
        formula: "AgCl".to_owned(),
        lhs: Vec::new(),
        rhs: species_terms(&[("Ag+", 1.0), ("Cl-", 1.0)]),
        model: phase_log_k.model,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: REFERENCE_TEMPERATURE_K,
            max_k: REFERENCE_TEMPERATURE_K,
        },
        source: phreeqc_source_id.clone(),
        accuracy: AccuracyLabel::Unknown,
        source_line: Some(phase_line),
        note: Some(format!(
            "PHREEQC wateq4f.dat phase `{phase_source_name}` line {phase_line}: AgCl(s) = Ag+ + Cl-; {}; pure solid unit activity; only 298.15 K is validated.",
            phase_log_k.note
        )),
        reaction_enthalpy: None,
    };

    let equilibrium = EquilibriumModel {
        id: "m4-agcl-davies-25c".to_owned(),
        name: "M4 Ag/AgCl precipitation model (Davies, 25 C)".to_owned(),
        solvent_species: "H2O".to_owned(),
        solvent_molar_mass: EquilibriumValue {
            value: water_molar_mass_kg_per_mol,
            unit: Unit::KilogramPerMole,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::NotApplicable {
                reason: "Molar mass of H2O is treated as temperature independent for this calculation."
                    .to_owned(),
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(format!(
                "Computed as 2*H gfw + O gfw from wateq4f.dat master-species records H={h_gfw} g/mol (line {h_line}) and O={o_gfw} g/mol (line {o_line}); upstream records carry accuracy unknown."
            )),
        },
        basis_species: vec![
            "H2O".to_owned(),
            "H+".to_owned(),
            "Ag+".to_owned(),
            "Na+".to_owned(),
            "Cl-".to_owned(),
            "NO3-".to_owned(),
        ],
        activity_model: iapws_davies_model(
            &assumptions_id,
            (REFERENCE_TEMPERATURE_K, REFERENCE_TEMPERATURE_K),
            "Davies activity model with source-derived IAPWS A(T) (IAPWS SR6-08(2011) liquid-water density at 0.1 MPa + IAPWS R8-97 static dielectric constant); upstream wateq4f -gamma parameters are retained in raw data but not used. This curated pack remains restricted to its declared 298.15 K range because the curated logK/source records are validated at 298.15 K.",
        ),
        water_activity_model: WaterActivityModelRecord::IdealMoleFraction,
        log_k_models,
        phases: vec![phase],
        gases: Vec::new(),
        redox_couples: Vec::new(),
        solvent_heat_capacity: None,
        species_components: BTreeMap::new(),
        standard_state_note: "Aqueous solute standard state: hypothetical ideal 1 mol/kg at 1 bar; water activity: ideal mole-fraction x_w; pure solid phases have unit activity with SI = log10(IAP/K); pH = -log10(a_H+); T = 298.15 K only in this M4 precipitation stage (curated logK/source ranges are 298.15 K)."
            .to_owned(),
        note: Some(
            "Selected wateq4f.dat aqueous Ag/Na/Cl/NO3/OH species and Cerargyrite (AgCl) phase. Source -gamma parameters are not used (Davies for all ions). Gases, redox and heat are not in this precipitation stage."
                .to_owned(),
        ),
    };

    let transformation = source_pack
        .transformations
        .iter()
        .find(|record| record.source == phreeqc_source_id)
        .ok_or_else(|| {
            "source pack has no transformation record for the PHREEQC source".to_owned()
        })?
        .clone();
    let curation_transformation = TransformationRecord {
        source: phreeqc_source_id.clone(),
        input_file: transformation.input_file.clone(),
        input_sha256: transformation.input_sha256.clone(),
        method: "DamaLab M4 PHREEQC Ag/AgCl curation v1".to_owned(),
        reason: "Select wateq4f.dat aqueous Ag/AgCl/AgNO3/Na/Cl/NO3/OH species and the Cerargyrite (AgCl) pure phase into a validated solver-ready precipitation model at 298.15 K; source values are copied unchanged and source lines are retained."
            .to_owned(),
        original_retained: true,
    };

    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "damalab-m4-agcl-davies-25c".to_owned(),
            name: "DamaLab M4 Ag/AgCl precipitation model (25 C)".to_owned(),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(
                "Generated solver-ready precipitation model selecting approved wateq4f.dat silver/chloride/nitrate species and the Cerargyrite (AgCl) phase, with explicit DamaLab model assumptions. This is the M4 precipitation stage; gases, redox and heat are not included."
                    .to_owned(),
            ),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources: vec![phreeqc_source, assumptions_source],
        elements: Vec::new(),
        species,
        reactions,
        source_models: Vec::new(),
        transformations: vec![curation_transformation],
        equilibrium: Some(equilibrium),
        kinetics: None,
        gas_equilibrium: None,
        model_selection: None,
    };
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(format!("curated M4 pack failed validation:\n{report}"))
    }
}

/// Build the M4 CO2 gas-equilibrium model from the approved source-faithful
/// `phreeqc.dat` pack and the approved NASA CEA `thermo.inp` pack (for the
/// H2O(L) heat capacity used in heat estimates).
pub fn curate_m4_co2_gas_pack(
    source_pack: &DataPack,
    nasa_thermo_pack: &DataPack,
) -> Result<DataPack, String> {
    let report = validate_pack(source_pack);
    if !report.is_ok() {
        return Err(format!("source pack is invalid:\n{report}"));
    }
    if source_pack.pack.origin != Origin::Generated {
        return Err("source pack must be a generated source-model pack".to_owned());
    }
    let (solvent_heat_capacity, nasa_source, nasa_transformation) =
        nasa_water_liquid_heat_capacity(nasa_thermo_pack)?;
    let water_record = find_phreeqc_species(source_pack, "H2O = OH- + H+")?;
    let (phreeqc_source_id, water_line, _water_options) = match water_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => (source.clone(), *source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC species record".to_owned()),
    };
    let phreeqc_source = source_pack
        .sources
        .iter()
        .find(|source| source.id == phreeqc_source_id)
        .cloned()
        .ok_or_else(|| format!("source `{phreeqc_source_id}` is missing from source pack"))?;
    if phreeqc_source.origin != Origin::Imported {
        return Err("selected PHREEQC source must be an imported source".to_owned());
    }
    let species_line = |reaction: &str| -> Result<u32, String> {
        match find_phreeqc_species(source_pack, reaction)? {
            SourceModelRecord::PhreeqcSpecies { source_line, .. } => Ok(*source_line),
            _ => Err("internal curation error: expected a PHREEQC species record".to_owned()),
        }
    };
    let bicarbonate_line = species_line("CO3-2 + H+ = HCO3-")?;
    let co2_line = species_line("CO3-2 + 2 H+ = CO2 + H2O")?;
    let (h_gfw, h_line) = find_master_gfw(source_pack, "H", "H+")?;
    let (o_gfw, o_line) = find_master_gfw(source_pack, "O", "H2O")?;
    let water_molar_mass_kg_per_mol = (2.0 * h_gfw + o_gfw) * 1.0e-3;

    let assumptions_id = "damalab-m4-model-assumptions".to_owned();
    let assumptions_source = Source {
        id: assumptions_id.clone(),
        title: "DamaLab M4 model assumptions (project specification, not an imported dataset)"
            .to_owned(),
        version: "m4-1".to_owned(),
        licence: "GPL-3.0-or-later".to_owned(),
        accessed: "2026-12-28".to_owned(),
        origin: Origin::Generated,
        reference: "DamaLab Build Specification (2026-12-28), Science requirements: Activity (Davies equation, A about 0.509 at 25 C, warn above 0.5 mol/kg), Equilibrium (ideal dilute standard state) and gas release."
            .to_owned(),
        attribution: "DamaLab project model assumptions; no third-party dataset values are contained in this source entry."
            .to_owned(),
        upstream_version: Some("m4-1".to_owned()),
        dataset_id: None,
        url: None,
        notes: Some(
            "Gas phase is treated as an ideal gas in a fixed-volume headspace with fugacity p/(1 bar); water vapour and Peng-Robinson nonideality are not included."
                .to_owned(),
        ),
    };

    let species = vec![
        aqueous_species(
            "H2O",
            "Water",
            "H2O",
            0,
            &format!(
                "PHREEQC master species for O (line {o_line}) and solvent H2O (master H line {h_line})."
            ),
        ),
        aqueous_species(
            "H+",
            "Hydrogen ion",
            "H",
            1,
            &format!("PHREEQC master species H+ line {h_line}; pH = -log10(a_H+)."),
        ),
        aqueous_species(
            "OH-",
            "Hydroxide ion",
            "OH",
            -1,
            &format!("PHREEQC water autoprotolysis product line {water_line}."),
        ),
        aqueous_species(
            "CO2(aq)",
            "Carbon dioxide (aqueous)",
            "CO2",
            0,
            &format!("PHREEQC carbon species CO2 line {co2_line}."),
        ),
        aqueous_species(
            "HCO3-",
            "Bicarbonate ion",
            "HCO3",
            -1,
            &format!("PHREEQC carbon species HCO3- line {bicarbonate_line}."),
        ),
        aqueous_species(
            "CO3-2",
            "Carbonate ion",
            "CO3",
            -2,
            "PHREEQC master species CO3-2 for C(4); basis species for carbonate equilibria.",
        ),
    ];
    let species_terms = |items: &[(&str, f64)]| -> Vec<StoichiometricTerm> {
        items
            .iter()
            .map(|(id, coefficient)| StoichiometricTerm {
                species: (*id).to_owned(),
                coefficient: *coefficient,
            })
            .collect()
    };

    type ReactionSpec<'a> = (
        &'a str,
        &'a str,
        &'a [(&'a str, f64)],
        &'a [(&'a str, f64)],
        &'a str,
    );
    let reaction_specs: [ReactionSpec<'_>; 3] = [
        (
            "water_autoprotolysis",
            "Water autoprotolysis",
            &[("H2O", 1.0)],
            &[("H+", 1.0), ("OH-", 1.0)],
            "H2O = OH- + H+",
        ),
        (
            "bicarbonate_formation",
            "Bicarbonate formation",
            &[("CO3-2", 1.0), ("H+", 1.0)],
            &[("HCO3-", 1.0)],
            "CO3-2 + H+ = HCO3-",
        ),
        (
            "co2_formation",
            "Aqueous CO2 formation",
            &[("CO3-2", 1.0), ("H+", 2.0)],
            &[("CO2(aq)", 1.0), ("H2O", 1.0)],
            "CO3-2 + 2 H+ = CO2 + H2O",
        ),
    ];
    let mut reactions = Vec::with_capacity(reaction_specs.len());
    let mut log_k_models = Vec::with_capacity(reaction_specs.len());
    for (id, name, lhs, rhs, source_reaction) in reaction_specs {
        let record = find_phreeqc_species(source_pack, source_reaction)?;
        let (source, line, options) = match record {
            SourceModelRecord::PhreeqcSpecies {
                source,
                source_line,
                options,
                ..
            } => (source, *source_line, options),
            _ => {
                return Err("internal curation error: expected a PHREEQC species record".to_owned());
            }
        };
        if source != &phreeqc_source_id {
            return Err("selected PHREEQC records come from different sources".to_owned());
        }
        let selected = selected_log_k(options, source_reaction)?;
        let reaction_enthalpy = phreeqc_reaction_enthalpy(
            options,
            source_reaction,
            &phreeqc_source_id,
            line,
            &selected.model,
        )?;
        let note = format!(
            "PHREEQC phreeqc.dat line {line}: {}; source reaction `{source_reaction}`.",
            selected.note
        );
        reactions.push(ReactionRecord {
            id: id.to_owned(),
            name: Some(name.to_owned()),
            lhs: species_terms(lhs),
            rhs: species_terms(rhs),
            source: phreeqc_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(note),
            metadata: None,
        });
        log_k_models.push(EquilibriumLogKRecord {
            reaction: id.to_owned(),
            model: selected.model,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(line),
            note: Some(format!(
                "{}; only 298.15 K validated in this M4 gas stage.",
                selected.note
            )),
            reaction_enthalpy,
        });
    }

    let gas_record = {
        let matches: Vec<&SourceModelRecord> = source_pack
            .source_models
            .iter()
            .filter(|record| match record {
                SourceModelRecord::PhreeqcPhase { name, reaction, .. } => {
                    name == "CO2(g)" && reaction == "CO2 = CO2"
                }
                _ => false,
            })
            .collect();
        match matches.as_slice() {
            [single] => *single,
            [] => return Err("source pack does not contain the CO2(g) phase".to_owned()),
            _ => return Err("source pack contains multiple CO2(g) phases".to_owned()),
        }
    };
    let (gas_name, gas_line, gas_options) = match gas_record {
        SourceModelRecord::PhreeqcPhase {
            name,
            source_line,
            options,
            ..
        } => (name.clone(), *source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC phase record".to_owned()),
    };
    let gas_log_k = selected_log_k(gas_options, "CO2(g) = CO2(aq)")?;
    let gas_model_bar = phreeqc_gas_log_k_to_bar(&gas_log_k.model)?;
    let gas_reaction_enthalpy = phreeqc_reaction_enthalpy(
        gas_options,
        "CO2(g) = CO2(aq)",
        &phreeqc_source_id,
        gas_line,
        &gas_log_k.model,
    )?;
    let gases = vec![EquilibriumGasRecord {
        id: "co2_gas".to_owned(),
        name: "Carbon dioxide (g)".to_owned(),
        formula: "CO2".to_owned(),
        lhs: Vec::new(),
        rhs: species_terms(&[("CO2(aq)", 1.0)]),
        model: gas_model_bar,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: REFERENCE_TEMPERATURE_K,
            max_k: REFERENCE_TEMPERATURE_K,
        },
        source: phreeqc_source_id.clone(),
        accuracy: AccuracyLabel::Unknown,
        source_line: Some(gas_line),
        note: Some(format!(
            "PHREEQC phreeqc.dat phase `{gas_name}` line {gas_line}: CO2(g) = CO2(aq); {}. {} Ideal gas f = p/(1 bar) in fixed-volume headspace; source Peng-Robinson parameters (t_c, p_c, omega) are not used; only 298.15 K validated.",
            gas_log_k.note, PHREEQC_GAS_STANDARD_STATE_NOTE
        )),
        reaction_enthalpy: gas_reaction_enthalpy,
    }];

    let equilibrium = EquilibriumModel {
        id: "m4-co2-gas-davies-25c".to_owned(),
        name: "M4 CO2 gas/aqueous model (Davies, ideal gas, 25 C)".to_owned(),
        solvent_species: "H2O".to_owned(),
        solvent_molar_mass: EquilibriumValue {
            value: water_molar_mass_kg_per_mol,
            unit: Unit::KilogramPerMole,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::NotApplicable {
                reason: "Molar mass of H2O is treated as temperature independent for this calculation."
                    .to_owned(),
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(format!(
                "Computed as 2*H gfw + O gfw from phreeqc.dat master-species records H={h_gfw} g/mol (line {h_line}) and O={o_gfw} g/mol (line {o_line})."
            )),
        },
        basis_species: vec!["H2O".to_owned(), "H+".to_owned(), "CO3-2".to_owned()],
        activity_model: iapws_davies_model(
            &assumptions_id,
            (REFERENCE_TEMPERATURE_K, REFERENCE_TEMPERATURE_K),
            "Davies activity model with source-derived IAPWS A(T) (IAPWS SR6-08(2011) liquid-water density at 0.1 MPa + IAPWS R8-97 static dielectric constant); this curated CO2 gas/headspace pack remains restricted to its declared 298.15 K range because the curated logK/source records are validated at 298.15 K.",
        ),
        water_activity_model: WaterActivityModelRecord::IdealMoleFraction,
        log_k_models,
        phases: Vec::new(),
        gases,
        redox_couples: Vec::new(),
        solvent_heat_capacity: Some(solvent_heat_capacity),
        species_components: BTreeMap::new(),
        standard_state_note: "Aqueous solute standard state: hypothetical ideal 1 mol/kg at 1 bar; water activity: ideal mole-fraction x_w; ideal gas fugacity f = p/(1 bar) in a fixed-volume headspace; pH = -log10(a_H+); T = 298.15 K only in this M4 gas stage (curated logK/source ranges are 298.15 K)."
            .to_owned(),
        note: Some(
            "Selected phreeqc.dat carbonate species and CO2(g); gas phase uses ideal gas law (no Peng-Robinson, no water vapour) and fixed headspace volume. Reaction enthalpies are retained from PHREEQC -delta_h or derived from the PHREEQC analytical logK expression; solvent H2O(L) molar heat capacity is evaluated from NASA CEA thermo.inp at 298.15 K."
                .to_owned(),
        ),
    };

    let transformation = source_pack
        .transformations
        .iter()
        .find(|record| record.source == phreeqc_source_id)
        .ok_or_else(|| {
            "source pack has no transformation record for the PHREEQC source".to_owned()
        })?
        .clone();
    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "damalab-m4-co2-gas-davies-25c".to_owned(),
            name: "DamaLab M4 CO2 gas/aqueous model (25 C)".to_owned(),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(
                "Generated solver-ready CO2 gas/aqueous model selecting phreeqc.dat carbonate species and CO2(g), reaction enthalpies from PHREEQC source data, and NASA CEA H2O(L) solvent heat capacity, plus explicit ideal-gas and Davies assumptions."
                    .to_owned(),
            ),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources: vec![phreeqc_source, nasa_source, assumptions_source],
        elements: Vec::new(),
        species,
        reactions,
        source_models: Vec::new(),
        transformations: vec![
            TransformationRecord {
                source: phreeqc_source_id,
                input_file: transformation.input_file,
                input_sha256: transformation.input_sha256,
                method: "DamaLab M4 PHREEQC CO2 gas curation v1".to_owned(),
                reason: "Select phreeqc.dat carbonate aqueous species and CO2(g) phase into a validated solver-ready fixed-volume gas-equilibrium model at 298.15 K; source values unchanged and source lines retained."
                    .to_owned(),
                original_retained: true,
            },
            TransformationRecord {
                source: nasa_transformation.source,
                input_file: nasa_transformation.input_file,
                input_sha256: nasa_transformation.input_sha256,
                method: "DamaLab M4 NASA CEA H2O(L) heat-capacity evaluation v1".to_owned(),
                reason: "Select the NASA CEA thermo.inp H2O(L) polynomial interval and evaluate molar heat capacity at 298.15 K for solvent heat-capacity estimates; source coefficients remain unchanged in the source-faithful pack and source line is retained."
                    .to_owned(),
                original_retained: true,
            },
        ],
        equilibrium: Some(equilibrium),
        kinetics: None,
        gas_equilibrium: None,
        model_selection: None,
    };
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(format!(
            "curated M4 CO2 gas pack failed validation:\n{report}"
        ))
    }
}

/// Build the M4 Fe/O2 redox-equilibrium model from the approved source-faithful
/// `phreeqc.dat` pack.
///
/// The closed-system Fe(III)/Fe(II) couple is linked to O2(aq)/H2O through a
/// balanced reaction derived from PHREEQC lines 520 and 218 (no electron
/// species is introduced into the element/charge balance). Nitrogen, sulfur,
/// and carbon redox couples are explicitly disabled with visible notes.
pub fn curate_m4_fe_o2_redox_pack(source_pack: &DataPack) -> Result<DataPack, String> {
    let report = validate_pack(source_pack);
    if !report.is_ok() {
        return Err(format!("source pack is invalid:\n{report}"));
    }
    if source_pack.pack.origin != Origin::Generated {
        return Err("source pack must be a generated source-model pack".to_owned());
    }
    let water_record = find_phreeqc_species(source_pack, "H2O = OH- + H+")?;
    let (phreeqc_source_id, _water_line, _water_options) = match water_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => (source.clone(), *source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC species record".to_owned()),
    };
    let phreeqc_source = source_pack
        .sources
        .iter()
        .find(|source| source.id == phreeqc_source_id)
        .cloned()
        .ok_or_else(|| format!("source `{phreeqc_source_id}` is missing from source pack"))?;
    if phreeqc_source.origin != Origin::Imported {
        return Err("selected PHREEQC source must be an imported source".to_owned());
    }
    let (h_gfw, h_line) = find_master_gfw(source_pack, "H", "H+")?;
    let (o_gfw, o_line) = find_master_gfw(source_pack, "O", "H2O")?;
    let water_molar_mass_kg_per_mol = (2.0 * h_gfw + o_gfw) * 1.0e-3;
    let cl_master_line = {
        let matches: Vec<u32> = source_pack
            .source_models
            .iter()
            .filter_map(|record| match record {
                SourceModelRecord::PhreeqcMasterSpecies {
                    section: PhreeqcMasterSection::Solution,
                    element,
                    species,
                    source_line,
                    ..
                } if element == "Cl" && species == "Cl-" => Some(*source_line),
                _ => None,
            })
            .collect();
        match matches.as_slice() {
            [single] => *single,
            [] => return Err("source pack has no PHREEQC Cl- master species".to_owned()),
            _ => return Err("source pack has multiple PHREEQC Cl- master species".to_owned()),
        }
    };

    let assumptions_id = "damalab-m4-model-assumptions".to_owned();
    let assumptions_source = Source {
        id: assumptions_id.clone(),
        title: "DamaLab M4 model assumptions (project specification, not an imported dataset)"
            .to_owned(),
        version: "m4-1".to_owned(),
        licence: "GPL-3.0-or-later".to_owned(),
        accessed: "2026-12-28".to_owned(),
        origin: Origin::Generated,
        reference: "DamaLab Build Specification (2026-12-28), Science requirements: Activity (Davies equation, A about 0.509 at 25 C, warn above 0.5 mol/kg), Equilibrium (ideal dilute standard state), gas release, and redox/disabled slow couples."
            .to_owned(),
        attribution: "DamaLab project model assumptions; no third-party dataset values are contained in this source entry."
            .to_owned(),
        upstream_version: Some("m4-1".to_owned()),
        dataset_id: None,
        url: None,
        notes: Some(
            "Aqueous activity uses Davies for all ions; fixed-volume gas uses ideal gas f = p/(1 bar) with no Peng-Robinson nonideality or water vapour; redox is equilibrium-only with no kinetic rates and timing Unknown."
                .to_owned(),
        ),
    };
    let policy_id = "damalab-m4-redox-policy".to_owned();
    let policy_source = Source {
        id: policy_id.clone(),
        title: "DamaLab M4 redox policy (project specification, not an imported dataset)"
            .to_owned(),
        version: "m4-1".to_owned(),
        licence: "GPL-3.0-or-later".to_owned(),
        accessed: "2026-12-28".to_owned(),
        origin: Origin::Generated,
        reference: "DamaLab Build Specification (2026-12-28), Time and heat: equilibrium alone has no time; rate laws require sourced Arrhenius parameters; slow redox couples must be markable as disabled with a visible note (for example dissolved N2 does not turn into nitrate)."
            .to_owned(),
        attribution: "DamaLab project redox policy; no third-party dataset values are contained in this source entry."
            .to_owned(),
        upstream_version: Some("m4-1".to_owned()),
        dataset_id: None,
        url: None,
        notes: Some(
            "Disabled couples are not enabled by balanced equations alone; no sourced kinetic rate law is included in M4, so equilibrium timing is Unknown."
                .to_owned(),
        ),
    };

    let species = vec![
        aqueous_species(
            "H2O",
            "Water",
            "H2O",
            0,
            &format!(
                "PHREEQC master species for O (line {o_line}) and solvent H2O (master H line {h_line})."
            ),
        ),
        aqueous_species(
            "H+",
            "Hydrogen ion",
            "H",
            1,
            &format!("PHREEQC master species H+ line {h_line}; pH = -log10(a_H+)."),
        ),
        aqueous_species(
            "OH-",
            "Hydroxide ion",
            "OH",
            -1,
            "PHREEQC water autoprotolysis product line 212.",
        ),
        aqueous_species(
            "O2(aq)",
            "Dissolved oxygen",
            "O2",
            0,
            "PHREEQC O(0) oxygen species O2 (master species O(0) line 19; aqueous redox reaction line 218).",
        ),
        aqueous_species(
            "Fe+2",
            "Iron(II) ion",
            "Fe",
            2,
            "PHREEQC Fe master species Fe+2 (master species line 24).",
        ),
        aqueous_species(
            "Fe+3",
            "Iron(III) ion",
            "Fe",
            3,
            "PHREEQC Fe(+3) master species (line 26); introduced through the derived Fe/O2/H2O reaction.",
        ),
        aqueous_species(
            "Cl-",
            "Chloride ion",
            "Cl",
            -1,
            &format!("PHREEQC Cl- master species line {cl_master_line}."),
        ),
        aqueous_species(
            "FeOH+",
            "Iron(II) monohydroxide",
            "FeOH",
            1,
            "PHREEQC species FeOH+ line 489.",
        ),
        aqueous_species(
            "Fe(OH)2",
            "Iron(II) dihydroxide (aqueous)",
            "Fe(OH)2",
            0,
            "PHREEQC species Fe(OH)2 line 539.",
        ),
        aqueous_species(
            "Fe(OH)3-",
            "Iron(II) trihydroxide anion",
            "Fe(OH)3",
            -1,
            "PHREEQC species Fe(OH)3- line 493.",
        ),
        aqueous_species(
            "FeCl+",
            "Iron(II) chloride complex",
            "FeCl",
            1,
            "PHREEQC species FeCl+ line 497.",
        ),
        aqueous_species(
            "FeOH+2",
            "Iron(III) monohydroxide",
            "FeOH",
            2,
            "PHREEQC species FeOH+2 line 524.",
        ),
        aqueous_species(
            "Fe(OH)2+",
            "Iron(III) dihydroxide cation",
            "Fe(OH)2",
            1,
            "PHREEQC species Fe(OH)2+ line 528.",
        ),
        aqueous_species(
            "Fe(OH)3",
            "Iron(III) trihydroxide (aqueous)",
            "Fe(OH)3",
            0,
            "PHREEQC species Fe(OH)3 line 532.",
        ),
        aqueous_species(
            "Fe(OH)4-",
            "Iron(III) tetrahydroxide anion",
            "Fe(OH)4",
            -1,
            "PHREEQC species Fe(OH)4- line 535.",
        ),
        aqueous_species(
            "Fe2(OH)2+4",
            "Iron(III) dihydroxo dimer",
            "Fe2(OH)2",
            4,
            "PHREEQC species Fe2(OH)2+4 line 542.",
        ),
        aqueous_species(
            "Fe3(OH)4+5",
            "Iron(III) tetrahydroxo trimer",
            "Fe3(OH)4",
            5,
            "PHREEQC species Fe3(OH)4+5 line 545.",
        ),
        aqueous_species(
            "FeCl+2",
            "Iron(III) monochloride complex",
            "FeCl",
            2,
            "PHREEQC species FeCl+2 line 548.",
        ),
        aqueous_species(
            "FeCl2+",
            "Iron(III) dichloride complex",
            "FeCl2",
            1,
            "PHREEQC species FeCl2+ line 552.",
        ),
        aqueous_species(
            "FeCl3",
            "Iron(III) trichloride complex",
            "FeCl3",
            0,
            "PHREEQC species FeCl3 line 555.",
        ),
    ];
    let species_terms = |items: &[(&str, f64)]| -> Vec<StoichiometricTerm> {
        items
            .iter()
            .map(|(id, coefficient)| StoichiometricTerm {
                species: (*id).to_owned(),
                coefficient: *coefficient,
            })
            .collect()
    };

    type ComplexSpec<'a> = (
        &'a str,
        &'a str,
        &'a [(&'a str, f64)],
        &'a [(&'a str, f64)],
        &'a str,
    );
    let complex_specs: [ComplexSpec<'_>; 13] = [
        (
            "fe2_hydrolysis_1",
            "Iron(II) first hydrolysis",
            &[("Fe+2", 1.0), ("H2O", 1.0)],
            &[("FeOH+", 1.0), ("H+", 1.0)],
            "Fe+2 + H2O = FeOH+ + H+",
        ),
        (
            "fe2_hydrolysis_2",
            "Iron(II) second hydrolysis",
            &[("Fe+2", 1.0), ("H2O", 2.0)],
            &[("Fe(OH)2", 1.0), ("H+", 2.0)],
            "Fe+2 + 2 H2O = Fe(OH)2 + 2 H+",
        ),
        (
            "fe2_hydrolysis_3",
            "Iron(II) third hydrolysis",
            &[("Fe+2", 1.0), ("H2O", 3.0)],
            &[("Fe(OH)3-", 1.0), ("H+", 3.0)],
            "Fe+2 + 3 H2O = Fe(OH)3- + 3 H+",
        ),
        (
            "fe2_chloride_1",
            "Iron(II) chloride complexation",
            &[("Fe+2", 1.0), ("Cl-", 1.0)],
            &[("FeCl+", 1.0)],
            "Fe+2 + Cl- = FeCl+",
        ),
        (
            "fe3_hydrolysis_1",
            "Iron(III) first hydrolysis",
            &[("Fe+3", 1.0), ("H2O", 1.0)],
            &[("FeOH+2", 1.0), ("H+", 1.0)],
            "Fe+3 + H2O = FeOH+2 + H+",
        ),
        (
            "fe3_hydrolysis_2",
            "Iron(III) second hydrolysis",
            &[("Fe+3", 1.0), ("H2O", 2.0)],
            &[("Fe(OH)2+", 1.0), ("H+", 2.0)],
            "Fe+3 + 2 H2O = Fe(OH)2+ + 2 H+",
        ),
        (
            "fe3_hydrolysis_3",
            "Iron(III) third hydrolysis",
            &[("Fe+3", 1.0), ("H2O", 3.0)],
            &[("Fe(OH)3", 1.0), ("H+", 3.0)],
            "Fe+3 + 3 H2O = Fe(OH)3 + 3 H+",
        ),
        (
            "fe3_hydrolysis_4",
            "Iron(III) fourth hydrolysis",
            &[("Fe+3", 1.0), ("H2O", 4.0)],
            &[("Fe(OH)4-", 1.0), ("H+", 4.0)],
            "Fe+3 + 4 H2O = Fe(OH)4- + 4 H+",
        ),
        (
            "fe3_dimer",
            "Iron(III) dihydroxo dimerisation",
            &[("Fe+3", 2.0), ("H2O", 2.0)],
            &[("Fe2(OH)2+4", 1.0), ("H+", 2.0)],
            "2 Fe+3 + 2 H2O = Fe2(OH)2+4 + 2 H+",
        ),
        (
            "fe3_trimer",
            "Iron(III) tetrahydroxo trimerisation",
            &[("Fe+3", 3.0), ("H2O", 4.0)],
            &[("Fe3(OH)4+5", 1.0), ("H+", 4.0)],
            "3 Fe+3 + 4 H2O = Fe3(OH)4+5 + 4 H+",
        ),
        (
            "fe3_chloride_1",
            "Iron(III) first chloride complexation",
            &[("Fe+3", 1.0), ("Cl-", 1.0)],
            &[("FeCl+2", 1.0)],
            "Fe+3 + Cl- = FeCl+2",
        ),
        (
            "fe3_chloride_2",
            "Iron(III) second chloride complexation",
            &[("Fe+3", 1.0), ("Cl-", 2.0)],
            &[("FeCl2+", 1.0)],
            "Fe+3 + 2 Cl- = FeCl2+",
        ),
        (
            "fe3_chloride_3",
            "Iron(III) third chloride complexation",
            &[("Fe+3", 1.0), ("Cl-", 3.0)],
            &[("FeCl3", 1.0)],
            "Fe+3 + 3 Cl- = FeCl3",
        ),
    ];

    let mut reactions = Vec::with_capacity(2 + complex_specs.len());
    let mut log_k_models = Vec::with_capacity(2 + complex_specs.len());
    // Water autoprotolysis from line 212.
    let water = find_phreeqc_species(source_pack, "H2O = OH- + H+")?;
    if let SourceModelRecord::PhreeqcSpecies {
        source,
        source_line,
        options,
        ..
    } = water
    {
        if source != &phreeqc_source_id {
            return Err("selected PHREEQC records come from different sources".to_owned());
        }
        let selected = selected_log_k(options, "H2O = OH- + H+")?;
        reactions.push(ReactionRecord {
            id: "water_autoprotolysis".to_owned(),
            name: Some("Water autoprotolysis".to_owned()),
            lhs: species_terms(&[("H2O", 1.0)]),
            rhs: species_terms(&[("H+", 1.0), ("OH-", 1.0)]),
            source: phreeqc_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(format!(
                "PHREEQC phreeqc.dat line {source_line}: {}; source reaction `H2O = OH- + H+`.",
                selected.note
            )),
            metadata: None,
        });
        log_k_models.push(EquilibriumLogKRecord {
            reaction: "water_autoprotolysis".to_owned(),
            model: selected.model,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(*source_line),
            note: Some(format!(
                "{}; only 298.15 K validated in this M4 redox stage.",
                selected.note
            )),
            reaction_enthalpy: None,
        });
    }

    // Derived Fe/O2/H2O redox reaction.
    let fe_record = find_phreeqc_species(source_pack, "Fe+2 = Fe+3 + e-")?;
    let o2_record = find_phreeqc_species(source_pack, "2 H2O = O2 + 4 H+ + 4 e-")?;
    let (fe_line, fe_options) = match fe_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => {
            if source != &phreeqc_source_id {
                return Err("selected PHREEQC records come from different sources".to_owned());
            }
            (*source_line, options)
        }
        _ => return Err("internal curation error: expected PHREEQC Fe species record".to_owned()),
    };
    let (o2_line, o2_options) = match o2_record {
        SourceModelRecord::PhreeqcSpecies {
            source,
            source_line,
            options,
            ..
        } => {
            if source != &phreeqc_source_id {
                return Err("selected PHREEQC records come from different sources".to_owned());
            }
            (*source_line, options)
        }
        _ => return Err("internal curation error: expected PHREEQC O2 species record".to_owned()),
    };
    let parse_log_k = |options: &[PhreeqcOption], line: u32| -> Result<f64, String> {
        let values: Vec<&PhreeqcOption> = options
            .iter()
            .filter(|option| option.name == "log_k")
            .collect();
        match values.as_slice() {
            [option] if option.arguments.len() == 1 => option.arguments[0]
                .parse::<f64>()
                .map_err(|_| format!("PHREEQC line {line} has non-numeric log_k")),
            _ => Err(format!(
                "PHREEQC line {line} does not have exactly one log_k value"
            )),
        }
    };
    let fe_log_k = parse_log_k(fe_options, fe_line)?;
    let o2_log_k = parse_log_k(o2_options, o2_line)?;
    let redox_log_k = 4.0 * fe_log_k - o2_log_k;
    if !redox_log_k.is_finite() {
        return Err("derived Fe/O2 redox logK is not finite".to_owned());
    }
    reactions.push(ReactionRecord {
        id: "fe_redox_oxygen".to_owned(),
        name: Some("Fe(III)/Fe(II) equilibrium with O2(aq)/H2O".to_owned()),
        lhs: species_terms(&[
            ("Fe+2", 4.0),
            ("O2(aq)", 1.0),
            ("H+", 4.0),
        ]),
        rhs: species_terms(&[("Fe+3", 4.0), ("H2O", 2.0)]),
        source: phreeqc_source_id.clone(),
        properties: BTreeMap::new(),
        note: Some(format!(
            "Derived balanced reaction combining 4 x PHREEQC phreeqc.dat line {fe_line} `Fe+2 = Fe+3 + e-` (log_k {fe_log_k}) with the reverse of line {o2_line} `2 H2O = O2 + 4 H+ + 4 e-` (log_k {o2_log_k}); logK = 4*({fe_log_k}) - ({o2_log_k}) = {redox_log_k}. Electron is not a tracked species; element and charge balances close the system."
        )),
        metadata: None,
    });
    log_k_models.push(EquilibriumLogKRecord {
        reaction: "fe_redox_oxygen".to_owned(),
        model: Log10KModelRecord::Constant {
            log10_k: redox_log_k,
        },
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: REFERENCE_TEMPERATURE_K,
            max_k: REFERENCE_TEMPERATURE_K,
        },
        source: phreeqc_source_id.clone(),
        accuracy: AccuracyLabel::Unknown,
        source_line: Some(fe_line),
        note: Some(format!(
            "Derived at 298.15 K from PHREEQC phreeqc.dat line {fe_line} log_k {fe_log_k} and line {o2_line} log_k {o2_log_k}: logK = 4*logK(Fe) - logK(O2/H2O) = {redox_log_k}; only 298.15 K validated."
        )),
        reaction_enthalpy: None,
    });

    for (id, name, lhs, rhs, source_reaction) in complex_specs {
        let record = find_phreeqc_species(source_pack, source_reaction)?;
        let (source, line, options) = match record {
            SourceModelRecord::PhreeqcSpecies {
                source,
                source_line,
                options,
                ..
            } => (source, *source_line, options),
            _ => {
                return Err("internal curation error: expected a PHREEQC species record".to_owned());
            }
        };
        if source != &phreeqc_source_id {
            return Err("selected PHREEQC records come from different sources".to_owned());
        }
        let selected = selected_log_k(options, source_reaction)?;
        reactions.push(ReactionRecord {
            id: id.to_owned(),
            name: Some(name.to_owned()),
            lhs: species_terms(lhs),
            rhs: species_terms(rhs),
            source: phreeqc_source_id.clone(),
            properties: BTreeMap::new(),
            note: Some(format!(
                "PHREEQC phreeqc.dat line {line}: {}; source reaction `{source_reaction}`.",
                selected.note
            )),
            metadata: None,
        });
        log_k_models.push(EquilibriumLogKRecord {
            reaction: id.to_owned(),
            model: selected.model,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(line),
            note: Some(format!(
                "{}; only 298.15 K validated in this M4 redox stage.",
                selected.note
            )),
            reaction_enthalpy: None,
        });
    }

    // O2(g) from PHREEQC phase line 1217.
    let matches: Vec<&SourceModelRecord> = source_pack
        .source_models
        .iter()
        .filter(|record| {
            matches!(
                record,
                SourceModelRecord::PhreeqcPhase { name, reaction, .. }
                    if name == "O2(g)" && reaction == "O2 = O2"
            )
        })
        .collect();
    let gas_record = match matches.as_slice() {
        [single] => *single,
        [] => return Err("source pack does not contain the O2(g) phase".to_owned()),
        _ => return Err("source pack contains multiple O2(g) phases".to_owned()),
    };
    let (gas_name, gas_line, gas_options) = match gas_record {
        SourceModelRecord::PhreeqcPhase {
            name,
            source_line,
            options,
            ..
        } => (name.clone(), *source_line, options),
        _ => return Err("internal curation error: expected a PHREEQC phase record".to_owned()),
    };
    let gas_log_k = selected_log_k(gas_options, "O2(g) = O2(aq)")?;
    let gas_model_bar = phreeqc_gas_log_k_to_bar(&gas_log_k.model)?;
    let gas_reaction_enthalpy = phreeqc_reaction_enthalpy(
        gas_options,
        "O2(g) = O2(aq)",
        &phreeqc_source_id,
        gas_line,
        &gas_log_k.model,
    )?;
    let gases = vec![EquilibriumGasRecord {
        id: "o2_gas".to_owned(),
        name: "Oxygen (g)".to_owned(),
        formula: "O2".to_owned(),
        lhs: Vec::new(),
        rhs: species_terms(&[("O2(aq)", 1.0)]),
        model: gas_model_bar,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: REFERENCE_TEMPERATURE_K,
            max_k: REFERENCE_TEMPERATURE_K,
        },
        source: phreeqc_source_id.clone(),
        accuracy: AccuracyLabel::Unknown,
        source_line: Some(gas_line),
        note: Some(format!(
            "PHREEQC phreeqc.dat phase `{gas_name}` line {gas_line}: O2(g) = O2(aq); {}. {} Ideal gas f = p/(1 bar) in fixed-volume headspace; source Peng-Robinson parameters (t_c, p_c, omega) are not used; only 298.15 K validated.",
            gas_log_k.note, PHREEQC_GAS_STANDARD_STATE_NOTE
        )),
        reaction_enthalpy: gas_reaction_enthalpy,
    }];

    let redox_couples = vec![
        EquilibriumRedoxCoupleRecord {
            id: "fe_oxygen".to_owned(),
            name: "Fe(III)/Fe(II) with O2(aq)/O2(g)/H2O".to_owned(),
            elements: vec!["Fe".to_owned(), "O".to_owned()],
            status: RedoxCoupleStatus::Enabled,
            reaction_ids: vec!["fe_redox_oxygen".to_owned()],
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(
                "Enabled for equilibrium only; no kinetic rate law is included and timing is Unknown. Closed-system Fe/O2 redox conserves elements and charge through the balanced reaction derived from phreeqc.dat lines 520 and 218."
                    .to_owned(),
            ),
        },
        EquilibriumRedoxCoupleRecord {
            id: "nitrogen".to_owned(),
            name: "Nitrate/nitrite/N2/ammonium".to_owned(),
            elements: vec!["N".to_owned()],
            status: RedoxCoupleStatus::Disabled,
            reaction_ids: Vec::new(),
            source: policy_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(
                "DISABLED: no sourced kinetic rate law is available in the approved datasets; the project specification notes dissolved N2 does not convert to nitrate. Nitrogen redox species are not included in this pack, and no pathway is enabled solely because an equation can be balanced."
                    .to_owned(),
            ),
        },
        EquilibriumRedoxCoupleRecord {
            id: "sulfur".to_owned(),
            name: "Sulfate/sulfide".to_owned(),
            elements: vec!["S".to_owned()],
            status: RedoxCoupleStatus::Disabled,
            reaction_ids: Vec::new(),
            source: policy_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(
                "DISABLED: no sourced kinetic rate law or kinetic data are available in the approved datasets for this stage; sulfate/sulfide redox species are not included in this pack."
                    .to_owned(),
            ),
        },
        EquilibriumRedoxCoupleRecord {
            id: "carbon".to_owned(),
            name: "Carbon(+4)/carbon(-4) (CO2/CH4)".to_owned(),
            elements: vec!["C".to_owned()],
            status: RedoxCoupleStatus::Disabled,
            reaction_ids: Vec::new(),
            source: policy_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(
                "DISABLED: no sourced kinetic rate law is available; methane/carbon(+4) redox species are not included in this pack."
                    .to_owned(),
            ),
        },
    ];

    let equilibrium = EquilibriumModel {
        id: "m4-fe-o2-redox-davies-25c".to_owned(),
        name: "M4 Fe/O2 redox model (Davies, ideal gas, 25 C)".to_owned(),
        solvent_species: "H2O".to_owned(),
        solvent_molar_mass: EquilibriumValue {
            value: water_molar_mass_kg_per_mol,
            unit: Unit::KilogramPerMole,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::NotApplicable {
                reason: "Molar mass of H2O is treated as temperature independent for this calculation."
                    .to_owned(),
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(format!(
                "Computed as 2*H gfw + O gfw from phreeqc.dat master-species records H={h_gfw} g/mol (line {h_line}) and O={o_gfw} g/mol (line {o_line})."
            )),
        },
        basis_species: vec![
            "H2O".to_owned(),
            "H+".to_owned(),
            "O2(aq)".to_owned(),
            "Fe+2".to_owned(),
            "Cl-".to_owned(),
        ],
        activity_model: iapws_davies_model(
            &assumptions_id,
            (REFERENCE_TEMPERATURE_K, REFERENCE_TEMPERATURE_K),
            "Davies activity model with source-derived IAPWS A(T) (IAPWS SR6-08(2011) liquid-water density at 0.1 MPa + IAPWS R8-97 static dielectric constant); this curated Fe/O2 redox pack remains restricted to its declared 298.15 K range because the curated logK/source records are validated at 298.15 K.",
        ),
        water_activity_model: WaterActivityModelRecord::IdealMoleFraction,
        log_k_models,
        phases: Vec::new(),
        gases,
        redox_couples,
        solvent_heat_capacity: None,
        species_components: BTreeMap::new(),
        standard_state_note: "Aqueous solute standard state: hypothetical ideal 1 mol/kg at 1 bar; water activity: ideal mole-fraction x_w; ideal gas fugacity f = p/(1 bar) in a fixed-volume headspace; pH = -log10(a_H+); closed-system redox conserves elements and charge without a separate electron species; T = 298.15 K only in this M4 redox stage (curated logK/source ranges are 298.15 K)."
            .to_owned(),
        note: Some(
            "Selected phreeqc.dat water, O2(aq), O2(g), Cl-, Fe(II)/Fe(III) and complex species. Fe/O2 redox is equilibrium-only (timing Unknown); nitrogen, sulfur and carbon redox couples are explicitly disabled with visible notes. No kinetic rate law is included."
                .to_owned(),
        ),
    };

    let transformation = source_pack
        .transformations
        .iter()
        .find(|record| record.source == phreeqc_source_id)
        .ok_or_else(|| {
            "source pack has no transformation record for the PHREEQC source".to_owned()
        })?
        .clone();
    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "damalab-m4-fe-o2-redox-davies-25c".to_owned(),
            name: "DamaLab M4 Fe/O2 redox model (25 C)".to_owned(),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(
                "Generated solver-ready Fe/O2 redox model selecting approved phreeqc.dat water/O2/Cl/Fe species, a derived balanced Fe/O2/H2O reaction (no electron species), and explicit disabled slow-couple metadata. Equilibrium-only; M4 redox stage."
                    .to_owned(),
            ),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources: vec![phreeqc_source, assumptions_source, policy_source],
        elements: Vec::new(),
        species,
        reactions,
        source_models: Vec::new(),
        transformations: vec![TransformationRecord {
            source: phreeqc_source_id,
            input_file: transformation.input_file,
            input_sha256: transformation.input_sha256,
            method: "DamaLab M4 PHREEQC Fe/O2 redox curation v1".to_owned(),
            reason: "Select phreeqc.dat water, O2(aq), O2(g), chloride and Fe(II)/Fe(III) hydrolysis/chloride species; derive the balanced Fe/O2/H2O redox reaction from source log_k lines 520 and 218; mark N/S/C couples disabled with policy notes. Source values unchanged and source lines retained."
                .to_owned(),
            original_retained: true,
        }],
        equilibrium: Some(equilibrium),
        kinetics: None,
        gas_equilibrium: None,
        model_selection: None,
    };
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(format!(
            "curated M4 Fe/O2 redox pack failed validation:\n{report}"
        ))
    }
}

fn aqueous_species(id: &str, name: &str, formula: &str, charge: i32, note: &str) -> SpeciesRecord {
    SpeciesRecord {
        id: id.to_owned(),
        name: name.to_owned(),
        formula: formula.to_owned(),
        charge,
        phase: Phase::Aqueous,
        properties: BTreeMap::new(),
        note: Some(note.to_owned()),
        structure: None,
    }
}

pub(crate) fn find_phreeqc_species<'a>(
    pack: &'a DataPack,
    reaction: &str,
) -> Result<&'a SourceModelRecord, String> {
    let matches: Vec<&SourceModelRecord> = pack
        .source_models
        .iter()
        .filter(|record| {
            matches!(
                record,
                SourceModelRecord::PhreeqcSpecies {
                    section: PhreeqcSpeciesSection::Solution,
                    reaction: found,
                    ..
                } if found == reaction
            )
        })
        .collect();
    match matches.as_slice() {
        [single] => Ok(*single),
        [] => Err(format!(
            "source pack does not contain PHREEQC solution species reaction `{reaction}`"
        )),
        _ => Err(format!(
            "source pack contains multiple PHREEQC solution species reactions `{reaction}`"
        )),
    }
}

fn find_master_gfw(pack: &DataPack, element: &str, species: &str) -> Result<(f64, u32), String> {
    let matches: Vec<(f64, u32)> = pack
        .source_models
        .iter()
        .filter_map(|record| match record {
            SourceModelRecord::PhreeqcMasterSpecies {
                section: PhreeqcMasterSection::Solution,
                element: found_element,
                species: found_species,
                gfw: Some(value),
                source_line,
                ..
            } if found_element == element && found_species == species => {
                Some((*value, *source_line))
            }
            _ => None,
        })
        .collect();
    match matches.as_slice() {
        [single] => Ok(*single),
        [] => Err(format!(
            "source pack does not contain a PHREEQC solution master species `{element}` -> `{species}` with gfw"
        )),
        _ => Err(format!(
            "source pack contains multiple PHREEQC master species records for `{element}` -> `{species}` with gfw"
        )),
    }
}

pub(crate) struct SelectedLogK {
    pub(crate) model: Log10KModelRecord,
    pub(crate) note: String,
}

pub(crate) fn selected_log_k(
    options: &[PhreeqcOption],
    reaction: &str,
) -> Result<SelectedLogK, String> {
    let analytic_names = ["analytic", "analytical", "analytical_expression"];
    let analytic: Vec<&PhreeqcOption> = options
        .iter()
        .filter(|option| analytic_names.contains(&option.name.as_str()))
        .collect();
    if analytic.len() > 1 {
        return Err(format!(
            "reaction `{reaction}` has multiple analytical logK expressions"
        ));
    }
    if let Some(option) = analytic.first() {
        let coefficients: Vec<f64> = option
            .arguments
            .iter()
            .map(|token| {
                token.parse::<f64>().map_err(|_| {
                    format!(
                        "reaction `{reaction}` has non-numeric analytical coefficient `{token}`"
                    )
                })
            })
            .collect::<Result<_, _>>()?;
        if coefficients.is_empty() || coefficients.len() > 6 {
            return Err(format!(
                "reaction `{reaction}` analytical expression has {} coefficients; expected 1 to 6",
                coefficients.len()
            ));
        }
        return Ok(SelectedLogK {
            model: Log10KModelRecord::Analytical { coefficients },
            note: format!(
                "Selected source -{} expression [{}] from PHREEQC record",
                option.name,
                option.arguments.join(" ")
            ),
        });
    }
    let log_k: Vec<&PhreeqcOption> = options
        .iter()
        .filter(|option| option.name == "log_k")
        .collect();
    if let [option] = log_k.as_slice() {
        if option.arguments.len() != 1 {
            return Err(format!(
                "reaction `{reaction}` log_k option must have one argument"
            ));
        }
        let value = option.arguments[0]
            .parse::<f64>()
            .map_err(|_| format!("reaction `{reaction}` has non-numeric log_k"))?;
        let delta_note = if options.iter().any(|candidate| candidate.name == "delta_h") {
            "; source also lists -delta_h, not used because only 298.15 K is enabled"
        } else {
            ""
        };
        return Ok(SelectedLogK {
            model: Log10KModelRecord::Constant { log10_k: value },
            note: format!(
                "Selected source -log_k {}{delta_note} from PHREEQC record",
                option.arguments[0]
            ),
        });
    }
    Err(format!(
        "reaction `{reaction}` has no supported logK option in PHREEQC record"
    ))
}

pub(crate) fn phreeqc_reaction_enthalpy(
    options: &[PhreeqcOption],
    reaction: &str,
    source: &str,
    line: u32,
    model: &Log10KModelRecord,
) -> Result<Option<EquilibriumValue>, String> {
    let delta_h: Vec<&PhreeqcOption> = options
        .iter()
        .filter(|option| option.name == "delta_h")
        .collect();
    if delta_h.len() > 1 {
        return Err(format!(
            "reaction `{reaction}` has multiple delta_h options"
        ));
    }
    if let Some(option) = delta_h.first() {
        if option.arguments.is_empty() || option.arguments.len() > 2 {
            return Err(format!(
                "reaction `{reaction}` delta_h must have a value and optional unit"
            ));
        }
        let value = option.arguments[0].parse::<f64>().map_err(|_| {
            format!(
                "reaction `{reaction}` has non-numeric delta_h `{}`",
                option.arguments[0]
            )
        })?;
        let unit_token = option
            .arguments
            .get(1)
            .map(|token| token.to_ascii_lowercase())
            .unwrap_or_else(|| "kj".to_owned());
        let unit = match unit_token.as_str() {
            "kcal" => Unit::KilocaloriePerMole,
            "kj" => Unit::KilojoulePerMole,
            "j" => Unit::JoulePerMole,
            other => {
                return Err(format!(
                    "reaction `{reaction}` has unsupported delta_h unit `{other}`"
                ));
            }
        };
        let unit_display = option
            .arguments
            .get(1)
            .map(String::as_str)
            .unwrap_or("kJ (PHREEQC default)");
        return Ok(Some(EquilibriumValue {
            value,
            unit,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: source.to_owned(),
            accuracy: AccuracyLabel::Unknown,
            note: Some(format!(
                "PHREEQC source line {line}: -delta_h {} {} retained as reaction enthalpy at 298.15 K for `{reaction}`; source lacks per-record uncertainty.",
                option.arguments[0], unit_display
            )),
        }));
    }
    if let Log10KModelRecord::Analytical { coefficients } = model {
        let t = REFERENCE_TEMPERATURE_K;
        let c = |index: usize| coefficients.get(index).copied().unwrap_or(0.0);
        let derivative = c(1) - c(2) / (t * t) + c(3) / (t * std::f64::consts::LN_10)
            - 2.0 * c(4) / (t * t * t)
            + 2.0 * c(5) * t;
        let delta_h_raw = GAS_CONSTANT_J_PER_MOL_K * t * t * std::f64::consts::LN_10 * derivative;
        if delta_h_raw.is_finite() {
            // Derived quantities are reported at 1e-6 J/mol precision so
            // byte-for-byte pack/catalog reproducibility does not depend on
            // compiler floating-point reassociation across targets.
            let delta_h = (delta_h_raw * 1_000_000.0).round() / 1_000_000.0;
            return Ok(Some(EquilibriumValue {
                value: delta_h,
                unit: Unit::JoulePerMole,
                uncertainty: Uncertainty::NotStated,
                temperature_range: TemperatureRange::Valid {
                    min_k: REFERENCE_TEMPERATURE_K,
                    max_k: REFERENCE_TEMPERATURE_K,
                },
                source: source.to_owned(),
                accuracy: AccuracyLabel::Unknown,
                note: Some(format!(
                    "Derived at 298.15 K from PHREEQC analytical log10 K expression on line {line} via delta H = R T^2 ln(10) d(log10 K)/dT for `{reaction}`, reported at 1e-6 J/mol precision; source has no explicit -delta_h; source lacks per-record uncertainty."
                )),
            }));
        }
    }
    Ok(None)
}

fn nasa_water_liquid_heat_capacity(
    nasa_pack: &DataPack,
) -> Result<(EquilibriumValue, Source, TransformationRecord), String> {
    let report = validate_pack(nasa_pack);
    if !report.is_ok() {
        return Err(format!("NASA thermo source pack is invalid:\n{report}"));
    }
    if nasa_pack.pack.origin != Origin::Generated {
        return Err("NASA thermo source pack must be a generated source-model pack".to_owned());
    }
    let matches: Vec<&SourceModelRecord> = nasa_pack
        .source_models
        .iter()
        .filter(|record| {
            matches!(
                record,
                SourceModelRecord::NasaThermoSpecies { name, .. } if name == "H2O(L)"
            )
        })
        .collect();
    let record = match matches.as_slice() {
        [single] => *single,
        [] => return Err("NASA thermo source pack does not contain H2O(L)".to_owned()),
        _ => return Err("NASA thermo source pack contains multiple H2O(L) records".to_owned()),
    };
    let SourceModelRecord::NasaThermoSpecies {
        source: source_id,
        source_line: species_line,
        reference_text,
        intervals,
        ..
    } = record
    else {
        return Err("internal curation error: expected NASA thermo species".to_owned());
    };
    let t = REFERENCE_TEMPERATURE_K;
    let interval = intervals
        .iter()
        .find(|interval| {
            t >= interval.temperature_low_k - 1.0e-9 && t <= interval.temperature_high_k + 1.0e-9
        })
        .ok_or_else(|| "NASA H2O(L) has no interval containing 298.15 K".to_owned())?;
    let term_count = usize::from(interval.term_count);
    if term_count == 0
        || term_count > interval.coefficients.len()
        || term_count > interval.exponents.len()
    {
        return Err("NASA H2O(L) interval has invalid polynomial term count".to_owned());
    }
    let cp_over_r: f64 = (0..term_count)
        .map(|index| interval.coefficients[index] * t.powf(interval.exponents[index]))
        .sum();
    let cp = cp_over_r * GAS_CONSTANT_J_PER_MOL_K;
    if !cp.is_finite() || cp <= 0.0 {
        return Err(
            "NASA H2O(L) heat-capacity evaluation was non-finite or non-positive".to_owned(),
        );
    }
    let source = nasa_pack
        .sources
        .iter()
        .find(|source| source.id == *source_id)
        .cloned()
        .ok_or_else(|| format!("NASA source `{source_id}` is missing from source pack"))?;
    if source.origin != Origin::Imported {
        return Err("selected NASA source must be an imported source".to_owned());
    }
    let transformation = nasa_pack
        .transformations
        .iter()
        .find(|record| record.source == *source_id && record.input_file == "thermo.inp")
        .cloned()
        .ok_or_else(|| "NASA source pack has no thermo.inp transformation".to_owned())?;
    let value = EquilibriumValue {
        value: cp,
        unit: Unit::JoulePerMoleKelvin,
        uncertainty: Uncertainty::NotStated,
        temperature_range: TemperatureRange::Valid {
            min_k: interval.temperature_low_k,
            max_k: interval.temperature_high_k,
        },
        source: source_id.clone(),
        accuracy: AccuracyLabel::Unknown,
        note: Some(format!(
            "Evaluated at 298.15 K from NASA CEA thermo.inp H2O(L) (species line {species_line}, interval line {}, range [{}, {}] K, reference `{reference_text}`) as Cp = R sum c_i T^e_i with R = {GAS_CONSTANT_J_PER_MOL_K} J/(mol K), coefficients {:?}, exponents {:?}. Solute partial molar heat capacities are not included.",
            interval.source_line,
            interval.temperature_low_k,
            interval.temperature_high_k,
            &interval.coefficients[..term_count],
            &interval.exponents[..term_count]
        )),
    };
    Ok((value, source, transformation))
}
