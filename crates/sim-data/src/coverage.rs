//! Machine-readable coverage reporting across catalogs, elements, phases and
//! pipeline tiers. Reports are derived from catalog contents and never
//! hand-edited.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::catalog::{CatalogKind, ThermoCatalog};
use crate::formula::{ELEMENT_SYMBOLS, atomic_number, element_symbol};
use crate::molecule::{MoleculeAnalysis, analyze_molecule};
use crate::schema::Phase;

/// Version of the coverage report format.
pub const COVERAGE_REPORT_SCHEMA_VERSION: u32 = 1;

/// Per-catalog reconciliation summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CatalogCoverageSummary {
    /// Catalog id.
    pub catalog_id: String,
    /// Catalog kind.
    pub kind: CatalogKind,
    /// Catalog version.
    pub version: String,
    /// Source-faithful pack id.
    pub source_pack_id: String,
    /// Number of source records inspected.
    pub source_records: usize,
    /// Number of converted species.
    pub converted_species: usize,
    /// Number of converted reactions.
    pub converted_reactions: usize,
    /// Number of converted phases/gases.
    pub converted_phases: usize,
    /// Number of converted Pitzer parameters.
    pub converted_pitzer_parameters: usize,
    /// Number of excluded source records.
    pub excluded_records: usize,
    /// Exclusion counts by record kind.
    pub exclusions_by_kind: BTreeMap<String, usize>,
    /// Full exclusion report retained.
    pub exclusions: Vec<crate::catalog::CatalogExclusion>,
    /// Element symbols present in converted species.
    pub elements: Vec<String>,
}

/// One element row in the coverage matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ElementCoverage {
    /// Atomic number 1..=118.
    pub atomic_number: u8,
    /// Element symbol.
    pub symbol: String,
    /// Catalogs containing at least one species with this element.
    pub catalogs: Vec<String>,
    /// Aqueous species count.
    pub aqueous_species: usize,
    /// Gas species count.
    pub gas_species: usize,
    /// Condensed liquid/solid species count.
    pub condensed_species: usize,
    /// Total species count.
    pub total_species: usize,
    /// True when at least one species record has a thermodynamic property
    /// representation usable by a solver or pipeline tier.
    pub has_thermo_record: bool,
    /// True when the element is in the supported Joback atom domain (the
    /// estimator additionally requires supported group fragments).
    pub joback_atom_domain: bool,
    /// Availability status (`available`, `partial`, `missing`).
    pub status: String,
}

/// Summary of one tier's availability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TierCoverage {
    /// Database lookup across catalogs.
    pub database: String,
    /// Structure-based estimation.
    pub estimation: String,
    /// Optional native quantum adapter.
    pub quantum_native: String,
    /// WebAssembly quantum tier.
    pub quantum_wasm: String,
}

/// Complete coverage report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoverageReport {
    /// Report schema version.
    pub schema_version: u32,
    /// Catalog summaries.
    pub catalogs: Vec<CatalogCoverageSummary>,
    /// Element coverage matrix for all 118 elements.
    pub elements: Vec<ElementCoverage>,
    /// Selected-element coverage summary, when a selection was requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_elements: Option<Vec<String>>,
    /// Species counts inside the selected-element closure (includes solvent
    /// H/O only for aqueous catalogs), when requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection_species: Option<usize>,
    /// Molecule pipeline analysis, when requested.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub molecule_query: Option<MoleculeAnalysis>,
    /// Tier capability summary.
    pub tiers: TierCoverage,
    /// Important coverage caveats.
    pub caveats: Vec<String>,
}

const JOBACK_ELEMENTS: &[&str] = &["C", "H", "N", "O", "S", "F", "Cl", "Br", "I"];

