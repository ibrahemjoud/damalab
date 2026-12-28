//! Aqueous acid/base equilibrium by constrained Gibbs-energy minimisation.
//!
//! The solver minimises the dimensionless Gibbs energy
//! `G/(RT) = sum_i n_i (mu_i^0/(RT) + ln a_i)` subject to element and charge
//! balances and `n_i > 0`. It solves the equivalent KKT system: element and
//! charge balances plus mass-action equations for the independent reactions.
//! Log-molality variables keep trace species well scaled.
//!
//! Activity coefficients are supplied by an [`ActivityModel`] implementation.
//! The M3 implementation is the Davies equation with an explicitly supplied,
//! temperature-valid parameter. Water activity is the ideal mole-fraction
//! approximation, documented in the returned solution and in reports.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::accuracy::AccuracyLabel;
use crate::units::{STANDARD_PRESSURE_PA, STANDARD_TEMPERATURE_K};

/// Molar gas constant in J/(mol*K) (exact SI value).
pub const GAS_CONSTANT_J_PER_MOL_K: f64 = 8.314_462_618;

const LN_10: f64 = std::f64::consts::LN_10;
const BALANCE_RELATIVE_TOLERANCE: f64 = 1.0e-10;
const MASS_ACTION_LOG10_TOLERANCE: f64 = 1.0e-9;
const MAX_NEWTON_ITERATIONS: usize = 100;
const LOG_LOWER_BOUND: f64 = -700.0;
const LOG_UPPER_BOUND: f64 = 100.0;

/// Method description attached to every successful solution.
pub const EQUILIBRIUM_METHOD: &str = "Constrained Gibbs-energy minimisation solved as KKT mass-action + element/charge balance equations with self-consistent activity coefficients; damped Newton in log-molality variables";

/// A one-parameter temperature-dependent equilibrium constant model for a
/// reaction written left-to-right.
#[derive(Debug, Clone, PartialEq)]
pub enum Log10KModel {
    /// Constant `log10 K`.
    Constant(f64),
    /// Constant-enthalpy van't Hoff extrapolation from 298.15 K.
    VanTHoff {
        /// `log10 K` at 298.15 K.
        log10_k_298: f64,
        /// Reaction enthalpy in J/mol, treated as temperature independent.
        delta_h_j_per_mol: f64,
    },
    /// PHREEQC analytical expression with up to six coefficients:
    /// `A1 + A2*T + A3/T + A4*log10(T) + A5/T^2 + A6*T^2`, `T` in kelvin.
    Analytical {
        /// Coefficients `A1..An` in source order (`n` between 1 and 6).
        coefficients: Vec<f64>,
    },
}

impl Log10KModel {
    /// Validate finite coefficients and supported arity.
    pub fn validate(&self) -> Result<(), EquilibriumError> {
        match self {
            Self::Constant(value) => {
                if value.is_finite() {
                    Ok(())
                } else {
                    Err(EquilibriumError::InvalidModel(
                        "log10 K constant must be finite".to_owned(),
                    ))
                }
            }
            Self::VanTHoff {
                log10_k_298,
                delta_h_j_per_mol,
            } => {
                if log10_k_298.is_finite() && delta_h_j_per_mol.is_finite() {
                    Ok(())
                } else {
                    Err(EquilibriumError::InvalidModel(
                        "van't Hoff log10 K and delta H must be finite".to_owned(),
                    ))
                }
            }
            Self::Analytical { coefficients } => {
                if coefficients.is_empty() || coefficients.len() > 6 {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "analytical log10 K model requires 1 to 6 coefficients, got {}",
                        coefficients.len()
                    )));
                }
                if coefficients.iter().any(|value| !value.is_finite()) {
                    return Err(EquilibriumError::InvalidModel(
                        "analytical log10 K coefficients must be finite".to_owned(),
                    ));
                }
                Ok(())
            }
        }
    }

    /// Evaluate `log10 K` at an absolute temperature in kelvin.
    pub fn log10_k(&self, temperature_k: f64) -> Result<f64, EquilibriumError> {
        if !temperature_k.is_finite() || temperature_k <= 0.0 {
            return Err(EquilibriumError::InvalidInput(format!(
                "temperature must be finite and positive, got {temperature_k} K"
            )));
        }
        self.validate()?;
        let value = match self {
            Self::Constant(value) => *value,
            Self::VanTHoff {
                log10_k_298,
                delta_h_j_per_mol,
            } => {
                log10_k_298
                    - (delta_h_j_per_mol / (GAS_CONSTANT_J_PER_MOL_K * LN_10))
                        * (1.0 / temperature_k - 1.0 / STANDARD_TEMPERATURE_K)
            }
            Self::Analytical { coefficients } => {
                let c = |index: usize| coefficients.get(index).copied().unwrap_or(0.0);
                c(0) + c(1) * temperature_k
                    + c(2) / temperature_k
                    + c(3) * temperature_k.log10()
                    + c(4) / (temperature_k * temperature_k)
                    + c(5) * temperature_k * temperature_k
            }
        };
        if value.is_finite() {
            Ok(value)
        } else {
            Err(EquilibriumError::Numerical(format!(
                "log10 K evaluation produced a non-finite value at {temperature_k} K"
            )))
        }
    }
}

/// One aqueous species in a validated equilibrium model.
#[derive(Debug, Clone, PartialEq)]
pub struct AqueousSpecies {
    /// Stable identifier (for example `H+`).
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Charge in units of the elementary charge.
    pub charge: i32,
    /// Element counts per formula unit.
    pub composition: BTreeMap<String, u32>,
    /// True for the solvent species.
    pub is_solvent: bool,
}

/// One independent homogeneous reaction with its `log10 K(T)` model.
#[derive(Debug, Clone, PartialEq)]
pub struct ReactionEquilibrium {
    /// Stable reaction identifier.
    pub id: String,
    /// Net stoichiometric coefficients: products positive, reactants negative.
    pub terms: Vec<(usize, f64)>,
    /// Temperature-dependent `log10 K` model.
    pub log10_k: Log10KModel,
    /// Inclusive valid temperature range in kelvin from the curated data.
    pub temperature_range: (f64, f64),
    /// Weakest accuracy label among the reaction's data inputs.
    pub accuracy: AccuracyLabel,
}

/// Validated aqueous equilibrium model independent of any data-pack format.
#[derive(Debug, Clone, PartialEq)]
pub struct AqueousModel {
    /// Model identifier.
    pub id: String,
    /// Human-readable model name.
    pub name: String,
    /// Aqueous species.
    pub species: Vec<AqueousSpecies>,
    /// Independent reactions.
    pub reactions: Vec<ReactionEquilibrium>,
    /// Basis species indices used to define the standard-state potential gauge.
    pub basis_species: Vec<usize>,
    /// Index of the solvent species.
    pub solvent_index: usize,
    /// Solvent molar mass in kg/mol.
    pub solvent_molar_mass_kg_per_mol: f64,
    /// Weakest accuracy label among the model's data inputs.
    pub accuracy: AccuracyLabel,
    /// Standard-state and convention notes from the data pack.
    pub standard_state_note: String,
}

