//! Import-record validation tests using synthetic, non-scientific records.

#![allow(clippy::unwrap_used)]

use sim_data::{
    DatasetCheck, FileRole, IMPORT_RECORD_SCHEMA_VERSION, ImportFile, ImportOrigin, ImportRecord,
    ModificationRecord, Modifications, Reference, load_import_record_json, load_import_record_toml,
    sha256_hex, validate_import_record,
};

fn record() -> ImportRecord {
    ImportRecord {
        schema_version: IMPORT_RECORD_SCHEMA_VERSION,
        dataset_id: "synthetic-test-record".to_owned(),
        maintainer: "Synthetic test fixture (not a real dataset)".to_owned(),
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
        files: vec![
            ImportFile {
                path: "synthetic.dat".to_owned(),
                sha256: sha256_hex(b"synthetic fixture bytes"),
                role: FileRole::Data,
            },
            ImportFile {
                path: "LICENSE.txt".to_owned(),
                sha256: sha256_hex(b"synthetic licence text"),
                role: FileRole::Licence,
            },
        ],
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

fn has_issue(record: &ImportRecord, path_part: &str, message_part: &str) -> bool {
    let report = validate_import_record(record);
    report
        .issues()
        .iter()
        .any(|issue| issue.path.contains(path_part) && issue.message.contains(message_part))
}

#[test]
fn valid_import_record_round_trips_json_and_toml() {
    let record = record();
    let report = validate_import_record(&record);
    assert!(report.is_ok(), "{report}");

    let json = serde_json::to_string_pretty(&record).unwrap();
    let from_json = load_import_record_json(&json).unwrap();
    assert_eq!(record, from_json);

    let toml_text = toml::to_string(&record).unwrap();
    let from_toml = load_import_record_toml(&toml_text).unwrap();
    assert_eq!(record, from_toml);
}

#[test]
fn schema_version_and_identity_are_validated() {
    let mut bad = record();
    bad.schema_version = 2;
    assert!(has_issue(&bad, "schema_version", "expected 1"));

    let mut bad = record();
    bad.dataset_id = "bad id!".to_owned();
    assert!(has_issue(&bad, "dataset_id", "ASCII letters"));

    let mut bad = record();
    bad.references.clear();
    assert!(has_issue(&bad, "references", "at least one"));
}

#[test]
fn file_roles_paths_and_hashes_are_validated() {
    let mut missing_licence = record();
    missing_licence
        .files
        .retain(|file| file.role == FileRole::Data);
    assert!(has_issue(&missing_licence, "files", "licence` or `notice"));

    let mut missing_data = record();
    missing_data
        .files
        .retain(|file| file.role == FileRole::Licence);
    assert!(has_issue(&missing_data, "files", "role `data`"));

    for bad_path in [
        "../outside.dat",
        "/absolute.dat",
        "a\\b.dat",
        "a//b.dat",
        "./x.dat",
    ] {
        let mut bad = record();
        bad.files[0].path = bad_path.to_owned();
        assert!(
            has_issue(&bad, "files[0].path", "relative forward-slash"),
            "path should be rejected: {bad_path}"
        );
    }

    let mut duplicate = record();
    duplicate.files[1].path = duplicate.files[0].path.clone();
    assert!(has_issue(
        &duplicate,
        "files[1].path",
        "duplicate file path"
    ));

    for bad_hash in ["ABC", "zzzz", &"A".repeat(64)] {
        let mut bad = record();
        bad.files[0].sha256 = bad_hash.to_owned();
        assert!(
            has_issue(&bad, "files[0].sha256", "64 lowercase"),
            "hash should be rejected: {bad_hash}"
        );
    }
}

#[test]
fn modification_status_is_explicit() {
    let mut empty = record();
    empty.modifications = Modifications::Documented {
        records: Vec::new(),
    };
    assert!(has_issue(
        &empty,
        "modifications.records",
        "at least one record"
    ));

    let mut documented = record();
    documented.modifications = Modifications::Documented {
        records: vec![ModificationRecord {
            target: "synthetic.dat".to_owned(),
            method: "synthetic test transformation".to_owned(),
            reason: "synthetic test".to_owned(),
            original: "synthetic original".to_owned(),
            derived: "synthetic derived".to_owned(),
            tool_version: Some("synthetic-tool 0".to_owned()),
        }],
    };
    let report = validate_import_record(&documented);
    assert!(report.is_ok(), "{report}");
}

#[test]
fn owner_approval_fields_must_be_consistent() {
    let mut approved_missing = record();
    approved_missing.check.owner_approved = true;
    assert!(has_issue(
        &approved_missing,
        "owner_approval_date",
        "required when owner_approved is true"
    ));
    assert!(has_issue(
        &approved_missing,
        "owner_approval_reference",
        "required when owner_approved is true"
    ));

    let mut approved = record();
    approved.check.owner_approved = true;
    approved.check.owner_approval_date = Some("2026-02-31".to_owned());
    approved.check.owner_approval_reference = Some("synthetic approval record".to_owned());
    assert!(has_issue(
        &approved,
        "owner_approval_date",
        "valid YYYY-MM-DD"
    ));
    approved.check.owner_approval_date = Some("2026-12-28".to_owned());
    let report = validate_import_record(&approved);
    assert!(report.is_ok(), "{report}");

    let mut unapproved_with_date = record();
    unapproved_with_date.check.owner_approval_date = Some("2026-12-28".to_owned());
    assert!(has_issue(
        &unapproved_with_date,
        "owner_approval_date",
        "must be absent when owner_approved is false"
    ));
}

#[test]
fn calendar_dates_are_validated() {
    let mut bad = record();
    bad.check.completed_date = "2026-02-29".to_owned();
    assert!(has_issue(&bad, "completed_date", "valid YYYY-MM-DD"));

    let mut bad_access = record();
    bad_access.accessed = "2026-13-01".to_owned();
    assert!(has_issue(&bad_access, "accessed", "valid YYYY-MM-DD"));
}

#[test]
fn import_record_json_schema_has_defs() {
    let schema = sim_data::import_record_json_schema().unwrap();
    assert_eq!(schema["title"], "ImportRecord");
    assert!(schema["$defs"]["ImportFile"].is_object());
    assert!(schema["$defs"]["Modifications"].is_object());
    assert!(schema["$defs"]["DatasetCheck"].is_object());
}
