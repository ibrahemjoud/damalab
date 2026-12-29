//! Decay scenario files, IAEA ground-state adapter, and report formatting.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sim_core::decay::{DecayNetwork, DecayState, NuclideId};
use sim_data::{
    DataPack, Dimension, IaeaDecayAuditReport, IaeaDecayHeatEstimate, IaeaGroundStateDataset, Unit,
    validate_pack,
};

/// Decay scenario file schema version.
pub const DECAY_SCENARIO_SCHEMA_VERSION: u32 = 1;

/// A decay scenario: initial ground-state nuclide atoms and observation times.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecayScenario {
    /// Schema version; must equal [`DECAY_SCENARIO_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Initial atom inventories.
    pub initial: Vec<InitialNuclide>,
    /// Observation times.
    pub times: Vec<ScenarioTime>,
}

/// One initial nuclide inventory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialNuclide {
    /// Nuclide name as `Symbol-MassNumber` (for example `Co-60`, `U-238`).
    pub nuclide: String,
    /// Number of atoms (non-negative finite).
    pub atoms: f64,
}

/// One observation time with a time unit symbol.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioTime {
    /// Numeric time value.
    pub value: f64,
    /// Time unit symbol (for example `s`, `min`, `h`, `d`, `yr`).
    pub unit: Unit,
}

/// Result for one observation time.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeResult {
    /// Observation time in seconds.
    pub time_seconds: f64,
    /// Solver state at this time.
    pub state: DecayState,
    /// Q-based decay-heat estimate for this state (partial when unaccounted
    /// activity is non-zero).
    pub heat: IaeaDecayHeatEstimate,
}

/// Complete result of running a decay scenario.
#[derive(Debug, Clone, PartialEq)]
pub struct DecayRun {
    /// Validated decay network built from the IAEA pack.
    pub network: DecayNetwork,
    /// Initial inventory in core ids.
    pub initial: Vec<(NuclideId, f64)>,
    /// Results in scenario time order.
    pub times: Vec<TimeResult>,
    /// Non-fatal data/adaptation warnings.
    pub warnings: Vec<String>,
}

/// Parse a decay scenario from TOML text.
pub fn parse_scenario_toml(input: &str) -> Result<DecayScenario, String> {
    toml::from_str(input).map_err(|error| format!("scenario TOML parse error: {error}"))
}

/// Parse a decay scenario from JSON text.
pub fn parse_scenario_json(input: &str) -> Result<DecayScenario, String> {
    serde_json::from_str(input).map_err(|error| format!("scenario JSON parse error: {error}"))
}

/// Run a decay scenario against a validated generated IAEA ground-state pack.
pub fn run_decay_scenario(scenario: &DecayScenario, pack: &DataPack) -> Result<DecayRun, String> {
    let validation = validate_pack(pack);
    if !validation.is_ok() {
        return Err(format!(
            "decay database pack failed validation:\n{validation}"
        ));
    }
    if scenario.schema_version != DECAY_SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "unsupported decay scenario schema version {}; expected {}",
            scenario.schema_version, DECAY_SCENARIO_SCHEMA_VERSION
        ));
    }
    if scenario.initial.is_empty() {
        return Err("decay scenario must declare at least one initial nuclide".to_owned());
    }
    if scenario.times.is_empty() {
        return Err("decay scenario must declare at least one observation time".to_owned());
    }

    let dataset = IaeaGroundStateDataset::from_pack(pack)?;
    let mut initial = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in &scenario.initial {
        if !entry.atoms.is_finite() || entry.atoms < 0.0 {
            return Err(format!(
                "initial atoms for `{}` must be finite and non-negative",
                entry.nuclide
            ));
        }
        let nuclide = dataset.find_by_name(&entry.nuclide).ok_or_else(|| {
            format!(
                "nuclide `{}` is not present in the IAEA ground-state database",
                entry.nuclide
            )
        })?;
        if !seen.insert(nuclide.id) {
            return Err(format!("duplicate initial nuclide `{}`", entry.nuclide));
        }
        initial.push((nuclide.id, entry.atoms));
    }
    let (network, warnings) = dataset.build_decay_network(&initial)?;
    let mut times = Vec::new();
    for time in &scenario.times {
        if time.unit.dimension() != Dimension::Time {
            return Err(format!(
                "time unit `{}` is not a time unit",
                time.unit.symbol()
            ));
        }
        if !time.value.is_finite() || time.value < 0.0 {
            return Err(format!(
                "time value {} must be finite and non-negative",
                time.value
            ));
        }
        let seconds = time.unit.to_si(time.value);
        if !seconds.is_finite() || seconds < 0.0 {
            return Err(format!(
                "invalid time in seconds derived from {}",
                time.value
            ));
        }
        let state = network
            .solve(&initial, seconds)
            .map_err(|error| format!("decay solve failed: {error}"))?;
        let heat = dataset.decay_heat(&network, &state)?;
        times.push(TimeResult {
            time_seconds: seconds,
            state,
            heat,
        });
    }
    Ok(DecayRun {
        network,
        initial,
        times,
        warnings,
    })
}

