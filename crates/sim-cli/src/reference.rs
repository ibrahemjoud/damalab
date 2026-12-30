//! CLI helpers for COD crystal-structure, JPL atmospheric-kinetics and ORD
//! reaction-reference catalogs.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use sim_data::{
    CodCrystalEntry, CodCrystalStructureCatalog, JplKineticCatalog, JplReactionEntry,
    OrdReactionCatalog, OrdReactionEntry, build_cod_catalog, load_import_record_toml,
    parse_cod_cif, reaction_network_from_pack, sha256_hex, validate_import_record, validate_pack,
};

use crate::verify_import_files;

/// Load and validate a generated COD crystal-structure catalog.
pub fn load_cod_catalog(path: &str) -> Result<CodCrystalStructureCatalog, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read COD catalog `{path}`: {error}"))?;
    let catalog: CodCrystalStructureCatalog = serde_json::from_str(&text)
        .map_err(|error| format!("COD catalog parse error in `{path}`: {error}"))?;
    catalog
        .validate()
        .map_err(|error| format!("COD catalog `{path}` is invalid: {error}"))?;
    Ok(catalog)
}

/// Build a generated COD catalog from an owner-approved import record and the
/// raw CIF files listed under `root`.
pub fn curate_cod_catalog(
    record_path: &str,
    root: &str,
    output_path: &str,
) -> Result<usize, String> {
    let record_text = std::fs::read_to_string(record_path)
        .map_err(|error| format!("cannot read import record `{record_path}`: {error}"))?;
    let record = load_import_record_toml(&record_text)
        .map_err(|error| format!("invalid import record `{record_path}`: {error}"))?;
    let validation = validate_import_record(&record);
    if !validation.is_ok() {
        return Err(format!("import record validation failed:\n{validation}"));
    }
    if !record.check.owner_approved {
        return Err("COD import record is not owner-approved".to_owned());
    }
    let verification = verify_import_files(&record, Path::new(root));
    if !verification.is_ok() {
        return Err(format!("COD import verification failed:\n{verification}"));
    }
    let mut data_files: Vec<String> = record
        .files
        .iter()
        .filter(|file| file.role == sim_data::FileRole::Data && file.path.ends_with(".cif"))
        .map(|file| file.path.clone())
        .collect();
    data_files.sort();
    if data_files.is_empty() {
        return Err("COD import record lists no .cif data files".to_owned());
    }
    let mut entries = Vec::with_capacity(data_files.len());
    for file_name in &data_files {
        let bytes = std::fs::read(Path::new(root).join(file_name))
            .map_err(|error| format!("cannot read `{file_name}`: {error}"))?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|error| format!("`{file_name}` is not UTF-8: {error}"))?;
        let entry = parse_cod_cif(file_name, &sha256_hex(&bytes), text)
            .map_err(|error| format!("{file_name}: {error}"))?;
        entries.push(entry);
    }
    let source = format!(
        "Crystallography Open Database (COD) entries extracted from unmodified CIF files; {}",
        record.attribution
    );
    let catalog = build_cod_catalog(&record.dataset_id, &record.licence, &source, entries)?;
    let output = serde_json::to_string_pretty(&catalog)
        .map_err(|error| format!("cannot serialize COD catalog: {error}"))?;
    if let Some(parent) = Path::new(output_path).parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    std::fs::write(output_path, format!("{output}\n"))
        .map_err(|error| format!("cannot write `{output_path}`: {error}"))?;
    Ok(catalog.entries.len())
}

/// Load and validate a generated JPL kinetics catalog.
pub fn load_jpl_catalog(path: &str) -> Result<JplKineticCatalog, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read JPL catalog `{path}`: {error}"))?;
    let catalog: JplKineticCatalog = serde_json::from_str(&text)
        .map_err(|error| format!("JPL catalog parse error in `{path}`: {error}"))?;
    catalog
        .validate()
        .map_err(|error| format!("JPL catalog `{path}` is invalid: {error}"))?;
    Ok(catalog)
}

/// Load and validate a generated ORD reaction catalog.
pub fn load_ord_catalog(path: &str) -> Result<OrdReactionCatalog, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read ORD catalog `{path}`: {error}"))?;
    let catalog: OrdReactionCatalog = serde_json::from_str(&text)
        .map_err(|error| format!("ORD catalog parse error in `{path}`: {error}"))?;
    catalog
        .validate()
        .map_err(|error| format!("ORD catalog `{path}` is invalid: {error}"))?;
    Ok(catalog)
}

