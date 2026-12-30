#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use sim_core::network::{NetworkDiagnostic, ReactionNetwork};
use sim_core::reaction::{Reaction, ReactionConditions, Reversibility, SpeciesCoefficient};
use sim_core::species::{
    Species, SpeciesClass, SpeciesError, SpeciesPhase, StructureKind, StructureRef,
};
use sim_core::stoichiometry::{
    BalanceError, CONSERVATION_TOLERANCE, StoichiometricMatrix, balance_reaction,
    balance_reaction_indices, check_reaction_conservation,
};

fn species(id: &str, formula: &str, composition: &[(&str, u32)], charge: i32) -> Species {
    Species {
        id: id.to_owned(),
        name: id.to_owned(),
        formula: Some(formula.to_owned()),
        composition: composition
            .iter()
            .map(|(element, count)| ((*element).to_owned(), *count))
            .collect(),
        charge,
        phase: SpeciesPhase::Aqueous,
        class: if charge == 0 {
            SpeciesClass::Molecule
        } else {
            SpeciesClass::Ion
        },
        structure: None,
        molar_mass_kg_per_mol: None,
        provenance_ref: Some("synthetic-test-fixture".to_owned()),
    }
}

fn electron() -> Species {
    Species {
        id: "e-".to_owned(),
        name: "electron".to_owned(),
        formula: Some("e".to_owned()),
        composition: BTreeMap::new(),
        charge: -1,
        phase: SpeciesPhase::Aqueous,
        class: SpeciesClass::Electron,
        structure: None,
        molar_mass_kg_per_mol: None,
        provenance_ref: Some("synthetic-test-fixture".to_owned()),
    }
}

fn reaction(id: &str, terms: &[(usize, f64)]) -> Reaction {
    Reaction {
        id: id.to_owned(),
        name: None,
        terms: terms
            .iter()
            .map(|(species_index, coefficient)| SpeciesCoefficient {
                species_index: *species_index,
                coefficient: *coefficient,
            })
            .collect(),
        reversibility: Reversibility::Unspecified,
        phase: Some(SpeciesPhase::Aqueous),
        mechanism_id: None,
        rate_law_ref: None,
        equilibrium_constant_ref: None,
        temperature_dependence_ref: None,
        pressure_dependence_ref: None,
        catalyst_indices: Vec::new(),
        conditions: ReactionConditions::default(),
        provenance_ref: Some("synthetic-test-fixture".to_owned()),
    }
}

#[test]
fn species_validation_accepts_electron_and_rejects_malformed_records() {
    let water = species("H2O", "H2O", &[("H", 2), ("O", 1)], 0);
    water.validate().unwrap();
    let mut ion = species("H+", "H", &[("H", 1)], 1);
    ion.structure = Some(StructureRef {
        kind: StructureKind::Smiles,
        value: "[H+]".to_owned(),
    });
    ion.validate().unwrap();
    electron().validate().unwrap();

    let mut empty = species("bad", "H2O", &[], 0);
    assert!(matches!(
        empty.validate().unwrap_err(),
        SpeciesError::EmptyComposition { .. }
    ));
    empty.composition.insert("H".to_owned(), 1);
    empty.class = SpeciesClass::Electron;
    assert!(matches!(
        empty.validate().unwrap_err(),
        SpeciesError::InvalidElectronCharge { .. }
    ));
    empty.charge = -1;
    assert!(matches!(
        empty.validate().unwrap_err(),
        SpeciesError::ElectronComposition { .. }
    ));
    let mut bad_structure = species("X", "X", &[("H", 1)], 0);
    bad_structure.class = SpeciesClass::Molecule;
    bad_structure.structure = Some(StructureRef {
        kind: StructureKind::Inchi,
        value: "   ".to_owned(),
    });
    assert!(matches!(
        bad_structure.validate().unwrap_err(),
        SpeciesError::EmptyStructure { .. }
    ));
}