/// Format a human-readable decay report.
#[must_use]
pub fn format_decay_report(
    pack: &DataPack,
    scenario_path: &str,
    scenario: &DecayScenario,
    run: &DecayRun,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab decay report");
    let _ = writeln!(out, "scenario: {scenario_path}");
    let _ = writeln!(out, "database_pack: {}", pack.pack.id);
    if let Some(source) = pack.sources.first() {
        let _ = writeln!(
            out,
            "source: {} | dataset_id={} | version={} | licence={}",
            source.title,
            source.dataset_id.as_deref().unwrap_or("?"),
            source.version,
            source.licence
        );
    }
    let _ = writeln!(
        out,
        "model: Bateman matrix exponential via uniformization + scaling/squaring (quad-double arithmetic; minimum rate ratio 1e-48; explicit sink compartment; post-solve conservation check)"
    );
    let _ = writeln!(
        out,
        "assumptions: ground-state nuclides only (no metastable isomers/excited levels); source branch percentages <100% leave the remainder as an unmodelled sink; source sums >100% are normalized and warned; unmodelled branches treated as sinks"
    );
    let _ = writeln!(
        out,
        "accuracy: half-life values with source operators LT/AP/GT/GE are labelled estimated; other IAEA input records carry accuracy=unknown and derived decay/heat results inherit unknown accuracy"
    );
    if let Some(first) = run.times.first() {
        let _ = writeln!(out, "decay_heat_method: {}", first.heat.assumptions);
    }
    let _ = writeln!(out, "warnings:");
    if run.warnings.is_empty() {
        let _ = writeln!(out, "  none");
    } else {
        for warning in &run.warnings {
            let _ = writeln!(out, "  - {warning}");
        }
    }
    let _ = writeln!(out, "initial:");
    for &(id, atoms) in &run.initial {
        let name = run
            .network
            .nuclide(id)
            .map(|nuclide| nuclide.name.as_str())
            .unwrap_or("?");
        let _ = writeln!(out, "  {name}: {atoms:.6e} atoms");
    }
    for result in &run.times {
        let _ = writeln!(out, "time_seconds: {:.6e}", result.time_seconds);
        let _ = writeln!(
            out,
            "  nuclide         atoms          activity_Bq    decay_heat_W"
        );
        let mut tracked_total = 0.0;
        for (&id, &atoms) in &result.state.atoms {
            let Some(nuclide) = run.network.nuclide(id) else {
                continue;
            };
            let lambda = run.network.decay_constant(id).unwrap_or(0.0);
            let activity = lambda * atoms;
            let heat_watts = result
                .heat
                .by_nuclide
                .get(&id)
                .map_or(0.0, |item| item.heat_watts);
            tracked_total += atoms;
            let _ = writeln!(
                out,
                "  {:<12}  {:>13.6e}  {:>13.6e}  {:>13.6e}",
                nuclide.name, atoms, activity, heat_watts
            );
        }
        let sink = result.state.sink_atoms();
        let _ = writeln!(out, "  tracked_total_atoms: {tracked_total:.6e}");
        let _ = writeln!(out, "  unmodelled_sink_atoms: {sink:.6e}");
        let _ = writeln!(
            out,
            "  decay_heat_W: {:.6e} [Q-based estimate; accuracy {}; mapped_activity_bq {:.6e}; unaccounted_activity_bq {:.6e}; total_activity_bq {:.6e}]",
            result.heat.total_heat_watts,
            result.heat.accuracy.as_str(),
            result.heat.mapped_activity_bq,
            result.heat.unaccounted_activity_bq,
            result.heat.total_activity_bq
        );
    }
    let _ = scenario;
    out
}

