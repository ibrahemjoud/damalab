//! NASA/JPL Evaluation 19 (JPL Publication 19-5) atmospheric kinetics catalog.
//!
//! Values are preserved as printed in the publication (`raw`) with parsed
//! numeric central values. The recommended bimolecular Arrhenius expression is
//! evaluated in source units `cm3 molecule-1 s-1`; conversion to SI
//! `m3 mol-1 s-1` multiplies by `1e-6 * N_A` (cm3 to m3, molecules to moles).
//! The temperature range stored in the table is the range of available
//! experimental data, not an automatic claim that the Arrhenius fit applies
//! outside the note's guidance.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Version of the generated JPL kinetics catalog format.
pub const JPL_CATALOG_SCHEMA_VERSION: u32 = 1;

/// Exact Avogadro constant in mol^-1.
pub const AVOGADRO_MOL_INV: f64 = 6.022_140_76e23;

/// One printed numeric value with its parsed central value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JplNumber {
    /// Value exactly as printed in the source table.
    pub raw: String,
    /// Parsed numeric value.
    pub value: f64,
}

/// Units declared for a JPL kinetics table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JplUnits {
    /// Units for the A-factor and k(298 K).
    pub rate_constant: String,
    /// Units for E/R.
    pub e_over_r: String,
    /// Units for temperature range.
    pub temperature: String,
    /// Units for the uncertainty factor f(298 K).
    pub uncertainty_factor: String,
    /// Meaning of the uncertainty temperature parameter g.
    pub g: String,
}

/// One evaluated bimolecular HOx reaction row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JplReactionEntry {
    /// Stable catalog id derived from note/row (`JPL19-1B-B1` etc.).
    pub id: String,
    /// Reaction equation as printed (whitespace-normalized only).
    pub reaction: String,
    /// Lower bound of experimental temperature range in kelvin.
    pub temperature_min_k: f64,
    /// Upper bound of experimental temperature range in kelvin.
    pub temperature_max_k: f64,
    /// Arrhenius pre-exponential factor A in cm3 molecule-1 s-1.
    pub a_factor: JplNumber,
    /// Activation temperature E/R in kelvin (negative for negative activation energy).
    pub e_over_r_k: f64,
    /// Recommended k(298 K) in cm3 molecule-1 s-1.
    pub k_298: JplNumber,
    /// Uncertainty factor at 298 K.
    pub f_298: f64,
    /// Temperature-uncertainty parameter g in the published f(T) expression.
    pub g_k: f64,
    /// Note index in the publication (for example `B1`).
    pub note: String,
    /// Source table name.
    pub source_table: String,
    /// 1-based PDF page number in the archived publication.
    pub source_page_pdf: u32,
    /// Raw extracted row text preserved for audit.
    pub source_text: String,
}

/// Generated JPL Evaluation 19 HOx kinetics catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JplKineticCatalog {
    /// Schema version.
    pub schema_version: u32,
    /// Dataset id.
    pub dataset_id: String,
    /// Source licence string.
    pub licence: String,
    /// Citation text.
    pub citation: String,
    /// Licence/notice nuance recorded during import review.
    #[serde(default)]
    pub licence_note: Option<String>,
    /// Evaluation number (`19`).
    pub evaluation_number: u32,
    /// Publication identifier.
    pub publication: String,
    /// Source table description.
    pub table: String,
    /// Units metadata.
    pub units: JplUnits,
    /// Evaluated reaction entries.
    pub entries: Vec<JplReactionEntry>,
}

/// Evaluation result at one temperature.
#[derive(Debug, Clone, PartialEq)]
pub struct JplEvaluation {
    /// Temperature in kelvin.
    pub temperature_k: f64,
    /// k(T) in source units cm3 molecule-1 s-1.
    pub k_cm3_per_molecule_s: f64,
    /// k(T) converted to m3 mol-1 s-1 by `1e-6 * N_A`.
    pub k_m3_per_mol_s: f64,
    /// Published uncertainty factor f(T).
    pub uncertainty_factor: f64,
    /// True when T lies inside the printed experimental data range.
    pub within_experimental_range: bool,
}

