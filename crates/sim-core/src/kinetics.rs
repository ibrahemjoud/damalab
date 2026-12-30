//! Isothermal constant-volume kinetics with explicit mass-action rate laws.
//!
//! The M5 solver integrates
//! `dn_i/dt = V * sum_r nu_ir * r_r`,
//! where the extent rate per volume is
//! `r_r = k_r(T) * product_j (n_j / V)^(order_rj)` and the rate constant uses
//! the Arrhenius form `k(T) = A * exp(-Ea / (R T))`.
//!
//! Integration uses adaptive step-doubling TR-BDF2 (an L-stable second-order
//! method) with Richardson extrapolation and Newton solves with an analytic
//! Jacobian. TR-BDF2 is L-stable, so stiff first-order networks remain stable
//! without resolving fast transients explicitly. Every successful solve checks
//! element and charge conservation against the initial state and returns an
//! error if either is violated beyond the documented tolerance.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::accuracy::AccuracyLabel;
use crate::equilibrium::GAS_CONSTANT_J_PER_MOL_K;

/// Method description attached to a successful kinetics solution.
pub const KINETICS_METHOD: &str = "Adaptive step-doubling TR-BDF2 (L-stable second-order) with Richardson extrapolation; Newton iteration with analytic Jacobian";

/// Relative tolerance for post-solve element-conservation checks.
pub const KINETIC_CONSERVATION_RELATIVE_TOLERANCE: f64 = 1.0e-8;

/// Absolute tolerance for post-solve charge-conservation checks (mol e).
pub const KINETIC_CHARGE_TOLERANCE_MOL: f64 = 1.0e-9;

const MIN_STEP_FRACTION: f64 = 1.0e-15;
const MAX_STEP_GROWTH: f64 = 2.0;
const STEP_SHRINK: f64 = 0.25;

/// One aqueous species in a kinetic model.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticSpecies {
    /// Stable species identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Charge in units of the elementary charge.
    pub charge: i32,
    /// Element counts per formula unit.
    pub composition: BTreeMap<String, u32>,
}

/// One mass-action rate law.
#[derive(Debug, Clone, PartialEq)]
pub enum KineticRateLaw {
    /// Explicit-order mass-action extent rate per solution volume.
    MassAction {
        /// `(species_index, order)` pairs; M5 allows integer orders 1 or 2
        /// with total order 1 or 2.
        orders: Vec<(usize, f64)>,
        /// Arrhenius pre-exponential factor in SI units (`1/s` for first
        /// order, `m3/(mol*s)` for second order).
        pre_exponential_si: f64,
        /// Arrhenius activation energy in J/mol.
        activation_energy_j_per_mol: f64,
        /// Total reaction order (1 or 2).
        total_order: u8,
        /// Inclusive valid temperature range in kelvin.
        temperature_range: (f64, f64),
    },
    /// General-order mass-action rate law with positive empirical orders and
    /// modified Arrhenius temperature dependence
    /// `k(T) = A * T^temperature_exponent * exp(-Ea / (R T))`.
    GeneralMassAction {
        /// `(species_index, order)` pairs with finite positive orders.
        orders: Vec<(usize, f64)>,
        /// Pre-exponential factor in SI units consistent with the total order.
        pre_exponential_si: f64,
        /// Activation energy in J/mol.
        activation_energy_j_per_mol: f64,
        /// Dimensionless power of absolute temperature (0 for standard Arrhenius).
        temperature_exponent: f64,
        /// Inclusive valid temperature range in kelvin.
        temperature_range: (f64, f64),
    },
}

impl KineticRateLaw {
    /// Evaluate the rate constant `k(T)` in SI units for this rate law.
    pub fn rate_constant(&self, temperature_k: f64) -> Result<f64, KineticsError> {
        let (
            pre_exponential_si,
            activation_energy_j_per_mol,
            temperature_exponent,
            temperature_range,
        ) = match self {
            Self::MassAction {
                pre_exponential_si,
                activation_energy_j_per_mol,
                temperature_range,
                ..
            } => (
                *pre_exponential_si,
                *activation_energy_j_per_mol,
                0.0,
                *temperature_range,
            ),
            Self::GeneralMassAction {
                pre_exponential_si,
                activation_energy_j_per_mol,
                temperature_exponent,
                temperature_range,
                ..
            } => (
                *pre_exponential_si,
                *activation_energy_j_per_mol,
                *temperature_exponent,
                *temperature_range,
            ),
        };
        let (min_k, max_k) = temperature_range;
        if !temperature_in_range(temperature_k, min_k, max_k) {
            return Err(KineticsError::TemperatureOutOfRange {
                component: "mass-action rate law".to_owned(),
                temperature_k,
                min_k,
                max_k,
            });
        }
        if !pre_exponential_si.is_finite()
            || pre_exponential_si <= 0.0
            || !activation_energy_j_per_mol.is_finite()
            || activation_energy_j_per_mol < 0.0
            || !temperature_exponent.is_finite()
        {
            return Err(KineticsError::InvalidModel(
                "rate-law parameters require positive A, non-negative finite Ea and finite temperature exponent".to_owned(),
            ));
        }
        if !temperature_k.is_finite() || temperature_k <= 0.0 {
            return Err(KineticsError::InvalidInput(format!(
                "temperature must be finite and positive, got {temperature_k} K"
            )));
        }
        let exponent = -activation_energy_j_per_mol / (GAS_CONSTANT_J_PER_MOL_K * temperature_k);
        let value = pre_exponential_si * temperature_k.powf(temperature_exponent) * exponent.exp();
        if value.is_finite() && value > 0.0 {
            Ok(value)
        } else {
            Err(KineticsError::Numerical(
                "rate-constant evaluation was non-finite or non-positive".to_owned(),
            ))
        }
    }
}

/// One kinetic reaction referencing a balanced reaction stoichiometry.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticReaction {
    /// Stable kinetic-reaction identifier.
    pub id: String,
    /// Identifier of the balanced reaction supplying stoichiometry.
    pub reaction_id: String,
    /// Net stoichiometric coefficients: products positive, reactants negative.
    pub terms: Vec<(usize, f64)>,
    /// Forward mass-action rate law.
    pub rate_law: KineticRateLaw,
    /// Declared source identifier.
    pub source: String,
    /// Accuracy label of the kinetic reaction data.
    pub accuracy: AccuracyLabel,
}

/// Validated kinetics model independent of any data-pack format.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticsModel {
    /// Model identifier.
    pub id: String,
    /// Human-readable model name.
    pub name: String,
    /// Aqueous species in deterministic index order.
    pub species: Vec<KineticSpecies>,
    /// Kinetic reactions.
    pub reactions: Vec<KineticReaction>,
    /// Weakest accuracy label among the kinetic reactions and parameters.
    pub accuracy: AccuracyLabel,
    /// Optional explanatory note.
    pub note: Option<String>,
}

/// Initial state for one constant-volume isothermal kinetics calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticsInput {
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Constant solution volume in cubic metres (must be positive).
    pub volume_m3: f64,
    /// Initial amounts in moles keyed by species identifier; omitted model
    /// species start at zero.
    pub initial_amounts_mol: BTreeMap<String, f64>,
}

