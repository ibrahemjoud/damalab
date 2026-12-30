//! Stoichiometric matrices, conservation checks, and exact reaction balancing.
//!
//! Sign convention: products positive, reactants negative in every
//! stoichiometric term and in `dn/dt = S r`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::reaction::{Reaction, ReactionDiagnostic, SpeciesCoefficient};
use crate::species::Species;

/// Absolute tolerance used for float stoichiometric conservation checks on
/// externally supplied reaction records.
pub const CONSERVATION_TOLERANCE: f64 = 1.0e-8;

/// Sparse stoichiometric matrix `S ∈ R^(N×M)` stored by reaction column.
#[derive(Debug, Clone, PartialEq)]
pub struct StoichiometricMatrix {
    species_count: usize,
    reaction_count: usize,
    columns: Vec<Vec<(usize, f64)>>,
}

impl StoichiometricMatrix {
    /// Construct a matrix from canonical reactions.
    pub fn from_reactions(
        species_count: usize,
        reactions: &[Reaction],
    ) -> Result<Self, Vec<ReactionDiagnostic>> {
        let mut issues = Vec::new();
        let mut columns = Vec::with_capacity(reactions.len());
        for reaction in reactions {
            issues.extend(reaction.diagnostics(species_count));
            let mut column: Vec<(usize, f64)> = reaction
                .terms
                .iter()
                .filter(|term| term.coefficient.is_finite() && term.coefficient != 0.0)
                .map(|term| (term.species_index, term.coefficient))
                .collect();
            column.sort_by_key(|(index, _)| *index);
            columns.push(column);
        }
        if !issues.is_empty() {
            return Err(issues);
        }
        Ok(Self {
            species_count,
            reaction_count: reactions.len(),
            columns,
        })
    }

    /// Matrix dimensions `(species_count, reaction_count)`.
    #[must_use]
    pub fn dimensions(&self) -> (usize, usize) {
        (self.species_count, self.reaction_count)
    }

    /// Number of species rows.
    #[must_use]
    pub fn species_count(&self) -> usize {
        self.species_count
    }

    /// Number of reaction columns.
    #[must_use]
    pub fn reaction_count(&self) -> usize {
        self.reaction_count
    }

    /// Sparse nonzero entries `(species_index, coefficient)` of one reaction
    /// column.
    #[must_use]
    pub fn reaction_column(&self, reaction_index: usize) -> &[(usize, f64)] {
        self.columns.get(reaction_index).map_or(&[], Vec::as_slice)
    }

    /// Matrix entry `S[species_index, reaction_index]`.
    #[must_use]
    pub fn coefficient(&self, species_index: usize, reaction_index: usize) -> f64 {
        self.columns
            .get(reaction_index)
            .and_then(|column| {
                column
                    .iter()
                    .find(|(index, _)| *index == species_index)
                    .map(|(_, coefficient)| *coefficient)
            })
            .unwrap_or(0.0)
    }

    /// Compute species production rates `dn/dt = S r` from reaction rates `r`.
    pub fn net_production_rates(&self, rates: &[f64]) -> Result<Vec<f64>, MatrixError> {
        if rates.len() != self.reaction_count {
            return Err(MatrixError::RateCountMismatch {
                expected: self.reaction_count,
                actual: rates.len(),
            });
        }
        let mut production = vec![0.0_f64; self.species_count];
        for (reaction_index, &rate) in rates.iter().enumerate() {
            if !rate.is_finite() {
                return Err(MatrixError::NonFiniteRate { reaction_index });
            }
            for &(species_index, coefficient) in &self.columns[reaction_index] {
                production[species_index] += coefficient * rate;
                if !production[species_index].is_finite() {
                    return Err(MatrixError::Overflow { species_index });
                }
            }
        }
        Ok(production)
    }
}

