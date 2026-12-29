//! Real IAEA ground-state decay-adapter checks: warnings, estimated
//! half-life labels, isomer caveat and Q-based decay heat.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use sim_core::decay::NuclideId;
use sim_data::{AccuracyLabel, DataPack, IaeaGroundStateDataset, load_json};

fn iaea_pack() -> DataPack {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/iaea-livechart-ground-states-2023-10-18/pack.json");
    load_json(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn isomer_warning_branch_sum_warning_and_estimated_operators() {
    let pack = iaea_pack();
    let dataset = IaeaGroundStateDataset::from_pack(&pack).unwrap();

    for (name, isomer, signature) in [
        ("Cs-137", "Ba-137m", "Cs-137 -> Ba-137"),
        ("U-238", "Pa-234m", "Th-234 -> Pa-234"),
    ] {
        let nuclide = dataset.find_by_name(name).unwrap();
        let (_network, warnings) = dataset.build_decay_network(&[(nuclide.id, 1.0e6)]).unwrap();
        assert!(
            warnings.iter().any(|warning| {
                warning.contains("Isomer warning")
                    && warning.contains(name)
                    && warning.contains(isomer)
                    && warning.contains(signature)
            }),
            "{name}: {warnings:?}"
        );
    }
    let cobalt = dataset.find_by_name("Co-60").unwrap();
    let (_network, cobalt_warnings) = dataset.build_decay_network(&[(cobalt.id, 1.0e6)]).unwrap();
    assert!(
        cobalt_warnings
            .iter()
            .any(|warning| warning.contains("Isomer/excited-state caveat"))
    );
    assert!(
        !cobalt_warnings
            .iter()
            .any(|warning| warning.contains("Ba-137m") || warning.contains("Pa-234m")),
        "{cobalt_warnings:?}"
    );

    // Li-8 reports 100% B- + 100% B-A = 200% in the source row.
    let lithium = dataset.find_by_name("Li-8").unwrap();
    let (_network, warnings) = dataset.build_decay_network(&[(lithium.id, 1.0e6)]).unwrap();
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("200.000000% (>100%)")),
        "{warnings:?}"
    );

    for (name, operator) in [
        ("B-16", "LT"),
        ("F-28", "AP"),
        ("Ne-34", "GT"),
        ("Cl-49", "GE"),
    ] {
        let nuclide = dataset.find_by_name(name).unwrap();
        assert_eq!(nuclide.half_life_operator.as_deref(), Some(operator));
        assert_eq!(
            nuclide.half_life_accuracy(),
            AccuracyLabel::Estimated,
            "{name}"
        );
    }
    assert_eq!(
        cobalt.half_life_accuracy(),
        AccuracyLabel::Unknown,
        "unqualified Co-60 half-life base record accuracy is unknown"
    );
}

#[test]
fn co60_decay_heat_is_q_based_and_labeled_unknown_source_accuracy() {
    let pack = iaea_pack();
    let dataset = IaeaGroundStateDataset::from_pack(&pack).unwrap();
    let cobalt = dataset.find_by_name("Co-60").unwrap();
    let cobalt_id = cobalt.id;
    assert_eq!(cobalt_id, NuclideId::new(27, 33));
    let (network, _warnings) = dataset.build_decay_network(&[(cobalt_id, 1.0e6)]).unwrap();
    let state = network.solve(&[(cobalt_id, 1.0e6)], 1.0).unwrap();
    let heat = dataset.decay_heat(&network, &state).unwrap();
    let lambda = std::f64::consts::LN_2 / cobalt.half_life_seconds.unwrap();
    let atoms = state.atoms.get(&cobalt_id).copied().unwrap_or(0.0);
    let activity = lambda * atoms;
    let q_kev = cobalt.q_beta_minus_kev.unwrap();
    let expected = activity * q_kev * 1.602_176_634e-16;
    assert!(
        (heat.total_heat_watts - expected).abs() / expected < 1.0e-9,
        "heat={} expected={}",
        heat.total_heat_watts,
        expected
    );
    assert_eq!(heat.unaccounted_activity_bq, 0.0);
    assert_eq!(heat.accuracy, AccuracyLabel::Unknown);
    assert!(heat.assumptions.contains("B- -> qbm"));
}

#[test]
fn cs137_chain_half_life_conserves_atoms_and_flags_missing_isomer() {
    let pack = iaea_pack();
    let dataset = IaeaGroundStateDataset::from_pack(&pack).unwrap();
    let cesium = dataset.find_by_name("Cs-137").unwrap();
    let half_life = cesium.half_life_seconds.unwrap();
    let (network, warnings) = dataset.build_decay_network(&[(cesium.id, 1.0e12)]).unwrap();
    assert!(
        warnings.iter().any(|warning| {
            warning.contains("Isomer warning")
                && warning.contains("Cs-137")
                && warning.contains("Ba-137m")
        }),
        "{warnings:?}"
    );
    let state = network.solve(&[(cesium.id, 1.0e12)], half_life).unwrap();
    let remaining = state.atoms.get(&cesium.id).copied().unwrap_or(0.0);
    assert!((remaining / 1.0e12 - 0.5).abs() < 1.0e-9);
    assert!((state.total_atoms() + state.sink_atoms() - 1.0e12).abs() / 1.0e12 < 1.0e-9);
}

#[test]
fn commonly_used_nuclides_build_and_solve_at_all_audit_spans() {
    let pack = iaea_pack();
    let dataset = IaeaGroundStateDataset::from_pack(&pack).unwrap();
    for name in [
        "Co-60", "Cs-137", "I-131", "U-235", "U-238", "Ra-226", "Pu-239", "Am-241",
    ] {
        let nuclide = dataset.find_by_name(name).unwrap();
        let (network, warnings) = dataset
            .build_decay_network(&[(nuclide.id, 1.0e6)])
            .unwrap_or_else(|error| panic!("{name} build failed: {error}"));
        assert!(!warnings.is_empty(), "{name} should carry caveats");
        for (label, seconds) in sim_data::IAEA_DECAY_AUDIT_TIME_SPANS {
            let state = network
                .solve(&[(nuclide.id, 1.0e6)], seconds)
                .unwrap_or_else(|error| panic!("{name} solve failed at {label}: {error}"));
            let residual = state.total_atoms() + state.sink_atoms() - 1.0e6;
            assert!(
                residual.abs() <= 1.0e-4,
                "{name} at {label}: conservation residual {residual}"
            );
        }
    }
}
