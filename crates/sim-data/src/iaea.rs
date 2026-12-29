//! Pure parser for IAEA LiveChart `ground_states` CSV snapshots.
//!
//! The parser reads the exact CSV columns returned by the IAEA LiveChart
//! Data Download API (`fields=ground_states&nuclides=all`), preserves source
//! values and source line numbers, and does not normalize branching ratios.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use sim_core::decay::{
    DecayBranch, DecayNetwork, DecayState, Nuclide, NuclideId, daughter_from_mode,
};

use crate::models::{IaeaDecayMode, ModelParseError, SourceModelRecord};
use crate::schema::{AccuracyLabel, DataPack};
use crate::units::Unit;

/// One IAEA ground-state nuclide prepared for decay-network construction.
#[derive(Debug, Clone, PartialEq)]
pub struct IaeaGroundStateNuclide {
    /// Core nuclide identity.
    pub id: NuclideId,
    /// Canonical display name `Symbol-MassNumber`.
    pub name: String,
    /// Element/isotope symbol as written.
    pub symbol: String,
    /// Mass number A = Z + N.
    pub mass_number: u16,
    /// Source record accuracy label.
    pub accuracy: AccuracyLabel,
    /// Half-life text as written, including `STABLE` when present.
    pub half_life_text: Option<String>,
    /// Half-life operator as written (`LT`, `GT`, `GE`, `AP`).
    pub half_life_operator: Option<String>,
    /// Half-life unit as written (for example `d`, `Y`, `s`).
    pub half_life_unit: Option<String>,
    /// Half-life in seconds from the source column.
    pub half_life_seconds: Option<f64>,
    /// True when the source marks the nuclide stable.
    pub stable: bool,
    /// Source decay modes/percentages (raw, not normalized, normalized only in
    /// the solver adapter with warnings where source sums exceed 100%).
    pub decay_modes: Vec<IaeaDecayMode>,
    /// Beta-minus Q value in keV (`qbm`), when stated.
    pub q_beta_minus_kev: Option<f64>,
    /// Beta-minus Q uncertainty in keV (`unc_qb`), when stated.
    pub q_beta_minus_uncertainty_kev: Option<f64>,
    /// Beta-delayed-neutron Q value in keV (`qbm_n`), when stated.
    pub q_beta_minus_neutron_kev: Option<f64>,
    /// Beta-delayed-neutron Q uncertainty in keV (`unc_qbmn`), when stated.
    pub q_beta_minus_neutron_uncertainty_kev: Option<f64>,
    /// Alpha Q value in keV (`qa`), when stated.
    pub q_alpha_kev: Option<f64>,
    /// Alpha Q uncertainty in keV (`unc_qa`), when stated.
    pub q_alpha_uncertainty_kev: Option<f64>,
    /// Electron-capture Q value in keV (`qec`), when stated.
    pub q_ec_kev: Option<f64>,
    /// Electron-capture Q uncertainty in keV (`unc_qec`), when stated.
    pub q_ec_uncertainty_kev: Option<f64>,
}

impl IaeaGroundStateNuclide {
    /// Accuracy label for the source half-life value.
    ///
    /// Source operators `LT`, `GT`, `GE` and `AP` qualify the value as a bound
    /// or approximation; those values are labelled `estimated` rather than
    /// reported as exact measurements.
    #[must_use]
    pub fn half_life_accuracy(&self) -> AccuracyLabel {
        if self
            .half_life_operator
            .as_deref()
            .is_some_and(half_life_operator_is_estimated)
        {
            AccuracyLabel::Estimated
        } else {
            self.accuracy
        }
    }

    /// Source Q value (keV) mapped to one IAEA decay mode for the Q-based
    /// decay-heat estimate. Modes without a direct source Q mapping return
    /// `None` and are reported as unaccounted heat activity.
    #[must_use]
    pub fn branch_q_kev(&self, mode: &str) -> Option<f64> {
        let normalized: String = mode
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase();
        match normalized.as_str() {
            "B-" => self.q_beta_minus_kev,
            "B-N" => self.q_beta_minus_neutron_kev,
            "A" => self.q_alpha_kev,
            "EC" | "B+" | "EC+B+" => self.q_ec_kev,
            _ => None,
        }
    }
}

/// Return true when an IAEA half-life operator qualifies the source value as
/// a bound or approximation (`LT`, `GT`, `GE`, `AP`) rather than an exact
/// point value.
#[must_use]
pub fn half_life_operator_is_estimated(operator: &str) -> bool {
    matches!(
        operator.trim().to_ascii_uppercase().as_str(),
        "LT" | "GT" | "GE" | "AP"
    )
}

/// Indexed IAEA ground-state dataset extracted from a generated pack.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct IaeaGroundStateDataset {
    nuclides: BTreeMap<NuclideId, IaeaGroundStateNuclide>,
    names: BTreeMap<String, NuclideId>,
}