/// Error returned by stoichiometric matrix operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatrixError {
    /// Reaction-rate vector length does not match matrix columns.
    RateCountMismatch {
        /// Expected length.
        expected: usize,
        /// Supplied length.
        actual: usize,
    },
    /// A rate was non-finite.
    NonFiniteRate {
        /// Reaction index.
        reaction_index: usize,
    },
    /// Production accumulation overflowed.
    Overflow {
        /// Species index.
        species_index: usize,
    },
}

impl fmt::Display for MatrixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RateCountMismatch { expected, actual } => write!(
                f,
                "reaction-rate vector has length {actual}, expected {expected}"
            ),
            Self::NonFiniteRate { reaction_index } => {
                write!(f, "reaction rate at index {reaction_index} is not finite")
            }
            Self::Overflow { species_index } => write!(
                f,
                "species production overflowed for species index {species_index}"
            ),
        }
    }
}

impl std::error::Error for MatrixError {}

/// Element/component and charge conservation result for one reaction.
#[derive(Debug, Clone, PartialEq)]
pub struct ConservationCheck {
    /// True when every component and charge residual is within tolerance.
    pub balanced: bool,
    /// Signed net component residuals (products minus reactants), keyed by
    /// component name.
    pub component_residuals: BTreeMap<String, f64>,
    /// Signed net charge residual (products minus reactants), in elementary
    /// charge units per stoichiometric unit.
    pub charge_residual: f64,
    /// Tolerance used.
    pub tolerance: f64,
}

/// Check element/component and charge balance for signed reaction terms.
pub fn check_conservation(
    species: &[Species],
    terms: &[SpeciesCoefficient],
    tolerance: f64,
) -> Result<ConservationCheck, ReactionDiagnostic> {
    let mut residuals: BTreeMap<String, f64> = BTreeMap::new();
    let mut charge = 0.0_f64;
    let mut seen = BTreeSet::new();
    for term in terms {
        if term.species_index >= species.len() {
            return Err(ReactionDiagnostic::SpeciesIndexOutOfRange {
                reaction: "<terms>".to_owned(),
                species_index: term.species_index,
                species_count: species.len(),
            });
        }
        if !seen.insert(term.species_index) {
            return Err(ReactionDiagnostic::DuplicateSpeciesTerm {
                reaction: "<terms>".to_owned(),
                species_index: term.species_index,
            });
        }
        if !term.coefficient.is_finite() {
            return Err(ReactionDiagnostic::NonFiniteCoefficient {
                reaction: "<terms>".to_owned(),
                species_index: term.species_index,
            });
        }
        if term.coefficient == 0.0 {
            return Err(ReactionDiagnostic::ZeroCoefficient {
                reaction: "<terms>".to_owned(),
                species_index: term.species_index,
            });
        }
        let record = &species[term.species_index];
        for (component, count) in &record.composition {
            let contribution = term.coefficient * f64::from(*count);
            if !contribution.is_finite() {
                return Err(ReactionDiagnostic::NonFiniteCoefficient {
                    reaction: "<terms>".to_owned(),
                    species_index: term.species_index,
                });
            }
            let entry = residuals.entry(component.clone()).or_insert(0.0);
            *entry += contribution;
            if !entry.is_finite() {
                return Err(ReactionDiagnostic::NonFiniteCoefficient {
                    reaction: "<terms>".to_owned(),
                    species_index: term.species_index,
                });
            }
        }
        let charge_contribution = f64::from(record.charge) * term.coefficient;
        charge += charge_contribution;
        if !charge.is_finite() {
            return Err(ReactionDiagnostic::NonFiniteCoefficient {
                reaction: "<terms>".to_owned(),
                species_index: term.species_index,
            });
        }
    }
    let balanced = charge.abs() <= tolerance
        && residuals
            .values()
            .all(|residual| residual.abs() <= tolerance);
    Ok(ConservationCheck {
        balanced,
        component_residuals: residuals,
        charge_residual: charge,
        tolerance,
    })
}

