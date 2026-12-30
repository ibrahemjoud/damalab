//! Combine the approved curated M3/M4 equilibrium packs into one solver model
//! for the M6 full virtual lab.
//!
//! All component packs are already approved generated packs derived from
//! approved imported sources. This module merges them deterministically and
//! documents the one resolved duplicate conflict: the standalone M4 AgCl pack
//! uses wateq4f.dat line 676 for water autoprotolysis, while the M3, CO2 gas
//! and Fe/O2 redox packs use phreeqc.dat line 212. The combined lab uses the
//! phreeqc.dat line 212 record consistently (with its derived reaction
//! enthalpy from the CO2 gas pack).

use std::collections::BTreeMap;

use crate::equilibrium::{
    PreparedEquilibrium, find_phreeqc_species, phreeqc_reaction_enthalpy, prepare_equilibrium_pack,
    selected_log_k,
};
use crate::formula::{Formula, element_symbol};
use crate::models::TransformationRecord;
use crate::schema::{
    AccuracyLabel, ActivityModelRecord, DataPack, EquilibriumGasRecord, EquilibriumLogKRecord,
    EquilibriumModel, EquilibriumPhaseRecord, Origin, PackMetadata, Phase, REFERENCE_PRESSURE_PA,
    REFERENCE_TEMPERATURE_K, ReactionRecord, ReferenceState, SUPPORTED_SCHEMA_VERSION, Source,
    SpeciesRecord, StoichiometricTerm, TemperatureRange, Uncertainty,
};
use crate::validate::validate_pack;

fn require_generated_equilibrium<'a>(
    pack: &'a DataPack,
    label: &str,
) -> Result<&'a EquilibriumModel, String> {
    let report = validate_pack(pack);
    if !report.is_ok() {
        return Err(format!("{label} component pack is invalid:\n{report}"));
    }
    if pack.pack.origin != Origin::Generated {
        return Err(format!("{label} component pack must have origin generated"));
    }
    pack.equilibrium
        .as_ref()
        .ok_or_else(|| format!("{label} component pack has no equilibrium model"))
}

fn validate_combined_pack(pack: &DataPack) -> Result<DataPack, String> {
    let report = validate_pack(pack);
    if report.is_ok() {
        Ok(pack.clone())
    } else {
        Err(format!(
            "combined M6 full-lab pack failed validation:\n{report}"
        ))
    }
}