fn cod_match_line(entry: &CodCrystalEntry) -> String {
    let cell = &entry.cell;
    let cell_text = |value: &Option<sim_data::CodValue>| {
        value
            .as_ref()
            .map(|value| value.raw.clone())
            .unwrap_or_else(|| "?".to_owned())
    };
    format!(
        "COD {} | {} | mineral={} | space_group={} | a={} b={} c={} alpha={} beta={} gamma={} V={} | {}",
        entry.cod_id,
        entry.chemical_formula_sum.as_deref().unwrap_or("?"),
        entry.mineral_name.as_deref().unwrap_or("-"),
        entry.space_group.as_deref().unwrap_or("?"),
        cell_text(&cell.a),
        cell_text(&cell.b),
        cell_text(&cell.c),
        cell_text(&cell.alpha),
        cell_text(&cell.beta),
        cell_text(&cell.gamma),
        cell_text(&cell.volume),
        entry.authors.join("; ")
    )
}

/// Format a COD crystal-structure report, optionally matched against solid
/// phases in a DamaLab data pack.
pub fn format_cod_report(catalog: &CodCrystalStructureCatalog, pack_path: Option<&str>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab COD crystal-structure catalog");
    let _ = writeln!(
        out,
        "dataset: {} | licence: {} | entries: {}",
        catalog.dataset_id,
        catalog.licence,
        catalog.entries.len()
    );
    let _ = writeln!(out, "source: {}", catalog.source);
    let _ = writeln!(out, "entries:");
    for entry in &catalog.entries {
        let _ = writeln!(out, "  {}", cod_match_line(entry));
    }
    if let Some(pack_path) = pack_path {
        let _ = writeln!(out, "pack solid-phase matches ({pack_path}):");
        // The caller already loaded/validated the pack and passed its resolved
        // network-derived information through `pack_json` when available; here
        // we recompute from the pack path for the text report.
        let text = match std::fs::read_to_string(pack_path) {
            Ok(text) => text,
            Err(error) => {
                let _ = writeln!(out, "  cannot read pack: {error}");
                return out;
            }
        };
        let pack = if pack_path.ends_with(".json") {
            sim_data::load_json(&text)
        } else {
            sim_data::load_toml(&text)
        };
        let Ok(pack) = pack else {
            let _ = writeln!(out, "  pack failed validation");
            return out;
        };
        let resolved = match reaction_network_from_pack(&pack) {
            Ok(resolved) => resolved,
            Err(error) => {
                let _ = writeln!(out, "  network unavailable: {error}");
                return out;
            }
        };
        for species in &resolved.network.species {
            if species.phase != sim_core::species::SpeciesPhase::Solid {
                continue;
            }
            let matches = catalog.matches_composition(&species.composition);
            if matches.is_empty() {
                let _ = writeln!(
                    out,
                    "  {} ({}) -> no COD formula match",
                    species.id,
                    species.formula.as_deref().unwrap_or("?")
                );
            } else {
                for entry in matches {
                    let _ = writeln!(
                        out,
                        "  {} ({}) -> COD {} ({})",
                        species.id,
                        species.formula.as_deref().unwrap_or("?"),
                        entry.cod_id,
                        entry.mineral_name.as_deref().unwrap_or("?")
                    );
                }
            }
        }
    }
    out
}

/// Build JSON for the COD report including matched pack solids.
pub fn cod_report_json(
    catalog: &CodCrystalStructureCatalog,
    pack_path: Option<&str>,
) -> serde_json::Value {
    let mut report = serde_json::to_value(catalog).unwrap_or(serde_json::Value::Null);
    if let Some(pack_path) = pack_path {
        let mut matches = Vec::new();
        if let Ok(text) = std::fs::read_to_string(pack_path) {
            let pack = if pack_path.ends_with(".json") {
                sim_data::load_json(&text)
            } else {
                sim_data::load_toml(&text)
            };
            if let Ok(pack) = pack
                && let Ok(resolved) = reaction_network_from_pack(&pack)
            {
                for species in &resolved.network.species {
                    if species.phase != sim_core::species::SpeciesPhase::Solid {
                        continue;
                    }
                    for entry in catalog.matches_composition(&species.composition) {
                        matches.push(serde_json::json!({
                            "phase_id": species.id,
                            "phase_formula": species.formula,
                            "cod_id": entry.cod_id,
                            "mineral_name": entry.mineral_name,
                            "space_group": entry.space_group,
                        }));
                    }
                }
            }
        }
        if let Some(object) = report.as_object_mut() {
            object.insert(
                "pack_solid_matches".to_owned(),
                serde_json::Value::Array(matches),
            );
        }
    }
    report
}