/// Check element/component and charge balance for one reaction.
pub fn check_reaction_conservation(
    species: &[Species],
    reaction: &Reaction,
    tolerance: f64,
) -> Result<ConservationCheck, ReactionDiagnostic> {
    check_conservation(species, &reaction.terms, tolerance)
}

/// Side of a balancing request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BalanceSide {
    /// Reactant side.
    Reactant,
    /// Product side.
    Product,
}

impl BalanceSide {
    /// Stable name used in diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reactant => "reactant",
            Self::Product => "product",
        }
    }
}

/// One exactly balanced signed integer term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalancedTerm {
    /// Species index.
    pub species_index: usize,
    /// Signed integer coefficient: products positive, reactants negative.
    pub coefficient: i64,
}

/// Exactly balanced reaction returned by [`balance_reaction`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalancedReaction {
    /// Signed integer terms in input species order (reactants then products,
    /// sorted by species index within each side).
    pub terms: Vec<BalancedTerm>,
}

impl BalancedReaction {
    /// Convert to float signed terms for use in [`Reaction`].
    #[must_use]
    pub fn signed_f64_terms(&self) -> Vec<(usize, f64)> {
        self.terms
            .iter()
            .map(|term| (term.species_index, term.coefficient as f64))
            .collect()
    }
}

/// Error returned while exactly balancing a reaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BalanceError {
    /// Reactant side is empty.
    EmptyReactants,
    /// Product side is empty.
    EmptyProducts,
    /// A species id is unknown.
    UnknownSpecies {
        /// Side where it appeared.
        side: BalanceSide,
        /// Supplied species id.
        species: String,
    },
    /// Duplicate species on one side.
    DuplicateSpecies {
        /// Side where it appeared.
        side: BalanceSide,
        /// Species id.
        species: String,
    },
    /// Same species appears on both sides.
    SpeciesOnBothSides {
        /// Species id.
        species: String,
    },
    /// No nonzero nullspace vector exists (reaction cannot balance).
    NoBalanceExists,
    /// Nullspace has more than one free dimension.
    AmbiguousBalance {
        /// Number of free dimensions.
        free_dimensions: usize,
    },
    /// The unique nullspace vector has mixed or zero signs, so the requested
    /// reactant/product assignment is infeasible.
    InfeasibleSign {
        /// Species id that has the wrong sign or is zero.
        species: String,
    },
    /// Exact arithmetic overflowed.
    Overflow,
    /// Result coefficients do not fit in `i64`.
    CoefficientTooLarge,
}

impl fmt::Display for BalanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyReactants => f.write_str("reactant side must not be empty"),
            Self::EmptyProducts => f.write_str("product side must not be empty"),
            Self::UnknownSpecies { side, species } => {
                write!(f, "unknown {} species `{species}`", side.as_str())
            }
            Self::DuplicateSpecies { side, species } => {
                write!(f, "duplicate {} species `{species}`", side.as_str())
            }
            Self::SpeciesOnBothSides { species } => {
                write!(f, "species `{species}` appears on both sides")
            }
            Self::NoBalanceExists => {
                f.write_str("no nonzero stoichiometric balance exists for the requested sides")
            }
            Self::AmbiguousBalance { free_dimensions } => write!(
                f,
                "balancing is underdetermined ({free_dimensions} free degrees of freedom); supply explicit coefficients"
            ),
            Self::InfeasibleSign { species } => write!(
                f,
                "unique balance gives a zero or wrong-side coefficient for species `{species}`"
            ),
            Self::Overflow => f.write_str("exact balancing arithmetic overflowed"),
            Self::CoefficientTooLarge => {
                f.write_str("balanced coefficients do not fit in signed 64-bit integers")
            }
        }
    }
}

impl std::error::Error for BalanceError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fraction {
    num: i128,
    den: i128,
}

impl Fraction {
    fn new(num: i128, den: i128) -> Result<Self, BalanceError> {
        if den == 0 {
            return Err(BalanceError::Overflow);
        }
        let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
        let divisor = gcd_i128(num.abs(), den);
        Ok(Self {
            num: num / divisor,
            den: den / divisor,
        })
    }