impl AqueousModel {
    /// Construct and validate an aqueous model.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: String,
        name: String,
        species: Vec<AqueousSpecies>,
        reactions: Vec<ReactionEquilibrium>,
        basis_species: Vec<usize>,
        solvent_index: usize,
        solvent_molar_mass_kg_per_mol: f64,
        accuracy: AccuracyLabel,
        standard_state_note: String,
    ) -> Result<Self, EquilibriumError> {
        if id.trim().is_empty() {
            return Err(EquilibriumError::InvalidModel(
                "model id must not be empty".to_owned(),
            ));
        }
        if name.trim().is_empty() {
            return Err(EquilibriumError::InvalidModel(
                "model name must not be empty".to_owned(),
            ));
        }
        if species.is_empty() {
            return Err(EquilibriumError::InvalidModel(
                "model must contain at least one species".to_owned(),
            ));
        }
        if !solvent_molar_mass_kg_per_mol.is_finite() || solvent_molar_mass_kg_per_mol <= 0.0 {
            return Err(EquilibriumError::InvalidModel(
                "solvent molar mass must be finite and positive".to_owned(),
            ));
        }
        if standard_state_note.trim().is_empty() {
            return Err(EquilibriumError::InvalidModel(
                "standard-state note must not be empty".to_owned(),
            ));
        }
        if solvent_index >= species.len() || !species[solvent_index].is_solvent {
            return Err(EquilibriumError::InvalidModel(
                "solvent index must reference a species marked as solvent".to_owned(),
            ));
        }
        let mut ids = BTreeSet::new();
        let mut solvent_count = 0usize;
        for (index, item) in species.iter().enumerate() {
            if item.id.trim().is_empty() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "species index {index} has an empty id"
                )));
            }
            if !ids.insert(item.id.as_str()) {
                return Err(EquilibriumError::InvalidModel(format!(
                    "duplicate species id `{}`",
                    item.id
                )));
            }
            if item.is_solvent {
                solvent_count += 1;
            }
            if item.composition.is_empty()
                || item
                    .composition
                    .iter()
                    .any(|(element, count)| element.trim().is_empty() || *count == 0)
            {
                return Err(EquilibriumError::InvalidModel(format!(
                    "species `{}` must have a non-empty composition with positive counts",
                    item.id
                )));
            }
        }
        if solvent_count != 1 {
            return Err(EquilibriumError::InvalidModel(format!(
                "model must contain exactly one solvent species, found {solvent_count}"
            )));
        }

        let mut basis_seen = BTreeSet::new();
        for &index in &basis_species {
            if index >= species.len() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "basis species index {index} is out of range"
                )));
            }
            if !basis_seen.insert(index) {
                return Err(EquilibriumError::InvalidModel(format!(
                    "duplicate basis species index {index}"
                )));
            }
        }
        if basis_species.is_empty() {
            return Err(EquilibriumError::InvalidModel(
                "model must declare at least one basis species".to_owned(),
            ));
        }

        if reactions.is_empty() {
            return Err(EquilibriumError::InvalidModel(
                "model must declare at least one reaction".to_owned(),
            ));
        }
        if basis_species.len() + reactions.len() != species.len() {
            return Err(EquilibriumError::InvalidModel(format!(
                "basis species ({}) + reactions ({}) must equal species ({}): standard-state potentials would be under- or over-determined",
                basis_species.len(),
                reactions.len(),
                species.len()
            )));
        }

        let mut reaction_ids = BTreeSet::new();
        for reaction in &reactions {
            if reaction.id.trim().is_empty() {
                return Err(EquilibriumError::InvalidModel(
                    "reaction id must not be empty".to_owned(),
                ));
            }
            if !reaction_ids.insert(reaction.id.as_str()) {
                return Err(EquilibriumError::InvalidModel(format!(
                    "duplicate reaction id `{}`",
                    reaction.id
                )));
            }
            if reaction.terms.is_empty() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "reaction `{}` has no stoichiometric terms",
                    reaction.id
                )));
            }
            reaction.log10_k.validate()?;
            let (min_k, max_k) = reaction.temperature_range;
            if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
                return Err(EquilibriumError::InvalidModel(format!(
                    "reaction `{}` has an invalid temperature range [{min_k}, {max_k}] K",
                    reaction.id
                )));
            }
            let mut seen_species = BTreeSet::new();
            let mut charge_balance = 0.0;
            let mut element_balance: BTreeMap<&str, f64> = BTreeMap::new();
            for &(species_index, coefficient) in &reaction.terms {
                if species_index >= species.len() {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "reaction `{}` references species index {species_index} out of range",
                        reaction.id
                    )));
                }
                if !coefficient.is_finite() || coefficient == 0.0 {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "reaction `{}` has a non-finite or zero coefficient",
                        reaction.id
                    )));
                }
                if !seen_species.insert(species_index) {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "reaction `{}` repeats species index {species_index}",
                        reaction.id
                    )));
                }
                let item = &species[species_index];
                charge_balance += f64::from(item.charge) * coefficient;
                for (element, count) in &item.composition {
                    *element_balance.entry(element.as_str()).or_insert(0.0) +=
                        f64::from(*count) * coefficient;
                }
            }
            let tolerance = 1.0e-8;
            if charge_balance.abs() > tolerance
                || element_balance
                    .values()
                    .any(|value| value.abs() > tolerance)
            {
                return Err(EquilibriumError::InvalidModel(format!(
                    "reaction `{}` is not element- or charge-balanced",
                    reaction.id
                )));
            }
        }

        let model = Self {
            id,
            name,
            species,
            reactions,
            basis_species,
            solvent_index,
            solvent_molar_mass_kg_per_mol,
            accuracy,
            standard_state_note,
        };
        // Verify that the standard-state potential equations are solvable.
        let _ = model.standard_potentials(STANDARD_TEMPERATURE_K)?;
        Ok(model)
    }

    /// Compute dimensionless standard molar Gibbs energies `mu^0/(RT)` by
    /// setting every basis species to zero (a gauge choice) and solving the
    /// reaction `Delta G^0 = -RT ln K` equations for non-basis species.
    fn standard_potentials(&self, temperature_k: f64) -> Result<Vec<f64>, EquilibriumError> {
        let basis: BTreeSet<usize> = self.basis_species.iter().copied().collect();
        let non_basis: Vec<usize> = (0..self.species.len())
            .filter(|index| !basis.contains(index))
            .collect();
        if non_basis.len() != self.reactions.len() {
            return Err(EquilibriumError::InvalidModel(format!(
                "standard-potential system has {} unknowns and {} reactions",
                non_basis.len(),
                self.reactions.len()
            )));
        }
        let column = |species_index: usize| -> Option<usize> {
            non_basis.iter().position(|index| *index == species_index)
        };
        let mut matrix = vec![vec![0.0; non_basis.len()]; self.reactions.len()];
        let mut rhs = vec![0.0; self.reactions.len()];
        for (row, reaction) in self.reactions.iter().enumerate() {
            for &(species_index, coefficient) in &reaction.terms {
                if let Some(col) = column(species_index) {
                    matrix[row][col] += coefficient;
                }
            }
            rhs[row] = -LN_10 * reaction.log10_k.log10_k(temperature_k)?;
        }
        let solution = solve_linear_system(&mut matrix, &mut rhs).map_err(|_| {
            EquilibriumError::InvalidModel(
                "reaction equations do not determine unique standard-state potentials for the declared basis"
                    .to_owned(),
            )
        })?;
        let mut potentials = vec![0.0; self.species.len()];
        for (col, &species_index) in non_basis.iter().enumerate() {
            potentials[species_index] = solution[col];
        }
        Ok(potentials)
    }

    /// Find the hydrogen-ion species used for pH: a species whose composition
    /// is exactly one H atom and whose charge is `+1`.
    #[must_use]
    pub fn hydrogen_ion_index(&self) -> Option<usize> {
        self.species.iter().position(|species| {
            species.charge == 1
                && species.composition.len() == 1
                && species.composition.get("H").copied() == Some(1)
        })
    }
}

/// Error returned by an activity-coefficient model.
#[derive(Debug, Clone, PartialEq)]
pub enum ActivityError {
    /// Requested temperature is outside the model's valid range.
    UnsupportedTemperature {
        /// Requested temperature in kelvin.
        temperature_k: f64,
        /// Lower valid bound in kelvin.
        min_k: f64,
        /// Upper valid bound in kelvin.
        max_k: f64,
    },
    /// Ionic strength was negative or non-finite.
    InvalidIonicStrength(f64),
    /// Invalid model parameter.
    InvalidParameter(String),
    /// Non-finite numerical result.
    Numerical(String),
}

impl fmt::Display for ActivityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            } => write!(
                f,
                "temperature {temperature_k} K is outside the activity model's valid range [{min_k}, {max_k}] K"
            ),
            Self::InvalidIonicStrength(value) => {
                write!(f, "invalid ionic strength {value} mol/kg")
            }
            Self::InvalidParameter(message) => {
                write!(f, "invalid activity-model parameter: {message}")
            }
            Self::Numerical(message) => write!(f, "activity-model numerical error: {message}"),
        }
    }
}

impl std::error::Error for ActivityError {}

