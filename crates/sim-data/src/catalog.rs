//! Per-source thermodynamic catalogs converted from approved raw datasets.
//!
//! Catalogs are generated, source-referenced records used by the automatic
//! model builder. They never modify raw imported files: every record keeps
//! its source id, source line, original tokens where relevant, and an
//! explicit conversion/exclusion report.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::chnosz::{ChnoszAqueousSpecies, parse_chnosz_organic_aq};
use crate::equilibrium::{phreeqc_reaction_enthalpy, selected_log_k};
use crate::formula::{ELEMENT_SYMBOLS, Formula, element_symbol};
use crate::models::{
    NasaSection, PhreeqcMasterSection, PhreeqcSpeciesSection, SourceModelRecord,
    TransformationRecord,
};
use crate::schema::{
    AccuracyLabel, DataPack, EquilibriumLogKRecord, EquilibriumValue, GasThermoIntervalRecord,
    Phase, PitzerParameterRecord, REFERENCE_TEMPERATURE_K, TemperatureRange, Uncertainty,
};

/// Version of the standalone thermodynamic catalog format.
pub const THERMO_CATALOG_SCHEMA_VERSION: u32 = 1;

/// Kind of thermodynamic catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CatalogKind {
    /// Aqueous model converted from a PHREEQC database file.
    AqueousPhreeqc,
    /// Ideal-gas / pure-condensed model converted from NASA CEA `thermo.inp`.
    GasCondensedNasa,
    /// Aqueous organic species converted from CHNOSZ OBIGT.
    OrganicAqueousChnosz,
}

/// Catalog identity and provenance metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogMetadata {
    /// Stable catalog id.
    pub id: String,
    /// Human-readable catalog name.
    pub name: String,
    /// Catalog version.
    pub version: String,
    /// Licence of the generated catalog record set.
    pub licence: String,
    /// Catalog kind.
    pub kind: CatalogKind,
    /// Source-faithful generated pack from which this catalog was converted.
    pub source_pack_id: String,
    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,
}

/// One catalog species record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogSpecies {
    /// Stable species identifier within the catalog.
    pub id: String,
    /// Human-readable species name as written by the source.
    pub name: String,
    /// Elemental formula without charge (empty only for the electron).
    pub formula: String,
    /// Charge in elementary-charge units.
    pub charge: i32,
    /// Species phase.
    pub phase: Phase,
    /// Element counts per formula unit (empty only for the electron).
    #[serde(default)]
    pub composition: BTreeMap<String, u32>,
    /// True only for the CEA/PHREEQC electron bookkeeping species.
    #[serde(default)]
    pub is_electron: bool,
    /// Optional standard molar Gibbs energy in J/mol from source data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_gibbs_j_per_mol: Option<f64>,
    /// Optional standard molar enthalpy in J/mol from source data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_enthalpy_j_per_mol: Option<f64>,
    /// Optional standard molar entropy in J/(mol*K) from source data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_entropy_j_per_mol_k: Option<f64>,
    /// Optional standard molar heat capacity in J/(mol*K) from source data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_heat_capacity_j_per_mol_k: Option<f64>,
    /// NASA-style standard Gibbs polynomial intervals (gas/condensed data).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nasa_intervals: Vec<GasThermoIntervalRecord>,
    /// Declared source id.
    pub source: String,
    /// Optional one-based source line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Signed stoichiometric term in a catalog reaction (products positive,
/// reactants negative).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogTerm {
    /// Species id (may be `e-` for electron bookkeeping).
    pub species: String,
    /// Signed stoichiometric coefficient.
    pub coefficient: f64,
}

/// One catalog aqueous/solution reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogReaction {
    /// Stable reaction id within the catalog.
    pub id: String,
    /// Optional reaction name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Signed net stoichiometric terms.
    pub terms: Vec<CatalogTerm>,
    /// Species defined by this reaction when it is a species-formation
    /// reaction, or `None` for master-species relations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defined_species: Option<String>,
    /// Source `log10 K(T)` model with provenance.
    pub log_k: EquilibriumLogKRecord,
    /// Optional source reaction enthalpy with provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_enthalpy: Option<EquilibriumValue>,
    /// Declared source id.
    pub source: String,
    /// Optional one-based source line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One catalog phase or gas record with its dissolution reaction into
/// catalog aqueous species.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogPhase {
    /// Stable phase id within the catalog.
    pub id: String,
    /// Human-readable phase/gas name.
    pub name: String,
    /// Neutral formula of the pure phase/gas.
    pub formula: String,
    /// Element counts per formula unit.
    pub composition: BTreeMap<String, u32>,
    /// Phase classification (`solid`, `liquid`, or `gas`).
    pub phase: Phase,
    /// Signed net aqueous dissolution terms (products positive, reactants
    /// negative); includes the phase formula as coefficient -1 conceptually.
    pub terms: Vec<CatalogTerm>,
    /// Source dissolution `log10 K(T)` model with provenance.
    pub log_k: EquilibriumLogKRecord,
    /// Optional source dissolution enthalpy with provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_enthalpy: Option<EquilibriumValue>,
    /// Declared source id.
    pub source: String,
    /// Optional one-based source line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One documented exclusion or conversion failure for a source record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogExclusion {
    /// One-based source line, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Record category (for example `solution_reaction`, `phase`, `species`).
    pub record_kind: String,
    /// Source identifier/token summary.
    pub record: String,
    /// Reason the record was not converted for solver use.
    pub reason: String,
}