/// Generate a coverage report from catalogs and optional selection/query.
pub fn generate_coverage_report(
    catalogs: &[&ThermoCatalog],
    selected_elements: Option<&[String]>,
    molecule_query: Option<&str>,
) -> CoverageReport {
    let mut catalog_summaries = Vec::new();
    let mut element_maps: BTreeMap<u8, ElementCoverage> = ELEMENT_SYMBOLS
        .iter()
        .enumerate()
        .map(|(index, symbol)| {
            let atomic_number = u8::try_from(index + 1).unwrap_or(1);
            (
                atomic_number,
                ElementCoverage {
                    atomic_number,
                    symbol: (*symbol).to_owned(),
                    catalogs: Vec::new(),
                    aqueous_species: 0,
                    gas_species: 0,
                    condensed_species: 0,
                    total_species: 0,
                    has_thermo_record: false,
                    joback_atom_domain: JOBACK_ELEMENTS.contains(symbol),
                    status: "missing".to_owned(),
                },
            )
        })
        .collect();
    let mut element_catalogs: BTreeMap<u8, BTreeSet<String>> = BTreeMap::new();
    for catalog in catalogs {
        let mut exclusions_by_kind: BTreeMap<String, usize> = BTreeMap::new();
        for exclusion in &catalog.conversion_report.exclusions {
            *exclusions_by_kind
                .entry(exclusion.record_kind.clone())
                .or_insert(0) += 1;
        }
        let mut present_elements = BTreeSet::new();
        for species in &catalog.species {
            for element in species.composition.keys() {
                if let Some(number) = atomic_number(element) {
                    present_elements.insert(number);
                    if let Some(row) = element_maps.get_mut(&number) {
                        match species.phase {
                            Phase::Aqueous => row.aqueous_species += 1,
                            Phase::Gas => row.gas_species += 1,
                            Phase::Liquid | Phase::Solid => row.condensed_species += 1,
                        }
                        row.total_species += 1;
                        if !species.nasa_intervals.is_empty()
                            || species.standard_gibbs_j_per_mol.is_some()
                            || species.standard_enthalpy_j_per_mol.is_some()
                        {
                            row.has_thermo_record = true;
                        }
                    }
                    if catalog.pitzer_parameters.iter().any(|parameter| {
                        parameter.components.iter().any(|component| {
                            catalog
                                .species
                                .iter()
                                .find(|item| item.id == *component)
                                .is_some_and(|item| item.composition.contains_key(element))
                        })
                    }) {
                        // Pitzer parameters do not add species counts.
                    }
                    element_catalogs
                        .entry(number)
                        .or_default()
                        .insert(catalog.catalog.id.clone());
                }
            }
        }
        catalog_summaries.push(CatalogCoverageSummary {
            catalog_id: catalog.catalog.id.clone(),
            kind: catalog.catalog.kind,
            version: catalog.catalog.version.clone(),
            source_pack_id: catalog.catalog.source_pack_id.clone(),
            source_records: catalog.conversion_report.source_records,
            converted_species: catalog.conversion_report.converted_species,
            converted_reactions: catalog.conversion_report.converted_reactions,
            converted_phases: catalog.conversion_report.converted_phases,
            converted_pitzer_parameters: catalog.conversion_report.converted_pitzer_parameters,
            excluded_records: catalog.conversion_report.excluded_records,
            exclusions_by_kind,
            exclusions: catalog.conversion_report.exclusions.clone(),
            elements: present_elements
                .iter()
                .filter_map(|number| element_symbol(*number).map(str::to_owned))
                .collect(),
        });
    }
    for (number, row) in &mut element_maps {
        if let Some(catalog_ids) = element_catalogs.get(number) {
            row.catalogs = catalog_ids.iter().cloned().collect();
        }
        row.status = if row.total_species == 0 {
            "missing".to_owned()
        } else if catalogs.iter().all(|catalog| {
            catalog.catalog.kind == CatalogKind::OrganicAqueousChnosz || !row.has_thermo_record
        }) && row.aqueous_species == 0
            && row.gas_species == 0
        {
            "partial".to_owned()
        } else {
            "available".to_owned()
        };
    }
    let elements: Vec<ElementCoverage> = element_maps.into_values().collect();
    let selection_elements = selected_elements.map(|values| values.to_vec());
    let selection_species = selected_elements.map(|values| {
        let selected: BTreeSet<String> = values.iter().cloned().collect();
        catalogs
            .iter()
            .map(|catalog| {
                catalog
                    .species
                    .iter()
                    .filter(|species| {
                        species.composition.keys().all(|element| {
                            selected.contains(element) || matches!(element.as_str(), "H" | "O")
                        })
                    })
                    .count()
            })
            .sum()
    });
    let molecule_query = molecule_query.map(|query| analyze_molecule(catalogs, query));
    let quantum_native = analyze_molecule(catalogs, "xenon").quantum.available;
    CoverageReport {
        schema_version: COVERAGE_REPORT_SCHEMA_VERSION,
        catalogs: catalog_summaries,
        elements,
        selection_elements,
        selection_species,
        molecule_query,
        tiers: TierCoverage {
            database: format!(
                "available offline for the {} converted catalog species; finite coverage only",
                catalogs
                    .iter()
                    .map(|catalog| catalog.species.len())
                    .sum::<usize>()
            ),
            estimation: "Joback-Reid pure-Rust estimation for supported organic SMILES/groups (estimated; no aqueous solvation/pKa/redox/kinetics)".to_owned(),
            quantum_native: if quantum_native {
                "external native xTB executable detected on PATH; not run automatically".to_owned()
            } else {
                "unavailable: no external native xTB executable detected on PATH".to_owned()
            },
            quantum_wasm: "unavailable: no quantum engine bundled in WebAssembly".to_owned(),
        },
        caveats: vec![
            "Element availability in the equilibrium catalogs is finite and comes only from approved converted datasets; selecting an element with no records returns an explicit error, never invented data.".to_owned(),
            "Coverage of an element does not mean every molecule containing that element is available or has validated thermodynamics.".to_owned(),
            "Estimation is labelled estimated and limited to supported Joback groups; aqueous solvation, pKa, redox potentials and kinetics remain Unknown.".to_owned(),
            "Quantum calculations are optional native tools; no quantum engine is run in WebAssembly and raw energies are not formation Gibbs energies without referenced thermal corrections.".to_owned(),
        ],
    }
}