/// Replaceable aqueous activity-coefficient model.
pub trait ActivityModel {
    /// Stable model name for reports.
    fn name(&self) -> &'static str;
    /// Inclusive valid temperature range in kelvin.
    fn valid_temperature_range(&self) -> (f64, f64);
    /// Accuracy label of the activity-model parameters.
    fn accuracy(&self) -> AccuracyLabel;
    /// Optional ionic-strength warning threshold in mol/kg.
    fn ionic_strength_warning_threshold(&self) -> Option<f64> {
        None
    }
    /// Return `(ln gamma, d ln gamma / d I)` for a species charge at the
    /// given temperature and ionic strength (mol/kg).
    fn ln_gamma_and_derivative(
        &self,
        temperature_k: f64,
        ionic_strength_mol_per_kg: f64,
        charge: i32,
    ) -> Result<(f64, f64), ActivityError>;
}

/// Davies activity model.
///
/// `log10 gamma = -A z^2 (sqrt(I)/(1 + sqrt(I)) - 0.3 I)`.
/// The parameter `A` and its valid temperature range are supplied by data,
/// not hardcoded in the solver. The model does not invent a temperature
/// dependence for `A`: outside the supplied range it returns an error.
#[derive(Debug, Clone, PartialEq)]
pub struct DaviesActivity {
    debye_huckel_a: f64,
    temperature_range: (f64, f64),
    ionic_strength_warning_mol_per_kg: f64,
    accuracy: AccuracyLabel,
}

impl DaviesActivity {
    /// Construct a Davies model from sourced parameters.
    pub fn new(
        debye_huckel_a: f64,
        temperature_range: (f64, f64),
        ionic_strength_warning_mol_per_kg: f64,
        accuracy: AccuracyLabel,
    ) -> Result<Self, ActivityError> {
        if !debye_huckel_a.is_finite() || debye_huckel_a <= 0.0 {
            return Err(ActivityError::InvalidParameter(
                "Debye-Huckel A must be finite and positive".to_owned(),
            ));
        }
        let (min_k, max_k) = temperature_range;
        if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
            return Err(ActivityError::InvalidParameter(format!(
                "invalid temperature range [{min_k}, {max_k}] K"
            )));
        }
        if !ionic_strength_warning_mol_per_kg.is_finite()
            || ionic_strength_warning_mol_per_kg <= 0.0
        {
            return Err(ActivityError::InvalidParameter(
                "ionic-strength warning threshold must be finite and positive".to_owned(),
            ));
        }
        Ok(Self {
            debye_huckel_a,
            temperature_range,
            ionic_strength_warning_mol_per_kg,
            accuracy,
        })
    }

    /// Supplied Debye-Huckel `A` parameter.
    #[must_use]
    pub fn debye_huckel_a(&self) -> f64 {
        self.debye_huckel_a
    }
}

impl ActivityModel for DaviesActivity {
    fn name(&self) -> &'static str {
        "Davies"
    }

    fn valid_temperature_range(&self) -> (f64, f64) {
        self.temperature_range
    }

    fn accuracy(&self) -> AccuracyLabel {
        self.accuracy
    }

    fn ionic_strength_warning_threshold(&self) -> Option<f64> {
        Some(self.ionic_strength_warning_mol_per_kg)
    }

    fn ln_gamma_and_derivative(
        &self,
        temperature_k: f64,
        ionic_strength_mol_per_kg: f64,
        charge: i32,
    ) -> Result<(f64, f64), ActivityError> {
        let (min_k, max_k) = self.temperature_range;
        if !temperature_in_range(temperature_k, min_k, max_k) {
            return Err(ActivityError::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            });
        }
        if !ionic_strength_mol_per_kg.is_finite() || ionic_strength_mol_per_kg < 0.0 {
            return Err(ActivityError::InvalidIonicStrength(
                ionic_strength_mol_per_kg,
            ));
        }
        if charge == 0 || ionic_strength_mol_per_kg == 0.0 {
            return Ok((0.0, 0.0));
        }
        let z2 = f64::from(charge) * f64::from(charge);
        let sqrt_i = ionic_strength_mol_per_kg.sqrt();
        let denominator = 1.0 + sqrt_i;
        let function = sqrt_i / denominator - 0.3 * ionic_strength_mol_per_kg;
        let derivative = 1.0 / (2.0 * sqrt_i * denominator * denominator) - 0.3;
        let ln_gamma = -LN_10 * self.debye_huckel_a * z2 * function;
        let d_ln_gamma_d_i = -LN_10 * self.debye_huckel_a * z2 * derivative;
        if ln_gamma.is_finite() && d_ln_gamma_d_i.is_finite() {
            Ok((ln_gamma, d_ln_gamma_d_i))
        } else {
            Err(ActivityError::Numerical(
                "Davies evaluation produced a non-finite value".to_owned(),
            ))
        }
    }
}

fn temperature_in_range(temperature_k: f64, min_k: f64, max_k: f64) -> bool {
    temperature_k.is_finite() && temperature_k >= min_k - 1.0e-9 && temperature_k <= max_k + 1.0e-9
}

/// Input state for one equilibrium calculation.
#[derive(Debug, Clone, PartialEq)]
pub struct EquilibriumInput {
    /// Absolute temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal. M3 supports only 1 bar.
    pub pressure_pa: f64,
    /// Mass of solvent water in kilograms.
    pub water_mass_kg: f64,
    /// Element amounts added as neutral reagents, in moles. Solvent element
    /// totals are added by the solver from the solvent molar mass.
    pub added_elements_mol: BTreeMap<String, f64>,
}

impl EquilibriumInput {
    /// Create an input with 1 kg water at 1 bar and no added solutes.
    #[must_use]
    pub fn pure_water(temperature_k: f64) -> Self {
        Self {
            temperature_k,
            pressure_pa: STANDARD_PRESSURE_PA,
            water_mass_kg: 1.0,
            added_elements_mol: BTreeMap::new(),
        }
    }
}

/// One active species in a solved equilibrium state.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeciesResult {
    /// Species identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Charge in units of the elementary charge.
    pub charge: i32,
    /// Molality in mol/kg solvent.
    pub molality_mol_per_kg: f64,
    /// Activity coefficient (dimensionless).
    pub activity_coefficient: f64,
    /// Activity relative to the 1 mol/kg standard state (or mole fraction
    /// for the solvent).
    pub activity: f64,
    /// Amount in moles in the solution.
    pub amount_mol: f64,
}

/// Element or charge balance comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct BalanceResidual {
    /// Input total in moles (for charge: net charge in mol of elementary
    /// charge).
    pub input_mol: f64,
    /// Calculated total in moles.
    pub calculated_mol: f64,
    /// Signed difference `calculated - input`.
    pub residual_mol: f64,
    /// Absolute residual divided by max(|input|, |calculated|), or zero when
    /// both are zero.
    pub relative_residual: f64,
}

/// Convergence and conservation diagnostics.
#[derive(Debug, Clone, PartialEq)]
pub struct ResidualReport {
    /// True when all solver tolerances were satisfied.
    pub converged: bool,
    /// Maximum absolute mass-action residual in log10 units among active
    /// reactions.
    pub max_mass_action_log10_residual: f64,
    /// Maximum relative element-balance residual.
    pub max_element_relative_residual: f64,
    /// Net charge in moles of elementary charge.
    pub charge_balance_mol: f64,
    /// Absolute charge divided by the sum of absolute ionic amounts.
    pub charge_relative_residual: f64,
    /// Per-element balance comparisons.
    pub element_balances: BTreeMap<String, BalanceResidual>,
    /// Charge balance comparison.
    pub charge_balance: BalanceResidual,
}