impl IaeaGroundStateDataset {
    /// Extract and index IAEA ground-state records from a validated data pack.
    pub fn from_pack(pack: &DataPack) -> Result<Self, String> {
        let mut nuclides = BTreeMap::new();
        let mut names = BTreeMap::new();
        for record in &pack.source_models {
            if let SourceModelRecord::IaeaGroundState {
                z,
                n,
                mass_number,
                symbol,
                accuracy,
                half_life_text,
                half_life_operator,
                half_life_unit,
                half_life_seconds,
                stable,
                decay_modes,
                q_beta_minus_kev,
                q_beta_minus_uncertainty_kev,
                q_beta_minus_neutron_kev,
                q_beta_minus_neutron_uncertainty_kev,
                q_alpha_kev,
                q_alpha_uncertainty_kev,
                q_ec_kev,
                q_ec_uncertainty_kev,
                ..
            } = record
            {
                let id = NuclideId::new(*z, *n);
                let name = format!("{symbol}-{mass_number}");
                if half_life_text.as_deref() != Some("STABLE") && *stable {
                    return Err(format!("inconsistent stable flag for {name}"));
                }
                if nuclides.contains_key(&id) {
                    return Err(format!("duplicate IAEA ground-state record for {id}"));
                }
                if names.insert(name.clone(), id).is_some() {
                    return Err(format!("duplicate IAEA ground-state name `{name}`"));
                }
                nuclides.insert(
                    id,
                    IaeaGroundStateNuclide {
                        id,
                        name,
                        symbol: symbol.clone(),
                        mass_number: *mass_number,
                        accuracy: *accuracy,
                        half_life_text: half_life_text.clone(),
                        half_life_operator: half_life_operator.clone(),
                        half_life_unit: half_life_unit.clone(),
                        half_life_seconds: *half_life_seconds,
                        stable: *stable,
                        decay_modes: decay_modes.clone(),
                        q_beta_minus_kev: *q_beta_minus_kev,
                        q_beta_minus_uncertainty_kev: *q_beta_minus_uncertainty_kev,
                        q_beta_minus_neutron_kev: *q_beta_minus_neutron_kev,
                        q_beta_minus_neutron_uncertainty_kev: *q_beta_minus_neutron_uncertainty_kev,
                        q_alpha_kev: *q_alpha_kev,
                        q_alpha_uncertainty_kev: *q_alpha_uncertainty_kev,
                        q_ec_kev: *q_ec_kev,
                        q_ec_uncertainty_kev: *q_ec_uncertainty_kev,
                    },
                );
            }
        }
        if nuclides.is_empty() {
            return Err("decay database pack contains no IAEA ground-state records".to_owned());
        }
        Ok(Self { nuclides, names })
    }

    /// Iterate over all nuclides in id order.
    pub fn nuclides(&self) -> impl Iterator<Item = &IaeaGroundStateNuclide> {
        self.nuclides.values()
    }

    /// Look up a nuclide by core id.
    #[must_use]
    pub fn get(&self, id: NuclideId) -> Option<&IaeaGroundStateNuclide> {
        self.nuclides.get(&id)
    }

    /// Look up a nuclide by `Symbol-MassNumber` name.
    #[must_use]
    pub fn find_by_name(&self, name: &str) -> Option<&IaeaGroundStateNuclide> {
        self.names.get(name).and_then(|id| self.nuclides.get(id))
    }

