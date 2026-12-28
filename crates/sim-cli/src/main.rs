//! Headless DamaLab command line interface.

use std::path::Path;
use std::process::ExitCode;

use sim_cli::{
    ConversionKind, convert_imported_file, format_decay_report, format_equilibrium_report,
    format_kinetics_report, pack_to_json, parse_equilibrium_scenario_json,
    parse_equilibrium_scenario_toml, parse_kinetics_scenario_json, parse_kinetics_scenario_toml,
    parse_scenario_json, parse_scenario_toml, run_decay_scenario, run_equilibrium_scenario,
    run_kinetics_scenario, verify_import_files,
};
use sim_data::ImportRecord;

const USAGE: &str = "\
DamaLab CLI

Usage:
  damalab-cli --version
  damalab-cli validate <data-pack.toml|data-pack.json>
  damalab-cli verify-import <import-record.toml|import-record.json> --root <dir>
  damalab-cli convert <phreeqc|nasa-thermo|nasa-transport|iaea-ground-states> <import-record> <root-dir> <file-name> <output.json>
  damalab-cli decay <scenario.toml|scenario.json> --database <generated-iaea-pack.json>
  damalab-cli equilibrium <scenario.toml|scenario.json> --database <curated-equilibrium-pack.json>
  damalab-cli kinetics <scenario.toml|scenario.json> --database <kinetics-pack.json>
  damalab-cli curate equilibrium-m3 <phreeqc-source-pack.json> <chnosz-import-record> <chnosz-root-dir> <output.json>
  damalab-cli curate m4-agcl <wateq4f-source-pack.json> <output.json>
  damalab-cli curate m4-co2-gas <phreeqc-source-pack.json> <nasa-thermo-source-pack.json> <output.json>
  damalab-cli curate m4-fe-o2-redox <phreeqc-source-pack.json> <output.json>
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
        ["convert", kind, record_path, root, file_name, output] => {
            convert_file(kind, record_path, root, file_name, output)
        }
        ["decay", scenario_path, "--database", database_path] => {
            run_decay_file(scenario_path, database_path)
        }
        ["equilibrium", scenario_path, "--database", database_path] => {
            run_equilibrium_file(scenario_path, database_path)
        }
        ["kinetics", scenario_path, "--database", database_path] => {
            run_kinetics_file(scenario_path, database_path)
        }
        [
            "curate",
            "equilibrium-m3",
            source_path,
            chnosz_record,
            chnosz_root,
            output_path,
        ] => curate_equilibrium_m3(source_path, chnosz_record, chnosz_root, output_path),
        ["curate", "m4-agcl", source_path, output_path] => curate_m4_agcl(source_path, output_path),
        ["curate", "m4-co2-gas", source_path, nasa_path, output_path] => {
            curate_m4_co2_gas(source_path, nasa_path, output_path)
        }
        ["curate", "m4-fe-o2-redox", source_path, output_path] => curate_simple(
            source_path,
            output_path,
            "m4-fe-o2-redox",
            sim_data::curate_m4_fe_o2_redox_pack,
        ),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn read_import_record(path: &str) -> Result<ImportRecord, String> {
    let input =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read `{path}`: {error}"))?;
    if path.ends_with(".json") {
        sim_data::parse_import_record_json(&input).map_err(|error| format!("parse error: {error}"))
    } else {
        sim_data::parse_import_record_toml(&input).map_err(|error| format!("parse error: {error}"))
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
    let record = match read_import_record(record_path) {
        Ok(record) => record,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let validation = sim_data::validate_import_record(&record);
    if !validation.is_ok() {
        eprintln!("validation failed: {record_path}");
        eprintln!("{validation}");
        return ExitCode::FAILURE;
    }
    let report = verify_import_files(&record, Path::new(root));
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

fn run_decay_file(scenario_path: &str, database_path: &str) -> ExitCode {
    let scenario_text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_scenario_json(&scenario_text)
    } else {
        parse_scenario_toml(&scenario_text)
    };
    let scenario = match scenario {
        Ok(scenario) => scenario,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let pack_text = match std::fs::read_to_string(database_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{database_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::load_json(&pack_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("database pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let run = match run_decay_scenario(&scenario, &pack) {
        Ok(run) => run,
        Err(error) => {
            eprintln!("decay scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    print!(
        "{}",
        format_decay_report(&pack, scenario_path, &scenario, &run)
    );
    ExitCode::SUCCESS
}

fn run_equilibrium_file(scenario_path: &str, database_path: &str) -> ExitCode {
    let scenario_text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_equilibrium_scenario_json(&scenario_text)
    } else {
        parse_equilibrium_scenario_toml(&scenario_text)
    };
    let scenario = match scenario {
        Ok(scenario) => scenario,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let pack_text = match std::fs::read_to_string(database_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{database_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::load_json(&pack_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("database pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let solution = match run_equilibrium_scenario(&scenario, &pack) {
        Ok(solution) => solution,
        Err(error) => {
            eprintln!("equilibrium scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    print!(
        "{}",
        format_equilibrium_report(&pack, scenario_path, &scenario, &solution)
    );
    ExitCode::SUCCESS
}

fn run_kinetics_file(scenario_path: &str, database_path: &str) -> ExitCode {
    let scenario_text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_kinetics_scenario_json(&scenario_text)
    } else {
        parse_kinetics_scenario_toml(&scenario_text)
    };
    let scenario = match scenario {
        Ok(scenario) => scenario,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let pack_text = match std::fs::read_to_string(database_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{database_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::load_json(&pack_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("database pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let solution = match run_kinetics_scenario(&scenario, &pack) {
        Ok(solution) => solution,
        Err(error) => {
            eprintln!("kinetics scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    print!(
        "{}",
        format_kinetics_report(&pack, scenario_path, &scenario, &solution)
    );
    ExitCode::SUCCESS
}

fn curate_equilibrium_m3(
    source_path: &str,
    chnosz_record_path: &str,
    chnosz_root: &str,
    output: &str,
) -> ExitCode {
    let source_text = match std::fs::read_to_string(source_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{source_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let source_pack = match sim_data::load_json(&source_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("source pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let chnosz_import = match read_import_record(chnosz_record_path) {
        Ok(record) => record,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let validation = sim_data::validate_import_record(&chnosz_import);
    if !validation.is_ok() {
        eprintln!("CHNOSZ import record is invalid:\n{validation}");
        return ExitCode::FAILURE;
    }
    let verification = verify_import_files(&chnosz_import, Path::new(chnosz_root));
    if !verification.is_ok() {
        eprintln!("CHNOSZ import verification failed:\n{verification}");
        return ExitCode::FAILURE;
    }
    let Some(csv_file) = chnosz_import
        .files
        .iter()
        .find(|file| file.path == "organic_aq.csv" && file.role == sim_data::FileRole::Data)
    else {
        eprintln!("CHNOSZ import record does not list organic_aq.csv as data");
        return ExitCode::FAILURE;
    };
    let csv_path = Path::new(chnosz_root).join(&csv_file.path);
    let csv_bytes = match std::fs::read(&csv_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read `{}`: {error}", csv_path.display());
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::curate_m3_equilibrium_pack(&source_pack, &chnosz_import, &csv_bytes)
    {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("curation failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match pack_to_json(&pack) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let output_path = Path::new(output);
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "cannot create output directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::FAILURE;
    }
    if let Err(error) = std::fs::write(output_path, text) {
        eprintln!("cannot write `{output}`: {error}");
        return ExitCode::FAILURE;
    }
    println!("wrote: {output}");
    ExitCode::SUCCESS
}

fn curate_m4_co2_gas(source_path: &str, nasa_path: &str, output: &str) -> ExitCode {
    let source_text = match std::fs::read_to_string(source_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{source_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let source_pack = match sim_data::load_json(&source_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("source pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let nasa_text = match std::fs::read_to_string(nasa_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{nasa_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let nasa_pack = match sim_data::load_json(&nasa_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("NASA thermo source pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::curate_m4_co2_gas_pack(&source_pack, &nasa_pack) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("m4-co2-gas curation failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    write_pack_output(&pack, output)
}

fn write_pack_output(pack: &sim_data::DataPack, output: &str) -> ExitCode {
    let text = match pack_to_json(pack) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let output_path = Path::new(output);
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "cannot create output directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::FAILURE;
    }
    if let Err(error) = std::fs::write(output_path, text) {
        eprintln!("cannot write `{output}`: {error}");
        return ExitCode::FAILURE;
    }
    println!("wrote: {output}");
    ExitCode::SUCCESS
}

fn curate_simple(
    source_path: &str,
    output: &str,
    label: &str,
    builder: fn(&sim_data::DataPack) -> Result<sim_data::DataPack, String>,
) -> ExitCode {
    let source_text = match std::fs::read_to_string(source_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{source_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let source_pack = match sim_data::load_json(&source_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("source pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match builder(&source_pack) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("{label} curation failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match pack_to_json(&pack) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let output_path = Path::new(output);
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "cannot create output directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::FAILURE;
    }
    if let Err(error) = std::fs::write(output_path, text) {
        eprintln!("cannot write `{output}`: {error}");
        return ExitCode::FAILURE;
    }
    println!("wrote: {output}");
    ExitCode::SUCCESS
}

fn curate_m4_agcl(source_path: &str, output: &str) -> ExitCode {
    let source_text = match std::fs::read_to_string(source_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{source_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let source_pack = match sim_data::load_json(&source_text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("source pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::curate_m4_agcl_pack(&source_pack) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("curation failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match pack_to_json(&pack) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let output_path = Path::new(output);
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "cannot create output directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::FAILURE;
    }
    if let Err(error) = std::fs::write(output_path, text) {
        eprintln!("cannot write `{output}`: {error}");
        return ExitCode::FAILURE;
    }
    println!("wrote: {output}");
    ExitCode::SUCCESS
}

fn convert_file(
    kind: &str,
    record_path: &str,
    root: &str,
    file_name: &str,
    output: &str,
) -> ExitCode {
    let Some(kind) = ConversionKind::parse(kind) else {
        eprintln!("unknown conversion kind `{kind}`");
        return ExitCode::from(2);
    };
    let record = match read_import_record(record_path) {
        Ok(record) => record,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match convert_imported_file(&record, Path::new(root), file_name, kind) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("conversion failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    let text = match pack_to_json(&pack) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let output_path = Path::new(output);
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "cannot create output directory `{}`: {error}",
            parent.display()
        );
        return ExitCode::FAILURE;
    }
    if let Err(error) = std::fs::write(output_path, text) {
        eprintln!("cannot write `{output}`: {error}");
        return ExitCode::FAILURE;
    }
    println!("wrote: {output}");
    ExitCode::SUCCESS
}