fn jpl_entry_line(entry: &JplReactionEntry, catalog: &JplKineticCatalog) -> String {
    format!(
        "{} | {} | T_exp={}–{} K | A={} {} | E/R={} {} | k(298)={} {} | f(298)={} | g={} | note {} | PDF p.{}",
        entry.id,
        entry.reaction,
        entry.temperature_min_k,
        entry.temperature_max_k,
        entry.a_factor.raw,
        catalog.units.rate_constant,
        entry.e_over_r_k,
        catalog.units.e_over_r,
        entry.k_298.raw,
        catalog.units.rate_constant,
        entry.f_298,
        entry.g_k,
        entry.note,
        entry.source_page_pdf
    )
}

/// Format a JPL kinetics catalog report, optionally evaluating entries at a
/// requested temperature.
pub fn format_jpl_report(
    catalog: &JplKineticCatalog,
    query: Option<&str>,
    temperature_k: Option<f64>,
) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab NASA/JPL atmospheric kinetics catalog");
    let _ = writeln!(
        out,
        "dataset: {} | licence: {} | evaluation {} | report: {}",
        catalog.dataset_id, catalog.licence, catalog.evaluation_number, catalog.publication
    );
    let _ = writeln!(out, "citation: {}", catalog.citation);
    if let Some(note) = &catalog.licence_note {
        let _ = writeln!(out, "licence/notice: {note}");
    }
    let _ = writeln!(
        out,
        "table: {} | entries: {}",
        catalog.table,
        catalog.entries.len()
    );
    let _ = writeln!(
        out,
        "units: k={} | E/R={} | T={} | f={} | g={}",
        catalog.units.rate_constant,
        catalog.units.e_over_r,
        catalog.units.temperature,
        catalog.units.uncertainty_factor,
        catalog.units.g
    );
    let mut matched = 0usize;
    for entry in &catalog.entries {
        if let Some(query) = query {
            let needle = query.to_ascii_lowercase();
            if !entry.id.to_ascii_lowercase().contains(&needle)
                && !entry.reaction.to_ascii_lowercase().contains(&needle)
                && !entry.note.to_ascii_lowercase().contains(&needle)
            {
                continue;
            }
        }
        matched += 1;
        let _ = writeln!(out, "  {}", jpl_entry_line(entry, catalog));
        if let Some(temperature) = temperature_k {
            let evaluation = entry
                .evaluate(temperature)
                .map_err(|error| error.to_string())?;
            let _ = writeln!(
                out,
                "    evaluated at T={} K: k={} cm3 molecule-1 s-1 = {} m3 mol-1 s-1 | f(T)={} | within_experimental_range={}",
                evaluation.temperature_k,
                evaluation.k_cm3_per_molecule_s,
                evaluation.k_m3_per_mol_s,
                evaluation.uncertainty_factor,
                evaluation.within_experimental_range
            );
        }
    }
    let _ = writeln!(out, "matched entries: {matched}");
    let _ = writeln!(
        out,
        "note: Arrhenius evaluation uses k(T)=A*exp(-(E/R)/T); f(T)=f(298)*exp(g*|1/T-1/298.15|) per the publication. The printed temperature range is the experimental data range, not an automatic extended validity claim; consult the publication note for each reaction. SI conversion assumes an elementary bimolecular rate law (1e-6*N_A)."
    );
    Ok(out)
}

/// Build JSON for JPL report including optional evaluations.
pub fn jpl_report_json(
    catalog: &JplKineticCatalog,
    query: Option<&str>,
    temperature_k: Option<f64>,
) -> Result<serde_json::Value, String> {
    let mut entries = Vec::new();
    for entry in &catalog.entries {
        if let Some(query) = query {
            let needle = query.to_ascii_lowercase();
            if !entry.id.to_ascii_lowercase().contains(&needle)
                && !entry.reaction.to_ascii_lowercase().contains(&needle)
                && !entry.note.to_ascii_lowercase().contains(&needle)
            {
                continue;
            }
        }
        let mut value = serde_json::to_value(entry).map_err(|error| error.to_string())?;
        if let Some(temperature) = temperature_k {
            let evaluation = entry
                .evaluate(temperature)
                .map_err(|error| error.to_string())?;
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "evaluation".to_owned(),
                    serde_json::json!({
                        "temperature_k": evaluation.temperature_k,
                        "k_cm3_per_molecule_s": evaluation.k_cm3_per_molecule_s,
                        "k_m3_per_mol_s": evaluation.k_m3_per_mol_s,
                        "uncertainty_factor": evaluation.uncertainty_factor,
                        "within_experimental_range": evaluation.within_experimental_range,
                    }),
                );
            }
        }
        entries.push(value);
    }
    Ok(serde_json::json!({
        "dataset_id": catalog.dataset_id,
        "licence": catalog.licence,
        "citation": catalog.citation,
        "licence_note": catalog.licence_note,
        "evaluation_number": catalog.evaluation_number,
        "publication": catalog.publication,
        "table": catalog.table,
        "entries": entries,
    }))
}