    /// List canonical `Symbol-MassNumber` names in sorted order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names.keys().map(String::as_str)
    }

    /// Build a validated `DecayNetwork` for the sub-network reachable from
    /// the given initial nuclides, returning non-fatal adaptation warnings.
    pub fn build_decay_network(
        &self,
        initial: &[(NuclideId, f64)],
    ) -> Result<(DecayNetwork, Vec<String>), String> {
        let mut warnings = Vec::new();
        let mut reachable: BTreeSet<NuclideId> = BTreeSet::new();
        let mut queue: VecDeque<NuclideId> = VecDeque::new();
        for &(id, _) in initial {
            if !self.nuclides.contains_key(&id) {
                return Err(format!(
                    "nuclide {id} is not present in the IAEA ground-state database"
                ));
            }
            if reachable.insert(id) {
                queue.push_back(id);
            }
        }
        let mut nuclides = Vec::new();
        while let Some(id) = queue.pop_front() {
            let data = self
                .nuclides
                .get(&id)
                .ok_or_else(|| format!("missing IAEA record for {id}"))?;
            let name = data.name.clone();
            let mut branches = Vec::new();
            if data.stable {
                if data
                    .decay_modes
                    .iter()
                    .any(|mode| !mode.mode.trim().is_empty())
                {
                    return Err(format!(
                        "stable nuclide `{name}` unexpectedly carries decay modes in IAEA data"
                    ));
                }
            } else {
                let Some(half_life) = data.half_life_seconds else {
                    return Err(format!(
                        "unstable nuclide `{name}` has no half-life in seconds in IAEA data"
                    ));
                };
                if !half_life.is_finite() || half_life <= 0.0 {
                    return Err(format!(
                        "unstable nuclide `{name}` has invalid half-life {half_life} s"
                    ));
                }
                if let Some(operator) = &data.half_life_operator {
                    let label = data.half_life_accuracy();
                    warnings.push(format!(
                        "{name} half-life has source operator `{operator}` [{}]: the IAEA central value {half_life:.6e} s is used as an estimate, not an exact point value",
                        label.as_str()
                    ));
                }
                if data.decay_modes.is_empty() {
                    return Err(format!(
                        "unstable nuclide `{name}` has no decay modes in IAEA data"
                    ));
                }
                let mut percentages = Vec::new();
                for mode in &data.decay_modes {
                    let Some(percent) = mode.branch_percent else {
                        return Err(format!(
                            "nuclide `{name}` mode `{}` has no branching percentage in IAEA data",
                            mode.mode
                        ));
                    };
                    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
                        return Err(format!(
                            "nuclide `{name}` mode `{}` has invalid branching percentage {percent}",
                            mode.mode
                        ));
                    }
                    percentages.push(percent);
                }
                let total_percent: f64 = percentages.iter().sum();
                if !total_percent.is_finite() || total_percent <= 0.0 {
                    return Err(format!(
                        "nuclide `{name}` has no positive branching percentages"
                    ));
                }
                let denominator_percent = if total_percent > 100.0 + 1.0e-12 {
                    warnings.push(format!(
                        "{name} source decay branch percentages sum to {total_percent:.6}% (>100%); rescaling by 100/{total_percent:.6} = {:.6} for the stochastic solver while preserving source percentages in the packed data",
                        100.0 / total_percent
                    ));
                    total_percent
                } else if total_percent < 100.0 - 1.0e-12 {
                    warnings.push(format!(
                        "{name} source decay branch percentages sum to {total_percent:.6}% (<100%); the unlisted {:.6}% is treated as an unmodelled sink branch",
                        100.0 - total_percent
                    ));
                    100.0
                } else {
                    100.0
                };
                for (mode, percent) in data.decay_modes.iter().zip(percentages) {
                    let fraction = percent / denominator_percent;
                    if fraction <= 0.0 {
                        continue;
                    }
                    let daughter = daughter_from_mode(id.protons, id.neutrons, &mode.mode);
                    let tracked_daughter = daughter.filter(|candidate| {
                        *candidate != id && self.nuclides.contains_key(candidate)
                    });
                    if tracked_daughter.is_none() {
                        warnings.push(format!(
                            "{name} mode `{}` ({percent}% of reported branches) has no tracked single daughter; treated as sink",
                            mode.mode
                        ));
                    }
                    if let Some(daughter) = tracked_daughter
                        && reachable.insert(daughter)
                    {
                        queue.push_back(daughter);
                    }
                    branches.push(DecayBranch {
                        daughter: tracked_daughter,
                        fraction,
                        mode: mode.mode.clone(),
                    });
                }
            }
            nuclides.push(Nuclide {
                id,
                name,
                half_life_seconds: if data.stable {
                    None
                } else {
                    data.half_life_seconds
                },
                stable: data.stable,
                branches,
            });
        }
        if nuclides.iter().any(|nuclide| !nuclide.branches.is_empty()) {
            warnings.push(
                "Isomer/excited-state caveat: the IAEA ground_states snapshot contains ground states only; any omitted metastable isomers or excited levels are collapsed to direct ground-state steps without isomer residence time or delayed gamma/isomer-transition heat".to_owned(),
            );
            let ids_by_name: BTreeMap<&str, NuclideId> = nuclides
                .iter()
                .map(|nuclide| (nuclide.name.as_str(), nuclide.id))
                .collect();
            let has_branch = |parent_name: &str, daughter_name: &str| -> bool {
                let (Some(&parent), Some(&daughter)) =
                    (ids_by_name.get(parent_name), ids_by_name.get(daughter_name))
                else {
                    return false;
                };
                nuclides
                    .iter()
                    .find(|nuclide| nuclide.id == parent)
                    .is_some_and(|parent| {
                        parent
                            .branches
                            .iter()
                            .any(|branch| branch.daughter == Some(daughter))
                    })
            };
            if has_branch("Cs-137", "Ba-137") {
                warnings.push(
                    "Isomer warning (Cs-137 chain): IAEA ground_states reports Cs-137 -> Ba-137 as a direct ground-state transition; the metastable isomer Ba-137m is omitted, so its residence time and delayed gamma/isomer-transition heat are not represented".to_owned(),
                );
            }
            if has_branch("Th-234", "Pa-234") {
                warnings.push(
                    "Isomer warning (U-238 chain): IAEA ground_states reports Th-234 -> Pa-234 as a direct ground-state transition; the metastable isomer Pa-234m is omitted, so its residence time and delayed gamma/isomer-transition heat are not represented".to_owned(),
                );
            }
        }
        warnings.sort();
        warnings.dedup();
        let network = DecayNetwork::new(nuclides)
            .map_err(|error| format!("invalid decay network built from IAEA data: {error}"))?;
        Ok((network, warnings))
    }
}

/// Assumptions and coverage limits for the Q-based IAEA decay-heat estimate.
pub const IAEA_DECAY_HEAT_ASSUMPTIONS: &str = "Decay heat is a Q-value estimate: each nuclide's activity is multiplied by branch fractions and source Q values mapped as B- -> qbm, B-N -> qbm_n, A -> qa, EC/B+/EC+B+ -> qec (keV -> J by the exact SI factor). It assumes all emitted Q energy is deposited locally; neutrino and gamma escape, excited-state/isomer cascades, internal conversion, and multi-nucleon/SF/IT modes are not modelled and their activity is reported separately as unaccounted. Source Q values have accuracy=unknown, so the estimate inherits unknown accuracy.";

/// One nuclide's decay-heat contribution for a solved decay state.
#[derive(Debug, Clone, PartialEq)]
pub struct NuclideDecayHeat {
    /// Total activity of this nuclide in Bq.
    pub activity_bq: f64,
    /// Activity fraction with a mapped source Q value in Bq.
    pub mapped_activity_bq: f64,
    /// Activity fraction without a mapped positive source Q value in Bq.
    pub unaccounted_activity_bq: f64,
    /// Q-based heat rate contribution in watts (partial when unaccounted
    /// activity is positive).
    pub heat_watts: f64,
}

