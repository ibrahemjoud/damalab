//! Tests against the approved CHNOSZ v2.3.0 organic_aq.csv file.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use sim_data::parse_chnosz_organic_aq;

fn repo_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

#[test]
fn real_chnosz_csv_parses_expected_species_and_values() {
    let bytes = fs::read(repo_path(
        "data/imported/chnosz-v2.3.0-obigt-organic-aq/organic_aq.csv",
    ))
    .unwrap();
    let records = parse_chnosz_organic_aq(&bytes).unwrap();
    assert_eq!(records.len(), 640);

    let acetic_acid = records
        .iter()
        .find(|record| record.name == "acetic acid")
        .unwrap();
    assert_eq!(acetic_acid.source_line, 63);
    assert_eq!(acetic_acid.formula, "C2H4O2");
    assert_eq!(acetic_acid.state, "aq");
    assert_eq!(acetic_acid.primary_reference, "Sho95");
    assert_eq!(acetic_acid.energy_unit, "cal");
    assert_eq!(acetic_acid.numeric("G"), Some(-94760.0));
    assert_eq!(acetic_acid.numeric("z.T"), Some(0.0));

    let acetate = records
        .iter()
        .find(|record| record.name == "acetate")
        .unwrap();
    assert_eq!(acetate.source_line, 88);
    assert_eq!(acetate.formula, "C2H3O2-");
    assert_eq!(acetate.primary_reference, "Sho95");
    assert_eq!(acetate.numeric("G"), Some(-88270.0));
    assert_eq!(acetate.numeric("z.T"), Some(-1.0));
}
