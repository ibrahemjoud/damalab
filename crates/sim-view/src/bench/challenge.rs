//! Data-driven challenges and scoring against real solver results.

use std::sync::Arc;

use serde::Deserialize;

use super::data::GameData;
use super::protocol::EngineInput;
use super::scene::AccuracyBadge;
use super::session::LabSetup;

/// Challenge target kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeKind {
    /// pH must lie in a target interval.
    PhRange,
    /// AgCl precipitation fraction and chloride-excess constraint.
    AgCl,
    /// Calcite yield plus a reported pH reading.
    CalciteReport,
    /// Total gas pressure within a fraction of target.
    GasPressure,
}

/// One challenge definition from `data/game/challenges.toml`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChallengeDef {
    /// Stable id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Brief for the player.
    pub brief: String,
    /// Target kind key.
    pub kind: String,
    /// Initial vessel id.
    pub vessel: String,
    /// Initial liquid volume in millilitres.
    pub initial_fill_ml: f64,
    /// Initial neutral reagent additions (formula, moles).
    #[serde(default)]
    pub initial_reagents: Vec<InitialReagent>,
    /// Available reagent bottle ids.
    #[serde(default)]
    pub available_bottles: Vec<String>,
    /// Available tool keys.
    #[serde(default)]
    pub available_tools: Vec<String>,
    /// Optional curated indicator id shown as an illustrative endpoint test.
    #[serde(default)]
    pub indicator: Option<String>,
    /// Target minimum pH.
    #[serde(default)]
    pub target_min_ph: Option<f64>,
    /// Target maximum pH.
    #[serde(default)]
    pub target_max_ph: Option<f64>,
    /// pH error for three stars.
    #[serde(default)]
    pub star_3_error_ph: Option<f64>,
    /// pH error for two stars.
    #[serde(default)]
    pub star_2_error_ph: Option<f64>,
    /// Minimum Ag precipitation fraction to pass.
    #[serde(default)]
    pub min_ag_precip_fraction: Option<f64>,
    /// Maximum excess chloride fraction.
    #[serde(default)]
    pub max_excess_chloride_fraction: Option<f64>,
    /// Two-star Ag precipitation threshold.
    #[serde(default)]
    pub star_2_ag_precip_fraction: Option<f64>,
    /// Three-star Ag precipitation threshold.
    #[serde(default)]
    pub star_3_ag_precip_fraction: Option<f64>,
    /// Minimum calcite yield to pass.
    #[serde(default)]
    pub min_calcite_fraction: Option<f64>,
    /// Two-star calcite yield.
    #[serde(default)]
    pub star_2_calcite_fraction: Option<f64>,
    /// Three-star calcite yield.
    #[serde(default)]
    pub star_3_calcite_fraction: Option<f64>,
    /// Target pressure in pascal.
    #[serde(default)]
    pub target_pressure_pa: Option<f64>,
    /// Pass tolerance as a fraction of target.
    #[serde(default)]
    pub tolerance_fraction: Option<f64>,
    /// Two-star pressure error fraction.
    #[serde(default)]
    pub star_2_fraction: Option<f64>,
    /// Three-star pressure error fraction.
    #[serde(default)]
    pub star_3_fraction: Option<f64>,
    /// Author note.
    #[serde(default)]
    pub note: String,
}

/// Initial reagent amount in a challenge setup.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct InitialReagent {
    /// Neutral formula.
    pub formula: String,
    /// Amount in moles.
    pub moles: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChallengesFile {
    schema_version: u32,
    set_by: String,
    note: String,
    challenge: Vec<ChallengeDef>,
}

/// All validated challenges.
#[derive(Debug, Clone, PartialEq)]
pub struct ChallengeSet {
    /// Author of the game rules.
    pub set_by: String,
    /// Challenges in display order.
    pub challenges: Vec<ChallengeDef>,
}

impl ChallengeSet {
    /// Parse embedded challenge definitions.
    pub fn load_embedded(data: &GameData) -> Result<Self, String> {
        Self::parse(include_str!("../../../../data/game/challenges.toml"), data)
    }