/// Numerical controls for the adaptive stiff integrator.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticsOptions {
    /// Target relative local error tolerance.
    pub relative_tolerance: f64,
    /// Absolute local error tolerance in moles.
    pub absolute_tolerance_mol: f64,
    /// Total accepted + rejected step limit.
    pub max_steps: usize,
    /// Newton iteration limit per implicit step.
    pub max_newton_iterations: usize,
}

impl Default for KineticsOptions {
    fn default() -> Self {
        Self {
            relative_tolerance: 1.0e-8,
            absolute_tolerance_mol: 1.0e-12,
            max_steps: 200_000,
            max_newton_iterations: 30,
        }
    }
}

/// One accepted observation state.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticsState {
    /// Observation time in seconds.
    pub time_s: f64,
    /// Species amounts in moles, in model species order.
    pub amounts_mol: Vec<f64>,
    /// Species net production rates in moles per second at this state.
    pub rates_mol_per_s: Vec<f64>,
}

/// Result of a constant-volume isothermal kinetics calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct KineticsSolution {
    /// Input temperature in kelvin.
    pub temperature_k: f64,
    /// Input solution volume in cubic metres.
    pub volume_m3: f64,
    /// Model species identifiers in state-vector order.
    pub species_ids: Vec<String>,
    /// Initial amounts in moles in state-vector order.
    pub initial_amounts_mol: Vec<f64>,
    /// Requested observation states in scenario order.
    pub states: Vec<KineticsState>,
    /// Initial element totals in moles of atoms.
    pub element_totals_initial_mol: BTreeMap<String, f64>,
    /// Final element totals in moles of atoms at the last observation time.
    pub element_totals_final_mol: BTreeMap<String, f64>,
    /// Maximum relative element-balance residual over all elements.
    pub max_element_relative_residual: f64,
    /// Net charge difference `final - initial` in moles of elementary charge.
    pub charge_balance_mol: f64,
    /// Accepted adaptive steps.
    pub accepted_steps: usize,
    /// Rejected adaptive steps.
    pub rejected_steps: usize,
    /// Maximum Newton iterations used in any implicit solve.
    pub max_newton_iterations: usize,
    /// Maximum scaled local error estimate among accepted steps.
    pub max_error_estimate: f64,
    /// Relative local error tolerance used.
    pub relative_tolerance: f64,
    /// Absolute local error tolerance used, in moles.
    pub absolute_tolerance_mol: f64,
    /// Weakest accuracy label among the kinetic parameters.
    pub accuracy: AccuracyLabel,
    /// Method description.
    pub method: &'static str,
    /// Informational warnings (for example zero-rate initial derivative).
    pub warnings: Vec<String>,
}

/// Error returned while validating, solving, or checking a kinetic problem.
#[derive(Debug, Clone, PartialEq)]
pub enum KineticsError {
    /// Invalid model definition.
    InvalidModel(String),
    /// Invalid input state or observation times.
    InvalidInput(String),
    /// Temperature outside a rate law's valid range.
    TemperatureOutOfRange {
        /// Component name.
        component: String,
        /// Requested temperature in kelvin.
        temperature_k: f64,
        /// Lower bound in kelvin.
        min_k: f64,
        /// Upper bound in kelvin.
        max_k: f64,
    },
    /// Integrator failed to converge within limits.
    NonConvergence {
        /// Current simulation time in seconds.
        time_s: f64,
        /// Attempted step size in seconds.
        step_s: f64,
        /// Explanation.
        message: String,
    },
    /// Post-solve conservation check failed.
    Conservation(String),
    /// Non-finite numerical result.
    Numerical(String),
}

impl fmt::Display for KineticsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidModel(message) => write!(f, "invalid kinetic model: {message}"),
            Self::InvalidInput(message) => write!(f, "invalid kinetic input: {message}"),
            Self::TemperatureOutOfRange {
                component,
                temperature_k,
                min_k,
                max_k,
            } => write!(
                f,
                "{component} is not valid at {temperature_k} K; valid range is [{min_k}, {max_k}] K"
            ),
            Self::NonConvergence {
                time_s,
                step_s,
                message,
            } => write!(
                f,
                "kinetics integrator failed at t = {time_s:.6e} s with step {step_s:.6e} s: {message}"
            ),
            Self::Conservation(message) => {
                write!(f, "kinetic conservation check failed: {message}")
            }
            Self::Numerical(message) => write!(f, "kinetic numerical error: {message}"),
        }
    }
}

impl std::error::Error for KineticsError {}

fn temperature_in_range(temperature_k: f64, min_k: f64, max_k: f64) -> bool {
    temperature_k.is_finite() && temperature_k >= min_k - 1.0e-9 && temperature_k <= max_k + 1.0e-9
}

