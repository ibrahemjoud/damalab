//! Conservative element oxidation-state assignment from formula composition
//! and net charge.
//!
//! This helper is used only for oxidation-state change checks/warnings and
//! frozen-redox input validation. It is not a thermodynamic quantity and
//! never changes solver parameters. It applies standard fixed oxidation
//! states for common main-group/alkali/alkaline-earth/halogen/oxygen/hydrogen
//! environments, then solves for a single remaining variable element. Cases
//! with multiple unresolved variable elements return `None` rather than
//! guessing (with small, explicit sulfate/sulfide rules needed for common
//! PHREEQC species).

use std::collections::BTreeMap;

/// One element oxidation-state amount bucket in moles of element atoms.
#[derive(Debug, Clone, PartialEq)]
pub struct OxidationStateAmount {
    /// Average/assigned oxidation state (for example +2 or +3).
    pub state: f64,
    /// Moles of element atoms in this state.
    pub amount_mol: f64,
}

/// Add an amount (in moles of element atoms) to an oxidation-state bucket
/// list, merging states within `1e-6`.
pub fn add_oxidation_amount(buckets: &mut Vec<OxidationStateAmount>, state: f64, amount_mol: f64) {
    if !state.is_finite() || !amount_mol.is_finite() || amount_mol == 0.0 {
        return;
    }
    if let Some(existing) = buckets
        .iter_mut()
        .find(|bucket| (bucket.state - state).abs() <= 1.0e-6)
    {
        existing.amount_mol += amount_mol;
    } else {
        buckets.push(OxidationStateAmount { state, amount_mol });
    }
}

fn fixed_oxidation_state(element: &str) -> Option<f64> {
    match element {
        "H" => Some(1.0),
        "O" => Some(-2.0),
        "F" | "Cl" | "Br" | "I" => Some(-1.0),
        "Li" | "Na" | "K" | "Rb" | "Cs" => Some(1.0),
        "Be" | "Mg" | "Ca" | "Sr" | "Ba" | "Ra" => Some(2.0),
        "B" | "Al" | "Ga" | "In" => Some(3.0),
        "Si" => Some(4.0),
        "Zn" | "Cd" => Some(2.0),
        "Ag" => Some(1.0),
        _ => None,
    }
}

/// Assign average oxidation states for every element in a formula
/// composition with the given net charge.
///
/// Returns `None` if the formula cannot be resolved conservatively (for
/// example multiple unresolved variable elements or inconsistent charge).
#[must_use]
pub fn element_oxidation_states(
    composition: &BTreeMap<String, u32>,
    charge: i32,
) -> Option<BTreeMap<String, f64>> {
    if composition.is_empty() {
        return None;
    }
    if composition.len() == 1 {
        let (element, count) = composition.iter().next()?;
        if *count == 0 {
            return None;
        }
        let state = f64::from(charge) / f64::from(*count);
        let mut result = BTreeMap::new();
        result.insert(element.clone(), state);
        return Some(result);
    }

    let mut result: BTreeMap<String, f64> = BTreeMap::new();
    let mut variable: Vec<(String, u32)> = Vec::new();
    for (element, count) in composition {
        if *count == 0 {
            return None;
        }
        if let Some(state) = fixed_oxidation_state(element) {
            result.insert(element.clone(), state);
        } else {
            variable.push((element.clone(), *count));
        }
    }

    // Common oxyanion rule: resolve sulfur first when oxygen is present so
    // compounds such as CuSO4 leave a single remaining metal variable.
    if variable.iter().any(|(element, _)| element == "S")
        && let Some(&oxygen_count) = composition.get("O")
    {
        let sulfur_count = *composition.get("S")?;
        let sulfur_state = if oxygen_count >= 4 * sulfur_count {
            6.0
        } else if oxygen_count >= 2 * sulfur_count {
            4.0
        } else {
            return None;
        };
        result.insert("S".to_owned(), sulfur_state);
        variable.retain(|(element, _)| element != "S");
    } else if variable.iter().any(|(element, _)| element == "S") && composition.contains_key("H") {
        // Hydrosulfide/sulfide species with hydrogen (H2S, HS-, M(HS)n).
        result.insert("S".to_owned(), -2.0);
        variable.retain(|(element, _)| element != "S");
    }

    let fixed_sum: f64 = composition
        .iter()
        .filter_map(|(element, count)| result.get(element).map(|state| state * f64::from(*count)))
        .sum();

    match variable.as_slice() {
        [] => {
            if (fixed_sum - f64::from(charge)).abs() > 1.0e-8 {
                return None;
            }
        }
        [(element, count)] => {
            let state = (f64::from(charge) - fixed_sum) / f64::from(*count);
            if !state.is_finite() {
                return None;
            }
            result.insert(element.clone(), state);
        }
        _ => return None,
    }

    let sum: f64 = composition
        .iter()
        .filter_map(|(element, count)| result.get(element).map(|state| state * f64::from(*count)))
        .sum();
    if (sum - f64::from(charge)).abs() > 1.0e-6 {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn states(items: &[(&str, u32)], charge: i32) -> Option<BTreeMap<String, f64>> {
        let composition: BTreeMap<String, u32> = items
            .iter()
            .map(|(element, count)| ((*element).to_owned(), *count))
            .collect();
        element_oxidation_states(&composition, charge)
    }

    #[test]
    fn assigns_common_ferric_ferrous_copper_and_sulfate_states() {
        assert_eq!(states(&[("Fe", 1), ("Cl", 3)], 0).unwrap()["Fe"], 3.0);
        assert_eq!(states(&[("Fe", 1), ("Cl", 2)], 0).unwrap()["Fe"], 2.0);
        assert_eq!(states(&[("Fe", 1)], 3).unwrap()["Fe"], 3.0);
        assert_eq!(states(&[("Fe", 1)], 2).unwrap()["Fe"], 2.0);
        let sulfate = states(&[("Cu", 1), ("S", 1), ("O", 4)], 0).unwrap();
        assert_eq!(sulfate["Cu"], 2.0);
        assert_eq!(sulfate["S"], 6.0);
        let bisulfate = states(&[("H", 1), ("S", 1), ("O", 4)], -1).unwrap();
        assert_eq!(bisulfate["S"], 6.0);
        let sulfide = states(&[("H", 2), ("S", 1)], 0).unwrap();
        assert_eq!(sulfide["S"], -2.0);
    }

    #[test]
    fn assigns_water_and_hydrolysis_species() {
        let water = states(&[("H", 2), ("O", 1)], 0).unwrap();
        assert_eq!(water["H"], 1.0);
        assert_eq!(water["O"], -2.0);
        assert_eq!(states(&[("O", 2)], 0).unwrap()["O"], 0.0);
        assert_eq!(
            states(&[("Fe", 1), ("O", 1), ("H", 1)], 2).unwrap()["Fe"],
            3.0
        );
        assert_eq!(
            states(&[("Fe", 1), ("O", 1), ("H", 1)], 1).unwrap()["Fe"],
            2.0
        );
        assert_eq!(
            states(&[("Fe", 1), ("O", 3), ("H", 3)], 0).unwrap()["Fe"],
            3.0
        );
        assert_eq!(
            states(&[("Fe", 1), ("O", 3), ("H", 3)], -1).unwrap()["Fe"],
            2.0
        );
    }

    #[test]
    fn returns_none_for_unresolved_mixed_variables() {
        assert!(states(&[("Fe", 1), ("P", 1), ("H", 2), ("O", 4)], 2).is_none());
        assert!(states(&[("H", 2), ("O", 2)], 0).is_none());
    }
}
