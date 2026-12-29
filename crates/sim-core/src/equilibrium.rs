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
use crate::oxidation::{OxidationStateAmount, add_oxidation_amount, element_oxidation_states};
use crate::units::{STANDARD_PRESSURE_PA, STANDARD_TEMPERATURE_K};

/// Molar gas constant in J/(mol*K) (exact SI value).
pub const GAS_CONSTANT_J_PER_MOL_K: f64 = 8.314_462_618;

const LN_10: f64 = std::f64::consts::LN_10;
const BALANCE_RELATIVE_TOLERANCE: f64 = 1.0e-10;
const MASS_ACTION_LOG10_TOLERANCE: f64 = 1.0e-9;
const MAX_NEWTON_ITERATIONS: usize = 100;
const MAX_PHASE_ACTIVE_SET_ITERATIONS: usize = 25;
const PHASE_SATURATION_TOLERANCE_LOG10: f64 = 1.0e-8;
const PHASE_ABSENCE_TOLERANCE_MOL: f64 = 1.0e-12;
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
    /// NASA-9 piecewise polynomial Gibbs function for a reaction.
    NasaPolynomial {
        /// Temperature intervals containing nine net reaction coefficients.
        intervals: Vec<NasaLogKInterval>,
    },
}

/// One NASA-9 polynomial interval for a reaction log10 K model.
#[derive(Debug, Clone, PartialEq)]
pub struct NasaLogKInterval {
    /// Inclusive lower valid temperature in kelvin.
    pub temperature_low_k: f64,
    /// Inclusive upper valid temperature in kelvin.
    pub temperature_high_k: f64,
    /// Net reaction NASA coefficients (`a1..a7`, `b1`, `b2`).
    pub coefficients: Vec<f64>,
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
            Self::NasaPolynomial { intervals } => {
                if intervals.is_empty() {
                    return Err(EquilibriumError::InvalidModel(
                        "NASA polynomial log10 K model requires intervals".to_owned(),
                    ));
                }
                let mut previous: Option<f64> = None;
                for interval in intervals {
                    if !interval.temperature_low_k.is_finite()
                        || !interval.temperature_high_k.is_finite()
                        || interval.temperature_low_k <= 0.0
                        || interval.temperature_high_k < interval.temperature_low_k
                        || interval.coefficients.len() != 9
                        || interval.coefficients.iter().any(|value| !value.is_finite())
                    {
                        return Err(EquilibriumError::InvalidModel(
                            "invalid NASA polynomial log10 K interval".to_owned(),
                        ));
                    }
                    if let Some(high) = previous
                        && interval.temperature_low_k < high - 1.0e-9
                    {
                        return Err(EquilibriumError::InvalidModel(
                            "overlapping NASA polynomial log10 K intervals".to_owned(),
                        ));
                    }
                    previous = Some(interval.temperature_high_k);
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
            Self::NasaPolynomial { intervals } => {
                let interval = intervals.iter().find(|interval| {
                    temperature_k >= interval.temperature_low_k - 1.0e-9
                        && temperature_k <= interval.temperature_high_k + 1.0e-9
                });
                let Some(interval) = interval else {
                    return Err(EquilibriumError::InvalidInput(format!(
                        "temperature {temperature_k} K is outside the NASA polynomial log10 K valid range"
                    )));
                };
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
                -(h_over_rt - s_over_r) / LN_10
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
    /// Standard molar enthalpy in J/mol relative to the declared basis
    /// species gauge (basis species enthalpy = 0), when complete source
    /// data allow it to be derived.
    pub standard_enthalpy_j_per_mol: Option<f64>,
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

/// One pure solid phase that may precipitate or dissolve.
///
/// The reaction convention is `solid + reactants = products`, where `terms`
/// stores the net aqueous stoichiometry (products positive, reactants
/// negative) and the solid has unit activity.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidPhase {
    /// Stable phase identifier.
    pub id: String,
    /// Human-readable phase name.
    pub name: String,
    /// Formula of the pure solid (for example `AgCl`).
    pub formula: String,
    /// Element counts per formula unit.
    pub composition: BTreeMap<String, u32>,
    /// Net aqueous stoichiometry of dissolution (products positive, reactants negative).
    pub terms: Vec<(usize, f64)>,
    /// Temperature-dependent `log10 K` model for the dissolution reaction.
    pub log10_k: Log10KModel,
    /// Inclusive valid temperature range in kelvin.
    pub temperature_range: (f64, f64),
    /// Weakest accuracy label among the phase's data inputs.
    pub accuracy: AccuracyLabel,
    /// Standard molar enthalpy in J/mol relative to the basis-species gauge,
    /// derived from the dissolution reaction enthalpy, when available.
    pub standard_enthalpy_j_per_mol: Option<f64>,
}

/// One pure ideal-gas component in a fixed-volume gas phase.
///
/// The reaction convention is `gas + reactants = products`: `terms` stores
/// the net aqueous stoichiometry (products positive, reactants negative).
/// The gas fugacity is `f = p/(1 bar)` for ideal gas at fixed volume.
#[derive(Debug, Clone, PartialEq)]
pub struct GasSpecies {
    /// Stable gas-component identifier.
    pub id: String,
    /// Human-readable gas name.
    pub name: String,
    /// Gas formula (for example `CO2`).
    pub formula: String,
    /// Element counts per gas formula unit.
    pub composition: BTreeMap<String, u32>,
    /// Net aqueous stoichiometry of dissolution (products positive, reactants negative).
    pub terms: Vec<(usize, f64)>,
    /// Temperature-dependent `log10 K` model for the dissolution reaction.
    pub log10_k: Log10KModel,
    /// Inclusive valid temperature range in kelvin.
    pub temperature_range: (f64, f64),
    /// Weakest accuracy label among the gas data inputs.
    pub accuracy: AccuracyLabel,
    /// Standard molar enthalpy in J/mol relative to the basis-species gauge,
    /// derived from the dissolution reaction enthalpy, when available.
    pub standard_enthalpy_j_per_mol: Option<f64>,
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
    /// Pure solid phases allowed to appear or disappear.
    pub phases: Vec<SolidPhase>,
    /// Pure ideal-gas components allowed in a fixed-volume gas phase.
    pub gases: Vec<GasSpecies>,
    /// Basis species indices used to define the standard-state potential gauge.
    pub basis_species: Vec<usize>,
    /// Index of the solvent species.
    pub solvent_index: usize,
    /// Solvent molar mass in kg/mol.
    pub solvent_molar_mass_kg_per_mol: f64,
    /// Solvent molar heat capacity in J/(mol*K) at 298.15 K, when sourced.
    pub solvent_molar_heat_capacity_j_per_mol_k: Option<f64>,
    /// Weakest accuracy label among the model's data inputs.
    pub accuracy: AccuracyLabel,
    /// Result-level accuracy basis from evaluated-source provenance, before
    /// applying runtime validity checks (for example the ionic-strength
    /// warning threshold). Raw upstream record labels remain in `accuracy`.
    pub result_accuracy_basis: AccuracyLabel,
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
        phases: Vec<SolidPhase>,
        gases: Vec<GasSpecies>,
        basis_species: Vec<usize>,
        solvent_index: usize,
        solvent_molar_mass_kg_per_mol: f64,
        solvent_molar_heat_capacity_j_per_mol_k: Option<f64>,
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
        if let Some(capacity) = solvent_molar_heat_capacity_j_per_mol_k
            && (!capacity.is_finite() || capacity <= 0.0)
        {
            return Err(EquilibriumError::InvalidModel(
                "solvent molar heat capacity must be finite and positive".to_owned(),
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

        let mut phase_ids = BTreeSet::new();
        for phase in &phases {
            if phase.id.trim().is_empty() {
                return Err(EquilibriumError::InvalidModel(
                    "phase id must not be empty".to_owned(),
                ));
            }
            if !phase_ids.insert(phase.id.as_str()) {
                return Err(EquilibriumError::InvalidModel(format!(
                    "duplicate phase id `{}`",
                    phase.id
                )));
            }
            if phase.name.trim().is_empty() || phase.formula.trim().is_empty() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "phase `{}` must have a non-empty name and formula",
                    phase.id
                )));
            }
            if phase.composition.is_empty()
                || phase
                    .composition
                    .iter()
                    .any(|(element, count)| element.trim().is_empty() || *count == 0)
            {
                return Err(EquilibriumError::InvalidModel(format!(
                    "phase `{}` must have a non-empty composition with positive counts",
                    phase.id
                )));
            }
            if phase.terms.is_empty() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "phase `{}` has no aqueous dissolution terms",
                    phase.id
                )));
            }
            phase.log10_k.validate()?;
            let (min_k, max_k) = phase.temperature_range;
            if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
                return Err(EquilibriumError::InvalidModel(format!(
                    "phase `{}` has an invalid temperature range [{min_k}, {max_k}] K",
                    phase.id
                )));
            }
            let mut seen = BTreeSet::new();
            let mut charge_balance = 0.0;
            let mut element_balance: BTreeMap<&str, f64> = BTreeMap::new();
            for &(species_index, coefficient) in &phase.terms {
                if species_index >= species.len() {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "phase `{}` references species index {species_index} out of range",
                        phase.id
                    )));
                }
                if !coefficient.is_finite() || coefficient == 0.0 {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "phase `{}` has a non-finite or zero coefficient",
                        phase.id
                    )));
                }
                if !seen.insert(species_index) {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "phase `{}` repeats species index {species_index}",
                        phase.id
                    )));
                }
                let item = &species[species_index];
                charge_balance += f64::from(item.charge) * coefficient;
                for (element, count) in &item.composition {
                    *element_balance.entry(element.as_str()).or_insert(0.0) +=
                        f64::from(*count) * coefficient;
                }
            }
            for (element, count) in &phase.composition {
                *element_balance.entry(element.as_str()).or_insert(0.0) -= f64::from(*count);
            }
            let tolerance = 1.0e-8;
            if charge_balance.abs() > tolerance
                || element_balance
                    .values()
                    .any(|value| value.abs() > tolerance)
            {
                return Err(EquilibriumError::InvalidModel(format!(
                    "phase `{}` dissolution reaction is not balanced with its solid formula and charge",
                    phase.id
                )));
            }
        }

        let mut gas_ids = BTreeSet::new();
        for gas in &gases {
            if gas.id.trim().is_empty() {
                return Err(EquilibriumError::InvalidModel(
                    "gas id must not be empty".to_owned(),
                ));
            }
            if !gas_ids.insert(gas.id.as_str()) {
                return Err(EquilibriumError::InvalidModel(format!(
                    "duplicate gas id `{}`",
                    gas.id
                )));
            }
            if gas.name.trim().is_empty() || gas.formula.trim().is_empty() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "gas `{}` must have a non-empty name and formula",
                    gas.id
                )));
            }
            if gas.composition.is_empty()
                || gas
                    .composition
                    .iter()
                    .any(|(element, count)| element.trim().is_empty() || *count == 0)
            {
                return Err(EquilibriumError::InvalidModel(format!(
                    "gas `{}` must have a non-empty composition with positive counts",
                    gas.id
                )));
            }
            if gas.terms.is_empty() {
                return Err(EquilibriumError::InvalidModel(format!(
                    "gas `{}` has no aqueous dissolution terms",
                    gas.id
                )));
            }
            gas.log10_k.validate()?;
            let (min_k, max_k) = gas.temperature_range;
            if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
                return Err(EquilibriumError::InvalidModel(format!(
                    "gas `{}` has an invalid temperature range [{min_k}, {max_k}] K",
                    gas.id
                )));
            }
            let mut seen = BTreeSet::new();
            let mut charge_balance = 0.0;
            let mut element_balance: BTreeMap<&str, f64> = BTreeMap::new();
            for &(species_index, coefficient) in &gas.terms {
                if species_index >= species.len() {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "gas `{}` references species index {species_index} out of range",
                        gas.id
                    )));
                }
                if !coefficient.is_finite() || coefficient == 0.0 {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "gas `{}` has a non-finite or zero coefficient",
                        gas.id
                    )));
                }
                if !seen.insert(species_index) {
                    return Err(EquilibriumError::InvalidModel(format!(
                        "gas `{}` repeats species index {species_index}",
                        gas.id
                    )));
                }
                let item = &species[species_index];
                charge_balance += f64::from(item.charge) * coefficient;
                for (element, count) in &item.composition {
                    *element_balance.entry(element.as_str()).or_insert(0.0) +=
                        f64::from(*count) * coefficient;
                }
            }
            for (element, count) in &gas.composition {
                *element_balance.entry(element.as_str()).or_insert(0.0) -= f64::from(*count);
            }
            let tolerance = 1.0e-8;
            if charge_balance.abs() > tolerance
                || element_balance
                    .values()
                    .any(|value| value.abs() > tolerance)
            {
                return Err(EquilibriumError::InvalidModel(format!(
                    "gas `{}` dissolution reaction is not balanced with its formula and charge",
                    gas.id
                )));
            }
        }

        let model = Self {
            id,
            name,
            species,
            reactions,
            phases,
            gases,
            basis_species,
            solvent_index,
            solvent_molar_mass_kg_per_mol,
            solvent_molar_heat_capacity_j_per_mol_k,
            accuracy,
            result_accuracy_basis: accuracy,
            standard_state_note,
        };
        // Verify that the standard-state potential equations are solvable.
        if model
            .species
            .iter()
            .filter_map(|item| item.standard_enthalpy_j_per_mol)
            .chain(
                model
                    .phases
                    .iter()
                    .filter_map(|item| item.standard_enthalpy_j_per_mol),
            )
            .chain(
                model
                    .gases
                    .iter()
                    .filter_map(|item| item.standard_enthalpy_j_per_mol),
            )
            .any(|value| !value.is_finite())
        {
            return Err(EquilibriumError::InvalidModel(
                "standard enthalpies must be finite when present".to_owned(),
            ));
        }
        let potentials = model.standard_potentials(STANDARD_TEMPERATURE_K)?;
        let _ = model.phase_standard_potentials(STANDARD_TEMPERATURE_K, &potentials)?;
        let _ = model.gas_standard_potentials(STANDARD_TEMPERATURE_K, &potentials)?;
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

    /// Compute dimensionless standard molar Gibbs energies of solid phases
    /// relative to the same aqueous standard-state gauge.
    fn phase_standard_potentials(
        &self,
        temperature_k: f64,
        aqueous_potentials: &[f64],
    ) -> Result<Vec<f64>, EquilibriumError> {
        let mut values = Vec::with_capacity(self.phases.len());
        for phase in &self.phases {
            let mut value = LN_10 * phase.log10_k.log10_k(temperature_k)?;
            for &(species_index, coefficient) in &phase.terms {
                let potential = aqueous_potentials.get(species_index).ok_or_else(|| {
                    EquilibriumError::InvalidModel(format!(
                        "phase `{}` references a species outside standard-potential data",
                        phase.id
                    ))
                })?;
                value += coefficient * potential;
            }
            if !value.is_finite() {
                return Err(EquilibriumError::Numerical(format!(
                    "non-finite standard potential for phase `{}`",
                    phase.id
                )));
            }
            values.push(value);
        }
        Ok(values)
    }

    /// Compute dimensionless standard molar Gibbs energies of ideal gases in
    /// the same aqueous standard-state gauge.
    fn gas_standard_potentials(
        &self,
        temperature_k: f64,
        aqueous_potentials: &[f64],
    ) -> Result<Vec<f64>, EquilibriumError> {
        let mut values = Vec::with_capacity(self.gases.len());
        for gas in &self.gases {
            let mut value = LN_10 * gas.log10_k.log10_k(temperature_k)?;
            for &(species_index, coefficient) in &gas.terms {
                let potential = aqueous_potentials.get(species_index).ok_or_else(|| {
                    EquilibriumError::InvalidModel(format!(
                        "gas `{}` references a species outside standard-potential data",
                        gas.id
                    ))
                })?;
                value += coefficient * potential;
            }
            if !value.is_finite() {
                return Err(EquilibriumError::Numerical(format!(
                    "non-finite standard potential for gas `{}`",
                    gas.id
                )));
            }
            values.push(value);
        }
        Ok(values)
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

/// Species description supplied to an activity model.
#[derive(Debug, Clone, Copy)]
pub struct ActivitySpeciesInput<'a> {
    /// Species identifier (used by composition-dependent models such as Pitzer).
    pub id: &'a str,
    /// Ionic charge.
    pub charge: i32,
}

