//! CLI tests for explicit-input reaction balancing.

#![allow(clippy::unwrap_used)]

use std::process::Command;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_damalab-cli"))
}

#[test]
fn balance_combustion_with_explicit_species() {
    let output = cli()
        .args([
            "balance",
            "--species",
            "H2=H2:0",
            "--species",
            "O2=O2:0",
            "--species",
            "H2O=H2O:0",
            "--reactants",
            "H2,O2",
            "--products",
            "H2O",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("balanced reaction: 2 H2 + O2 = 2 H2O"),
        "{stdout}"
    );
    assert!(stdout.contains("H2=-2, O2=-1, H2O=2"), "{stdout}");
}

#[test]
fn balance_ionic_reaction_and_electron_reaction() {
    let output = cli()
        .args([
            "balance",
            "--species",
            "H+=H:1",
            "--species",
            "OH-=OH:-1",
            "--species",
            "H2O=H2O:0",
            "--reactants",
            "H+,OH-",
            "--products",
            "H2O",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("balanced reaction: H+ + OH- = H2O"),
        "{stdout}"
    );

    let output = cli()
        .args([
            "balance",
            "--species",
            "Fe3+=Fe:3",
            "--species",
            "Fe2+=Fe:2",
            "--species",
            "e-=e:-1",
            "--reactants",
            "Fe3+,e-",
            "--products",
            "Fe2+",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("balanced reaction: Fe3+ + e- = Fe2+"),
        "{stdout}"
    );
}

#[test]
fn balance_refuses_ambiguous_redox_system() {
    // Fe -> Fe2+ + Fe3+ + e- has two free degrees of freedom; the command must
    // refuse it rather than choosing arbitrary redox coefficients.
    let output = cli()
        .args([
            "balance",
            "--species",
            "Fe=Fe:0",
            "--species",
            "Fe2+=Fe:2",
            "--species",
            "Fe3+=Fe:3",
            "--species",
            "e-=e:-1",
            "--reactants",
            "Fe",
            "--products",
            "Fe2+,Fe3+,e-",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("ambiguous balance refused"), "{stderr}");
    assert!(stderr.contains("underdetermined"), "{stderr}");
}

#[test]
fn balance_reports_syntax_unknown_and_missing_species_errors() {
    for args in [
        vec!["balance", "--reactants", "H2", "--products", "H2O"],
        vec![
            "balance",
            "--species",
            "H2H2:0",
            "--reactants",
            "H2",
            "--products",
            "H2",
        ],
        vec![
            "balance",
            "--species",
            "H2=H2:0",
            "--reactants",
            "H2",
            "--products",
            "missing",
        ],
    ] {
        let output = cli().args(args).output().unwrap();
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(!stderr.is_empty());
    }
}