    /// Parse and validate challenge TOML.
    pub fn parse(toml_text: &str, data: &GameData) -> Result<Self, String> {
        let file: ChallengesFile =
            toml::from_str(toml_text).map_err(|error| format!("challenges.toml: {error}"))?;
        if file.schema_version != 1 {
            return Err(format!(
                "challenges.toml: unsupported schema_version {}",
                file.schema_version
            ));
        }
        if file.set_by.trim().is_empty() || file.note.trim().is_empty() {
            return Err("challenges.toml: set_by and note must not be empty".to_owned());
        }
        let mut ids = std::collections::BTreeSet::new();
        for def in &file.challenge {
            validate_challenge(def, data, &mut ids)?;
        }
        Ok(Self {
            set_by: file.set_by,
            challenges: file.challenge,
        })
    }
}

fn validate_challenge(
    def: &ChallengeDef,
    data: &GameData,
    ids: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let prefix = format!("challenges.toml `{}`", def.id);
    if def.id.trim().is_empty() || !ids.insert(def.id.clone()) {
        return Err(format!("{prefix}: duplicate or empty id"));
    }
    if def.title.trim().is_empty() || def.brief.trim().is_empty() {
        return Err(format!("{prefix}: title and brief must not be empty"));
    }
    let vessel = data
        .vessel(&def.vessel)
        .ok_or_else(|| format!("{prefix}: unknown vessel `{}`", def.vessel))?;
    if !def.initial_fill_ml.is_finite()
        || def.initial_fill_ml < 0.0
        || def.initial_fill_ml > vessel.capacity_ml + 1.0e-9
    {
        return Err(format!("{prefix}: initial fill does not fit vessel"));
    }
    for reagent in &def.initial_reagents {
        if reagent.formula.trim().is_empty() || !reagent.moles.is_finite() || reagent.moles < 0.0 {
            return Err(format!("{prefix}: invalid initial reagent"));
        }
    }
    for bottle_id in &def.available_bottles {
        if data.bottle(bottle_id).is_none() {
            return Err(format!("{prefix}: unknown bottle `{bottle_id}`"));
        }
    }
    let check_tools = [
        "ph_probe",
        "thermometer",
        "burette",
        "pipettes",
        "solids",
        "hotplate",
        "stirrer",
        "gas_valve",
        "waste",
    ];
    for tool in &def.available_tools {
        if !check_tools.contains(&tool.as_str()) {
            return Err(format!("{prefix}: unknown tool `{tool}`"));
        }
    }
    if let Some(indicator) = &def.indicator
        && (indicator.trim().is_empty()
            || crate::bench::indicator::indicator_record(indicator).is_none())
    {
        return Err(format!(
            "{prefix}: unknown or empty indicator `{indicator}`"
        ));
    }
    match def.kind.as_str() {
        "ph_range" => {
            let min = def
                .target_min_ph
                .ok_or_else(|| format!("{prefix}: missing target_min_ph"))?;
            let max = def
                .target_max_ph
                .ok_or_else(|| format!("{prefix}: missing target_max_ph"))?;
            let s2 = def
                .star_2_error_ph
                .ok_or_else(|| format!("{prefix}: missing star_2_error_ph"))?;
            let s3 = def
                .star_3_error_ph
                .ok_or_else(|| format!("{prefix}: missing star_3_error_ph"))?;
            if !min.is_finite() || !max.is_finite() || min >= max || s2 < 0.0 || s3 < 0.0 {
                return Err(format!("{prefix}: invalid pH range/star errors"));
            }
        }
        "agcl" => {
            for (name, value) in [
                ("min_ag_precip_fraction", def.min_ag_precip_fraction),
                (
                    "max_excess_chloride_fraction",
                    def.max_excess_chloride_fraction,
                ),
                ("star_2_ag_precip_fraction", def.star_2_ag_precip_fraction),
                ("star_3_ag_precip_fraction", def.star_3_ag_precip_fraction),
            ] {
                if !value.is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(&v)) {
                    return Err(format!("{prefix}: missing/invalid {name}"));
                }
            }
        }
        "calcite_report" => {
            for (name, value) in [
                ("min_calcite_fraction", def.min_calcite_fraction),
                ("star_2_calcite_fraction", def.star_2_calcite_fraction),
                ("star_3_calcite_fraction", def.star_3_calcite_fraction),
            ] {
                if !value.is_some_and(|v| v.is_finite() && (0.0..=1.0).contains(&v)) {
                    return Err(format!("{prefix}: missing/invalid {name}"));
                }
            }
        }
        "gas_pressure" => {
            for (name, value) in [
                ("target_pressure_pa", def.target_pressure_pa),
                ("tolerance_fraction", def.tolerance_fraction),
                ("star_2_fraction", def.star_2_fraction),
                ("star_3_fraction", def.star_3_fraction),
            ] {
                if !value.is_some_and(|v| v.is_finite() && v > 0.0) {
                    return Err(format!("{prefix}: missing/invalid {name}"));
                }
            }
        }
        other => return Err(format!("{prefix}: unknown kind `{other}`")),
    }
    Ok(())
}

