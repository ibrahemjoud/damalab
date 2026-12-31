//! Headless verification helpers for the DamaLab CLI.

pub mod analytical_scenario;
pub mod balance;
pub mod decay_scenario;
pub mod equilibrium_scenario;
pub mod hplc_scenario;
pub mod isotopes;
pub mod kinetics_scenario;
pub mod network;
pub mod reference;

use std::fmt;
use std::path::{Component, Path};

use sim_data::{
    DataPack, FileRole, ImportRecord, Origin, PackMetadata, REFERENCE_PRESSURE_PA,
    REFERENCE_TEMPERATURE_K, ReferenceState, SUPPORTED_SCHEMA_VERSION, Source,
    TransformationRecord, parse_iaea_ground_states, parse_nasa_thermo, parse_nasa_transport,
    parse_phreeqc, sha256_hex, validate_import_record, validate_pack,
};

pub use analytical_scenario::{
    ANALYTICAL_SCENARIO_SCHEMA_VERSION, AnalyticalTitrationScenario, GravimetryReagent,
    GravimetryReport, GravimetryScenario, HiddenTrueSample, TitrantSpec, TitrationReport,
    format_gravimetry_report, format_titration_report, parse_analytical_scenario_json,
    parse_analytical_scenario_toml, parse_gravimetry_scenario_json, parse_gravimetry_scenario_toml,
    run_gravimetry_scenario, run_titration_scenario,
};
pub use balance::{BALANCE_USAGE, BalanceOutput, run_balance};
pub use decay_scenario::{
    DecayRun, DecayScenario, InitialNuclide, ScenarioTime, TimeResult, format_decay_report,
    format_iaea_decay_audit_report, parse_scenario_json, parse_scenario_toml, run_decay_scenario,
};
pub use equilibrium_scenario::{
    EQUILIBRIUM_SCENARIO_SCHEMA_VERSION, EquilibriumScenario, GasPhaseScenario, HeatModeScenario,
    HeatScenario, InitialGas, InitialSolid, ReagentAddition, format_equilibrium_report,
    parse_equilibrium_scenario_json, parse_equilibrium_scenario_toml, run_equilibrium_scenario,
};
pub use hplc_scenario::{
    AnalyteScenario, ColumnScenario, EfficiencyScenario, GradientAnalyteJson,
    GradientAnalyteScenario, GradientRunScenario, GradientSegmentScenario,
    HPLC_SCENARIO_SCHEMA_VERSION, HplcGradientReportJson, HplcGradientScenario,
    HplcIsocraticScenario, HplcPeakJson, HplcReportJson, ImperfectionsScenario, MeasuredPeakJson,
    RunScenario, SignalPointJson, format_hplc_gradient_json, format_hplc_json,
    parse_hplc_gradient_scenario_json, parse_hplc_gradient_scenario_toml, parse_hplc_scenario_json,
    parse_hplc_scenario_toml, run_hplc_gradient_scenario, run_hplc_isocratic_scenario,
};
pub use isotopes::format_isotope_report;
pub use kinetics_scenario::{
    InitialKineticsSpecies, KINETICS_SCENARIO_SCHEMA_VERSION, KineticsScenario, KineticsTime,
    format_kinetics_report, parse_kinetics_scenario_json, parse_kinetics_scenario_toml,
    run_kinetics_scenario,
};
pub use network::{format_network_report, network_report_json};
pub use reference::{
    cod_formula_matches, cod_report_json, curate_cod_catalog, format_cod_report, format_jpl_report,
    format_ord_report, jpl_report_json, load_cod_catalog, load_jpl_catalog, load_ord_catalog,
    load_pack_for_matching, ord_report_json,
};

/// Supported raw dataset conversion kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConversionKind {
    /// USGS PHREEQC database file.
    Phreeqc,
    /// NASA CEA `thermo.inp`.
    NasaThermo,
    /// NASA CEA `trans.inp`.
    NasaTransport,
    /// IAEA LiveChart ground-state CSV.
    IaeaGroundStates,
}

impl ConversionKind {
    /// Parse the CLI name for a conversion kind.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "phreeqc" => Some(Self::Phreeqc),
            "nasa-thermo" => Some(Self::NasaThermo),
            "nasa-transport" => Some(Self::NasaTransport),
            "iaea-ground-states" => Some(Self::IaeaGroundStates),
            _ => None,
        }
    }

    fn method(self) -> &'static str {
        match self {
            Self::Phreeqc => "DamaLab sim-data PHREEQC database parser v1",
            Self::NasaThermo => "DamaLab sim-data NASA CEA thermo.inp fixed-width parser v1",
            Self::NasaTransport => "DamaLab sim-data NASA CEA trans.inp fixed-width parser v1",
            Self::IaeaGroundStates => "DamaLab sim-data IAEA LiveChart ground_states CSV parser v1",
        }
    }
}