/// Full activity evaluation for one solution composition.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityEvaluation {
    /// Natural logarithm of activity coefficient per input species.
    pub ln_gammas: Vec<f64>,
    /// Partial derivatives `d ln gamma_i / d m_j` in kg/mol (rows species,
    /// columns species, both in the same order as the input).
    pub d_ln_gamma_d_molality: Vec<Vec<f64>>,
    /// Ionic strength in mol/kg calculated from the input molalities.
    pub ionic_strength_mol_per_kg: f64,
    /// Natural logarithm of water activity when the model computes it;
    /// `None` means the solver's default ideal mole-fraction water model.
    pub ln_water_activity: Option<f64>,
    /// Derivatives `d ln a_w / d m_j` in kg/mol when supplied.
    pub d_ln_water_activity_d_molality: Vec<f64>,
}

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

    /// Composition-aware evaluation. The default implementation adapts the
    /// charge/ionic-strength models (such as Davies) and returns no water
    /// activity override (the solver then uses its ideal mole-fraction model).
    fn evaluate(
        &self,
        temperature_k: f64,
        species: &[ActivitySpeciesInput<'_>],
        molalities: &[f64],
    ) -> Result<ActivityEvaluation, ActivityError> {
        if species.len() != molalities.len() {
            return Err(ActivityError::InvalidParameter(
                "species/molality length mismatch".to_owned(),
            ));
        }
        let mut ionic_strength = 0.0;
        for (input, molality) in species.iter().zip(molalities.iter()) {
            if !molality.is_finite() || *molality < 0.0 {
                return Err(ActivityError::InvalidIonicStrength(*molality));
            }
            let z = f64::from(input.charge);
            ionic_strength += 0.5 * *molality * z * z;
        }
        let count = species.len();
        let mut ln_gammas = vec![0.0; count];
        let mut d_ln_gamma_d_i = vec![0.0; count];
        for (index, input) in species.iter().enumerate() {
            let (value, derivative) =
                self.ln_gamma_and_derivative(temperature_k, ionic_strength, input.charge)?;
            ln_gammas[index] = value;
            d_ln_gamma_d_i[index] = derivative;
        }
        let mut derivative_matrix = vec![vec![0.0; count]; count];
        for (row, _input_row) in species.iter().enumerate() {
            for (column, input_col) in species.iter().enumerate() {
                let z_col = f64::from(input_col.charge);
                derivative_matrix[row][column] = d_ln_gamma_d_i[row] * 0.5 * z_col * z_col;
            }
        }
        Ok(ActivityEvaluation {
            ln_gammas,
            d_ln_gamma_d_molality: derivative_matrix,
            ionic_strength_mol_per_kg: ionic_strength,
            ln_water_activity: None,
            d_ln_water_activity_d_molality: vec![0.0; count],
        })
    }
}

/// Davies activity model.
///
/// `log10 gamma = -A z^2 (sqrt(I)/(1 + sqrt(I)) - 0.3 I)`.
/// The parameter `A` and its valid temperature range are supplied by data,
/// not hardcoded in the solver. The model does not invent a temperature
/// dependence for `A`: outside the supplied range it returns an error.
#[derive(Debug, Clone, PartialEq)]
pub struct DaviesActivity {
    temperature_range: (f64, f64),
    ionic_strength_warning_mol_per_kg: f64,
    accuracy: AccuracyLabel,
}

