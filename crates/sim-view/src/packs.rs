//! Embedded generated data packs and display summaries for the GUI.

use sim_data::{DataPack, SourceModelRecord, half_life_operator_is_estimated};

/// Key of the IAEA ground-state pack used by the decay lab.
pub const IAEA_PACK_KEY: &str = "iaea-livechart-ground-states-2023-10-18-ground_states-csv";

/// Key of the curated M3 water + HCl + NaOH equilibrium pack.
pub const EQUILIBRIUM_PACK_KEY: &str = "damalab-m3-aqueous-davies-25c";

/// Key of the curated M4 Ag/AgCl precipitation pack.
pub const M4_PACK_KEY: &str = "damalab-m4-agcl-davies-25c";

/// Key of the curated M4 CO2 fixed-volume gas-equilibrium pack.
pub const M4_GAS_PACK_KEY: &str = "damalab-m4-co2-gas-davies-25c";

/// Key of the curated M4 Fe/O2 redox pack.
pub const M4_REDOX_PACK_KEY: &str = "damalab-m4-fe-o2-redox-davies-25c";

/// Key of the combined M6 full virtual lab equilibrium pack.
pub const M6_LAB_PACK_KEY: &str = "damalab-m6-lab-aqueous-davies-25c";

/// One generated pack embedded into the application binary.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedPack {
    /// Stable key matching the generated pack id.
    pub key: &'static str,
    /// Short label shown in the data browser.
    pub label: &'static str,
    /// Embedded JSON text.
    pub json: &'static str,
}

/// All generated packs embedded for offline GUI testing on every platform.
pub const EMBEDDED_PACKS: &[EmbeddedPack] = &[
    EmbeddedPack {
        key: "usgs-phreeqc-3.8.6-17100-phreeqc-dat",
        label: "USGS PHREEQC 3.8.6-17100 — phreeqc.dat",
        json: include_str!(
            "../../../data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json"
        ),
    },
    EmbeddedPack {
        key: "usgs-phreeqc-3.8.6-17100-wateq4f-dat",
        label: "USGS PHREEQC 3.8.6-17100 — wateq4f.dat",
        json: include_str!(
            "../../../data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json"
        ),
    },
    EmbeddedPack {
        key: "usgs-phreeqc-3.8.6-17100-pitzer-dat",
        label: "USGS PHREEQC 3.8.6-17100 — pitzer.dat",
        json: include_str!("../../../data/generated/usgs-phreeqc-3.8.6-17100-pitzer-dat/pack.json"),
    },
    EmbeddedPack {
        key: "nasa-cea-v3.3.4-thermo-inp",
        label: "NASA CEA v3.3.4 — thermo.inp",
        json: include_str!("../../../data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json"),
    },
    EmbeddedPack {
        key: "nasa-cea-v3.3.4-trans-inp",
        label: "NASA CEA v3.3.4 — trans.inp",
        json: include_str!("../../../data/generated/nasa-cea-v3.3.4-trans-inp/pack.json"),
    },
    EmbeddedPack {
        key: IAEA_PACK_KEY,
        label: "IAEA LiveChart — ground_states (2023-10-18)",
        json: include_str!(
            "../../../data/generated/iaea-livechart-ground-states-2023-10-18/pack.json"
        ),
    },
    EmbeddedPack {
        key: EQUILIBRIUM_PACK_KEY,
        label: "DamaLab M3 — curated aqueous acid/base (Davies, 25 °C)",
        json: include_str!("../../../data/generated/damalab-m3-aqueous-davies-25c/pack.json"),
    },
    EmbeddedPack {
        key: M4_PACK_KEY,
        label: "DamaLab M4 — Ag/AgCl precipitation (Davies, 25 °C)",
        json: include_str!("../../../data/generated/damalab-m4-agcl-davies-25c/pack.json"),
    },
    EmbeddedPack {
        key: M4_GAS_PACK_KEY,
        label: "DamaLab M4 — CO2 fixed-volume gas equilibrium (Davies, ideal gas, 25 °C)",
        json: include_str!("../../../data/generated/damalab-m4-co2-gas-davies-25c/pack.json"),
    },
    EmbeddedPack {
        key: M4_REDOX_PACK_KEY,
        label: "DamaLab M4 — Fe/O2 redox with disabled slow couples (Davies, 25 °C)",
        json: include_str!("../../../data/generated/damalab-m4-fe-o2-redox-davies-25c/pack.json"),
    },
    EmbeddedPack {
        key: M6_LAB_PACK_KEY,
        label: "DamaLab M6 — combined full virtual lab model (Davies, ideal gas, 25 °C)",
        json: include_str!("../../../data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json"),
    },
];