    fn zero() -> Self {
        Self { num: 0, den: 1 }
    }

    fn one() -> Self {
        Self { num: 1, den: 1 }
    }

    fn is_zero(self) -> bool {
        self.num == 0
    }

    fn is_positive(self) -> bool {
        self.num > 0
    }

    fn is_negative(self) -> bool {
        self.num < 0
    }

    fn add(self, other: Self) -> Result<Self, BalanceError> {
        let left = self
            .num
            .checked_mul(other.den)
            .ok_or(BalanceError::Overflow)?;
        let right = other
            .num
            .checked_mul(self.den)
            .ok_or(BalanceError::Overflow)?;
        let num = left.checked_add(right).ok_or(BalanceError::Overflow)?;
        let den = self
            .den
            .checked_mul(other.den)
            .ok_or(BalanceError::Overflow)?;
        Self::new(num, den)
    }

    fn sub(self, other: Self) -> Result<Self, BalanceError> {
        self.add(Self {
            num: other.num.checked_neg().ok_or(BalanceError::Overflow)?,
            den: other.den,
        })
    }

    fn mul(self, other: Self) -> Result<Self, BalanceError> {
        let num = self
            .num
            .checked_mul(other.num)
            .ok_or(BalanceError::Overflow)?;
        let den = self
            .den
            .checked_mul(other.den)
            .ok_or(BalanceError::Overflow)?;
        Self::new(num, den)
    }

    fn div(self, other: Self) -> Result<Self, BalanceError> {
        if other.num == 0 {
            return Err(BalanceError::Overflow);
        }
        let num = self
            .num
            .checked_mul(other.den)
            .ok_or(BalanceError::Overflow)?;
        let den = self
            .den
            .checked_mul(other.num)
            .ok_or(BalanceError::Overflow)?;
        Self::new(num, den)
    }

    fn neg(self) -> Result<Self, BalanceError> {
        Ok(Self {
            num: self.num.checked_neg().ok_or(BalanceError::Overflow)?,
            den: self.den,
        })
    }
}

fn gcd_i128(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a.abs().max(1)
}

fn lcm_i128(a: i128, b: i128) -> Result<i128, BalanceError> {
    let gcd = gcd_i128(a, b);
    (a / gcd).checked_mul(b).ok_or(BalanceError::Overflow)
}

fn rref_null_vector(
    rows: &mut [Vec<Fraction>],
    columns: usize,
) -> Result<Option<Vec<Fraction>>, BalanceError> {
    let row_count = rows.len();
    let mut pivot_columns = Vec::new();
    let mut pivot_row = 0usize;
    for column in 0..columns {
        if pivot_row >= row_count {
            break;
        }
        let Some(candidate) = (pivot_row..row_count).find(|&row| !rows[row][column].is_zero())
        else {
            continue;
        };
        rows.swap(pivot_row, candidate);
        let pivot = rows[pivot_row][column];
        for value in &mut rows[pivot_row][..columns] {
            *value = value.div(pivot)?;
        }
        let pivot_values = rows[pivot_row][..columns].to_vec();
        for (row_index, row_values) in rows.iter_mut().enumerate() {
            if row_index == pivot_row || row_values[column].is_zero() {
                continue;
            }
            let factor = row_values[column];
            let current = row_values[..columns].to_vec();
            for (target, (left, right)) in row_values[..columns]
                .iter_mut()
                .zip(current.iter().zip(pivot_values.iter()))
            {
                *target = left.sub(factor.mul(*right)?)?;
            }
        }
        pivot_columns.push(column);
        pivot_row += 1;
    }
    let rank = pivot_columns.len();
    let free_columns: Vec<usize> = (0..columns)
        .filter(|column| !pivot_columns.contains(column))
        .collect();
    if rank == columns {
        return Ok(None);
    }
    if free_columns.len() != 1 {
        return Err(BalanceError::AmbiguousBalance {
            free_dimensions: free_columns.len(),
        });
    }
    let free_column = free_columns[0];
    let mut vector = vec![Fraction::zero(); columns];
    vector[free_column] = Fraction::one();
    for (row, &pivot_column) in pivot_columns.iter().enumerate() {
        vector[pivot_column] = rows[row][free_column].neg()?;
    }
    Ok(Some(vector))
}

