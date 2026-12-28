//! Radioactive decay chains and Bateman-equation solver.
//!
//! The solver propagates atom inventories through a branching decay network
//! using the matrix exponential of the decay generator. The exponential is
//! evaluated with uniformization (Poisson series) plus scaling and squaring in
//! quad-double precision (four non-overlapping f64 components) so that widely
//! separated decay constants retain the slow parent's decay accurately.
//! Rate ratios below the documented quad-double stiffness limit return an
//! explicit error instead of an inaccurate result. Unmodelled branches are
//! routed through an explicit absorbing sink compartment and every solve is
//! checked for atom conservation before returning.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;

/// Minimum supported ratio of the smallest non-zero decay constant to the
/// largest in the reachable network. Ratios below this are rejected rather
/// than evaluated with insufficient precision.
pub const MIN_DECAY_RATE_RATIO: f64 = 1.0e-48;

/// Relative tolerance for the post-solve atom-conservation check.
pub const CONSERVATION_RELATIVE_TOLERANCE: f64 = 1.0e-10;

/// Identity of a ground-state nuclide.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NuclideId {
    /// Proton number Z.
    pub protons: u16,
    /// Neutron number N.
    pub neutrons: u16,
}

impl NuclideId {
    /// Construct a nuclide identifier from proton and neutron numbers.
    #[must_use]
    pub const fn new(protons: u16, neutrons: u16) -> Self {
        Self { protons, neutrons }
    }

    /// Mass number A = Z + N (using a wider integer for safety).
    #[must_use]
    pub const fn mass_number(self) -> u32 {
        self.protons as u32 + self.neutrons as u32
    }
}

impl fmt::Display for NuclideId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Z={} N={} A={}",
            self.protons,
            self.neutrons,
            self.mass_number()
        )
    }
}

/// One decay branch from a parent nuclide.
#[derive(Debug, Clone, PartialEq)]
pub struct DecayBranch {
    /// Daughter nuclide, or `None` when the branch is not modelled in the
    /// tracked network (for example spontaneous fission or an unsupported
    /// mode). Unmodelled branches are treated as sinks.
    pub daughter: Option<NuclideId>,
    /// Branching fraction of all decays (0..=1).
    pub fraction: f64,
    /// Source decay-mode string (for example `B-`, `A`, `EC+B+`).
    pub mode: String,
}

/// One nuclide in a decay network.
#[derive(Debug, Clone, PartialEq)]
pub struct Nuclide {
    /// Nuclide identity.
    pub id: NuclideId,
    /// Display name (for example `Co-60`).
    pub name: String,
    /// Half-life in seconds; `None` for stable nuclides or missing data.
    pub half_life_seconds: Option<f64>,
    /// True when the source marks the nuclide stable.
    pub stable: bool,
    /// Decay branches with fractions in `(0, 1]` summing to at most one.
    pub branches: Vec<DecayBranch>,
}

/// Result of propagating an initial inventory for a time.
#[derive(Debug, Clone, PartialEq)]
pub struct DecayState {
    /// Time elapsed in seconds.
    pub time_seconds: f64,
    /// Total initial atoms.
    pub initial_atoms: f64,
    /// Tracked atom amounts by nuclide after decay.
    pub atoms: BTreeMap<NuclideId, f64>,
    /// Atoms routed to explicit unmodelled sinks (spontaneous fission,
    /// unsupported modes, or missing branch fractions).
    pub unmodelled_sink_atoms: f64,
}

impl DecayState {
    /// Total tracked atoms remaining.
    #[must_use]
    pub fn total_atoms(&self) -> f64 {
        self.atoms.values().sum()
    }

    /// Atoms removed from the tracked network through unmodelled sinks.
    #[must_use]
    pub fn sink_atoms(&self) -> f64 {
        self.unmodelled_sink_atoms
    }
}

/// Error returned while constructing or solving a decay network.
#[derive(Debug, Clone, PartialEq)]
pub enum DecayError {
    /// Duplicate nuclide id.
    DuplicateNuclide(NuclideId),
    /// Missing or invalid nuclide id.
    MissingNuclide(NuclideId),
    /// Half-life must be positive and finite for an unstable nuclide, or
    /// absent for a stable nuclide.
    InvalidHalfLife(NuclideId),
    /// Branch fraction must be finite and in (0, 1].
    InvalidBranchFraction {
        /// Parent nuclide.
        nuclide: NuclideId,
        /// Branch mode.
        mode: String,
        /// Bad fraction value.
        fraction: f64,
    },
    /// Branch fractions sum to more than one.
    BranchSumExceedsOne {
        /// Parent nuclide.
        nuclide: NuclideId,
        /// Sum of branch fractions.
        sum: f64,
    },
    /// Branch refers to a daughter not present in the network.
    MissingDaughter {
        /// Parent nuclide.
        parent: NuclideId,
        /// Missing daughter.
        daughter: NuclideId,
    },
    /// Branch refers back to the same ground state.
    SelfBranch(NuclideId),
    /// A reachable unstable nuclide has no half-life in the network.
    MissingHalfLife(NuclideId),
    /// Invalid initial atom amount.
    InvalidAmount {
        /// Nuclide id.
        nuclide: NuclideId,
        /// Bad amount.
        value: f64,
    },
    /// Invalid elapsed time.
    InvalidTime(f64),
    /// Decay-rate ratio is below the supported quad-double precision limit.
    StiffnessLimit {
        /// Smallest/largest non-zero rate ratio requested.
        rate_ratio: f64,
        /// Minimum supported ratio.
        minimum_ratio: f64,
    },
    /// Post-solve atom conservation check failed.
    Conservation {
        /// Initial total atoms in the tracked network.
        initial_atoms: f64,
        /// Final sum of tracked nuclide atoms.
        tracked_atoms: f64,
        /// Explicit unmodelled-sink atoms.
        sink_atoms: f64,
        /// `tracked + sink - initial`.
        residual: f64,
    },
    /// Numerical operation overflowed or could not be represented.
    Numerical(String),
}

