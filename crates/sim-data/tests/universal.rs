//! Automatic catalog, model-builder, coverage and molecule-pipeline tests.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use sim_core::equilibrium::solve_equilibrium;
use sim_data::{
    ActivityModelRecord, DataPack, ModelBuildOptions, RedoxPolicy, TemperatureRange, ThermoCatalog,
    WaterPropertyModelRecord, analyze_molecule, build_chnosz_catalog, build_model_from_catalog,
    build_nasa_catalog, build_phreeqc_catalog, estimate_from_smiles, generate_coverage_report,
    prepare_equilibrium_pack, prepare_gas_pack, solve_gas_pack, validate_pack,
};

fn repo(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn load_pack(relative: &str) -> DataPack {
    let text = fs::read_to_string(repo(relative)).unwrap();
    sim_data::load_json(&text).unwrap()
}

fn load_catalog(relative: &str) -> ThermoCatalog {
    let text = fs::read_to_string(repo(relative)).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn catalogs_are_reproducible_from_approved_sources() {
    let phreeqc_pack = load_pack("data/generated/usgs-phreeqc-3.8.6-17100-phreeqc-dat/pack.json");
    let regenerated = build_phreeqc_catalog(&phreeqc_pack, "catalog-usgs-phreeqc-custom").unwrap();
    let committed = load_catalog("data/generated/catalogs/catalog-phreeqc.json");
    let mut expected = regenerated.clone();
    expected.catalog.id = committed.catalog.id.clone();
    assert_eq!(expected, committed);
    assert!(committed.species.len() > 200);
    assert!(committed.reactions.len() > 150);
    assert!(committed.phases.len() > 40);
    assert!(committed.elements.iter().any(|element| element == "Ca"));
    assert!(committed.conversion_report.excluded_records > 0);
    assert!(
        committed
            .conversion_report
            .exclusions
            .iter()
            .any(|exclusion| exclusion.reason.contains("pseudo"))
    );

    let nasa_pack = load_pack("data/generated/nasa-cea-v3.3.4-thermo-inp/pack.json");
    let regenerated_nasa = build_nasa_catalog(&nasa_pack, "catalog-usgs-nasa-custom").unwrap();
    let nasa_committed = load_catalog("data/generated/catalogs/catalog-nasa-cea.json");
    let mut expected_nasa = regenerated_nasa;
    expected_nasa.catalog.id = nasa_committed.catalog.id.clone();
    assert_eq!(expected_nasa, nasa_committed);
    assert!(nasa_committed.species.len() > 1900);
    assert!(nasa_committed.elements.iter().any(|element| element == "C"));
    assert!(
        nasa_committed
            .species
            .iter()
            .any(|species| species.id == "CO2")
    );

    let chnosz_record = fs::read_to_string(repo(
        "data/imported/chnosz-v2.3.0-obigt-organic-aq/import-record.toml",
    ))
    .unwrap();
    let record = sim_data::load_import_record_toml(&chnosz_record).unwrap();
    let file = record
        .files
        .iter()
        .find(|file| file.role == sim_data::FileRole::Data)
        .unwrap();
    let bytes = fs::read(repo(
        "data/imported/chnosz-v2.3.0-obigt-organic-aq/organic_aq.csv",
    ))
    .unwrap();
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
        notes: Some(format!(
            "Import record: data/imported/{}/import-record.toml",
            record.dataset_id
        )),
    };
    let chnosz = build_chnosz_catalog(
        &bytes,
        source,
        &file.path,
        &file.sha256,
        "catalog-chnosz-custom",
    )
    .unwrap();
    let chnosz_committed = load_catalog("data/generated/catalogs/catalog-chnosz.json");
    let mut expected_chnosz = chnosz;
    expected_chnosz.catalog.id = chnosz_committed.catalog.id.clone();
    assert_eq!(expected_chnosz, chnosz_committed);
    assert!(chnosz_committed.species.len() > 600);
}

#[test]
fn automatic_aqueous_model_builds_fluorite_from_elements_and_runs() {
    let catalog = load_catalog("data/generated/catalogs/catalog-phreeqc.json");
    let built = build_model_from_catalog(
        &catalog,
        &["H", "O", "Ca", "F", "Na", "Cl"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &ModelBuildOptions::default(),
    )
    .unwrap();
    assert!(built.pack.model_selection.is_some());
    assert!(validate_pack(&built.pack).is_ok());
    assert!(
        built
            .pack
            .species
            .iter()
            .any(|species| species.id == "Ca+2")
    );
    assert!(built.pack.species.iter().any(|species| species.id == "F-"));
    assert!(
        built
            .pack
            .equilibrium
            .as_ref()
            .unwrap()
            .phases
            .iter()
            .any(|phase| phase.name == "Fluorite")
    );
    let prepared = prepare_equilibrium_pack(&built.pack).unwrap();
    let input = sim_data::build_aqueous_input_for_pack(
        &built.pack,
        298.15,
        100_000.0,
        1.0,
        &[("CaCl2".to_owned(), 0.001), ("NaF".to_owned(), 0.002)],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    let solution = solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input).unwrap();
    assert!(solution.residuals.converged);
    let fluorite = solution
        .phases
        .iter()
        .find(|phase| phase.name == "Fluorite")
        .unwrap();
    assert!(fluorite.final_amount_mol > 7.0e-4);
    assert!(fluorite.final_amount_mol < 8.9e-4);
}

#[test]
fn automatic_pitzer_model_reproduces_nacl_activity_coefficient() {
    let catalog = load_catalog("data/generated/catalogs/catalog-pitzer.json");
    let built = build_model_from_catalog(
        &catalog,
        &["H", "O", "Na", "Cl"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &ModelBuildOptions {
            activity_model_override: Some("pitzer".to_owned()),
            ..ModelBuildOptions::default()
        },
    )
    .unwrap();
    let equilibrium = built.pack.equilibrium.as_ref().unwrap();
    match &equilibrium.activity_model {
        ActivityModelRecord::Pitzer { model } => {
            assert!(!model.parameters.is_empty());
            assert!(model.note.as_deref().unwrap_or("").contains("Etheta"));
        }
        other => panic!("expected Pitzer model, got {other:?}"),
    }
    let prepared = prepare_equilibrium_pack(&built.pack).unwrap();
    let input = sim_data::build_aqueous_input_for_pack(
        &built.pack,
        298.15,
        100_000.0,
        1.0,
        &[("NaCl".to_owned(), 1.0)],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    let solution = solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input).unwrap();
    assert!(solution.residuals.converged);
    assert_eq!(solution.activity_model, "Pitzer");
    let sodium = solution
        .species
        .iter()
        .find(|species| species.id == "Na+")
        .unwrap();
    assert!(
        (sodium.activity_coefficient - 0.658).abs() < 0.01,
        "gamma_Na = {}",
        sodium.activity_coefficient
    );
}

#[test]
fn automatic_pitzer_validation_enforces_single_value_298_15_k_rule() {
    let catalog = load_catalog("data/generated/catalogs/catalog-pitzer.json");
    let built = build_model_from_catalog(
        &catalog,
        &["H", "O", "Na", "Cl"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &ModelBuildOptions {
            activity_model_override: Some("pitzer".to_owned()),
            ..ModelBuildOptions::default()
        },
    )
    .unwrap();
    let mut pack = built.pack.clone();
    {
        let equilibrium = pack.equilibrium.as_mut().unwrap();
        let ActivityModelRecord::Pitzer { model } = &mut equilibrium.activity_model else {
            panic!("expected Pitzer activity model");
        };
        assert_eq!(
            model.temperature_range,
            TemperatureRange::Valid {
                min_k: 298.15,
                max_k: 298.15
            }
        );
        assert!(
            model
                .parameters
                .iter()
                .any(|parameter| parameter.values.len() > 1)
        );
        assert!(
            model
                .parameters
                .iter()
                .any(|parameter| parameter.values.len() == 1)
        );
        assert_eq!(model.accuracy, sim_data::AccuracyLabel::Unknown);

        // A wider declared range is rejected while any single-value parameter is active.
        model.temperature_range = TemperatureRange::Valid {
            min_k: 273.15,
            max_k: 372.7,
        };
    }
    let report = validate_pack(&pack);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("single-value Pitzer")),
        "{report}"
    );

    // Turning every active parameter into a multi-coefficient record lifts the
    // 298.15 K-only restriction; the wider range then validates.
    {
        let equilibrium = pack.equilibrium.as_mut().unwrap();
        let ActivityModelRecord::Pitzer { model } = &mut equilibrium.activity_model else {
            panic!("expected Pitzer activity model");
        };
        for parameter in &mut model.parameters {
            if parameter.values.len() == 1 {
                parameter.values.push(0.0);
            }
        }
    }
    let report = validate_pack(&pack);
    assert!(report.is_ok(), "{report}");
    let prepared = prepare_equilibrium_pack(&pack).unwrap();
    assert_eq!(prepared.activity.valid_temperature_range(), (273.15, 372.7));
    let evaluation = prepared
        .activity
        .evaluate(
            323.15,
            &[
                sim_core::equilibrium::ActivitySpeciesInput {
                    id: "Na+",
                    charge: 1,
                },
                sim_core::equilibrium::ActivitySpeciesInput {
                    id: "Cl-",
                    charge: -1,
                },
            ],
            &[0.1, 0.1],
        )
        .unwrap();
    assert!(evaluation.ln_gammas.iter().all(|value| value.is_finite()));
}

#[test]
fn automatic_davies_model_uses_iapws_a_of_t_and_declared_range() {
    let catalog = load_catalog("data/generated/catalogs/catalog-phreeqc.json");
    let built = build_model_from_catalog(
        &catalog,
        &["H", "O", "Na", "Cl"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &ModelBuildOptions::default(),
    )
    .unwrap();
    let equilibrium = built.pack.equilibrium.as_ref().unwrap();
    match &equilibrium.activity_model {
        ActivityModelRecord::Davies {
            water_properties,
            temperature_range,
            accuracy,
            ..
        } => {
            assert_eq!(*water_properties, WaterPropertyModelRecord::Iapws);
            assert_eq!(
                *temperature_range,
                TemperatureRange::Valid {
                    min_k: 273.15,
                    max_k: 372.7
                }
            );
            assert_eq!(*accuracy, sim_data::AccuracyLabel::Calculated);
        }
        other => panic!("expected Davies model, got {other:?}"),
    }
    let prepared = prepare_equilibrium_pack(&built.pack).unwrap();
    let (ln_298, _) = prepared
        .activity
        .ln_gamma_and_derivative(298.15, 0.01, 1)
        .unwrap();
    let (ln_323, _) = prepared
        .activity
        .ln_gamma_and_derivative(323.15, 0.01, 1)
        .unwrap();
    assert!(ln_298 < 0.0);
    assert!(ln_323 < ln_298);
    let a_323 = sim_core::water::debye_huckel_a(323.15).unwrap();
    let expected = -std::f64::consts::LN_10 * a_323 * (0.1 / 1.1 - 0.3 * 0.01);
    assert!((ln_323 - expected).abs() < 1.0e-12, "{ln_323} {expected}");

    let input = sim_data::build_aqueous_input_for_pack(
        &built.pack,
        323.15,
        100_000.0,
        1.0,
        &[],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    let solution = solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input).unwrap();
    assert!(solution.residuals.converged);
    assert!((solution.temperature_k - 323.15).abs() < 1.0e-9);

    // Heating at or above the 0.1 MPa boiling point / declared cap is rejected.
    let out_of_range = sim_data::build_aqueous_input_for_pack(
        &built.pack,
        372.71,
        100_000.0,
        1.0,
        &[],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    assert!(solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &out_of_range).is_err());
    let at_boiling = sim_data::build_aqueous_input_for_pack(
        &built.pack,
        373.15,
        100_000.0,
        1.0,
        &[],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    assert!(solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &at_boiling).is_err());

    let mut invalid = built.pack.clone();
    if let Some(equilibrium) = invalid.equilibrium.as_mut()
        && let ActivityModelRecord::Davies {
            temperature_range, ..
        } = &mut equilibrium.activity_model
    {
        *temperature_range = TemperatureRange::Valid {
            min_k: 273.15,
            max_k: 400.0,
        };
    }
    let report = validate_pack(&invalid);
    assert!(!report.is_ok());
    assert!(
        report
            .issues()
            .iter()
            .any(|issue| issue.message.contains("IAPWS liquid-water range")),
        "{report}"
    );
}

#[test]
fn automatic_model_reports_missing_elements_and_respects_frozen_redox() {
    let catalog = load_catalog("data/generated/catalogs/catalog-phreeqc.json");
    let error =
        build_model_from_catalog(&catalog, &["Xe".to_owned()], &ModelBuildOptions::default())
            .unwrap_err();
    assert!(
        error.contains("no approved thermodynamic species"),
        "{error}"
    );
    assert!(error.contains("Xe"), "{error}");
    assert!(error.contains("Available elements"), "{error}");

    let frozen = build_model_from_catalog(
        &catalog,
        &[
            "H".to_owned(),
            "O".to_owned(),
            "Fe".to_owned(),
            "Cl".to_owned(),
        ],
        &ModelBuildOptions {
            redox_policy: RedoxPolicy::FrozenRedox,
            ..ModelBuildOptions::default()
        },
    )
    .unwrap();
    assert!(
        frozen
            .omitted
            .iter()
            .any(|item| item.contains("frozen-redox"))
    );
    let equilibrium = frozen.pack.equilibrium.as_ref().unwrap();
    assert!(equilibrium.log_k_models.iter().all(|record| {
        !record
            .note
            .as_deref()
            .unwrap_or("")
            .contains("eliminating electron")
    }));
}

#[test]
fn frozen_redox_fecl3_naoh_refuses_silent_oxidation_state_change() {
    let catalog = load_catalog("data/generated/catalogs/catalog-wateq4f.json");
    let frozen = build_model_from_catalog(
        &catalog,
        &["H", "O", "Na", "Cl", "Fe"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &ModelBuildOptions {
            redox_policy: RedoxPolicy::FrozenRedox,
            ..ModelBuildOptions::default()
        },
    )
    .unwrap();
    let equilibrium = frozen.pack.equilibrium.as_ref().unwrap();
    assert!(
        !frozen.pack.species.iter().any(|species| species.id == "O2"),
        "frozen-redox Fe model must not retain an isolated O2 species/gas"
    );
    assert!(
        equilibrium.gases.is_empty(),
        "frozen-redox Fe model must not retain O2(g)"
    );
    let error = sim_data::build_aqueous_input_for_pack(
        &frozen.pack,
        298.15,
        100_000.0,
        1.0,
        &[("FeCl3".to_owned(), 0.01), ("NaOH".to_owned(), 0.03)],
        &[],
        0.0,
        &[],
    )
    .unwrap_err();
    assert!(error.contains("FeCl3"), "{error}");
    assert!(error.contains("Fe"), "{error}");
    assert!(error.contains("+3"), "{error}");
    assert!(error.contains("+2"), "{error}");
    assert!(error.contains("frozen-redox"), "{error}");
    assert!(error.contains("oxidation state"), "{error}");
}

#[test]
fn frozen_redox_ca_c_model_omits_trace_o2() {
    for catalog_path in [
        "data/generated/catalogs/catalog-wateq4f.json",
        "data/generated/catalogs/catalog-phreeqc.json",
    ] {
        let catalog = load_catalog(catalog_path);
        let built = build_model_from_catalog(
            &catalog,
            &["H", "O", "Ca", "C"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            &ModelBuildOptions {
                redox_policy: RedoxPolicy::FrozenRedox,
                ..ModelBuildOptions::default()
            },
        )
        .unwrap();
        assert!(
            !built
                .pack
                .species
                .iter()
                .any(|species| species.id == "O2" || species.formula == "O2"),
            "{catalog_path}: isolated O2(aq) must be omitted from frozen-redox Ca/C models"
        );
        let equilibrium = built.pack.equilibrium.as_ref().unwrap();
        assert!(
            equilibrium
                .gases
                .iter()
                .all(|gas| gas.formula != "O2" && gas.id != "o2_gas"),
            "{catalog_path}: O2 gas must be omitted from frozen-redox Ca/C models"
        );
    }
}

#[test]
fn copper_wateq4f_models_converge_and_close_balances_with_and_without_frozen_redox() {
    let catalog = load_catalog("data/generated/catalogs/catalog-wateq4f.json");
    for redox_policy in [
        RedoxPolicy::SourceFaithfulWithFallback,
        RedoxPolicy::FrozenRedox,
    ] {
        let sulf = build_model_from_catalog(
            &catalog,
            &["H", "O", "Na", "S", "Cu"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            &ModelBuildOptions {
                redox_policy,
                activity_model_override: Some("davies".to_owned()),
                ..ModelBuildOptions::default()
            },
        )
        .unwrap();
        let chloride = build_model_from_catalog(
            &catalog,
            &["H", "O", "Na", "Cl", "Cu"]
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
            &ModelBuildOptions {
                redox_policy,
                activity_model_override: Some("davies".to_owned()),
                ..ModelBuildOptions::default()
            },
        )
        .unwrap();
        let cases: Vec<(&DataPack, Vec<(&str, f64)>)> = vec![
            (&sulf.pack, vec![("CuSO4", 0.01)]),
            (&sulf.pack, vec![("CuSO4", 0.01), ("NaOH", 0.01)]),
            (&sulf.pack, vec![("CuSO4", 0.01), ("NaOH", 0.02)]),
            (&sulf.pack, vec![("CuSO4", 0.01), ("NaOH", 0.03)]),
            (&chloride.pack, vec![("CuCl2", 0.01), ("NaOH", 0.02)]),
        ];
        for (pack, additions) in &cases {
            let prepared = prepare_equilibrium_pack(pack).unwrap();
            let additions: Vec<(String, f64)> = additions
                .iter()
                .map(|(formula, amount)| ((*formula).to_owned(), *amount))
                .collect();
            let input = sim_data::build_aqueous_input_for_pack(
                pack,
                298.15,
                100_000.0,
                1.0,
                &additions,
                &[],
                0.0,
                &[],
            )
            .unwrap();
            let solution =
                solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input).unwrap();
            let context = format!("{redox_policy:?} {additions:?}");
            assert!(
                solution.residuals.converged,
                "{context} not converged: {:?}",
                solution.residuals
            );
            assert!(
                solution.residuals.charge_balance.relative_residual < 1.0e-8,
                "{context} charge balance {:?}",
                solution.residuals.charge_balance
            );
            assert!(
                solution
                    .residuals
                    .element_balances
                    .values()
                    .all(|balance| balance.relative_residual < 1.0e-8),
                "{context} element balances {:?}",
                solution.residuals.element_balances
            );
            for phase in &solution.phases {
                if phase.final_amount_mol > 1.0e-12 {
                    let si = phase.saturation_index.unwrap();
                    assert!(
                        si.abs() < 1.0e-6,
                        "{context} present phase {} has SI {si}",
                        phase.name
                    );
                    if phase.name.to_ascii_lowercase().contains("tenorite") {
                        assert!(
                            solution.warnings.iter().any(|warning| {
                                warning.contains("kinetic-selection note")
                                    && warning.contains("Tenorite")
                                    && warning.contains("Cu(OH)2")
                            }),
                            "{context} missing Tenorite kinetic note: {:?}",
                            solution.warnings
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn hematite_equilibrium_reports_kinetic_selection_note() {
    let catalog = load_catalog("data/generated/catalogs/catalog-wateq4f.json");
    let built = build_model_from_catalog(
        &catalog,
        &["H", "O", "Fe", "Na", "Cl"]
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>(),
        &ModelBuildOptions {
            activity_model_override: Some("davies".to_owned()),
            ..ModelBuildOptions::default()
        },
    )
    .unwrap();
    let prepared = prepare_equilibrium_pack(&built.pack).unwrap();
    let input = sim_data::build_aqueous_input_for_pack(
        &built.pack,
        298.15,
        100_000.0,
        1.0,
        &[("FeCl3".to_owned(), 0.01), ("NaOH".to_owned(), 0.03)],
        &[],
        0.0,
        &[],
    )
    .unwrap();
    let solution = solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input).unwrap();
    assert!(
        solution
            .phases
            .iter()
            .any(|phase| phase.final_amount_mol > 1.0e-12
                && phase.name.to_ascii_lowercase().contains("hematite")),
        "expected Hematite precipitate: {:?}",
        solution.phases
    );
    assert!(
        solution.warnings.iter().any(|warning| {
            warning.contains("kinetic-selection note")
                && warning.contains("Hematite")
                && warning.contains("ferrihydrite")
        }),
        "missing Hematite kinetic note: {:?}",
        solution.warnings
    );
}

#[test]
fn automatic_nasa_gas_model_solves_ch_o_equilibrium_and_closes_balances() {
    let catalog = load_catalog("data/generated/catalogs/catalog-nasa-cea.json");
    let built = build_model_from_catalog(
        &catalog,
        &["C".to_owned(), "H".to_owned(), "O".to_owned()],
        &ModelBuildOptions::default(),
    )
    .unwrap();
    assert!(validate_pack(&built.pack).is_ok());
    let model = prepare_gas_pack(&built.pack).unwrap();
    assert!(model.species.iter().all(|species| species.charge == 0));
    let mut totals = BTreeMap::new();
    totals.insert("C".to_owned(), 0.1);
    totals.insert("H".to_owned(), 0.4);
    totals.insert("O".to_owned(), 0.2);
    let solution = solve_gas_pack(&built.pack, 1000.0, 100_000.0, &totals).unwrap();
    assert!(solution.max_balance_residual < 1.0e-8);
    assert!(solution.max_potential_residual < 1.0e-8);
    assert!(
        solution
            .gas_species
            .iter()
            .any(|species| species.id == "CO" && species.amount_mol > 0.02)
    );
    assert!(
        solution
            .gas_species
            .iter()
            .any(|species| species.id == "CO2" && species.amount_mol > 0.01)
    );
    let carbon: f64 = solution
        .gas_species
        .iter()
        .map(|species| {
            let record = model
                .species
                .iter()
                .find(|item| item.id == species.id)
                .unwrap();
            f64::from(record.composition.get("C").copied().unwrap_or(0)) * species.amount_mol
        })
        .sum();
    assert!((carbon - 0.1).abs() < 1.0e-8, "carbon = {carbon}");
    assert!(solve_gas_pack(&built.pack, 100.0, 100_000.0, &totals).is_err());
}

#[test]
fn molecule_pipeline_prefers_database_then_joback_then_unknown() {
    let chnosz = load_catalog("data/generated/catalogs/catalog-chnosz.json");
    let nasa = load_catalog("data/generated/catalogs/catalog-nasa-cea.json");
    let phreeqc = load_catalog("data/generated/catalogs/catalog-phreeqc.json");
    let catalogs = vec![&phreeqc, &nasa, &chnosz];

    let database = analyze_molecule(&catalogs, "ethanol");
    assert_eq!(database.tier, sim_data::MoleculeTier::Database);
    assert_eq!(database.input_kind, sim_data::MoleculeInputKind::Name);
    assert!(
        database
            .database_matches
            .iter()
            .any(|item| item.catalog_id == chnosz.catalog.id && item.match_kind == "exact_id")
    );

    let formula = analyze_molecule(&catalogs, "C2H6O");
    assert_eq!(formula.tier, sim_data::MoleculeTier::Database);
    assert_eq!(formula.input_kind, sim_data::MoleculeInputKind::Formula);
    assert!(
        formula
            .database_matches
            .iter()
            .any(|item| item.match_kind == "formula")
    );

    let estimated = analyze_molecule(&catalogs, "CC(=O)C");
    assert_eq!(estimated.tier, sim_data::MoleculeTier::Estimated);
    let estimation = estimated.estimation.as_ref().unwrap();
    assert_eq!(estimation.formula, "C3H6O");
    assert!((estimation.formation_enthalpy_j_per_mol.unwrap() - (-217_830.0)).abs() < 0.5);
    assert!((estimation.formation_gibbs_j_per_mol.unwrap() - (-154_540.0)).abs() < 0.5);
    assert!(
        estimation
            .groups
            .iter()
            .any(|group| group.name == "-CH3" && group.count == 2)
    );
    assert!(
        estimation
            .groups
            .iter()
            .any(|group| group.name.contains("C=O"))
    );

    let unknown = analyze_molecule(&catalogs, "unobtainium");
    assert_eq!(unknown.tier, sim_data::MoleculeTier::Unknown);
    assert!(!unknown.unknown_reasons.is_empty());

    let ion = analyze_molecule(&catalogs, "[Na+]");
    assert_eq!(ion.tier, sim_data::MoleculeTier::Unknown);
    assert!(
        ion.unknown_reasons
            .iter()
            .any(|reason| reason.contains("estimation") || reason.contains("supported"))
    );
}

#[test]
fn joback_estimation_handles_ethanol_acetic_acid_and_benzene() {
    let ethanol = estimate_from_smiles("CCO").unwrap();
    assert_eq!(ethanol.formula, "C2H6O");
    let names: Vec<&str> = ethanol
        .groups
        .iter()
        .map(|group| group.name.as_str())
        .collect();
    assert!(names.iter().any(|name| name.contains("-CH3")));
    assert!(names.iter().any(|name| name.contains("-CH2-")));
    assert!(names.iter().any(|name| name.contains("-OH")));

    let acetic = estimate_from_smiles("CC(=O)O").unwrap();
    assert_eq!(acetic.formula, "C2H4O2");
    assert!(
        acetic
            .groups
            .iter()
            .any(|group| group.name.contains("COOH"))
    );

    let benzene = estimate_from_smiles("c1ccccc1").unwrap();
    assert_eq!(benzene.formula, "C6H6");
    assert_eq!(benzene.groups.len(), 1);
    assert_eq!(benzene.groups[0].count, 6);
    assert!(benzene.groups[0].name.contains("ring"));
}

#[test]
fn coverage_report_accounts_for_all_elements_and_catalogs() {
    let phreeqc = load_catalog("data/generated/catalogs/catalog-phreeqc.json");
    let nasa = load_catalog("data/generated/catalogs/catalog-nasa-cea.json");
    let chnosz = load_catalog("data/generated/catalogs/catalog-chnosz.json");
    let catalogs = vec![&phreeqc, &nasa, &chnosz];
    let report = generate_coverage_report(
        &catalogs,
        Some(&["H".to_owned(), "O".to_owned(), "C".to_owned()]),
        Some("CC(=O)O"),
    );
    assert_eq!(report.elements.len(), 118);
    assert_eq!(report.catalogs.len(), 3);
    assert_eq!(report.elements[0].symbol, "H");
    assert_eq!(report.elements[117].symbol, "Og");
    assert_eq!(report.elements[117].status, "missing");
    assert_eq!(report.elements[0].status, "available");
    assert!(report.selection_species.unwrap() > 100);
    assert_eq!(
        report.molecule_query.as_ref().unwrap().tier,
        sim_data::MoleculeTier::Estimated
    );
    assert!(
        report
            .catalogs
            .iter()
            .all(|catalog| catalog.source_records > 0)
    );
    assert!(
        report
            .caveats
            .iter()
            .any(|caveat| caveat.contains("finite"))
    );
}