/// Q-based decay-heat estimate for one solved decay state.
#[derive(Debug, Clone, PartialEq)]
pub struct IaeaDecayHeatEstimate {
    /// Sum of activities of all unstable nuclides in the state, in Bq.
    pub total_activity_bq: f64,
    /// Activity with mapped positive source Q values, in Bq.
    pub mapped_activity_bq: f64,
    /// Activity without mapped positive source Q values, in Bq.
    pub unaccounted_activity_bq: f64,
    /// Sum of Q-based heat rate contributions, in watts.
    pub total_heat_watts: f64,
    /// Per-nuclide contributions keyed by core nuclide id.
    pub by_nuclide: BTreeMap<NuclideId, NuclideDecayHeat>,
    /// Inherited source accuracy label (`unknown` for IAEA records).
    pub accuracy: AccuracyLabel,
    /// Method assumptions and coverage limits.
    pub assumptions: &'static str,
}

impl IaeaGroundStateDataset {
    /// Estimate decay heat from solved activities and source Q values.
    ///
    /// This is an explicit Q-value estimate with documented mapping and
    /// coverage limits; see [`IAEA_DECAY_HEAT_ASSUMPTIONS`].
    pub fn decay_heat(
        &self,
        network: &DecayNetwork,
        state: &DecayState,
    ) -> Result<IaeaDecayHeatEstimate, String> {
        let kev_to_j = Unit::Kiloelectronvolt.factor_to_si();
        let mut by_nuclide = BTreeMap::new();
        let mut total_activity_bq = 0.0_f64;
        let mut mapped_activity_bq = 0.0_f64;
        let mut unaccounted_activity_bq = 0.0_f64;
        let mut total_heat_watts = 0.0_f64;
        for (&id, &atoms) in &state.atoms {
            if atoms <= 0.0 {
                continue;
            }
            let data = self
                .nuclides
                .get(&id)
                .ok_or_else(|| format!("decay heat: missing IAEA record for {id}"))?;
            let nuclide = network
                .nuclide(id)
                .ok_or_else(|| format!("decay heat: missing network nuclide {id}"))?;
            let lambda = network
                .decay_constant(id)
                .map_err(|error| error.to_string())?;
            let activity_bq = lambda * atoms;
            if !activity_bq.is_finite() || activity_bq <= 0.0 {
                continue;
            }
            let mut mapped_fraction = 0.0_f64;
            let mut energy_j_per_decay = 0.0_f64;
            for branch in &nuclide.branches {
                if let Some(q_kev) = data.branch_q_kev(&branch.mode)
                    && q_kev.is_finite()
                    && q_kev > 0.0
                {
                    mapped_fraction += branch.fraction;
                    energy_j_per_decay += branch.fraction * q_kev * kev_to_j;
                }
            }
            let mapped_fraction = mapped_fraction.clamp(0.0, 1.0);
            let mapped_activity = activity_bq * mapped_fraction;
            let unaccounted_activity = activity_bq - mapped_activity;
            let heat_watts = activity_bq * energy_j_per_decay;
            if !mapped_activity.is_finite()
                || !unaccounted_activity.is_finite()
                || !heat_watts.is_finite()
            {
                return Err(format!(
                    "decay heat: non-finite value for nuclide {}",
                    data.name
                ));
            }
            total_activity_bq += activity_bq;
            mapped_activity_bq += mapped_activity;
            unaccounted_activity_bq += unaccounted_activity;
            total_heat_watts += heat_watts;
            by_nuclide.insert(
                id,
                NuclideDecayHeat {
                    activity_bq,
                    mapped_activity_bq: mapped_activity,
                    unaccounted_activity_bq: unaccounted_activity,
                    heat_watts,
                },
            );
        }
        Ok(IaeaDecayHeatEstimate {
            total_activity_bq,
            mapped_activity_bq,
            unaccounted_activity_bq,
            total_heat_watts,
            by_nuclide,
            accuracy: AccuracyLabel::Unknown,
            assumptions: IAEA_DECAY_HEAT_ASSUMPTIONS,
        })
    }
}

/// Time spans used by the exhaustive IAEA nuclide decay audit.
pub const IAEA_DECAY_AUDIT_TIME_SPANS: [(&str, f64); 4] = [
    ("1 µs", 1.0e-6),
    ("1 s", 1.0),
    ("1 year", 31_557_600.0),
    ("1e10 years", 31_557_600.0e10),
];

/// One error observed during the exhaustive IAEA decay audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IaeaDecayAuditError {
    /// Nuclide display name (`Symbol-MassNumber`).
    pub nuclide: String,
    /// Pipeline stage (`build_decay_network` or `solve`).
    pub stage: String,
    /// Audit time-span label for solve errors.
    pub time_span: Option<String>,
    /// Solver/adapter error text.
    pub error: String,
}

/// Per-time-span solve counts for the exhaustive IAEA decay audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IaeaDecayAuditSpanSummary {
    /// Human-readable time-span label.
    pub label: String,
    /// Solve attempts at this span (nuclides whose network built).
    pub solve_attempts: usize,
    /// Solve attempts that returned an error at this span.
    pub solve_failures: usize,
}