/// Conversion reconciliation summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogConversionReport {
    /// Number of source-model records inspected.
    pub source_records: usize,
    /// Number of converted species records.
    pub converted_species: usize,
    /// Number of converted reaction records.
    pub converted_reactions: usize,
    /// Number of converted phase/gas records.
    pub converted_phases: usize,
    /// Number of converted Pitzer parameter records.
    pub converted_pitzer_parameters: usize,
    /// Number of source records excluded from solver-ready records.
    pub excluded_records: usize,
    /// Documented exclusions.
    #[serde(default)]
    pub exclusions: Vec<CatalogExclusion>,
    /// Non-exclusion warnings.
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Complete per-source thermodynamic catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThermoCatalog {
    /// Catalog schema version.
    pub schema_version: u32,
    /// Catalog metadata.
    pub catalog: CatalogMetadata,
    /// Declared sources retained from the source-faithful pack.
    pub sources: Vec<crate::schema::Source>,
    /// Conversion records linking catalog to imported files.
    pub transformations: Vec<TransformationRecord>,
    /// Species records.
    #[serde(default)]
    pub species: Vec<CatalogSpecies>,
    /// Reaction records (aqueous/kinetic-relation data).
    #[serde(default)]
    pub reactions: Vec<CatalogReaction>,
    /// Pure phases and gas components with dissolution reactions.
    #[serde(default)]
    pub phases: Vec<CatalogPhase>,
    /// Pitzer parameter records (pitzer.dat and related catalogs).
    #[serde(default)]
    pub pitzer_parameters: Vec<PitzerParameterRecord>,
    /// Recommended activity model name (`davies`, `pitzer`, etc.).
    #[serde(default)]
    pub default_activity_model: Option<String>,
    /// Element symbols present in catalog species (real chemical elements).
    #[serde(default)]
    pub elements: Vec<String>,
    /// Element reference-state species ids for gas/condensed catalogs.
    #[serde(default)]
    pub reference_states: BTreeMap<String, String>,
    /// All validated solution master species ids (PHREEQC catalogs).
    #[serde(default)]
    pub master_species: Vec<String>,
    /// Primary master species per real element (PHREEQC catalogs).
    #[serde(default)]
    pub primary_master_species: BTreeMap<String, String>,
    /// Conversion reconciliation report.
    pub conversion_report: CatalogConversionReport,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

const PHREEQC_PSEUDO_ELEMENTS: &[&str] =
    &["Hdg", "Oxg", "Mtg", "Ntg", "Sg", "E", "Fulvate", "Humate"];

/// Parse a species token such as `Ca+2`, `Fe(OH)2+`, `CO3-2`, or `e-` into
/// formula, charge, element composition, and electron flag.
pub fn parse_species_token(
    token: &str,
) -> Result<(String, BTreeMap<String, u32>, i32, bool), String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err("empty species token".to_owned());
    }
    if trimmed == "e-" {
        return Ok((String::new(), BTreeMap::new(), -1, true));
    }
    let bytes = trimmed.as_bytes();
    let mut sign_index = None;
    for (index, byte) in bytes.iter().enumerate() {
        if (*byte == b'+' || *byte == b'-') && index > 0 {
            let suffix = &trimmed[index + 1..];
            if suffix.bytes().all(|b| b.is_ascii_digit()) {
                sign_index = Some(index);
                break;
            }
        }
    }
    let (formula_text, charge) = if let Some(index) = sign_index {
        let sign = if bytes[index] == b'+' { 1 } else { -1 };
        let digits = &trimmed[index + 1..];
        let magnitude = if digits.is_empty() {
            1
        } else {
            digits
                .parse::<i32>()
                .map_err(|_| format!("invalid charge suffix in species `{token}`"))?
        };
        (&trimmed[..index], sign * magnitude)
    } else {
        (trimmed, 0)
    };
    if formula_text.is_empty() {
        return Err(format!("species `{token}` has no formula"));
    }
    let parsed = Formula::parse(formula_text).map_err(|error| {
        format!("species `{token}` has invalid formula `{formula_text}`: {error}")
    })?;
    let mut composition = BTreeMap::new();
    for (number, count) in parsed.iter() {
        let symbol = element_symbol(number)
            .ok_or_else(|| format!("unknown element number {number} in `{token}`"))?;
        composition.insert(symbol.to_owned(), count);
    }
    Ok((formula_text.to_owned(), composition, charge, false))
}

fn format_formula(composition: &BTreeMap<String, u32>) -> String {
    if composition.is_empty() {
        return "e".to_owned();
    }
    let mut items: Vec<(&str, u32)> = composition
        .iter()
        .map(|(symbol, count)| (symbol.as_str(), *count))
        .collect();
    let mut ordered = Vec::with_capacity(items.len());
    for special in ["C", "H"] {
        if let Some(position) = items.iter().position(|(symbol, _)| *symbol == special) {
            ordered.push(items.remove(position));
        }
    }
    items.sort_by(|a, b| a.0.cmp(b.0));
    ordered.extend(items);
    let mut text = String::new();
    for (symbol, count) in ordered {
        text.push_str(symbol);
        if count != 1 {
            text.push_str(&count.to_string());
        }
    }
    text
}

fn compose_terms(terms: &[(String, f64)]) -> Vec<CatalogTerm> {
    let mut map: BTreeMap<String, f64> = BTreeMap::new();
    for (species, coefficient) in terms {
        if coefficient.is_finite() && *coefficient != 0.0 {
            *map.entry(species.clone()).or_insert(0.0) += *coefficient;
        }
    }
    map.into_iter()
        .filter(|(_, coefficient)| coefficient.abs() > 1.0e-12)
        .map(|(species, coefficient)| CatalogTerm {
            species,
            coefficient,
        })
        .collect()
}

type ReactionSide = Vec<(String, f64)>;

