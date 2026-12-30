//! CLI tests for imported COD, JPL and ORD reference catalogs.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Command;

fn repo(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path)
}

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
}

#[test]
fn new_import_records_verify() {
    for dataset in [
        "cod-crystal-structures-2026-12-30",
        "open-reaction-database-2026-12-30",
        "nasa-jpl-evaluation-19-2020",
    ] {
        let root = repo(&format!("data/imported/{dataset}"));
        let output = cli()
            .arg("verify-import")
            .arg(root.join("import-record.toml"))
            .arg("--root")
            .arg(&root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{dataset}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn crystal_command_lists_structures_and_matches_m6_solids() {
    let output = cli()
        .args([
            "crystal",
            &repo("data/generated/cod-crystal-structures-2026-12-30/catalog.json")
                .to_string_lossy(),
            "--pack",
            &repo("data/generated/damalab-m6-lab-aqueous-davies-25c/pack.json").to_string_lossy(),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("COD 9007689"), "{stdout}");
    assert!(stdout.contains("COD 9009005"), "{stdout}");
    assert!(stdout.contains("COD 9008597"), "{stdout}");
    assert!(
        stdout.contains("calcite (CaCO3) -> COD 9007689"),
        "{stdout}"
    );
    assert!(
        stdout.contains("fluorite (CaF2) -> COD 9009005"),
        "{stdout}"
    );
    assert!(
        stdout.contains("cerargyrite (AgCl) -> COD 9008597"),
        "{stdout}"
    );
}

#[test]
fn jpl_command_evaluates_sourced_rates_and_reports_coverage() {
    let output = cli()
        .args([
            "jpl",
            &repo("data/generated/nasa-jpl-evaluation-19-2020/catalog.json").to_string_lossy(),
            "--reaction",
            "OH + O3",
            "--temperature",
            "298.15",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("JPL19-1B-B6"), "{stdout}");
    assert!(stdout.contains("OH + O3 → HO2 + O2"), "{stdout}");
    assert!(stdout.contains("matched entries: 1"), "{stdout}");
    assert!(stdout.contains("evaluated at T=298.15 K"), "{stdout}");
    assert!(
        stdout.contains("within_experimental_range=true"),
        "{stdout}"
    );
    assert!(stdout.contains("licence/notice:"), "{stdout}");
}

#[test]
fn ord_command_lists_reaction_records_with_limit_notice() {
    let output = cli()
        .args([
            "ord",
            &repo("data/generated/open-reaction-database-2026-12-30/catalog.json")
                .to_string_lossy(),
            "--query",
            "ord-ff7a068e31cf4af1a1410cca4024bc84",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("ord-ff7a068e31cf4af1a1410cca4024bc84"),
        "{stdout}"
    );
    assert!(stdout.contains("yield=30.00%"), "{stdout}");
    assert!(stdout.contains("T=80 CELSIUS"), "{stdout}");
    assert!(
        stdout.contains("not validated thermodynamic or kinetic"),
        "{stdout}"
    );
    assert!(stdout.contains("CC-BY-SA-4.0"), "{stdout}");
}

#[test]
fn curate_cod_reproduces_generated_catalog() {
    let root = repo("data/imported/cod-crystal-structures-2026-12-30");
    let temp = std::env::temp_dir().join(format!(
        "damalab-cod-curate-{}-{}.json",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let output = cli()
        .arg("curate")
        .arg("cod")
        .arg(root.join("import-record.toml"))
        .arg(&root)
        .arg(&temp)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let produced = std::fs::read_to_string(&temp).unwrap();
    let committed = std::fs::read_to_string(repo(
        "data/generated/cod-crystal-structures-2026-12-30/catalog.json",
    ))
    .unwrap();
    assert_eq!(produced, committed);
    let _ = std::fs::remove_file(temp);
}
