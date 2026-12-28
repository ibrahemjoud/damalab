//! Ideal-gas / pure-condensed chemical equilibrium at fixed temperature and
//! pressure using element potentials and an active set of pure condensed
//! phases.
//!
//! The minimisation uses NASA-style nine-coefficient standard Gibbs
//! polynomials for each species. Gas species form an ideal mixture; pure
//! condensed species have unit activity. A charge constraint is included when
//! charged gas species are present. Equilibrium is solved by damped Newton in
//! element potentials, total gas moles and active condensed amounts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::accuracy::AccuracyLabel;
use crate::equilibrium::{ActivityError, EquilibriumError};
use crate::units::STANDARD_PRESSURE_PA;

/// One NASA-9 polynomial interval for a species standard Gibbs function.
#[derive(Debug, Clone, PartialEq)]
pub struct GasGibbsInterval {
    /// Inclusive lower temperature in kelvin.
    pub temperature_low_k: f64,
    /// Inclusive upper temperature in kelvin.
    pub temperature_high_k: f64,
    /// Nine NASA coefficients (`a1..a7`, `b1`, `b2`).
    pub coefficients: Vec<f64>,
}

/// One species in an ideal-gas / pure-condensed model.
#[derive(Debug, Clone, PartialEq)]
pub struct GasCondensedSpecies {
    /// Stable identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Elemental formula.
    pub formula: String,
    /// Charge in elementary-charge units.
    pub charge: i32,
    /// Element counts per formula unit (empty for the electron).
    pub composition: BTreeMap<String, u32>,
    /// True for a gas species; false for a pure condensed phase.
    pub is_gas: bool,
    /// Standard Gibbs polynomial intervals.
    pub intervals: Vec<GasGibbsInterval>,
    /// Weakest accuracy label of this record.
    pub accuracy: AccuracyLabel,
}

/// Validated ideal-gas/pure-condensed equilibrium model.
#[derive(Debug, Clone, PartialEq)]
pub struct GasCondensedModel {
    /// Model identifier.
    pub id: String,
    /// Human-readable model name.
    pub name: String,
    /// All gas and pure-condensed species.
    pub species: Vec<GasCondensedSpecies>,
    /// Standard-state note.
    pub standard_state_note: String,
    /// Model accuracy.
    pub accuracy: AccuracyLabel,
}

/// Error returned by the gas/condensed solver.
#[derive(Debug, Clone, PartialEq)]
pub enum GasEquilibriumError {
    /// Invalid model.
    InvalidModel(String),
    /// Invalid input.
    InvalidInput(String),
    /// Numerical failure or non-convergence.
    Numerical(String),
    /// Species thermodynamic evaluation failure.
    Thermo(String),
}

impl fmt::Display for GasEquilibriumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidModel(message) => write!(f, "invalid gas/condensed model: {message}"),
            Self::InvalidInput(message) => write!(f, "invalid gas/condensed input: {message}"),
            Self::Numerical(message) => write!(f, "gas/condensed numerical error: {message}"),
            Self::Thermo(message) => write!(f, "thermodynamic evaluation error: {message}"),
        }
    }
}

impl std::error::Error for GasEquilibriumError {}

impl From<ActivityError> for GasEquilibriumError {
    fn from(error: ActivityError) -> Self {
        Self::Thermo(error.to_string())
    }
}

impl From<EquilibriumError> for GasEquilibriumError {
    fn from(error: EquilibriumError) -> Self {
        Self::Thermo(error.to_string())
    }
}

/// Evaluate `g(T)/(R T) = h/(R T) - s/R` for one NASA-9 interval set.
pub fn standard_g_over_rt(
    intervals: &[GasGibbsInterval],
    temperature_k: f64,
) -> Result<f64, GasEquilibriumError> {
    let interval = intervals
        .iter()
        .find(|interval| {
            temperature_k >= interval.temperature_low_k - 1.0e-9
                && temperature_k <= interval.temperature_high_k + 1.0e-9
        })
        .ok_or_else(|| {
            GasEquilibriumError::Thermo(format!(
                "temperature {temperature_k} K is outside the species NASA polynomial intervals"
            ))
        })?;
    if interval.coefficients.len() != 9 {
        return Err(GasEquilibriumError::Thermo(
            "NASA interval must contain nine coefficients".to_owned(),
        ));
    }
    let c = &interval.coefficients;
    let (a1, a2, a3, a4, a5, a6, a7, b1, b2) =
        (c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7], c[8]);
    let t = temperature_k;
    let h_over_rt = -a1 / (t * t)
        + a2 * t.ln() / t
        + a3
        + a4 * t / 2.0
        + a5 * t * t / 3.0
        + a6 * t * t * t / 4.0
        + a7 * t * t * t * t / 5.0
        + b1 / t;
    let s_over_r = -a1 / (2.0 * t * t) - a2 / t
        + a3 * t.ln()
        + a4 * t
        + a5 * t * t / 2.0
        + a6 * t * t * t / 3.0
        + a7 * t * t * t * t / 4.0
        + b2;
    Ok(h_over_rt - s_over_r)
}