/// Result of running every IAEA ground-state nuclide through the solver at
/// the four [`IAEA_DECAY_AUDIT_TIME_SPANS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IaeaDecayAuditReport {
    /// Total nuclides in the dataset.
    pub total_nuclides: usize,
    /// Nuclides that built and solved at all four time spans.
    pub passed_nuclides: usize,
    /// Nuclides with at least one build or solve error.
    pub failed_nuclides: usize,
    /// Nuclides whose network build failed (blocks all four solve spans).
    pub build_failures: usize,
    /// Total solve attempts (four per nuclide whose network built).
    pub total_solves: usize,
    /// Solve attempts that returned an error.
    pub failed_solves: usize,
    /// Per-span solve attempt/failure counts for all four time spans.
    pub span_summaries: Vec<IaeaDecayAuditSpanSummary>,
    /// Nuclides whose build produced at least one warning.
    pub nuclides_with_warnings: usize,
    /// Total warning entries across all builds.
    pub warning_entries: usize,
    /// Time-span labels used.
    pub time_spans: Vec<String>,
    /// Every build/solve error collected without short-circuiting.
    pub errors: Vec<IaeaDecayAuditError>,
}

/// Run every nuclide in the dataset through the decay-network builder and
/// solver at the four audit time spans, collecting every error.
pub fn run_iaea_decay_audit(
    dataset: &IaeaGroundStateDataset,
    atoms: f64,
) -> Result<IaeaDecayAuditReport, String> {
    if !atoms.is_finite() || atoms <= 0.0 {
        return Err("audit atoms must be finite and positive".to_owned());
    }
    let mut report = IaeaDecayAuditReport {
        total_nuclides: 0,
        passed_nuclides: 0,
        failed_nuclides: 0,
        build_failures: 0,
        total_solves: 0,
        failed_solves: 0,
        span_summaries: IAEA_DECAY_AUDIT_TIME_SPANS
            .iter()
            .map(|(label, _)| IaeaDecayAuditSpanSummary {
                label: (*label).to_owned(),
                solve_attempts: 0,
                solve_failures: 0,
            })
            .collect(),
        nuclides_with_warnings: 0,
        warning_entries: 0,
        time_spans: IAEA_DECAY_AUDIT_TIME_SPANS
            .iter()
            .map(|(label, _)| (*label).to_owned())
            .collect(),
        errors: Vec::new(),
    };
    for nuclide in dataset.nuclides() {
        report.total_nuclides += 1;
        match dataset.build_decay_network(&[(nuclide.id, atoms)]) {
            Ok((network, warnings)) => {
                report.warning_entries += warnings.len();
                if !warnings.is_empty() {
                    report.nuclides_with_warnings += 1;
                }
                let mut failed = false;
                for (index, (label, seconds)) in IAEA_DECAY_AUDIT_TIME_SPANS.iter().enumerate() {
                    report.total_solves += 1;
                    report.span_summaries[index].solve_attempts += 1;
                    if let Err(error) = network.solve(&[(nuclide.id, atoms)], *seconds) {
                        report.failed_solves += 1;
                        report.span_summaries[index].solve_failures += 1;
                        failed = true;
                        report.errors.push(IaeaDecayAuditError {
                            nuclide: nuclide.name.clone(),
                            stage: "solve".to_owned(),
                            time_span: Some((*label).to_owned()),
                            error: error.to_string(),
                        });
                    }
                }
                if failed {
                    report.failed_nuclides += 1;
                } else {
                    report.passed_nuclides += 1;
                }
            }
            Err(error) => {
                report.failed_nuclides += 1;
                report.build_failures += 1;
                report.errors.push(IaeaDecayAuditError {
                    nuclide: nuclide.name.clone(),
                    stage: "build_decay_network".to_owned(),
                    time_span: None,
                    error,
                });
            }
        }
    }
    Ok(report)
}

