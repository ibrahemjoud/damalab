//! Open Reaction Database (ORD) selected-shard lookup catalog.
//!
//! The catalog is derived from a single ORD Parquet shard and retains only
//! reaction-reference fields (identifiers, SMILES, roles, conditions,
//! reported yields). It is not a validated thermodynamic/kinetic parameter
//! set and is not accepted as a simulation rate law or phase equilibrium
//! model. Data are CC-BY-SA-4.0; see the imported LICENSE file.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Version of the generated ORD lookup catalog format.
pub const ORD_CATALOG_SCHEMA_VERSION: u32 = 1;

/// One value/unit pair from an ORD record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdValueUnit {
    /// Numeric value in the reported unit.
    pub value: f64,
    /// Unit label as reported by ORD.
    pub unit: String,
}

/// One input component in an ORD reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdInputComponent {
    /// Reaction role (for example REACTANT, SOLVENT, CATALYST).
    pub role: String,
    /// SMILES identifier when reported.
    #[serde(default)]
    pub smiles: Option<String>,
    /// Name identifier when reported.
    #[serde(default)]
    pub name: Option<String>,
    /// Whether the source marks this component as limiting.
    pub is_limiting: bool,
    /// Amount field kind (`moles`, `volume`, `mass`) when reported.
    #[serde(default)]
    pub amount_kind: Option<String>,
    /// Amount numeric value when reported.
    #[serde(default)]
    pub amount_value: Option<f64>,
    /// Amount unit label when reported.
    #[serde(default)]
    pub amount_unit: Option<String>,
    /// Source input-group label.
    pub label: String,
}

/// One product in an ORD reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdProduct {
    /// Reaction role (normally PRODUCT).
    pub role: String,
    /// SMILES identifier when reported.
    #[serde(default)]
    pub smiles: Option<String>,
    /// Name identifier when reported.
    #[serde(default)]
    pub name: Option<String>,
    /// Whether the source marks this as the desired product.
    pub is_desired_product: bool,
    /// Yield percentage when reported.
    #[serde(default)]
    pub yield_percent: Option<f64>,
}

/// One ORD reaction reference record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdReactionEntry {
    /// ORD reaction identifier.
    pub reaction_id: String,
    /// Source publication DOI when present.
    #[serde(default)]
    pub provenance_doi: Option<String>,
    /// Source publication URL when present.
    #[serde(default)]
    pub provenance_publication_url: Option<String>,
    /// Input components.
    #[serde(default)]
    pub inputs: Vec<OrdInputComponent>,
    /// Product records.
    #[serde(default)]
    pub products: Vec<OrdProduct>,
    /// Reported temperature condition when present.
    #[serde(default)]
    pub temperature: Option<OrdValueUnit>,
    /// Reported reaction time when present.
    #[serde(default)]
    pub reaction_time: Option<OrdValueUnit>,
}

/// Generated ORD lookup catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrdReactionCatalog {
    /// Schema version.
    pub schema_version: u32,
    /// ORD dataset identifier.
    pub dataset_id: String,
    /// Dataset name.
    pub name: String,
    /// Dataset description.
    pub description: String,
    /// Source repository URL.
    pub source_repository: String,
    /// Source git commit.
    pub source_commit: String,
    /// Path of the raw shard within the repository.
    pub source_path: String,
    /// SHA-256 of the raw Parquet shard.
    pub raw_sha256: String,
    /// Source licence.
    pub licence: String,
    /// Citation/attribution.
    pub citation: String,
    /// Reaction records.
    pub entries: Vec<OrdReactionEntry>,
}

/// Error returned while validating an ORD catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrdError {
    /// Unsupported schema.
    UnsupportedSchema(u32),
    /// Invalid catalog invariant.
    InvalidCatalog(String),
}

impl fmt::Display for OrdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchema(version) => write!(
                f,
                "unsupported ORD catalog schema version {version}; expected {ORD_CATALOG_SCHEMA_VERSION}"
            ),
            Self::InvalidCatalog(message) => write!(f, "invalid ORD catalog: {message}"),
        }
    }
}

impl std::error::Error for OrdError {}

impl OrdReactionCatalog {
    /// Validate schema and basic record invariants.
    pub fn validate(&self) -> Result<(), OrdError> {
        if self.schema_version != ORD_CATALOG_SCHEMA_VERSION {
            return Err(OrdError::UnsupportedSchema(self.schema_version));
        }
        if self.dataset_id.trim().is_empty()
            || self.licence.trim().is_empty()
            || self.source_commit.trim().is_empty()
        {
            return Err(OrdError::InvalidCatalog(
                "dataset_id, licence and source_commit must not be empty".to_owned(),
            ));
        }
        if !crate::digest::is_sha256_hex(&self.raw_sha256) {
            return Err(OrdError::InvalidCatalog(
                "raw_sha256 must be 64 lowercase hex characters".to_owned(),
            ));
        }
        let mut ids = std::collections::BTreeSet::new();
        for entry in &self.entries {
            if entry.reaction_id.trim().is_empty() || !ids.insert(entry.reaction_id.as_str()) {
                return Err(OrdError::InvalidCatalog(format!(
                    "duplicate or empty reaction_id `{}`",
                    entry.reaction_id
                )));
            }
            if entry.inputs.is_empty() || entry.products.is_empty() {
                return Err(OrdError::InvalidCatalog(format!(
                    "reaction `{}` has no input/product records",
                    entry.reaction_id
                )));
            }
        }
        Ok(())
    }

    /// Case-insensitive lookup across reaction ids, SMILES, names and DOI.
    #[must_use]
    pub fn search<'a>(&'a self, query: &str) -> Vec<&'a OrdReactionEntry> {
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return self.entries.iter().collect();
        }
        self.entries
            .iter()
            .filter(|entry| {
                entry.reaction_id.to_ascii_lowercase().contains(&needle)
                    || entry
                        .provenance_doi
                        .as_deref()
                        .is_some_and(|doi| doi.to_ascii_lowercase().contains(&needle))
                    || entry.inputs.iter().any(|input| {
                        input
                            .smiles
                            .as_deref()
                            .is_some_and(|smiles| smiles.contains(query.trim()))
                            || input
                                .name
                                .as_deref()
                                .is_some_and(|name| name.to_ascii_lowercase().contains(&needle))
                    })
                    || entry.products.iter().any(|product| {
                        product
                            .smiles
                            .as_deref()
                            .is_some_and(|smiles| smiles.contains(query.trim()))
                            || product
                                .name
                                .as_deref()
                                .is_some_and(|name| name.to_ascii_lowercase().contains(&needle))
                    })
            })
            .collect()
    }
}