/// Validated equilibrium result.
#[derive(Debug, Clone, PartialEq)]
pub struct EquilibriumSolution {
    /// Input temperature in kelvin.
    pub temperature_k: f64,
    /// Input pressure in pascal.
    pub pressure_pa: f64,
    /// `pH = -log10(a_H+)`, or `None` when the model has no H+ species.
    pub ph: Option<f64>,
    /// Ionic strength on the molality scale (mol/kg).
    pub ionic_strength_mol_per_kg: f64,
    /// Water activity (ideal mole-fraction model in M3).
    pub water_activity: f64,
    /// Solvent amount in moles.
    pub solvent_amount_mol: f64,
    /// Active species results.
    pub species: Vec<SpeciesResult>,
    /// Species excluded because an element they contain has zero input total.
    pub excluded_species: Vec<String>,
    /// Relative Gibbs energy `G/(RT)` in the chosen standard-state gauge.
    pub gibbs_energy_over_rt: f64,
    /// Solver iterations used.
    pub iterations: usize,
    /// Model name (`Gibbs minimisation / KKT`).
    pub method: &'static str,
    /// Activity model name.
    pub activity_model: String,
    /// Standard-state convention note from the model data.
    pub standard_state_note: String,
    /// Weakest accuracy label of all inputs and model-range adjustments.
    pub accuracy: AccuracyLabel,
    /// Non-fatal warnings (for example ionic strength above the Davies
    /// warning threshold).
    pub warnings: Vec<String>,
    /// Conservation and convergence diagnostics.
    pub residuals: ResidualReport,
}

/// Error returned while validating or solving an equilibrium problem.
#[derive(Debug, Clone, PartialEq)]
pub enum EquilibriumError {
    /// Invalid or inconsistent model definition.
    InvalidModel(String),
    /// Invalid input state.
    InvalidInput(String),
    /// Pressure outside the M3 1-bar scope.
    UnsupportedPressure(f64),
    /// Temperature outside a model component's valid range.
    TemperatureOutOfRange {
        /// Component name.
        component: String,
        /// Requested temperature in kelvin.
        temperature_k: f64,
        /// Lower valid bound in kelvin.
        min_k: f64,
        /// Upper valid bound in kelvin.
        max_k: f64,
    },
    /// Activity-model failure.
    Activity(ActivityError),
    /// Linear system was singular.
    SingularMatrix(String),
    /// Solver did not converge; carries the last diagnostics.
    NonConvergence {
        /// Iterations attempted.
        iterations: usize,
        /// Last maximum mass-action residual in log10 units.
        max_mass_action_log10_residual: f64,
        /// Last maximum relative balance residual.
        max_balance_relative_residual: f64,
        /// Explanation.
        message: String,
    },
    /// Non-finite numerical result.
    Numerical(String),
}

impl fmt::Display for EquilibriumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidModel(message) => write!(f, "invalid equilibrium model: {message}"),
            Self::InvalidInput(message) => write!(f, "invalid equilibrium input: {message}"),
            Self::UnsupportedPressure(value) => write!(
                f,
                "pressure {value} Pa is unsupported in M3; only 100000 Pa (1 bar) is implemented"
            ),
            Self::TemperatureOutOfRange {
                component,
                temperature_k,
                min_k,
                max_k,
            } => write!(
                f,
                "{component} is not valid at {temperature_k} K; curated range is [{min_k}, {max_k}] K"
            ),
            Self::Activity(error) => write!(f, "{error}"),
            Self::SingularMatrix(message) => {
                write!(f, "singular equilibrium Jacobian/system: {message}")
            }
            Self::NonConvergence {
                iterations,
                max_mass_action_log10_residual,
                max_balance_relative_residual,
                message,
            } => write!(
                f,
                "equilibrium solver did not converge after {iterations} iterations (mass-action residual {max_mass_action_log10_residual:.3e} log10, balance residual {max_balance_relative_residual:.3e}): {message}"
            ),
            Self::Numerical(message) => write!(f, "equilibrium numerical error: {message}"),
        }
    }
}

impl std::error::Error for EquilibriumError {}

impl From<ActivityError> for EquilibriumError {
    fn from(value: ActivityError) -> Self {
        Self::Activity(value)
    }
}