impl fmt::Display for DecayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateNuclide(id) => write!(f, "duplicate nuclide {id}"),
            Self::MissingNuclide(id) => write!(f, "missing nuclide {id}"),
            Self::InvalidHalfLife(id) => write!(f, "invalid half-life for nuclide {id}"),
            Self::InvalidBranchFraction {
                nuclide,
                mode,
                fraction,
            } => write!(
                f,
                "invalid branch fraction {fraction} for nuclide {nuclide} mode `{mode}`"
            ),
            Self::BranchSumExceedsOne { nuclide, sum } => {
                write!(f, "branch fractions for nuclide {nuclide} sum to {sum} > 1")
            }
            Self::MissingDaughter { parent, daughter } => {
                write!(
                    f,
                    "branch from {parent} refers to missing daughter {daughter}"
                )
            }
            Self::SelfBranch(id) => write!(f, "decay branch returns to same nuclide {id}"),
            Self::MissingHalfLife(id) => write!(f, "missing half-life for unstable nuclide {id}"),
            Self::InvalidAmount { nuclide, value } => {
                write!(f, "invalid initial amount {value} for nuclide {nuclide}")
            }
            Self::InvalidTime(value) => write!(f, "invalid decay time {value} s"),
            Self::StiffnessLimit {
                rate_ratio,
                minimum_ratio,
            } => write!(
                f,
                "decay rate ratio {rate_ratio:.3e} is below the supported quad-double limit {minimum_ratio:.3e}; refusing to return an inaccurate result"
            ),
            Self::Conservation {
                initial_atoms,
                tracked_atoms,
                sink_atoms,
                residual,
            } => write!(
                f,
                "decay atom conservation check failed: initial {initial_atoms:.12e}, tracked {tracked_atoms:.12e}, sink {sink_atoms:.12e}, residual {residual:.3e}"
            ),
            Self::Numerical(message) => write!(f, "decay numerical error: {message}"),
        }
    }
}

impl std::error::Error for DecayError {}

fn finalize_state(
    initial_atoms: f64,
    time_seconds: f64,
    atoms: BTreeMap<NuclideId, f64>,
    sink_atoms: f64,
) -> Result<DecayState, DecayError> {
    if !sink_atoms.is_finite() || sink_atoms < 0.0 {
        return Err(DecayError::Conservation {
            initial_atoms,
            tracked_atoms: f64::NAN,
            sink_atoms,
            residual: f64::NAN,
        });
    }
    let mut tracked_atoms = 0.0_f64;
    for value in atoms.values() {
        if !value.is_finite() || *value < 0.0 {
            return Err(DecayError::Numerical(format!(
                "invalid final atom amount {value}"
            )));
        }
        tracked_atoms += *value;
        if !tracked_atoms.is_finite() {
            return Err(DecayError::Numerical(
                "total final atom amount overflow".to_owned(),
            ));
        }
    }
    let total = tracked_atoms + sink_atoms;
    let residual = total - initial_atoms;
    let tolerance = if initial_atoms == 0.0 {
        0.0
    } else {
        initial_atoms.abs() * CONSERVATION_RELATIVE_TOLERANCE
    };
    if !total.is_finite() || residual.abs() > tolerance {
        return Err(DecayError::Conservation {
            initial_atoms,
            tracked_atoms,
            sink_atoms,
            residual,
        });
    }
    Ok(DecayState {
        time_seconds,
        initial_atoms,
        atoms,
        unmodelled_sink_atoms: sink_atoms,
    })
}

/// A validated collection of nuclides and their decay branches.
#[derive(Debug, Clone, PartialEq)]
pub struct DecayNetwork {
    nuclides: Vec<Nuclide>,
    index: BTreeMap<NuclideId, usize>,
}

impl DecayNetwork {
    /// Construct and validate a decay network.
    pub fn new(nuclides: Vec<Nuclide>) -> Result<Self, DecayError> {
        let mut index = BTreeMap::new();
        for (position, nuclide) in nuclides.iter().enumerate() {
            if index.insert(nuclide.id, position).is_some() {
                return Err(DecayError::DuplicateNuclide(nuclide.id));
            }
        }
        for nuclide in &nuclides {
            match nuclide.half_life_seconds {
                Some(value) if !value.is_finite() || value <= 0.0 => {
                    return Err(DecayError::InvalidHalfLife(nuclide.id));
                }
                Some(_) if nuclide.stable => {
                    return Err(DecayError::InvalidHalfLife(nuclide.id));
                }
                _ => {}
            }
            let mut sum = 0.0;
            for branch in &nuclide.branches {
                if !branch.fraction.is_finite() || branch.fraction <= 0.0 || branch.fraction > 1.0 {
                    return Err(DecayError::InvalidBranchFraction {
                        nuclide: nuclide.id,
                        mode: branch.mode.clone(),
                        fraction: branch.fraction,
                    });
                }
                if let Some(daughter) = branch.daughter {
                    if daughter == nuclide.id {
                        return Err(DecayError::SelfBranch(nuclide.id));
                    }
                    if !index.contains_key(&daughter) {
                        return Err(DecayError::MissingDaughter {
                            parent: nuclide.id,
                            daughter,
                        });
                    }
                }
                sum += branch.fraction;
            }
            if sum > 1.0 + 1.0e-9 {
                return Err(DecayError::BranchSumExceedsOne {
                    nuclide: nuclide.id,
                    sum,
                });
            }
        }
        Ok(Self { nuclides, index })
    }