/// Input for one gas/condensed equilibrium calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct GasEquilibriumInput {
    /// Temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal.
    pub pressure_pa: f64,
    /// Element totals in moles, keyed by element symbol.
    pub element_totals_mol: BTreeMap<String, f64>,
}

/// One gas species result.
#[derive(Debug, Clone, PartialEq)]
pub struct GasSpeciesResult {
    /// Species identifier.
    pub id: String,
    /// Species name.
    pub name: String,
    /// Formula.
    pub formula: String,
    /// Charge.
    pub charge: i32,
    /// Amount in moles.
    pub amount_mol: f64,
    /// Gas mole fraction.
    pub mole_fraction: f64,
    /// Partial pressure in pascal.
    pub partial_pressure_pa: f64,
}

/// One condensed phase result.
#[derive(Debug, Clone, PartialEq)]
pub struct CondensedPhaseResult {
    /// Species identifier.
    pub id: String,
    /// Species name.
    pub name: String,
    /// Formula.
    pub formula: String,
    /// Amount in moles.
    pub amount_mol: f64,
    /// True when the phase is present at equilibrium.
    pub present: bool,
}

/// Gas/condensed equilibrium result.
#[derive(Debug, Clone, PartialEq)]
pub struct GasEquilibriumSolution {
    /// Temperature in K.
    pub temperature_k: f64,
    /// Pressure in Pa.
    pub pressure_pa: f64,
    /// Gas species results.
    pub gas_species: Vec<GasSpeciesResult>,
    /// Condensed species results.
    pub condensed_phases: Vec<CondensedPhaseResult>,
    /// Element balances for positive input elements.
    pub element_residuals: BTreeMap<String, f64>,
    /// Maximum mass-action/element-potential residual.
    pub max_potential_residual: f64,
    /// Maximum scaled element balance residual.
    pub max_balance_residual: f64,
    /// Net charge in moles of elementary charge (zero when neutral only).
    pub charge_balance_mol: f64,
    /// Newton iterations.
    pub iterations: usize,
    /// Active-set changes.
    pub active_set_iterations: usize,
    /// Method description.
    pub method: &'static str,
    /// Standard-state note.
    pub standard_state_note: String,
    /// Accuracy label inherited from model.
    pub accuracy: AccuracyLabel,
    /// Warnings.
    pub warnings: Vec<String>,
}

const MAX_NEWTON_ITERATIONS: usize = 150;
const MAX_ACTIVE_SET_ITERATIONS: usize = 60;

#[allow(clippy::needless_range_loop)]
fn solve_linear(matrix: &mut [Vec<f64>], rhs: &mut [f64]) -> Result<Vec<f64>, String> {
    let n = matrix.len();
    if n == 0 || matrix.iter().any(|row| row.len() != n) || rhs.len() != n {
        return Err("linear system dimensions are inconsistent".to_owned());
    }
    let scale = matrix
        .iter()
        .flat_map(|row| row.iter())
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    if !scale.is_finite() || scale == 0.0 {
        return Err("zero linear system".to_owned());
    }
    for col in 0..n {
        let mut pivot_row = col;
        let mut pivot_abs = matrix[col][col].abs();
        for row_index in (col + 1)..n {
            let candidate = matrix[row_index][col].abs();
            if candidate > pivot_abs {
                pivot_abs = candidate;
                pivot_row = row_index;
            }
        }
        if pivot_abs <= 1.0e-14 * scale {
            return Err(format!("singular pivot at column {col}"));
        }
        if pivot_row != col {
            matrix.swap(col, pivot_row);
            rhs.swap(col, pivot_row);
        }
        let pivot = matrix[col][col];
        for row_index in (col + 1)..n {
            let factor = matrix[row_index][col] / pivot;
            if factor != 0.0 {
                matrix[row_index][col] = 0.0;
                for c in (col + 1)..n {
                    matrix[row_index][c] -= factor * matrix[col][c];
                }
                rhs[row_index] -= factor * rhs[col];
            }
        }
    }
    let mut solution = vec![0.0; n];
    for row_index in (0..n).rev() {
        let mut value = rhs[row_index];
        for c in (row_index + 1)..n {
            value -= matrix[row_index][c] * solution[c];
        }
        let pivot = matrix[row_index][row_index];
        if !pivot.is_finite() || pivot.abs() < 1.0e-300 {
            return Err("singular back-substitution pivot".to_owned());
        }
        solution[row_index] = value / pivot;
        if !solution[row_index].is_finite() {
            return Err("non-finite linear solution".to_owned());
        }
    }
    Ok(solution)
}