fn parse_reaction_sides(reaction: &str) -> Result<(ReactionSide, ReactionSide), String> {
    let parts: Vec<&str> = reaction.split('=').collect();
    if parts.len() != 2 {
        return Err(format!(
            "reaction `{reaction}` must contain exactly one `=`"
        ));
    }
    let parse_side = |side: &str| -> Result<ReactionSide, String> {
        let tokens: Vec<&str> = side.split_whitespace().collect();
        let mut out = Vec::new();
        let mut index = 0usize;
        let mut sign = 1.0_f64;
        let mut pending_coefficient: Option<f64> = None;
        while index < tokens.len() {
            let token = tokens[index];
            if token == "+" {
                index += 1;
                continue;
            }
            if token == "-" {
                sign = -1.0;
                index += 1;
                continue;
            }
            if let Ok(value) = token.parse::<f64>() {
                if !value.is_finite() {
                    return Err(format!("non-finite coefficient `{token}` in `{reaction}`"));
                }
                pending_coefficient = Some(sign * value);
                sign = 1.0;
                index += 1;
                continue;
            }
            let coefficient = pending_coefficient.take().unwrap_or(1.0) * sign;
            sign = 1.0;
            out.push((token.to_owned(), coefficient));
            index += 1;
        }
        if sign != 1.0 || pending_coefficient.is_some() {
            return Err(format!("dangling sign or coefficient in `{reaction}`"));
        }
        Ok(out)
    };
    Ok((parse_side(parts[0])?, parse_side(parts[1])?))
}

fn balance_terms(
    terms: &[CatalogTerm],
    species_info: &BTreeMap<String, (BTreeMap<String, u32>, i32)>,
) -> Result<(), String> {
    let mut elements: BTreeMap<String, f64> = BTreeMap::new();
    let mut charge = 0.0;
    for term in terms {
        if term.species == "e-" {
            charge -= term.coefficient;
            continue;
        }
        let Some((composition, species_charge)) = species_info.get(&term.species) else {
            return Err(format!(
                "unknown species `{}` in reaction balance",
                term.species
            ));
        };
        charge += term.coefficient * f64::from(*species_charge);
        for (element, count) in composition {
            *elements.entry(element.clone()).or_insert(0.0) += term.coefficient * f64::from(*count);
        }
    }
    if charge.abs() > 1.0e-8 || elements.values().any(|value| value.abs() > 1.0e-8) {
        return Err(format!(
            "reaction is not balanced (charge residual {charge}, element residuals {elements:?})"
        ));
    }
    Ok(())
}