impl DaviesActivity {
    /// Construct a Davies model using the IAPWS-derived temperature-dependent
    /// Debye-Huckel `A(T)` parameter.
    pub fn new(
        temperature_range: (f64, f64),
        ionic_strength_warning_mol_per_kg: f64,
        accuracy: AccuracyLabel,
    ) -> Result<Self, ActivityError> {
        let (min_k, max_k) = temperature_range;
        if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k {
            return Err(ActivityError::InvalidParameter(format!(
                "invalid temperature range [{min_k}, {max_k}] K"
            )));
        }
        if min_k < crate::water::IAPWS_LIQUID_T_MIN_K - 1.0e-9
            || max_k > crate::water::IAPWS_LIQUID_T_MAX_K + 1.0e-9
        {
            return Err(ActivityError::InvalidParameter(format!(
                "Davies temperature range [{min_k}, {max_k}] K is outside the IAPWS water-property range [{}, {}] K",
                crate::water::IAPWS_LIQUID_T_MIN_K,
                crate::water::IAPWS_LIQUID_T_MAX_K
            )));
        }
        let reference_k = STANDARD_TEMPERATURE_K;
        if reference_k < min_k - 1.0e-9 || reference_k > max_k + 1.0e-9 {
            return Err(ActivityError::InvalidParameter(format!(
                "Davies temperature range [{min_k}, {max_k}] K must contain the 298.15 K reference"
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
            temperature_range,
            ionic_strength_warning_mol_per_kg,
            accuracy,
        })
    }

    /// IAPWS-derived Debye-Huckel `A` parameter at the given temperature.
    pub fn debye_huckel_a_at(&self, temperature_k: f64) -> Result<f64, ActivityError> {
        let (min_k, max_k) = self.temperature_range;
        if !temperature_in_range(temperature_k, min_k, max_k) {
            return Err(ActivityError::UnsupportedTemperature {
                temperature_k,
                min_k,
                max_k,
            });
        }
        crate::water::debye_huckel_a(temperature_k)
            .map_err(|error| ActivityError::InvalidParameter(error.to_string()))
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
        let debye_huckel_a = self.debye_huckel_a_at(temperature_k)?;
        let z2 = f64::from(charge) * f64::from(charge);
        let sqrt_i = ionic_strength_mol_per_kg.sqrt();
        let denominator = 1.0 + sqrt_i;
        let function = sqrt_i / denominator - 0.3 * ionic_strength_mol_per_kg;
        let derivative = 1.0 / (2.0 * sqrt_i * denominator * denominator) - 0.3;
        let ln_gamma = -LN_10 * debye_huckel_a * z2 * function;
        let d_ln_gamma_d_i = -LN_10 * debye_huckel_a * z2 * derivative;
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

/// Heat-exchange mode requested for an equilibrium calculation.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum HeatMode {
    /// Constant-temperature calculation; report reaction enthalpy at the
    /// input temperature and heat released to the surroundings.
    #[default]
    Isothermal,
    /// Adiabatic estimate: reaction enthalpy warms/cools the system using
    /// the modelled heat capacity only (no heat exchange with surroundings).
    Adiabatic,
    /// Lumped Newton-cooling estimate toward a room temperature after the
    /// instantaneous adiabatic temperature change.
    HeatLoss {
        /// Room/surroundings temperature in kelvin.
        room_temperature_k: f64,
        /// Lumped heat-loss coefficient in W/K.
        heat_loss_coefficient_w_per_k: f64,
        /// Duration over which heat loss acts, in seconds.
        duration_s: f64,
    },
}

/// Reaction heat result for a solved equilibrium state.
#[derive(Debug, Clone, PartialEq)]
pub struct HeatResult {
    /// Requested heat mode.
    pub mode: HeatMode,
    /// Enthalpy change of the system from the specified initial state to the
    /// equilibrium state, in joules.
    pub delta_h_j: f64,
    /// Heat released to the surroundings at constant temperature, `-delta_h_j`,
    /// in joules (positive for exothermic change).
    pub heat_released_isothermal_j: f64,
    /// Total modelled heat capacity in J/K (`solvent moles * solvent molar
    /// heat capacity`), or `None` when the solvent heat capacity is not
    /// available.
    pub heat_capacity_j_per_k: Option<f64>,
    /// Estimated final temperature in kelvin for the requested mode when it
    /// can be calculated, or `None` when the heat capacity is unavailable or
    /// the estimate is invalid.
    pub estimated_final_temperature_k: Option<f64>,
    /// Accuracy label of the heat result. Per the owner-approved M4 scope,
    /// every heat figure is labelled `Estimated` because the heat model uses
    /// constant reaction enthalpy, solvent-only heat capacity, and no
    /// re-equilibration at shifted temperature.
    pub accuracy: AccuracyLabel,
    /// Note explaining an unavailable temperature estimate or modelling
    /// restriction.
    pub note: Option<String>,
    /// Provenance of the species/reaction enthalpies used for heat.
    pub enthalpy_source_note: Option<String>,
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
    /// Initial amounts of solid phases in moles (may dissolve or grow).
    pub initial_solids_mol: BTreeMap<String, f64>,
    /// Fixed headspace volume in cubic metres; zero means no gas phase.
    pub gas_volume_m3: f64,
    /// Initial amounts of gas components in the headspace, in moles.
    pub initial_gases_mol: BTreeMap<String, f64>,
    /// Initial oxidation-state inventory of added reagent elements, keyed by
    /// element symbol. Used only for oxidation-state change warnings; solver
    /// equations use `added_elements_mol`.
    pub added_oxidation_state_amounts: BTreeMap<String, Vec<OxidationStateAmount>>,
    /// Initial aqueous species decomposition of added reagent formulas
    /// (species id -> moles) used to calculate reagent contribution to
    /// reaction enthalpy. Empty when decomposition is unavailable.
    pub initial_reagent_species_mol: BTreeMap<String, f64>,
    /// Provenance note for initial reagent enthalpy mapping.
    pub initial_reagent_source_note: Option<String>,
    /// Explicit reason reagent enthalpy mapping is unavailable.
    pub initial_reagent_heat_unavailable_reason: Option<String>,
    /// Heat-exchange mode requested for this calculation.
    pub heat_mode: HeatMode,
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
            initial_solids_mol: BTreeMap::new(),
            gas_volume_m3: 0.0,
            initial_gases_mol: BTreeMap::new(),
            added_oxidation_state_amounts: BTreeMap::new(),
            initial_reagent_species_mol: BTreeMap::new(),
            initial_reagent_source_note: None,
            initial_reagent_heat_unavailable_reason: None,
            heat_mode: HeatMode::Isothermal,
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

/// One solid phase result.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseResult {
    /// Phase identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Solid formula.
    pub formula: String,
    /// Solid amount supplied initially, in moles.
    pub initial_amount_mol: f64,
    /// Solid amount at equilibrium, in moles.
    pub final_amount_mol: f64,
    /// Net change `final - initial`: positive precipitation, negative dissolution.
    pub change_mol: f64,
    /// Saturation index `log10(IAP/K)` using final aqueous activities, or
    /// `None` when the phase's elements/species are unavailable in this state.
    pub saturation_index: Option<f64>,
}

/// One gas component result.
#[derive(Debug, Clone, PartialEq)]
pub struct GasResult {
    /// Gas identifier.
    pub id: String,
    /// Gas name.
    pub name: String,
    /// Gas formula.
    pub formula: String,
    /// Initial gas amount in moles.
    pub initial_amount_mol: f64,
    /// Equilibrium gas amount in moles.
    pub final_amount_mol: f64,
    /// Equilibrium partial pressure in pascal.
    pub partial_pressure_pa: f64,
    /// Equilibrium fugacity divided by 1 bar (dimensionless).
    pub fugacity_bar: f64,
}

/// Fixed-volume ideal-gas phase result.
#[derive(Debug, Clone, PartialEq)]
pub struct GasPhaseResult {
    /// Headspace volume in cubic metres.
    pub volume_m3: f64,
    /// Sum of partial pressures in pascal.
    pub total_pressure_pa: f64,
    /// All modelled gas components (unavailable components reported with zero amounts).
    pub components: Vec<GasResult>,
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
    /// aqueous reactions.
    pub max_mass_action_log10_residual: f64,
    /// Maximum absolute mass-action residual in log10 units among present
    /// solid-phase equilibrium constraints.
    pub max_phase_equilibrium_log10_residual: f64,
    /// Maximum absolute mass-action residual in log10 units among gas-phase
    /// equilibrium constraints.
    pub max_gas_equilibrium_log10_residual: f64,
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
    /// All declared solid phases and their final state.
    pub phases: Vec<PhaseResult>,
    /// Fixed-volume gas phase result, when a gas phase is present.
    pub gas_phase: Option<GasPhaseResult>,
    /// Reaction heat result when enthalpy and heat-capacity data are complete
    /// enough for the requested calculation.
    pub heat: Option<HeatResult>,
    /// Reason why heat could not be calculated, when it is unavailable.
    pub heat_unavailable_reason: Option<String>,
    /// Species excluded because an element they contain has zero input total.
    pub excluded_species: Vec<String>,
    /// Relative Gibbs energy `G/(RT)` in the chosen standard-state gauge.
    pub gibbs_energy_over_rt: f64,
    /// Total Newton iterations used across active-set solves.
    pub iterations: usize,
    /// Number of active-set changes (phase additions/removals) solved.
    pub active_set_iterations: usize,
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
                "pressure {value} Pa is unsupported; only 100000 Pa (1 bar) is implemented"
            ),
            Self::TemperatureOutOfRange {
                component,
                temperature_k,
                min_k,
                max_k,
            } => write!(
                f,
                "{component} is not valid at {temperature_k} K; declared range is [{min_k}, {max_k}] K"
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
    constraint_phase_coeffs: Vec<Vec<f64>>,
    constraint_gas_coeffs: Vec<Vec<f64>>,
    reaction_rows: Vec<Vec<f64>>,
    constraint_labels: Vec<String>,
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
    phase_amounts: Vec<f64>,
    gas_amounts: Vec<f64>,
    residual: Vec<f64>,
    jacobian: Vec<Vec<f64>>,
}

/// Species below this molality are treated as numerically negligible only
/// when Newton fails because their tiny constraint columns make the Jacobian
/// ill-conditioned. They are omitted with an explicit warning and are never
/// used to replace a well-conditioned solution.
const TRACE_PRUNE_MOLALITY: f64 = 1.0e-12;
const TRACE_PRUNE_MAX_ATTEMPTS: usize = 4;

#[derive(Debug, Clone)]
struct SolveProbe {
    residual_norm: f64,
    x: Vec<f64>,
    solute_ids: Vec<String>,
}

fn record_probe(
    probe: &mut Option<SolveProbe>,
    model: &AqueousModel,
    system: &ActiveSystem,
    x: &[f64],
    residual: &[f64],
) {
    let norm = vector_norm(residual);
    if !norm.is_finite() {
        return;
    }
    if probe
        .as_ref()
        .is_some_and(|existing| existing.residual_norm <= norm)
    {
        return;
    }
    let solute_ids = system
        .solute_local
        .iter()
        .map(|&local| model.species[system.active_species[local]].id.clone())
        .collect();
    *probe = Some(SolveProbe {
        residual_norm: norm,
        x: x.to_vec(),
        solute_ids,
    });
}

fn protected_trace_species(model: &AqueousModel, input: &EquilibriumInput) -> BTreeSet<String> {
    let mut protected: BTreeSet<String> = ["H2O", "H+", "OH-"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    protected.insert(model.species[model.solvent_index].id.clone());
    for (phase_id, amount) in &input.initial_solids_mol {
        if *amount <= 0.0 {
            continue;
        }
        if let Some(phase) = model.phases.iter().find(|phase| phase.id == *phase_id) {
            for &(species_index, _) in &phase.terms {
                protected.insert(model.species[species_index].id.clone());
            }
        }
    }
    for (gas_id, amount) in &input.initial_gases_mol {
        if *amount <= 0.0 {
            continue;
        }
        if let Some(gas) = model.gases.iter().find(|gas| gas.id == *gas_id) {
            for &(species_index, _) in &gas.terms {
                protected.insert(model.species[species_index].id.clone());
            }
        }
    }
    protected
}

fn close_excluded_species(
    model: &AqueousModel,
    element_totals: &BTreeMap<String, f64>,
    excluded: &mut BTreeSet<String>,
) {
    let positive_elements: BTreeSet<&str> = element_totals
        .iter()
        .filter(|(_, amount)| **amount > 0.0)
        .map(|(element, _)| element.as_str())
        .collect();
    loop {
        let active_species: BTreeSet<usize> = model
            .species
            .iter()
            .enumerate()
            .filter(|(_, species)| {
                !excluded.contains(&species.id)
                    && (species.is_solvent
                        || species
                            .composition
                            .keys()
                            .all(|element| positive_elements.contains(element.as_str())))
            })
            .map(|(index, _)| index)
            .collect();
        let active_reactions: Vec<&ReactionEquilibrium> = model
            .reactions
            .iter()
            .filter(|reaction| {
                reaction
                    .terms
                    .iter()
                    .all(|(species_index, _)| active_species.contains(species_index))
            })
            .collect();
        let mut changed = false;
        for &species_index in &active_species {
            let species = &model.species[species_index];
            if species.is_solvent || model.basis_species.contains(&species_index) {
                continue;
            }
            let produced = active_reactions.iter().any(|reaction| {
                reaction
                    .terms
                    .iter()
                    .any(|(index, coefficient)| *index == species_index && *coefficient > 0.0)
            });
            if !produced {
                excluded.insert(species.id.clone());
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

/// Solve one aqueous equilibrium problem, allowing pure solid phases to
/// precipitate or dissolve through an active-set loop.
pub fn solve_equilibrium(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
) -> Result<EquilibriumSolution, EquilibriumError> {
    let protected = protected_trace_species(model, input);
    let element_totals = input_element_totals(model, input)?;
    let mut excluded_species = BTreeSet::new();
    let mut last_error: Option<EquilibriumError> = None;
    for attempt in 0..=TRACE_PRUNE_MAX_ATTEMPTS {
        let mut probe: Option<SolveProbe> = None;
        match solve_equilibrium_inner(model, activity, input, &excluded_species, &mut probe) {
            Ok(mut solution) => {
                if !excluded_species.is_empty() {
                    let names: Vec<&str> = excluded_species.iter().map(String::as_str).collect();
                    solution.warnings.push(format!(
                        "numerically negligible species excluded during solve (molality below {TRACE_PRUNE_MOLALITY:.0e} mol/kg): {}; their trace amounts are omitted from balances/results",
                        names.join(", ")
                    ));
                }
                return Ok(solution);
            }
            Err(
                error @ (EquilibriumError::SingularMatrix(_)
                | EquilibriumError::NonConvergence { .. }),
            ) => {
                last_error = Some(error);
                if attempt == TRACE_PRUNE_MAX_ATTEMPTS {
                    break;
                }
                let Some(probe) = probe else {
                    break;
                };
                let mut newly_excluded = BTreeSet::new();
                for (value, species_id) in probe.x.iter().zip(probe.solute_ids.iter()) {
                    if protected.contains(species_id) || excluded_species.contains(species_id) {
                        continue;
                    }
                    if value.is_finite() && value.exp() < TRACE_PRUNE_MOLALITY {
                        newly_excluded.insert(species_id.clone());
                    }
                }
                if newly_excluded.is_empty() {
                    break;
                }
                for species in &newly_excluded {
                    excluded_species.insert(species.clone());
                }
                close_excluded_species(model, &element_totals, &mut excluded_species);
                // Remove any species that was just cascaded out from the
                // candidate check; keep only active-element-compatible
                // species in the solver.
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| {
        EquilibriumError::Numerical("equilibrium solve failed without a recorded error".to_owned())
    }))
}

fn input_element_totals(
    model: &AqueousModel,
    input: &EquilibriumInput,
) -> Result<BTreeMap<String, f64>, EquilibriumError> {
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
    for (element, amount) in &input.added_elements_mol {
        if *amount > 0.0 {
            *element_totals.entry(element.clone()).or_insert(0.0) += *amount;
        }
    }
    for (phase_id, amount) in &input.initial_solids_mol {
        if *amount <= 0.0 {
            continue;
        }
        let Some(phase) = model.phases.iter().find(|phase| phase.id == *phase_id) else {
            continue;
        };
        for (element, count) in &phase.composition {
            *element_totals.entry(element.clone()).or_insert(0.0) += f64::from(*count) * *amount;
        }
    }
    for (gas_id, amount) in &input.initial_gases_mol {
        if *amount <= 0.0 {
            continue;
        }
        let Some(gas) = model.gases.iter().find(|gas| gas.id == *gas_id) else {
            continue;
        };
        for (element, count) in &gas.composition {
            *element_totals.entry(element.clone()).or_insert(0.0) += f64::from(*count) * *amount;
        }
    }
    Ok(element_totals)
}

fn solve_equilibrium_inner(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    excluded_species: &BTreeSet<String>,
    probe: &mut Option<SolveProbe>,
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
        .chain(
            model
                .phases
                .iter()
                .flat_map(|phase| phase.composition.keys().cloned()),
        )
        .chain(
            model
                .gases
                .iter()
                .flat_map(|gas| gas.composition.keys().cloned()),
        )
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
    for (phase_id, amount) in &input.initial_solids_mol {
        if *amount <= 0.0 {
            continue;
        }
        let phase = model
            .phases
            .iter()
            .find(|phase| phase.id == *phase_id)
            .ok_or_else(|| {
                EquilibriumError::InvalidInput(format!(
                    "initial solid phase `{phase_id}` is not present in the equilibrium model"
                ))
            })?;
        for (element, count) in &phase.composition {
            *element_totals.entry(element.clone()).or_insert(0.0) += f64::from(*count) * *amount;
        }
    }

    for (gas_id, amount) in &input.initial_gases_mol {
        if *amount <= 0.0 {
            continue;
        }
        let gas = model
            .gases
            .iter()
            .find(|gas| gas.id == *gas_id)
            .ok_or_else(|| {
                EquilibriumError::InvalidInput(format!(
                    "initial gas `{gas_id}` is not present in the equilibrium model"
                ))
            })?;
        for (element, count) in &gas.composition {
            *element_totals.entry(element.clone()).or_insert(0.0) += f64::from(*count) * *amount;
        }
    }

    let system = build_active_system(model, &element_totals, excluded_species)?;
    let aqueous_reaction_k = evaluate_reaction_constants(model, &system, input.temperature_k)?;
    let phase_log10_k: Vec<f64> = model
        .phases
        .iter()
        .map(|phase| phase.log10_k.log10_k(input.temperature_k))
        .collect::<Result<_, _>>()?;
    let gas_log10_k: Vec<f64> = model
        .gases
        .iter()
        .map(|gas| gas.log10_k.log10_k(input.temperature_k))
        .collect::<Result<_, _>>()?;

    let positive_elements: BTreeSet<&str> = element_totals
        .iter()
        .filter(|(_, amount)| **amount > 0.0)
        .map(|(element, _)| element.as_str())
        .collect();
    let active_species_ids: BTreeSet<usize> = system.active_species.iter().copied().collect();
    let available_phases: Vec<usize> = model
        .phases
        .iter()
        .enumerate()
        .filter(|(_, phase)| {
            phase
                .composition
                .keys()
                .all(|element| positive_elements.contains(element.as_str()))
                && phase
                    .terms
                    .iter()
                    .all(|(species_index, _)| active_species_ids.contains(species_index))
        })
        .map(|(index, _)| index)
        .collect();
    let active_gases: Vec<usize> = if input.gas_volume_m3 > 0.0 {
        model
            .gases
            .iter()
            .enumerate()
            .filter(|(_, gas)| {
                gas.composition
                    .keys()
                    .all(|element| positive_elements.contains(element.as_str()))
                    && gas
                        .terms
                        .iter()
                        .all(|(species_index, _)| active_species_ids.contains(species_index))
            })
            .map(|(index, _)| index)
            .collect()
    } else {
        Vec::new()
    };

    let mut active_phases: Vec<usize> = Vec::new();
    let mut total_iterations = 0usize;
    let mut active_set_iterations = 0usize;
    for _ in 0..=MAX_PHASE_ACTIVE_SET_ITERATIONS {
        let phase_guesses: Vec<f64> = active_phases
            .iter()
            .map(|&phase_index| phase_amount_guess(&model.phases[phase_index], &element_totals))
            .collect();
        let gas_guesses: Vec<f64> = active_gases
            .iter()
            .map(|&gas_index| {
                gas_amount_guess(
                    &model.gases[gas_index],
                    &element_totals,
                    &input.initial_gases_mol,
                )
                .ln()
            })
            .collect();
        let base_guesses = initial_guesses(
            model,
            &system,
            &element_totals,
            solvent_amount_initial,
            input.water_mass_kg,
        );
        let mut last_error: Option<EquilibriumError> = None;
        let mut solved: Option<EquilibriumSolution> = None;
        for mut guess in base_guesses {
            guess.extend_from_slice(&phase_guesses);
            guess.extend_from_slice(&gas_guesses);
            match attempt_solve(
                model,
                activity,
                input,
                &system,
                &aqueous_reaction_k,
                &active_phases,
                &phase_log10_k,
                &active_gases,
                &gas_log10_k,
                guess,
                probe,
            ) {
                Ok(solution) => {
                    solved = Some(solution);
                    break;
                }
                Err(
                    error @ (EquilibriumError::NonConvergence { .. }
                    | EquilibriumError::SingularMatrix(_)),
                ) => {
                    last_error = Some(error);
                }
                Err(other) => return Err(other),
            }
        }
        let mut solution = match solved {
            Some(solution) => solution,
            None => {
                return Err(
                    last_error.unwrap_or_else(|| EquilibriumError::NonConvergence {
                        iterations: total_iterations,
                        max_mass_action_log10_residual: f64::INFINITY,
                        max_balance_relative_residual: f64::INFINITY,
                        message: "no starting points were available".to_owned(),
                    }),
                );
            }
        };
        total_iterations += solution.iterations;

        // Remove any present phase that collapsed to numerical zero.
        let remove_position = active_phases
            .iter()
            .enumerate()
            .find_map(|(pos, &phase_index)| {
                solution
                    .phases
                    .get(phase_index)
                    .filter(|result| result.final_amount_mol < PHASE_ABSENCE_TOLERANCE_MOL)
                    .map(|_| pos)
            });
        if let Some(pos) = remove_position {
            active_phases.remove(pos);
            active_set_iterations += 1;
            continue;
        }

        // Add the most supersaturated absent phase, one at a time.
        let mut best_addition: Option<(usize, f64)> = None;
        for &phase_index in &available_phases {
            if active_phases.contains(&phase_index) {
                continue;
            }
            let Some(result) = solution.phases.get(phase_index) else {
                continue;
            };
            let Some(saturation_index) = result.saturation_index else {
                continue;
            };
            if saturation_index > PHASE_SATURATION_TOLERANCE_LOG10
                && best_addition.is_none_or(|(_, best)| saturation_index > best)
            {
                best_addition = Some((phase_index, saturation_index));
            }
        }
        if let Some((phase_index, _)) = best_addition {
            if active_set_iterations >= MAX_PHASE_ACTIVE_SET_ITERATIONS {
                return Err(EquilibriumError::NonConvergence {
                    iterations: total_iterations,
                    max_mass_action_log10_residual: solution
                        .residuals
                        .max_mass_action_log10_residual,
                    max_balance_relative_residual: solution
                        .residuals
                        .max_element_relative_residual
                        .max(solution.residuals.charge_relative_residual),
                    message: "phase active-set iteration limit reached".to_owned(),
                });
            }
            active_phases.push(phase_index);
            active_set_iterations += 1;
            continue;
        }

        solution.iterations = total_iterations;
        solution.active_set_iterations = active_set_iterations;
        return Ok(solution);
    }
    Err(EquilibriumError::NonConvergence {
        iterations: total_iterations,
        max_mass_action_log10_residual: f64::INFINITY,
        max_balance_relative_residual: f64::INFINITY,
        message: "phase active-set did not converge within its iteration limit".to_owned(),
    })
}

fn phase_amount_guess(phase: &SolidPhase, element_totals: &BTreeMap<String, f64>) -> f64 {
    let limiting = phase
        .composition
        .iter()
        .map(|(element, count)| {
            element_totals.get(element).copied().unwrap_or(0.0) / f64::from(*count)
        })
        .fold(f64::INFINITY, f64::min);
    if limiting.is_finite() && limiting > 0.0 {
        (0.1 * limiting).max(1.0e-12)
    } else {
        1.0e-12
    }
}

fn gas_amount_guess(
    gas: &GasSpecies,
    element_totals: &BTreeMap<String, f64>,
    initial_gases: &BTreeMap<String, f64>,
) -> f64 {
    if let Some(initial) = initial_gases.get(&gas.id)
        && *initial > 0.0
    {
        return *initial;
    }
    let limiting = gas
        .composition
        .iter()
        .map(|(element, count)| {
            element_totals.get(element).copied().unwrap_or(0.0) / f64::from(*count)
        })
        .fold(f64::INFINITY, f64::min);
    if limiting.is_finite() && limiting > 0.0 {
        (0.1 * limiting).max(1.0e-12)
    } else {
        1.0e-12
    }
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
    for phase in &model.phases {
        let (min_k, max_k) = phase.temperature_range;
        if !temperature_in_range(input.temperature_k, min_k, max_k) {
            return Err(EquilibriumError::TemperatureOutOfRange {
                component: format!("phase `{}`", phase.id),
                temperature_k: input.temperature_k,
                min_k,
                max_k,
            });
        }
    }
    for (phase_id, amount) in &input.initial_solids_mol {
        if !amount.is_finite() || *amount < 0.0 {
            return Err(EquilibriumError::InvalidInput(format!(
                "initial solid amount for `{phase_id}` must be finite and non-negative"
            )));
        }
        if !model.phases.iter().any(|phase| phase.id == *phase_id) {
            return Err(EquilibriumError::InvalidInput(format!(
                "unknown initial solid phase `{phase_id}`"
            )));
        }
    }
    if !input.gas_volume_m3.is_finite() || input.gas_volume_m3 < 0.0 {
        return Err(EquilibriumError::InvalidInput(format!(
            "gas volume must be finite and non-negative, got {} m3",
            input.gas_volume_m3
        )));
    }
    if input.gas_volume_m3 == 0.0 && input.initial_gases_mol.values().any(|amount| *amount > 0.0) {
        return Err(EquilibriumError::InvalidInput(
            "initial gas amounts require a positive gas volume".to_owned(),
        ));
    }
    for gas in &model.gases {
        let (min_k, max_k) = gas.temperature_range;
        if !temperature_in_range(input.temperature_k, min_k, max_k) {
            return Err(EquilibriumError::TemperatureOutOfRange {
                component: format!("gas `{}`", gas.id),
                temperature_k: input.temperature_k,
                min_k,
                max_k,
            });
        }
    }
    for (gas_id, amount) in &input.initial_gases_mol {
        if !amount.is_finite() || *amount < 0.0 {
            return Err(EquilibriumError::InvalidInput(format!(
                "initial gas amount for `{gas_id}` must be finite and non-negative"
            )));
        }
        if !model.gases.iter().any(|gas| gas.id == *gas_id) {
            return Err(EquilibriumError::InvalidInput(format!(
                "unknown initial gas `{gas_id}`"
            )));
        }
    }
    match &input.heat_mode {
        HeatMode::Isothermal | HeatMode::Adiabatic => {}
        HeatMode::HeatLoss {
            room_temperature_k,
            heat_loss_coefficient_w_per_k,
            duration_s,
        } => {
            if !room_temperature_k.is_finite() || *room_temperature_k <= 0.0 {
                return Err(EquilibriumError::InvalidInput(format!(
                    "room temperature must be finite and positive, got {room_temperature_k} K"
                )));
            }
            if !heat_loss_coefficient_w_per_k.is_finite() || *heat_loss_coefficient_w_per_k < 0.0 {
                return Err(EquilibriumError::InvalidInput(format!(
                    "heat-loss coefficient must be finite and non-negative, got {heat_loss_coefficient_w_per_k} W/K"
                )));
            }
            if !duration_s.is_finite() || *duration_s < 0.0 {
                return Err(EquilibriumError::InvalidInput(format!(
                    "heat-loss duration must be finite and non-negative, got {duration_s} s"
                )));
            }
        }
    }
    Ok(())
}

fn build_active_system(
    model: &AqueousModel,
    element_totals: &BTreeMap<String, f64>,
    excluded_species: &BTreeSet<String>,
) -> Result<ActiveSystem, EquilibriumError> {
    let positive_elements: BTreeSet<&str> = element_totals
        .iter()
        .filter(|(_, amount)| **amount > 0.0)
        .map(|(element, _)| element.as_str())
        .collect();

    let mut active_species = Vec::new();
    for (index, species) in model.species.iter().enumerate() {
        if excluded_species.contains(&species.id) && !species.is_solvent {
            continue;
        }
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
    let mut constraint_phase_coeffs = Vec::with_capacity(selected.len());
    let mut constraint_gas_coeffs = Vec::with_capacity(selected.len());
    let mut constraint_labels = Vec::with_capacity(selected.len());
    for &row_index in &selected {
        constraint_rows.push(matrix[row_index].clone());
        constraint_totals.push(all_constraint_rows[row_index].2);
        let kind = &all_constraint_rows[row_index].0;
        constraint_labels.push(match kind {
            ConstraintKind::Element(element) => format!("element balance {element}"),
            ConstraintKind::Charge => "charge balance".to_owned(),
        });
        constraint_phase_coeffs.push(
            model
                .phases
                .iter()
                .map(|phase| match kind {
                    ConstraintKind::Element(element) => {
                        f64::from(phase.composition.get(element).copied().unwrap_or(0))
                    }
                    ConstraintKind::Charge => 0.0,
                })
                .collect(),
        );
        constraint_gas_coeffs.push(
            model
                .gases
                .iter()
                .map(|gas| match kind {
                    ConstraintKind::Element(element) => {
                        f64::from(gas.composition.get(element).copied().unwrap_or(0))
                    }
                    ConstraintKind::Charge => 0.0,
                })
                .collect(),
        );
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
        constraint_phase_coeffs,
        constraint_gas_coeffs,
        reaction_rows: reaction_residual_rows,
        constraint_labels,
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

#[allow(clippy::too_many_arguments)]
fn attempt_solve(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_k: &[f64],
    active_phases: &[usize],
    phase_log10_k: &[f64],
    active_gases: &[usize],
    gas_log10_k: &[f64],
    mut x: Vec<f64>,
    probe: &mut Option<SolveProbe>,
) -> Result<EquilibriumSolution, EquilibriumError> {
    let variable_count = system.solute_local.len() + 1 + active_phases.len() + active_gases.len();
    if x.len() != variable_count {
        return Err(EquilibriumError::Numerical(
            "initial guess has the wrong length".to_owned(),
        ));
    }

    let mut iterations = 0usize;
    let mut converged = false;
    for iteration in 0..MAX_NEWTON_ITERATIONS {
        let state = evaluate_state(
            model,
            activity,
            input,
            system,
            reaction_k,
            active_phases,
            phase_log10_k,
            active_gases,
            gas_log10_k,
            &x,
            true,
        )?;
        record_probe(probe, model, system, &x, &state.residual);
        if is_converged(
            model,
            activity,
            input,
            system,
            reaction_k,
            active_phases,
            phase_log10_k,
            active_gases,
            gas_log10_k,
            &x,
        )? {
            converged = true;
            iterations = iteration;
            break;
        }
        let mut jacobian = state.jacobian;
        let mut rhs: Vec<f64> = state.residual.iter().map(|value| -value).collect();
        let ns = system.solute_local.len();
        let mut column_labels: Vec<String> = system
            .solute_local
            .iter()
            .map(|&local| {
                format!(
                    "species log-molality {}",
                    model.species[system.active_species[local]].id
                )
            })
            .collect();
        column_labels.push("solvent log-amount".to_owned());
        for &phase_index in active_phases {
            column_labels.push(format!(
                "solid phase amount {}",
                model.phases[phase_index].name
            ));
        }
        for &gas_index in active_gases {
            column_labels.push(format!("gas log-amount {}", model.gases[gas_index].name));
        }
        if column_labels.len() != ns + 1 + active_phases.len() + active_gases.len() {
            return Err(EquilibriumError::Numerical(
                "column label count mismatch in solver".to_owned(),
            ));
        }
        let mut row_labels: Vec<String> = system.constraint_labels.clone();
        for &reaction_index in &system.active_reactions {
            row_labels.push(format!(
                "reaction mass action {}",
                model.reactions[reaction_index].id
            ));
        }
        for &phase_index in active_phases {
            row_labels.push(format!(
                "solid phase equilibrium {}",
                model.phases[phase_index].name
            ));
        }
        for &gas_index in active_gases {
            row_labels.push(format!("gas equilibrium {}", model.gases[gas_index].name));
        }
        if row_labels.len() != jacobian.len() {
            return Err(EquilibriumError::Numerical(
                "row label count mismatch in solver".to_owned(),
            ));
        }
        let delta = solve_linear_system_labeled(
            &mut jacobian,
            &mut rhs,
            Some(&column_labels),
            Some(&row_labels),
        )
        .map_err(|message| {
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
            let phase_start = system.solute_local.len() + 1;
            let phase_end = phase_start + active_phases.len();
            if candidate.iter().enumerate().any(|(index, value)| {
                !value.is_finite()
                    || ((index < phase_start || index >= phase_end)
                        && (*value < LOG_LOWER_BOUND || *value > LOG_UPPER_BOUND))
            }) {
                step *= 0.5;
                continue;
            }
            let trial = evaluate_state(
                model,
                activity,
                input,
                system,
                reaction_k,
                active_phases,
                phase_log10_k,
                active_gases,
                gas_log10_k,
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
            let diagnostics = diagnostics(
                model,
                activity,
                input,
                system,
                reaction_k,
                active_phases,
                phase_log10_k,
                active_gases,
                gas_log10_k,
                &x,
            )?;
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
        let diagnostics = diagnostics(
            model,
            activity,
            input,
            system,
            reaction_k,
            active_phases,
            phase_log10_k,
            active_gases,
            gas_log10_k,
            &x,
        )?;
        return Err(EquilibriumError::NonConvergence {
            iterations,
            max_mass_action_log10_residual: diagnostics.max_mass_action_log10_residual,
            max_balance_relative_residual: diagnostics
                .max_element_relative_residual
                .max(diagnostics.charge_relative_residual),
            message: "maximum iterations reached".to_owned(),
        });
    }

    finalize_solution(
        model,
        activity,
        input,
        system,
        reaction_k,
        active_phases,
        phase_log10_k,
        active_gases,
        gas_log10_k,
        &x,
        iterations,
    )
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

#[allow(clippy::too_many_arguments)]
fn evaluate_state(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    active_phases: &[usize],
    phase_log10_k: &[f64],
    active_gases: &[usize],
    gas_log10_k: &[f64],
    x: &[f64],
    with_jacobian: bool,
) -> Result<EvalState, EquilibriumError> {
    let ns = system.solute_local.len();
    let active_count = system.active_species.len();
    let phase_count = active_phases.len();
    let gas_count = active_gases.len();
    if x.len() != ns + 1 + phase_count + gas_count {
        return Err(EquilibriumError::Numerical(
            "solver variable vector has the wrong length".to_owned(),
        ));
    }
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
    let mut phase_amounts = Vec::with_capacity(phase_count);
    for position in 0..phase_count {
        // Active solid phase amounts are linear moles during the Newton
        // iteration so an unstable phase can pass through zero and be removed
        // by the active-set loop instead of being trapped at a log-variable
        // lower bound.
        let value = x[ns + 1 + position];
        if !value.is_finite() {
            return Err(EquilibriumError::Numerical(
                "solid phase amount is not finite".to_owned(),
            ));
        }
        phase_amounts.push(value);
    }
    let mut gas_amounts = Vec::with_capacity(gas_count);
    for position in 0..gas_count {
        let value = x[ns + 1 + phase_count + position].exp();
        if !value.is_finite() || value <= 0.0 {
            return Err(EquilibriumError::Numerical(
                "gas phase amount overflowed or is non-positive".to_owned(),
            ));
        }
        gas_amounts.push(value);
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
    let activity_inputs: Vec<ActivitySpeciesInput<'_>> = system
        .active_species
        .iter()
        .map(|index| {
            let item = &model.species[*index];
            ActivitySpeciesInput {
                id: item.id.as_str(),
                charge: item.charge,
            }
        })
        .collect();
    let evaluation = activity.evaluate(input.temperature_k, &activity_inputs, &molalities)?;
    if (evaluation.ionic_strength_mol_per_kg - ionic_strength).abs()
        > 1.0e-9 * ionic_strength.max(1.0)
    {
        return Err(EquilibriumError::Numerical(
            "activity model ionic strength disagrees with solver ionic strength".to_owned(),
        ));
    }
    let ln_water_activity = evaluation
        .ln_water_activity
        .unwrap_or_else(|| -(1.0 + mw * sum_solute_molality).ln());
    let activity_contains_water_slope = evaluation.ln_water_activity.is_some();
    let ln_gammas = evaluation.ln_gammas;
    let d_ln_gamma_d_molality = evaluation.d_ln_gamma_d_molality;
    let d_ln_water_activity_d_molality = evaluation.d_ln_water_activity_d_molality;

    let mut phase_sums = vec![0.0; system.constraint_rows.len()];
    for (row_index, coefficients) in system.constraint_phase_coeffs.iter().enumerate() {
        let mut sum = 0.0;
        for (position, &phase_index) in active_phases.iter().enumerate() {
            sum += coefficients[phase_index] * phase_amounts[position];
        }
        phase_sums[row_index] = sum;
    }
    let mut gas_sums = vec![0.0; system.constraint_rows.len()];
    for (row_index, coefficients) in system.constraint_gas_coeffs.iter().enumerate() {
        let mut sum = 0.0;
        for (position, &gas_index) in active_gases.iter().enumerate() {
            sum += coefficients[gas_index] * gas_amounts[position];
        }
        gas_sums[row_index] = sum;
    }

    let mut residual = Vec::with_capacity(active_count + phase_count + gas_count);
    for (row_index, row) in system.constraint_rows.iter().enumerate() {
        let mut lhs = row[system.solvent_local];
        for &local in &system.solute_local {
            lhs += row[local] * molalities[local] * mw;
        }
        lhs += (phase_sums[row_index] + gas_sums[row_index]) / solvent_moles;
        lhs -= system.constraint_totals[row_index] / solvent_moles;
        residual.push(lhs);
    }

    let mass_action_value = |row: &[f64], log10_k: f64| -> f64 {
        let mut value = row[system.solvent_local] * ln_water_activity;
        for &local in &system.solute_local {
            let coefficient = row[local];
            if coefficient != 0.0 {
                value += coefficient * (ln_gammas[local] + molalities[local].ln());
            }
        }
        value - LN_10 * log10_k
    };

    for (row, log10_k) in system.reaction_rows.iter().zip(reaction_log10_k.iter()) {
        residual.push(mass_action_value(row, *log10_k));
    }

    let mut phase_rows = Vec::with_capacity(phase_count);
    for &phase_index in active_phases {
        let phase = &model.phases[phase_index];
        let mut row = vec![0.0; active_count];
        for &(species_index, coefficient) in &phase.terms {
            let local = system
                .active_species
                .iter()
                .position(|candidate| *candidate == species_index)
                .ok_or_else(|| {
                    EquilibriumError::InvalidModel(format!(
                        "phase `{}` references an inactive aqueous species",
                        phase.id
                    ))
                })?;
            row[local] += coefficient;
        }
        let log10_k = phase_log10_k.get(phase_index).copied().ok_or_else(|| {
            EquilibriumError::Numerical(format!("missing logK for phase `{}`", phase.id))
        })?;
        residual.push(mass_action_value(&row, log10_k));
        phase_rows.push(row);
    }

    let gas_volume = input.gas_volume_m3;
    if gas_count > 0 && (!gas_volume.is_finite() || gas_volume <= 0.0) {
        return Err(EquilibriumError::InvalidInput(
            "active gas components require a positive gas volume".to_owned(),
        ));
    }
    let gas_fugacity_factor = if gas_count > 0 {
        (GAS_CONSTANT_J_PER_MOL_K * input.temperature_k / (gas_volume * STANDARD_PRESSURE_PA)).ln()
    } else {
        0.0
    };
    let mut gas_rows = Vec::with_capacity(gas_count);
    for (position, &gas_index) in active_gases.iter().enumerate() {
        let gas = &model.gases[gas_index];
        let mut row = vec![0.0; active_count];
        for &(species_index, coefficient) in &gas.terms {
            let local = system
                .active_species
                .iter()
                .position(|candidate| *candidate == species_index)
                .ok_or_else(|| {
                    EquilibriumError::InvalidModel(format!(
                        "gas `{}` references an inactive aqueous species",
                        gas.id
                    ))
                })?;
            row[local] += coefficient;
        }
        let log10_k = gas_log10_k.get(gas_index).copied().ok_or_else(|| {
            EquilibriumError::Numerical(format!("missing logK for gas `{}`", gas.id))
        })?;
        let ln_amount = ns + 1 + phase_count + position;
        let ln_fugacity = x[ln_amount] + gas_fugacity_factor;
        residual.push(mass_action_value(&row, log10_k) - ln_fugacity);
        gas_rows.push(row);
    }

    let mut jacobian = Vec::new();
    if with_jacobian {
        let columns = ns + 1 + phase_count + gas_count;
        let rows = active_count + phase_count + gas_count;
        let mut matrix = vec![vec![0.0; columns]; rows];
        for (row_index, row) in system.constraint_rows.iter().enumerate() {
            for (position, &local) in system.solute_local.iter().enumerate() {
                matrix[row_index][position] = row[local] * molalities[local] * mw;
            }
            matrix[row_index][ns] =
                (system.constraint_totals[row_index] - phase_sums[row_index] - gas_sums[row_index])
                    / solvent_moles;
            for (position, &phase_index) in active_phases.iter().enumerate() {
                matrix[row_index][ns + 1 + position] =
                    system.constraint_phase_coeffs[row_index][phase_index] / solvent_moles;
            }
            for (position, &gas_index) in active_gases.iter().enumerate() {
                matrix[row_index][ns + 1 + phase_count + position] =
                    system.constraint_gas_coeffs[row_index][gas_index] * gas_amounts[position]
                        / solvent_moles;
            }
        }
        let reaction_derivative = |row: &[f64], local: usize| -> f64 {
            let mut derivative = row[local];
            let nu_water = row[system.solvent_local];
            if nu_water != 0.0 {
                let water_slope = if activity_contains_water_slope {
                    d_ln_water_activity_d_molality[local] * molalities[local]
                } else {
                    -(mw * molalities[local]) / (1.0 + mw * sum_solute_molality)
                };
                derivative += nu_water * water_slope;
            }
            for &other_local in &system.solute_local {
                let nu = row[other_local];
                if nu != 0.0 {
                    derivative +=
                        nu * molalities[local] * d_ln_gamma_d_molality[other_local][local];
                }
            }
            derivative
        };
        let constraint_count = system.constraint_rows.len();
        for (reaction_index, row) in system.reaction_rows.iter().enumerate() {
            let out_row = constraint_count + reaction_index;
            for (position, &local) in system.solute_local.iter().enumerate() {
                matrix[out_row][position] = reaction_derivative(row, local);
            }
        }
        let phase_row_start = constraint_count + system.reaction_rows.len();
        for (position, row) in phase_rows.iter().enumerate() {
            let out_row = phase_row_start + position;
            for (solute_position, &local) in system.solute_local.iter().enumerate() {
                matrix[out_row][solute_position] = reaction_derivative(row, local);
            }
        }
        let gas_row_start = phase_row_start + phase_rows.len();
        for (position, row) in gas_rows.iter().enumerate() {
            let out_row = gas_row_start + position;
            for (solute_position, &local) in system.solute_local.iter().enumerate() {
                matrix[out_row][solute_position] = reaction_derivative(row, local);
            }
            matrix[out_row][ns + 1 + phase_count + position] = -1.0;
        }
        jacobian = matrix;
    }

    Ok(EvalState {
        active_molalities: molalities,
        solvent_moles,
        ionic_strength,
        ln_gammas,
        ln_water_activity,
        phase_amounts,
        gas_amounts,
        residual,
        jacobian,
    })
}

#[allow(clippy::too_many_arguments)]
fn is_converged(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    active_phases: &[usize],
    phase_log10_k: &[f64],
    active_gases: &[usize],
    gas_log10_k: &[f64],
    x: &[f64],
) -> Result<bool, EquilibriumError> {
    let diagnostics = diagnostics(
        model,
        activity,
        input,
        system,
        reaction_log10_k,
        active_phases,
        phase_log10_k,
        active_gases,
        gas_log10_k,
        x,
    )?;
    Ok(diagnostics.converged)
}

#[allow(clippy::too_many_arguments)]
fn diagnostics(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    active_phases: &[usize],
    phase_log10_k: &[f64],
    active_gases: &[usize],
    gas_log10_k: &[f64],
    x: &[f64],
) -> Result<ResidualReport, EquilibriumError> {
    let state = evaluate_state(
        model,
        activity,
        input,
        system,
        reaction_log10_k,
        active_phases,
        phase_log10_k,
        active_gases,
        gas_log10_k,
        x,
        false,
    )?;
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
        for (position, &phase_index) in active_phases.iter().enumerate() {
            let count = model.phases[phase_index]
                .composition
                .get(element)
                .copied()
                .unwrap_or(0);
            calculated += f64::from(count) * state.phase_amounts[position];
        }
        for (position, &gas_index) in active_gases.iter().enumerate() {
            let count = model.gases[gas_index]
                .composition
                .get(element)
                .copied()
                .unwrap_or(0);
            calculated += f64::from(count) * state.gas_amounts[position];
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
    let phase_row_start = system.constraint_rows.len() + system.reaction_rows.len();
    let phase_row_end = phase_row_start + active_phases.len();
    let mut max_phase_equilibrium = 0.0_f64;
    for value in state
        .residual
        .iter()
        .take(phase_row_end)
        .skip(phase_row_start)
    {
        max_phase_equilibrium = max_phase_equilibrium.max((value / LN_10).abs());
    }
    let mut max_gas_equilibrium = 0.0_f64;
    for value in state.residual.iter().skip(phase_row_end) {
        max_gas_equilibrium = max_gas_equilibrium.max((value / LN_10).abs());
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
        && max_mass_action <= MASS_ACTION_LOG10_TOLERANCE
        && max_phase_equilibrium <= MASS_ACTION_LOG10_TOLERANCE
        && max_gas_equilibrium <= MASS_ACTION_LOG10_TOLERANCE;
    let _ = input;
    Ok(ResidualReport {
        converged,
        max_mass_action_log10_residual: max_mass_action,
        max_phase_equilibrium_log10_residual: max_phase_equilibrium,
        max_gas_equilibrium_log10_residual: max_gas_equilibrium,
        max_element_relative_residual: max_element,
        charge_balance_mol: charge_calculated,
        charge_relative_residual: charge_relative,
        element_balances,
        charge_balance,
    })
}

fn compute_heat(
    model: &AqueousModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    species_results: &[SpeciesResult],
    phase_results: &[PhaseResult],
    gas_phase: Option<&GasPhaseResult>,
) -> Result<(Option<HeatResult>, Option<String>), EquilibriumError> {
    let has_added_elements = input
        .added_elements_mol
        .values()
        .any(|amount| *amount > 0.0);
    let mut initial_enthalpy_j = 0.0_f64;
    if has_added_elements {
        if let Some(reason) = &input.initial_reagent_heat_unavailable_reason {
            return Ok((None, Some(reason.clone())));
        }
        if input.initial_reagent_species_mol.is_empty() {
            return Ok((
                None,
                Some(
                    "initial reagent additions are specified only as element totals; their initial species and enthalpies are not defined, so reaction heat is not calculated (use explicit initial solids/gases or solvent-only input)"
                        .to_owned(),
                ),
            ));
        }
        for (species_id, amount_mol) in &input.initial_reagent_species_mol {
            if *amount_mol <= 0.0 {
                continue;
            }
            let Some(species) = model
                .species
                .iter()
                .find(|species| species.id == *species_id)
            else {
                return Err(EquilibriumError::InvalidModel(format!(
                    "initial reagent species `{species_id}` is absent from the equilibrium model"
                )));
            };
            let Some(enthalpy) = species.standard_enthalpy_j_per_mol else {
                return Ok((
                    None,
                    Some(format!(
                        "standard enthalpy is unavailable for initial reagent species `{species_id}`; reaction heat is not calculated"
                    )),
                ));
            };
            initial_enthalpy_j += *amount_mol * enthalpy;
        }
    }
    let mut final_species_enthalpy_j = 0.0_f64;
    for (local, &original_index) in system.active_species.iter().enumerate() {
        let species = &model.species[original_index];
        let Some(enthalpy) = species.standard_enthalpy_j_per_mol else {
            return Ok((
                None,
                Some(format!(
                    "standard enthalpy is unavailable for active aqueous species `{}`",
                    species.id
                )),
            ));
        };
        final_species_enthalpy_j += species_results[local].amount_mol * enthalpy;
    }
    for (phase_id, amount) in &input.initial_solids_mol {
        if *amount <= 0.0 {
            continue;
        }
        let Some(phase) = model.phases.iter().find(|phase| phase.id == *phase_id) else {
            return Err(EquilibriumError::InvalidModel(format!(
                "unknown initial solid `{phase_id}` in heat calculation"
            )));
        };
        let Some(enthalpy) = phase.standard_enthalpy_j_per_mol else {
            return Ok((
                None,
                Some(format!(
                    "standard enthalpy is unavailable for initial solid phase `{phase_id}`"
                )),
            ));
        };
        initial_enthalpy_j += *amount * enthalpy;
    }
    for (gas_id, amount) in &input.initial_gases_mol {
        if *amount <= 0.0 {
            continue;
        }
        let Some(gas) = model.gases.iter().find(|gas| gas.id == *gas_id) else {
            return Err(EquilibriumError::InvalidModel(format!(
                "unknown initial gas `{gas_id}` in heat calculation"
            )));
        };
        let Some(enthalpy) = gas.standard_enthalpy_j_per_mol else {
            return Ok((
                None,
                Some(format!(
                    "standard enthalpy is unavailable for initial gas component `{gas_id}`"
                )),
            ));
        };
        initial_enthalpy_j += *amount * enthalpy;
    }
    let mut final_phase_enthalpy_j = 0.0_f64;
    for result in phase_results {
        if result.final_amount_mol <= 0.0 {
            continue;
        }
        let Some(phase) = model.phases.iter().find(|phase| phase.id == result.id) else {
            return Err(EquilibriumError::InvalidModel(format!(
                "phase `{}` missing from model during heat calculation",
                result.id
            )));
        };
        let Some(enthalpy) = phase.standard_enthalpy_j_per_mol else {
            return Ok((
                None,
                Some(format!(
                    "standard enthalpy is unavailable for solid phase `{}`",
                    phase.id
                )),
            ));
        };
        final_phase_enthalpy_j += result.final_amount_mol * enthalpy;
    }
    let mut final_gas_enthalpy_j = 0.0_f64;
    if let Some(phase) = gas_phase {
        for component in &phase.components {
            if component.final_amount_mol <= 0.0 {
                continue;
            }
            let Some(gas) = model.gases.iter().find(|gas| gas.id == component.id) else {
                return Err(EquilibriumError::InvalidModel(format!(
                    "gas `{}` missing from model during heat calculation",
                    component.id
                )));
            };
            let Some(enthalpy) = gas.standard_enthalpy_j_per_mol else {
                return Ok((
                    None,
                    Some(format!(
                        "standard enthalpy is unavailable for gas component `{}`",
                        gas.id
                    )),
                ));
            };
            final_gas_enthalpy_j += component.final_amount_mol * enthalpy;
        }
    }
    let final_enthalpy_j = final_species_enthalpy_j + final_phase_enthalpy_j + final_gas_enthalpy_j;
    let delta_h_j = final_enthalpy_j - initial_enthalpy_j;
    if !delta_h_j.is_finite() {
        return Err(EquilibriumError::Numerical(
            "heat calculation produced a non-finite enthalpy change".to_owned(),
        ));
    }
    let solvent_moles = species_results[system.solvent_local].amount_mol;
    let heat_capacity_j_per_k = model
        .solvent_molar_heat_capacity_j_per_mol_k
        .map(|capacity| capacity * solvent_moles)
        .filter(|capacity| capacity.is_finite() && *capacity > 0.0);
    let (estimated_final_temperature_k, note) = match &input.heat_mode {
        HeatMode::Isothermal => (Some(input.temperature_k), None),
        HeatMode::Adiabatic => {
            if let Some(capacity) = heat_capacity_j_per_k {
                let estimate = input.temperature_k - delta_h_j / capacity;
                if estimate.is_finite() && estimate > 0.0 {
                    (Some(estimate), None)
                } else {
                    (
                        None,
                        Some(
                            "adiabatic temperature estimate was non-finite or non-positive and was rejected"
                                .to_owned(),
                        ),
                    )
                }
            } else {
                (
                    None,
                    Some(
                        "solvent molar heat capacity is unavailable; adiabatic temperature estimate cannot be calculated"
                            .to_owned(),
                    ),
                )
            }
        }
        HeatMode::HeatLoss {
            room_temperature_k,
            heat_loss_coefficient_w_per_k,
            duration_s,
        } => {
            if let Some(capacity) = heat_capacity_j_per_k {
                let adiabatic = input.temperature_k - delta_h_j / capacity;
                if adiabatic.is_finite() && adiabatic > 0.0 {
                    let decay = (-heat_loss_coefficient_w_per_k * duration_s / capacity).exp();
                    let estimate = room_temperature_k + (adiabatic - room_temperature_k) * decay;
                    if estimate.is_finite() && estimate > 0.0 {
                        (Some(estimate), None)
                    } else {
                        (
                            None,
                            Some(
                                "heat-loss temperature estimate was non-finite or non-positive and was rejected"
                                    .to_owned(),
                            ),
                        )
                    }
                } else {
                    (
                        None,
                        Some(
                            "adiabatic temperature estimate was non-finite or non-positive and was rejected"
                                .to_owned(),
                        ),
                    )
                }
            } else {
                (
                    None,
                    Some(
                        "solvent molar heat capacity is unavailable; heat-loss temperature estimate cannot be calculated"
                            .to_owned(),
                    ),
                )
            }
        }
    };
    Ok((
        Some(HeatResult {
            mode: input.heat_mode.clone(),
            delta_h_j,
            heat_released_isothermal_j: -delta_h_j,
            heat_capacity_j_per_k,
            estimated_final_temperature_k,
            accuracy: model.accuracy,
            note,
            enthalpy_source_note: input.initial_reagent_source_note.clone().or_else(|| {
                Some(
                    "standard enthalpies derived from active data-pack species/phase/gas records"
                        .to_owned(),
                )
            }),
        }),
        None,
    ))
}

#[allow(clippy::too_many_arguments)]
fn finalize_solution(
    model: &AqueousModel,
    activity: &dyn ActivityModel,
    input: &EquilibriumInput,
    system: &ActiveSystem,
    reaction_log10_k: &[f64],
    active_phases: &[usize],
    phase_log10_k: &[f64],
    active_gases: &[usize],
    gas_log10_k: &[f64],
    x: &[f64],
    iterations: usize,
) -> Result<EquilibriumSolution, EquilibriumError> {
    let state = evaluate_state(
        model,
        activity,
        input,
        system,
        reaction_log10_k,
        active_phases,
        phase_log10_k,
        active_gases,
        gas_log10_k,
        x,
        false,
    )?;
    let residuals = diagnostics(
        model,
        activity,
        input,
        system,
        reaction_log10_k,
        active_phases,
        phase_log10_k,
        active_gases,
        gas_log10_k,
        x,
    )?;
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
    let phase_potentials = model.phase_standard_potentials(input.temperature_k, &potentials)?;
    let mut gibbs_energy_over_rt = 0.0;
    for (local, &original_index) in system.active_species.iter().enumerate() {
        let ln_activity = if local == system.solvent_local {
            state.ln_water_activity
        } else {
            state.ln_gammas[local] + state.active_molalities[local].ln()
        };
        gibbs_energy_over_rt += amounts[local] * (potentials[original_index] + ln_activity);
    }
    for (position, &phase_index) in active_phases.iter().enumerate() {
        gibbs_energy_over_rt += state.phase_amounts[position] * phase_potentials[phase_index];
    }
    let gas_potentials = model.gas_standard_potentials(input.temperature_k, &potentials)?;
    for (position, &gas_index) in active_gases.iter().enumerate() {
        let gas = &model.gases[gas_index];
        let ln_fugacity = state.gas_amounts[position].ln()
            + (GAS_CONSTANT_J_PER_MOL_K * input.temperature_k
                / (input.gas_volume_m3 * STANDARD_PRESSURE_PA))
                .ln();
        gibbs_energy_over_rt +=
            state.gas_amounts[position] * (gas_potentials[gas_index] + ln_fugacity);
        let _ = gas;
    }

    let mut phase_results = Vec::with_capacity(model.phases.len());
    for (phase_index, phase) in model.phases.iter().enumerate() {
        let active_position = active_phases
            .iter()
            .position(|candidate| *candidate == phase_index);
        let final_amount = active_position
            .map(|position| state.phase_amounts[position])
            .unwrap_or(0.0);
        let initial_amount = input
            .initial_solids_mol
            .get(&phase.id)
            .copied()
            .unwrap_or(0.0);
        let mut natural = 0.0;
        let mut evaluable = true;
        for &(species_index, coefficient) in &phase.terms {
            let Some(local) = system
                .active_species
                .iter()
                .position(|candidate| *candidate == species_index)
            else {
                evaluable = false;
                break;
            };
            let ln_activity = if local == system.solvent_local {
                state.ln_water_activity
            } else {
                state.ln_gammas[local] + state.active_molalities[local].ln()
            };
            natural += coefficient * ln_activity;
        }
        let saturation_index = evaluable.then(|| natural / LN_10 - phase_log10_k[phase_index]);
        phase_results.push(PhaseResult {
            id: phase.id.clone(),
            name: phase.name.clone(),
            formula: phase.formula.clone(),
            initial_amount_mol: initial_amount,
            final_amount_mol: final_amount,
            change_mol: final_amount - initial_amount,
            saturation_index,
        });
    }

    let gas_phase = if input.gas_volume_m3 > 0.0 && !model.gases.is_empty() {
        let mut components = Vec::with_capacity(model.gases.len());
        let mut total_pressure_pa = 0.0_f64;
        for (gas_index, gas) in model.gases.iter().enumerate() {
            let active_position = active_gases
                .iter()
                .position(|candidate| *candidate == gas_index);
            let final_amount = active_position
                .map(|position| state.gas_amounts[position])
                .unwrap_or(0.0);
            let partial_pressure_pa =
                final_amount * GAS_CONSTANT_J_PER_MOL_K * input.temperature_k / input.gas_volume_m3;
            let fugacity_bar = partial_pressure_pa / STANDARD_PRESSURE_PA;
            total_pressure_pa += partial_pressure_pa;
            components.push(GasResult {
                id: gas.id.clone(),
                name: gas.name.clone(),
                formula: gas.formula.clone(),
                initial_amount_mol: input.initial_gases_mol.get(&gas.id).copied().unwrap_or(0.0),
                final_amount_mol: final_amount,
                partial_pressure_pa,
                fugacity_bar,
            });
        }
        Some(GasPhaseResult {
            volume_m3: input.gas_volume_m3,
            total_pressure_pa,
            components,
        })
    } else {
        None
    };

    let (mut heat, heat_unavailable_reason) = compute_heat(
        model,
        input,
        system,
        &species_results,
        &phase_results,
        gas_phase.as_ref(),
    )?;

    let mut accuracy = model.result_accuracy_basis.weakest(activity.accuracy());
    let mut warnings = Vec::new();
    if let Some(threshold) = activity.ionic_strength_warning_threshold()
        && state.ionic_strength > threshold + 1.0e-6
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
    warnings.extend(oxidation_state_warnings(
        model,
        input,
        &species_results,
        &phase_results,
        gas_phase.as_ref(),
    ));
    warnings.extend(kinetic_selection_notes(&phase_results));
    if let Some(result) = &mut heat {
        // Owner-approved M4 heat scope: every heat figure is labelled
        // Estimated (approximate heat model: constant reaction enthalpy,
        // solvent-only heat capacity, adiabatic/lossy estimates ignore
        // re-equilibration at the shifted temperature). This label is
        // reported on the heat result and does not downgrade the separately
        // reported equilibrium state accuracy.
        result.accuracy = AccuracyLabel::Estimated;
    }

    Ok(EquilibriumSolution {
        temperature_k: input.temperature_k,
        pressure_pa: input.pressure_pa,
        ph,
        ionic_strength_mol_per_kg: state.ionic_strength,
        water_activity: state.ln_water_activity.exp(),
        solvent_amount_mol: solvent_moles,
        species: species_results,
        phases: phase_results,
        gas_phase,
        heat,
        heat_unavailable_reason,
        excluded_species,
        gibbs_energy_over_rt,
        iterations,
        active_set_iterations: 0,
        method: EQUILIBRIUM_METHOD,
        activity_model: activity.name().to_owned(),
        standard_state_note: model.standard_state_note.clone(),
        accuracy,
        warnings,
        residuals,
    })
}

fn add_composition_oxidation(
    buckets: &mut BTreeMap<String, Vec<OxidationStateAmount>>,
    composition: &BTreeMap<String, u32>,
    charge: i32,
    amount_mol: f64,
) {
    if amount_mol <= 0.0 || !amount_mol.is_finite() {
        return;
    }
    let Some(states) = element_oxidation_states(composition, charge) else {
        return;
    };
    for (element, state) in states {
        let count = composition.get(&element).copied().unwrap_or(0);
        if count == 0 {
            continue;
        }
        let element_amount = amount_mol * f64::from(count);
        add_oxidation_amount(buckets.entry(element).or_default(), state, element_amount);
    }
}

fn oxidation_summary(buckets: &[OxidationStateAmount]) -> Option<(f64, f64, f64)> {
    let total: f64 = buckets.iter().map(|bucket| bucket.amount_mol).sum();
    if total <= 0.0 || !total.is_finite() {
        return None;
    }
    let average = buckets
        .iter()
        .map(|bucket| bucket.state * bucket.amount_mol)
        .sum::<f64>()
        / total;
    let dominant = buckets
        .iter()
        .max_by(|left, right| left.amount_mol.total_cmp(&right.amount_mol))?;
    Some((average, dominant.state, dominant.amount_mol / total))
}

fn format_oxidation_state(state: f64) -> String {
    if (state - state.round()).abs() < 1.0e-6 {
        format!("{:+}", state.round() as i32)
    } else {
        format!("{state:+.3}")
    }
}

fn oxidation_state_warnings(
    model: &AqueousModel,
    input: &EquilibriumInput,
    species_results: &[SpeciesResult],
    phase_results: &[PhaseResult],
    gas_phase: Option<&GasPhaseResult>,
) -> Vec<String> {
    let mut initial: BTreeMap<String, Vec<OxidationStateAmount>> = BTreeMap::new();
    for (element, buckets) in &input.added_oxidation_state_amounts {
        let target = initial.entry(element.clone()).or_default();
        for bucket in buckets {
            add_oxidation_amount(target, bucket.state, bucket.amount_mol);
        }
    }
    for (phase_id, amount_mol) in &input.initial_solids_mol {
        if let Some(phase) = model.phases.iter().find(|phase| phase.id == *phase_id) {
            add_composition_oxidation(&mut initial, &phase.composition, 0, *amount_mol);
        }
    }
    for (gas_id, amount_mol) in &input.initial_gases_mol {
        if let Some(gas) = model.gases.iter().find(|gas| gas.id == *gas_id) {
            add_composition_oxidation(&mut initial, &gas.composition, 0, *amount_mol);
        }
    }

    let mut final_buckets: BTreeMap<String, Vec<OxidationStateAmount>> = BTreeMap::new();
    for result in species_results {
        if let Some(species) = model.species.iter().find(|species| species.id == result.id) {
            add_composition_oxidation(
                &mut final_buckets,
                &species.composition,
                species.charge,
                result.amount_mol,
            );
        }
    }
    for result in phase_results {
        if let Some(phase) = model.phases.iter().find(|phase| phase.id == result.id) {
            add_composition_oxidation(
                &mut final_buckets,
                &phase.composition,
                0,
                result.final_amount_mol,
            );
        }
    }
    if let Some(gas_phase) = gas_phase {
        for component in &gas_phase.components {
            if let Some(gas) = model.gases.iter().find(|gas| gas.id == component.id) {
                add_composition_oxidation(
                    &mut final_buckets,
                    &gas.composition,
                    0,
                    component.final_amount_mol,
                );
            }
        }
    }

    let mut warnings = Vec::new();
    for (element, initial_buckets) in &initial {
        if matches!(element.as_str(), "H" | "O") {
            continue;
        }
        let Some((initial_average, initial_state, initial_fraction)) =
            oxidation_summary(initial_buckets)
        else {
            continue;
        };
        let Some(final_buckets) = final_buckets.get(element) else {
            continue;
        };
        let Some((final_average, final_state, final_fraction)) = oxidation_summary(final_buckets)
        else {
            continue;
        };
        if (initial_average - final_average).abs() <= 1.0e-6 {
            continue;
        }
        warnings.push(format!(
            "oxidation-state change: {element} changed from {} ({:.1}% of initial {element}) to {} ({:.1}% of final {element}) because the equilibrium model includes redox reactions/electron balance; closed-system equilibrium redistributed electrons (equilibrium only, no kinetic barrier; see model redox metadata)",
            format_oxidation_state(initial_state),
            initial_fraction * 100.0,
            format_oxidation_state(final_state),
            final_fraction * 100.0
        ));
    }
    warnings
}

fn kinetic_selection_notes(phase_results: &[PhaseResult]) -> Vec<String> {
    let present = |needle: &str| {
        phase_results.iter().any(|phase| {
            phase.final_amount_mol > PHASE_ABSENCE_TOLERANCE_MOL
                && (phase.name.to_ascii_lowercase().contains(needle)
                    || phase.id.to_ascii_lowercase().contains(needle))
        })
    };
    let mut notes = Vec::new();
    if present("tenorite") {
        notes.push(
            "kinetic-selection note: equilibrium solid is Tenorite (CuO); Cu(OH)2 is often kinetically favoured at low temperature, but this equilibrium calculation does not model precipitation kinetics or phase-selection barriers (timing Unknown)".to_owned(),
        );
    }
    if present("hematite") {
        notes.push(
            "kinetic-selection note: equilibrium solid is Hematite (Fe2O3); ferrihydrite/amorphous Fe(OH)3(a) is often kinetically favoured at low temperature, but this equilibrium calculation does not model precipitation kinetics or phase-selection barriers (timing Unknown)".to_owned(),
        );
    }
    notes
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
fn solve_linear_system(matrix: &mut [Vec<f64>], rhs: &mut [f64]) -> Result<Vec<f64>, String> {
    solve_linear_system_labeled(matrix, rhs, None, None)
}

#[allow(clippy::needless_range_loop)]
fn solve_linear_system_labeled(
    matrix: &mut [Vec<f64>],
    rhs: &mut [f64],
    column_labels: Option<&[String]>,
    row_labels: Option<&[String]>,
) -> Result<Vec<f64>, String> {
    let n = matrix.len();
    if n == 0 || matrix.iter().any(|row| row.len() != n) || rhs.len() != n {
        return Err("linear system dimensions are inconsistent".to_owned());
    }
    if column_labels.is_some_and(|labels| labels.len() != n)
        || row_labels.is_some_and(|labels| labels.len() != n)
    {
        return Err("linear system label count mismatch".to_owned());
    }
    let scale = matrix
        .iter()
        .flat_map(|row| row.iter())
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    if !scale.is_finite() || scale == 0.0 {
        return Err("linear system is singular (zero matrix)".to_owned());
    }
    let mut row_order: Vec<usize> = (0..n).collect();
    let label_text = |prefix: &str, labels: Option<&[String]>, index: usize| -> String {
        labels
            .and_then(|labels| labels.get(index))
            .map(|label| format!("{prefix} `{label}`"))
            .unwrap_or_else(|| format!("{prefix} {index}"))
    };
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
            return Err(format!(
                "singular pivot at column {col} ({}) while eliminating equation row {col} ({}); degenerate species/phase/constraint or rank deficiency",
                label_text("variable", column_labels, col),
                label_text("equation", row_labels, row_order[col])
            ));
        }
        if pivot_row != col {
            matrix.swap(col, pivot_row);
            rhs.swap(col, pivot_row);
            row_order.swap(col, pivot_row);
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
            return Err(format!(
                "singular back-substitution pivot at column {row_index} ({}) for equation row {row_index} ({}); degenerate species/phase/constraint",
                label_text("variable", column_labels, row_index),
                label_text("equation", row_labels, row_order[row_index])
            ));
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
                standard_enthalpy_j_per_mol: None,
            },
            AqueousSpecies {
                id: "H+".to_owned(),
                name: "Hydrogen ion".to_owned(),
                charge: 1,
                composition: BTreeMap::from([("H".to_owned(), 1)]),
                is_solvent: false,
                standard_enthalpy_j_per_mol: None,
            },
            AqueousSpecies {
                id: "OH-".to_owned(),
                name: "Hydroxide ion".to_owned(),
                charge: -1,
                composition: BTreeMap::from([("O".to_owned(), 1), ("H".to_owned(), 1)]),
                is_solvent: false,
                standard_enthalpy_j_per_mol: None,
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
                standard_enthalpy_j_per_mol: None,
            });
            species.push(AqueousSpecies {
                id: "HCl".to_owned(),
                name: "Hydrogen chloride".to_owned(),
                charge: 0,
                composition: BTreeMap::from([("H".to_owned(), 1), ("Cl".to_owned(), 1)]),
                is_solvent: false,
                standard_enthalpy_j_per_mol: None,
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
            Vec::new(),
            Vec::new(),
            basis,
            0,
            0.018_016,
            None,
            AccuracyLabel::Unknown,
            "Synthetic fixture standard state: 1 mol/kg aqueous, 1 bar, ideal mole-fraction water activity"
                .to_owned(),
        )
        .unwrap()
    }

    fn davies() -> DaviesActivity {
        DaviesActivity::new((298.15, 298.15), 0.5, AccuracyLabel::Calculated).unwrap()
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
    fn labeled_linear_solver_names_degenerate_variable_and_equation() {
        let mut matrix = vec![vec![1.0, 1.0], vec![2.0, 2.0]];
        let mut rhs = vec![1.0, 2.0];
        let columns = vec![
            "species log-molality Cu+2".to_owned(),
            "solid phase amount CuO".to_owned(),
        ];
        let rows = vec![
            "element balance Cu".to_owned(),
            "reaction mass action rxn_Cu".to_owned(),
        ];
        let error = solve_linear_system_labeled(&mut matrix, &mut rhs, Some(&columns), Some(&rows))
            .unwrap_err();
        assert!(error.contains("singular pivot"), "{error}");
        assert!(
            error.contains("species log-molality Cu+2") || error.contains("solid phase amount CuO"),
            "{error}"
        );
        assert!(
            error.contains("element balance Cu") || error.contains("reaction mass action rxn_Cu"),
            "{error}"
        );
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