fn logsumexp(values: &[f64]) -> f64 {
    let Some(max) = values.iter().copied().reduce(f64::max) else {
        return f64::NEG_INFINITY;
    };
    if !max.is_finite() {
        return max;
    }
    let sum: f64 = values.iter().map(|value| (value - max).exp()).sum();
    max + sum.ln()
}

#[allow(clippy::needless_range_loop)]
fn initial_element_potentials(
    gas_coeff: &[Vec<f64>],
    gas_g: &[f64],
    condensed_coeff: &[Vec<f64>],
    condensed_g: &[f64],
    ln_pressure_ratio: f64,
) -> Option<Vec<f64>> {
    let m = gas_coeff.first()?.len();
    if m == 0 {
        return None;
    }
    let mut coeffs: Vec<Vec<f64>> = Vec::new();
    let mut rhs_values: Vec<f64> = Vec::new();
    let mut sort_keys: Vec<(usize, f64, f64)> = Vec::new();
    for (index, (coeff, g)) in gas_coeff.iter().zip(gas_g.iter()).enumerate() {
        let atoms: f64 = coeff.iter().map(|value| value.abs()).sum::<f64>().max(1.0);
        let nonzero = coeff.iter().filter(|value| value.abs() > 0.0).count();
        coeffs.push(coeff.clone());
        rhs_values.push(g + ln_pressure_ratio);
        sort_keys.push((index, nonzero as f64 + g.abs() * 0.0, g / atoms));
    }
    for (offset, (coeff, g)) in condensed_coeff.iter().zip(condensed_g.iter()).enumerate() {
        let atoms: f64 = coeff.iter().map(|value| value.abs()).sum::<f64>().max(1.0);
        let nonzero = coeff.iter().filter(|value| value.abs() > 0.0).count();
        coeffs.push(coeff.clone());
        rhs_values.push(*g);
        sort_keys.push((gas_coeff.len() + offset, nonzero as f64, g / atoms));
    }
    // Prefer single-element species and the lowest standard Gibbs energy per
    // atom (the stable elemental reference state), then greedy rank fill.
    let mut order: Vec<usize> = (0..coeffs.len()).collect();
    order.sort_by(|a, b| {
        let key = |index: usize| {
            let coeff = &coeffs[index];
            let nonzero = coeff.iter().filter(|value| value.abs() > 0.0).count();
            let atoms: f64 = coeff.iter().map(|value| value.abs()).sum::<f64>().max(1.0);
            let _ = sort_keys[index];
            (nonzero, rhs_values[index] / atoms)
        };
        let (na, ga) = key(*a);
        let (nb, gb) = key(*b);
        na.cmp(&nb)
            .then_with(|| ga.partial_cmp(&gb).unwrap_or(std::cmp::Ordering::Equal))
    });
    let rank_of = |rows: &[Vec<f64>]| -> usize {
        if rows.is_empty() {
            return 0;
        }
        let mut work = rows.to_vec();
        let cols = work[0].len();
        let mut rank = 0usize;
        for col in 0..cols {
            let mut pivot = rank;
            let mut best = 0.0_f64;
            for (r, row) in work.iter().enumerate().skip(rank) {
                if row[col].abs() > best {
                    best = row[col].abs();
                    pivot = r;
                }
            }
            if best <= 1.0e-9 {
                continue;
            }
            work.swap(rank, pivot);
            let pv = work[rank][col];
            for r in (rank + 1)..work.len() {
                let factor = work[r][col] / pv;
                if factor != 0.0 {
                    for c in col..cols {
                        work[r][c] -= factor * work[rank][c];
                    }
                }
            }
            rank += 1;
            if rank == cols {
                break;
            }
        }
        rank
    };
    let mut selected: Vec<usize> = Vec::new();
    let mut basis_rows: Vec<Vec<f64>> = Vec::new();
    for index in order {
        let mut trial = basis_rows.clone();
        trial.push(coeffs[index].clone());
        if rank_of(&trial) > basis_rows.len() {
            basis_rows.push(coeffs[index].clone());
            selected.push(index);
            if selected.len() == m {
                break;
            }
        }
    }
    if selected.len() < m {
        return None;
    }
    let mut matrix = vec![vec![0.0; m]; m];
    let mut rhs = vec![0.0; m];
    for (row, &index) in selected.iter().enumerate() {
        for col in 0..m {
            matrix[row][col] = coeffs[index][col];
        }
        rhs[row] = rhs_values[index];
    }
    solve_linear(&mut matrix, &mut rhs).ok()
}