/// Build a PHREEQC aqueous catalog from a source-faithful generated pack.
pub fn build_phreeqc_catalog(
    source_pack: &DataPack,
    catalog_id: &str,
) -> Result<ThermoCatalog, String> {
    let source_id = source_pack
        .sources
        .iter()
        .find(|source| source.origin == crate::schema::Origin::Imported)
        .map(|source| source.id.clone())
        .ok_or_else(|| "PHREEQC source pack has no imported source".to_owned())?;
    let mut exclusions = Vec::new();
    let mut species_by_id: BTreeMap<String, CatalogSpecies> = BTreeMap::new();
    let mut species_info: BTreeMap<String, (BTreeMap<String, u32>, i32)> = BTreeMap::new();
    let mut master_species: BTreeSet<String> = BTreeSet::new();
    let mut primary_master_species: BTreeMap<String, String> = BTreeMap::new();
    let mut known_species: BTreeSet<String> = BTreeSet::new();
    known_species.insert("e-".to_owned());

    let mut source_record_count = 0usize;
    for record in &source_pack.source_models {
        if let SourceModelRecord::PhreeqcMasterSpecies {
            section: PhreeqcMasterSection::Solution,
            element,
            species,
            source_line,
            ..
        } = record
        {
            source_record_count += 1;
            if PHREEQC_PSEUDO_ELEMENTS.contains(&element.as_str()) {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "master_species".to_owned(),
                    record: format!("{element} -> {species}"),
                    reason: "PHREEQC pseudo-element/redox-uncoupled marker is not a periodic-table element".to_owned(),
                });
                continue;
            }
            master_species.insert(species.clone());
            known_species.insert(species.clone());
            if !element.contains('(')
                && element != "Alkalinity"
                && normalize_element_symbol(element).is_some()
            {
                primary_master_species
                    .entry(element.clone())
                    .or_insert_with(|| species.clone());
            }
            if species == "e-" {
                continue;
            }
            match parse_species_token(species) {
                Ok((formula, composition, charge, is_electron)) => {
                    if composition
                        .keys()
                        .any(|key| PHREEQC_PSEUDO_ELEMENTS.contains(&key.as_str()))
                    {
                        exclusions.push(CatalogExclusion {
                            source_line: Some(*source_line),
                            record_kind: "master_species".to_owned(),
                            record: species.clone(),
                            reason: "formula contains a PHREEQC pseudo-element".to_owned(),
                        });
                        continue;
                    }
                    let note = format!(
                        "PHREEQC master species for {} (source line {}).",
                        element, source_line
                    );
                    let catalog_species = CatalogSpecies {
                        id: species.clone(),
                        name: species.clone(),
                        formula,
                        charge,
                        phase: Phase::Aqueous,
                        composition: composition.clone(),
                        is_electron,
                        standard_gibbs_j_per_mol: None,
                        standard_enthalpy_j_per_mol: None,
                        standard_entropy_j_per_mol_k: None,
                        standard_heat_capacity_j_per_mol_k: None,
                        nasa_intervals: Vec::new(),
                        source: source_id.clone(),
                        source_line: Some(*source_line),
                        accuracy: AccuracyLabel::Unknown,
                        note: Some(note),
                    };
                    species_info.insert(species.clone(), (composition, charge));
                    species_by_id.insert(species.clone(), catalog_species);
                }
                Err(reason) => exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "master_species".to_owned(),
                    record: species.clone(),
                    reason,
                }),
            }
        }
    }
    source_record_count += source_pack
        .source_models
        .iter()
        .filter(|record| !matches!(record, SourceModelRecord::PhreeqcMasterSpecies { .. }))
        .count();

    let mut reactions: Vec<CatalogReaction> = Vec::new();
    let mut reaction_ids = BTreeSet::new();
    for record in &source_pack.source_models {
        if let SourceModelRecord::PhreeqcSpecies {
            section: PhreeqcSpeciesSection::Solution,
            reaction,
            options,
            source_line,
            ..
        } = record
        {
            let (lhs, rhs) = match parse_reaction_sides(reaction) {
                Ok(sides) => sides,
                Err(reason) => {
                    exclusions.push(CatalogExclusion {
                        source_line: Some(*source_line),
                        record_kind: "solution_reaction".to_owned(),
                        record: reaction.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let mut raw_terms: Vec<(String, f64)> = Vec::new();
            for (species, coefficient) in lhs {
                raw_terms.push((species, -coefficient));
            }
            for (species, coefficient) in rhs {
                raw_terms.push((species, coefficient));
            }
            let terms = compose_terms(&raw_terms);
            if terms.is_empty() {
                // Identity master reaction (`H+ = H+`); not a separate
                // reaction record.
                continue;
            }
            // Validate token formulas and collect any newly defined species.
            let mut new_species: Vec<String> = Vec::new();
            let mut invalid_reason: Option<String> = None;
            for term in &terms {
                if term.species == "e-" {
                    continue;
                }
                if let Ok((formula, composition, charge, is_electron)) =
                    parse_species_token(&term.species)
                {
                    if composition
                        .keys()
                        .any(|key| PHREEQC_PSEUDO_ELEMENTS.contains(&key.as_str()))
                    {
                        invalid_reason = Some(format!(
                            "species `{}` contains a PHREEQC pseudo-element",
                            term.species
                        ));
                        break;
                    }
                    if !known_species.contains(&term.species) {
                        new_species.push(term.species.clone());
                    }
                    if !species_by_id.contains_key(&term.species) && !is_electron {
                        // Keep parsed formula/charge ready; add when it is
                        // defined by the reaction (normally on RHS).
                        let _ = (formula, composition, charge);
                    }
                } else if let Err(reason) = parse_species_token(&term.species) {
                    invalid_reason = Some(reason);
                    break;
                }
            }
            if let Some(reason) = invalid_reason {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "solution_reaction".to_owned(),
                    record: reaction.clone(),
                    reason,
                });
                continue;
            }
            if new_species.len() > 1 {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "solution_reaction".to_owned(),
                    record: reaction.clone(),
                    reason: format!(
                        "reaction defines multiple new species {:?}; sequential PHREEQC parse expected one",
                        new_species
                    ),
                });
                continue;
            }
            let defined_species = new_species.first().cloned();
            if let Some(defined) = &defined_species {
                match parse_species_token(defined) {
                    Ok((formula, composition, charge, is_electron)) => {
                        if composition
                            .keys()
                            .any(|key| PHREEQC_PSEUDO_ELEMENTS.contains(&key.as_str()))
                        {
                            exclusions.push(CatalogExclusion {
                                source_line: Some(*source_line),
                                record_kind: "solution_reaction".to_owned(),
                                record: reaction.clone(),
                                reason: format!(
                                    "defined species `{defined}` contains a pseudo-element"
                                ),
                            });
                            continue;
                        }
                        let note = format!(
                            "PHREEQC solution species `{defined}` defined at source line {source_line}."
                        );
                        let catalog_species = CatalogSpecies {
                            id: defined.clone(),
                            name: defined.clone(),
                            formula,
                            charge,
                            phase: Phase::Aqueous,
                            composition: composition.clone(),
                            is_electron,
                            standard_gibbs_j_per_mol: None,
                            standard_enthalpy_j_per_mol: None,
                            standard_entropy_j_per_mol_k: None,
                            standard_heat_capacity_j_per_mol_k: None,
                            nasa_intervals: Vec::new(),
                            source: source_id.clone(),
                            source_line: Some(*source_line),
                            accuracy: AccuracyLabel::Unknown,
                            note: Some(note),
                        };
                        species_info.insert(defined.clone(), (composition, charge));
                        species_by_id.insert(defined.clone(), catalog_species);
                    }
                    Err(reason) => {
                        exclusions.push(CatalogExclusion {
                            source_line: Some(*source_line),
                            record_kind: "solution_reaction".to_owned(),
                            record: reaction.clone(),
                            reason,
                        });
                        continue;
                    }
                }
            }
            // Every participant must be known now (masters, e-, or defined).
            for term in &terms {
                if term.species == "e-" {
                    continue;
                }
                if !species_info.contains_key(&term.species) {
                    invalid_reason = Some(format!("unknown species `{}`", term.species));
                    break;
                }
            }
            if let Some(reason) = invalid_reason {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "solution_reaction".to_owned(),
                    record: reaction.clone(),
                    reason,
                });
                continue;
            }
            if let Err(reason) = balance_terms(&terms, &species_info) {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "solution_reaction".to_owned(),
                    record: reaction.clone(),
                    reason,
                });
                continue;
            }
            let selected_log_k = match selected_log_k(options, reaction) {
                Ok(value) => value,
                Err(reason) => {
                    exclusions.push(CatalogExclusion {
                        source_line: Some(*source_line),
                        record_kind: "solution_reaction".to_owned(),
                        record: reaction.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let reaction_enthalpy = match phreeqc_reaction_enthalpy(
                options,
                reaction,
                &source_id,
                *source_line,
                &selected_log_k.model,
            ) {
                Ok(value) => value,
                Err(reason) => {
                    exclusions.push(CatalogExclusion {
                        source_line: Some(*source_line),
                        record_kind: "solution_reaction".to_owned(),
                        record: reaction.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let id = format!("phreeqc_rxn_{source_line}");
            if !reaction_ids.insert(id.clone()) {
                continue;
            }
            let log_k = EquilibriumLogKRecord {
                reaction: id.clone(),
                model: selected_log_k.model,
                uncertainty: Uncertainty::NotStated,
                temperature_range: TemperatureRange::Valid {
                    min_k: REFERENCE_TEMPERATURE_K,
                    max_k: REFERENCE_TEMPERATURE_K,
                },
                source: source_id.clone(),
                accuracy: AccuracyLabel::Unknown,
                source_line: Some(*source_line),
                note: Some(selected_log_k.note),
                reaction_enthalpy: reaction_enthalpy.clone(),
            };
            reactions.push(CatalogReaction {
                id: id.clone(),
                name: defined_species.clone(),
                terms,
                defined_species: defined_species.clone(),
                log_k,
                reaction_enthalpy,
                source: source_id.clone(),
                source_line: Some(*source_line),
                accuracy: AccuracyLabel::Unknown,
                note: Some(format!("Source reaction: `{reaction}`")),
            });
            for species in &new_species {
                known_species.insert(species.clone());
            }
        }
    }

    // Phases and gases.
    let mut phases: Vec<CatalogPhase> = Vec::new();
    for record in &source_pack.source_models {
        if let SourceModelRecord::PhreeqcPhase {
            name,
            reaction,
            options,
            source_line,
            ..
        } = record
        {
            let (lhs, rhs) = match parse_reaction_sides(reaction) {
                Ok(sides) => sides,
                Err(reason) => {
                    exclusions.push(CatalogExclusion {
                        source_line: Some(*source_line),
                        record_kind: "phase".to_owned(),
                        record: name.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let Some((phase_token, phase_coefficient)) = lhs.first() else {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "phase".to_owned(),
                    record: name.clone(),
                    reason: "phase reaction has no left-hand phase formula".to_owned(),
                });
                continue;
            };
            if *phase_coefficient <= 0.0 || (phase_coefficient - 1.0).abs() > 1.0e-9 {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "phase".to_owned(),
                    record: name.clone(),
                    reason: format!(
                        "phase has unexpected stoichiometric coefficient {phase_coefficient}"
                    ),
                });
                continue;
            }
            let (phase_formula, phase_composition, phase_charge, is_electron) =
                match parse_species_token(phase_token) {
                    Ok(value) => value,
                    Err(reason) => {
                        exclusions.push(CatalogExclusion {
                            source_line: Some(*source_line),
                            record_kind: "phase".to_owned(),
                            record: name.clone(),
                            reason: format!("phase formula `{phase_token}`: {reason}"),
                        });
                        continue;
                    }
                };
            if is_electron || phase_charge != 0 {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "phase".to_owned(),
                    record: name.clone(),
                    reason: "charged or electron phase formula is not a pure neutral phase"
                        .to_owned(),
                });
                continue;
            }
            if phase_composition
                .keys()
                .any(|key| PHREEQC_PSEUDO_ELEMENTS.contains(&key.as_str()))
            {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "phase".to_owned(),
                    record: name.clone(),
                    reason: "phase formula contains a PHREEQC pseudo-element".to_owned(),
                });
                continue;
            }
            let mut aqueous_terms: Vec<(String, f64)> = Vec::new();
            let mut valid = true;
            for (species, coefficient) in &lhs[1..] {
                if species == "e-" || !species_info.contains_key(species) {
                    valid = false;
                    break;
                }
                aqueous_terms.push((species.clone(), -coefficient));
            }
            if valid {
                for (species, coefficient) in &rhs {
                    if species == "e-" || !species_info.contains_key(species) {
                        valid = false;
                        break;
                    }
                    aqueous_terms.push((species.clone(), *coefficient));
                }
            }
            if !valid {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "phase".to_owned(),
                    record: name.clone(),
                    reason: "phase reaction references unknown or non-aqueous species".to_owned(),
                });
                continue;
            }
            let terms = compose_terms(&aqueous_terms);
            let mut balance_map = species_info.clone();
            balance_map.insert(
                phase_token.clone(),
                (phase_composition.clone(), phase_charge),
            );
            let mut check_terms = terms.clone();
            check_terms.push(CatalogTerm {
                species: phase_token.clone(),
                coefficient: -1.0,
            });
            if let Err(reason) = balance_terms(&check_terms, &balance_map) {
                exclusions.push(CatalogExclusion {
                    source_line: Some(*source_line),
                    record_kind: "phase".to_owned(),
                    record: name.clone(),
                    reason,
                });
                continue;
            }
            let selected_log_k = match selected_log_k(options, reaction) {
                Ok(value) => value,
                Err(reason) => {
                    exclusions.push(CatalogExclusion {
                        source_line: Some(*source_line),
                        record_kind: "phase".to_owned(),
                        record: name.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let reaction_enthalpy = match phreeqc_reaction_enthalpy(
                options,
                reaction,
                &source_id,
                *source_line,
                &selected_log_k.model,
            ) {
                Ok(value) => value,
                Err(reason) => {
                    exclusions.push(CatalogExclusion {
                        source_line: Some(*source_line),
                        record_kind: "phase".to_owned(),
                        record: name.clone(),
                        reason,
                    });
                    continue;
                }
            };
            let is_gas = name.ends_with("(g)");
            let phase_kind = if is_gas { Phase::Gas } else { Phase::Solid };
            let id = format!("phreeqc_phase_{source_line}");
            let log_k = EquilibriumLogKRecord {
                reaction: id.clone(),
                model: selected_log_k.model,
                uncertainty: Uncertainty::NotStated,
                temperature_range: TemperatureRange::Valid {
                    min_k: REFERENCE_TEMPERATURE_K,
                    max_k: REFERENCE_TEMPERATURE_K,
                },
                source: source_id.clone(),
                accuracy: AccuracyLabel::Unknown,
                source_line: Some(*source_line),
                note: Some(selected_log_k.note),
                reaction_enthalpy: reaction_enthalpy.clone(),
            };
            phases.push(CatalogPhase {
                id: id.clone(),
                name: name.clone(),
                formula: format_formula(&phase_composition),
                composition: phase_composition,
                phase: phase_kind,
                terms,
                log_k,
                reaction_enthalpy,
                source: source_id.clone(),
                source_line: Some(*source_line),
                accuracy: AccuracyLabel::Unknown,
                note: Some(format!(
                    "Source phase reaction: `{reaction}` (formula token `{phase_formula}`)"
                )),
            });
        }
    }

    // Pitzer parameter records.
    let mut pitzer_parameters = Vec::new();
    for record in &source_pack.source_models {
        if let SourceModelRecord::PhreeqcPitzerParameter {
            parameter,
            components,
            values,
            source_line,
            accuracy,
            ..
        } = record
        {
            pitzer_parameters.push(PitzerParameterRecord {
                kind: parameter.trim_start_matches('-').to_ascii_lowercase(),
                components: components.clone(),
                values: values.clone(),
                source: source_id.clone(),
                source_line: Some(*source_line),
                accuracy: *accuracy,
                note: None,
            });
        }
    }

    let mut all_elements: BTreeSet<String> = BTreeSet::new();
    for species in species_by_id.values() {
        for element in species.composition.keys() {
            if !PHREEQC_PSEUDO_ELEMENTS.contains(&element.as_str()) {
                all_elements.insert(element.clone());
            }
        }
    }

    let activity_model = if !pitzer_parameters.is_empty() {
        Some("pitzer".to_owned())
    } else {
        Some("davies".to_owned())
    };
    let converted_species = species_by_id.len();
    let converted_reactions = reactions.len();
    let converted_phases = phases.len();
    let converted_pitzer_parameters = pitzer_parameters.len();
    let excluded_records = exclusions.len();
    let mut species: Vec<CatalogSpecies> = species_by_id.into_values().collect();
    species.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(ThermoCatalog {
        schema_version: THERMO_CATALOG_SCHEMA_VERSION,
        catalog: CatalogMetadata {
            id: catalog_id.to_owned(),
            name: format!("PHREEQC catalog {}", source_pack.pack.id),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            kind: CatalogKind::AqueousPhreeqc,
            source_pack_id: source_pack.pack.id.clone(),
            description: Some(
                "Full mechanical conversion of approved PHREEQC solution species, phases, gases and Pitzer parameters. RATES/exchange/surface records are preserved in the raw source pack and excluded from solver records with reported reasons.".to_owned(),
            ),
        },
        sources: source_pack.sources.clone(),
        transformations: source_pack.transformations.clone(),
        species,
        reactions,
        phases,
        pitzer_parameters,
        default_activity_model: activity_model,
        elements: all_elements.into_iter().collect(),
        reference_states: BTreeMap::new(),
        master_species: master_species.into_iter().collect(),
        primary_master_species,
        conversion_report: CatalogConversionReport {
            source_records: source_record_count,
            converted_species,
            converted_reactions,
            converted_phases,
            converted_pitzer_parameters,
            excluded_records,
            exclusions,
            warnings: Vec::new(),
        },
        note: Some("Only 298.15 K is validated for PHREEQC conversion because source temperature ranges are not stated per record.".to_owned()),
    })
}

fn normalize_element_symbol(raw: &str) -> Option<&'static str> {
    let uppercase = raw.trim().to_ascii_uppercase();
    ELEMENT_SYMBOLS
        .iter()
        .copied()
        .find(|symbol| symbol.to_ascii_uppercase() == uppercase)
}

fn cea_reference_priority(
    element: &str,
    name: &str,
    phase: Phase,
    atom_count: u32,
) -> (u8, u8, u32, String) {
    let gas_element = matches!(
        element,
        "H" | "He" | "N" | "O" | "F" | "Ne" | "Cl" | "Ar" | "Kr" | "Xe" | "Rn"
    );
    let phase_rank = if gas_element {
        match phase {
            Phase::Gas => 0,
            Phase::Liquid => 1,
            _ => 2,
        }
    } else {
        match phase {
            Phase::Solid => 0,
            Phase::Liquid => 1,
            _ => 2,
        }
    };
    let name_bonus = if name.contains("(gr)") || name.contains("(cr)") || name.ends_with("(cr)") {
        0
    } else if name.contains("(L)") || name.contains("(l)") {
        1
    } else {
        2
    };
    (phase_rank, name_bonus, atom_count, name.to_owned())
}

/// Build a NASA CEA gas/condensed catalog from the source-faithful
/// `thermo.inp` pack.
pub fn build_nasa_catalog(
    source_pack: &DataPack,
    catalog_id: &str,
) -> Result<ThermoCatalog, String> {
    let source_id = source_pack
        .sources
        .iter()
        .find(|source| source.origin == crate::schema::Origin::Imported)
        .map(|source| source.id.clone())
        .ok_or_else(|| "NASA source pack has no imported source".to_owned())?;
    let mut exclusions = Vec::new();
    let mut species: Vec<CatalogSpecies> = Vec::new();
    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    type ReferenceCandidate = (u8, u8, u32, String, String);
    let mut reference_candidates: BTreeMap<String, Vec<ReferenceCandidate>> = BTreeMap::new();
    let source_records = source_pack
        .source_models
        .iter()
        .filter(|record| matches!(record, SourceModelRecord::NasaThermoSpecies { .. }))
        .count();
    for record in &source_pack.source_models {
        let SourceModelRecord::NasaThermoSpecies {
            section,
            name,
            phase_code,
            standard_enthalpy_j_per_mol,
            elements,
            intervals,
            source_line,
            ..
        } = record
        else {
            continue;
        };
        if *section == NasaSection::Reactants && intervals.is_empty() {
            exclusions.push(CatalogExclusion {
                source_line: Some(*source_line),
                record_kind: "nasa_species".to_owned(),
                record: name.clone(),
                reason:
                    "reactant-only record has zero thermodynamic intervals; not a Gibbs species"
                        .to_owned(),
            });
            continue;
        }
        if intervals.is_empty() {
            exclusions.push(CatalogExclusion {
                source_line: Some(*source_line),
                record_kind: "nasa_species".to_owned(),
                record: name.clone(),
                reason: "species has no thermodynamic intervals".to_owned(),
            });
            continue;
        }
        let mut composition = BTreeMap::new();
        let mut charge = 0i32;
        let mut valid = true;
        let mut reason = String::new();
        let mut is_electron = false;
        if name == "e-" {
            is_electron = true;
            charge = -1;
        } else {
            for element in elements {
                if element.element.eq_ignore_ascii_case("E") {
                    if !element.atoms.is_finite()
                        || (element.atoms - element.atoms.round()).abs() > 1.0e-9
                    {
                        valid = false;
                        reason = "non-integer electron count".to_owned();
                        break;
                    }
                    charge -= element.atoms.round() as i32;
                    continue;
                }
                let Some(symbol) = normalize_element_symbol(&element.element) else {
                    valid = false;
                    reason = format!("unsupported CEA element `{}`", element.element);
                    break;
                };
                if !element.atoms.is_finite()
                    || element.atoms <= 0.0
                    || (element.atoms - element.atoms.round()).abs() > 1.0e-9
                {
                    valid = false;
                    reason = format!(
                        "non-integer or invalid atom count for `{}`",
                        element.element
                    );
                    break;
                }
                let count = element.atoms.round() as u32;
                if count == 0 {
                    continue;
                }
                *composition.entry(symbol.to_owned()).or_insert(0u32) += count;
            }
        }
        if !valid {
            exclusions.push(CatalogExclusion {
                source_line: Some(*source_line),
                record_kind: "nasa_species".to_owned(),
                record: name.clone(),
                reason,
            });
            continue;
        }
        if composition.is_empty() && !is_electron {
            exclusions.push(CatalogExclusion {
                source_line: Some(*source_line),
                record_kind: "nasa_species".to_owned(),
                record: name.clone(),
                reason: "species has no real element composition".to_owned(),
            });
            continue;
        }
        let mut converted_intervals = Vec::new();
        for interval in intervals {
            if interval.coefficients.len() != 9
                || interval.coefficients.iter().any(|value| !value.is_finite())
                || !interval.temperature_low_k.is_finite()
                || !interval.temperature_high_k.is_finite()
                || interval.temperature_low_k <= 0.0
                || interval.temperature_high_k < interval.temperature_low_k
            {
                valid = false;
                reason = "invalid NASA thermodynamic interval".to_owned();
                break;
            }
            converted_intervals.push(GasThermoIntervalRecord {
                temperature_low_k: interval.temperature_low_k,
                temperature_high_k: interval.temperature_high_k,
                coefficients: interval.coefficients.clone(),
            });
        }
        if !valid {
            exclusions.push(CatalogExclusion {
                source_line: Some(*source_line),
                record_kind: "nasa_species".to_owned(),
                record: name.clone(),
                reason,
            });
            continue;
        }
        let phase = if *phase_code == 0 {
            Phase::Gas
        } else if name.contains("(L)") || name.contains("(l)") {
            Phase::Liquid
        } else {
            Phase::Solid
        };
        let formula = format_formula(&composition);
        let mut id = name.clone();
        if !used_ids.insert(id.clone()) {
            id = format!("{name}@{source_line}");
            used_ids.insert(id.clone());
        }
        let note = format!(
            "NASA CEA {} species (phase code {}, source line {}).",
            match section {
                NasaSection::Products => "product",
                NasaSection::Reactants => "reactant",
            },
            phase_code,
            source_line
        );
        let element_count = composition.values().sum::<u32>();
        if formula != "e"
            && (standard_enthalpy_j_per_mol.abs() <= 1.0e-6)
            && composition.len() == 1
            && converted_intervals.iter().any(|interval| {
                interval.temperature_low_k <= REFERENCE_TEMPERATURE_K
                    && interval.temperature_high_k >= REFERENCE_TEMPERATURE_K
            })
        {
            let element = composition.keys().next().cloned().unwrap_or_default();
            reference_candidates
                .entry(element.clone())
                .or_default()
                .push((
                    cea_reference_priority(&element, name, phase, element_count).0,
                    cea_reference_priority(&element, name, phase, element_count).1,
                    element_count,
                    name.clone(),
                    id.clone(),
                ));
        }
        species.push(CatalogSpecies {
            id,
            name: name.clone(),
            formula,
            charge,
            phase,
            composition,
            is_electron,
            standard_gibbs_j_per_mol: None,
            standard_enthalpy_j_per_mol: Some(*standard_enthalpy_j_per_mol),
            standard_entropy_j_per_mol_k: None,
            standard_heat_capacity_j_per_mol_k: None,
            nasa_intervals: converted_intervals,
            source: source_id.clone(),
            source_line: Some(*source_line),
            accuracy: AccuracyLabel::Unknown,
            note: Some(note),
        });
    }
    let mut reference_states = BTreeMap::new();
    for (element, mut candidates) in reference_candidates {
        candidates.sort();
        if let Some((_, _, _, _, id)) = candidates.first() {
            reference_states.insert(element, id.clone());
        }
    }
    let mut present_elements: BTreeSet<String> = BTreeSet::new();
    for item in &species {
        for element in item.composition.keys() {
            present_elements.insert(element.clone());
        }
    }
    let converted_species = species.len();
    let excluded_records = exclusions.len();
    Ok(ThermoCatalog {
        schema_version: THERMO_CATALOG_SCHEMA_VERSION,
        catalog: CatalogMetadata {
            id: catalog_id.to_owned(),
            name: format!("NASA CEA catalog {}", source_pack.pack.id),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            kind: CatalogKind::GasCondensedNasa,
            source_pack_id: source_pack.pack.id.clone(),
            description: Some(
                "Full mechanical conversion of NASA CEA thermo.inp gas, liquid and condensed species with nine-coefficient NASA Gibbs polynomial intervals. Transport data remain in the source pack and are not used by the equilibrium solver.".to_owned(),
            ),
        },
        sources: source_pack.sources.clone(),
        transformations: source_pack.transformations.clone(),
        species,
        reactions: Vec::new(),
        phases: Vec::new(),
        pitzer_parameters: Vec::new(),
        default_activity_model: Some("ideal_gas_pure_condensed".to_owned()),
        elements: present_elements.into_iter().collect(),
        reference_states,
        master_species: Vec::new(),
        primary_master_species: BTreeMap::new(),
        conversion_report: CatalogConversionReport {
            source_records,
            converted_species,
            converted_reactions: 0,
            converted_phases: 0,
            converted_pitzer_parameters: 0,
            excluded_records,
            exclusions,
            warnings: Vec::new(),
        },
        note: Some("NASA polynomial validity is limited to each species' stated temperature intervals. Charged gas ions are converted with charge from the CEA E (electron) count; equilibrium solving includes a charge constraint.".to_owned()),
    })
}

/// Build a CHNOSZ OBIGT catalog from raw CSV bytes and import metadata.
pub fn build_chnosz_catalog(
    csv_bytes: &[u8],
    source: crate::schema::Source,
    input_file: &str,
    input_sha256: &str,
    catalog_id: &str,
) -> Result<ThermoCatalog, String> {
    let rows: Vec<ChnoszAqueousSpecies> = parse_chnosz_organic_aq(csv_bytes)
        .map_err(|error| format!("CHNOSZ parse error: {error}"))?;
    let mut exclusions = Vec::new();
    let mut species = Vec::new();
    let mut used_ids: BTreeSet<String> = BTreeSet::new();
    let mut present_elements: BTreeSet<String> = BTreeSet::new();
    for row in &rows {
        let (formula, composition, charge, is_electron) = match parse_species_token(&row.formula) {
            Ok(value) => value,
            Err(reason) => {
                exclusions.push(CatalogExclusion {
                    source_line: Some(row.source_line),
                    record_kind: "chnosz_species".to_owned(),
                    record: row.name.clone(),
                    reason,
                });
                continue;
            }
        };
        if is_electron || composition.is_empty() {
            exclusions.push(CatalogExclusion {
                source_line: Some(row.source_line),
                record_kind: "chnosz_species".to_owned(),
                record: row.name.clone(),
                reason: "species has no real element composition".to_owned(),
            });
            continue;
        }
        let unit_factor = match row.energy_unit.as_str() {
            "cal" => 4.184_f64,
            "J" => 1.0_f64,
            other => {
                exclusions.push(CatalogExclusion {
                    source_line: Some(row.source_line),
                    record_kind: "chnosz_species".to_owned(),
                    record: row.name.clone(),
                    reason: format!("unsupported CHNOSZ energy unit `{other}`"),
                });
                continue;
            }
        };
        let gibbs = row.numeric("G").map(|value| value * unit_factor);
        let enthalpy = row.numeric("H").map(|value| value * unit_factor);
        let entropy = row.numeric("S").map(|value| value * unit_factor);
        let heat_capacity = row.numeric("Cp").map(|value| value * unit_factor);
        if gibbs.is_none() {
            exclusions.push(CatalogExclusion {
                source_line: Some(row.source_line),
                record_kind: "chnosz_species".to_owned(),
                record: row.name.clone(),
                reason: "missing Gibbs energy value".to_owned(),
            });
            continue;
        }
        let mut id = row
            .abbreviation
            .clone()
            .unwrap_or_else(|| row.name.replace(' ', "_"));
        if !used_ids.insert(id.clone()) {
            id = format!("{id}@{}", row.source_line);
            used_ids.insert(id.clone());
        }
        for element in composition.keys() {
            present_elements.insert(element.clone());
        }
        species.push(CatalogSpecies {
            id,
            name: row.name.clone(),
            formula,
            charge,
            phase: Phase::Aqueous,
            composition,
            is_electron: false,
            standard_gibbs_j_per_mol: gibbs,
            standard_enthalpy_j_per_mol: enthalpy,
            standard_entropy_j_per_mol_k: entropy,
            standard_heat_capacity_j_per_mol_k: heat_capacity,
            nasa_intervals: Vec::new(),
            source: source.id.clone(),
            source_line: Some(row.source_line),
            accuracy: AccuracyLabel::Unknown,
            note: Some(format!(
                "CHNOSZ OBIGT aqueous species row; source reference {}; state {}; energy unit {} converted to J with factor {unit_factor}.",
                row.primary_reference, row.state, row.energy_unit
            )),
        });
    }
    let converted_species = species.len();
    let excluded_records = exclusions.len();
    Ok(ThermoCatalog {
        schema_version: THERMO_CATALOG_SCHEMA_VERSION,
        catalog: CatalogMetadata {
            id: catalog_id.to_owned(),
            name: "CHNOSZ OBIGT aqueous organic catalog".to_owned(),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            kind: CatalogKind::OrganicAqueousChnosz,
            source_pack_id: source.id.clone(),
            description: Some(
                "Full conversion of approved CHNOSZ OBIGT organic_aq.csv aqueous organic records for offline molecule lookup and coverage. Solver model assembly for CHNOSZ is not yet combined with the PHREEQC aqueous solvent model.".to_owned(),
            ),
        },
        sources: vec![source.clone()],
        transformations: vec![TransformationRecord {
            source: source.id.clone(),
            input_file: input_file.to_owned(),
            input_sha256: input_sha256.to_owned(),
            method: "DamaLab thermodynamic catalog CHNOSZ OBIGT v1".to_owned(),
            reason: "Convert all source-faithful organic aqueous species rows into catalog species with original G/H/S/Cp fields in calorie units converted explicitly to joules; raw CSV retained.".to_owned(),
            original_retained: true,
        }],
        species,
        reactions: Vec::new(),
        phases: Vec::new(),
        pitzer_parameters: Vec::new(),
        default_activity_model: None,
        elements: present_elements.into_iter().collect(),
        reference_states: BTreeMap::new(),
        master_species: Vec::new(),
        primary_master_species: BTreeMap::new(),
        conversion_report: CatalogConversionReport {
            source_records: rows.len(),
            converted_species,
            converted_reactions: 0,
            converted_phases: 0,
            converted_pitzer_parameters: 0,
            excluded_records,
            exclusions,
            warnings: Vec::new(),
        },
        note: Some("CHNOSZ organic records are source-faithful lookup data; no automatic aqueous equilibrium model is built from CHNOSZ alone in this release.".to_owned()),
    })
}