fn validate_model(model: &KineticsModel) -> Result<(), KineticsError> {
    if model.id.trim().is_empty() || model.name.trim().is_empty() {
        return Err(KineticsError::InvalidModel(
            "model id and name must not be empty".to_owned(),
        ));
    }
    if model.species.is_empty() {
        return Err(KineticsError::InvalidModel(
            "model must contain at least one species".to_owned(),
        ));
    }
    let mut species_ids = BTreeSet::new();
    for species in &model.species {
        if species.id.trim().is_empty() {
            return Err(KineticsError::InvalidModel(
                "species id must not be empty".to_owned(),
            ));
        }
        if !species_ids.insert(species.id.as_str()) {
            return Err(KineticsError::InvalidModel(format!(
                "duplicate species id `{}`",
                species.id
            )));
        }
        if species.composition.is_empty()
            || species
                .composition
                .iter()
                .any(|(element, count)| element.trim().is_empty() || *count == 0)
        {
            return Err(KineticsError::InvalidModel(format!(
                "species `{}` must have non-empty composition with positive element counts",
                species.id
            )));
        }
    }
    if model.reactions.is_empty() {
        return Err(KineticsError::InvalidModel(
            "model must contain at least one kinetic reaction".to_owned(),
        ));
    }
    let mut reaction_ids = BTreeSet::new();
    for reaction in &model.reactions {
        if reaction.id.trim().is_empty() || reaction.reaction_id.trim().is_empty() {
            return Err(KineticsError::InvalidModel(
                "kinetic reaction id and reaction reference must not be empty".to_owned(),
            ));
        }
        if !reaction_ids.insert(reaction.id.as_str()) {
            return Err(KineticsError::InvalidModel(format!(
                "duplicate kinetic reaction id `{}`",
                reaction.id
            )));
        }
        if reaction.terms.is_empty() {
            return Err(KineticsError::InvalidModel(format!(
                "kinetic reaction `{}` has no stoichiometric terms",
                reaction.id
            )));
        }
        for &(index, coefficient) in &reaction.terms {
            if index >= model.species.len() {
                return Err(KineticsError::InvalidModel(format!(
                    "kinetic reaction `{}` references species index {index} out of range",
                    reaction.id
                )));
            }
            if !coefficient.is_finite() || coefficient == 0.0 {
                return Err(KineticsError::InvalidModel(format!(
                    "kinetic reaction `{}` has a non-finite or zero stoichiometric coefficient",
                    reaction.id
                )));
            }
        }
        match &reaction.rate_law {
            KineticRateLaw::MassAction {
                orders,
                pre_exponential_si,
                activation_energy_j_per_mol,
                total_order,
                temperature_range,
            } => {
                if orders.is_empty() {
                    return Err(KineticsError::InvalidModel(format!(
                        "kinetic reaction `{}` has an empty rate law",
                        reaction.id
                    )));
                }
                let mut seen = BTreeSet::new();
                let mut order_sum = 0.0_f64;
                for &(index, order) in orders {
                    if index >= model.species.len() {
                        return Err(KineticsError::InvalidModel(format!(
                            "rate law for `{}` references species index {index} out of range",
                            reaction.id
                        )));
                    }
                    if !seen.insert(index) {
                        return Err(KineticsError::InvalidModel(format!(
                            "rate law for `{}` repeats species index {index}",
                            reaction.id
                        )));
                    }
                    if !order.is_finite()
                        || !((order - 1.0).abs() <= 1.0e-9 || (order - 2.0).abs() <= 1.0e-9)
                    {
                        return Err(KineticsError::InvalidModel(format!(
                            "rate law for `{}` has unsupported order {order}; mass-action supports integer orders 1 or 2",
                            reaction.id
                        )));
                    }
                    order_sum += order;
                }
                if !order_sum.is_finite()
                    || !((order_sum - 1.0).abs() <= 1.0e-9 || (order_sum - 2.0).abs() <= 1.0e-9)
                    || ((order_sum - 1.0).abs() <= 1.0e-9 && *total_order != 1)
                    || ((order_sum - 2.0).abs() <= 1.0e-9 && *total_order != 2)
                {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` must have total order 1 or 2 matching its declared total_order",
                        reaction.id
                    )));
                }
                if !pre_exponential_si.is_finite() || *pre_exponential_si <= 0.0 {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` requires positive finite pre-exponential factor",
                        reaction.id
                    )));
                }
                if !activation_energy_j_per_mol.is_finite() || *activation_energy_j_per_mol < 0.0 {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` requires non-negative finite activation energy",
                        reaction.id
                    )));
                }
                let (min_k, max_k) = *temperature_range;
                if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` has an invalid temperature range [{min_k}, {max_k}] K",
                        reaction.id
                    )));
                }
            }
            KineticRateLaw::GeneralMassAction {
                orders,
                pre_exponential_si,
                activation_energy_j_per_mol,
                temperature_exponent,
                temperature_range,
            } => {
                if orders.is_empty() {
                    return Err(KineticsError::InvalidModel(format!(
                        "kinetic reaction `{}` has an empty general mass-action rate law",
                        reaction.id
                    )));
                }
                let mut seen = BTreeSet::new();
                for &(index, order) in orders {
                    if index >= model.species.len() {
                        return Err(KineticsError::InvalidModel(format!(
                            "rate law for `{}` references species index {index} out of range",
                            reaction.id
                        )));
                    }
                    if !seen.insert(index) {
                        return Err(KineticsError::InvalidModel(format!(
                            "rate law for `{}` repeats species index {index}",
                            reaction.id
                        )));
                    }
                    if !order.is_finite() || order <= 0.0 {
                        return Err(KineticsError::InvalidModel(format!(
                            "general mass-action rate law for `{}` requires finite positive orders, got {order}",
                            reaction.id
                        )));
                    }
                }
                if !pre_exponential_si.is_finite() || *pre_exponential_si <= 0.0 {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` requires positive finite pre-exponential factor",
                        reaction.id
                    )));
                }
                if !activation_energy_j_per_mol.is_finite() || *activation_energy_j_per_mol < 0.0 {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` requires non-negative finite activation energy",
                        reaction.id
                    )));
                }
                if !temperature_exponent.is_finite() {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` requires a finite temperature exponent",
                        reaction.id
                    )));
                }
                let (min_k, max_k) = *temperature_range;
                if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
                    return Err(KineticsError::InvalidModel(format!(
                        "rate law for `{}` has an invalid temperature range [{min_k}, {max_k}] K",
                        reaction.id
                    )));
                }
            }
        }
    }
    Ok(())
}

struct RateEvaluation {
    derivative: Vec<f64>,
    jacobian: Option<Vec<Vec<f64>>>,
}

fn evaluate_rates(
    model: &KineticsModel,
    amounts: &[f64],
    volume_m3: f64,
    rate_constants: &[f64],
    with_jacobian: bool,
) -> Result<RateEvaluation, KineticsError> {
    let n = model.species.len();
    if amounts.len() != n || rate_constants.len() != model.reactions.len() {
        return Err(KineticsError::Numerical(
            "state or rate-constant vector has the wrong length".to_owned(),
        ));
    }
    let mut derivative = vec![0.0_f64; n];
    let mut jacobian = with_jacobian.then(|| vec![vec![0.0_f64; n]; n]);
    for (reaction_index, reaction) in model.reactions.iter().enumerate() {
        let k = rate_constants[reaction_index];
        match &reaction.rate_law {
            KineticRateLaw::MassAction { orders, .. }
            | KineticRateLaw::GeneralMassAction { orders, .. } => {
                let mut product = 1.0_f64;
                for &(index, order) in orders {
                    let value = amounts[index];
                    if !value.is_finite() {
                        return Err(KineticsError::Numerical(
                            "species amount became non-finite".to_owned(),
                        ));
                    }
                    let concentration = value / volume_m3;
                    product *= concentration.powf(order);
                }
                let rate = k * product;
                if !rate.is_finite() {
                    return Err(KineticsError::Numerical(
                        "reaction rate became non-finite".to_owned(),
                    ));
                }
                for &(species_index, coefficient) in &reaction.terms {
                    derivative[species_index] += volume_m3 * coefficient * rate;
                }
                if let Some(jacobian) = &mut jacobian {
                    for &(order_index, order) in orders {
                        let mut derivative_rate = k * order;
                        for &(other_index, other_order) in orders {
                            let concentration = amounts[other_index] / volume_m3;
                            if other_index == order_index {
                                derivative_rate *= concentration.powf(other_order - 1.0);
                            } else {
                                derivative_rate *= concentration.powf(other_order);
                            }
                        }
                        // dr/dn_j = (k * m_j * c_j^(m_j-1) * product_other) / V
                        derivative_rate /= volume_m3;
                        if !derivative_rate.is_finite() {
                            return Err(KineticsError::Numerical(
                                "reaction-rate derivative became non-finite".to_owned(),
                            ));
                        }
                        for &(species_index, coefficient) in &reaction.terms {
                            jacobian[species_index][order_index] +=
                                volume_m3 * coefficient * derivative_rate;
                        }
                    }
                }
            }
        }
    }
    if derivative.iter().any(|value| !value.is_finite()) {
        return Err(KineticsError::Numerical(
            "species production rate became non-finite".to_owned(),
        ));
    }
    Ok(RateEvaluation {
        derivative,
        jacobian,
    })
}

#[allow(clippy::needless_range_loop)]
fn solve_linear_system(matrix: &mut [Vec<f64>], rhs: &mut [f64]) -> Result<Vec<f64>, String> {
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
        return Err("linear system is singular".to_owned());
    }
    for col in 0..n {
        let mut pivot_row = col;
        let mut pivot_abs = 0.0_f64;
        for row_index in col..n {
            let candidate = matrix[row_index][col].abs();
            if candidate > pivot_abs {
                pivot_abs = candidate;
                pivot_row = row_index;
            }
        }
        if pivot_abs <= 1.0e-14 * scale {
            return Err("linear system is singular".to_owned());
        }
        if pivot_row != col {
            matrix.swap(col, pivot_row);
            rhs.swap(col, pivot_row);
        }
        let pivot = matrix[col][col];
        for row_index in (col + 1)..n {
            let factor = matrix[row_index][col] / pivot;
            if factor != 0.0 {
                for index in col..n {
                    matrix[row_index][index] -= factor * matrix[col][index];
                }
                rhs[row_index] -= factor * rhs[col];
            }
        }
    }
    let mut solution = vec![0.0_f64; n];
    for row_index in (0..n).rev() {
        let mut value = rhs[row_index];
        for (col_index, &coefficient) in matrix[row_index].iter().enumerate().skip(row_index + 1) {
            value -= coefficient * solution[col_index];
        }
        let pivot = matrix[row_index][row_index];
        if pivot.abs() <= f64::MIN_POSITIVE || !value.is_finite() {
            return Err("singular back-substitution pivot".to_owned());
        }
        solution[row_index] = value / pivot;
        if !solution[row_index].is_finite() {
            return Err("linear solve produced a non-finite value".to_owned());
        }
    }
    Ok(solution)
}

enum StepFailure {
    Newton,
    Negative,
}

const TR_BDF2_GAMMA: f64 = 2.0 - std::f64::consts::SQRT_2;

fn tr_bdf2_stage1(
    model: &KineticsModel,
    previous: &[f64],
    derivative_previous: &[f64],
    step_s: f64,
    volume_m3: f64,
    rate_constants: &[f64],
    options: &KineticsOptions,
) -> Result<(Vec<f64>, usize), StepFailure> {
    let n = previous.len();
    let coefficient = TR_BDF2_GAMMA * step_s * 0.5;
    let mut state = previous.to_vec();
    let max_iterations = options.max_newton_iterations.max(1);
    let scale_ref = previous
        .iter()
        .map(|value| value.abs())
        .fold(1.0_f64, f64::max);
    let negative_limit = -1.0e-12 * scale_ref;
    for iteration in 0..max_iterations {
        let evaluation = evaluate_rates(model, &state, volume_m3, rate_constants, true)
            .map_err(|_| StepFailure::Newton)?;
        let jacobian = evaluation.jacobian.as_ref().ok_or(StepFailure::Newton)?;
        let mut residual = vec![0.0_f64; n];
        let mut scaled_residual = 0.0_f64;
        for index in 0..n {
            residual[index] = state[index]
                - previous[index]
                - coefficient * (derivative_previous[index] + evaluation.derivative[index]);
            if !residual[index].is_finite() {
                return Err(StepFailure::Newton);
            }
            let scale = 1.0e-16 + 1.0e-11 * previous[index].abs().max(state[index].abs());
            scaled_residual = scaled_residual.max(residual[index].abs() / scale.max(1.0e-30));
        }
        if scaled_residual <= 1.0 {
            if state.iter().any(|value| *value < negative_limit) {
                return Err(StepFailure::Negative);
            }
            return Ok((state, iteration + 1));
        }
        let mut matrix = vec![vec![0.0_f64; n]; n];
        for row in 0..n {
            for col in 0..n {
                matrix[row][col] = -coefficient * jacobian[row][col];
                if row == col {
                    matrix[row][col] += 1.0;
                }
            }
        }
        let mut rhs: Vec<f64> = residual.iter().map(|value| -value).collect();
        let delta = solve_linear_system(&mut matrix, &mut rhs).map_err(|_| StepFailure::Newton)?;
        for index in 0..n {
            state[index] += delta[index];
            if !state[index].is_finite() {
                return Err(StepFailure::Newton);
            }
        }
    }
    Err(StepFailure::Newton)
}

fn tr_bdf2_stage2(
    model: &KineticsModel,
    previous: &[f64],
    intermediate: &[f64],
    step_s: f64,
    volume_m3: f64,
    rate_constants: &[f64],
    options: &KineticsOptions,
) -> Result<(Vec<f64>, usize), StepFailure> {
    let n = previous.len();
    let gamma = TR_BDF2_GAMMA;
    let coefficient_intermediate = 1.0 / (gamma * (2.0 - gamma));
    let coefficient_previous = (1.0 - gamma).powi(2) / (gamma * (2.0 - gamma));
    let coefficient_derivative = (1.0 - gamma) / (2.0 - gamma);
    let coefficient_step = coefficient_derivative * step_s;
    let mut state = intermediate.to_vec();
    let max_iterations = options.max_newton_iterations.max(1);
    let scale_ref = previous
        .iter()
        .map(|value| value.abs())
        .fold(1.0_f64, f64::max);
    let negative_limit = -1.0e-12 * scale_ref;
    for iteration in 0..max_iterations {
        let evaluation = evaluate_rates(model, &state, volume_m3, rate_constants, true)
            .map_err(|_| StepFailure::Newton)?;
        let jacobian = evaluation.jacobian.as_ref().ok_or(StepFailure::Newton)?;
        let mut residual = vec![0.0_f64; n];
        let mut scaled_residual = 0.0_f64;
        for index in 0..n {
            residual[index] = state[index] - coefficient_intermediate * intermediate[index]
                + coefficient_previous * previous[index]
                - coefficient_step * evaluation.derivative[index];
            if !residual[index].is_finite() {
                return Err(StepFailure::Newton);
            }
            let scale = 1.0e-16 + 1.0e-11 * previous[index].abs().max(state[index].abs());
            scaled_residual = scaled_residual.max(residual[index].abs() / scale.max(1.0e-30));
        }
        if scaled_residual <= 1.0 {
            if state.iter().any(|value| *value < negative_limit) {
                return Err(StepFailure::Negative);
            }
            return Ok((state, iteration + 1));
        }
        let mut matrix = vec![vec![0.0_f64; n]; n];
        for row in 0..n {
            for col in 0..n {
                matrix[row][col] = -coefficient_step * jacobian[row][col];
                if row == col {
                    matrix[row][col] += 1.0;
                }
            }
        }
        let mut rhs: Vec<f64> = residual.iter().map(|value| -value).collect();
        let delta = solve_linear_system(&mut matrix, &mut rhs).map_err(|_| StepFailure::Newton)?;
        for index in 0..n {
            state[index] += delta[index];
            if !state[index].is_finite() {
                return Err(StepFailure::Newton);
            }
        }
    }
    Err(StepFailure::Newton)
}

fn tr_bdf2_step(
    model: &KineticsModel,
    previous: &[f64],
    step_s: f64,
    volume_m3: f64,
    rate_constants: &[f64],
    options: &KineticsOptions,
) -> Result<(Vec<f64>, usize), StepFailure> {
    let evaluation = evaluate_rates(model, previous, volume_m3, rate_constants, false)
        .map_err(|_| StepFailure::Newton)?;
    let (intermediate, iter1) = tr_bdf2_stage1(
        model,
        previous,
        &evaluation.derivative,
        step_s,
        volume_m3,
        rate_constants,
        options,
    )?;
    let (next, iter2) = tr_bdf2_stage2(
        model,
        previous,
        &intermediate,
        step_s,
        volume_m3,
        rate_constants,
        options,
    )?;
    Ok((next, iter1.max(iter2)))
}

struct StepAttempt {
    next: Vec<f64>,
    error_estimate: f64,
    max_newton_iterations: usize,
}

fn attempt_step(
    model: &KineticsModel,
    state: &[f64],
    step_s: f64,
    volume_m3: f64,
    rate_constants: &[f64],
    options: &KineticsOptions,
) -> Result<StepAttempt, StepFailure> {
    let (full, iter_full) = tr_bdf2_step(model, state, step_s, volume_m3, rate_constants, options)?;
    let half_step = step_s * 0.5;
    let (middle, iter_mid) =
        tr_bdf2_step(model, state, half_step, volume_m3, rate_constants, options)?;
    let (half, iter_half) = tr_bdf2_step(
        model,
        &middle,
        half_step,
        volume_m3,
        rate_constants,
        options,
    )?;
    let scale_ref = state
        .iter()
        .map(|value| value.abs())
        .fold(1.0_f64, f64::max);
    let negative_limit = -1.0e-12 * scale_ref;
    let mut next = vec![0.0_f64; state.len()];
    let mut error_estimate = 0.0_f64;
    for index in 0..state.len() {
        let scale = (options.absolute_tolerance_mol.max(1.0e-18)
            + options.relative_tolerance
                * state[index]
                    .abs()
                    .max(half[index].abs())
                    .max(full[index].abs()))
        .max(1.0e-30);
        error_estimate = error_estimate.max((half[index] - full[index]).abs() / scale);
        // Richardson extrapolation cancels the leading O(h^3) local error term
        // of the second-order TR-BDF2 step.
        let mut extrapolated = (4.0 * half[index] - full[index]) / 3.0;
        if !extrapolated.is_finite() {
            return Err(StepFailure::Newton);
        }
        if extrapolated < negative_limit {
            return Err(StepFailure::Negative);
        }
        if extrapolated < 0.0 {
            extrapolated = 0.0;
        }
        next[index] = extrapolated;
    }
    Ok(StepAttempt {
        next,
        error_estimate,
        max_newton_iterations: iter_full.max(iter_mid).max(iter_half),
    })
}

fn conservation_totals(
    model: &KineticsModel,
    amounts: &[f64],
) -> Result<(BTreeMap<String, f64>, f64), KineticsError> {
    let mut elements: BTreeMap<String, f64> = BTreeMap::new();
    let mut charge = 0.0_f64;
    for (species, &amount) in model.species.iter().zip(amounts.iter()) {
        if !amount.is_finite() {
            return Err(KineticsError::Numerical(
                "species amount became non-finite".to_owned(),
            ));
        }
        for (element, count) in &species.composition {
            *elements.entry(element.clone()).or_insert(0.0) += f64::from(*count) * amount;
        }
        charge += f64::from(species.charge) * amount;
    }
    Ok((elements, charge))
}

/// Solve an isothermal constant-volume kinetic reaction network at the
/// requested observation times (seconds).
pub fn solve_kinetics(
    model: &KineticsModel,
    input: &KineticsInput,
    times_s: &[f64],
    options: &KineticsOptions,
) -> Result<KineticsSolution, KineticsError> {
    validate_model(model)?;
    if !input.temperature_k.is_finite() || input.temperature_k <= 0.0 {
        return Err(KineticsError::InvalidInput(format!(
            "temperature must be finite and positive, got {} K",
            input.temperature_k
        )));
    }
    if !input.volume_m3.is_finite() || input.volume_m3 <= 0.0 {
        return Err(KineticsError::InvalidInput(format!(
            "volume must be finite and positive, got {} m3",
            input.volume_m3
        )));
    }
    if !options.relative_tolerance.is_finite() || options.relative_tolerance <= 0.0 {
        return Err(KineticsError::InvalidInput(
            "relative tolerance must be finite and positive".to_owned(),
        ));
    }
    if !options.absolute_tolerance_mol.is_finite() || options.absolute_tolerance_mol < 0.0 {
        return Err(KineticsError::InvalidInput(
            "absolute tolerance must be finite and non-negative".to_owned(),
        ));
    }
    if options.max_steps == 0 || options.max_newton_iterations == 0 {
        return Err(KineticsError::InvalidInput(
            "step and Newton-iteration limits must be positive".to_owned(),
        ));
    }
    if times_s.is_empty() {
        return Err(KineticsError::InvalidInput(
            "at least one observation time is required".to_owned(),
        ));
    }
    let mut previous_time = 0.0_f64;
    for &time in times_s {
        if !time.is_finite() || time < 0.0 {
            return Err(KineticsError::InvalidInput(format!(
                "observation time must be finite and non-negative, got {time}"
            )));
        }
        if time < previous_time {
            return Err(KineticsError::InvalidInput(
                "observation times must be non-decreasing".to_owned(),
            ));
        }
        previous_time = time;
    }

    let species_index: BTreeMap<&str, usize> = model
        .species
        .iter()
        .enumerate()
        .map(|(index, species)| (species.id.as_str(), index))
        .collect();
    let mut initial = vec![0.0_f64; model.species.len()];
    for (id, &amount) in &input.initial_amounts_mol {
        let Some(&index) = species_index.get(id.as_str()) else {
            return Err(KineticsError::InvalidInput(format!(
                "unknown initial species `{id}` in kinetic model"
            )));
        };
        if !amount.is_finite() || amount < 0.0 {
            return Err(KineticsError::InvalidInput(format!(
                "initial amount for `{id}` must be finite and non-negative, got {amount}"
            )));
        }
        initial[index] = amount;
    }
    let rate_constants: Vec<f64> = model
        .reactions
        .iter()
        .map(|reaction| reaction.rate_law.rate_constant(input.temperature_k))
        .collect::<Result<_, _>>()?;
    let (initial_elements, initial_charge) = conservation_totals(model, &initial)?;

    let total_span = times_s.last().copied().unwrap_or(0.0);
    let min_step = (MIN_STEP_FRACTION * total_span.max(1.0)).max(1.0e-30);
    let mut state = initial.clone();
    let mut time = 0.0_f64;
    let mut step_hint: Option<f64> = None;
    let mut accepted_steps = 0usize;
    let mut rejected_steps = 0usize;
    let mut max_newton_iterations = 0usize;
    let mut max_error_estimate = 0.0_f64;
    let mut warnings: Vec<String> = Vec::new();
    let mut states = Vec::with_capacity(times_s.len());

    for &target in times_s {
        while time < target {
            if target - time <= 1.0e-15 * target.max(1.0) {
                time = target;
                break;
            }
            let remaining = target - time;
            let step_s = match step_hint {
                Some(hint) => hint.min(remaining),
                None => {
                    let evaluation =
                        evaluate_rates(model, &state, input.volume_m3, &rate_constants, false)?;
                    let amount_scale = state
                        .iter()
                        .map(|value| value.abs())
                        .fold(0.0_f64, f64::max)
                        .max(1.0e-30);
                    let rate_scale = evaluation
                        .derivative
                        .iter()
                        .map(|value| value.abs() / amount_scale)
                        .fold(0.0_f64, f64::max);
                    let initial = if rate_scale > 0.0 && rate_scale.is_finite() {
                        (0.01 / rate_scale).min(remaining)
                    } else {
                        remaining
                    };
                    initial.max(min_step).min(remaining)
                }
            };
            if !step_s.is_finite() || step_s <= 0.0 {
                return Err(KineticsError::NonConvergence {
                    time_s: time,
                    step_s,
                    message: "step size became non-positive or non-finite".to_owned(),
                });
            }
            let capped = step_s >= remaining;
            match attempt_step(
                model,
                &state,
                step_s,
                input.volume_m3,
                &rate_constants,
                options,
            ) {
                Ok(attempt) if attempt.error_estimate <= 1.0 => {
                    accepted_steps += 1;
                    max_newton_iterations =
                        max_newton_iterations.max(attempt.max_newton_iterations);
                    max_error_estimate = max_error_estimate.max(attempt.error_estimate);
                    state = attempt.next;
                    if capped {
                        time = target;
                    } else {
                        time += step_s;
                    }
                    let factor = if attempt.error_estimate == 0.0 {
                        MAX_STEP_GROWTH
                    } else {
                        (0.9 * (1.0 / attempt.error_estimate).cbrt()).clamp(0.2, MAX_STEP_GROWTH)
                    };
                    step_hint = Some(step_s * factor);
                }
                Ok(attempt) => {
                    rejected_steps += 1;
                    if accepted_steps + rejected_steps > options.max_steps {
                        return Err(KineticsError::NonConvergence {
                            time_s: time,
                            step_s,
                            message: format!("step limit {} exceeded", options.max_steps),
                        });
                    }
                    let factor = (0.9 * (1.0 / attempt.error_estimate).cbrt()).clamp(0.1, 0.5);
                    let reduced = step_s * factor;
                    if reduced < min_step {
                        return Err(KineticsError::NonConvergence {
                            time_s: time,
                            step_s,
                            message: format!("step size fell below minimum {min_step:.3e} s"),
                        });
                    }
                    step_hint = Some(reduced);
                }
                Err(_) => {
                    rejected_steps += 1;
                    if accepted_steps + rejected_steps > options.max_steps {
                        return Err(KineticsError::NonConvergence {
                            time_s: time,
                            step_s,
                            message: format!("step limit {} exceeded", options.max_steps),
                        });
                    }
                    let reduced = step_s * STEP_SHRINK;
                    if reduced < min_step {
                        return Err(KineticsError::NonConvergence {
                            time_s: time,
                            step_s,
                            message: format!("step size fell below minimum {min_step:.3e} s"),
                        });
                    }
                    step_hint = Some(reduced);
                }
            }
            if accepted_steps + rejected_steps > options.max_steps {
                return Err(KineticsError::NonConvergence {
                    time_s: time,
                    step_s,
                    message: format!("step limit {} exceeded", options.max_steps),
                });
            }
        }
        let evaluation = evaluate_rates(model, &state, input.volume_m3, &rate_constants, false)?;
        if state.iter().all(|value| *value == 0.0)
            && !warnings
                .iter()
                .any(|warning| warning.contains("zero state"))
        {
            warnings.push("all species amounts are zero at observation time".to_owned());
        }
        states.push(KineticsState {
            time_s: target,
            amounts_mol: state.clone(),
            rates_mol_per_s: evaluation.derivative,
        });
    }

    let (final_elements, final_charge) = conservation_totals(model, &state)?;
    let elements: BTreeSet<&String> = initial_elements
        .keys()
        .chain(final_elements.keys())
        .collect();
    let mut max_element_relative_residual = 0.0_f64;
    for element in elements {
        let input_mol = initial_elements.get(element).copied().unwrap_or(0.0);
        let final_mol = final_elements.get(element).copied().unwrap_or(0.0);
        let scale = input_mol.abs().max(final_mol.abs());
        let relative = if scale == 0.0 {
            0.0
        } else {
            (final_mol - input_mol).abs() / scale
        };
        max_element_relative_residual = max_element_relative_residual.max(relative);
    }
    let charge_balance_mol = final_charge - initial_charge;
    if max_element_relative_residual > KINETIC_CONSERVATION_RELATIVE_TOLERANCE {
        return Err(KineticsError::Conservation(format!(
            "maximum relative element residual {max_element_relative_residual:.3e} exceeds {KINETIC_CONSERVATION_RELATIVE_TOLERANCE:.1e}"
        )));
    }
    if charge_balance_mol.abs() > KINETIC_CHARGE_TOLERANCE_MOL {
        return Err(KineticsError::Conservation(format!(
            "charge balance residual {charge_balance_mol:.3e} mol e exceeds {KINETIC_CHARGE_TOLERANCE_MOL:.1e}"
        )));
    }

    Ok(KineticsSolution {
        temperature_k: input.temperature_k,
        volume_m3: input.volume_m3,
        species_ids: model
            .species
            .iter()
            .map(|species| species.id.clone())
            .collect(),
        initial_amounts_mol: initial,
        states,
        element_totals_initial_mol: initial_elements,
        element_totals_final_mol: final_elements,
        max_element_relative_residual,
        charge_balance_mol,
        accepted_steps,
        rejected_steps,
        max_newton_iterations,
        max_error_estimate,
        relative_tolerance: options.relative_tolerance,
        absolute_tolerance_mol: options.absolute_tolerance_mol,
        accuracy: model.accuracy,
        method: KINETICS_METHOD,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn species(id: &str, composition: &[(&str, u32)], charge: i32) -> KineticSpecies {
        KineticSpecies {
            id: id.to_owned(),
            name: format!("{id} (synthetic fixture)"),
            charge,
            composition: composition
                .iter()
                .map(|(element, count)| ((*element).to_owned(), *count))
                .collect(),
        }
    }

    fn isomer_species(id: &str) -> KineticSpecies {
        species(id, &[("C", 2), ("H", 6), ("O", 1)], 0)
    }

    fn first_order_model(pre_exponential_si: f64, activation_energy: f64) -> KineticsModel {
        KineticsModel {
            id: "synthetic-first-order".to_owned(),
            name: "Synthetic first-order fixture".to_owned(),
            species: vec![isomer_species("A"), isomer_species("B")],
            reactions: vec![KineticReaction {
                id: "a_to_b".to_owned(),
                reaction_id: "r_a_to_b".to_owned(),
                terms: vec![(0, -1.0), (1, 1.0)],
                rate_law: KineticRateLaw::MassAction {
                    orders: vec![(0, 1.0)],
                    pre_exponential_si,
                    activation_energy_j_per_mol: activation_energy,
                    total_order: 1,
                    temperature_range: (273.15, 373.15),
                },
                source: "synthetic".to_owned(),
                accuracy: AccuracyLabel::Unknown,
            }],
            accuracy: AccuracyLabel::Unknown,
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }
    }

    fn second_order_model(pre_exponential_si: f64, activation_energy: f64) -> KineticsModel {
        KineticsModel {
            id: "synthetic-second-order".to_owned(),
            name: "Synthetic second-order fixture".to_owned(),
            species: vec![
                species("A", &[("H", 2)], 0),
                species("B", &[("O", 2)], 0),
                species("C", &[("H", 2), ("O", 2)], 0),
            ],
            reactions: vec![KineticReaction {
                id: "a_plus_b_to_c".to_owned(),
                reaction_id: "r_a_plus_b_to_c".to_owned(),
                terms: vec![(0, -1.0), (1, -1.0), (2, 1.0)],
                rate_law: KineticRateLaw::MassAction {
                    orders: vec![(0, 1.0), (1, 1.0)],
                    pre_exponential_si,
                    activation_energy_j_per_mol: activation_energy,
                    total_order: 2,
                    temperature_range: (273.15, 373.15),
                },
                source: "synthetic".to_owned(),
                accuracy: AccuracyLabel::Unknown,
            }],
            accuracy: AccuracyLabel::Unknown,
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }
    }

    fn sequential_stiff_model(k1: f64, k2: f64) -> KineticsModel {
        let rate = |orders: Vec<(usize, f64)>, pre: f64| KineticRateLaw::MassAction {
            orders,
            pre_exponential_si: pre,
            activation_energy_j_per_mol: 0.0,
            total_order: 1,
            temperature_range: (273.15, 373.15),
        };
        KineticsModel {
            id: "synthetic-stiff-chain".to_owned(),
            name: "Synthetic stiff first-order chain".to_owned(),
            species: vec![
                isomer_species("A"),
                isomer_species("B"),
                isomer_species("C"),
            ],
            reactions: vec![
                KineticReaction {
                    id: "a_to_b".to_owned(),
                    reaction_id: "r_a_to_b".to_owned(),
                    terms: vec![(0, -1.0), (1, 1.0)],
                    rate_law: rate(vec![(0, 1.0)], k1),
                    source: "synthetic".to_owned(),
                    accuracy: AccuracyLabel::Unknown,
                },
                KineticReaction {
                    id: "b_to_c".to_owned(),
                    reaction_id: "r_b_to_c".to_owned(),
                    terms: vec![(1, -1.0), (2, 1.0)],
                    rate_law: rate(vec![(1, 1.0)], k2),
                    source: "synthetic".to_owned(),
                    accuracy: AccuracyLabel::Unknown,
                },
            ],
            accuracy: AccuracyLabel::Unknown,
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        }
    }

    fn amount_map(items: &[(&str, f64)]) -> BTreeMap<String, f64> {
        items
            .iter()
            .map(|(id, amount)| ((*id).to_owned(), *amount))
            .collect()
    }

    #[test]
    fn first_order_matches_analytic_decay_and_conserves_elements() {
        let model = first_order_model(2.5, 5_000.0);
        let temperature_k = 298.15;
        let k = model.reactions[0]
            .rate_law
            .rate_constant(temperature_k)
            .unwrap();
        let analytic_k = 2.5 * (-5_000.0 / (GAS_CONSTANT_J_PER_MOL_K * temperature_k)).exp();
        assert!((k - analytic_k).abs() / analytic_k < 1.0e-14);
        let initial = 1.5_f64;
        let times = [0.0, 0.5 / k, 1.0 / k, 3.0 / k, 7.0 / k];
        let solution = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k,
                volume_m3: 0.001,
                initial_amounts_mol: amount_map(&[("A", initial)]),
            },
            &times,
            &KineticsOptions::default(),
        )
        .unwrap();
        for (state, &time) in solution.states.iter().zip(times.iter()) {
            let expected_a = initial * (-k * time).exp();
            let expected_b = initial - expected_a;
            let actual_a = state.amounts_mol[0];
            let actual_b = state.amounts_mol[1];
            assert!(
                (actual_a - expected_a).abs() <= 2.0e-5 * initial,
                "t={time}: A {actual_a} vs {expected_a}"
            );
            assert!(
                (actual_b - expected_b).abs() <= 2.0e-5 * initial,
                "t={time}: B {actual_b} vs {expected_b}"
            );
        }
        assert!(solution.max_element_relative_residual < 1.0e-10);
        assert!(solution.charge_balance_mol.abs() < 1.0e-12);
        assert_eq!(solution.accuracy, AccuracyLabel::Unknown);
        assert!(solution.accepted_steps > 0);
    }

    #[test]
    fn arrhenius_temperature_scaling_matches_analytic_values() {
        let model = first_order_model(1.0e4, 42_000.0);
        let t1 = 298.15_f64;
        let t2 = 323.15_f64;
        let k1 = model.reactions[0].rate_law.rate_constant(t1).unwrap();
        let k2 = model.reactions[0].rate_law.rate_constant(t2).unwrap();
        let expected_ratio = (-42_000.0 / GAS_CONSTANT_J_PER_MOL_K * (1.0 / t2 - 1.0 / t1)).exp();
        assert!((k2 / k1 - expected_ratio).abs() / expected_ratio < 1.0e-12);
        for &temperature in &[t1, t2] {
            let k = model.reactions[0]
                .rate_law
                .rate_constant(temperature)
                .unwrap();
            let time = 2.0 / k;
            let solution = solve_kinetics(
                &model,
                &KineticsInput {
                    temperature_k: temperature,
                    volume_m3: 0.001,
                    initial_amounts_mol: amount_map(&[("A", 1.0)]),
                },
                &[time],
                &KineticsOptions::default(),
            )
            .unwrap();
            let expected = (-2.0_f64).exp();
            let actual = solution.states[0].amounts_mol[0];
            assert!(
                (actual - expected).abs() <= 2.0e-5,
                "T={temperature}: A={actual} expected={expected}"
            );
        }
        let error = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k: 200.0,
                volume_m3: 0.001,
                initial_amounts_mol: amount_map(&[("A", 1.0)]),
            },
            &[1.0],
            &KineticsOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(error, KineticsError::TemperatureOutOfRange { .. }));
    }

    #[test]
    fn second_order_equal_initial_matches_analytic_solution() {
        let model = second_order_model(1.0e-3, 2_000.0);
        let temperature_k = 298.15;
        let k = model.reactions[0]
            .rate_law
            .rate_constant(temperature_k)
            .unwrap();
        let initial = 1.2_f64;
        let volume = 0.002_f64;
        let times = [0.0, 10.0, 100.0, 500.0];
        let solution = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k,
                volume_m3: volume,
                initial_amounts_mol: amount_map(&[("A", initial), ("B", initial)]),
            },
            &times,
            &KineticsOptions::default(),
        )
        .unwrap();
        for (state, &time) in solution.states.iter().zip(times.iter()) {
            let concentration0 = initial / volume;
            let expected_a = initial / (1.0 + k * concentration0 * time);
            let expected_b = expected_a;
            let expected_c = initial - expected_a;
            for (actual, expected, name) in [
                (state.amounts_mol[0], expected_a, "A"),
                (state.amounts_mol[1], expected_b, "B"),
                (state.amounts_mol[2], expected_c, "C"),
            ] {
                assert!(
                    (actual - expected).abs() <= 2.0e-5 * initial,
                    "t={time} {name}: {actual} vs {expected}"
                );
            }
        }
        assert!(solution.max_element_relative_residual < 1.0e-10);
        assert!(solution.charge_balance_mol.abs() < 1.0e-12);
    }

    #[test]
    fn second_order_unequal_initial_matches_analytic_solution() {
        let model = second_order_model(2.0e-4, 1_500.0);
        let temperature_k = 310.15;
        let k = model.reactions[0]
            .rate_law
            .rate_constant(temperature_k)
            .unwrap();
        let volume = 0.001_f64;
        for &(a0, b0, time) in &[(1.0_f64, 0.4_f64, 200.0_f64), (0.3_f64, 1.0_f64, 50.0_f64)] {
            let solution = solve_kinetics(
                &model,
                &KineticsInput {
                    temperature_k,
                    volume_m3: volume,
                    initial_amounts_mol: amount_map(&[("A", a0), ("B", b0)]),
                },
                &[time],
                &KineticsOptions::default(),
            )
            .unwrap();
            let c_a0 = a0 / volume;
            let c_b0 = b0 / volume;
            let d = c_a0 - c_b0;
            let (c_a, c_b) = if d.abs() < 1.0e-14 {
                let value = c_a0 / (1.0 + k * c_a0 * time);
                (value, value)
            } else {
                let value = d / (1.0 - (c_b0 / c_a0) * (-k * d * time).exp());
                (value, value - d)
            };
            let expected_a = (c_a * volume).clamp(0.0, a0);
            let expected_b = (c_b * volume).clamp(0.0, b0);
            let expected_c = a0 - expected_a;
            let actual_a = solution.states[0].amounts_mol[0];
            let actual_b = solution.states[0].amounts_mol[1];
            let actual_c = solution.states[0].amounts_mol[2];
            assert!(
                (actual_a - expected_a).abs() <= 5.0e-5 * a0.max(b0).max(1.0),
                "A: {actual_a} vs {expected_a}"
            );
            assert!(
                (actual_b - expected_b).abs() <= 5.0e-5 * a0.max(b0).max(1.0),
                "B: {actual_b} vs {expected_b}"
            );
            assert!(
                (actual_c - expected_c).abs() <= 5.0e-5 * a0.max(b0).max(1.0),
                "C: {actual_c} vs {expected_c}"
            );
            assert!(solution.max_element_relative_residual < 1.0e-10);
        }
    }

    #[test]
    fn stiff_first_order_chain_matches_bateman_solution() {
        let k1 = 1.0e6_f64;
        let k2 = 1.0_f64;
        let model = sequential_stiff_model(k1, k2);
        let time = 1.0_f64;
        let solution = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k: 298.15,
                volume_m3: 0.001,
                initial_amounts_mol: amount_map(&[("A", 1.0)]),
            },
            &[0.0, time],
            &KineticsOptions::default(),
        )
        .unwrap();
        let state = solution.states.last().unwrap();
        let e1 = (-k1 * time).exp();
        let e2 = (-k2 * time).exp();
        let expected_a = e1;
        let expected_b = k1 / (k2 - k1) * (e1 - e2);
        let expected_c = 1.0 - expected_a - expected_b;
        let actual = &state.amounts_mol;
        assert!(actual[0].abs() <= 1.0e-12, "A = {}", actual[0]);
        assert!(
            (actual[1] - expected_b).abs() <= 5.0e-5,
            "B {} vs {}",
            actual[1],
            expected_b
        );
        assert!(
            (actual[2] - expected_c).abs() <= 5.0e-5,
            "C {} vs {}",
            actual[2],
            expected_c
        );
        assert!(solution.max_element_relative_residual < 1.0e-10);
        assert!(solution.rejected_steps < solution.accepted_steps.max(1) * 100);
    }

    #[test]
    fn invalid_inputs_and_conservation_failure_are_reported() {
        let model = first_order_model(1.0, 0.0);
        let base_input = KineticsInput {
            temperature_k: 298.15,
            volume_m3: 0.001,
            initial_amounts_mol: amount_map(&[("A", 1.0)]),
        };
        let unordered = solve_kinetics(
            &model,
            &base_input,
            &[2.0, 1.0],
            &KineticsOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(unordered, KineticsError::InvalidInput(_)));
        let unknown = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k: 298.15,
                volume_m3: 0.001,
                initial_amounts_mol: amount_map(&[("missing", 1.0)]),
            },
            &[1.0],
            &KineticsOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(unknown, KineticsError::InvalidInput(_)));
        let negative = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k: 298.15,
                volume_m3: 0.001,
                initial_amounts_mol: amount_map(&[("A", -1.0)]),
            },
            &[1.0],
            &KineticsOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(negative, KineticsError::InvalidInput(_)));
        let bad_volume = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k: 298.15,
                volume_m3: 0.0,
                initial_amounts_mol: amount_map(&[("A", 1.0)]),
            },
            &[1.0],
            &KineticsOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(bad_volume, KineticsError::InvalidInput(_)));

        // Reaction A -> B with unbalanced formulas is rejected by the
        // post-solve element conservation check.
        let mut unbalanced = first_order_model(1.0, 0.0);
        unbalanced.species[1] = species("B", &[("O", 2)], 0);
        let error = solve_kinetics(
            &unbalanced,
            &base_input,
            &[1.0],
            &KineticsOptions::default(),
        )
        .unwrap_err();
        assert!(matches!(error, KineticsError::Conservation(_)));
    }

    #[test]
    fn charged_second_order_reaction_conserves_charge_and_elements() {
        let model = KineticsModel {
            id: "synthetic-charged".to_owned(),
            name: "Synthetic charged second-order fixture".to_owned(),
            species: vec![
                species("H+", &[("H", 1)], 1),
                species("Cl-", &[("Cl", 1)], -1),
                species("HCl", &[("H", 1), ("Cl", 1)], 0),
            ],
            reactions: vec![KineticReaction {
                id: "association".to_owned(),
                reaction_id: "r_association".to_owned(),
                terms: vec![(0, -1.0), (1, -1.0), (2, 1.0)],
                rate_law: KineticRateLaw::MassAction {
                    orders: vec![(0, 1.0), (1, 1.0)],
                    pre_exponential_si: 1.0e-3,
                    activation_energy_j_per_mol: 0.0,
                    total_order: 2,
                    temperature_range: (273.15, 373.15),
                },
                source: "synthetic".to_owned(),
                accuracy: AccuracyLabel::Unknown,
            }],
            accuracy: AccuracyLabel::Unknown,
            note: Some("Synthetic test fixture; not scientific data.".to_owned()),
        };
        let solution = solve_kinetics(
            &model,
            &KineticsInput {
                temperature_k: 298.15,
                volume_m3: 0.001,
                initial_amounts_mol: amount_map(&[("H+", 1.0), ("Cl-", 1.0)]),
            },
            &[0.0, 10.0],
            &KineticsOptions::default(),
        )
        .unwrap();
        assert!(solution.charge_balance_mol.abs() < 1.0e-12);
        assert!(solution.max_element_relative_residual < 1.0e-10);
        let final_state = solution.states.last().unwrap();
        assert!((final_state.amounts_mol[0] - final_state.amounts_mol[1]).abs() < 1.0e-12);
        assert!((final_state.amounts_mol[0] + final_state.amounts_mol[2] - 1.0).abs() < 1.0e-10);
    }
}
