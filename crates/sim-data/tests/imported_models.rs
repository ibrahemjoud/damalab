//! Conversion checks against the approved imported datasets and generated
//! source-model packs.
//!
//! Test fixtures are the actual approved files under `data/imported/`; the
//! generated packs under `data/generated/` must load, validate, and reference
//! the exact raw file hashes.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use sim_data::{
    AccuracyLabel, NasaSection, NasaTransportProperty, SourceModelRecord, parse_iaea_ground_states,
    parse_nasa_thermo, parse_nasa_transport, parse_phreeqc, sha256_hex, validate_pack,
};

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn phreeqc_counts(
    records: &[SourceModelRecord],
) -> (usize, usize, usize, usize, usize, usize, usize) {
    let mut counts = (0, 0, 0, 0, 0, 0, 0);
    for record in records {
        match record {
            SourceModelRecord::PhreeqcMasterSpecies { .. } => counts.0 += 1,
            SourceModelRecord::PhreeqcSpecies { .. } => counts.1 += 1,
            SourceModelRecord::PhreeqcPhase { .. } => counts.2 += 1,
            SourceModelRecord::PhreeqcGasBinaryParameter { .. } => counts.3 += 1,
            SourceModelRecord::PhreeqcMeanGamma { .. } => counts.4 += 1,
            SourceModelRecord::PhreeqcPitzerParameter { .. } => counts.5 += 1,
            SourceModelRecord::PhreeqcRateProgram { .. } => counts.6 += 1,
            _ => panic!("unexpected non-PHREEQC record"),
        }
    }
    counts
}

#[test]
fn parses_imported_phreeqc_databases_with_expected_counts() {
    let cases = [
        (
            "data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat",
            (53, 291, 77, 10, 21, 0, 7),
        ),
        (
            "data/imported/usgs-phreeqc-3.8.6-17100/wateq4f.dat",
            (69, 432, 319, 0, 0, 0, 7),
        ),
        (
            "data/imported/usgs-phreeqc-3.8.6-17100/pitzer.dat",
            (31, 75, 72, 10, 21, 264, 0),
        ),
    ];
    for (relative, expected) in cases {
        let bytes = fs::read(repo_path(relative)).unwrap();
        let records = parse_phreeqc(&bytes, "usgs-phreeqc-3.8.6-17100").unwrap();
        assert_eq!(phreeqc_counts(&records), expected, "{relative}");
    }

    let bytes = fs::read(repo_path(
        "data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat",
    ))
    .unwrap();
    let records = parse_phreeqc(&bytes, "usgs-phreeqc-3.8.6-17100").unwrap();

    let calcite = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::PhreeqcPhase {
                name,
                reaction,
                options,
                accuracy,
                source_line,
                ..
            } if name == "Calcite" => Some((reaction, options, accuracy, source_line)),
            _ => None,
        })
        .expect("Calcite phase must exist in phreeqc.dat");
    assert_eq!(calcite.0, "CaCO3 = CO3-2 + Ca+2");
    assert_eq!(calcite.1[0].name, "log_k");
    assert_eq!(calcite.1[0].arguments, vec!["-8.48"]);
    assert_eq!(*calcite.2, AccuracyLabel::Unknown);
    assert!(*calcite.3 > 0);

    let bicarbonate = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::PhreeqcSpecies {
                reaction, options, ..
            } if reaction == "CO3-2 + H+ = HCO3-" => Some(options),
            _ => None,
        })
        .expect("bicarbonate reaction must exist in phreeqc.dat");
    assert_eq!(bicarbonate[0].name, "log_k");
    assert_eq!(bicarbonate[0].arguments, vec!["10.329"]);
    assert_eq!(bicarbonate[1].name, "delta_h");
    assert_eq!(bicarbonate[1].arguments, vec!["-3.561", "kcal"]);

    let quartz = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::PhreeqcRateProgram {
                name, script_lines, ..
            } if name == "Quartz" => Some(script_lines),
            _ => None,
        })
        .expect("Quartz rate program must exist in phreeqc.dat");
    assert!(quartz.iter().any(|line| line.contains("REM")));
    assert!(quartz.iter().any(|line| line.contains("SAVE moles * TIME")));
}