/// Build the combined M6 full virtual lab equilibrium pack from the four
/// approved curated component packs.
///
/// Organic carbon (acetic acid/acetate) is mapped to a separate conserved
/// `C_org` component so that the disabled carbon redox couple is honoured
/// while inorganic C(+4) species (CO2/HCO3-/CO3-2) coexist in the same solution.
pub fn curate_m6_lab_pack(
    m3_pack: &DataPack,
    agcl_pack: &DataPack,
    co2_gas_pack: &DataPack,
    redox_pack: &DataPack,
    phreeqc_source_pack: &DataPack,
) -> Result<DataPack, String> {
    let source_report = validate_pack(phreeqc_source_pack);
    if !source_report.is_ok() {
        return Err(format!(
            "approved PHREEQC source pack is invalid:\n{source_report}"
        ));
    }
    if phreeqc_source_pack.pack.origin != Origin::Generated {
        return Err("approved PHREEQC source pack must be generated".to_owned());
    }
    let components = [
        ("M3 aqueous", m3_pack),
        ("M4 AgCl", agcl_pack),
        ("M4 CO2 gas", co2_gas_pack),
        ("M4 Fe/O2 redox", redox_pack),
    ];
    let equilibria: Vec<(&str, &EquilibriumModel, &DataPack)> = components
        .iter()
        .map(|(label, pack)| {
            require_generated_equilibrium(pack, label).map(|eq| (*label, eq, *pack))
        })
        .collect::<Result<_, _>>()?;

    // Merge sources (unique by id; conflicting definitions are rejected).
    let mut sources: Vec<Source> = Vec::new();
    let mut source_by_id: BTreeMap<String, Source> = BTreeMap::new();
    for (_, _, pack) in &equilibria {
        for source in &pack.sources {
            if let Some(existing) = source_by_id.get_mut(&source.id) {
                if existing == source {
                    continue;
                }
                // Generated project-assumption sources can carry stage-specific
                // reference/notes text under the same id. Merge those fields
                // while requiring all identity/licence fields to agree.
                let same_identity = existing.title == source.title
                    && existing.version == source.version
                    && existing.licence == source.licence
                    && existing.accessed == source.accessed
                    && existing.origin == source.origin
                    && existing.attribution == source.attribution
                    && existing.upstream_version == source.upstream_version
                    && existing.dataset_id == source.dataset_id
                    && existing.url == source.url;
                if !same_identity || existing.origin != Origin::Generated {
                    return Err(format!(
                        "conflicting definitions for source `{}` across component packs",
                        source.id
                    ));
                }
                if !existing
                    .reference
                    .split(" | ")
                    .any(|part| part == source.reference)
                {
                    existing.reference.push_str(" | ");
                    existing.reference.push_str(&source.reference);
                }
                if let Some(source_note) = &source.notes {
                    match &mut existing.notes {
                        Some(existing_notes) => {
                            if !existing_notes.split(" | ").any(|part| part == source_note) {
                                existing_notes.push_str(" | ");
                                existing_notes.push_str(source_note);
                            }
                        }
                        None => existing.notes = Some(source_note.clone()),
                    }
                }
                let updated = existing.clone();
                if let Some(index) = sources
                    .iter()
                    .position(|candidate| candidate.id == updated.id)
                {
                    sources[index] = updated.clone();
                }
                *existing = updated;
            } else {
                source_by_id.insert(source.id.clone(), source.clone());
                sources.push(source.clone());
            }
        }
    }

    // Merge transformations (keep distinct records in deterministic order).
    let mut transformations: Vec<TransformationRecord> = Vec::new();
    for (_, _, pack) in &equilibria {
        for transformation in &pack.transformations {
            if !transformations.contains(transformation) {
                transformations.push(transformation.clone());
            }
        }
    }

    // Merge species, checking chemical fields for shared species.
    let mut species: Vec<SpeciesRecord> = Vec::new();
    let mut species_by_id: BTreeMap<String, SpeciesRecord> = BTreeMap::new();
    for (label, eq, pack) in &equilibria {
        for record in &pack.species {
            if record.phase != Phase::Aqueous {
                return Err(format!(
                    "{label} component has non-aqueous top-level species `{}`",
                    record.id
                ));
            }
            if let Some(existing) = species_by_id.get(&record.id) {
                if existing.formula != record.formula
                    || existing.charge != record.charge
                    || existing.phase != record.phase
                    || existing.properties != record.properties
                {
                    return Err(format!(
                        "conflicting shared species `{}` between component packs (seen in {label})",
                        record.id
                    ));
                }
            } else {
                species_by_id.insert(record.id.clone(), record.clone());
                species.push(record.clone());
            }
        }
        if eq.solvent_species != "H2O" {
            return Err(format!(
                "{label} component uses unexpected solvent `{}`",
                eq.solvent_species
            ));
        }
    }

    // Merge reactions, checking stoichiometry/source equality for shared ids.
    let mut reactions: Vec<ReactionRecord> = Vec::new();
    let mut reaction_by_id: BTreeMap<String, ReactionRecord> = BTreeMap::new();
    for (label, _, pack) in &equilibria {
        for reaction in &pack.reactions {
            if let Some(existing) = reaction_by_id.get(&reaction.id) {
                if existing.lhs != reaction.lhs
                    || existing.rhs != reaction.rhs
                    || existing.source != reaction.source
                    || existing.properties != reaction.properties
                {
                    return Err(format!(
                        "conflicting shared reaction `{}` between component packs (seen in {label})",
                        reaction.id
                    ));
                }
            } else {
                reaction_by_id.insert(reaction.id.clone(), reaction.clone());
                reactions.push(reaction.clone());
            }
        }
    }

    // Merge logK records. Shared water autoprotolysis uses the canonical
    // phreeqc.dat line 212 record; other duplicates must agree. Optional
    // reaction enthalpies are merged when one component supplies them.
    let mut log_k_by_reaction: BTreeMap<String, EquilibriumLogKRecord> = BTreeMap::new();
    for (label, eq, _) in &equilibria {
        for record in &eq.log_k_models {
            if let Some(existing) = log_k_by_reaction.get_mut(&record.reaction) {
                let same_model = existing.model == record.model
                    && existing.source == record.source
                    && existing.source_line == record.source_line
                    && existing.temperature_range == record.temperature_range
                    && existing.uncertainty == record.uncertainty
                    && existing.accuracy == record.accuracy;
                if same_model {
                    match (&existing.reaction_enthalpy, &record.reaction_enthalpy) {
                        (Some(left), Some(right)) if left != right => {
                            return Err(format!(
                                "conflicting reaction enthalpy for `{}` between component packs (seen in {label})",
                                record.reaction
                            ));
                        }
                        (None, Some(value)) => {
                            existing.reaction_enthalpy = Some(value.clone());
                        }
                        _ => {}
                    }
                } else if record.reaction == "water_autoprotolysis" {
                    // Canonicalise water autoprotolysis to phreeqc.dat line 212.
                    let existing_is_phreeqc = existing.source_line == Some(212);
                    let new_is_phreeqc = record.source_line == Some(212);
                    match (existing_is_phreeqc, new_is_phreeqc) {
                        (true, true) => {
                            return Err(
                                "two different phreeqc.dat line-212 water autoprotolysis models in component packs"
                                    .to_owned(),
                            );
                        }
                        (false, true) => {
                            let mut replacement = record.clone();
                            if replacement.reaction_enthalpy.is_none() {
                                replacement.reaction_enthalpy = existing.reaction_enthalpy.clone();
                            }
                            *existing = replacement;
                        }
                        (true, false) => {}
                        (false, false) => {
                            return Err(
                                "shared water autoprotolysis model conflicts and neither record is phreeqc.dat line 212"
                                    .to_owned(),
                            );
                        }
                    }
                } else {
                    return Err(format!(
                        "conflicting logK model for shared reaction `{}` between component packs (seen in {label})",
                        record.reaction
                    ));
                }
            } else {
                log_k_by_reaction.insert(record.reaction.clone(), record.clone());
            }
        }
    }

    // Merge phases and gases (only AgCl and CO2/O2 gas exist across M3/M4).
    let mut phases: Vec<EquilibriumPhaseRecord> = Vec::new();
    for (_, eq, _) in &equilibria {
        for phase in &eq.phases {
            if !phases.contains(phase) {
                phases.push(phase.clone());
            }
        }
    }
    let mut gases: Vec<EquilibriumGasRecord> = Vec::new();
    for (_, eq, _) in &equilibria {
        for gas in &eq.gases {
            if !gases.contains(gas) {
                gases.push(gas.clone());
            }
        }
    }

    // Merge redox metadata and validate that duplicate entries agree.
    let mut redox_couples = Vec::new();
    for (_, eq, _) in &equilibria {
        for couple in &eq.redox_couples {
            if !redox_couples.contains(couple) {
                redox_couples.push(couple.clone());
            }
        }
    }

    // Merge basis species in deterministic first-seen order.
    let mut basis_species: Vec<String> = Vec::new();
    for (_, eq, _) in &equilibria {
        for id in &eq.basis_species {
            if !basis_species.contains(id) {
                basis_species.push(id.clone());
            }
        }
    }
    if basis_species.len() + reactions.len() != species.len() {
        return Err(format!(
            "merged basis ({}) + reactions ({}) != species ({})",
            basis_species.len(),
            reactions.len(),
            species.len()
        ));
    }

    // Solvent molar mass: all component packs must agree on the value/unit.
    let solvent_molar_mass = equilibria[0].1.solvent_molar_mass.clone();
    for (label, eq, _) in &equilibria {
        if eq.solvent_molar_mass.value != solvent_molar_mass.value
            || eq.solvent_molar_mass.unit != solvent_molar_mass.unit
        {
            return Err(format!(
                "{label} component solvent molar mass conflicts with the M3 component"
            ));
        }
    }

    // Activity model: all components use IAPWS-derived Davies A(T) and
    // threshold 0.5. Use the M4 gas pack activity record.
    let co2_eq = equilibria
        .iter()
        .find(|(label, _, _)| *label == "M4 CO2 gas")
        .map(|(_, eq, _)| *eq)
        .ok_or_else(|| "M4 CO2 gas component missing".to_owned())?;
    let activity_model = co2_eq.activity_model.clone();
    let ActivityModelRecord::Davies {
        water_properties: crate::schema::WaterPropertyModelRecord::Iapws,
        ionic_strength_warning_threshold,
        ..
    } = &activity_model
    else {
        return Err(
            "combined lab requires a Davies activity model with IAPWS water properties".to_owned(),
        );
    };
    if (ionic_strength_warning_threshold.value - 0.5).abs() > 1.0e-12 {
        return Err(
            "combined lab activity model expected Davies ionic-strength threshold 0.5 mol/kg"
                .to_owned(),
        );
    }

    // Solvent heat capacity: use the supplied CO2 gas pack heat capacity;
    // reject conflicts if another component supplies one.
    let mut solvent_heat_capacity = None;
    for (label, eq, _) in &equilibria {
        if let Some(capacity) = &eq.solvent_heat_capacity {
            if let Some(existing) = &solvent_heat_capacity {
                if existing != capacity {
                    return Err(format!(
                        "{label} component solvent heat capacity conflicts with another component"
                    ));
                }
            } else {
                solvent_heat_capacity = Some(capacity.clone());
            }
        }
    }

    let mut species_components: BTreeMap<String, BTreeMap<String, u32>> = BTreeMap::new();
    for (_, eq, _) in &equilibria {
        for (species_id, components) in &eq.species_components {
            if let Some(existing) = species_components.get(species_id)
                && existing != components
            {
                return Err(format!(
                    "conflicting component overrides for species `{species_id}`"
                ));
            }
            species_components.insert(species_id.clone(), components.clone());
        }
    }
    // Keep organic carbon (acetic acid/acetate, average C oxidation state 0)
    // separate from inorganic C(+4) species while the carbon redox couple is
    // disabled (see approved M4 redox metadata).
    for species_id in ["CH3COOH", "CH3COO-"] {
        if !species_by_id.contains_key(species_id) {
            return Err(format!(
                "combined lab expected organic species `{species_id}` in M3 component"
            ));
        }
    }
    let mut org_acid = BTreeMap::new();
    org_acid.insert("C_org".to_owned(), 2);
    org_acid.insert("H".to_owned(), 4);
    org_acid.insert("O".to_owned(), 2);
    let mut org_acetate = BTreeMap::new();
    org_acetate.insert("C_org".to_owned(), 2);
    org_acetate.insert("H".to_owned(), 3);
    org_acetate.insert("O".to_owned(), 2);
    species_components.insert("CH3COOH".to_owned(), org_acid);
    species_components.insert("CH3COO-".to_owned(), org_acetate);

    // Add Ca/K/F acid-base, complexation and precipitation chemistry selected
    // from the approved source-faithful phreeqc.dat pack (in addition to the
    // four curated component packs above).
    let phreeqc_source = {
        let record = find_phreeqc_species(phreeqc_source_pack, "Ca+2 + H2O = CaOH+ + H+")?;
        match record {
            crate::models::SourceModelRecord::PhreeqcSpecies {
                source,
                source_line,
                ..
            } => (source.clone(), *source_line),
            _ => {
                return Err(
                    "internal curation error: expected PHREEQC CaOH+ species record".to_owned(),
                );
            }
        }
    };
    let phreeqc_source_id = phreeqc_source.0.clone();
    let usgs_source = phreeqc_source_pack
        .sources
        .iter()
        .find(|source| source.id == phreeqc_source_id)
        .cloned()
        .ok_or_else(|| format!("source `{phreeqc_source_id}` missing from PHREEQC source pack"))?;
    if usgs_source.origin != Origin::Imported {
        return Err("selected PHREEQC source must be imported".to_owned());
    }
    if let Some(existing) = source_by_id.get(&usgs_source.id) {
        if existing != &usgs_source {
            return Err("PHREEQC source definition conflicts with component packs".to_owned());
        }
    } else {
        source_by_id.insert(usgs_source.id.clone(), usgs_source.clone());
        sources.push(usgs_source);
    }
    for transformation in &phreeqc_source_pack.transformations {
        if !transformations.contains(transformation) {
            transformations.push(transformation.clone());
        }
    }
    let master_line = |element: &str, species_name: &str| -> Result<u32, String> {
        let matches: Vec<u32> = phreeqc_source_pack
            .source_models
            .iter()
            .filter_map(|record| match record {
                crate::models::SourceModelRecord::PhreeqcMasterSpecies {
                    section: crate::models::PhreeqcMasterSection::Solution,
                    element: found_element,
                    species: found_species,
                    source_line,
                    ..
                } if found_element == element && found_species == species_name => {
                    Some(*source_line)
                }
                _ => None,
            })
            .collect();
        match matches.as_slice() {
            [single] => Ok(*single),
            [] => Err(format!(
                "PHREEQC source pack has no master species `{species_name}` for {element}"
            )),
            _ => Err(format!(
                "PHREEQC source pack has multiple master species for {element}"
            )),
        }
    };
    let ca_master_line = master_line("Ca", "Ca+2")?;
    let k_master_line = master_line("K", "K+")?;
    let f_master_line = master_line("F", "F-")?;
    let extra_species = [
        (
            "Ca+2",
            "Calcium ion",
            "Ca",
            2,
            format!(
                "PHREEQC master species for Ca (phreeqc.dat line {ca_master_line}); source -gamma parameter not used (Davies applied)."
            ),
        ),
        (
            "K+",
            "Potassium ion",
            "K",
            1,
            format!(
                "PHREEQC master species for K (phreeqc.dat line {k_master_line}); source -gamma parameter not used (Davies applied)."
            ),
        ),
        (
            "F-",
            "Fluoride ion",
            "F",
            -1,
            format!(
                "PHREEQC master species for F (phreeqc.dat line {f_master_line}); source -gamma parameter not used (Davies applied)."
            ),
        ),
        (
            "CaOH+",
            "Calcium hydroxide complex",
            "CaOH",
            1,
            "PHREEQC calcium hydrolysis complex CaOH+ (phreeqc.dat line 368)".to_owned(),
        ),
        (
            "CaCO3",
            "Calcium carbonate (aqueous)",
            "CaCO3",
            0,
            "PHREEQC calcium carbonate complex CaCO3 (phreeqc.dat line 370)".to_owned(),
        ),
        (
            "CaHCO3+",
            "Calcium bicarbonate complex",
            "CaHCO3",
            1,
            "PHREEQC calcium bicarbonate complex CaHCO3+ (phreeqc.dat line 375)".to_owned(),
        ),
        (
            "HF",
            "Hydrogen fluoride (aqueous)",
            "HF",
            0,
            "PHREEQC HF aqueous species (phreeqc.dat line 359)".to_owned(),
        ),
        (
            "HF2-",
            "Bifluoride ion",
            "HF2",
            -1,
            "PHREEQC bifluoride species HF2- (phreeqc.dat line 364)".to_owned(),
        ),
        (
            "NaF",
            "Sodium fluoride complex",
            "NaF",
            0,
            "PHREEQC NaF aqueous complex (phreeqc.dat line 470)".to_owned(),
        ),
        (
            "KHCO3",
            "Potassium bicarbonate complex",
            "KHCO3",
            0,
            "PHREEQC KHCO3 aqueous complex (phreeqc.dat line 473)".to_owned(),
        ),
    ];
    for (id, name, formula, charge, note) in extra_species {
        if let Some(existing) = species_by_id.get(id) {
            if existing.charge != charge
                || Formula::parse(&existing.formula)
                    .ok()
                    .map(|parsed| {
                        parsed
                            .iter()
                            .map(|(number, count)| {
                                (element_symbol(number).map(str::to_owned), count)
                            })
                            .collect::<Vec<_>>()
                    })
                    .is_none()
            {
                return Err(format!("conflicting existing species `{id}`"));
            }
            continue;
        }
        let record = SpeciesRecord {
            id: id.to_owned(),
            name: name.to_owned(),
            formula: formula.to_owned(),
            charge,
            phase: Phase::Aqueous,
            properties: BTreeMap::new(),
            note: Some(note),
            structure: None,
        };
        species_by_id.insert(id.to_owned(), record.clone());
        species.push(record);
    }
    let term = |id: &str, coefficient: f64| StoichiometricTerm {
        species: id.to_owned(),
        coefficient,
    };
    type ComplexSpec = (
        &'static str,
        &'static str,
        &'static str,
        Vec<StoichiometricTerm>,
        Vec<StoichiometricTerm>,
    );
    let complex_specs: [ComplexSpec; 7] = [
        (
            "caoh_aqueous",
            "Calcium hydroxide complexation",
            "Ca+2 + H2O = CaOH+ + H+",
            vec![term("Ca+2", 1.0), term("H2O", 1.0)],
            vec![term("CaOH+", 1.0), term("H+", 1.0)],
        ),
        (
            "caco3_aqueous",
            "Calcium carbonate complexation",
            "Ca+2 + CO3-2 = CaCO3",
            vec![term("Ca+2", 1.0), term("CO3-2", 1.0)],
            vec![term("CaCO3", 1.0)],
        ),
        (
            "cahco3_aqueous",
            "Calcium bicarbonate complexation",
            "Ca+2 + CO3-2 + H+ = CaHCO3+",
            vec![term("Ca+2", 1.0), term("CO3-2", 1.0), term("H+", 1.0)],
            vec![term("CaHCO3+", 1.0)],
        ),
        (
            "hf_aqueous",
            "Hydrogen fluoride association",
            "H+ + F- = HF",
            vec![term("H+", 1.0), term("F-", 1.0)],
            vec![term("HF", 1.0)],
        ),
        (
            "hf2_aqueous",
            "Bifluoride formation",
            "H+ + 2 F- = HF2-",
            vec![term("H+", 1.0), term("F-", 2.0)],
            vec![term("HF2-", 1.0)],
        ),
        (
            "naf_aqueous",
            "Sodium fluoride complexation",
            "Na+ + F- = NaF",
            vec![term("Na+", 1.0), term("F-", 1.0)],
            vec![term("NaF", 1.0)],
        ),
        (
            "khco3_aqueous",
            "Potassium bicarbonate complexation",
            "K+ + HCO3- = KHCO3",
            vec![term("K+", 1.0), term("HCO3-", 1.0)],
            vec![term("KHCO3", 1.0)],
        ),
    ];
    for (id, name, source_reaction, lhs, rhs) in complex_specs {
        let record = find_phreeqc_species(phreeqc_source_pack, source_reaction)?;
        let (source, source_line, options) = match record {
            crate::models::SourceModelRecord::PhreeqcSpecies {
                source,
                source_line,
                options,
                ..
            } => (source, *source_line, options),
            _ => {
                return Err("internal curation error: expected PHREEQC species record".to_owned());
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
            source_line,
            &selected.model,
        )?;
        if !reaction_by_id.contains_key(id) {
            let reaction = ReactionRecord {
                id: id.to_owned(),
                name: Some(name.to_owned()),
                lhs,
                rhs,
                source: phreeqc_source_id.clone(),
                properties: BTreeMap::new(),
                note: Some(format!(
                    "PHREEQC phreeqc.dat line {source_line}: {}; source reaction `{source_reaction}`.",
                    selected.note
                )),
                metadata: None,
            };
            reaction_by_id.insert(id.to_owned(), reaction.clone());
            reactions.push(reaction);
            log_k_by_reaction.insert(
                id.to_owned(),
                EquilibriumLogKRecord {
                    reaction: id.to_owned(),
                    model: selected.model,
                    uncertainty: Uncertainty::NotStated,
                    temperature_range: TemperatureRange::Valid {
                        min_k: REFERENCE_TEMPERATURE_K,
                        max_k: REFERENCE_TEMPERATURE_K,
                    },
                    source: phreeqc_source_id.clone(),
                    accuracy: AccuracyLabel::Unknown,
                    source_line: Some(source_line),
                    note: Some(format!(
                        "{}; only 298.15 K validated in the combined M6 lab.",
                        selected.note
                    )),
                    reaction_enthalpy,
                },
            );
        }
    }
    let extra_phases = [
        (
            "calcite",
            "Calcite",
            "CaCO3",
            "Calcite",
            "CaCO3 = CO3-2 + Ca+2",
            vec![term("CO3-2", 1.0), term("Ca+2", 1.0)],
        ),
        (
            "fluorite",
            "Fluorite",
            "CaF2",
            "Fluorite",
            "CaF2 = Ca+2 + 2 F-",
            vec![term("Ca+2", 1.0), term("F-", 2.0)],
        ),
    ];
    for (id, name, formula, source_name, source_reaction, rhs) in extra_phases {
        if phases.iter().any(|phase| phase.id == id) {
            continue;
        }
        let matches: Vec<&crate::models::SourceModelRecord> = phreeqc_source_pack
            .source_models
            .iter()
            .filter(|record| {
                matches!(
                    record,
                    crate::models::SourceModelRecord::PhreeqcPhase { name, reaction, .. }
                        if name == source_name && reaction == source_reaction
                )
            })
            .collect();
        let record = match matches.as_slice() {
            [single] => *single,
            [] => return Err(format!("source pack has no {source_name} phase")),
            _ => return Err(format!("source pack has multiple {source_name} phases")),
        };
        let (source_line, options) = match record {
            crate::models::SourceModelRecord::PhreeqcPhase {
                source_line,
                options,
                ..
            } => (*source_line, options),
            _ => return Err("internal curation error: expected PHREEQC phase".to_owned()),
        };
        let selected = selected_log_k(options, source_reaction)?;
        let reaction_enthalpy = phreeqc_reaction_enthalpy(
            options,
            source_reaction,
            &phreeqc_source_id,
            source_line,
            &selected.model,
        )?;
        let phase = EquilibriumPhaseRecord {
            id: id.to_owned(),
            name: name.to_owned(),
            formula: formula.to_owned(),
            lhs: Vec::new(),
            rhs,
            model: selected.model,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: REFERENCE_TEMPERATURE_K,
                max_k: REFERENCE_TEMPERATURE_K,
            },
            source: phreeqc_source_id.clone(),
            accuracy: AccuracyLabel::Unknown,
            source_line: Some(source_line),
            note: Some(format!(
                "PHREEQC phreeqc.dat phase `{source_name}` line {source_line}: {source_reaction}; {}; pure solid unit activity; only 298.15 K validated.",
                selected.note
            )),
            reaction_enthalpy,
        };
        phases.push(phase);
    }
    for id in ["Ca+2", "K+", "F-"] {
        if !basis_species.iter().any(|existing| existing == id) {
            basis_species.push(id.to_owned());
        }
    }
    for reaction in &reactions {
        if !log_k_by_reaction.contains_key(&reaction.id) {
            return Err(format!(
                "merged reaction `{}` has no logK record",
                reaction.id
            ));
        }
    }
    let log_k_models: Vec<EquilibriumLogKRecord> = reactions
        .iter()
        .map(|reaction| {
            log_k_by_reaction
                .get(&reaction.id)
                .cloned()
                .ok_or_else(|| format!("missing merged logK for `{}`", reaction.id))
        })
        .collect::<Result<_, _>>()?;

    let equilibrium = EquilibriumModel {
        id: "m6-full-lab-aqueous-davies-25c".to_owned(),
        name: "M6 full virtual lab aqueous/gas/solid/redox model (Davies, 25 C)".to_owned(),
        solvent_species: "H2O".to_owned(),
        solvent_molar_mass,
        basis_species,
        activity_model,
        water_activity_model: co2_eq.water_activity_model,
        log_k_models,
        phases,
        gases,
        redox_couples,
        solvent_heat_capacity,
        species_components,
        standard_state_note: "Aqueous solute standard state: hypothetical ideal 1 mol/kg at 1 bar; water activity: ideal mole-fraction x_w; pure solid phases have unit activity; ideal gas fugacity f = p/(1 bar) in a fixed-volume headspace; pH = -log10(a_H+); T = 298.15 K only in the M6 full lab.".to_owned(),
        note: Some(
            "Combined full virtual lab model merging the approved curated M3 acid/base, M4 AgCl precipitation, M4 CO2 gas/heat and M4 Fe/O2 redox packs, plus selected Ca/K/F aqueous acid-base/complexation species and Calcite/Fluorite phases from the approved phreeqc.dat source pack. Canonical water autoprotolysis uses the PHREEQC phreeqc.dat line 212 analytical record (with its derived reaction enthalpy from the CO2 gas pack) instead of the standalone AgCl pack's wateq4f.dat line 676 record; all other shared species/reactions are chemically identical across components. Organic carbon in CH3COOH/CH3COO- is conserved as a separate C_org component so the disabled carbon redox couple is preserved while inorganic C(+4)/CO2 and Fe/O2 redox coexist in the same solution. Redox metadata retains the Fe/O2 enabled and N/S/C disabled couples. Kinetics rate laws are not included; timing remains Unknown for equilibrium states.".to_owned(),
        ),
    };

    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: "damalab-m6-lab-aqueous-davies-25c".to_owned(),
            name: "DamaLab M6 full virtual lab model (Davies, ideal gas, 25 C)".to_owned(),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(
                "Generated combined solver model for the M6 free-form virtual lab: approved curated acid/base, AgCl precipitation, carbonate/CO2 gas + heat and Fe/O2 redox chemistry plus selected Ca/K/F species and Calcite/Fluorite phases in one data pack with explicit conflict resolution and source provenance."
                    .to_owned(),
            ),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources,
        elements: Vec::new(),
        species,
        reactions,
        source_models: Vec::new(),
        transformations,
        equilibrium: Some(equilibrium),
        kinetics: None,
        gas_equilibrium: None,
        model_selection: None,
    };
    validate_combined_pack(&pack)
}

/// Prepare the combined full-lab pack as a solver model. This also verifies
/// that the merged model builds and conserves its basis/reaction structure.
pub fn prepare_m6_lab_pack(pack: &DataPack) -> Result<PreparedEquilibrium, String> {
    if pack.pack.id != "damalab-m6-lab-aqueous-davies-25c" {
        return Err(format!(
            "expected M6 full-lab pack `damalab-m6-lab-aqueous-davies-25c`, got `{}`",
            pack.pack.id
        ));
    }
    prepare_equilibrium_pack(pack)
}
