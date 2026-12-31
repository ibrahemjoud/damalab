//! Headless DamaLab command line interface.

use std::path::Path;
use std::process::ExitCode;

use sim_cli::{
    ConversionKind, cod_report_json, convert_imported_file, curate_cod_catalog, format_cod_report,
    format_decay_report, format_equilibrium_report, format_gravimetry_report,
    format_hplc_gradient_json, format_hplc_json, format_iaea_decay_audit_report,
    format_isotope_report, format_jpl_report, format_kinetics_report, format_network_report,
    format_ord_report, format_titration_report, jpl_report_json, load_cod_catalog,
    load_jpl_catalog, load_ord_catalog, network_report_json, ord_report_json, pack_to_json,
    parse_analytical_scenario_json, parse_analytical_scenario_toml,
    parse_equilibrium_scenario_json, parse_equilibrium_scenario_toml,
    parse_gravimetry_scenario_json, parse_gravimetry_scenario_toml,
    parse_hplc_gradient_scenario_json, parse_hplc_gradient_scenario_toml, parse_hplc_scenario_json,
    parse_hplc_scenario_toml, parse_kinetics_scenario_json, parse_kinetics_scenario_toml,
    parse_scenario_json, parse_scenario_toml, run_balance, run_decay_scenario,
    run_equilibrium_scenario, run_gravimetry_scenario, run_hplc_gradient_scenario,
    run_hplc_isocratic_scenario, run_kinetics_scenario, run_titration_scenario,
    verify_import_files,
};
use sim_data::ImportRecord;

const USAGE: &str = "\
DamaLab CLI

