//! Headless DamaLab command line interface.

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
DamaLab CLI

Usage:
  damalab-cli --version
  damalab-cli validate <data-pack.toml|data-pack.json>
  damalab-cli verify-import <import-record.toml|import-record.json> --root <dir>
  damalab-cli schema
  damalab-cli schema import-record
  damalab-cli help
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        [] | ["help"] | ["--help"] | ["-h"] => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["--version"] => {
            println!("DamaLab {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["schema"] => match sim_data::json_schema_string() {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("failed to generate schema: {error}");
                ExitCode::FAILURE
            }
        },
        ["schema", "import-record"] => match sim_data::import_record_json_schema_string() {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("failed to generate import-record schema: {error}");
                ExitCode::FAILURE
            }
        },
        ["validate", path] => validate_file(path),
        ["verify-import", path, "--root", root] => verify_import_file(path, root),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn validate_file(path: &str) -> ExitCode {
    let input = match std::fs::read_to_string(path) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("cannot read `{path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = if path.ends_with(".json") {
        match sim_data::parse_json(&input) {
            Ok(pack) => pack,
            Err(error) => {
                eprintln!("parse error: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match sim_data::parse_toml(&input) {
            Ok(pack) => pack,
            Err(error) => {
                eprintln!("parse error: {error}");
                return ExitCode::FAILURE;
            }
        }
    };
    let report = sim_data::validate_pack(&pack);
    if report.is_ok() {
        println!("valid: {path}");
        ExitCode::SUCCESS
    } else {
        eprintln!("validation failed: {path}");
        eprintln!("{report}");
        ExitCode::FAILURE
    }
}

fn verify_import_file(record_path: &str, root: &str) -> ExitCode {
    let input = match std::fs::read_to_string(record_path) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("cannot read `{record_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let record = if record_path.ends_with(".json") {
        match sim_data::parse_import_record_json(&input) {
            Ok(record) => record,
            Err(error) => {
                eprintln!("parse error: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match sim_data::parse_import_record_toml(&input) {
            Ok(record) => record,
            Err(error) => {
                eprintln!("parse error: {error}");
                return ExitCode::FAILURE;
            }
        }
    };
    let validation = sim_data::validate_import_record(&record);
    if !validation.is_ok() {
        eprintln!("validation failed: {record_path}");
        eprintln!("{validation}");
        return ExitCode::FAILURE;
    }
    let report = sim_cli::verify_import_files(&record, Path::new(root));
    if report.is_ok() {
        println!(
            "verified: {record_path} ({} files)",
            report.verified_files()
        );
        ExitCode::SUCCESS
    } else {
        eprintln!("verification failed: {record_path}");
        eprintln!("{report}");
        ExitCode::FAILURE
    }
}