/// Parse an IAEA LiveChart `ground_states` CSV file into source-faithful
/// records.
pub fn parse_iaea_ground_states(
    bytes: &[u8],
    source_id: &str,
) -> Result<Vec<SourceModelRecord>, ModelParseError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| ModelParseError::new(format!("IAEA CSV is not UTF-8: {error}")))?;
    let mut lines = text.lines().enumerate();
    let (header_index, header_line) = lines
        .next()
        .ok_or_else(|| ModelParseError::new("IAEA CSV is empty"))?;
    if header_index != 0 || header_line.trim().is_empty() {
        return Err(ModelParseError::new("IAEA CSV header missing"));
    }
    let header: Vec<&str> = header_line.split(',').map(str::trim).collect();
    let index = |name: &str| {
        header
            .iter()
            .position(|candidate| *candidate == name)
            .ok_or_else(|| ModelParseError::new(format!("IAEA CSV missing column `{name}`")))
    };
    let z_idx = index("z")?;
    let n_idx = index("n")?;
    let symbol_idx = index("symbol")?;
    let energy_idx = index("energy")?;
    let jp_idx = index("jp")?;
    let half_life_idx = index("half_life")?;
    let operator_idx = index("operator_hl")?;
    let unc_hl_idx = index("unc_hl")?;
    let unit_idx = index("unit_hl")?;
    let half_life_sec_idx = index("half_life_sec")?;
    let unc_hls_idx = index("unc_hls")?;
    let decay1_idx = index("decay_1")?;
    let decay1_pct_idx = index("decay_1_%")?;
    let unc1_idx = index("unc_1")?;
    let decay2_idx = index("decay_2")?;
    let decay2_pct_idx = index("decay_2_%")?;
    let unc2_idx = index("unc_2")?;
    let decay3_idx = index("decay_3")?;
    let decay3_pct_idx = index("decay_3_%")?;
    let unc3_idx = index("unc_3")?;
    let qbm_idx = index("qbm")?;
    let unc_qb_idx = index("unc_qb")?;
    let qbm_n_idx = index("qbm_n")?;
    let unc_qbmn_idx = index("unc_qbmn")?;
    let qa_idx = index("qa")?;
    let unc_qa_idx = index("unc_qa")?;
    let qec_idx = index("qec")?;
    let unc_qec_idx = index("unc_qec")?;
    let cutoff_idx = index("ENSDFpublicationcut-off")?;
    let authors_idx = index("ENSDFauthors")?;
    let extraction_idx = index("Extraction_date")?;

    let mut records = Vec::new();
    for (zero_based, line) in lines {
        let line_no = zero_based + 1;
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() != header.len() {
            return Err(ModelParseError::at(
                line_no,
                format!(
                    "expected {} CSV fields, found {}",
                    header.len(),
                    fields.len()
                ),
            ));
        }
        let z = parse_u16(fields[z_idx], line_no, "z")?;
        let n = parse_u16(fields[n_idx], line_no, "n")?;
        let mass_number = z
            .checked_add(n)
            .ok_or_else(|| ModelParseError::at(line_no, "mass number overflow from z + n"))?;
        let symbol = fields[symbol_idx].to_owned();
        if symbol.is_empty() {
            return Err(ModelParseError::at(line_no, "symbol is empty"));
        }
        let energy_kev = optional_f64(fields[energy_idx], line_no, "energy")?;
        let spin_parity = optional_text(fields[jp_idx]);
        let half_life_text = optional_text(fields[half_life_idx]);
        let half_life_operator = optional_text(fields[operator_idx]);
        let half_life_uncertainty_text = optional_text(fields[unc_hl_idx]);
        let half_life_unit = optional_text(fields[unit_idx]);
        let half_life_seconds = optional_f64(fields[half_life_sec_idx], line_no, "half_life_sec")?;
        let half_life_seconds_uncertainty = optional_f64(fields[unc_hls_idx], line_no, "unc_hls")?;
        let stable = half_life_text.as_deref() == Some("STABLE");
        let mut decay_modes = Vec::new();
        for (mode_idx, pct_idx, unc_idx) in [
            (decay1_idx, decay1_pct_idx, unc1_idx),
            (decay2_idx, decay2_pct_idx, unc2_idx),
            (decay3_idx, decay3_pct_idx, unc3_idx),
        ] {
            let mode = fields[mode_idx].trim();
            if mode.is_empty() {
                continue;
            }
            let branch_percent = optional_f64(fields[pct_idx], line_no, "decay branch %")?;
            let uncertainty = optional_text(fields[unc_idx]);
            decay_modes.push(IaeaDecayMode {
                mode: mode.to_owned(),
                branch_percent,
                uncertainty,
            });
        }
        let ensdf_publication_cutoff = fields[cutoff_idx].to_owned();
        let ensdf_authors = fields[authors_idx].to_owned();
        let extraction_date = fields[extraction_idx].to_owned();
        if ensdf_publication_cutoff.is_empty()
            || ensdf_authors.is_empty()
            || extraction_date.is_empty()
        {
            return Err(ModelParseError::at(
                line_no,
                "ENSDF cutoff, authors, and extraction date must not be empty",
            ));
        }
        records.push(SourceModelRecord::IaeaGroundState {
            source: source_id.to_owned(),
            source_line: line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            z,
            n,
            mass_number,
            symbol,
            energy_kev,
            spin_parity,
            half_life_text,
            half_life_operator,
            half_life_uncertainty_text,
            half_life_unit,
            half_life_seconds,
            half_life_seconds_uncertainty,
            stable,
            decay_modes,
            q_beta_minus_kev: optional_f64(fields[qbm_idx], line_no, "qbm")?,
            q_beta_minus_uncertainty_kev: optional_f64(fields[unc_qb_idx], line_no, "unc_qb")?,
            q_beta_minus_neutron_kev: optional_f64(fields[qbm_n_idx], line_no, "qbm_n")?,
            q_beta_minus_neutron_uncertainty_kev: optional_f64(
                fields[unc_qbmn_idx],
                line_no,
                "unc_qbmn",
            )?,
            q_alpha_kev: optional_f64(fields[qa_idx], line_no, "qa")?,
            q_alpha_uncertainty_kev: optional_f64(fields[unc_qa_idx], line_no, "unc_qa")?,
            q_ec_kev: optional_f64(fields[qec_idx], line_no, "qec")?,
            q_ec_uncertainty_kev: optional_f64(fields[unc_qec_idx], line_no, "unc_qec")?,
            ensdf_publication_cutoff,
            ensdf_authors,
            extraction_date,
        });
    }
    Ok(records)
}

fn optional_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn parse_u16(value: &str, line: usize, field: &str) -> Result<u16, ModelParseError> {
    value
        .trim()
        .parse::<u16>()
        .map_err(|_| ModelParseError::at(line, format!("invalid {field} `{value}`")))
}