Usage:
  damalab-cli --version
  damalab-cli validate <data-pack.toml|data-pack.json>
  damalab-cli network <data-pack.toml|data-pack.json> [--json]
  damalab-cli balance --species ID=FORMULA:CHARGE [--species ...] --reactants ID,... --products ID,...
  damalab-cli crystal <cod-catalog.json> [--pack <pack.json>] [--json]
  damalab-cli jpl <jpl-catalog.json> [--reaction <text>] [--temperature <K>] [--json]
  damalab-cli ord <ord-catalog.json> [--query <text>] [--json]
  damalab-cli curate cod <import-record.toml> <root-dir> <output.json>
  damalab-cli verify-import <import-record.toml|import-record.json> --root <dir>
  damalab-cli convert <phreeqc|nasa-thermo|nasa-transport|iaea-ground-states> <import-record> <root-dir> <file-name> <output.json>
  damalab-cli decay <scenario.toml|scenario.json> --database <generated-iaea-pack.json>
  damalab-cli decay-audit --database <generated-iaea-pack.json>
  damalab-cli equilibrium <scenario.toml|scenario.json> --database <curated-equilibrium-pack.json>
  damalab-cli titration <scenario.toml|scenario.json> --database <curated-equilibrium-pack.json>
  damalab-cli gravimetry <scenario.toml|scenario.json> --database <curated-equilibrium-pack.json>
  damalab-cli hplc isocratic <scenario.toml|scenario.json>
  damalab-cli hplc gradient <scenario.toml|scenario.json>
  damalab-cli isotopes <ground_states.csv> --formula <formula> [--charge <int>] [--resolution <R>]
  damalab-cli gas-equilibrium --database <gas-pack.json> --temperature <K> --pressure <Pa> --elements C=0.1,H=0.4,O=0.2
  damalab-cli kinetics <scenario.toml|scenario.json> --database <kinetics-pack.json>
  damalab-cli curate equilibrium-m3 <phreeqc-source-pack.json> <chnosz-import-record> <chnosz-root-dir> <output.json>
  damalab-cli curate m4-agcl <wateq4f-source-pack.json> <output.json>
  damalab-cli curate m4-co2-gas <phreeqc-source-pack.json> <nasa-thermo-source-pack.json> <output.json>
  damalab-cli curate m4-fe-o2-redox <phreeqc-source-pack.json> <output.json>
  damalab-cli curate m6-lab <m3-pack.json> <agcl-pack.json> <co2-gas-pack.json> <redox-pack.json> <phreeqc-source-pack.json> <output.json>
  damalab-cli catalog build phreeqc <phreeqc-source-pack.json> <output-catalog.json>
  damalab-cli catalog build nasa <nasa-thermo-source-pack.json> <output-catalog.json>
  damalab-cli catalog build chnosz <import-record.toml> <root-dir> <output-catalog.json>
  damalab-cli model build <catalog.json> --elements H,O,Na,Cl [--activity davies|pitzer] [--frozen-redox] --output <pack.json>
  damalab-cli molecule <query> --catalog <catalog.json> [--catalog ...] [--xyz <geometry.xyz> [--charge N]]
  damalab-cli quantum <xyz-file> [--charge N]
  damalab-cli coverage --catalog <catalog.json> [--catalog ...] [--elements H,O,Na,Cl] [--molecule <query>]
  damalab-cli schema catalog|coverage|molecule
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
        ["schema", "catalog"] => match sim_data::catalog_json_schema_string() {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("failed to generate catalog schema: {error}");
                ExitCode::FAILURE
            }
        },
        ["schema", "coverage"] => match sim_data::coverage_json_schema_string() {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("failed to generate coverage schema: {error}");
                ExitCode::FAILURE
            }
        },
        ["schema", "molecule"] => match sim_data::molecule_json_schema_string() {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("failed to generate molecule schema: {error}");
                ExitCode::FAILURE
            }
        },
        ["validate", path] => validate_file(path),
        ["network", path] => inspect_network_file(path, false),
        ["network", path, "--json"] => inspect_network_file(path, true),
        ["balance", rest @ ..] => balance_command(rest),
        ["crystal", catalog_path, rest @ ..] => crystal_command(catalog_path, rest),
        ["jpl", catalog_path, rest @ ..] => jpl_command(catalog_path, rest),
        ["ord", catalog_path, rest @ ..] => ord_command(catalog_path, rest),
        ["curate", "cod", record_path, root, output_path] => {
            curate_cod_command(record_path, root, output_path)
        }
        ["verify-import", path, "--root", root] => verify_import_file(path, root),
        ["convert", kind, record_path, root, file_name, output] => {
            convert_file(kind, record_path, root, file_name, output)
        }
        ["decay", scenario_path, "--database", database_path] => {
            run_decay_file(scenario_path, database_path)
        }
        ["decay-audit", "--database", database_path] => run_decay_audit_file(database_path),
        ["equilibrium", scenario_path, "--database", database_path] => {
            run_equilibrium_file(scenario_path, database_path)
        }
        ["titration", scenario_path, "--database", database_path] => {
            run_titration_file(scenario_path, database_path)
        }
        ["gravimetry", scenario_path, "--database", database_path] => {
            run_gravimetry_file(scenario_path, database_path)
        }
        ["hplc", "isocratic", scenario_path] => run_hplc_isocratic_file(scenario_path),
        ["hplc", "gradient", scenario_path] => run_hplc_gradient_file(scenario_path),
        ["isotopes", csv_path, rest @ ..] => run_isotopes_file(csv_path, rest),
        ["kinetics", scenario_path, "--database", database_path] => {
            run_kinetics_file(scenario_path, database_path)
        }
        ["gas-equilibrium", "--database", database_path, rest @ ..] => {
            run_gas_equilibrium(database_path, rest)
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
        [
            "curate",
            "m6-lab",
            m3_path,
            agcl_path,
            co2_path,
            redox_path,
            phreeqc_path,
            output_path,
        ] => curate_m6_lab(
            m3_path,
            agcl_path,
            co2_path,
            redox_path,
            phreeqc_path,
            output_path,
        ),
        ["catalog", "build", "phreeqc", source_path, output] => {
            build_catalog_command(source_path, output, "phreeqc")
        }
        ["catalog", "build", "nasa", source_path, output] => {
            build_catalog_command(source_path, output, "nasa")
        }
        ["catalog", "build", "chnosz", record_path, root, output] => {
            build_chnosz_catalog_command(record_path, root, output)
        }
        ["model", "build", catalog_path, rest @ ..] => build_model_command(catalog_path, rest),
        ["molecule", query, rest @ ..] => molecule_command(query, rest),
        ["quantum", xyz_path, rest @ ..] => quantum_command(xyz_path, rest),
        ["coverage", rest @ ..] => coverage_command(rest),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn load_catalogs(paths: &[String]) -> Result<Vec<sim_data::ThermoCatalog>, String> {
    if paths.is_empty() {
        return Err("at least one --catalog is required".to_owned());
    }
    let mut catalogs = Vec::with_capacity(paths.len());
    for path in paths {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read `{path}`: {error}"))?;
        let catalog: sim_data::ThermoCatalog = serde_json::from_str(&text)
            .map_err(|error| format!("catalog parse error in `{path}`: {error}"))?;
        catalogs.push(catalog);
    }
    Ok(catalogs)
}

fn molecule_command(query: &str, args: &[&str]) -> ExitCode {
    let mut paths = Vec::new();
    let mut xyz_path: Option<String> = None;
    let mut charge = 0i32;
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--catalog" => {
                index += 1;
                if let Some(path) = args.get(index) {
                    paths.push((*path).to_owned());
                } else {
                    eprintln!("--catalog requires a path");
                    return ExitCode::from(2);
                }
            }
            "--xyz" => {
                index += 1;
                if let Some(path) = args.get(index) {
                    xyz_path = Some((*path).to_owned());
                } else {
                    eprintln!("--xyz requires a path");
                    return ExitCode::from(2);
                }
            }
            "--charge" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--charge requires an integer");
                    return ExitCode::from(2);
                };
                match value.parse::<i32>() {
                    Ok(value) => charge = value,
                    Err(_) => {
                        eprintln!("invalid charge `{value}`");
                        return ExitCode::from(2);
                    }
                }
            }
            other => {
                eprintln!("unknown molecule option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let catalogs = match load_catalogs(&paths) {
        Ok(catalogs) => catalogs,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let xyz = match xyz_path {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(error) => {
                eprintln!("cannot read `{path}`: {error}");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let refs: Vec<&sim_data::ThermoCatalog> = catalogs.iter().collect();
    let analysis = sim_data::analyze_molecule_with_quantum(&refs, query, xyz.as_deref(), charge);
    match serde_json::to_string_pretty(&analysis) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot serialize molecule analysis: {error}");
            ExitCode::FAILURE
        }
    }
}

fn quantum_command(xyz_path: &str, args: &[&str]) -> ExitCode {
    let mut charge = 0i32;
    let mut index = 0usize;
    while index < args.len() {
        if args[index] == "--charge" {
            index += 1;
            let Some(value) = args.get(index) else {
                eprintln!("--charge requires an integer");
                return ExitCode::from(2);
            };
            match value.parse::<i32>() {
                Ok(value) => charge = value,
                Err(_) => {
                    eprintln!("invalid charge `{value}`");
                    return ExitCode::from(2);
                }
            }
        } else {
            eprintln!("unknown quantum option `{}`", args[index]);
            return ExitCode::from(2);
        }
        index += 1;
    }
    let xyz = match std::fs::read_to_string(xyz_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{xyz_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let result = sim_data::run_native_xtb(&xyz, charge);
    match serde_json::to_string_pretty(&result) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot serialize quantum result: {error}");
            ExitCode::FAILURE
        }
    }
}

fn coverage_command(args: &[&str]) -> ExitCode {
    let mut paths = Vec::new();
    let mut elements: Option<Vec<String>> = None;
    let mut molecule: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--catalog" => {
                index += 1;
                if let Some(path) = args.get(index) {
                    paths.push((*path).to_owned());
                } else {
                    eprintln!("--catalog requires a path");
                    return ExitCode::from(2);
                }
            }
            "--elements" => {
                index += 1;
                let Some(list) = args.get(index) else {
                    eprintln!("--elements requires a comma-separated list");
                    return ExitCode::from(2);
                };
                let parsed: Vec<String> = list
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(|value| {
                        sim_data::normalize_element_symbol(value)
                            .map(str::to_owned)
                            .unwrap_or_else(|| value.to_owned())
                    })
                    .collect();
                elements = Some(parsed);
            }
            "--molecule" => {
                index += 1;
                let Some(query) = args.get(index) else {
                    eprintln!("--molecule requires a query");
                    return ExitCode::from(2);
                };
                molecule = Some((*query).to_owned());
            }
            other => {
                eprintln!("unknown coverage option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let catalogs = match load_catalogs(&paths) {
        Ok(catalogs) => catalogs,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let refs: Vec<&sim_data::ThermoCatalog> = catalogs.iter().collect();
    let report =
        sim_data::generate_coverage_report(&refs, elements.as_deref(), molecule.as_deref());
    match serde_json::to_string_pretty(&report) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot serialize coverage report: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_gas_equilibrium(database_path: &str, args: &[&str]) -> ExitCode {
    let text = match std::fs::read_to_string(database_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{database_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::load_json(&text) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("gas pack error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut temperature_k: Option<f64> = None;
    let mut pressure_pa: Option<f64> = Some(100_000.0);
    let mut elements: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--temperature" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--temperature requires a value");
                    return ExitCode::from(2);
                };
                match value.parse::<f64>() {
                    Ok(value) => temperature_k = Some(value),
                    Err(_) => {
                        eprintln!("invalid temperature `{value}`");
                        return ExitCode::from(2);
                    }
                }
            }
            "--pressure" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--pressure requires a value");
                    return ExitCode::from(2);
                };
                match value.parse::<f64>() {
                    Ok(value) => pressure_pa = Some(value),
                    Err(_) => {
                        eprintln!("invalid pressure `{value}`");
                        return ExitCode::from(2);
                    }
                }
            }
            "--elements" => {
                index += 1;
                let Some(list) = args.get(index) else {
                    eprintln!("--elements requires comma-separated Element=mol pairs");
                    return ExitCode::from(2);
                };
                for item in list
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    let Some((element, amount)) = item.split_once('=') else {
                        eprintln!("invalid element total `{item}`; expected Element=mol");
                        return ExitCode::from(2);
                    };
                    let Some(symbol) = sim_data::normalize_element_symbol(element) else {
                        eprintln!("unknown element symbol `{element}`");
                        return ExitCode::from(2);
                    };
                    let Ok(amount) = amount.trim().parse::<f64>() else {
                        eprintln!("invalid amount `{amount}` for {element}");
                        return ExitCode::from(2);
                    };
                    *elements.entry(symbol.to_owned()).or_insert(0.0) += amount;
                }
            }
            other => {
                eprintln!("unknown gas-equilibrium option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let Some(temperature_k) = temperature_k else {
        eprintln!("gas-equilibrium requires --temperature");
        return ExitCode::from(2);
    };
    let pressure_pa = pressure_pa.unwrap_or(100_000.0);
    if elements.is_empty() {
        eprintln!("gas-equilibrium requires --elements");
        return ExitCode::from(2);
    }
    match sim_data::solve_gas_pack(&pack, temperature_k, pressure_pa, &elements) {
        Ok(solution) => {
            println!("method: {}", solution.method);
            println!(
                "status: {}",
                sim_core::status::SimulationOutcome::simulation_status(&solution)
            );
            println!("standard state: {}", solution.standard_state_note);
            println!(
                "T = {} K | P = {} Pa | iterations = {} | active-set changes = {}",
                solution.temperature_k,
                solution.pressure_pa,
                solution.iterations,
                solution.active_set_iterations
            );
            println!(
                "max potential residual = {:.3e} | max balance residual = {:.3e} | charge balance = {:.3e} mol",
                solution.max_potential_residual,
                solution.max_balance_residual,
                solution.charge_balance_mol
            );
            println!("gas species:");
            for species in &solution.gas_species {
                println!(
                    "  {:<20} amount = {:.6e} mol | y = {:.6e} | p = {:.6e} Pa | charge {}",
                    species.id,
                    species.amount_mol,
                    species.mole_fraction,
                    species.partial_pressure_pa,
                    species.charge
                );
            }
            println!("condensed phases:");
            for phase in &solution.condensed_phases {
                println!(
                    "  {:<20} amount = {:.6e} mol | present = {}",
                    phase.id, phase.amount_mol, phase.present
                );
            }
            println!("element residuals:");
            for (element, residual) in &solution.element_residuals {
                println!("  {element}: {residual:.6e} mol");
            }
            println!("timing: Unknown (equilibrium state only)");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("gas equilibrium failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn write_json_file<T: serde::Serialize>(value: &T, output: &str) -> ExitCode {
    let text = match serde_json::to_string_pretty(value) {
        Ok(text) => text + "\n",
        Err(error) => {
            eprintln!("cannot serialize output: {error}");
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

fn build_catalog_command(source_path: &str, output: &str, kind: &str) -> ExitCode {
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
    let catalog_id = format!("catalog-{}", source_pack.pack.id);
    let catalog = match kind {
        "phreeqc" => sim_data::build_phreeqc_catalog(&source_pack, &catalog_id),
        "nasa" => sim_data::build_nasa_catalog(&source_pack, &catalog_id),
        other => {
            eprintln!("unsupported catalog kind `{other}`");
            return ExitCode::from(2);
        }
    };
    match catalog {
        Ok(catalog) => {
            eprintln!(
                "catalog {}: {} species, {} reactions, {} phases, {} pitzer parameters, {} exclusions",
                catalog.catalog.id,
                catalog.conversion_report.converted_species,
                catalog.conversion_report.converted_reactions,
                catalog.conversion_report.converted_phases,
                catalog.conversion_report.converted_pitzer_parameters,
                catalog.conversion_report.excluded_records
            );
            write_json_file(&catalog, output)
        }
        Err(error) => {
            eprintln!("catalog build failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn build_chnosz_catalog_command(record_path: &str, root: &str, output: &str) -> ExitCode {
    let record = match read_import_record(record_path) {
        Ok(record) => record,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let file = match record
        .files
        .iter()
        .find(|file| file.role == sim_data::FileRole::Data)
    {
        Some(file) => file,
        None => {
            eprintln!("import record has no data file");
            return ExitCode::FAILURE;
        }
    };
    let bytes = match std::fs::read(Path::new(root).join(&file.path)) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read `{}`: {error}", file.path);
            return ExitCode::FAILURE;
        }
    };
    let source = sim_data::Source {
        id: record.dataset_id.clone(),
        title: format!("Imported dataset {}", record.dataset_id),
        version: record.upstream_version.clone(),
        licence: record.licence.clone(),
        accessed: record.accessed.clone(),
        origin: sim_data::Origin::Imported,
        reference: record
            .references
            .iter()
            .map(|reference| reference.citation.as_str())
            .collect::<Vec<_>>()
            .join(" | "),
        attribution: record.attribution.clone(),
        upstream_version: Some(record.upstream_version.clone()),
        dataset_id: Some(record.dataset_id.clone()),
        url: Some(record.upstream_location.clone()),
        notes: Some(format!("Import record: {record_path}")),
    };
    let catalog_id = format!("catalog-{}", record.dataset_id);
    match sim_data::build_chnosz_catalog(&bytes, source, &file.path, &file.sha256, &catalog_id) {
        Ok(catalog) => {
            eprintln!(
                "catalog {}: {} species, {} exclusions",
                catalog.catalog.id,
                catalog.conversion_report.converted_species,
                catalog.conversion_report.excluded_records
            );
            write_json_file(&catalog, output)
        }
        Err(error) => {
            eprintln!("CHNOSZ catalog build failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn build_model_command(catalog_path: &str, args: &[&str]) -> ExitCode {
    let catalog_text = match std::fs::read_to_string(catalog_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{catalog_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let catalog: sim_data::ThermoCatalog = match serde_json::from_str(&catalog_text) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("catalog parse error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut elements: Vec<String> = Vec::new();
    let mut output: Option<String> = None;
    let mut options = sim_data::ModelBuildOptions::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--elements" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--elements requires a comma-separated list");
                    return ExitCode::from(2);
                }
                elements = args[index]
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .collect();
            }
            "--output" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--output requires a path");
                    return ExitCode::from(2);
                }
                output = Some(args[index].to_owned());
            }
            "--activity" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("--activity requires `davies` or `pitzer`");
                    return ExitCode::from(2);
                }
                options.activity_model_override = Some(args[index].to_owned());
            }
            "--frozen-redox" => {
                options.redox_policy = sim_data::RedoxPolicy::FrozenRedox;
            }
            other => {
                eprintln!("unknown model build option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let Some(output) = output else {
        eprintln!("model build requires --output <pack.json>");
        return ExitCode::from(2);
    };
    match sim_data::build_model_from_catalog(&catalog, &elements, &options) {
        Ok(built) => {
            eprintln!(
                "built {} model: {} species, {} reactions, {} phases, {} gases, {} omitted records",
                built.mode,
                built.pack.species.len(),
                built.pack.reactions.len(),
                built
                    .pack
                    .equilibrium
                    .as_ref()
                    .map_or(0, |eq| eq.phases.len()),
                built
                    .pack
                    .equilibrium
                    .as_ref()
                    .map_or(0, |eq| eq.gases.len()),
                built.omitted.len()
            );
            write_json_file(&built.pack, &output)
        }
        Err(error) => {
            eprintln!("model build failed: {error}");
            ExitCode::FAILURE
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

fn balance_command(args: &[&str]) -> ExitCode {
    match run_balance(args) {
        Ok(output) => {
            println!("balanced reaction: {}", output.equation);
            println!(
                "coefficients: {}",
                output
                    .terms
                    .iter()
                    .map(|(species, coefficient)| format!("{species}={coefficient}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn curate_cod_command(record_path: &str, root: &str, output_path: &str) -> ExitCode {
    match curate_cod_catalog(record_path, root, output_path) {
        Ok(count) => {
            println!("curated {count} COD crystal entries -> {output_path}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn crystal_command(catalog_path: &str, args: &[&str]) -> ExitCode {
    let catalog = match load_cod_catalog(catalog_path) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut pack_path: Option<&str> = None;
    let mut json = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--pack" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--pack requires a path");
                    return ExitCode::from(2);
                };
                pack_path = Some(value);
            }
            "--json" => json = true,
            other => {
                eprintln!("unknown crystal option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    if json {
        match serde_json::to_string_pretty(&cod_report_json(&catalog, pack_path)) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("cannot serialize crystal report: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        print!("{}", format_cod_report(&catalog, pack_path));
    }
    ExitCode::SUCCESS
}

fn jpl_command(catalog_path: &str, args: &[&str]) -> ExitCode {
    let catalog = match load_jpl_catalog(catalog_path) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut reaction: Option<&str> = None;
    let mut temperature: Option<f64> = None;
    let mut json = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--reaction" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--reaction requires text");
                    return ExitCode::from(2);
                };
                reaction = Some(value);
            }
            "--temperature" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--temperature requires a value in K");
                    return ExitCode::from(2);
                };
                match value.parse::<f64>() {
                    Ok(parsed) if parsed.is_finite() && parsed > 0.0 => temperature = Some(parsed),
                    _ => {
                        eprintln!("invalid temperature `{value}`");
                        return ExitCode::from(2);
                    }
                }
            }
            "--json" => json = true,
            other => {
                eprintln!("unknown jpl option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    if json {
        match jpl_report_json(&catalog, reaction, temperature) {
            Ok(value) => match serde_json::to_string_pretty(&value) {
                Ok(text) => println!("{text}"),
                Err(error) => {
                    eprintln!("cannot serialize JPL report: {error}");
                    return ExitCode::FAILURE;
                }
            },
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match format_jpl_report(&catalog, reaction, temperature) {
            Ok(text) => print!("{text}"),
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn ord_command(catalog_path: &str, args: &[&str]) -> ExitCode {
    let catalog = match load_ord_catalog(catalog_path) {
        Ok(catalog) => catalog,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let mut query: Option<&str> = None;
    let mut json = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index] {
            "--query" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--query requires text");
                    return ExitCode::from(2);
                };
                query = Some(value);
            }
            "--json" => json = true,
            other => {
                eprintln!("unknown ord option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    if json {
        match serde_json::to_string_pretty(&ord_report_json(&catalog, query)) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("cannot serialize ORD report: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        print!("{}", format_ord_report(&catalog, query));
    }
    ExitCode::SUCCESS
}

fn inspect_network_file(path: &str, json: bool) -> ExitCode {
    let input = match std::fs::read_to_string(path) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("cannot read `{path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let pack = if path.ends_with(".json") {
        match sim_data::load_json(&input) {
            Ok(pack) => pack,
            Err(error) => {
                eprintln!("validation failed: {path}\n{error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        match sim_data::load_toml(&input) {
            Ok(pack) => pack,
            Err(error) => {
                eprintln!("validation failed: {path}\n{error}");
                return ExitCode::FAILURE;
            }
        }
    };
    let resolved = match sim_data::reaction_network_from_pack(&pack) {
        Ok(resolved) => resolved,
        Err(error) => {
            eprintln!("network validation failed: {path}\n{error}");
            return ExitCode::FAILURE;
        }
    };
    if json {
        match serde_json::to_string_pretty(&network_report_json(&pack, &resolved)) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("cannot serialize network report: {error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        print!("{}", format_network_report(path, &pack, &resolved));
    }
    ExitCode::SUCCESS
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

fn run_decay_audit_file(database_path: &str) -> ExitCode {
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
    let dataset = match sim_data::IaeaGroundStateDataset::from_pack(&pack) {
        Ok(dataset) => dataset,
        Err(error) => {
            eprintln!("IAEA dataset error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let report = match sim_data::run_iaea_decay_audit(&dataset, 1.0e6) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("IAEA decay audit failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    print!("{}", format_iaea_decay_audit_report(&pack, &report));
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

fn run_titration_file(scenario_path: &str, database_path: &str) -> ExitCode {
    let scenario_text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_analytical_scenario_json(&scenario_text)
    } else {
        parse_analytical_scenario_toml(&scenario_text)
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
    let report = match run_titration_scenario(&scenario, &pack) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("titration scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    print!(
        "{}",
        format_titration_report(&pack, scenario_path, &scenario, &report)
    );
    ExitCode::SUCCESS
}

fn run_gravimetry_file(scenario_path: &str, database_path: &str) -> ExitCode {
    let scenario_text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_gravimetry_scenario_json(&scenario_text)
    } else {
        parse_gravimetry_scenario_toml(&scenario_text)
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
    let report = match run_gravimetry_scenario(&scenario, &pack) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("gravimetry scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    print!(
        "{}",
        format_gravimetry_report(&pack, scenario_path, &scenario, &report)
    );
    ExitCode::SUCCESS
}

fn run_hplc_isocratic_file(scenario_path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_hplc_scenario_json(&text)
    } else {
        parse_hplc_scenario_toml(&text)
    };
    let scenario = match scenario {
        Ok(scenario) => scenario,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let report = match run_hplc_isocratic_scenario(&scenario) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("HPLC isocratic scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    match format_hplc_json(&report) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run_hplc_gradient_file(scenario_path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(scenario_path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("cannot read `{scenario_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    let scenario = if scenario_path.ends_with(".json") {
        parse_hplc_gradient_scenario_json(&text)
    } else {
        parse_hplc_gradient_scenario_toml(&text)
    };
    let scenario = match scenario {
        Ok(scenario) => scenario,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let report = match run_hplc_gradient_scenario(&scenario) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("HPLC gradient scenario failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    match format_hplc_gradient_json(&report) {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run_isotopes_file(csv_path: &str, args: &[&str]) -> ExitCode {
    let mut formula: Option<String> = None;
    let mut charge = 0_i32;
    let mut resolution: Option<f64> = None;
    let mut index = 0_usize;
    while index < args.len() {
        match args[index] {
            "--formula" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--formula requires a value");
                    return ExitCode::from(2);
                };
                formula = Some((*value).to_owned());
            }
            "--charge" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--charge requires an integer");
                    return ExitCode::from(2);
                };
                match value.parse::<i32>() {
                    Ok(parsed) => charge = parsed,
                    Err(_) => {
                        eprintln!("invalid charge `{value}`");
                        return ExitCode::from(2);
                    }
                }
            }
            "--resolution" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("--resolution requires a positive number");
                    return ExitCode::from(2);
                };
                match value.parse::<f64>() {
                    Ok(parsed) if parsed.is_finite() && parsed > 0.0 => resolution = Some(parsed),
                    _ => {
                        eprintln!("invalid resolution `{value}`");
                        return ExitCode::from(2);
                    }
                }
            }
            other => {
                eprintln!("unknown isotopes option `{other}`");
                return ExitCode::from(2);
            }
        }
        index += 1;
    }
    let Some(formula) = formula else {
        eprintln!("--formula is required");
        return ExitCode::from(2);
    };
    let bytes = match std::fs::read(csv_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read `{csv_path}`: {error}");
            return ExitCode::FAILURE;
        }
    };
    match format_isotope_report(&bytes, &formula, charge, resolution) {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("isotope report failed: {error}");
            ExitCode::FAILURE
        }
    }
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

fn read_pack_json(path: &str) -> Result<sim_data::DataPack, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("cannot read `{path}`: {error}"))?;
    sim_data::load_json(&text).map_err(|error| format!("pack error in `{path}`: {error}"))
}

fn curate_m6_lab(
    m3_path: &str,
    agcl_path: &str,
    co2_path: &str,
    redox_path: &str,
    phreeqc_path: &str,
    output: &str,
) -> ExitCode {
    let packs = [
        read_pack_json(m3_path),
        read_pack_json(agcl_path),
        read_pack_json(co2_path),
        read_pack_json(redox_path),
        read_pack_json(phreeqc_path),
    ];
    let [m3, agcl, co2, redox, phreeqc] = match packs {
        [Ok(m3), Ok(agcl), Ok(co2), Ok(redox), Ok(phreeqc)] => [m3, agcl, co2, redox, phreeqc],
        _ => {
            for result in packs {
                if let Err(error) = result {
                    eprintln!("{error}");
                }
            }
            return ExitCode::FAILURE;
        }
    };
    let pack = match sim_data::curate_m6_lab_pack(&m3, &agcl, &co2, &redox, &phreeqc) {
        Ok(pack) => pack,
        Err(error) => {
            eprintln!("m6-lab curation failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    write_pack_output(&pack, output)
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