fn ord_entry_line(entry: &OrdReactionEntry) -> String {
    let mut reactants = Vec::new();
    let mut products = Vec::new();
    for input in &entry.inputs {
        if input.role == "REACTANT" {
            let structure = input
                .smiles
                .as_deref()
                .or(input.name.as_deref())
                .unwrap_or("?");
            reactants.push(format!(
                "{structure} [{}; {} {}]",
                input.role,
                input
                    .amount_value
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "?".to_owned()),
                input.amount_unit.as_deref().unwrap_or("")
            ));
        }
    }
    for product in &entry.products {
        let structure = product
            .smiles
            .as_deref()
            .or(product.name.as_deref())
            .unwrap_or("?");
        let yield_text = product
            .yield_percent
            .map(|value| format!(" yield={value:.2}%"))
            .unwrap_or_default();
        products.push(format!("{structure}{yield_text}"));
    }
    let conditions = match &entry.temperature {
        Some(value) => format!("{} {}", value.value, value.unit),
        None => "temperature not reported".to_owned(),
    };
    format!(
        "{} | DOI={} | reactants: {} | products: {} | T={}",
        entry.reaction_id,
        entry.provenance_doi.as_deref().unwrap_or("-"),
        reactants.join(" + "),
        products.join(" + "),
        conditions
    )
}

/// Format an ORD reaction-reference report.
pub fn format_ord_report(catalog: &OrdReactionCatalog, query: Option<&str>) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab Open Reaction Database reference catalog");
    let _ = writeln!(
        out,
        "dataset: {} | name: {} | licence: {} | source commit {}",
        catalog.dataset_id, catalog.name, catalog.licence, catalog.source_commit
    );
    let _ = writeln!(out, "description: {}", catalog.description);
    let _ = writeln!(out, "citation: {}", catalog.citation);
    let _ = writeln!(
        out,
        "source: {}/blob/{}/{} | raw sha256: {}",
        catalog.source_repository, catalog.source_commit, catalog.source_path, catalog.raw_sha256
    );
    let _ = writeln!(out, "entries: {}", catalog.entries.len());
    let matched = match query {
        Some(query) => catalog.search(query),
        None => catalog.entries.iter().collect(),
    };
    for entry in &matched {
        let _ = writeln!(out, "  {}", ord_entry_line(entry));
    }
    let _ = writeln!(out, "matched entries: {}", matched.len());
    let _ = writeln!(
        out,
        "note: ORD rows are literature-reported reaction records for reference/prediction-hypothesis use only; they are not validated thermodynamic or kinetic parameters and are not used as solver rate constants or equilibrium constants."
    );
    out
}

/// Build JSON for an ORD report.
pub fn ord_report_json(catalog: &OrdReactionCatalog, query: Option<&str>) -> serde_json::Value {
    let entries: Vec<&OrdReactionEntry> = match query {
        Some(query) => catalog.search(query),
        None => catalog.entries.iter().collect(),
    };
    serde_json::json!({
        "dataset_id": catalog.dataset_id,
        "name": catalog.name,
        "description": catalog.description,
        "licence": catalog.licence,
        "citation": catalog.citation,
        "source_repository": catalog.source_repository,
        "source_commit": catalog.source_commit,
        "source_path": catalog.source_path,
        "raw_sha256": catalog.raw_sha256,
        "total_entries": catalog.entries.len(),
        "matched_entries": entries.len(),
        "entries": entries,
        "note": "Literature-reported reaction records for reference/prediction-hypothesis use only; not validated thermodynamic/kinetic parameters.",
    })
}

/// Convenience helper for computing a checked COD formula-match map.
pub fn cod_formula_matches(
    catalog: &CodCrystalStructureCatalog,
    pack: &sim_data::DataPack,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let resolved = reaction_network_from_pack(pack)?;
    let mut result = BTreeMap::new();
    for species in &resolved.network.species {
        if species.phase != sim_core::species::SpeciesPhase::Solid {
            continue;
        }
        let ids = catalog
            .matches_composition(&species.composition)
            .into_iter()
            .map(|entry| entry.cod_id.clone())
            .collect::<Vec<_>>();
        if !ids.is_empty() {
            result.insert(species.id.clone(), ids);
        }
    }
    Ok(result)
}

/// Validate a pack path helper for reference commands.
pub fn load_pack_for_matching(path: &str) -> Result<sim_data::DataPack, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("cannot read pack `{path}`: {error}"))?;
    let pack = if path.ends_with(".json") {
        sim_data::load_json(&text)
    } else {
        sim_data::load_toml(&text)
    };
    let pack = pack.map_err(|error| format!("pack `{path}` is invalid: {error}"))?;
    if !validate_pack(&pack).is_ok() {
        return Err(format!("pack `{path}` failed validation"));
    }
    Ok(pack)
}
