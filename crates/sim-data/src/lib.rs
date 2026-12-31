//! Data loading, schema, units, and validation for DamaLab.
//!
//! Data packs are versioned TOML or JSON documents validated by
//! [`validate::validate_pack`]. Dataset-check/import records are validated by
//! [`validate::validate_import_record`]. No scientific data is bundled with
//! this crate.

pub mod analytical;
pub mod catalog;
pub mod chnosz;
pub mod cod;
pub mod coverage;
pub mod digest;
pub mod equilibrium;
pub mod formula;
pub mod gas;
pub mod iaea;
pub mod import;
pub mod isotopes;
pub mod joback_data;
pub mod jpl;
pub mod kinetics;
pub mod lab;
pub mod model_builder;
pub mod models;
pub mod molecule;
pub mod nasa;
pub mod ord;
pub mod phreeqc;
pub mod reaction_network;
pub mod schema;
pub mod units;
pub mod validate;
pub mod xray;

pub use analytical::{IndicatorPack, IndicatorSourceInfo, parse_indicator_pack};
pub use catalog::{
    CatalogConversionReport, CatalogExclusion, CatalogKind, CatalogMetadata, CatalogPhase,
    CatalogReaction, CatalogSpecies, CatalogTerm, THERMO_CATALOG_SCHEMA_VERSION, ThermoCatalog,
    build_chnosz_catalog, build_nasa_catalog, build_phreeqc_catalog, parse_species_token,
};
pub use chnosz::{ChnoszAqueousSpecies, parse_chnosz_organic_aq};
pub use cod::{
    COD_CATALOG_SCHEMA_VERSION, CodCell, CodCrystalEntry, CodCrystalStructureCatalog, CodError,
    CodValue, build_cod_catalog, parse_cod_cif,
};
pub use coverage::{
    COVERAGE_REPORT_SCHEMA_VERSION, CatalogCoverageSummary, CoverageReport, ElementCoverage,
    TierCoverage, generate_coverage_report,
};
pub use digest::{is_sha256_hex, sha256_hex};
pub use equilibrium::{
    EquilibriumSourceSummary, PreparedEquilibrium, build_aqueous_input,
    build_aqueous_input_for_pack, build_aqueous_input_full, build_aqueous_input_with_solids,
    curate_m3_equilibrium_pack, curate_m4_agcl_pack, curate_m4_co2_gas_pack,
    curate_m4_fe_o2_redox_pack, prepare_equilibrium_pack,
};
pub use formula::{Formula, FormulaError, atomic_number, element_symbol, normalize_element_symbol};
pub use gas::{prepare_gas_pack, solve_gas_pack};
pub use iaea::{
    IAEA_DECAY_AUDIT_TIME_SPANS, IAEA_DECAY_HEAT_ASSUMPTIONS, IaeaDecayAuditError,
    IaeaDecayAuditReport, IaeaDecayAuditSpanSummary, IaeaDecayHeatEstimate, IaeaGroundStateDataset,
    IaeaGroundStateNuclide, NuclideDecayHeat, half_life_operator_is_estimated,
    parse_iaea_ground_states, run_iaea_decay_audit,
};
pub use import::{
    DatasetCheck, FileRole, IMPORT_RECORD_SCHEMA_VERSION, ImportFile, ImportOrigin, ImportRecord,
    ModificationRecord, Modifications, Reference,
};
pub use isotopes::parse_iaea_isotope_table;
pub use jpl::{
    AVOGADRO_MOL_INV, JPL_CATALOG_SCHEMA_VERSION, JplError, JplEvaluation, JplKineticCatalog,
    JplNumber, JplReactionEntry, JplUnits,
};
pub use kinetics::{KineticsSourceSummary, PreparedKinetics, prepare_kinetics_pack};
pub use lab::{curate_m6_lab_pack, prepare_m6_lab_pack};
pub use model_builder::{BuiltModel, ModelBuildOptions, RedoxPolicy, build_model_from_catalog};
pub use models::{
    IaeaDecayMode, ModelParseError, NasaElement, NasaSection, NasaThermoInterval,
    NasaTransportEntry, NasaTransportProperty, PhreeqcComponent, PhreeqcMasterSection,
    PhreeqcOption, PhreeqcSpeciesSection, SourceModelRecord, TransformationRecord,
};
pub use molecule::{
    DatabaseMatch, JobackEstimation, JobackGroupCount, MoleculeAnalysis, MoleculeInputKind,
    MoleculeTier, QuantumResult, analyze_molecule, analyze_molecule_with_quantum,
    estimate_from_smiles, lookup_database, run_native_xtb,
};
pub use nasa::{parse_nasa_thermo, parse_nasa_transport};
pub use ord::{
    ORD_CATALOG_SCHEMA_VERSION, OrdError, OrdInputComponent, OrdProduct, OrdReactionCatalog,
    OrdReactionEntry, OrdValueUnit,
};
pub use phreeqc::parse_phreeqc;
pub use reaction_network::{
    NetworkSolverCompatibility, ReactionLink, ReactionOrigin, ResolvedReactionNetwork,
    ResolvedRedoxCouple, reaction_network_from_pack,
};
pub use schema::{
    AccuracyLabel, ActivityModelRecord, DataPack, Derivation, DerivationInput, ElementRecord,
    EquilibriumGasRecord, EquilibriumLogKRecord, EquilibriumModel, EquilibriumPhaseRecord,
    EquilibriumRedoxCoupleRecord, EquilibriumValue, KineticOrderTerm, KineticRateLawRecord,
    KineticReactionRecord, KineticValue, KineticsModel, LEGACY_SUPPORTED_SCHEMA_VERSIONS,
    Log10KModelRecord, Origin, OriginalValue, PackMetadata, Phase, PropertyKind, Quantity,
    REFERENCE_PRESSURE_PA, REFERENCE_TEMPERATURE_K, ReactionConditionsRecord,
    ReactionMetadataRecord, ReactionRecord, ReactionReversibilityRecord, RedoxCoupleStatus,
    ReferenceState, SUPPORTED_SCHEMA_VERSION, Source, SpeciesRecord, SpeciesStructureRecord,
    StoichiometricTerm, StructureKindRecord, TemperatureRange, Uncertainty,
    WaterActivityModelRecord, WaterPropertyModelRecord,
};
pub use units::{Dimension, Unit};
pub use validate::{ValidationIssue, ValidationReport, validate_import_record, validate_pack};
pub use xray::{WaasmaierKirfelEntry, neutral_scattering_tables, parse_xraydb_waasmaier_kirfel};