/// Error returned when validating or evaluating JPL data.
#[derive(Debug, Clone, PartialEq)]
pub enum JplError {
    /// Unsupported catalog schema.
    UnsupportedSchema(u32),
    /// Invalid catalog invariant.
    InvalidCatalog(String),
    /// Invalid temperature input.
    InvalidTemperature(f64),
    /// Arithmetic/numerical failure.
    Numerical(String),
}

impl fmt::Display for JplError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchema(version) => write!(
                f,
                "unsupported JPL catalog schema version {version}; expected {JPL_CATALOG_SCHEMA_VERSION}"
            ),
            Self::InvalidCatalog(message) => write!(f, "invalid JPL catalog: {message}"),
            Self::InvalidTemperature(value) => {
                write!(f, "temperature must be finite and positive, got {value} K")
            }
            Self::Numerical(message) => write!(f, "JPL evaluation failed: {message}"),
        }
    }
}

impl std::error::Error for JplError {}

impl JplKineticCatalog {
    /// Validate catalog invariants.
    pub fn validate(&self) -> Result<(), JplError> {
        if self.schema_version != JPL_CATALOG_SCHEMA_VERSION {
            return Err(JplError::UnsupportedSchema(self.schema_version));
        }
        if self.dataset_id.trim().is_empty()
            || self.licence.trim().is_empty()
            || self.citation.trim().is_empty()
        {
            return Err(JplError::InvalidCatalog(
                "dataset_id, licence and citation must not be empty".to_owned(),
            ));
        }
        if self.entries.is_empty() {
            return Err(JplError::InvalidCatalog(
                "catalog has no entries".to_owned(),
            ));
        }
        let mut ids = BTreeSet::new();
        for entry in &self.entries {
            if entry.id.trim().is_empty() || !ids.insert(entry.id.as_str()) {
                return Err(JplError::InvalidCatalog(format!(
                    "duplicate or empty entry id `{}`",
                    entry.id
                )));
            }
            if entry.reaction.trim().is_empty() || entry.note.trim().is_empty() {
                return Err(JplError::InvalidCatalog(format!(
                    "entry `{}` has empty reaction or note",
                    entry.id
                )));
            }
            if !entry.a_factor.value.is_finite()
                || entry.a_factor.value <= 0.0
                || !entry.k_298.value.is_finite()
                || entry.k_298.value <= 0.0
                || !entry.e_over_r_k.is_finite()
                || !entry.f_298.is_finite()
                || entry.f_298 <= 0.0
                || !entry.g_k.is_finite()
                || !entry.temperature_min_k.is_finite()
                || !entry.temperature_max_k.is_finite()
                || entry.temperature_min_k <= 0.0
                || entry.temperature_max_k < entry.temperature_min_k
            {
                return Err(JplError::InvalidCatalog(format!(
                    "entry `{}` has invalid numeric values",
                    entry.id
                )));
            }
        }
        Ok(())
    }
}

impl JplReactionEntry {
    /// Evaluate the recommended Arrhenius rate expression in source units.
    pub fn evaluate(&self, temperature_k: f64) -> Result<JplEvaluation, JplError> {
        if !temperature_k.is_finite() || temperature_k <= 0.0 {
            return Err(JplError::InvalidTemperature(temperature_k));
        }
        let k = self.a_factor.value * (-self.e_over_r_k / temperature_k).exp();
        if !k.is_finite() || k <= 0.0 {
            return Err(JplError::Numerical(format!(
                "rate constant is non-finite or non-positive at {temperature_k} K"
            )));
        }
        let uncertainty =
            self.f_298 * (self.g_k * (1.0 / temperature_k - 1.0 / 298.15).abs()).exp();
        if !uncertainty.is_finite() || uncertainty <= 0.0 {
            return Err(JplError::Numerical(
                "uncertainty factor is non-finite or non-positive".to_owned(),
            ));
        }
        Ok(JplEvaluation {
            temperature_k,
            k_cm3_per_molecule_s: k,
            k_m3_per_mol_s: k * 1.0e-6 * AVOGADRO_MOL_INV,
            uncertainty_factor: uncertainty,
            within_experimental_range: temperature_k >= self.temperature_min_k
                && temperature_k <= self.temperature_max_k,
        })
    }
}