type EvalResult = (Vec<f64>, Vec<f64>, Vec<Vec<f64>>, Vec<f64>, f64);

impl GasCondensedModel {
    /// Construct and validate a gas/condensed model.
    pub fn new(
        id: String,
        name: String,
        species: Vec<GasCondensedSpecies>,
        standard_state_note: String,
        accuracy: AccuracyLabel,
    ) -> Result<Self, GasEquilibriumError> {
        if id.trim().is_empty() || name.trim().is_empty() {
            return Err(GasEquilibriumError::InvalidModel(
                "model id and name must not be empty".to_owned(),
            ));
        }
        if standard_state_note.trim().is_empty() {
            return Err(GasEquilibriumError::InvalidModel(
                "standard-state note must not be empty".to_owned(),
            ));
        }
        if species.is_empty() {
            return Err(GasEquilibriumError::InvalidModel(
                "model has no species".to_owned(),
            ));
        }
        let mut seen = BTreeSet::new();
        for item in &species {
            if item.id.trim().is_empty() || !seen.insert(item.id.as_str()) {
                return Err(GasEquilibriumError::InvalidModel(format!(
                    "empty or duplicate species id `{}`",
                    item.id
                )));
            }
            if item.intervals.is_empty() {
                return Err(GasEquilibriumError::InvalidModel(format!(
                    "species `{}` has no thermodynamic intervals",
                    item.id
                )));
            }
            if item.composition.is_empty() && !(item.charge == -1 && item.formula == "e") {
                return Err(GasEquilibriumError::InvalidModel(format!(
                    "species `{}` has empty composition and is not an electron",
                    item.id
                )));
            }
            for interval in &item.intervals {
                if interval.coefficients.len() != 9
                    || interval.coefficients.iter().any(|value| !value.is_finite())
                    || !interval.temperature_low_k.is_finite()
                    || !interval.temperature_high_k.is_finite()
                    || interval.temperature_low_k <= 0.0
                    || interval.temperature_high_k < interval.temperature_low_k
                {
                    return Err(GasEquilibriumError::InvalidModel(format!(
                        "species `{}` has an invalid NASA interval",
                        item.id
                    )));
                }
            }
        }
        Ok(Self {
            id,
            name,
            species,
            standard_state_note,
            accuracy,
        })
    }

