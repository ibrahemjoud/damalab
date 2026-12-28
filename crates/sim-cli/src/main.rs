//! Headless DamaLab command line interface.

use std::process::ExitCode;

const USAGE: &str = "\
DamaLab CLI

Usage:
  damalab-cli --version
  damalab-cli validate <data-pack.toml|data-pack.json>
  damalab-cli schema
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
        ["validate", path] => validate_file(path),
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