fn optional_f64(value: &str, line: usize, field: &str) -> Result<Option<f64>, ModelParseError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .map(Some)
        .ok_or_else(|| ModelParseError::at(line, format!("invalid {field} `{trimmed}`")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_synthetic_iaea_csv() {
        let header = "z,n,symbol,energy,jp,half_life,operator_hl,unc_hl,unit_hl,half_life_sec,unc_hls,decay_1,decay_1_%,unc_1,decay_2,decay_2_%,unc_2,decay_3,decay_3_%,unc_3,qbm,unc_qb,qbm_n,unc_qbmn,qa,unc_qa,qec,unc_qec,ENSDFpublicationcut-off,ENSDFauthors,Extraction_date\n";
        let row = "27,33,Co,0,5+,1925.28,,14,d,166344192,12096,B-,100,,EC,0.5,,A,0.1,,2822.8058,0.2124,,,,,,,31-Oct-2005,TEST AUTHOR,2023-10-18\n";
        let input = format!("{header}{row}");
        let records = parse_iaea_ground_states(input.as_bytes(), "iaea-test").unwrap();
        assert_eq!(records.len(), 1);
        match &records[0] {
            SourceModelRecord::IaeaGroundState {
                source,
                source_line,
                z,
                n,
                mass_number,
                symbol,
                stable,
                decay_modes,
                q_beta_minus_kev,
                extraction_date,
                ..
            } => {
                assert_eq!(source, "iaea-test");
                assert_eq!(*source_line, 2);
                assert_eq!(*z, 27);
                assert_eq!(*n, 33);
                assert_eq!(*mass_number, 60);
                assert_eq!(symbol, "Co");
                assert!(!stable);
                assert_eq!(decay_modes.len(), 3);
                assert_eq!(decay_modes[0].mode, "B-");
                assert_eq!(decay_modes[0].branch_percent, Some(100.0));
                assert_eq!(decay_modes[1].branch_percent, Some(0.5));
                assert_eq!(*q_beta_minus_kev, Some(2822.8058));
                assert_eq!(extraction_date, "2023-10-18");
            }
            _ => panic!("unexpected record kind"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn synthetic_nuclide(
        protons: u16,
        neutrons: u16,
        name: &str,
        half_life_seconds: Option<f64>,
        half_life_operator: Option<&str>,
        decay_modes: Vec<IaeaDecayMode>,
        q_beta_minus_kev: Option<f64>,
        q_ec_kev: Option<f64>,
    ) -> IaeaGroundStateNuclide {
        IaeaGroundStateNuclide {
            id: NuclideId::new(protons, neutrons),
            name: name.to_owned(),
            symbol: name.split('-').next().unwrap_or("X").to_owned(),
            mass_number: protons + neutrons,
            accuracy: AccuracyLabel::Unknown,
            half_life_text: half_life_seconds.map(|value| format!("{value}")),
            half_life_operator: half_life_operator.map(str::to_owned),
            half_life_unit: Some("s".to_owned()),
            half_life_seconds,
            stable: half_life_seconds.is_none(),
            decay_modes,
            q_beta_minus_kev,
            q_beta_minus_uncertainty_kev: None,
            q_beta_minus_neutron_kev: None,
            q_beta_minus_neutron_uncertainty_kev: None,
            q_alpha_kev: None,
            q_alpha_uncertainty_kev: None,
            q_ec_kev,
            q_ec_uncertainty_kev: None,
        }
    }

    fn synthetic_dataset(nuclides: Vec<IaeaGroundStateNuclide>) -> IaeaGroundStateDataset {
        let mut map = BTreeMap::new();
        let mut names = BTreeMap::new();
        for nuclide in nuclides {
            names.insert(nuclide.name.clone(), nuclide.id);
            map.insert(nuclide.id, nuclide);
        }
        IaeaGroundStateDataset {
            nuclides: map,
            names,
        }
    }

    fn decay_mode(mode: &str, percent: f64) -> IaeaDecayMode {
        IaeaDecayMode {
            mode: mode.to_owned(),
            branch_percent: Some(percent),
            uncertainty: None,
        }
    }

    fn synthetic_parent_chain(operator: Option<&str>) -> (IaeaGroundStateDataset, NuclideId) {
        let parent = NuclideId::new(27, 33);
        let dataset = synthetic_dataset(vec![
            synthetic_nuclide(
                27,
                33,
                "Co-60",
                Some(100.0),
                operator,
                vec![decay_mode("B-", 100.0), decay_mode("EC", 50.0)],
                Some(1000.0),
                None,
            ),
            synthetic_nuclide(28, 32, "Ni-60", None, None, Vec::new(), None, None),
            synthetic_nuclide(26, 34, "Fe-60", None, None, Vec::new(), None, None),
        ]);
        (dataset, parent)
    }

    #[test]
    fn warns_on_branch_sums_above_100_percent_and_labels_qualified_half_lives() {
        let (dataset, parent) = synthetic_parent_chain(Some("LT"));
        let (network, warnings) = dataset.build_decay_network(&[(parent, 1.0e6)]).unwrap();
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("sum to 150.000000% (>100%)")),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("`LT`") && warning.contains("[estimated]")),
            "{warnings:?}"
        );
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("Isomer") && warning.contains("ground states only")),
            "{warnings:?}"
        );
        let branches = &network.nuclide(parent).unwrap().branches;
        assert!((branches[0].fraction - 100.0 / 150.0).abs() < 1.0e-12);
        assert!((branches[1].fraction - 50.0 / 150.0).abs() < 1.0e-12);

        let data = dataset.get(parent).unwrap();
        assert_eq!(data.half_life_accuracy(), AccuracyLabel::Estimated);
        assert!(half_life_operator_is_estimated("LT"));
        assert!(half_life_operator_is_estimated("AP"));
        assert!(half_life_operator_is_estimated("GT"));
        assert!(half_life_operator_is_estimated("GE"));
        assert!(!half_life_operator_is_estimated(""));

        let exact = synthetic_parent_chain(None).0;
        assert_eq!(
            exact.get(parent).unwrap().half_life_accuracy(),
            AccuracyLabel::Unknown
        );
    }

    #[test]
    fn warns_on_branch_sums_below_100_percent_and_routes_missing_fraction_to_sink() {
        let parent = NuclideId::new(27, 33);
        let dataset = synthetic_dataset(vec![
            synthetic_nuclide(
                27,
                33,
                "Co-60",
                Some(100.0),
                None,
                vec![decay_mode("B-", 60.0)],
                Some(1000.0),
                None,
            ),
            synthetic_nuclide(28, 32, "Ni-60", None, None, Vec::new(), None, None),
        ]);
        let (network, warnings) = dataset.build_decay_network(&[(parent, 1.0e6)]).unwrap();
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("sum to 60.000000% (<100%)")),
            "{warnings:?}"
        );
        let fraction = network.nuclide(parent).unwrap().branches[0].fraction;
        assert!((fraction - 0.6).abs() < 1.0e-12);
        let state = network.solve(&[(parent, 1.0)], 0.0).unwrap();
        assert_eq!(state.sink_atoms(), 0.0);
        let state = network.solve(&[(parent, 1.0e6)], 100.0).unwrap();
        // Half-life is 100 s: half the parent decays; 40% of decays go to sink.
        let expected_sink = 0.5 * 1.0e6 * 0.4;
        assert!((state.sink_atoms() - expected_sink).abs() < 1.0e-3);
    }

    #[test]
    fn decay_heat_uses_mapped_q_and_reports_unaccounted_activity() {
        let (dataset, parent) = synthetic_parent_chain(None);
        let (network, _warnings) = dataset.build_decay_network(&[(parent, 1.0e6)]).unwrap();
        let state = network.solve(&[(parent, 1.0e6)], 0.0).unwrap();
        let heat = dataset.decay_heat(&network, &state).unwrap();
        let lambda = std::f64::consts::LN_2 / 100.0;
        let activity = lambda * 1.0e6;
        let expected_heat = activity * (100.0 / 150.0) * 1000.0 * 1.602_176_634e-16;
        assert!((heat.total_heat_watts - expected_heat).abs() / expected_heat < 1.0e-12);
        assert!((heat.total_activity_bq - activity).abs() / activity < 1.0e-12);
        assert!((heat.mapped_activity_bq / activity - 2.0 / 3.0).abs() < 1.0e-12);
        assert!((heat.unaccounted_activity_bq / activity - 1.0 / 3.0).abs() < 1.0e-12);
        assert_eq!(heat.accuracy, AccuracyLabel::Unknown);
        assert!(heat.assumptions.contains("Q-value estimate"));
        assert!(heat.assumptions.contains("B- -> qbm"));
    }

    #[test]
    fn audit_runs_every_nuclide_and_collects_all_errors() {
        let mut bad = synthetic_nuclide(
            99,
            1,
            "Bad-100",
            None,
            None,
            vec![decay_mode("B-", 100.0)],
            None,
            None,
        );
        bad.stable = false;
        let dataset = synthetic_dataset(vec![
            synthetic_nuclide(
                27,
                33,
                "Good-60",
                Some(100.0),
                None,
                vec![decay_mode("B-", 100.0)],
                Some(1000.0),
                None,
            ),
            synthetic_nuclide(28, 32, "Stable-60", None, None, Vec::new(), None, None),
            // Unstable without half-life: build must fail with an error.
            bad,
        ]);
        let report = run_iaea_decay_audit(&dataset, 1.0e6).unwrap();
        assert_eq!(report.total_nuclides, 3);
        assert_eq!(report.passed_nuclides, 2);
        assert_eq!(report.failed_nuclides, 1);
        assert_eq!(report.build_failures, 1);
        assert_eq!(report.total_solves, 8);
        assert_eq!(report.failed_solves, 0);
        assert_eq!(report.time_spans, ["1 µs", "1 s", "1 year", "1e10 years"]);
        assert_eq!(report.span_summaries.len(), 4);
        assert!(
            report
                .span_summaries
                .iter()
                .all(|span| span.solve_attempts == 2 && span.solve_failures == 0)
        );
        assert_eq!(report.errors.len(), 1);
        assert_eq!(report.errors[0].nuclide, "Bad-100");
        assert_eq!(report.errors[0].stage, "build_decay_network");
        assert_eq!(report.errors[0].time_span, None);
        assert!(report.errors[0].error.contains("half-life"));
    }

    #[test]
    fn rejects_wrong_column_count_and_missing_header() {
        let error = parse_iaea_ground_states(b"z,n\n1,0\n", "s").unwrap_err();
        assert!(error.to_string().contains("missing column"));
        let header = "z,n,symbol,energy,jp,half_life,operator_hl,unc_hl,unit_hl,half_life_sec,unc_hls,decay_1,decay_1_%,unc_1,decay_2,decay_2_%,unc_2,decay_3,decay_3_%,unc_3,qbm,unc_qb,qbm_n,unc_qbmn,qa,unc_qa,qec,unc_qec,ENSDFpublicationcut-off,ENSDFauthors,Extraction_date\n";
        let error =
            parse_iaea_ground_states(format!("{header}1,0,H\n").as_bytes(), "s").unwrap_err();
        assert!(error.to_string().contains("CSV fields"));
    }
}