    /// Solve the equilibrium for the given input.
    #[allow(unused_assignments)]
    pub fn solve(
        &self,
        input: &GasEquilibriumInput,
    ) -> Result<GasEquilibriumSolution, GasEquilibriumError> {
        if !input.temperature_k.is_finite() || input.temperature_k <= 0.0 {
            return Err(GasEquilibriumError::InvalidInput(
                "temperature must be finite and positive".to_owned(),
            ));
        }
        if !input.pressure_pa.is_finite() || input.pressure_pa <= 0.0 {
            return Err(GasEquilibriumError::InvalidInput(
                "pressure must be finite and positive".to_owned(),
            ));
        }
        if input.element_totals_mol.is_empty()
            || input
                .element_totals_mol
                .values()
                .any(|value| !value.is_finite() || *value < 0.0)
        {
            return Err(GasEquilibriumError::InvalidInput(
                "element totals must be finite, non-negative and non-empty".to_owned(),
            ));
        }
        let positive_elements: BTreeSet<&str> = input
            .element_totals_mol
            .iter()
            .filter(|(_, amount)| **amount > 0.0)
            .map(|(element, _)| element.as_str())
            .collect();
        if positive_elements.is_empty() {
            return Err(GasEquilibriumError::InvalidInput(
                "at least one positive element total is required".to_owned(),
            ));
        }
        // Activate species whose elements are all in positive input.
        let active_species: Vec<usize> = self
            .species
            .iter()
            .enumerate()
            .filter(|(_, species)| {
                let composition_ok = if species.composition.is_empty() {
                    species.charge == -1 && species.formula == "e"
                } else {
                    species
                        .composition
                        .keys()
                        .all(|element| positive_elements.contains(element.as_str()))
                };
                let temperature_ok = species.intervals.iter().any(|interval| {
                    input.temperature_k >= interval.temperature_low_k - 1.0e-9
                        && input.temperature_k <= interval.temperature_high_k + 1.0e-9
                });
                composition_ok && temperature_ok
            })
            .map(|(index, _)| index)
            .collect();
        if active_species.is_empty() {
            return Err(GasEquilibriumError::InvalidInput(
                "no species match the selected elements".to_owned(),
            ));
        }
        let gas_indices: Vec<usize> = active_species
            .iter()
            .copied()
            .filter(|index| self.species[*index].is_gas)
            .collect();
        let condensed_indices: Vec<usize> = active_species
            .iter()
            .copied()
            .filter(|index| !self.species[*index].is_gas)
            .collect();
        if gas_indices.is_empty() {
            return Err(GasEquilibriumError::InvalidModel(
                "gas phase has no active gas species for the selected elements".to_owned(),
            ));
        }
        // Verify every positive input element appears in at least one gas species.
        for element in &positive_elements {
            if !gas_indices.iter().any(|index| {
                self.species[*index]
                    .composition
                    .get(*element)
                    .copied()
                    .unwrap_or(0)
                    > 0
            }) {
                return Err(GasEquilibriumError::InvalidModel(format!(
                    "element `{element}` has no active gas species; gas/condensed solver requires a gas carrier"
                )));
            }
        }
        let has_charge = active_species
            .iter()
            .any(|index| self.species[*index].charge != 0);
        let mut constraint_elements: Vec<String> = positive_elements
            .iter()
            .map(|element| (*element).to_owned())
            .collect();
        constraint_elements.sort();
        let charge_row = constraint_elements.len();
        if has_charge {
            constraint_elements.push("__charge__".to_owned());
        }
        let constraint_count = constraint_elements.len();
        let composition_coefficient = |species_index: usize, row: usize| -> f64 {
            if has_charge && row == charge_row {
                f64::from(self.species[species_index].charge)
            } else {
                f64::from(
                    self.species[species_index]
                        .composition
                        .get(&constraint_elements[row])
                        .copied()
                        .unwrap_or(0),
                )
            }
        };
        // Evaluate standard dimensionless Gibbs functions.
        let mut g_over_rt = vec![0.0; self.species.len()];
        for &index in &active_species {
            let species = &self.species[index];
            g_over_rt[index] = standard_g_over_rt(&species.intervals, input.temperature_k)
                .map_err(|error| {
                    GasEquilibriumError::Thermo(format!("species `{}`: {error}", species.id))
                })?;
        }
        let ln_pressure_ratio = (input.pressure_pa / STANDARD_PRESSURE_PA).ln();
        let gas_coeff: Vec<Vec<f64>> = gas_indices
            .iter()
            .map(|index| {
                (0..constraint_count)
                    .map(|row| composition_coefficient(*index, row))
                    .collect()
            })
            .collect();
        let gas_g: Vec<f64> = gas_indices.iter().map(|index| g_over_rt[*index]).collect();
        let condensed_coeff: Vec<Vec<f64>> = condensed_indices
            .iter()
            .map(|index| {
                (0..constraint_count)
                    .map(|row| composition_coefficient(*index, row))
                    .collect()
            })
            .collect();
        let condensed_g: Vec<f64> = condensed_indices
            .iter()
            .map(|index| g_over_rt[*index])
            .collect();
        let scaled_rhs: Vec<f64> = (0..constraint_count)
            .map(|row| {
                if has_charge && row == charge_row {
                    0.0
                } else {
                    input
                        .element_totals_mol
                        .get(&constraint_elements[row])
                        .copied()
                        .unwrap_or(0.0)
                }
            })
            .collect();

        let initial_lambda = initial_element_potentials(
            &gas_coeff,
            &gas_g,
            &condensed_coeff,
            &condensed_g,
            ln_pressure_ratio,
        )
        .unwrap_or_else(|| vec![0.0; constraint_count]);
        let mut active_condensed: Vec<usize> = Vec::new();
        let mut total_iterations = 0usize;
        let mut active_set_iterations = 0usize;
        let mut final_weights = vec![0.0; gas_indices.len()];
        let mut final_gas_total = 0.0;
        let mut final_condensed_amounts: BTreeMap<usize, f64> = BTreeMap::new();
        let mut final_lambda: Vec<f64> = vec![0.0; constraint_count];
        loop {
            let evaluate = |lambda: &[f64],
                            gas_total: f64,
                            condensed_amounts: &[f64],
                            with_jacobian: bool|
             -> Result<EvalResult, GasEquilibriumError> {
                let z: Vec<f64> = (0..gas_indices.len())
                    .map(|i| {
                        let mut value = -gas_g[i] - ln_pressure_ratio;
                        for row in 0..constraint_count {
                            value += gas_coeff[i][row] * lambda[row];
                        }
                        value
                    })
                    .collect();
                let lse = logsumexp(&z);
                let weights: Vec<f64> = z.iter().map(|value| (value - lse).exp()).collect();
                let mean: Vec<f64> = (0..constraint_count)
                    .map(|row| {
                        gas_coeff
                            .iter()
                            .zip(weights.iter())
                            .map(|(coeff, weight)| coeff[row] * weight)
                            .sum()
                    })
                    .collect();
                let unknown_count = constraint_count + 1 + active_condensed.len();
                let equation_count = constraint_count + 1 + active_condensed.len();
                let mut residual = vec![0.0; equation_count];
                residual[0] = lse;
                for (p, &condensed_local) in active_condensed.iter().enumerate() {
                    residual[1 + p] = (0..constraint_count)
                        .map(|row| condensed_coeff[condensed_local][row] * lambda[row])
                        .sum::<f64>()
                        - condensed_g[condensed_local];
                }
                for row in 0..constraint_count {
                    let gas_part: f64 = (0..gas_indices.len())
                        .map(|i| weights[i] * gas_coeff[i][row])
                        .sum::<f64>()
                        * gas_total;
                    let condensed_part: f64 = active_condensed
                        .iter()
                        .enumerate()
                        .map(|(p, &local)| condensed_coeff[local][row] * condensed_amounts[p])
                        .sum();
                    let target = scaled_rhs[row];
                    residual[1 + active_condensed.len() + row] = gas_part + condensed_part - target;
                }
                let mut jacobian = Vec::new();
                if with_jacobian {
                    let mut matrix = vec![vec![0.0; unknown_count]; equation_count];
                    // d lse / d lambda
                    matrix[0][..constraint_count].copy_from_slice(&mean[..constraint_count]);
                    // condensed equilibrium rows
                    for (p, &local) in active_condensed.iter().enumerate() {
                        for row in 0..constraint_count {
                            matrix[1 + p][row] = condensed_coeff[local][row];
                        }
                    }
                    // element balance rows
                    let row_base = 1 + active_condensed.len();
                    for row in 0..constraint_count {
                        for col in 0..constraint_count {
                            let covariance: f64 = (0..gas_indices.len())
                                .map(|i| {
                                    weights[i] * gas_coeff[i][row] * (gas_coeff[i][col] - mean[col])
                                })
                                .sum();
                            matrix[row_base + row][col] = gas_total * covariance;
                        }
                        matrix[row_base + row][constraint_count] = mean[row];
                        for (p, &local) in active_condensed.iter().enumerate() {
                            matrix[row_base + row][constraint_count + 1 + p] =
                                condensed_coeff[local][row];
                        }
                    }
                    jacobian = matrix;
                }
                Ok((residual, weights, jacobian, mean, lse))
            };
            // Initial guess for this active set.
            let mut lambda: Vec<f64> = if final_lambda
                .iter()
                .any(|value| value.is_finite() && *value != 0.0)
            {
                final_lambda.clone()
            } else {
                initial_lambda.clone()
            };
            let total_elements: f64 = input.element_totals_mol.values().sum();
            let mut gas_total = (total_elements / 2.0).max(1.0e-8);
            let mut condensed_amounts: Vec<f64> = active_condensed
                .iter()
                .map(|&local| {
                    let limiting = condensed_coeff[local]
                        .iter()
                        .enumerate()
                        .filter(|(row, _)| !(has_charge && *row == charge_row))
                        .map(|(row, coeff)| {
                            if *coeff > 0.0 {
                                scaled_rhs[row] / coeff
                            } else {
                                f64::INFINITY
                            }
                        })
                        .fold(f64::INFINITY, f64::min);
                    if limiting.is_finite() {
                        (0.2 * limiting).max(1.0e-12)
                    } else {
                        1.0e-8
                    }
                })
                .collect();
            let mut converged = false;
            let mut iterations = 0usize;
            let mut last_residual = Vec::new();
            let mut last_weights = vec![0.0; gas_indices.len()];
            for iteration in 0..MAX_NEWTON_ITERATIONS {
                iterations = iteration;
                let (residual, weights, jacobian, _mean, _) =
                    evaluate(&lambda, gas_total, &condensed_amounts, true)?;
                last_residual = residual.clone();
                last_weights = weights.clone();
                let norm = residual
                    .iter()
                    .map(|value| value * value)
                    .sum::<f64>()
                    .sqrt();
                if norm <= 1.0e-10 * (1.0 + total_elements) || norm < 1.0e-12 {
                    converged = true;
                    break;
                }
                let mut matrix = jacobian;
                let mut rhs: Vec<f64> = residual.iter().map(|value| -value).collect();
                let delta = solve_linear(&mut matrix, &mut rhs).map_err(|message| {
                    GasEquilibriumError::Numerical(format!(
                        "iteration {iteration}: Newton linear solve failed: {message}"
                    ))
                })?;
                let mut step = 1.0;
                let mut accepted = false;
                for _ in 0..50 {
                    let candidate_lambda: Vec<f64> = lambda
                        .iter()
                        .zip(delta.iter().take(constraint_count))
                        .map(|(value, change)| value + step * change)
                        .collect();
                    let candidate_gas_total = gas_total + step * delta[constraint_count];
                    let candidate_condensed: Vec<f64> = condensed_amounts
                        .iter()
                        .enumerate()
                        .map(|(p, value)| value + step * delta[constraint_count + 1 + p])
                        .collect();
                    if candidate_gas_total <= 1.0e-18
                        || candidate_lambda.iter().any(|value| !value.is_finite())
                        || candidate_condensed.iter().any(|value| !value.is_finite())
                    {
                        step *= 0.5;
                        continue;
                    }
                    let (trial, _, _, _, _) = evaluate(
                        &candidate_lambda,
                        candidate_gas_total,
                        &candidate_condensed,
                        false,
                    )?;
                    let trial_norm = trial.iter().map(|value| value * value).sum::<f64>().sqrt();
                    if trial_norm.is_finite() && trial_norm < norm * (1.0 - 1.0e-4 * step) {
                        lambda = candidate_lambda;
                        gas_total = candidate_gas_total;
                        condensed_amounts = candidate_condensed;
                        accepted = true;
                        break;
                    }
                    step *= 0.5;
                }
                if !accepted {
                    return Err(GasEquilibriumError::Numerical(format!(
                        "Newton line search failed at iteration {iteration}; residual norm {norm:.3e}"
                    )));
                }
            }
            if !converged {
                return Err(GasEquilibriumError::Numerical(format!(
                    "gas/condensed Newton solver did not converge in {MAX_NEWTON_ITERATIONS} iterations"
                )));
            }
            total_iterations += iterations;
            final_lambda = lambda;
            final_gas_total = gas_total;
            final_weights = last_weights;
            final_condensed_amounts = active_condensed
                .iter()
                .enumerate()
                .map(|(p, &local)| (local, condensed_amounts[p]))
                .collect();
            let _ = last_residual;
            // Remove active condensed phases that collapsed to zero/negative.
            if let Some(pos) = active_condensed
                .iter()
                .enumerate()
                .find_map(|(pos, &local)| {
                    final_condensed_amounts
                        .get(&local)
                        .copied()
                        .filter(|amount| *amount <= 1.0e-12)
                        .map(|_| pos)
                })
            {
                active_condensed.remove(pos);
                active_set_iterations += 1;
                if active_set_iterations > MAX_ACTIVE_SET_ITERATIONS {
                    return Err(GasEquilibriumError::Numerical(
                        "condensed active set exceeded iteration limit".to_owned(),
                    ));
                }
                continue;
            }
            // Check for a supersaturated absent condensed phase.
            let mut best_addition: Option<(usize, f64)> = None;
            for local in 0..condensed_indices.len() {
                if active_condensed.contains(&local) {
                    continue;
                }
                let value: f64 = (0..constraint_count)
                    .map(|row| condensed_coeff[local][row] * final_lambda[row])
                    .sum::<f64>()
                    - condensed_g[local];
                if value > 1.0e-10 && best_addition.is_none_or(|(_, best)| value > best) {
                    best_addition = Some((local, value));
                }
            }
            if let Some((local, _)) = best_addition {
                active_condensed.push(local);
                active_set_iterations += 1;
                if active_set_iterations > MAX_ACTIVE_SET_ITERATIONS {
                    return Err(GasEquilibriumError::Numerical(
                        "condensed active set exceeded iteration limit".to_owned(),
                    ));
                }
                continue;
            }
            break;
        }
        // Build results and residual diagnostics.
        let mut gas_species = Vec::with_capacity(gas_indices.len());
        let mut charge_balance = 0.0;
        for (i, &index) in gas_indices.iter().enumerate() {
            let species = &self.species[index];
            let fraction = final_weights[i];
            let amount = final_gas_total * fraction;
            charge_balance += amount * f64::from(species.charge);
            gas_species.push(GasSpeciesResult {
                id: species.id.clone(),
                name: species.name.clone(),
                formula: species.formula.clone(),
                charge: species.charge,
                amount_mol: amount,
                mole_fraction: fraction,
                partial_pressure_pa: fraction * input.pressure_pa,
            });
        }
        let mut condensed_phases = Vec::with_capacity(condensed_indices.len());
        for (local, &index) in condensed_indices.iter().enumerate() {
            let species = &self.species[index];
            let amount = final_condensed_amounts.get(&local).copied().unwrap_or(0.0);
            charge_balance += amount * f64::from(species.charge);
            condensed_phases.push(CondensedPhaseResult {
                id: species.id.clone(),
                name: species.name.clone(),
                formula: species.formula.clone(),
                amount_mol: amount.max(0.0),
                present: amount > 1.0e-12,
            });
        }
        let mut residual_map = BTreeMap::new();
        let mut max_balance = 0.0_f64;
        for row in 0..constraint_count {
            let gas_part: f64 = (0..gas_indices.len())
                .map(|i| final_weights[i] * gas_coeff[i][row])
                .sum::<f64>()
                * final_gas_total;
            let condensed_part: f64 = condensed_indices
                .iter()
                .enumerate()
                .map(|(local, _)| {
                    condensed_coeff[local][row]
                        * final_condensed_amounts.get(&local).copied().unwrap_or(0.0)
                })
                .sum();
            let residual = gas_part + condensed_part - scaled_rhs[row];
            if has_charge && row == charge_row {
                residual_map.insert("__charge__".to_owned(), residual);
            } else {
                let target = scaled_rhs[row].max(1.0e-300);
                let relative = (residual / target).abs();
                max_balance = max_balance.max(relative);
                residual_map.insert(constraint_elements[row].clone(), residual);
            }
        }
        let mut max_potential = 0.0_f64;
        for (p, &local) in active_condensed.iter().enumerate() {
            let value: f64 = (0..constraint_count)
                .map(|row| condensed_coeff[local][row] * final_lambda[row])
                .sum::<f64>()
                - condensed_g[local];
            max_potential = max_potential.max(value.abs());
            let _ = p;
        }
        let z: Vec<f64> = (0..gas_indices.len())
            .map(|i| {
                let mut value = -gas_g[i] - ln_pressure_ratio;
                for row in 0..constraint_count {
                    value += gas_coeff[i][row] * final_lambda[row];
                }
                value
            })
            .collect();
        max_potential = max_potential.max(logsumexp(&z).abs());
        Ok(GasEquilibriumSolution {
            temperature_k: input.temperature_k,
            pressure_pa: input.pressure_pa,
            gas_species,
            condensed_phases,
            element_residuals: residual_map,
            max_potential_residual: max_potential,
            max_balance_residual: max_balance,
            charge_balance_mol: charge_balance,
            iterations: total_iterations,
            active_set_iterations,
            method: "Ideal-gas/pure-condensed Gibbs equilibrium via element potentials and condensed-phase active set; damped Newton",
            standard_state_note: self.standard_state_note.clone(),
            accuracy: self.accuracy,
            warnings: Vec::new(),
        })
    }
}