/// One generated thermodynamic catalog embedded for offline GUI use.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedCatalog {
    /// Stable catalog key.
    pub key: &'static str,
    /// Short display label.
    pub label: &'static str,
    /// Embedded JSON text.
    pub json: &'static str,
}

/// Per-source thermodynamic catalogs embedded for automatic model assembly,
/// coverage reports and molecule lookup.
pub const EMBEDDED_CATALOGS: &[EmbeddedCatalog] = &[
    EmbeddedCatalog {
        key: "catalog-phreeqc",
        label: "USGS PHREEQC 3.8.6 — phreeqc.dat full catalog",
        json: include_str!("../../../data/generated/catalogs/catalog-phreeqc.json"),
    },
    EmbeddedCatalog {
        key: "catalog-wateq4f",
        label: "USGS PHREEQC 3.8.6 — wateq4f.dat full catalog",
        json: include_str!("../../../data/generated/catalogs/catalog-wateq4f.json"),
    },
    EmbeddedCatalog {
        key: "catalog-pitzer",
        label: "USGS PHREEQC 3.8.6 — pitzer.dat full catalog (Pitzer)",
        json: include_str!("../../../data/generated/catalogs/catalog-pitzer.json"),
    },
    EmbeddedCatalog {
        key: "catalog-nasa",
        label: "NASA CEA v3.3.4 — thermo.inp full gas/condensed catalog",
        json: include_str!("../../../data/generated/catalogs/catalog-nasa-cea.json"),
    },
    EmbeddedCatalog {
        key: "catalog-chnosz",
        label: "CHNOSZ v2.3.0 — OBIGT organic aqueous catalog",
        json: include_str!("../../../data/generated/catalogs/catalog-chnosz.json"),
    },
];

/// Load an embedded catalog.
pub fn load_embedded_catalog(catalog: &EmbeddedCatalog) -> Result<sim_data::ThermoCatalog, String> {
    serde_json::from_str(catalog.json).map_err(|error| format!("{error}"))
}

/// Embedded generated COD crystal-structure catalog.
pub const COD_CATALOG_JSON: &str =
    include_str!("../../../data/generated/cod-crystal-structures-2026-12-30/catalog.json");

/// Embedded generated NASA/JPL Evaluation 19 HOx kinetics catalog.
pub const JPL_CATALOG_JSON: &str =
    include_str!("../../../data/generated/nasa-jpl-evaluation-19-2020/catalog.json");

/// Embedded generated Open Reaction Database lookup catalog.
pub const ORD_CATALOG_JSON: &str =
    include_str!("../../../data/generated/open-reaction-database-2026-12-30/catalog.json");

/// Find an embedded pack by key.
#[must_use]
pub fn embedded_pack(key: &str) -> Option<&'static EmbeddedPack> {
    EMBEDDED_PACKS.iter().find(|pack| pack.key == key)
}

/// Load and validate an embedded pack.
pub fn load_embedded_pack(pack: &EmbeddedPack) -> Result<DataPack, String> {
    sim_data::load_json(pack.json).map_err(|error| format!("{error}"))
}

/// Short kind label for a source model record.
#[must_use]
pub fn kind_label(record: &SourceModelRecord) -> &'static str {
    match record {
        SourceModelRecord::PhreeqcMasterSpecies { .. } => "phreeqc_master_species",
        SourceModelRecord::PhreeqcSpecies { .. } => "phreeqc_species",
        SourceModelRecord::PhreeqcPhase { .. } => "phreeqc_phase",
        SourceModelRecord::PhreeqcGasBinaryParameter { .. } => "phreeqc_gas_binary_parameter",
        SourceModelRecord::PhreeqcPitzerParameter { .. } => "phreeqc_pitzer_parameter",
        SourceModelRecord::PhreeqcMeanGamma { .. } => "phreeqc_mean_gamma",
        SourceModelRecord::PhreeqcRateProgram { .. } => "phreeqc_rate_program",
        SourceModelRecord::NasaThermoHeader { .. } => "nasa_thermo_header",
        SourceModelRecord::NasaThermoSpecies { .. } => "nasa_thermo_species",
        SourceModelRecord::NasaTransportSpecies { .. } => "nasa_transport_species",
        SourceModelRecord::IaeaGroundState { .. } => "iaea_ground_state",
    }
}