    /// Look up a nuclide by id.
    #[must_use]
    pub fn nuclide(&self, id: NuclideId) -> Option<&Nuclide> {
        self.index
            .get(&id)
            .map(|&position| &self.nuclides[position])
    }

    /// Look up a nuclide by display name.
    #[must_use]
    pub fn nuclide_by_name(&self, name: &str) -> Option<&Nuclide> {
        self.nuclides.iter().find(|nuclide| nuclide.name == name)
    }

    /// Decay constant in s^-1 (zero for stable nuclides).
    pub fn decay_constant(&self, id: NuclideId) -> Result<f64, DecayError> {
        let nuclide = self.nuclide(id).ok_or(DecayError::MissingNuclide(id))?;
        if nuclide.stable {
            return Ok(0.0);
        }
        nuclide
            .half_life_seconds
            .map(|half_life| std::f64::consts::LN_2 / half_life)
            .ok_or(DecayError::MissingHalfLife(id))
    }

    /// Propagate an initial inventory for `time_seconds`.
    ///
    /// Initial entries with duplicate ids are summed. Only the sub-network
    /// reachable from the initial nuclides is propagated.
    pub fn solve(
        &self,
        initial: &[(NuclideId, f64)],
        time_seconds: f64,
    ) -> Result<DecayState, DecayError> {
        if !time_seconds.is_finite() || time_seconds < 0.0 {
            return Err(DecayError::InvalidTime(time_seconds));
        }
        let mut global_amounts = BTreeMap::new();
        let mut initial_atoms = 0.0;
        for &(id, atoms) in initial {
            if !atoms.is_finite() || atoms < 0.0 {
                return Err(DecayError::InvalidAmount {
                    nuclide: id,
                    value: atoms,
                });
            }
            if !self.index.contains_key(&id) {
                return Err(DecayError::MissingNuclide(id));
            }
            let entry = global_amounts.entry(id).or_insert(0.0);
            *entry += atoms;
            if !entry.is_finite() {
                return Err(DecayError::Numerical(
                    "initial atom amount overflow".to_owned(),
                ));
            }
            initial_atoms += atoms;
        }
        if !initial_atoms.is_finite() {
            return Err(DecayError::Numerical(
                "total initial atom amount overflow".to_owned(),
            ));
        }
        if time_seconds == 0.0 || global_amounts.is_empty() {
            let atoms = global_amounts
                .into_iter()
                .filter(|(_, value)| *value > 0.0)
                .collect();
            return finalize_state(initial_atoms, time_seconds, atoms, 0.0);
        }

        // Reachable sub-network from initial nuclides.
        let mut reachable = BTreeSet::new();
        let mut queue = VecDeque::new();
        for &id in global_amounts.keys() {
            let position = *self.index.get(&id).ok_or(DecayError::MissingNuclide(id))?;
            if reachable.insert(position) {
                queue.push_back(position);
            }
        }
        while let Some(position) = queue.pop_front() {
            let nuclide = &self.nuclides[position];
            if !nuclide.stable {
                let _ = self.decay_constant(nuclide.id)?;
            }
            for branch in &nuclide.branches {
                if let Some(daughter) = branch.daughter {
                    let daughter_position =
                        *self
                            .index
                            .get(&daughter)
                            .ok_or(DecayError::MissingDaughter {
                                parent: nuclide.id,
                                daughter,
                            })?;
                    if reachable.insert(daughter_position) {
                        queue.push_back(daughter_position);
                    }
                }
            }
        }
        let global_positions: Vec<usize> = reachable.into_iter().collect();
        let n = global_positions.len();
        let mut local_of_global = vec![None; self.nuclides.len()];
        for (local, &global) in global_positions.iter().enumerate() {
            local_of_global[global] = Some(local);
        }
        let mut lambdas = Vec::with_capacity(n);
        for &global in &global_positions {
            let nuclide = &self.nuclides[global];
            lambdas.push(if nuclide.stable {
                0.0
            } else {
                std::f64::consts::LN_2
                    / nuclide
                        .half_life_seconds
                        .ok_or(DecayError::MissingHalfLife(nuclide.id))?
            });
        }
        let lambda_max = lambdas.iter().copied().fold(0.0_f64, f64::max);
        let initial_local: Vec<f64> = global_positions
            .iter()
            .map(|&global| {
                let id = self.nuclides[global].id;
                global_amounts.get(&id).copied().unwrap_or(0.0)
            })
            .collect();
        if lambda_max == 0.0 {
            let atoms = global_positions
                .iter()
                .zip(initial_local)
                .filter(|(_, value)| *value > 0.0)
                .map(|(&global, value)| (self.nuclides[global].id, value))
                .collect();
            return finalize_state(initial_atoms, time_seconds, atoms, 0.0);
        }
        let min_nonzero_lambda = lambdas
            .iter()
            .copied()
            .filter(|value| *value > 0.0)
            .fold(f64::INFINITY, f64::min);
        let rate_ratio = min_nonzero_lambda / lambda_max;
        if !rate_ratio.is_finite() || rate_ratio < MIN_DECAY_RATE_RATIO {
            return Err(DecayError::StiffnessLimit {
                rate_ratio,
                minimum_ratio: MIN_DECAY_RATE_RATIO,
            });
        }
        let x = lambda_max * time_seconds;
        if !x.is_finite() {
            return Err(DecayError::Numerical(
                "lambda_max * time overflow".to_owned(),
            ));
        }
        let target = 0.5_f64;
        let steps = if x <= target {
            0u32
        } else {
            let ratio = x / target;
            let value = ratio.log2().ceil();
            if !value.is_finite() || value < 0.0 || value > 1000.0 {
                return Err(DecayError::Numerical(
                    "scaling step count out of range".to_owned(),
                ));
            }
            value as u32
        };
        let scale = 2_f64.powi(i32::try_from(steps).map_err(|_| {
            DecayError::Numerical("scaling step count does not fit i32".to_owned())
        })?);
        let tau = time_seconds / scale;
        let mu = lambda_max * tau;
        if !mu.is_finite() || mu <= 0.0 {
            return Err(DecayError::Numerical(
                "invalid uniformization interval".to_owned(),
            ));
        }

        // Build the column-stochastic transition matrix P for one uniformization
        // step: I + Q*tau/mu. An extra absorbing compartment collects every
        // unmodelled branch and any missing branch fraction, so columns sum to
        // exactly one (up to quad-double rounding) and conservation can be
        // checked explicitly.
        let matrix_n = n + 1;
        let sink_index = n;
        let mut p = vec![QD::ZERO; matrix_n * matrix_n];
        for (local_j, &global_j) in global_positions.iter().enumerate() {
            let nuclide = &self.nuclides[global_j];
            let ratio_f64 = lambdas[local_j] / lambda_max;
            let ratio = QD::from_f64(ratio_f64);
            let branch_sum: f64 = nuclide.branches.iter().map(|branch| branch.fraction).sum();
            let normalization = if branch_sum > 1.0 {
                1.0 / branch_sum
            } else {
                1.0
            };
            let mut sink_fraction = 0.0_f64;
            for branch in &nuclide.branches {
                let fraction = branch.fraction * normalization;
                if let Some(daughter) = branch.daughter {
                    let global_d =
                        *self
                            .index
                            .get(&daughter)
                            .ok_or(DecayError::MissingDaughter {
                                parent: nuclide.id,
                                daughter,
                            })?;
                    let local_d = local_of_global[global_d].ok_or_else(|| {
                        DecayError::Numerical("reachable daughter missing locally".to_owned())
                    })?;
                    let probability = ratio.mul(QD::from_f64(fraction));
                    let position = local_d * matrix_n + local_j;
                    p[position] = p[position].add(probability);
                } else {
                    sink_fraction += fraction;
                }
            }
            if branch_sum < 1.0 {
                sink_fraction += 1.0 - branch_sum;
            }
            if sink_fraction > 0.0 {
                let position = sink_index * matrix_n + local_j;
                p[position] = p[position].add(ratio.mul(QD::from_f64(sink_fraction)));
            }
            let diagonal = QD::ONE.sub(ratio);
            let position = local_j * matrix_n + local_j;
            p[position] = p[position].add(diagonal);
        }
        // Absorbing sink state: once an atom enters, it remains there.
        p[sink_index * matrix_n + sink_index] = QD::ONE;

        // exp(Q*tau) = exp(-mu) * sum_k mu^k/k! * P^k.
        // The f64 Poisson weights are normalized in quad-double so their sum is
        // exactly one before the matrix exponential is formed.
        let mut weights = Vec::new();
        let mut weight_f64 = (-mu).exp();
        let mut k = 0u32;
        loop {
            weights.push(weight_f64);
            if k > 20 && weight_f64 < 1.0e-34 {
                break;
            }
            if k >= 200 {
                break;
            }
            k += 1;
            weight_f64 *= mu / f64::from(k);
            if weight_f64 == 0.0 {
                break;
            }
        }
        let mut weight_qd: Vec<QD> = weights.into_iter().map(QD::from_f64).collect();
        let weight_sum = weight_qd
            .iter()
            .copied()
            .fold(QD::ZERO, |accumulator, weight| accumulator.add(weight));
        let residual = QD::ONE.sub(weight_sum);
        if let Some(first) = weight_qd.first_mut() {
            *first = first.add(residual);
        }
        let mut transition = vec![QD::ZERO; matrix_n * matrix_n];
        let mut power = identity_qd(matrix_n);
        for weight in weight_qd {
            if !weight.is_zero() {
                for (slot, value) in transition.iter_mut().zip(power.iter()) {
                    if !value.is_zero() {
                        *slot = slot.add(value.mul(weight));
                    }
                }
            }
            power = mat_mul(&power, &p, matrix_n);
        }
        for _ in 0..steps {
            transition = mat_mul(&transition, &transition, matrix_n);
        }

        let mut initial_extended = initial_local.clone();
        initial_extended.push(0.0);
        let mut atoms = BTreeMap::new();
        for (row, &global) in global_positions.iter().enumerate() {
            let mut value = QD::ZERO;
            for (column, &initial_value) in initial_extended.iter().enumerate() {
                if initial_value != 0.0 {
                    value = value
                        .add(transition[row * matrix_n + column].mul(QD::from_f64(initial_value)));
                }
            }
            let amount = value.to_f64();
            if !amount.is_finite() || amount < 0.0 {
                return Err(DecayError::Numerical(format!(
                    "non-finite or negative result {amount} for {}",
                    self.nuclides[global].name
                )));
            }
            if amount > 0.0 {
                atoms.insert(self.nuclides[global].id, amount);
            }
        }
        let mut sink_value = QD::ZERO;
        for (column, &initial_value) in initial_extended.iter().enumerate() {
            if initial_value != 0.0 {
                sink_value = sink_value.add(
                    transition[sink_index * matrix_n + column].mul(QD::from_f64(initial_value)),
                );
            }
        }
        let sink_atoms = sink_value.to_f64();
        if !sink_atoms.is_finite() || sink_atoms < 0.0 {
            return Err(DecayError::Numerical(format!(
                "non-finite or negative sink result {sink_atoms}"
            )));
        }
        finalize_state(initial_atoms, time_seconds, atoms, sink_atoms)
    }
}