impl ChallengeDef {
    /// Parsed target kind.
    #[must_use]
    pub fn kind(&self) -> ChallengeKind {
        match self.kind.as_str() {
            "agcl" => ChallengeKind::AgCl,
            "calcite_report" => ChallengeKind::CalciteReport,
            "gas_pressure" => ChallengeKind::GasPressure,
            _ => ChallengeKind::PhRange,
        }
    }

    /// Initial setup for this challenge.
    pub fn setup(&self, data: &GameData) -> Result<LabSetup, String> {
        LabSetup::with_load(
            data,
            &self.vessel,
            self.initial_fill_ml,
            self.initial_reagents
                .iter()
                .map(|reagent| (reagent.formula.clone(), reagent.moles))
                .collect(),
            Vec::new(),
        )
    }

    /// Whether a tool is available in this challenge.
    #[must_use]
    pub fn tool_available(&self, tool: &str) -> bool {
        self.available_tools.iter().any(|item| item == tool)
    }

    /// Whether a bottle is available in this challenge.
    #[must_use]
    pub fn bottle_available(&self, bottle_id: &str) -> bool {
        self.available_bottles.iter().any(|item| item == bottle_id)
    }
}

/// One real-number row behind a challenge score.
#[derive(Debug, Clone, PartialEq)]
pub struct ScoreRow {
    /// Quantity name.
    pub label: String,
    /// Actual value text.
    pub actual: String,
    /// Accuracy badge for the actual value.
    pub actual_badge: AccuracyBadge,
    /// Target/rule text.
    pub target: String,
}

/// Challenge evaluation from one real engine state.
#[derive(Debug, Clone, PartialEq)]
pub struct ChallengeEvaluation {
    /// Pass/fail against target constraints.
    pub passed: bool,
    /// Star rating 0..=3.
    pub stars: u8,
    /// One-line summary with actual numbers.
    pub headline: String,
    /// Real numbers behind the score.
    pub rows: Vec<ScoreRow>,
}

fn formula_moles(input: &EngineInput, formula: &str) -> f64 {
    input
        .additions
        .iter()
        .filter(|addition| addition.formula == formula)
        .map(|addition| addition.amount_mol)
        .sum()
}

fn phase_moles(science: &super::protocol::EngineScience, phase_id: &str) -> f64 {
    science
        .phases
        .iter()
        .find(|phase| phase.id == phase_id)
        .map_or(0.0, |phase| phase.final_amount_mol)
}