#[test]
fn balances_combustion_ionic_and_electron_reactions_exactly() {
    let h2 = species("H2", "H2", &[("H", 2)], 0);
    let o2 = species("O2", "O2", &[("O", 2)], 0);
    let water = species("H2O", "H2O", &[("H", 2), ("O", 1)], 0);
    let list = vec![h2, o2, water];
    let balanced = balance_reaction(
        &list,
        &["H2".to_owned(), "O2".to_owned()],
        &["H2O".to_owned()],
    )
    .unwrap();
    assert_eq!(
        balanced
            .terms
            .iter()
            .map(|term| (term.species_index, term.coefficient))
            .collect::<Vec<_>>(),
        vec![(0, -2), (1, -1), (2, 2)]
    );

    let hplus = species("H+", "H", &[("H", 1)], 1);
    let ohminus = species("OH-", "OH", &[("O", 1), ("H", 1)], -1);
    let water = species("H2O", "H2O", &[("H", 2), ("O", 1)], 0);
    let list = vec![hplus, ohminus, water];
    let balanced = balance_reaction(
        &list,
        &["H+".to_owned(), "OH-".to_owned()],
        &["H2O".to_owned()],
    )
    .unwrap();
    assert_eq!(
        balanced
            .terms
            .iter()
            .map(|term| (term.species_index, term.coefficient))
            .collect::<Vec<_>>(),
        vec![(0, -1), (1, -1), (2, 1)]
    );

    let fe3 = species("Fe+3", "Fe", &[("Fe", 1)], 3);
    let fe2 = species("Fe+2", "Fe", &[("Fe", 1)], 2);
    let e = electron();
    let list = vec![fe3, fe2, e];
    let balanced = balance_reaction_indices(&list, &[0, 2], &[1]).unwrap();
    assert_eq!(
        balanced
            .terms
            .iter()
            .map(|term| (term.species_index, term.coefficient))
            .collect::<Vec<_>>(),
        vec![(0, -1), (1, 1), (2, -1)]
    );
}

#[test]
fn balancing_rejects_ambiguous_infeasible_and_invalid_requests() {
    let h2 = species("H2", "H2", &[("H", 2)], 0);
    let o2 = species("O2", "O2", &[("O", 2)], 0);
    let water = species("H2O", "H2O", &[("H", 2), ("O", 1)], 0);
    let h2o2 = species("H2O2", "H2O2", &[("H", 2), ("O", 2)], 0);
    let list = vec![h2.clone(), o2.clone(), water.clone(), h2o2.clone()];
    let ambiguous = balance_reaction(
        &list,
        &["H2".to_owned(), "O2".to_owned()],
        &["H2O".to_owned(), "H2O2".to_owned()],
    );
    assert!(matches!(
        ambiguous,
        Err(BalanceError::AmbiguousBalance { .. })
    ));

    // Reactant H2 -> products O2 + H2O has only a mixed-sign null vector.
    let infeasible = balance_reaction(
        &list[..3],
        &["H2".to_owned()],
        &["O2".to_owned(), "H2O".to_owned()],
    );
    assert!(matches!(
        infeasible,
        Err(BalanceError::InfeasibleSign { .. })
    ));

    let no_balance = balance_reaction(&list[..2], &["H2".to_owned()], &["O2".to_owned()]);
    assert_eq!(no_balance.unwrap_err(), BalanceError::NoBalanceExists);

    let unknown = balance_reaction(&list, &["missing".to_owned()], &["H2O".to_owned()]);
    assert!(matches!(unknown, Err(BalanceError::UnknownSpecies { .. })));
    let duplicate = balance_reaction_indices(&list, &[0, 0], &[2]);
    assert!(matches!(
        duplicate,
        Err(BalanceError::DuplicateSpecies { .. })
    ));
    let both = balance_reaction_indices(&list, &[2], &[2]);
    assert!(matches!(both, Err(BalanceError::SpeciesOnBothSides { .. })));
}