/// Error returned while parsing a data pack or import record.
#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    /// TOML syntax or schema error.
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
    /// JSON syntax or schema error.
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Parse a TOML data pack. Call [`validate_pack`] on the result to check
/// provenance, units, and reaction balance.
pub fn parse_toml(input: &str) -> Result<DataPack, ParseError> {
    Ok(toml::from_str(input)?)
}

/// Parse a JSON data pack. Call [`validate_pack`] on the result to check
/// provenance, units, and reaction balance.
pub fn parse_json(input: &str) -> Result<DataPack, ParseError> {
    Ok(serde_json::from_str(input)?)
}

/// Parse and validate a TOML data pack.
pub fn load_toml(input: &str) -> Result<DataPack, LoadError> {
    let pack = parse_toml(input)?;
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(LoadError::Invalid(report))
    }
}

/// Parse and validate a JSON data pack.
pub fn load_json(input: &str) -> Result<DataPack, LoadError> {
    let pack = parse_json(input)?;
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(LoadError::Invalid(report))
    }
}

/// Parse a TOML import record. Call [`validate_import_record`] on the result
/// before using it.
pub fn parse_import_record_toml(input: &str) -> Result<ImportRecord, ParseError> {
    Ok(toml::from_str(input)?)
}

/// Parse a JSON import record. Call [`validate_import_record`] on the result
/// before using it.
pub fn parse_import_record_json(input: &str) -> Result<ImportRecord, ParseError> {
    Ok(serde_json::from_str(input)?)
}

/// Parse and validate a TOML import record.
pub fn load_import_record_toml(input: &str) -> Result<ImportRecord, LoadError> {
    let record = parse_import_record_toml(input)?;
    let report = validate_import_record(&record);
    if report.is_ok() {
        Ok(record)
    } else {
        Err(LoadError::Invalid(report))
    }
}

/// Parse and validate a JSON import record.
pub fn load_import_record_json(input: &str) -> Result<ImportRecord, LoadError> {
    let record = parse_import_record_json(input)?;
    let report = validate_import_record(&record);
    if report.is_ok() {
        Ok(record)
    } else {
        Err(LoadError::Invalid(report))
    }
}

/// Error returned while loading a data pack or import record.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// Parse failure.
    #[error(transparent)]
    Parse(#[from] ParseError),
    /// Validation failure with one or more issues.
    #[error("data validation failed:\n{0}")]
    Invalid(ValidationReport),
}

/// Generate the JSON Schema for [`DataPack`].
pub fn json_schema() -> Result<serde_json::Value, serde_json::Error> {
    let schema = schemars::schema_for!(DataPack);
    serde_json::to_value(schema)
}

/// Generate the pretty-printed JSON Schema for [`DataPack`].
pub fn json_schema_string() -> Result<String, serde_json::Error> {
    let schema = schemars::schema_for!(DataPack);
    serde_json::to_string_pretty(&schema)
}

/// Generate the pretty-printed JSON Schema for [`ThermoCatalog`].
pub fn catalog_json_schema_string() -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&schemars::schema_for!(ThermoCatalog))
}

/// Generate the pretty-printed JSON Schema for [`CoverageReport`].
pub fn coverage_json_schema_string() -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&schemars::schema_for!(CoverageReport))
}

/// Generate the pretty-printed JSON Schema for [`MoleculeAnalysis`].
pub fn molecule_json_schema_string() -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&schemars::schema_for!(MoleculeAnalysis))
}

/// Generate the JSON Schema for [`ImportRecord`].
pub fn import_record_json_schema() -> Result<serde_json::Value, serde_json::Error> {
    let schema = schemars::schema_for!(ImportRecord);
    serde_json::to_value(schema)
}

/// Generate the pretty-printed JSON Schema for [`ImportRecord`].
pub fn import_record_json_schema_string() -> Result<String, serde_json::Error> {
    let schema = schemars::schema_for!(ImportRecord);
    serde_json::to_string_pretty(&schema)
}
