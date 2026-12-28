//! Decay scenario files, IAEA ground-state adapter, and report formatting.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sim_core::decay::{DecayNetwork, DecayState, NuclideId};
use sim_data::{DataPack, Dimension, IaeaGroundStateDataset, Unit, validate_pack};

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
        times.push(TimeResult {
            time_seconds: seconds,
            state,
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
        "assumptions: ground-state nuclides only; decay branch fractions computed from source branch_percent / sum(branch_percent) for each nuclide; unmodelled branches treated as sinks"
    );
    let _ = writeln!(
        out,
        "accuracy: unknown (input model records carry accuracy=unknown; source half-life/branching uncertainties are retained in the generated pack)"
    );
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
        let _ = writeln!(out, "  nuclide         atoms          activity_Bq");
        let mut tracked_total = 0.0;
        for (&id, &atoms) in &result.state.atoms {
            let Some(nuclide) = run.network.nuclide(id) else {
                continue;
            };
            let lambda = run.network.decay_constant(id).unwrap_or(0.0);
            let activity = lambda * atoms;
            tracked_total += atoms;
            let _ = writeln!(
                out,
                "  {:<12}  {:>13.6e}  {:>13.6e}",
                nuclide.name, atoms, activity
            );
        }
        let sink = result.state.sink_atoms();
        let _ = writeln!(out, "  tracked_total_atoms: {tracked_total:.6e}");
        let _ = writeln!(out, "  unmodelled_sink_atoms: {sink:.6e}");
    }
    let _ = scenario;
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