#[test]
fn stoichiometric_matrix_uses_products_positive_convention_and_conserves() {
    let a = species("A", "A", &[("C", 1)], 0);
    let b = species("B", "B", &[("C", 1)], 0);
    let c = species("C", "C2", &[("C", 2)], 0);
    let network = ReactionNetwork::new(
        vec![a, b, c],
        vec![
            reaction("A_to_B", &[(0, -1.0), (1, 1.0)]),
            reaction("2B_to_C", &[(1, -2.0), (2, 1.0)]),
        ],
    )
    .unwrap();
    let matrix = &network.stoichiometry;
    assert_eq!(matrix.dimensions(), (3, 2));
    assert_eq!(matrix.coefficient(0, 0), -1.0);
    assert_eq!(matrix.coefficient(1, 0), 1.0);
    assert_eq!(matrix.coefficient(1, 1), -2.0);
    assert_eq!(matrix.coefficient(2, 1), 1.0);
    let rates = matrix.net_production_rates(&[2.0, 0.5]).unwrap();
    assert_eq!(rates, vec![-2.0, 1.0, 0.5]);
    assert_eq!(network.species_index("B"), Some(1));
    assert_eq!(network.reaction_index("2B_to_C"), Some(1));
    assert!(
        network
            .conservation_checks()
            .iter()
            .all(|check| check.balanced)
    );

    let matrix = StoichiometricMatrix::from_reactions(1, &[reaction("bad", &[(0, -1.0)])]).unwrap();
    assert_eq!(matrix.dimensions(), (1, 1));
    assert!(matrix.net_production_rates(&[1.0, 1.0]).is_err());
    // The matrix has no implicit transpose: S[0,1] is zero for a one-column matrix.
    assert_eq!(matrix.coefficient(0, 0), -1.0);
    assert_eq!(matrix.coefficient(0, 1), 0.0);
    assert_eq!(CONSERVATION_TOLERANCE, 1.0e-8);
}

#[test]
fn network_and_conservation_checks_report_meaningful_diagnostics() {
    let a = species("A", "H2", &[("H", 2)], 0);
    let b = species("B", "O2", &[("O", 2)], 0);
    let unbalanced = reaction("unbalanced", &[(0, -1.0), (1, 1.0)]);
    let check =
        check_reaction_conservation(&[a.clone(), b.clone()], &unbalanced, CONSERVATION_TOLERANCE)
            .unwrap();
    assert!(!check.balanced);
    assert!(check.component_residuals["H"] != 0.0);
    assert!(check.component_residuals["O"] != 0.0);
    let error = ReactionNetwork::new(vec![a.clone(), b.clone()], vec![unbalanced]).unwrap_err();
    assert!(
        error
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, NetworkDiagnostic::UnbalancedReaction { .. }))
    );
    assert!(error.to_string().contains("not balanced"));

    let duplicate_species = ReactionNetwork::new(
        vec![a.clone(), a.clone()],
        vec![reaction("identity", &[(0, -1.0), (1, 1.0)])],
    )
    .unwrap_err();
    assert!(
        duplicate_species
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, NetworkDiagnostic::DuplicateSpeciesId { .. }))
    );

    let duplicate_reactions = ReactionNetwork::new(
        vec![species("X", "X", &[("C", 1)], 0)],
        vec![reaction("r", &[(0, -1.0)]), reaction("r", &[(0, -1.0)])],
    )
    .unwrap_err();
    assert!(
        duplicate_reactions
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic, NetworkDiagnostic::DuplicateReactionId { .. }))
    );

    let mut bad_metadata = reaction("metadata", &[(0, -1.0)]);
    bad_metadata.reversibility = Reversibility::Reversible;
    bad_metadata.conditions.temperature_range_k = Some((400.0, 300.0));
    bad_metadata.rate_law_ref = Some("  ".to_owned());
    bad_metadata.catalyst_indices = vec![9];
    let issues = bad_metadata.diagnostics(1);
    assert!(issues.len() >= 3, "{issues:?}");

    let duplicate_term = ReactionNetwork::new(
        vec![a, b],
        vec![reaction("duplicate_term", &[(0, -2.0), (0, 2.0)])],
    );
    assert!(
        duplicate_term.is_err(),
        "duplicate species term must be rejected"
    );
}