fn balance_indices(
    species: &[Species],
    reactant_indices: &[usize],
    product_indices: &[usize],
) -> Result<BalancedReaction, BalanceError> {
    if reactant_indices.is_empty() {
        return Err(BalanceError::EmptyReactants);
    }
    if product_indices.is_empty() {
        return Err(BalanceError::EmptyProducts);
    }
    let mut seen_reactants = BTreeSet::new();
    for &index in reactant_indices {
        if index >= species.len() {
            return Err(BalanceError::UnknownSpecies {
                side: BalanceSide::Reactant,
                species: index.to_string(),
            });
        }
        if !seen_reactants.insert(index) {
            return Err(BalanceError::DuplicateSpecies {
                side: BalanceSide::Reactant,
                species: species[index].id.clone(),
            });
        }
    }
    let mut seen_products = BTreeSet::new();
    for &index in product_indices {
        if index >= species.len() {
            return Err(BalanceError::UnknownSpecies {
                side: BalanceSide::Product,
                species: index.to_string(),
            });
        }
        if !seen_products.insert(index) {
            return Err(BalanceError::DuplicateSpecies {
                side: BalanceSide::Product,
                species: species[index].id.clone(),
            });
        }
        if seen_reactants.contains(&index) {
            return Err(BalanceError::SpeciesOnBothSides {
                species: species[index].id.clone(),
            });
        }
    }

    let mut indices: Vec<(usize, bool)> = reactant_indices
        .iter()
        .map(|&index| (index, false))
        .chain(product_indices.iter().map(|&index| (index, true)))
        .collect();
    indices.sort_by_key(|(index, _)| *index);
    // Preserve stable species order within each side but use the global
    // sorted list as matrix columns so diagnostics are deterministic.
    let columns = indices.len();
    let components: BTreeSet<String> = indices
        .iter()
        .flat_map(|(index, _)| species[*index].composition.keys().cloned())
        .collect();
    let mut rows: Vec<Vec<Fraction>> = Vec::with_capacity(components.len() + 1);
    for component in &components {
        let mut row = Vec::with_capacity(columns);
        for (index, is_product) in &indices {
            let count = i128::from(
                species[*index]
                    .composition
                    .get(component)
                    .copied()
                    .unwrap_or(0),
            );
            let value = if *is_product { -count } else { count };
            row.push(Fraction::new(value, 1)?);
        }
        rows.push(row);
    }
    {
        let mut row = Vec::with_capacity(columns);
        for (index, is_product) in &indices {
            let charge = i128::from(species[*index].charge);
            let value = if *is_product { -charge } else { charge };
            row.push(Fraction::new(value, 1)?);
        }
        rows.push(row);
    }
    let Some(vector) = rref_null_vector(&mut rows, columns)? else {
        return Err(BalanceError::NoBalanceExists);
    };
    let any_positive = vector.iter().any(|value| value.is_positive());
    let any_negative = vector.iter().any(|value| value.is_negative());
    if any_positive && any_negative {
        // Mixed signs mean the requested side assignment cannot satisfy the
        // conservation equations with all-positive side coefficients.
        let position = oriented_offending_position(&vector);
        return Err(BalanceError::InfeasibleSign {
            species: species[indices[position].0].id.clone(),
        });
    }
    if !any_positive && !any_negative {
        return Err(BalanceError::NoBalanceExists);
    }
    let oriented: Vec<Fraction> = if any_negative {
        vector
            .iter()
            .map(|value| value.neg())
            .collect::<Result<_, _>>()?
    } else {
        vector
    };
    for (position, value) in oriented.iter().enumerate() {
        if !value.is_positive() {
            return Err(BalanceError::InfeasibleSign {
                species: species[indices[position].0].id.clone(),
            });
        }
    }
    let mut common_denominator = 1_i128;
    // (oriented is all-positive by construction below)
    for value in &oriented {
        common_denominator = lcm_i128(common_denominator, value.den)?;
    }
    let mut integers = Vec::with_capacity(columns);
    for value in &oriented {
        let scaled = value
            .num
            .checked_mul(common_denominator / value.den)
            .ok_or(BalanceError::Overflow)?;
        if scaled <= 0 || scaled > i128::from(i64::MAX) {
            return Err(BalanceError::CoefficientTooLarge);
        }
        integers.push(scaled);
    }
    let mut divisor = 0_i128;
    for value in &integers {
        divisor = gcd_i128(divisor, *value);
    }
    let mut terms = Vec::with_capacity(columns);
    for ((index, is_product), value) in indices.iter().zip(integers.iter()) {
        let coefficient = value / divisor;
        let signed = if *is_product {
            i64::try_from(coefficient).map_err(|_| BalanceError::CoefficientTooLarge)?
        } else {
            -i64::try_from(coefficient).map_err(|_| BalanceError::CoefficientTooLarge)?
        };
        terms.push(BalancedTerm {
            species_index: *index,
            coefficient: signed,
        });
    }
    // Validate exact arithmetic result against integer composition rows.
    for component in &components {
        let mut total = 0_i128;
        for term in &terms {
            let count = i128::from(
                species[term.species_index]
                    .composition
                    .get(component)
                    .copied()
                    .unwrap_or(0),
            );
            total += i128::from(term.coefficient) * count;
        }
        if total != 0 {
            return Err(BalanceError::Overflow);
        }
    }
    let charge_total: i128 = terms
        .iter()
        .map(|term| i128::from(term.coefficient) * i128::from(species[term.species_index].charge))
        .sum();
    if charge_total != 0 {
        return Err(BalanceError::Overflow);
    }
    terms.sort_by_key(|term| term.species_index);
    Ok(BalancedReaction { terms })
}