#[test]
fn parses_imported_nasa_thermo_with_expected_counts() {
    let bytes = fs::read(repo_path("data/imported/nasa-cea-v3.3.4/thermo.inp")).unwrap();
    let records = parse_nasa_thermo(&bytes, "nasa-cea-v3.3.4").unwrap();
    let header = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::NasaThermoHeader {
                global_temperatures_k,
                date,
                accuracy,
                ..
            } => Some((global_temperatures_k, date, accuracy)),
            _ => None,
        })
        .expect("NASA thermo header must exist");
    assert_eq!(header.0, &vec![200.0, 1000.0, 6000.0, 20000.0]);
    assert_eq!(header.1, "9/8/2021");
    assert_eq!(*header.2, AccuracyLabel::Unknown);

    let mut products = 0;
    let mut reactants = 0;
    let mut reactant_only = 0;
    let mut intervals = 0;
    for record in &records {
        if let SourceModelRecord::NasaThermoSpecies {
            section,
            interval_count,
            intervals: species_intervals,
            ..
        } = record
        {
            match section {
                NasaSection::Products => products += 1,
                NasaSection::Reactants => reactants += 1,
            }
            if *interval_count == 0 {
                reactant_only += 1;
            }
            intervals += species_intervals.len();
        }
    }
    assert_eq!(products, 2030);
    assert_eq!(reactants, 81);
    assert_eq!(reactant_only, 54);
    assert_eq!(intervals, 3820);
    assert_eq!(records.len(), 1 + 2030 + 81);

    let electron = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::NasaThermoSpecies {
                name,
                reference_text,
                date,
                phase_code,
                molecular_weight_g_per_mol,
                standard_enthalpy_j_per_mol,
                interval_count,
                intervals,
                source_line,
                section,
                ..
            } if name == "e-" => Some((
                reference_text,
                date,
                *phase_code,
                *molecular_weight_g_per_mol,
                *standard_enthalpy_j_per_mol,
                *interval_count,
                intervals,
                *source_line,
                *section,
            )),
            _ => None,
        })
        .expect("electron species must exist");
    assert_eq!(electron.0, "Ref-Species. Chase,1998 3/82.");
    assert_eq!(electron.1, "g12/98");
    assert_eq!(electron.2, 0);
    assert!((electron.3 - 0.000_548_579_903).abs() < 1.0e-15);
    assert_eq!(electron.4, 0.0);
    assert_eq!(electron.5, 3);
    assert_eq!(electron.6.len(), 3);
    assert_eq!(electron.7, 65);
    assert_eq!(electron.8, NasaSection::Products);
    assert_eq!(electron.6[0].temperature_low_k, 298.15);
    assert_eq!(electron.6[0].temperature_high_k, 1000.0);
    assert_eq!(electron.6[0].coefficients.len(), 9);
    assert_eq!(electron.6[0].exponents.len(), 8);

    let br2 = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::NasaThermoSpecies {
                name, intervals, ..
            } if name == "Br2(cr)" => Some(intervals),
            _ => None,
        })
        .expect("Br2(cr) must exist");
    assert_eq!(br2[0].temperature_low_k, 300.0);
    assert_eq!(br2[0].temperature_high_k, 265.9);

    let reactant_only_record = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::NasaThermoSpecies {
                name,
                interval_count,
                reactant_temperature_bounds_k,
                reactant_extra_field,
                ..
            } if name == "B2H6(L)" => Some((
                *interval_count,
                reactant_temperature_bounds_k,
                reactant_extra_field,
            )),
            _ => None,
        })
        .expect("B2H6(L) must exist");
    assert_eq!(reactant_only_record.0, 0);
    assert_eq!(reactant_only_record.1, &Some(vec![180.59, 0.0]));
    assert_eq!(reactant_only_record.2, &Some(0.0));
}

#[test]
fn parses_imported_nasa_transport_with_expected_counts() {
    let bytes = fs::read(repo_path("data/imported/nasa-cea-v3.3.4/trans.inp")).unwrap();
    let records = parse_nasa_transport(&bytes, "nasa-cea-v3.3.4").unwrap();
    assert_eq!(records.len(), 107);
    let argon = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::NasaTransportSpecies {
                name,
                secondary_name,
                viscosity_interval_count,
                conductivity_interval_count,
                entries,
                ..
            } if name == "Ar" => Some((
                secondary_name,
                *viscosity_interval_count,
                *conductivity_interval_count,
                entries,
            )),
            _ => None,
        })
        .expect("Ar transport record must exist");
    assert_eq!(argon.0, &None);
    assert_eq!(argon.1, 3);
    assert_eq!(argon.2, 3);
    assert_eq!(argon.3.len(), 6);
    assert_eq!(argon.3[0].property, NasaTransportProperty::Viscosity);
    assert_eq!(argon.3[0].temperature_low_k, 200.0);
    assert_eq!(argon.3[0].temperature_high_k, 1000.0);
    assert_eq!(
        argon.3[0].coefficients,
        vec![0.612_057_63, -67.714_354, 190.4066, 2.158_827_2]
    );

    let carbon_oxygen = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::NasaTransportSpecies {
                name,
                secondary_name,
                viscosity_interval_count,
                conductivity_interval_count,
                ..
            } if name == "C" && secondary_name.as_deref() == Some("O") => {
                Some((*viscosity_interval_count, *conductivity_interval_count))
            }
            _ => None,
        })
        .expect("C/O transport record must exist");
    assert_eq!(carbon_oxygen, (1, 0));
}