// Quad-double arithmetic (four non-overlapping f64 components) for accurate
// matrix exponential when decay constants span many orders of magnitude. A
// slow parent's per-step decay probability can be far below plain f64 or
// double-double epsilon; the four-component expansion retains differences
// down to roughly 1e-64 relative, with the supported stiffness bound enforced
// by the solver.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let b_virtual = sum - a;
    let error = (a - (sum - b_virtual)) + (b - b_virtual);
    (sum, error)
}

fn two_prod(a: f64, b: f64) -> (f64, f64) {
    let product = a * b;
    let error = a.mul_add(b, -product);
    (product, error)
}

/// Build a normalized quad-double from a list of finite f64 terms by exact
/// grow-expansion accumulation and compression of the largest four components.
fn qd_from_terms(terms: &mut [f64]) -> QD {
    terms.sort_by(|left, right| left.abs().total_cmp(&right.abs()));
    let mut expansion = [0.0_f64; 32];
    let mut length = 0usize;
    for &term in terms.iter() {
        if term == 0.0 {
            continue;
        }
        let mut carry = term;
        for slot in expansion.iter_mut().take(length) {
            let (sum, error) = two_sum(carry, *slot);
            *slot = error;
            carry = sum;
        }
        expansion[length] = carry;
        length += 1;
    }
    if length == 0 {
        return QD::ZERO;
    }
    // Remove zero components and compress the expansion in place.
    let mut compact = 0usize;
    for index in 0..length {
        if expansion[index] != 0.0 {
            expansion[compact] = expansion[index];
            compact += 1;
        }
    }
    if compact == 0 {
        return QD::ZERO;
    }
    let mut bottom = compact - 1;
    let mut q = expansion[compact - 1];
    for index in (0..compact - 1).rev() {
        let (sum, error) = two_sum(q, expansion[index]);
        if error != 0.0 {
            expansion[bottom] = sum;
            bottom -= 1;
            q = error;
        } else {
            q = sum;
        }
    }
    expansion[bottom] = q;
    let available = compact - bottom;
    let take = available.min(4);
    let start = compact - take;
    let mut components = [0.0_f64; 4];
    for index in 0..take {
        components[4 - take + index] = expansion[start + index];
    }
    QD { c: components }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct QD {
    /// Four components in ascending significance order (`c[3]` is largest).
    c: [f64; 4],
}

impl QD {
    const ZERO: Self = Self { c: [0.0; 4] };
    const ONE: Self = Self {
        c: [0.0, 0.0, 0.0, 1.0],
    };

    fn from_f64(value: f64) -> Self {
        Self {
            c: [0.0, 0.0, 0.0, value],
        }
    }

    fn is_zero(self) -> bool {
        self.c.iter().all(|value| *value == 0.0)
    }

    fn to_f64(self) -> f64 {
        self.c[3] + (self.c[2] + (self.c[1] + self.c[0]))
    }

    fn add(self, other: Self) -> Self {
        let mut terms = [0.0_f64; 8];
        let mut count = 0usize;
        for value in self.c.into_iter().chain(other.c) {
            if value != 0.0 {
                terms[count] = value;
                count += 1;
            }
        }
        qd_from_terms(&mut terms[..count])
    }

    fn sub(self, other: Self) -> Self {
        let negated = Self {
            c: [-other.c[0], -other.c[1], -other.c[2], -other.c[3]],
        };
        self.add(negated)
    }

    fn mul(self, other: Self) -> Self {
        let mut terms = [0.0_f64; 32];
        let mut count = 0usize;
        for left in self.c {
            if left == 0.0 {
                continue;
            }
            for right in other.c {
                if right == 0.0 {
                    continue;
                }
                let (product, error) = two_prod(left, right);
                if product != 0.0 {
                    terms[count] = product;
                    count += 1;
                }
                if error != 0.0 {
                    terms[count] = error;
                    count += 1;
                }
            }
        }
        qd_from_terms(&mut terms[..count])
    }
}

fn identity_qd(n: usize) -> Vec<QD> {
    let mut matrix = vec![QD::ZERO; n * n];
    for index in 0..n {
        matrix[index * n + index] = QD::ONE;
    }
    matrix
}

fn mat_mul(a: &[QD], b: &[QD], n: usize) -> Vec<QD> {
    let mut result = vec![QD::ZERO; n * n];
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            if aik.is_zero() {
                continue;
            }
            for j in 0..n {
                let bkj = b[k * n + j];
                if bkj.is_zero() {
                    continue;
                }
                let index = i * n + j;
                result[index] = result[index].add(aik.mul(bkj));
            }
        }
    }
    result
}