struct ActiveSystem {
    active_species: Vec<usize>,
    active_reactions: Vec<usize>,
    solute_local: Vec<usize>,
    solvent_local: usize,
    constraint_rows: Vec<Vec<f64>>,
    constraint_totals: Vec<f64>,
    reaction_rows: Vec<Vec<f64>>,
    element_totals: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConstraintKind {
    Element(String),
    Charge,
}

struct EvalState {
    active_molalities: Vec<f64>,
    solvent_moles: f64,
    ionic_strength: f64,
    ln_gammas: Vec<f64>,
    ln_water_activity: f64,
    residual: Vec<f64>,
    jacobian: Vec<Vec<f64>>,
}

/// Solve one aqueous equilibrium problem.
pub fn solve_equilibrium(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
) -> Result<EquilibriumSolution, EquilibriumError> {
    validate_input(model, activity, input)?;

    let solvent_amount_initial = input.water_mass_kg / model.solvent_molar_mass_kg_per_mol;
    if !solvent_amount_initial.is_finite() || solvent_amount_initial <= 0.0 {
        return Err(EquilibriumError::InvalidInput(
            "water mass and solvent molar mass give a non-positive solvent amount".to_owned(),
        ));
    }
    let mut element_totals: BTreeMap<String, f64> = BTreeMap::new();
    let solvent = &model.species[model.solvent_index];
    for (element, count) in &solvent.composition {
        element_totals.insert(element.clone(), f64::from(*count) * solvent_amount_initial);
    }

    let model_elements: BTreeSet<String> = model
        .species
        .iter()
        .flat_map(|species| species.composition.keys().cloned())
        .collect();
    for (element, amount) in &input.added_elements_mol {
        if !amount.is_finite() || *amount < 0.0 {
            return Err(EquilibriumError::InvalidInput(format!(
                "added amount for element `{element}` must be finite and non-negative"
            )));
        }
        if *amount > 0.0 && !model_elements.contains(element) {
            return Err(EquilibriumError::InvalidInput(format!(
                "element `{element}` is not present in the equilibrium model"
            )));
        }
        if *amount > 0.0 {
            *element_totals.entry(element.clone()).or_insert(0.0) += *amount;
        }
    }

    let system = build_active_system(model, &element_totals)?;
    let guesses = initial_guesses(
        model,
        &system,
        &element_totals,
        solvent_amount_initial,
        input.water_mass_kg,
    );
    let mut last_error: Option<EquilibriumError> = None;
    for guess in guesses {
        match attempt_solve(model, activity, input, &system, guess) {
            Ok(solution) => return Ok(solution),
            Err(error @ EquilibriumError::NonConvergence { .. }) => {
                last_error = Some(error);
            }
            Err(other) => return Err(other),
        }
    }
    Err(
        last_error.unwrap_or_else(|| EquilibriumError::NonConvergence {
            iterations: 0,
            max_mass_action_log10_residual: f64::INFINITY,
            max_balance_relative_residual: f64::INFINITY,
            message: "no starting points were available".to_owned(),
        }),
    )
}

fn validate_input(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
) -> Result<(), EquilibriumError> {
    if !input.temperature_k.is_finite() || input.temperature_k <= 0.0 {
        return Err(EquilibriumError::InvalidInput(format!(
            "temperature must be finite and positive, got {} K",
            input.temperature_k
        )));
    }
    if !input.pressure_pa.is_finite() {
        return Err(EquilibriumError::InvalidInput(
            "pressure must be finite".to_owned(),
        ));
    }
    if (input.pressure_pa - STANDARD_PRESSURE_PA).abs() > 1.0e-6 {
        return Err(EquilibriumError::UnsupportedPressure(input.pressure_pa));
    }
    if !input.water_mass_kg.is_finite() || input.water_mass_kg <= 0.0 {
        return Err(EquilibriumError::InvalidInput(format!(
            "water mass must be finite and positive, got {} kg",
            input.water_mass_kg
        )));
    }
    let (min_k, max_k) = activity.valid_temperature_range();
    if !temperature_in_range(input.temperature_k, min_k, max_k) {
        return Err(EquilibriumError::TemperatureOutOfRange {
            component: format!("activity model {}", activity.name()),
            temperature_k: input.temperature_k,
            min_k,
            max_k,
        });
    }
    for reaction in &model.reactions {
        let (min_k, max_k) = reaction.temperature_range;
        if !temperature_in_range(input.temperature_k, min_k, max_k) {
            return Err(EquilibriumError::TemperatureOutOfRange {
                component: format!("reaction `{}`", reaction.id),
                temperature_k: input.temperature_k,
                min_k,
                max_k,
            });
        }
    }
    Ok(())
}

fn build_active_system(
    model: &AqueousModel,
    element_totals: &BTreeMap<String, f64>,
) -> Result<ActiveSystem, EquilibriumError> {
    let positive_elements: BTreeSet<&str> = element_totals
        .iter()
        .filter(|(_, amount)| **amount > 0.0)
        .map(|(element, _)| element.as_str())
        .collect();

    let mut active_species = Vec::new();
    for (index, species) in model.species.iter().enumerate() {
        let active = species.is_solvent
            || species
                .composition
                .keys()
                .all(|element| positive_elements.contains(element.as_str()));
        if active {
            active_species.push(index);
        }
    }
    let solvent_local = active_species
        .iter()
        .position(|index| *index == model.solvent_index)
        .ok_or_else(|| {
            EquilibriumError::InvalidModel("solvent species was not activated".to_owned())
        })?;
    let solute_local: Vec<usize> = (0..active_species.len())
        .filter(|index| *index != solvent_local)
        .collect();
    let local_of = |original: usize| -> Option<usize> {
        active_species.iter().position(|index| *index == original)
    };

    for element in &positive_elements {
        let has_species = active_species.iter().any(|&index| {
            model.species[index]
                .composition
                .get(*element)
                .copied()
                .unwrap_or(0)
                > 0
        });
        if !has_species {
            return Err(EquilibriumError::InvalidInput(format!(
                "element `{element}` has a positive total but no active species"
            )));
        }
    }

    let mut active_reactions = Vec::new();
    for (index, reaction) in model.reactions.iter().enumerate() {
        if reaction
            .terms
            .iter()
            .all(|(species_index, _)| local_of(*species_index).is_some())
        {
            active_reactions.push(index);
        }
    }

    let active_elements: BTreeSet<String> = active_species
        .iter()
        .flat_map(|&index| model.species[index].composition.keys().cloned())
        .collect();

    let mut all_constraint_rows: Vec<(ConstraintKind, Vec<f64>, f64)> = Vec::new();
    for element in &active_elements {
        let row: Vec<f64> = active_species
            .iter()
            .map(|&index| {
                f64::from(
                    model.species[index]
                        .composition
                        .get(element)
                        .copied()
                        .unwrap_or(0),
                )
            })
            .collect();
        all_constraint_rows.push((
            ConstraintKind::Element(element.clone()),
            row,
            element_totals.get(element).copied().unwrap_or(0.0),
        ));
    }
    let charge_row: Vec<f64> = active_species
        .iter()
        .map(|&index| f64::from(model.species[index].charge))
        .collect();
    all_constraint_rows.push((ConstraintKind::Charge, charge_row, 0.0));

    let matrix: Vec<Vec<f64>> = all_constraint_rows
        .iter()
        .map(|(_, row, _)| row.clone())
        .collect();
    let rank = matrix_rank(&matrix)?;
    if rank != select_independent_rows(&matrix)?.len() {
        return Err(EquilibriumError::Numerical(
            "inconsistent constraint rank calculation".to_owned(),
        ));
    }
    // Check augmented consistency for redundant rows.
    let augmented_rows: Vec<Vec<f64>> = all_constraint_rows
        .iter()
        .map(|(_, row, rhs)| {
            let mut extended = row.clone();
            extended.push(*rhs);
            extended
        })
        .collect();
    let augmented_rank = matrix_rank(&augmented_rows)?;
    if augmented_rank != rank {
        return Err(EquilibriumError::InvalidInput(
            "element/charge totals are inconsistent with the model constraints".to_owned(),
        ));
    }
    let selected = select_independent_rows(&matrix)?;
    let mut constraint_rows = Vec::with_capacity(selected.len());
    let mut constraint_totals = Vec::with_capacity(selected.len());
    for &row_index in &selected {
        constraint_rows.push(matrix[row_index].clone());
        constraint_totals.push(all_constraint_rows[row_index].2);
    }

    let active_species_count = active_species.len();
    let reaction_count = active_reactions.len();
    if selected.len() + reaction_count != active_species_count {
        return Err(EquilibriumError::InvalidModel(format!(
            "active model has {active_species_count} species, constraint rank {} and {reaction_count} independent reactions; expected rank + reactions = species",
            selected.len()
        )));
    }

    let mut reaction_rows = Vec::with_capacity(reaction_count);
    let mut reaction_residual_rows = Vec::with_capacity(reaction_count);
    for &reaction_index in &active_reactions {
        let reaction = &model.reactions[reaction_index];
        let mut row = vec![0.0; active_species_count];
        for &(species_index, coefficient) in &reaction.terms {
            let local = local_of(species_index).ok_or_else(|| {
                EquilibriumError::InvalidModel(
                    "active reaction references inactive species".to_owned(),
                )
            })?;
            row[local] += coefficient;
        }
        reaction_rows.push(row.clone());
        reaction_residual_rows.push(row);
    }
    if matrix_rank(&reaction_rows)? != reaction_count {
        return Err(EquilibriumError::InvalidModel(
            "active reaction stoichiometry is linearly dependent".to_owned(),
        ));
    }

    // Verify each active reaction conserves the active constraint rows.
    for reaction_row in &reaction_rows {
        for constraint_row in &constraint_rows {
            let dot: f64 = reaction_row
                .iter()
                .zip(constraint_row.iter())
                .map(|(left, right)| left * right)
                .sum();
            if dot.abs() > 1.0e-8 {
                return Err(EquilibriumError::InvalidModel(
                    "reaction stoichiometry does not conserve an active element or charge"
                        .to_owned(),
                ));
            }
        }
    }

    Ok(ActiveSystem {
        active_species,
        active_reactions,
        solute_local,
        solvent_local,
        constraint_rows,
        constraint_totals,
        reaction_rows: reaction_residual_rows,
        element_totals: element_totals.clone(),
    })
}

fn initial_guesses(
    model: &AqueousModel,
    system: &ActiveSystem,
    element_totals: &BTreeMap<String, f64>,
    solvent_moles: f64,
    water_mass_kg: f64,
) -> Vec<Vec<f64>> {
    let ns = system.solute_local.len();
    let mut baseline = vec![1.0e-7_f64.ln(); ns + 1];
    baseline[ns] = solvent_moles.ln();

    fn collect_positions(
        model: &AqueousModel,
        system: &ActiveSystem,
        element: &str,
    ) -> Vec<(usize, f64)> {
        let mut found = Vec::new();
        for (position, &local) in system.solute_local.iter().enumerate() {
            let species = &model.species[system.active_species[local]];
            if let Some(count) = species.composition.get(element)
                && *count > 0
            {
                found.push((position, f64::from(*count)));
            }
        }
        found
    }

    let mut seeded = baseline.clone();
    for (element, amount) in element_totals {
        if *amount <= 0.0 || element == "H" || element == "O" {
            continue;
        }
        let positions = collect_positions(model, system, element);
        let total_coefficient: f64 = positions.iter().map(|(_, count)| *count).sum();
        if positions.is_empty() || total_coefficient <= 0.0 {
            continue;
        }
        let target_molality = amount / water_mass_kg;
        let each = target_molality / total_coefficient;
        for (position, _) in positions {
            seeded[position] = seeded[position].max(each.max(1.0e-10).ln());
        }
    }

    let mut guesses = vec![seeded, baseline];
    let total_added: f64 = element_totals
        .iter()
        .filter(|(element, _)| element.as_str() != "H" && element.as_str() != "O")
        .map(|(_, amount)| *amount)
        .sum();
    if total_added > 0.0 && ns > 0 {
        let uniform = (total_added / (water_mass_kg * ns as f64)).max(1.0e-10);
        let mut guess = vec![uniform.ln(); ns + 1];
        guess[ns] = solvent_moles.ln();
        guesses.push(guess);
    }
    guesses
}

fn attempt_solve(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    mut x: Vec<f64>,
) -> Result<EquilibriumSolution, EquilibriumError> {
    let variable_count = system.solute_local.len() + 1;
    if x.len() != variable_count {
        return Err(EquilibriumError::Numerical(
            "initial guess has the wrong length".to_owned(),
        ));
    }
    let reaction_k = evaluate_reaction_constants(model, system, input.temperature_k)?;

    let mut iterations = 0usize;
    let mut converged = false;
    for iteration in 0..MAX_NEWTON_ITERATIONS {
        let state = evaluate_state(model, activity, input, system, &reaction_k, &x, true)?;
        if is_converged(model, activity, input, system, &reaction_k, &x)? {
            converged = true;
            iterations = iteration;
            break;
        }
        let mut jacobian = state.jacobian;
        let mut rhs: Vec<f64> = state.residual.iter().map(|value| -value).collect();
        let delta = solve_linear_system(&mut jacobian, &mut rhs).map_err(|message| {
            EquilibriumError::SingularMatrix(format!("iteration {iteration}: {message}"))
        })?;
        let norm = vector_norm(&state.residual);
        let mut step = 1.0;
        let mut accepted = false;
        for _ in 0..40 {
            if step < 1.0e-12 {
                break;
            }
            let candidate: Vec<f64> = x
                .iter()
                .zip(delta.iter())
                .map(|(value, change)| value + step * change)
                .collect();
            if candidate.iter().any(|value| {
                !value.is_finite() || *value < LOG_LOWER_BOUND || *value > LOG_UPPER_BOUND
            }) {
                step *= 0.5;
                continue;
            }
            let trial = evaluate_state(
                model,
                activity,
                input,
                system,
                &reaction_k,
                &candidate,
                false,
            );
            if let Ok(trial) = trial {
                let trial_norm = vector_norm(&trial.residual);
                if trial_norm.is_finite()
                    && (trial_norm < norm * (1.0 - 1.0e-4 * step) || trial_norm < 1.0e-13)
                {
                    x = candidate;
                    accepted = true;
                    break;
                }
            }
            step *= 0.5;
        }
        if !accepted {
            let diagnostics = diagnostics(model, activity, input, system, &reaction_k, &x)?;
            return Err(EquilibriumError::NonConvergence {
                iterations: iteration,
                max_mass_action_log10_residual: diagnostics.max_mass_action_log10_residual,
                max_balance_relative_residual: diagnostics
                    .max_element_relative_residual
                    .max(diagnostics.charge_relative_residual),
                message: format!("line search failed (residual norm {norm:.3e})"),
            });
        }
        iterations = iteration + 1;
    }

    if !converged {
        let diagnostics = diagnostics(model, activity, input, system, &reaction_k, &x)?;
        return Err(EquilibriumError::NonConvergence {
            iterations,
            max_mass_action_log10_residual: diagnostics.max_mass_action_log10_residual,
            max_balance_relative_residual: diagnostics
                .max_element_relative_residual
                .max(diagnostics.charge_relative_residual),
            message: "maximum iterations reached".to_owned(),
        });
    }

    finalize_solution(model, activity, input, system, &reaction_k, &x, iterations)
}

fn evaluate_reaction_constants(
    model: &AqueousModel,
    system: &ActiveSystem,
    temperature_k: f64,
) -> Result<Vec<f64>, EquilibriumError> {
    let mut values = Vec::with_capacity(system.active_reactions.len());
    for &reaction_index in &system.active_reactions {
        values.push(
            model.reactions[reaction_index]
                .log10_k
                .log10_k(temperature_k)?,
        );
    }
    Ok(values)
}

fn evaluate_state(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    x: &[f64],
    with_jacobian: bool,
) -> Result<EvalState, EquilibriumError> {
    let ns = system.solute_local.len();
    let active_count = system.active_species.len();
    let solvent_log = x[ns];
    let solvent_moles = solvent_log.exp();
    if !solvent_moles.is_finite() || solvent_moles <= 0.0 {
        return Err(EquilibriumError::Numerical(
            "solvent amount overflowed".to_owned(),
        ));
    }
    let mw = model.solvent_molar_mass_kg_per_mol;
    let mut molalities = vec![0.0; active_count];
    for (position, &local) in system.solute_local.iter().enumerate() {
        let value = x[position].exp();
        if !value.is_finite() {
            return Err(EquilibriumError::Numerical(
                "solute molality overflowed".to_owned(),
            ));
        }
        molalities[local] = value;
    }
    let mut ionic_strength = 0.0;
    let mut sum_solute_molality = 0.0;
    for &local in &system.solute_local {
        let species = &model.species[system.active_species[local]];
        let m = molalities[local];
        let z = f64::from(species.charge);
        ionic_strength += 0.5 * m * z * z;
        sum_solute_molality += m;
    }
    let ln_water_activity = -(1.0 + mw * sum_solute_molality).ln();
    let mut ln_gammas = vec![0.0; active_count];
    let mut derivative_ln_gamma = vec![0.0; active_count];
    for (local, species) in system
        .active_species
        .iter()
        .map(|index| &model.species[*index])
        .enumerate()
    {
        let (ln_gamma, derivative) = activity.ln_gamma_and_derivative(
            input.temperature_k,
            ionic_strength,
            species.charge,
        )?;
        ln_gammas[local] = ln_gamma;
        derivative_ln_gamma[local] = derivative;
    }

    let mut residual = Vec::with_capacity(active_count);
    for (row_index, row) in system.constraint_rows.iter().enumerate() {
        let mut lhs = row[system.solvent_local];
        for &local in &system.solute_local {
            lhs += row[local] * molalities[local] * mw;
        }
        lhs -= system.constraint_totals[row_index] / solvent_moles;
        residual.push(lhs);
    }
    for (row, log10_k) in system.reaction_rows.iter().zip(reaction_log10_k.iter()) {
        let mut value = row[system.solvent_local] * ln_water_activity;
        for &local in &system.solute_local {
            let coefficient = row[local];
            if coefficient != 0.0 {
                value += coefficient * (ln_gammas[local] + molalities[local].ln());
            }
        }
        value -= LN_10 * log10_k;
        residual.push(value);
    }

    let mut jacobian = Vec::new();
    if with_jacobian {
        let columns = ns + 1;
        let mut matrix = vec![vec![0.0; columns]; active_count];
        for (row_index, row) in system.constraint_rows.iter().enumerate() {
            for (position, &local) in system.solute_local.iter().enumerate() {
                matrix[row_index][position] = row[local] * molalities[local] * mw;
            }
            matrix[row_index][ns] = system.constraint_totals[row_index] / solvent_moles;
        }
        let constraint_count = system.constraint_rows.len();
        let mass_action_row_start = constraint_count;
        for (reaction_index, row) in system.reaction_rows.iter().enumerate() {
            let out_row = mass_action_row_start + reaction_index;
            for (position, &local) in system.solute_local.iter().enumerate() {
                let coefficient = row[local];
                let mut derivative = coefficient;
                // Water-activity contribution (ideal mole fraction).
                let nu_water = row[system.solvent_local];
                if nu_water != 0.0 {
                    derivative +=
                        nu_water * (-(mw * molalities[local]) / (1.0 + mw * sum_solute_molality));
                }
                // Activity-coefficient contribution through ionic strength.
                let mut gamma_sum = 0.0;
                for &other_local in &system.solute_local {
                    let nu = row[other_local];
                    if nu != 0.0 {
                        gamma_sum += nu * derivative_ln_gamma[other_local];
                    }
                }
                let charge = f64::from(model.species[system.active_species[local]].charge);
                derivative += gamma_sum * 0.5 * charge * charge * molalities[local];
                matrix[out_row][position] = derivative;
            }
            matrix[out_row][ns] = 0.0;
        }
        jacobian = matrix;
    }

    Ok(EvalState {
        active_molalities: molalities,
        solvent_moles,
        ionic_strength,
        ln_gammas,
        ln_water_activity,
        residual,
        jacobian,
    })
}

fn is_converged(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    x: &[f64],
) -> Result<bool, EquilibriumError> {
    let diagnostics = diagnostics(model, activity, input, system, reaction_log10_k, x)?;
    Ok(diagnostics.converged)
}

fn diagnostics(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    x: &[f64],
) -> Result<ResidualReport, EquilibriumError> {
    let state = evaluate_state(model, activity, input, system, reaction_log10_k, x, false)?;
    let mw = model.solvent_molar_mass_kg_per_mol;
    let solvent_moles = state.solvent_moles;
    let mut amounts = vec![0.0; system.active_species.len()];
    amounts[system.solvent_local] = solvent_moles;
    for &local in &system.solute_local {
        amounts[local] = state.active_molalities[local] * solvent_moles * mw;
    }

    let mut element_balances = BTreeMap::new();
    for (element, total) in &system.element_totals {
        let mut calculated = 0.0;
        for (local, &original_index) in system.active_species.iter().enumerate() {
            let count = model.species[original_index]
                .composition
                .get(element)
                .copied()
                .unwrap_or(0);
            calculated += f64::from(count) * amounts[local];
        }
        let residual = calculated - total;
        let scale = total.abs().max(calculated.abs());
        let relative = if scale == 0.0 {
            0.0
        } else {
            residual.abs() / scale
        };
        element_balances.insert(
            element.clone(),
            BalanceResidual {
                input_mol: *total,
                calculated_mol: calculated,
                residual_mol: residual,
                relative_residual: relative,
            },
        );
    }
    let charge_calculated: f64 = system
        .active_species
        .iter()
        .enumerate()
        .map(|(local, &original_index)| {
            f64::from(model.species[original_index].charge) * amounts[local]
        })
        .sum();
    let ionic_absolute: f64 = system
        .active_species
        .iter()
        .enumerate()
        .map(|(local, &original_index)| {
            (f64::from(model.species[original_index].charge) * amounts[local]).abs()
        })
        .sum();
    let charge_relative = if ionic_absolute == 0.0 {
        charge_calculated.abs()
    } else {
        charge_calculated.abs() / ionic_absolute
    };
    let charge_balance = BalanceResidual {
        input_mol: 0.0,
        calculated_mol: charge_calculated,
        residual_mol: charge_calculated,
        relative_residual: charge_relative,
    };

    let mut max_element = 0.0_f64;
    for balance in element_balances.values() {
        max_element = max_element.max(balance.relative_residual);
    }
    let mut max_mass_action = 0.0_f64;
    for (row, log10_k) in system.reaction_rows.iter().zip(reaction_log10_k.iter()) {
        let mut natural = row[system.solvent_local] * state.ln_water_activity;
        for &local in &system.solute_local {
            let coefficient = row[local];
            if coefficient != 0.0 {
                natural +=
                    coefficient * (state.ln_gammas[local] + state.active_molalities[local].ln());
            }
        }
        let residual_log10 = (natural / LN_10 - log10_k).abs();
        max_mass_action = max_mass_action.max(residual_log10);
    }
    // A redundant row (for example charge in a pure-water system) can have a
    // residual limited by double-precision rounding of the large water
    // inventory. Use an absolute floor tied to the total element inventory in
    // addition to the relative charge criterion.
    let total_inventory: f64 = element_balances
        .values()
        .map(|balance| balance.input_mol.abs())
        .sum::<f64>()
        .max(1.0);
    let charge_abs_floor = 1.0e-13 * total_inventory;
    let charge_converged = charge_relative <= BALANCE_RELATIVE_TOLERANCE
        || charge_calculated.abs() <= charge_abs_floor;
    let converged = max_element <= BALANCE_RELATIVE_TOLERANCE
        && charge_converged
        && max_mass_action <= MASS_ACTION_LOG10_TOLERANCE;
    let _ = input;
    Ok(ResidualReport {
        converged,
        max_mass_action_log10_residual: max_mass_action,
        max_element_relative_residual: max_element,
        charge_balance_mol: charge_calculated,
        charge_relative_residual: charge_relative,
        element_balances,
        charge_balance,
    })
}

fn finalize_solution(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    x: &[f64],
    iterations: usize,
) -> Result<EquilibriumSolution, EquilibriumError> {
    let state = evaluate_state(model, activity, input, system, reaction_log10_k, x, false)?;
    let residuals = diagnostics(model, activity, input, system, reaction_log10_k, x)?;
    if !residuals.converged {
        return Err(EquilibriumError::NonConvergence {
            iterations,
            max_mass_action_log10_residual: residuals.max_mass_action_log10_residual,
            max_balance_relative_residual: residuals
                .max_element_relative_residual
                .max(residuals.charge_relative_residual),
            message: "final solution failed residual checks".to_owned(),
        });
    }
    let mw = model.solvent_molar_mass_kg_per_mol;
    let solvent_moles = state.solvent_moles;
    let mut species_results = Vec::with_capacity(system.active_species.len());
    let mut amounts = vec![0.0; system.active_species.len()];
    amounts[system.solvent_local] = solvent_moles;
    for (local, &original_index) in system.active_species.iter().enumerate() {
        let species = &model.species[original_index];
        let molality = if local == system.solvent_local {
            // Solvent amount is reported in moles and water activity is its
            // mole fraction; the molality column for solvent is not used for
            // solute standard states. Report 1/M_w (pure-solvent molality
            // basis) only as an informational value would be misleading, so
            // use 0 and keep water activity separately.
            0.0
        } else {
            state.active_molalities[local]
        };
        let activity_value = if local == system.solvent_local {
            state.ln_water_activity.exp()
        } else {
            state.active_molalities[local] * state.ln_gammas[local].exp()
        };
        let amount = if local == system.solvent_local {
            solvent_moles
        } else {
            molality * solvent_moles * mw
        };
        if local != system.solvent_local {
            amounts[local] = amount;
        }
        species_results.push(SpeciesResult {
            id: species.id.clone(),
            name: species.name.clone(),
            charge: species.charge,
            molality_mol_per_kg: molality,
            activity_coefficient: state.ln_gammas[local].exp(),
            activity: activity_value,
            amount_mol: amount,
        });
    }
    let mut excluded_species = Vec::new();
    for (index, species) in model.species.iter().enumerate() {
        if !system.active_species.contains(&index) {
            excluded_species.push(species.id.clone());
        }
    }

    let ph = model.hydrogen_ion_index().and_then(|original_index| {
        let local = system
            .active_species
            .iter()
            .position(|index| *index == original_index)?;
        let species = &model.species[original_index];
        let activity = if local == system.solvent_local {
            state.ln_water_activity.exp()
        } else {
            state.active_molalities[local] * state.ln_gammas[local].exp()
        };
        if species.charge == 0 {
            None
        } else {
            Some(-activity.log10())
        }
    });

    let potentials = model.standard_potentials(input.temperature_k)?;
    let mut gibbs_energy_over_rt = 0.0;
    for (local, &original_index) in system.active_species.iter().enumerate() {
        let ln_activity = if local == system.solvent_local {
            state.ln_water_activity
        } else {
            state.ln_gammas[local] + state.active_molalities[local].ln()
        };
        gibbs_energy_over_rt += amounts[local] * (potentials[original_index] + ln_activity);
    }

    let mut accuracy = model.accuracy.weakest(activity.accuracy());
    let mut warnings = Vec::new();
    if let Some(threshold) = activity.ionic_strength_warning_threshold()
        && state.ionic_strength > threshold
    {
        warnings.push(format!(
            "ionic strength {:.6} mol/kg exceeds the {} model warning threshold {:.6} mol/kg; results are outside the model's intended validity range",
            state.ionic_strength,
            activity.name(),
            threshold
        ));
        accuracy = accuracy.weakest(AccuracyLabel::Estimated);
    }
    if ph.is_none() {
        warnings.push(
            "model contains no H+ species (species with composition H and charge +1); pH is unavailable"
                .to_owned(),
        );
    }

    Ok(EquilibriumSolution {
        temperature_k: input.temperature_k,
        pressure_pa: input.pressure_pa,
        ph,
        ionic_strength_mol_per_kg: state.ionic_strength,
        water_activity: state.ln_water_activity.exp(),
        solvent_amount_mol: solvent_moles,
        species: species_results,
        excluded_species,
        gibbs_energy_over_rt,
        iterations,
        method: EQUILIBRIUM_METHOD,
        activity_model: activity.name().to_owned(),
        standard_state_note: model.standard_state_note.clone(),
        accuracy,
        warnings,
        residuals,
    })
}

fn vector_norm(vector: &[f64]) -> f64 {
    vector.iter().map(|value| value * value).sum::<f64>().sqrt()
}

#[allow(clippy::needless_range_loop)]
fn matrix_rank(matrix: &[Vec<f64>]) -> Result<usize, EquilibriumError> {
    if matrix.is_empty() {
        return Ok(0);
    }
    let rows = matrix.len();
    let cols = matrix.first().map_or(0, Vec::len);
    let mut work = matrix.to_vec();
    let mut rank = 0usize;
    let scale = work
        .iter()
        .flat_map(|row| row.iter())
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    if scale == 0.0 {
        return Ok(0);
    }
    for col in 0..cols {
        if rank >= rows {
            break;
        }
        let mut pivot_row = rank;
        let mut pivot_abs = 0.0;
        for (row_index, row) in work.iter().enumerate().skip(rank) {
            let candidate = row[col].abs();
            if candidate > pivot_abs {
                pivot_abs = candidate;
                pivot_row = row_index;
            }
        }
        if pivot_abs <= 1.0e-12 * scale.max(1.0) {
            continue;
        }
        work.swap(rank, pivot_row);
        let pivot = work[rank][col];
        for row_index in (rank + 1)..rows {
            let factor = work[row_index][col] / pivot;
            if factor != 0.0 {
                for c in col..cols {
                    work[row_index][c] -= factor * work[rank][c];
                }
            }
        }
        rank += 1;
    }
    Ok(rank)
}

fn select_independent_rows(matrix: &[Vec<f64>]) -> Result<Vec<usize>, EquilibriumError> {
    let mut selected: Vec<usize> = Vec::new();
    let mut selected_rows: Vec<Vec<f64>> = Vec::new();
    let mut current_rank = 0usize;
    for (index, row) in matrix.iter().enumerate() {
        selected_rows.push(row.clone());
        let new_rank = matrix_rank(&selected_rows)?;
        if new_rank > current_rank {
            selected.push(index);
            current_rank = new_rank;
        } else {
            selected_rows.pop();
        }
    }
    Ok(selected)
}

/// Solve a dense linear system by Gaussian elimination with partial pivoting.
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
        return Err("linear system is singular (zero matrix)".to_owned());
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
        if pivot_abs <= 1.0e-15 * scale {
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
        if !pivot.is_finite() || pivot == 0.0 {
            return Err("singular back-substitution pivot".to_owned());
        }
        solution[row_index] = value / pivot;
        if !solution[row_index].is_finite() {
            return Err("linear solve produced a non-finite value".to_owned());
        }
    }
    Ok(solution)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn water_model(include_hcl: bool) -> AqueousModel {
        let mut species = vec![
            AqueousSpecies {
                id: "H2O".to_owned(),
                name: "Water".to_owned(),
                charge: 0,
                composition: BTreeMap::from([("H".to_owned(), 2), ("O".to_owned(), 1)]),
                is_solvent: true,
            },
            AqueousSpecies {
                id: "H+".to_owned(),
                name: "Hydrogen ion".to_owned(),
                charge: 1,
                composition: BTreeMap::from([("H".to_owned(), 1)]),
                is_solvent: false,
            },
            AqueousSpecies {
                id: "OH-".to_owned(),
                name: "Hydroxide ion".to_owned(),
                charge: -1,
                composition: BTreeMap::from([("O".to_owned(), 1), ("H".to_owned(), 1)]),
                is_solvent: false,
            },
        ];
        let mut reactions = vec![ReactionEquilibrium {
            id: "water_autoprotolysis".to_owned(),
            terms: vec![(0, -1.0), (1, 1.0), (2, 1.0)],
            log10_k: Log10KModel::Constant(-14.0),
            temperature_range: (298.15, 298.15),
            accuracy: AccuracyLabel::Unknown,
        }];
        let mut basis = vec![0usize, 1usize];
        if include_hcl {
            species.push(AqueousSpecies {
                id: "Cl-".to_owned(),
                name: "Chloride ion".to_owned(),
                charge: -1,
                composition: BTreeMap::from([("Cl".to_owned(), 1)]),
                is_solvent: false,
            });
            species.push(AqueousSpecies {
                id: "HCl".to_owned(),
                name: "Hydrogen chloride".to_owned(),
                charge: 0,
                composition: BTreeMap::from([("H".to_owned(), 1), ("Cl".to_owned(), 1)]),
                is_solvent: false,
            });
            basis.push(3);
            reactions.push(ReactionEquilibrium {
                id: "hcl_association".to_owned(),
                terms: vec![(1, -1.0), (3, -1.0), (4, 1.0)],
                log10_k: Log10KModel::Constant(-0.5),
                temperature_range: (298.15, 298.15),
                accuracy: AccuracyLabel::Unknown,
            });
        }
        AqueousModel::new(
            "fixture-water".to_owned(),
            "Synthetic water fixture".to_owned(),
            species,
            reactions,
            basis,
            0,
            0.018_016,
            AccuracyLabel::Unknown,
            "Synthetic fixture standard state: 1 mol/kg aqueous, 1 bar, ideal mole-fraction water activity"
                .to_owned(),
        )
        .unwrap()
    }

