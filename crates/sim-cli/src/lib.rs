//! Headless verification helpers for the DamaLab CLI.

use std::fmt;
use std::path::{Component, Path};

use sim_data::{ImportRecord, sha256_hex};

/// One file-verification failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationIssue {
    /// Record entry or root that failed.
    pub path: String,
    /// Human-readable reason.
    pub message: String,
}

impl fmt::Display for VerificationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

/// Result of verifying an import record's listed files against a root
/// directory.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VerificationReport {
    issues: Vec<VerificationIssue>,
    verified_files: usize,
}

impl VerificationReport {
    /// True when every listed file was found and matched its hash.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }

    /// Number of files whose SHA-256 matched.
    #[must_use]
    pub fn verified_files(&self) -> usize {
        self.verified_files
    }

    /// Verification failures in report order.
    #[must_use]
    pub fn issues(&self) -> &[VerificationIssue] {
        &self.issues
    }

    fn push(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.issues.push(VerificationIssue {
            path: path.into(),
            message: message.into(),
        });
    }
}

impl fmt::Display for VerificationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.issues.is_empty() {
            return writeln!(f, "verified {} files", self.verified_files);
        }
        for (index, issue) in self.issues.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "{issue}")?;
        }
        Ok(())
    }
}

/// Verify every file listed in `record` exists under `root`, stays inside
/// `root`, and matches its recorded SHA-256 digest.
///
/// Callers should validate the record first with
/// `sim_data::validate_import_record`. This function only reads files; it
/// never modifies them and performs no network access.
#[must_use]
pub fn verify_import_files(record: &ImportRecord, root: &Path) -> VerificationReport {
    let mut report = VerificationReport::default();
    if record.files.is_empty() {
        report.push("files", "import record lists no files");
        return report;
    }
    let root_canonical = match std::fs::canonicalize(root) {
        Ok(path) => path,
        Err(error) => {
            report.push(
                "root",
                format!("cannot resolve root `{}`: {error}", root.display()),
            );
            return report;
        }
    };
    for (index, file) in record.files.iter().enumerate() {
        let path = format!("files[{index}] ({})", file.path);
        match verify_file(&root_canonical, &file.path, &file.sha256) {
            Ok(()) => report.verified_files += 1,
            Err(message) => report.push(path, message),
        }
    }
    report
}

fn verify_file(root_canonical: &Path, relative: &str, expected: &str) -> Result<(), String> {
    let relative_path = Path::new(relative);
    if relative_path.as_os_str().is_empty() {
        return Err("path is empty".to_owned());
    }
    for component in relative_path.components() {
        match component {
            Component::Normal(_) => {}
            _ => return Err("path is not a plain relative path".to_owned()),
        }
    }
    let candidate = root_canonical.join(relative_path);
    let canonical =
        std::fs::canonicalize(&candidate).map_err(|error| format!("cannot read file: {error}"))?;
    if !canonical.starts_with(root_canonical) {
        return Err("path escapes verification root".to_owned());
    }
    let metadata =
        std::fs::metadata(&canonical).map_err(|error| format!("cannot stat file: {error}"))?;
    if !metadata.is_file() {
        return Err("path is not a regular file".to_owned());
    }
    let bytes = std::fs::read(&canonical).map_err(|error| format!("cannot read file: {error}"))?;
    let actual = sha256_hex(&bytes);
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "SHA-256 mismatch: expected {expected}, got {actual}"
        ))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use sim_data::{
        DatasetCheck, FileRole, IMPORT_RECORD_SCHEMA_VERSION, ImportFile, ImportOrigin,
        ImportRecord, Modifications, Reference,
    };

    fn record(files: Vec<ImportFile>) -> ImportRecord {
        ImportRecord {
            schema_version: IMPORT_RECORD_SCHEMA_VERSION,
            dataset_id: "synthetic-test-record".to_owned(),
            maintainer: "Synthetic test fixture".to_owned(),
            upstream_location: "https://example.invalid/synthetic".to_owned(),
            upstream_version: "test-snapshot-0".to_owned(),
            accessed: "2026-12-28".to_owned(),
            licence: "CC0-1.0".to_owned(),
            origin: ImportOrigin::Imported,
            references: vec![Reference {
                citation: "Synthetic test fixture (not scientific data)".to_owned(),
                doi: None,
                url: None,
            }],
            attribution: "None required (synthetic test fixture)".to_owned(),
            files,
            modifications: Modifications::None,
            check: DatasetCheck {
                completed_by: "Synthetic reviewer".to_owned(),
                completed_date: "2026-12-28".to_owned(),
                owner_approved: false,
                owner_approval_date: None,
                owner_approval_reference: None,
                notes: None,
            },
        }
    }

    #[test]
    fn verify_import_files_reports_success_for_matching_file() {
        let dir = std::env::temp_dir().join(format!("damalab-cli-unit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("data.txt"), b"synthetic").unwrap();
        let record = record(vec![ImportFile {
            path: "data.txt".to_owned(),
            sha256: sha256_hex(b"synthetic"),
            role: FileRole::Data,
        }]);
        let report = verify_import_files(&record, &dir);
        assert!(report.is_ok(), "{report}");
        assert_eq!(report.verified_files(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn verify_import_files_reports_hash_mismatch() {
        let dir =
            std::env::temp_dir().join(format!("damalab-cli-unit-mismatch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("data.txt"), b"changed").unwrap();
        let record = record(vec![ImportFile {
            path: "data.txt".to_owned(),
            sha256: sha256_hex(b"synthetic"),
            role: FileRole::Data,
        }]);
        let report = verify_import_files(&record, &dir);
        assert!(!report.is_ok());
        assert!(report.issues()[0].message.contains("SHA-256 mismatch"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