/// Convert one approved, unmodified imported data file into a generated
/// source-model `DataPack`.
///
/// The function validates the import record, verifies all listed files and
/// hashes under `record_root`, parses the requested data file, builds a
/// generated pack with transformation provenance, and validates the pack.
pub fn convert_imported_file(
    import_record: &ImportRecord,
    record_root: &Path,
    file_name: &str,
    kind: ConversionKind,
) -> Result<DataPack, String> {
    let validation = validate_import_record(import_record);
    if !validation.is_ok() {
        return Err(format!("invalid import record:\n{validation}"));
    }
    if !import_record.check.owner_approved {
        return Err("import record is not owner-approved".to_owned());
    }
    let file = import_record
        .files
        .iter()
        .find(|file| file.path == file_name && file.role == FileRole::Data)
        .ok_or_else(|| format!("data file `{file_name}` is not listed in the import record"))?;
    let verification = verify_import_files(import_record, record_root);
    if !verification.is_ok() {
        return Err(format!("import file verification failed:\n{verification}"));
    }
    let bytes = std::fs::read(record_root.join(file_name))
        .map_err(|error| format!("cannot read `{file_name}`: {error}"))?;
    let records = match kind {
        ConversionKind::Phreeqc => parse_phreeqc(&bytes, &import_record.dataset_id),
        ConversionKind::NasaThermo => parse_nasa_thermo(&bytes, &import_record.dataset_id),
        ConversionKind::NasaTransport => parse_nasa_transport(&bytes, &import_record.dataset_id),
        ConversionKind::IaeaGroundStates => {
            parse_iaea_ground_states(&bytes, &import_record.dataset_id)
        }
    }
    .map_err(|error| format!("parse error in `{file_name}`: {error}"))?;

    let source = Source {
        id: import_record.dataset_id.clone(),
        title: format!("Imported dataset {}", import_record.dataset_id),
        version: import_record.upstream_version.clone(),
        licence: import_record.licence.clone(),
        accessed: import_record.accessed.clone(),
        origin: Origin::Imported,
        reference: import_record
            .references
            .iter()
            .map(|reference| reference.citation.as_str())
            .collect::<Vec<_>>()
            .join(" | "),
        attribution: import_record.attribution.clone(),
        upstream_version: Some(import_record.upstream_version.clone()),
        dataset_id: Some(import_record.dataset_id.clone()),
        url: Some(import_record.upstream_location.clone()),
        notes: Some(format!(
            "Import record: data/imported/{}/import-record.toml",
            import_record.dataset_id
        )),
    };
    let pack_id = format!(
        "{}-{}",
        import_record.dataset_id,
        sanitize_id_component(file_name)
    );
    let pack = DataPack {
        schema_version: SUPPORTED_SCHEMA_VERSION,
        pack: PackMetadata {
            id: pack_id,
            name: format!("Converted {file_name} from {}", import_record.dataset_id),
            version: "1".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            description: Some(format!(
                "Generated from unmodified imported file data/imported/{dataset_id}/{file_name} (SHA-256 {hash}); source values are preserved as source-model records. The imported file retains its original licence.",
                dataset_id = import_record.dataset_id,
                hash = file.sha256,
            )),
            reference_state: ReferenceState {
                temperature_k: REFERENCE_TEMPERATURE_K,
                pressure_pa: REFERENCE_PRESSURE_PA,
            },
            origin: Origin::Generated,
        },
        sources: vec![source],
        elements: Vec::new(),
        species: Vec::new(),
        reactions: Vec::new(),
        source_models: records,
        transformations: vec![TransformationRecord {
            source: import_record.dataset_id.clone(),
            input_file: file_name.to_owned(),
            input_sha256: file.sha256.clone(),
            method: kind.method().to_owned(),
            reason: "Convert approved raw imported file into validated source-faithful model records; numeric values are copied from source text and the raw file is retained for audit.".to_owned(),
            original_retained: true,
        }],
        equilibrium: None,
        kinetics: None,
        gas_equilibrium: None,
        model_selection: None,
    };
    let report = validate_pack(&pack);
    if report.is_ok() {
        Ok(pack)
    } else {
        Err(format!("generated pack failed validation:\n{report}"))
    }
}

fn sanitize_id_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

/// Serialize a generated pack to pretty JSON.
pub fn pack_to_json(pack: &DataPack) -> Result<String, String> {
    serde_json::to_string_pretty(pack)
        .map(|mut text| {
            text.push('\n');
            text
        })
        .map_err(|error| format!("cannot serialize pack: {error}"))
}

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