/// Human-readable title and detail for one source model record.
#[must_use]
pub fn record_summary(record: &SourceModelRecord) -> (String, String) {
    match record {
        SourceModelRecord::PhreeqcMasterSpecies {
            section,
            element,
            species,
            ..
        } => (
            format!("{element} -> {species}"),
            format!("master species ({section:?})"),
        ),
        SourceModelRecord::PhreeqcSpecies {
            section,
            reaction,
            options,
            source_line,
            ..
        } => (
            reaction.clone(),
            format!(
                "{section:?} species, {} options, line {source_line}",
                options.len()
            ),
        ),
        SourceModelRecord::PhreeqcPhase {
            name,
            reaction,
            options,
            source_line,
            ..
        } => (
            name.clone(),
            format!(
                "{reaction} | {} options | line {source_line}",
                options.len()
            ),
        ),
        SourceModelRecord::PhreeqcGasBinaryParameter {
            gas_a,
            gas_b,
            value,
            source_line,
            ..
        } => (
            format!("{gas_a} + {gas_b}"),
            format!("binary parameter {value} | line {source_line}"),
        ),
        SourceModelRecord::PhreeqcPitzerParameter {
            parameter,
            components,
            values,
            source_line,
            ..
        } => (
            format!("{parameter} {}", components.join(" ")),
            format!("{} values | line {source_line}", values.len()),
        ),
        SourceModelRecord::PhreeqcMeanGamma {
            name,
            components,
            source_line,
            ..
        } => (
            name.clone(),
            format!("{} species pairs | line {source_line}", components.len()),
        ),
        SourceModelRecord::PhreeqcRateProgram {
            name,
            script_lines,
            source_line,
            ..
        } => (
            name.clone(),
            format!("{} script lines | line {source_line}", script_lines.len()),
        ),
        SourceModelRecord::NasaThermoHeader {
            global_temperatures_k,
            date,
            source_line,
            ..
        } => (
            "thermo.inp header".to_owned(),
            format!(
                "breakpoints {:?} K | date {date} | line {source_line}",
                global_temperatures_k
            ),
        ),
        SourceModelRecord::NasaThermoSpecies {
            name,
            reference_text,
            phase_code,
            molecular_weight_g_per_mol,
            interval_count,
            source_line,
            ..
        } => (
            name.clone(),
            format!(
                "phase_code={phase_code} M={molecular_weight_g_per_mol} g/mol, {interval_count} intervals | {reference_text} | line {source_line}"
            ),
        ),
        SourceModelRecord::NasaTransportSpecies {
            name,
            secondary_name,
            reference,
            viscosity_interval_count,
            conductivity_interval_count,
            source_line,
            ..
        } => (
            match secondary_name {
                Some(second) => format!("{name} + {second}"),
                None => name.clone(),
            },
            format!(
                "V/{viscosity_interval_count} C/{conductivity_interval_count} | {reference} | line {source_line}"
            ),
        ),
        SourceModelRecord::IaeaGroundState {
            z,
            n,
            mass_number,
            symbol,
            half_life_text,
            half_life_operator,
            half_life_unit,
            stable,
            decay_modes,
            source_line,
            ..
        } => {
            let operator = half_life_operator
                .as_deref()
                .map(str::trim)
                .filter(|op| !op.is_empty());
            let estimated = operator.is_some_and(half_life_operator_is_estimated);
            let half_life = match half_life_text {
                Some(text) => format!(
                    "{}{} {}{}",
                    operator.map(|op| format!("{op} ")).unwrap_or_default(),
                    text,
                    half_life_unit.as_deref().unwrap_or(""),
                    if estimated { " [estimated]" } else { "" }
                ),
                None if *stable => "STABLE".to_owned(),
                None => "half-life not given".to_owned(),
            };
            let modes = decay_modes
                .iter()
                .map(|mode| match mode.branch_percent {
                    Some(percent) => format!("{} {percent}%", mode.mode),
                    None => mode.mode.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ");
            (
                format!("{symbol}-{mass_number} (Z={z}, N={n})"),
                format!("{half_life} | modes: {modes} | line {source_line}"),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn all_embedded_packs_load_and_validate() {
        for pack in EMBEDDED_PACKS {
            let loaded = load_embedded_pack(pack).unwrap_or_else(|error| {
                panic!("embedded pack {} failed to load: {error}", pack.key)
            });
            assert_eq!(loaded.pack.id, pack.key);
            assert!(
                !loaded.source_models.is_empty() || loaded.equilibrium.is_some(),
                "embedded pack {} has no model content",
                pack.key
            );
        }
    }
}