/// Score a final engine state against a challenge. `reported_ph` is `Some`
/// only after the player explicitly records the probe pH for a calcite
/// challenge; other targets ignore it.
pub fn evaluate_challenge(
    def: &ChallengeDef,
    input: &EngineInput,
    science: &super::protocol::EngineScience,
    reported_ph: Option<f64>,
) -> ChallengeEvaluation {
    let badge = AccuracyBadge::from_engine(&science.accuracy);
    match def.kind() {
        ChallengeKind::PhRange => {
            let min = def.target_min_ph.unwrap_or(7.0);
            let max = def.target_max_ph.unwrap_or(7.0);
            let mid = 0.5 * (min + max);
            let s2 = def.star_2_error_ph.unwrap_or(max - mid);
            let s3 = def.star_3_error_ph.unwrap_or(s2);
            let Some(ph) = science.ph else {
                return ChallengeEvaluation {
                    passed: false,
                    stars: 0,
                    headline: "pH unavailable in this model.".to_owned(),
                    rows: vec![ScoreRow {
                        label: "pH".to_owned(),
                        actual: "unavailable".to_owned(),
                        actual_badge: AccuracyBadge::Unknown,
                        target: format!("{min:.2} to {max:.2}"),
                    }],
                };
            };
            let error = (ph - mid).abs();
            let passed = ph >= min && ph <= max;
            let stars = if !passed {
                0
            } else if error <= s3 {
                3
            } else if error <= s2 {
                2
            } else {
                1
            };
            let headline = if passed {
                format!("{stars}/3 stars — pH {ph:.4} is within {min:.2}–{max:.2}.")
            } else {
                format!(
                    "Not yet — pH {ph:.4} is outside the target {min:.2}–{max:.2} (midpoint {mid:.2})."
                )
            };
            ChallengeEvaluation {
                passed,
                stars,
                headline,
                rows: vec![ScoreRow {
                    label: "pH".to_owned(),
                    actual: format!("{ph:.4}"),
                    actual_badge: badge,
                    target: format!("{min:.2}–{max:.2} (3★ |pH−{mid:.2}| ≤ {s3:.2}, 2★ ≤ {s2:.2})"),
                }],
            }
        }
        ChallengeKind::AgCl => {
            let min_precip = def.min_ag_precip_fraction.unwrap_or(0.90);
            let max_excess = def.max_excess_chloride_fraction.unwrap_or(0.05);
            let s2 = def.star_2_ag_precip_fraction.unwrap_or(min_precip);
            let s3 = def.star_3_ag_precip_fraction.unwrap_or(s2);
            let ag_initial = formula_moles(input, "AgNO3");
            let cl_added = formula_moles(input, "NaCl");
            let agcl = phase_moles(science, "cerargyrite");
            let (fraction, excess) = if ag_initial > 0.0 {
                (
                    agcl / ag_initial,
                    ((cl_added - ag_initial).max(0.0)) / ag_initial,
                )
            } else {
                (0.0, 1.0)
            };
            let passed = fraction >= min_precip && excess <= max_excess;
            let stars = if !passed {
                0
            } else if fraction >= s3 {
                3
            } else if fraction >= s2 {
                2
            } else {
                1
            };
            let headline = if passed {
                format!(
                    "{stars}/3 stars — {:.1}% Ag precipitated as AgCl; excess chloride {:.2}%.",
                    fraction * 100.0,
                    excess * 100.0
                )
            } else if excess > max_excess {
                format!(
                    "Not yet — excess chloride {:.2}% exceeds {:.0}% (Ag precipitated {:.1}%).",
                    excess * 100.0,
                    max_excess * 100.0,
                    fraction * 100.0
                )
            } else {
                format!(
                    "Not yet — {:.1}% Ag precipitated; target at least {:.0}% (excess chloride {:.2}%).",
                    fraction * 100.0,
                    min_precip * 100.0,
                    excess * 100.0
                )
            };
            ChallengeEvaluation {
                passed,
                stars,
                headline,
                rows: vec![
                    ScoreRow {
                        label: "Ag in AgCl".to_owned(),
                        actual: format!("{:.2}% ({:.7} mol AgCl)", fraction * 100.0, agcl),
                        actual_badge: badge,
                        target: format!(
                            "≥ {:.0}% (2★ ≥ {:.0}%, 3★ ≥ {:.0}%)",
                            min_precip * 100.0,
                            s2 * 100.0,
                            s3 * 100.0
                        ),
                    },
                    ScoreRow {
                        label: "Excess chloride".to_owned(),
                        actual: format!("{:.2}%", excess * 100.0),
                        actual_badge: AccuracyBadge::from_engine(&science.accuracy),
                        target: format!("≤ {:.0}% of initial Ag", max_excess * 100.0),
                    },
                ],
            }
        }
        ChallengeKind::CalciteReport => {
            let min_yield = def.min_calcite_fraction.unwrap_or(0.90);
            let s2 = def.star_2_calcite_fraction.unwrap_or(min_yield);
            let s3 = def.star_3_calcite_fraction.unwrap_or(s2);
            let ca_initial = formula_moles(input, "CaCl2");
            let calcite = phase_moles(science, "calcite");
            let yield_fraction = if ca_initial > 0.0 {
                calcite / ca_initial
            } else {
                0.0
            };
            let yield_pass = yield_fraction >= min_yield;
            let reported = reported_ph.filter(|ph| ph.is_finite());
            let passed = yield_pass && reported.is_some();
            let stars = if !passed {
                0
            } else if yield_fraction >= s3 {
                3
            } else if yield_fraction >= s2 {
                2
            } else {
                1
            };
            let ph_text = match (reported, science.ph) {
                (Some(ph), _) => format!("{ph:.4} (recorded)"),
                (None, Some(ph)) => format!("{ph:.4} (probe reading not recorded)"),
                (None, None) => "unavailable".to_owned(),
            };
            let headline = if passed {
                format!(
                    "{stars}/3 stars — {:.1}% Ca as calcite; reported pH {:.4}.",
                    yield_fraction * 100.0,
                    reported.unwrap_or(0.0)
                )
            } else if !yield_pass {
                format!(
                    "Not yet — {:.1}% Ca as calcite; target at least {:.0}%. Read pH with the probe and submit.",
                    yield_fraction * 100.0,
                    min_yield * 100.0
                )
            } else {
                "Calcite target met. Insert the pH probe and tap Submit to report the computed pH."
                    .to_owned()
            };
            ChallengeEvaluation {
                passed,
                stars,
                headline,
                rows: vec![
                    ScoreRow {
                        label: "Ca as calcite".to_owned(),
                        actual: format!(
                            "{:.2}% ({:.7} mol calcite)",
                            yield_fraction * 100.0,
                            calcite
                        ),
                        actual_badge: badge,
                        target: format!(
                            "≥ {:.0}% (2★ ≥ {:.0}%, 3★ ≥ {:.0}%)",
                            min_yield * 100.0,
                            s2 * 100.0,
                            s3 * 100.0
                        ),
                    },
                    ScoreRow {
                        label: "Reported pH".to_owned(),
                        actual: ph_text,
                        actual_badge: if reported.is_some() {
                            badge
                        } else {
                            AccuracyBadge::Unknown
                        },
                        target: "Record the pH shown by the immersed probe when submitting"
                            .to_owned(),
                    },
                ],
            }
        }
        ChallengeKind::GasPressure => {
            let target = def.target_pressure_pa.unwrap_or(100_000.0);
            let tolerance = def.tolerance_fraction.unwrap_or(0.02);
            let s2 = def.star_2_fraction.unwrap_or(tolerance);
            let s3 = def.star_3_fraction.unwrap_or(s2);
            let Some(pressure) = science.gas_phase.as_ref().map(|gas| gas.total_pressure_pa) else {
                return ChallengeEvaluation {
                    passed: false,
                    stars: 0,
                    headline: "Not yet — there is no computed gas phase; hold the CO2 valve."
                        .to_owned(),
                    rows: vec![ScoreRow {
                        label: "Total pressure".to_owned(),
                        actual: "no gas phase".to_owned(),
                        actual_badge: AccuracyBadge::Unknown,
                        target: format!(
                            "{:.0} Pa ± {:.1}% (2★ ±{:.1}%, 3★ ±{:.2}%)",
                            target,
                            tolerance * 100.0,
                            s2 * 100.0,
                            s3 * 100.0
                        ),
                    }],
                };
            };
            let error_fraction = (pressure - target).abs() / target;
            let passed = error_fraction <= tolerance;
            let stars = if !passed {
                0
            } else if error_fraction <= s3 {
                3
            } else if error_fraction <= s2 {
                2
            } else {
                1
            };
            let headline = if passed {
                format!(
                    "{stars}/3 stars — {:.0} Pa is {:.2}% from {:.0} Pa.",
                    pressure,
                    error_fraction * 100.0,
                    target
                )
            } else {
                format!(
                    "Not yet — {:.0} Pa is {:.2}% from {:.0} Pa; tolerance ±{:.1}%.",
                    pressure,
                    error_fraction * 100.0,
                    target,
                    tolerance * 100.0
                )
            };
            ChallengeEvaluation {
                passed,
                stars,
                headline,
                rows: vec![ScoreRow {
                    label: "Total pressure".to_owned(),
                    actual: format!("{pressure:.1} Pa ({:.4} bar)", pressure / 100_000.0),
                    actual_badge: badge,
                    target: format!(
                        "{target:.0} Pa ± {:.1}% (2★ ±{:.1}%, 3★ ±{:.2}%)",
                        tolerance * 100.0,
                        s2 * 100.0,
                        s3 * 100.0
                    ),
                }],
            }
        }
    }
}