fn oriented_offending_position(vector: &[Fraction]) -> usize {
    let positive = vector.iter().filter(|value| value.is_positive()).count();
    let negative = vector.iter().filter(|value| value.is_negative()).count();
    if negative >= positive {
        vector
            .iter()
            .position(|value| value.is_positive())
            .unwrap_or(0)
    } else {
        vector
            .iter()
            .position(|value| value.is_negative())
            .unwrap_or(0)
    }
}

/// Exactly balance a reaction given reactant and product species ids.
pub fn balance_reaction(
    species: &[Species],
    reactant_ids: &[String],
    product_ids: &[String],
) -> Result<BalancedReaction, BalanceError> {
    let lookup = |id: &str| species.iter().position(|item| item.id == id);
    let mut reactants = Vec::with_capacity(reactant_ids.len());
    for id in reactant_ids {
        let index = lookup(id).ok_or_else(|| BalanceError::UnknownSpecies {
            side: BalanceSide::Reactant,
            species: id.clone(),
        })?;
        reactants.push(index);
    }
    let mut products = Vec::with_capacity(product_ids.len());
    for id in product_ids {
        let index = lookup(id).ok_or_else(|| BalanceError::UnknownSpecies {
            side: BalanceSide::Product,
            species: id.clone(),
        })?;
        products.push(index);
    }
    balance_indices(species, &reactants, &products)
}

/// Exactly balance a reaction using species indices.
pub fn balance_reaction_indices(
    species: &[Species],
    reactant_indices: &[usize],
    product_indices: &[usize],
) -> Result<BalancedReaction, BalanceError> {
    balance_indices(species, reactant_indices, product_indices)
}
