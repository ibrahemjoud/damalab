//! Data loading, schema, units, and validation for DamaLab.
//!
//! Data packs are versioned TOML or JSON documents validated by
//! [`validate::validate_pack`]. No scientific data is bundled with this crate.

pub mod formula;
pub mod schema;
pub mod units;
pub mod validate;

pub use formula::{Formula, FormulaError, atomic_number, element_symbol};
pub use schema::{
    DataPack, ElementRecord, PackMetadata, Phase, PropertyKind, Quantity, ReactionRecord,
    ReferenceState, SUPPORTED_SCHEMA_VERSION, Source, SpeciesRecord, StoichiometricTerm,
    TemperatureRange, Uncertainty,
};
pub use units::{Dimension, Unit};
pub use validate::{ValidationIssue, ValidationReport, validate_pack};

/// Error returned while parsing a data pack file.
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

/// Error returned while loading a data pack.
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