/// Initial engine input for a challenge setup.
pub fn challenge_initial_input(data: &GameData, def: &ChallengeDef) -> Result<EngineInput, String> {
    let setup = def.setup(data)?;
    super::session::engine_input_for_setup(data, &setup)
}

/// Empty-state default for UI initialization.
#[must_use]
pub fn empty_evaluation() -> ChallengeEvaluation {
    ChallengeEvaluation {
        passed: false,
        stars: 0,
        headline: "Waiting for the solver.".to_owned(),
        rows: Vec::new(),
    }
}

/// Helper for creating a challenge timeline in tests and UI.
pub fn build_challenge_timeline(
    data: &GameData,
    engine: &super::solver::SolverEngine,
    def: &ChallengeDef,
) -> Result<super::session::LabTimeline, String> {
    let setup = def.setup(data)?;
    let bottle_checks = engine.check_bottles(data);
    let solid_checks = engine.check_solids(data);
    super::session::LabTimeline::with_setup(
        Arc::new(data.clone()),
        bottle_checks,
        solid_checks,
        setup,
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::data::GAME_PACK_KEY;
    use crate::bench::protocol::EngineJob;
    use crate::bench::session::LabCommand;
    use crate::bench::solver::{SolverEngine, run_job};

    fn solve(
        engine: &SolverEngine,
        timeline: &super::super::session::LabTimeline,
    ) -> super::super::protocol::EngineScience {
        run_job(
            engine,
            &EngineJob {
                seq: 0,
                pack_key: GAME_PACK_KEY.to_owned(),
                input: timeline.current_input().clone(),
                check_bottles: false,
            },
        )
        .result
        .unwrap()
    }

    fn setup(
        id: &str,
    ) -> (
        GameData,
        ChallengeDef,
        SolverEngine,
        super::super::session::LabTimeline,
    ) {
        let data = GameData::load_embedded().unwrap();
        let set = ChallengeSet::load_embedded(&data).unwrap();
        let def = set
            .challenges
            .iter()
            .find(|challenge| challenge.id == id)
            .unwrap()
            .clone();
        let engine = SolverEngine::load_embedded().unwrap();
        let timeline = build_challenge_timeline(&data, &engine, &def).unwrap();
        (data, def, engine, timeline)
    }

    #[test]
    fn all_six_challenges_load_with_expected_kinds() {
        let data = GameData::load_embedded().unwrap();
        let set = ChallengeSet::load_embedded(&data).unwrap();
        assert_eq!(set.challenges.len(), 6);
        let kinds: Vec<_> = set.challenges.iter().map(ChallengeDef::kind).collect();
        assert_eq!(
            kinds,
            vec![
                ChallengeKind::PhRange,
                ChallengeKind::PhRange,
                ChallengeKind::PhRange,
                ChallengeKind::AgCl,
                ChallengeKind::CalciteReport,
                ChallengeKind::GasPressure
            ]
        );
        for def in &set.challenges {
            assert!(def.tool_available("ph_probe"));
        }
        let indicator_challenge = set
            .challenges
            .iter()
            .find(|challenge| challenge.id == "phenolphthalein_endpoint")
            .unwrap();
        assert_eq!(
            indicator_challenge.indicator.as_deref(),
            Some("phenolphthalein")
        );
    }

    #[test]
    fn phenolphthalein_challenge_uses_real_ph_and_indicator_record() {
        let (_data, def, engine, mut timeline) = setup("phenolphthalein_endpoint");
        for _ in 0..203 {
            timeline
                .append(LabCommand::BuretteDrop {
                    bottle_id: "naoh_0_01".to_owned(),
                    volume_ml: 0.05,
                })
                .unwrap();
        }
        let after = solve(&engine, &timeline);
        let ph = after.ph.unwrap();
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
        assert!(evaluation.passed, "pH={ph} {}", evaluation.headline);
        assert_eq!(evaluation.stars, 3, "{}", evaluation.headline);
        let visual = crate::bench::indicator::phenolphthalein_visual(ph).unwrap();
        assert!(visual.in_transition, "pH={ph} visual={}", visual.label);
        assert!(visual.illustrative);
    }

    #[test]
    fn challenge_a_exact_ten_ml_of_one_molar_naoh_reaches_neutral_ph() {
        let (_data, def, engine, mut timeline) = setup("neutralise_hcl");
        let before = solve(&engine, &timeline);
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &before, None);
        assert!(!evaluation.passed);
        for _ in 0..200 {
            timeline
                .append(LabCommand::BuretteDrop {
                    bottle_id: "naoh_1_0".to_owned(),
                    volume_ml: 0.05,
                })
                .unwrap();
        }
        let after = solve(&engine, &timeline);
        let ph = after.ph.unwrap();
        assert!((ph - 7.0).abs() <= 0.05, "pH after 10 mL 1 M NaOH = {ph}");
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
        assert!(evaluation.passed, "{}", evaluation.headline);
        assert_eq!(evaluation.stars, 3, "{}", evaluation.headline);
        assert!(!evaluation.rows[0].actual.contains("pH"));
        assert_eq!(evaluation.rows[0].actual_badge, AccuracyBadge::Calculated);
    }

    #[test]
    fn challenge_a_one_drop_more_or_less_fails() {
        for drops in [199_u32, 201] {
            let (_data, def, engine, mut timeline) = setup("neutralise_hcl");
            for _ in 0..drops {
                timeline
                    .append(LabCommand::BuretteDrop {
                        bottle_id: "naoh_1_0".to_owned(),
                        volume_ml: 0.05,
                    })
                    .unwrap();
            }
            let after = solve(&engine, &timeline);
            let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
            assert!(!evaluation.passed, "drops={drops} pH={:?}", after.ph);
            assert_eq!(evaluation.stars, 0);
        }
    }

    #[test]
    fn challenge_b_half_equivalence_reaches_acetate_buffer_ph() {
        let (_data, def, engine, mut timeline) = setup("acetate_buffer");
        for _ in 0..100 {
            timeline
                .append(LabCommand::BuretteDrop {
                    bottle_id: "naoh_1_0".to_owned(),
                    volume_ml: 0.05,
                })
                .unwrap();
        }
        let after = solve(&engine, &timeline);
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
        assert!(evaluation.passed, "{}", evaluation.headline);
        assert!(evaluation.stars >= 2, "{}", evaluation.headline);
        let ph = after.ph.unwrap();
        assert!((ph - 4.7).abs() <= 0.1, "pH {ph}");
    }

    #[test]
    fn challenge_c_agcl_titration_passes_and_reports_real_numbers() {
        let (_data, def, engine, mut timeline) = setup("silver_chloride");
        for _ in 0..200 {
            timeline
                .append(LabCommand::BuretteDrop {
                    bottle_id: "nacl_0_01".to_owned(),
                    volume_ml: 0.05,
                })
                .unwrap();
        }
        let after = solve(&engine, &timeline);
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
        assert!(evaluation.passed, "{}", evaluation.headline);
        assert_eq!(evaluation.stars, 3, "{}", evaluation.headline);
        assert_eq!(evaluation.rows.len(), 2);
        assert!(evaluation.rows[0].actual.contains("AgCl"));
        // Way too much chloride must fail even though precipitation is high.
        timeline
            .append(LabCommand::Pour {
                bottle_id: "nacl_0_01".to_owned(),
                volume_ml: 1.0,
            })
            .unwrap();
        let excess = solve(&engine, &timeline);
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &excess, None);
        assert!(!evaluation.passed, "{}", evaluation.headline);
        assert!(evaluation.headline.contains("excess chloride"));
    }

    #[test]
    fn challenge_d_calcite_yield_needs_a_recorded_probe_ph() {
        let (_data, def, engine, mut timeline) = setup("calcite_precipitation");
        timeline
            .append(LabCommand::Pour {
                bottle_id: "na2co3_0_1".to_owned(),
                volume_ml: 50.0,
            })
            .unwrap();
        let after = solve(&engine, &timeline);
        let unreported = evaluate_challenge(&def, timeline.current_input(), &after, None);
        assert!(!unreported.passed);
        assert!(unreported.headline.contains("Submit") || unreported.headline.contains("pH"));
        let ph = after.ph.unwrap();
        let reported = evaluate_challenge(&def, timeline.current_input(), &after, Some(ph));
        assert!(reported.passed, "{}", reported.headline);
        assert!(reported.stars >= 2, "{}", reported.headline);
        assert!(reported.rows[1].actual.contains("recorded"));
        assert!(reported.headline.contains("reported pH"));
    }

    #[test]
    fn challenge_e_scripted_co2_addition_reaches_pressure_target() {
        let (data, def, engine, mut timeline) = setup("co2_pressure");
        let before = solve(&engine, &timeline);
        assert!(
            before.total_gas_mol() < 1.0e-6,
            "{}",
            before.total_gas_mol()
        );
        // Derive the valve increment from the same game data the UI uses:
        // 0.01 mol/s * 0.1 s = 0.001 mol per fixed simulation step.
        let step_mol = data.flow.gas_valve_flow_mol_per_s * data.sim.fixed_step_s();
        assert!((step_mol - 0.001).abs() <= 1.0e-15, "{step_mol}");
        let mut steps = 0;
        loop {
            let after = solve(&engine, &timeline);
            let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
            if evaluation.passed || steps >= 200 {
                assert!(evaluation.passed, "{}", evaluation.headline);
                assert!(evaluation.stars >= 1, "{}", evaluation.headline);
                let pressure = after.gas_phase.unwrap().total_pressure_pa;
                assert!((pressure - 200_000.0).abs() / 200_000.0 <= 0.02);
                break;
            }
            timeline
                .append(LabCommand::AddGas {
                    gas_id: data.gas_valve_id.clone(),
                    amount_mol: step_mol,
                })
                .unwrap();
            steps += 1;
        }
        // First pass is reached at the UI-derived 0.001 mol step count
        // (73 steps = 0.073 mol, ~197535 Pa, 1 star). One more fixed step
        // (74 steps = 0.074 mol, ~200242 Pa) reaches the 3-star tier.
        assert_eq!(steps, 73);
        timeline
            .append(LabCommand::AddGas {
                gas_id: data.gas_valve_id.clone(),
                amount_mol: step_mol,
            })
            .unwrap();
        let after = solve(&engine, &timeline);
        let evaluation = evaluate_challenge(&def, timeline.current_input(), &after, None);
        assert!(evaluation.passed, "{}", evaluation.headline);
        assert_eq!(evaluation.stars, 3, "{}", evaluation.headline);
        let pressure = after.gas_phase.unwrap().total_pressure_pa;
        assert!((pressure - 200_000.0).abs() / 200_000.0 <= 0.02);
    }
}