    fn davies() -> DaviesActivity {
        DaviesActivity::new(0.509, (298.15, 298.15), 0.5, AccuracyLabel::Estimated).unwrap()
    }

    #[test]
    fn log10_k_analytical_matches_phreeqc_water_expression() {
        let model = Log10KModel::Analytical {
            coefficients: vec![
                293.29227,
                0.1360833,
                -10576.913,
                -123.73158,
                0.0,
                -6.996455e-5,
            ],
        };
        let value = model.log10_k(298.15).unwrap();
        assert!((value - (-14.0)).abs() < 0.01, "log10 Kw = {value}");
    }

    #[test]
    fn pure_water_synthetic_fixture_has_neutral_ph() {
        let model = water_model(false);
        let solution =
            solve_equilibrium(&model, &davies(), &EquilibriumInput::pure_water(298.15)).unwrap();
        let ph = solution.ph.unwrap();
        assert!((ph - 7.0).abs() < 0.02, "pH = {ph}");
        assert!(solution.residuals.converged);
        assert!(solution.warnings.is_empty());
        assert!((solution.ionic_strength_mol_per_kg - 1.0e-7).abs() < 1.0e-9);
    }

    #[test]
    fn strong_acid_synthetic_fixture_has_expected_ph() {
        let model = water_model(true);
        let mut input = EquilibriumInput::pure_water(298.15);
        input.added_elements_mol.insert("H".to_owned(), 0.001);
        input.added_elements_mol.insert("Cl".to_owned(), 0.001);
        let solution = solve_equilibrium(&model, &davies(), &input).unwrap();
        let ph = solution.ph.unwrap();
        assert!((ph - 3.0156).abs() < 0.01, "pH = {ph}");
        assert_eq!(solution.excluded_species.len(), 0);
        let chloride = solution
            .species
            .iter()
            .find(|item| item.id == "Cl-")
            .unwrap();
        assert!((chloride.molality_mol_per_kg - 0.001).abs() < 2.0e-6);
        let cl_balance = solution.residuals.element_balances.get("Cl").unwrap();
        assert!(cl_balance.relative_residual < 1.0e-10);
    }

