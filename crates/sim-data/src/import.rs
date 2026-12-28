//! Machine-readable import and dataset-check record schema.
//!
//! An [`ImportRecord`] records the upstream version, SHA-256 file hashes,
//! licence and notice evidence, scientific references, attribution,
//! modification audit, and reviewer/owner sign-off for a single imported
//! dataset before any of its files are imported into DamaLab.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Import-record schema version understood by this crate.
pub const IMPORT_RECORD_SCHEMA_VERSION: u32 = 1;

/// A completed dataset check for one imported dataset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportRecord {
    /// Import-record schema version; must equal
    /// [`IMPORT_RECORD_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Stable dataset identifier linking this record to imported source data.
    pub dataset_id: String,
    /// Originating organisation or maintainer.
    pub maintainer: String,
    /// Repository URL, release page, or dataset URL.
    pub upstream_location: String,
    /// Exact upstream release, tag, commit, or snapshot descriptor.
    pub upstream_version: String,
    /// Date obtained in ISO 8601 `YYYY-MM-DD` form.
    pub accessed: String,
    /// Original dataset licence identifier or licence name.
    pub licence: String,
    /// Explicit imported-origin marker.
    pub origin: ImportOrigin,
    /// Scientific references for the dataset (non-empty).
    pub references: Vec<Reference>,
    /// Required attribution or acknowledgement text.
    pub attribution: String,
    /// Every imported file with its SHA-256 hash and role.
    pub files: Vec<ImportFile>,
    /// Explicit modification status and transformation audit.
    pub modifications: Modifications,
    /// Dataset-check completion and owner sign-off.
    pub check: DatasetCheck,
}

/// Origin marker for an import record. Only imported datasets have one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportOrigin {
    /// The record describes imported third-party data.
    Imported,
}

/// One scientific reference for an imported dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    /// Full citation text (authors, title, venue/year, or equivalent).
    pub citation: String,
    /// Optional DOI.
    #[serde(default)]
    pub doi: Option<String>,
    /// Optional URL.
    #[serde(default)]
    pub url: Option<String>,
}

/// One file belonging to an imported dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportFile {
    /// Relative path using forward slashes, with no traversal components.
    pub path: String,
    /// Lowercase 64-character hexadecimal SHA-256 of the unmodified file.
    pub sha256: String,
    /// Role of the file in the dataset.
    pub role: FileRole,
}

/// Role of a file in an imported dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileRole {
    /// Upstream data file.
    Data,
    /// Original licence text.
    Licence,
    /// Original notice or attribution file.
    Notice,
    /// Supporting reference or documentation file.
    Reference,
    /// Any other required file.
    Other,
}

/// Modification status of an imported dataset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Modifications {
    /// No changes were made to any upstream file.
    None,
    /// Every change is documented explicitly.
    Documented {
        /// Non-empty list of documented changes.
        records: Vec<ModificationRecord>,
    },
}

/// One documented modification to imported data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModificationRecord {
    /// File or record target of the change.
    pub target: String,
    /// Method used for the change.
    pub method: String,
    /// Reason for the change.
    pub reason: String,
    /// Original value or content, retained for audit.
    pub original: String,
    /// Derived value or content after the change.
    pub derived: String,
    /// Optional tool name/version used for the change.
    #[serde(default)]
    pub tool_version: Option<String>,
}

/// Dataset-check review and owner approval record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatasetCheck {
    /// Person or role that completed the check.
    pub completed_by: String,
    /// Date the check was completed in ISO 8601 `YYYY-MM-DD` form.
    pub completed_date: String,
    /// Whether the owner approved import of this exact dataset.
    pub owner_approved: bool,
    /// Owner approval date when `owner_approved` is true.
    #[serde(default)]
    pub owner_approval_date: Option<String>,
    /// Owner approval reference (message, minute, or record identifier) when
    /// `owner_approved` is true.
    #[serde(default)]
    pub owner_approval_reference: Option<String>,
    /// Optional notes.
    #[serde(default)]
    pub notes: Option<String>,
}