#[test]
fn generated_packs_validate_and_match_imported_hashes() {
    let cases = [
        (
            "data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json",
            "data/imported/usgs-phreeqc-3.8.6-17100/phreeqc.dat",
            459,
        ),
        (
            "data/generated/usgs-phreeqc-3.8.6-17100-wateq4f-dat/pack.json",
            "data/imported/usgs-phreeqc-3.8.6-17100/wateq4f.dat",
            827,
        ),
        (
            "data/generated/usgs-phreeqc-3.8.6-17100-pitzer-dat/pack.json",
            "data/imported/usgs-phreeqc-3.8.6-17100/pitzer.dat",
            473,
        ),
        (
            "data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json",
            "data/imported/nasa-cea-v3.3.4/thermo.inp",
            2112,
        ),
        (
            "data/generated/nasa-cea-v3.3.4-trans-inp/pack.json",
            "data/imported/nasa-cea-v3.3.4/trans.inp",
            107,
        ),
        (
            "data/generated/iaea-livechart-ground-states-2023-10-18/pack.json",
            "data/imported/iaea-livechart-ground-states-2023-10-18/ground_states.csv",
            3386,
        ),
    ];
    for (pack_path, raw_path, expected_models) in cases {
        let text = fs::read_to_string(repo_path(pack_path)).unwrap();
        let pack = sim_data::load_json(&text).unwrap();
        assert!(validate_pack(&pack).is_ok(), "{pack_path}");
        assert_eq!(pack.source_models.len(), expected_models, "{pack_path}");
        assert_eq!(pack.transformations.len(), 1, "{pack_path}");
        let transformation = &pack.transformations[0];
        assert!(transformation.original_retained, "{pack_path}");
        assert_eq!(pack.sources.len(), 1, "{pack_path}");
        assert_eq!(transformation.source, pack.sources[0].id, "{pack_path}");
        let raw_bytes = fs::read(repo_path(raw_path)).unwrap();
        assert_eq!(
            transformation.input_sha256,
            sha256_hex(&raw_bytes),
            "{pack_path}"
        );
    }
}

#[test]
fn parses_imported_iaea_ground_states() {
    let bytes = fs::read(repo_path(
        "data/imported/iaea-livechart-ground-states-2023-10-18/ground_states.csv",
    ))
    .unwrap();
    let records =
        parse_iaea_ground_states(&bytes, "iaea-livechart-ground-states-2023-10-18").unwrap();
    assert_eq!(records.len(), 3386);
    let mut stable = 0usize;
    for record in &records {
        if let SourceModelRecord::IaeaGroundState {
            z,
            n,
            mass_number,
            symbol,
            stable: is_stable,
            decay_modes,
            extraction_date,
            ..
        } = record
        {
            assert_eq!(u32::from(*z) + u32::from(*n), u32::from(*mass_number));
            assert!(!symbol.is_empty());
            let _ = decay_modes;
            if *is_stable {
                stable += 1;
            }
            assert_eq!(extraction_date, "2023-10-18");
        } else {
            panic!("unexpected non-IAEA record");
        }
    }
    assert_eq!(stable, 244);

    let cobalt = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::IaeaGroundState {
                z,
                n,
                symbol,
                half_life_text,
                half_life_seconds,
                half_life_unit,
                decay_modes,
                q_beta_minus_kev,
                ..
            } if *z == 27 && *n == 33 => Some((
                symbol,
                half_life_text,
                half_life_seconds,
                half_life_unit,
                decay_modes,
                q_beta_minus_kev,
            )),
            _ => None,
        })
        .expect("Co-60 must exist");
    assert_eq!(cobalt.0, "Co");
    assert_eq!(cobalt.1.as_deref(), Some("1925.28"));
    assert_eq!(cobalt.2, &Some(166_344_192.0));
    assert_eq!(cobalt.3.as_deref(), Some("d"));
    assert_eq!(cobalt.4.len(), 1);
    assert_eq!(cobalt.4[0].mode, "B-");
    assert_eq!(cobalt.4[0].branch_percent, Some(100.0));
    assert_eq!(cobalt.5, &Some(2822.8058));

    let uranium = records
        .iter()
        .find_map(|record| match record {
            SourceModelRecord::IaeaGroundState {
                z,
                n,
                decay_modes,
                half_life_seconds,
                ..
            } if *z == 92 && *n == 146 => Some((decay_modes, half_life_seconds)),
            _ => None,
        })
        .expect("U-238 must exist");
    assert_eq!(uranium.0.len(), 2);
    assert_eq!(uranium.0[0].mode, "A");
    assert_eq!(uranium.0[0].branch_percent, Some(100.0));
    assert_eq!(uranium.0[1].mode, "SF");
    assert_eq!(uranium.0[1].branch_percent, Some(0.0000545));
    assert_eq!(uranium.1, &Some(1.409_963_452_544_770_6e17));
}