/// Format the exhaustive IAEA decay audit report, including every error.
#[must_use]
pub fn format_iaea_decay_audit_report(pack: &DataPack, report: &IaeaDecayAuditReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab IAEA decay audit");
    let _ = writeln!(out, "database_pack: {}", pack.pack.id);
    if let Some(source) = pack.sources.first() {
        let _ = writeln!(
            out,
            "source: {} | dataset_id={} | version={} | licence={}",
            source.title,
            source.dataset_id.as_deref().unwrap_or("?"),
            source.version,
            source.licence
        );
    }
    let _ = writeln!(
        out,
        "method: every IAEA ground-state nuclide is built into its reachable decay network and solved at four fixed time spans with the same solver used by the CLI/UI"
    );
    let _ = writeln!(out, "time_spans: {}", report.time_spans.join(", "));
    let _ = writeln!(out, "nuclides_total: {}", report.total_nuclides);
    let _ = writeln!(out, "nuclides_passed: {}", report.passed_nuclides);
    let _ = writeln!(out, "nuclides_failed: {}", report.failed_nuclides);
    let _ = writeln!(out, "build_failures: {}", report.build_failures);
    let _ = writeln!(out, "solve_attempts: {}", report.total_solves);
    let _ = writeln!(out, "solve_failures: {}", report.failed_solves);
    for span in &report.span_summaries {
        let _ = writeln!(
            out,
            "span: {} | solve_attempts={} | solve_failures={}",
            span.label, span.solve_attempts, span.solve_failures
        );
    }
    let _ = writeln!(
        out,
        "nuclides_with_warnings: {} | warning_entries: {}",
        report.nuclides_with_warnings, report.warning_entries
    );
    let _ = writeln!(out, "errors ({}):", report.errors.len());
    if report.errors.is_empty() {
        let _ = writeln!(out, "  none");
    } else {
        for error in &report.errors {
            let span = error.time_span.as_deref().unwrap_or("build");
            let _ = writeln!(
                out,
                "  - {} | stage={} | span={} | {}",
                error.nuclide, error.stage, span, error.error
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use sim_data::{Origin, SourceModelRecord, load_json};

    #[test]
    fn parses_and_validates_scenario_shape() {
        let scenario = parse_scenario_toml(
            r#"
schema_version = 1
[[initial]]
nuclide = "Co-60"
atoms = 1.0e6
[[times]]
value = 1.0
unit = "d"
"#,
        )
        .unwrap();
        assert_eq!(scenario.schema_version, 1);
        assert_eq!(scenario.initial[0].nuclide, "Co-60");
        assert_eq!(scenario.times[0].unit, Unit::Day);
    }

    #[test]
    fn runs_real_iaea_co60_scenario() {
        let pack_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/generated/iaea-livechart-ground-states-2023-10-18/pack.json");
        let pack = load_json(&std::fs::read_to_string(pack_path).unwrap()).unwrap();
        assert_eq!(pack.pack.origin, Origin::Generated);
        let scenario = DecayScenario {
            schema_version: 1,
            initial: vec![InitialNuclide {
                nuclide: "Co-60".to_owned(),
                atoms: 1.0e6,
            }],
            times: vec![ScenarioTime {
                value: 1925.28,
                unit: Unit::Day,
            }],
        };
        let run = run_decay_scenario(&scenario, &pack).unwrap();
        let result = &run.times[0];
        let co_id = NuclideId::new(27, 33);
        let remaining = result.state.atoms.get(&co_id).copied().unwrap_or(0.0);
        assert!(
            (remaining / 1.0e6 - 0.5).abs() < 1.0e-6,
            "remaining={remaining}"
        );
    }

    #[test]
    fn runs_real_iaea_u238_chain_half_life_and_conservation() {
        let pack_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/generated/iaea-livechart-ground-states-2023-10-18/pack.json");
        let pack = load_json(&std::fs::read_to_string(pack_path).unwrap()).unwrap();
        let uranium_half_life_seconds = pack
            .source_models
            .iter()
            .find_map(|record| match record {
                SourceModelRecord::IaeaGroundState {
                    z,
                    n,
                    half_life_seconds,
                    ..
                } if *z == 92 && *n == 146 => *half_life_seconds,
                _ => None,
            })
            .unwrap();
        let half_life_years = uranium_half_life_seconds / Unit::JulianYear.factor_to_si();
        let scenario = DecayScenario {
            schema_version: 1,
            initial: vec![InitialNuclide {
                nuclide: "U-238".to_owned(),
                atoms: 1.0e12,
            }],
            times: vec![ScenarioTime {
                value: half_life_years,
                unit: Unit::JulianYear,
            }],
        };
        let run = run_decay_scenario(&scenario, &pack).unwrap();
        assert!(run.warnings.iter().any(|warning| warning.contains("SF")));
        let result = &run.times[0];
        let uranium = result
            .state
            .atoms
            .get(&NuclideId::new(92, 146))
            .copied()
            .unwrap_or(0.0);
        assert!((uranium / 1.0e12 - 0.5).abs() < 1.0e-6, "uranium={uranium}");
        let tracked_plus_sink = result.state.total_atoms() + result.state.sink_atoms();
        assert!(
            (tracked_plus_sink - 1.0e12).abs() / 1.0e12 < 1.0e-6,
            "conservation residual"
        );
    }
}