/// Map an IAEA LiveChart decay-mode string to a daughter nuclide for a
/// ground-state parent `(z, n)`.
///
/// Supported modes are beta-minus, beta-plus/electron capture, alpha,
/// nucleon emission, beta-delayed nucleon emission, double beta/EC, and
/// combinations present in the IAEA ground_states table. Modes that do not
/// identify a single tracked daughter (for example spontaneous fission or
/// cluster emission) return `None`; callers should treat those branches as
/// unmodelled sinks and report them.
#[must_use]
pub fn daughter_from_mode(z: u16, n: u16, mode: &str) -> Option<NuclideId> {
    let normalized: String = mode
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>()
        .to_ascii_uppercase();
    let (dz, dn): (i32, i32) = match normalized.as_str() {
        "B-" => (1, -1),
        "B+" | "EC" | "EC+B+" => (-1, 1),
        "2B-" => (2, -2),
        "2B+" | "2EC" => (-2, 2),
        "A" => (-2, -2),
        "N" => (0, -1),
        "2N" => (0, -2),
        "P" => (-1, 0),
        "2P" => (-2, 0),
        "B-N" => (1, -2),
        "B-2N" => (1, -3),
        "B-3N" => (1, -4),
        "B-4N" => (1, -5),
        "B-5N" => (1, -6),
        "B-6N" => (1, -7),
        "B-7N" => (1, -8),
        "B+P" => (-2, 1),
        "B+2P" => (-3, 1),
        "B-P" => (0, -1),
        "B-A" => (-1, -3),
        "B+A" => (-3, -1),
        "ECP" => (-2, 1),
        "EC2P" => (-3, 1),
        "ECA" => (-3, -1),
        "EC+2P" => (-3, 1),
        _ => return None,
    };
    let new_z = i32::from(z).checked_add(dz)?;
    let new_n = i32::from(n).checked_add(dn)?;
    if new_z < 0 || new_n < 0 {
        return None;
    }
    Some(NuclideId::new(
        u16::try_from(new_z).ok()?,
        u16::try_from(new_n).ok()?,
    ))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::excessive_precision)]

    use super::*;

    const N0: f64 = 1.0e6;

    fn nuclide(
        id: (u16, u16),
        name: &str,
        half_life: Option<f64>,
        branches: Vec<DecayBranch>,
    ) -> Nuclide {
        Nuclide {
            id: NuclideId::new(id.0, id.1),
            name: name.to_owned(),
            half_life_seconds: half_life,
            stable: half_life.is_none(),
            branches,
        }
    }

    fn branch(daughter: Option<NuclideId>, fraction: f64, mode: &str) -> DecayBranch {
        DecayBranch {
            daughter,
            fraction,
            mode: mode.to_owned(),
        }
    }

    #[test]
    fn one_half_life_leaves_fifty_percent() {
        let parent_id = NuclideId::new(27, 33);
        let daughter_id = NuclideId::new(28, 32);
        let network = DecayNetwork::new(vec![
            Nuclide {
                id: parent_id,
                name: "Co-60".to_owned(),
                half_life_seconds: Some(10.0),
                stable: false,
                branches: vec![branch(Some(daughter_id), 1.0, "B-")],
            },
            nuclide((28, 32), "Ni-60", None, Vec::new()),
        ])
        .unwrap();
        let state = network.solve(&[(parent_id, N0)], 10.0).unwrap();
        let remaining = state.atoms.get(&parent_id).copied().unwrap_or(0.0);
        assert!((remaining / N0 - 0.5).abs() < 1.0e-12);
        let grown = state.atoms.get(&daughter_id).copied().unwrap_or(0.0);
        assert!((grown / N0 - 0.5).abs() < 1.0e-12);
    }

    #[test]
    fn two_step_chain_near_equal_half_lives_matches_analytic_limit() {
        let a = NuclideId::new(1, 0);
        let b = NuclideId::new(2, 0);
        let c = NuclideId::new(3, 0);
        let lambda = 0.1_f64;
        let hl = std::f64::consts::LN_2 / lambda;
        let slightly_different = hl * (1.0 + 1.0e-9);
        for (h1, h2) in [(hl, hl), (hl, slightly_different)] {
            let network = DecayNetwork::new(vec![
                nuclide((1, 0), "A", Some(h1), vec![branch(Some(b), 1.0, "B-")]),
                nuclide((2, 0), "B", Some(h2), vec![branch(Some(c), 1.0, "B-")]),
                nuclide((3, 0), "C", None, Vec::new()),
            ])
            .unwrap();
            let t = 25.0;
            let state = network.solve(&[(a, N0)], t).unwrap();
            let lambda1 = std::f64::consts::LN_2 / h1;
            let lambda2 = std::f64::consts::LN_2 / h2;
            let na = N0 * (-lambda1 * t).exp();
            let nb = if (lambda2 - lambda1).abs() < 1.0e-12 * lambda1 {
                N0 * lambda1 * t * (-lambda1 * t).exp()
            } else {
                N0 * lambda1 / (lambda2 - lambda1) * ((-lambda1 * t).exp() - (-lambda2 * t).exp())
            };
            let nc = N0 - na - nb;
            let got_a = state.atoms.get(&a).copied().unwrap_or(0.0);
            let got_b = state.atoms.get(&b).copied().unwrap_or(0.0);
            let got_c = state.atoms.get(&c).copied().unwrap_or(0.0);
            assert!((got_a - na).abs() / N0 < 1.0e-10, "A mismatch");
            assert!((got_b - nb).abs() / N0 < 1.0e-9, "B mismatch");
            assert!((got_c - nc).abs() / N0 < 1.0e-9, "C mismatch");
        }
    }

    #[test]
    fn multiscale_chain_keeps_slow_parent_decay() {
        let parent = NuclideId::new(92, 146);
        let short = NuclideId::new(90, 144);
        let stable = NuclideId::new(88, 142);
        let parent_hl = 4.468e9 * 365.25 * 86_400.0; // U-238-like
        let short_hl = 1.0e-3; // millisecond daughter
        let network = DecayNetwork::new(vec![
            nuclide(
                (92, 146),
                "Parent",
                Some(parent_hl),
                vec![branch(Some(short), 1.0, "A")],
            ),
            nuclide(
                (90, 144),
                "Short",
                Some(short_hl),
                vec![branch(Some(stable), 1.0, "B-")],
            ),
            nuclide((88, 142), "Stable", None, Vec::new()),
        ])
        .unwrap();
        let t = parent_hl;
        let state = network.solve(&[(parent, N0)], t).unwrap();
        let got_parent = state.atoms.get(&parent).copied().unwrap_or(0.0);
        assert!(
            (got_parent / N0 - 0.5).abs() < 1.0e-10,
            "parent={got_parent}"
        );
        let lambda_p = std::f64::consts::LN_2 / parent_hl;
        let lambda_s = std::f64::consts::LN_2 / short_hl;
        let expected_short =
            N0 * lambda_p / (lambda_s - lambda_p) * ((-lambda_p * t).exp() - (-lambda_s * t).exp());
        let got_short = state.atoms.get(&short).copied().unwrap_or(0.0);
        assert!(
            (got_short - expected_short).abs() / N0 < 1.0e-10,
            "short={got_short} expected={expected_short}"
        );
        let got_stable = state.atoms.get(&stable).copied().unwrap_or(0.0);
        assert!((got_parent + got_short + got_stable - N0).abs() / N0 < 1.0e-10);
    }

    #[test]
    fn branching_splits_and_tracks_sink() {
        let p = NuclideId::new(1, 0);
        let d1 = NuclideId::new(2, 0);
        let d2 = NuclideId::new(3, 0);
        let network = DecayNetwork::new(vec![
            nuclide(
                (1, 0),
                "P",
                Some(10.0),
                vec![
                    branch(Some(d1), 0.5, "B-"),
                    branch(Some(d2), 0.25, "A"),
                    branch(None, 0.25, "SF"),
                ],
            ),
            nuclide((2, 0), "D1", None, Vec::new()),
            nuclide((3, 0), "D2", None, Vec::new()),
        ])
        .unwrap();
        let state = network.solve(&[(p, N0)], 10.0).unwrap();
        let parent_left = state.atoms.get(&p).copied().unwrap_or(0.0);
        let d1_atoms = state.atoms.get(&d1).copied().unwrap_or(0.0);
        let d2_atoms = state.atoms.get(&d2).copied().unwrap_or(0.0);
        let decayed = N0 - parent_left;
        assert!((parent_left / N0 - 0.5).abs() < 1.0e-12);
        assert!((d1_atoms / decayed - 0.5).abs() < 1.0e-10);
        assert!((d2_atoms / decayed - 0.25).abs() < 1.0e-10);
        assert!((state.sink_atoms() / decayed - 0.25).abs() < 1.0e-10);
    }

    #[test]
    fn stable_and_zero_time_cases() {
        let stable = NuclideId::new(1, 0);
        let network = DecayNetwork::new(vec![nuclide((1, 0), "S", None, Vec::new())]).unwrap();
        let state = network.solve(&[(stable, 5.0)], 1.0e6).unwrap();
        assert_eq!(state.atoms.get(&stable), Some(&5.0));
        let state = network.solve(&[(stable, 5.0)], 0.0).unwrap();
        assert_eq!(state.atoms.get(&stable), Some(&5.0));
    }

    #[test]
    fn maps_supported_decay_modes() {
        assert_eq!(
            daughter_from_mode(27, 33, "B-"),
            Some(NuclideId::new(28, 32))
        );
        assert_eq!(
            daughter_from_mode(92, 146, "A"),
            Some(NuclideId::new(90, 144))
        );
        assert_eq!(
            daughter_from_mode(19, 21, "EC+B+"),
            Some(NuclideId::new(18, 22))
        );
        assert_eq!(
            daughter_from_mode(82, 128, "B-2N"),
            Some(NuclideId::new(83, 125))
        );
        assert_eq!(daughter_from_mode(92, 146, "SF"), None);
    }

    fn assert_relative(got: f64, expected: f64, tolerance: f64, label: &str) {
        assert!(got.is_finite(), "{label}: non-finite {got}");
        let error = (got - expected).abs();
        let scale = expected.abs().max(1.0e-300);
        assert!(
            error / scale <= tolerance,
            "{label}: got {got:.17e}, expected {expected:.17e}, relative error {:.3e}",
            error / scale
        );
    }

    // Values below come from scripts/decay_bateman_reference.py, which uses
    // Python's standard-library Decimal at 120-digit precision and independent
    // closed-form two-step Bateman formulas.
    #[test]
    fn moderate_two_step_matches_arbitrary_precision_bateman() {
        let a = NuclideId::new(1, 0);
        let b = NuclideId::new(2, 0);
        let c = NuclideId::new(3, 0);
        let network = DecayNetwork::new(vec![
            nuclide((1, 0), "A", Some(10.0), vec![branch(Some(b), 1.0, "B-")]),
            nuclide((2, 0), "B", Some(3.0), vec![branch(Some(c), 1.0, "B-")]),
            nuclide((3, 0), "C", None, Vec::new()),
        ])
        .unwrap();
        let state = network.solve(&[(a, 1.0e6)], 5.0).unwrap();
        assert_relative(
            state.atoms[&a],
            7.071067811865475244008443621048e5,
            1.0e-10,
            "A",
        );
        assert_relative(
            state.atoms[&b],
            1.680542223054982428038750186937e5,
            1.0e-10,
            "B",
        );
        assert_relative(
            state.atoms[&c],
            1.248389965079542327952806192015e5,
            1.0e-10,
            "C",
        );
        assert_eq!(state.sink_atoms(), 0.0);
    }

    fn stiff_network(half_life_daughter: f64) -> (DecayNetwork, NuclideId, NuclideId, NuclideId) {
        let a = NuclideId::new(92, 146);
        let b = NuclideId::new(90, 144);
        let c = NuclideId::new(88, 142);
        let parent_half_life = 4.5e9 * 365.25 * 86_400.0;
        let network = DecayNetwork::new(vec![
            nuclide(
                (92, 146),
                "SlowParent",
                Some(parent_half_life),
                vec![branch(Some(b), 1.0, "A")],
            ),
            nuclide(
                (90, 144),
                "FastDaughter",
                Some(half_life_daughter),
                vec![branch(Some(c), 1.0, "A")],
            ),
            nuclide((88, 142), "Stable", None, Vec::new()),
        ])
        .unwrap();
        (network, a, b, c)
    }

    #[test]
    fn stiff_chain_1e_12_daughter_matches_arbitrary_precision_bateman() {
        let (network, a, b, c) = stiff_network(1.0e-12);
        let parent_half_life = 4.5e9 * 365.25 * 86_400.0;
        let state = network.solve(&[(a, 1.0e6)], parent_half_life).unwrap();
        assert_relative(
            state.atoms[&a],
            5.000000000000000000000000000000e5,
            1.0e-10,
            "A",
        );
        assert_relative(
            state.atoms[&b],
            3.520898646003216693002988538796e-24,
            1.0e-10,
            "B",
        );
        assert_relative(
            state.atoms[&c],
            5.000000000000000000000000000000e5,
            1.0e-10,
            "C",
        );
        assert_eq!(state.sink_atoms(), 0.0);
        assert!(state.total_atoms() <= 1.0e6);
    }

    #[test]
    fn stiff_chain_1e_22_daughter_matches_arbitrary_precision_bateman() {
        let (network, a, b, c) = stiff_network(1.0e-22);
        let parent_half_life = 4.5e9 * 365.25 * 86_400.0;
        let state = network.solve(&[(a, 1.0e6)], parent_half_life).unwrap();
        assert_relative(
            state.atoms[&a],
            5.000000000000000000000000000000e5,
            1.0e-10,
            "A",
        );
        assert_relative(
            state.atoms[&b],
            3.520898646003216693002988538771e-34,
            1.0e-10,
            "B",
        );
        assert_relative(
            state.atoms[&c],
            5.000000000000000000000000000000e5,
            1.0e-10,
            "C",
        );
        assert_eq!(state.sink_atoms(), 0.0);
        assert!(
            state
                .atoms
                .values()
                .all(|value| value.is_finite() && *value >= 0.0)
        );
        assert!(state.total_atoms() <= 1.0e6);
    }

    #[test]
    fn stiff_branching_with_sink_matches_arbitrary_precision_bateman() {
        let a = NuclideId::new(92, 146);
        let b = NuclideId::new(90, 144);
        let c = NuclideId::new(88, 142);
        let parent_half_life = 4.5e9 * 365.25 * 86_400.0;
        let network = DecayNetwork::new(vec![
            nuclide(
                (92, 146),
                "SlowParent",
                Some(parent_half_life),
                vec![branch(Some(b), 0.6, "A"), branch(None, 0.4, "SF")],
            ),
            nuclide(
                (90, 144),
                "FastDaughter",
                Some(1.0e-22),
                vec![branch(Some(c), 1.0, "A")],
            ),
            nuclide((88, 142), "Stable", None, Vec::new()),
        ])
        .unwrap();
        let state = network.solve(&[(a, 1.0e6)], parent_half_life).unwrap();
        assert_relative(
            state.atoms[&a],
            5.000000000000000000000000000000e5,
            1.0e-10,
            "A",
        );
        assert_relative(
            state.atoms[&b],
            2.112539187601930015801793123262e-34,
            1.0e-10,
            "B",
        );
        assert_relative(
            state.atoms[&c],
            3.000000000000000000000000000000e5,
            1.0e-10,
            "C",
        );
        assert_relative(
            state.sink_atoms(),
            2.000000000000000000000000000000e5,
            1.0e-10,
            "sink",
        );
        let total = state.total_atoms() + state.sink_atoms();
        assert!((total - 1.0e6).abs() <= 1.0e-10 * 1.0e6);
    }

    #[test]
    fn stiffness_below_supported_limit_returns_explicit_error() {
        let (network, a, _, _) = stiff_network(1.0e-60);
        let parent_half_life = 4.5e9 * 365.25 * 86_400.0;
        let error = network.solve(&[(a, 1.0e6)], parent_half_life).unwrap_err();
        assert!(
            matches!(error, DecayError::StiffnessLimit { .. }),
            "{error}"
        );
        let message = error.to_string();
        assert!(message.contains("quad-double"), "{message}");
        assert!(
            message.contains("refusing to return an inaccurate result"),
            "{message}"
        );
    }

    #[test]
    fn finalize_state_rejects_created_or_negative_atoms() {
        let id = NuclideId::new(1, 0);
        let mut atoms = BTreeMap::new();
        atoms.insert(id, 1.0e6 + 1.0);
        let error = finalize_state(1.0e6, 1.0, atoms, 0.0).unwrap_err();
        assert!(matches!(error, DecayError::Conservation { .. }), "{error}");

        let mut atoms = BTreeMap::new();
        atoms.insert(id, 9.0e5);
        let error = finalize_state(1.0e6, 1.0, atoms, 2.0e5).unwrap_err();
        assert!(matches!(error, DecayError::Conservation { .. }), "{error}");

        let mut atoms = BTreeMap::new();
        atoms.insert(id, 9.0e5);
        let state = finalize_state(1.0e6, 1.0, atoms, 1.0e5).unwrap();
        assert_eq!(state.sink_atoms(), 1.0e5);
    }
}