    #[test]
    fn temperature_outside_curated_range_is_rejected() {
        let model = water_model(false);
        let error =
            solve_equilibrium(&model, &davies(), &EquilibriumInput::pure_water(310.0)).unwrap_err();
        assert!(matches!(
            error,
            EquilibriumError::TemperatureOutOfRange { .. }
        ));
    }

    #[test]
    fn non_reference_pressure_is_rejected() {
        let model = water_model(false);
        let mut input = EquilibriumInput::pure_water(298.15);
        input.pressure_pa = 2.0e5;
        let error = solve_equilibrium(&model, &davies(), &input).unwrap_err();
        assert!(matches!(error, EquilibriumError::UnsupportedPressure(_)));
    }

    #[test]
    fn davies_warning_downgrades_accuracy() {
        let model = water_model(true);
        let mut input = EquilibriumInput::pure_water(298.15);
        input.added_elements_mol.insert("H".to_owned(), 1.0);
        input.added_elements_mol.insert("Cl".to_owned(), 1.0);
        let solution = solve_equilibrium(&model, &davies(), &input).unwrap();
        assert!(!solution.warnings.is_empty());
        assert!(solution.warnings[0].contains("ionic strength"));
        assert_eq!(solution.accuracy, AccuracyLabel::Unknown);
    }
}
