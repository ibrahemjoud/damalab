//! Lab notebook: derive net species-change equations, conditions, results and
//! accuracy badges from engine states, and export Markdown.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use super::data::GameData;
use super::protocol::EngineScience;
use super::scene::{AccuracyBadge, ph_inspector};
use super::session::LabTimeline;

/// One side of a derived net species-change equation.
#[derive(Debug, Clone, PartialEq)]
pub struct EquationTerm {
    /// Species label (aqueous id, `phase(s)` or `gas(g)`).
    pub species: String,
    /// Positive coefficient in moles.
    pub coefficient_mol: f64,
}

/// Net species change between two equilibrium states.
#[derive(Debug, Clone, PartialEq)]
pub struct NetEquation {
    /// Consumed species (negative delta).
    pub reactants: Vec<EquationTerm>,
    /// Produced species (positive delta).
    pub products: Vec<EquationTerm>,
    /// Species below the display cutoff that were omitted.
    pub omitted_trace_count: usize,
}

impl NetEquation {
    /// Human-readable equation derived from solver amounts.
    #[must_use]
    pub fn text(&self) -> String {
        if self.reactants.is_empty() && self.products.is_empty() {
            return "No species amount changed above the 1e-12 mol display cutoff.".to_owned();
        }
        let left = self
            .reactants
            .iter()
            .map(format_term)
            .collect::<Vec<_>>()
            .join(" + ");
        let right = self
            .products
            .iter()
            .map(format_term)
            .collect::<Vec<_>>()
            .join(" + ");
        if right.is_empty() {
            left
        } else if left.is_empty() {
            right
        } else {
            format!("{left} → {right}")
        }
    }
}

fn format_term(term: &EquationTerm) -> String {
    format!(
        "{} {}",
        format_coefficient(term.coefficient_mol),
        term.species
    )
}

fn format_coefficient(value: f64) -> String {
    if !value.is_finite() {
        return "NaN".to_owned();
    }
    if value >= 0.001 {
        format!("{value:.6}")
    } else {
        format!("{value:.4e}")
    }
}

fn state_amounts(science: &EngineScience) -> BTreeMap<String, f64> {
    let mut amounts = BTreeMap::new();
    for species in &science.species {
        *amounts.entry(species.id.clone()).or_insert(0.0) += species.amount_mol;
    }
    for phase in &science.phases {
        if phase.final_amount_mol > 0.0 || phase.initial_amount_mol > 0.0 {
            *amounts.entry(format!("{}(s)", phase.id)).or_insert(0.0) += phase.final_amount_mol;
        }
    }
    if let Some(gas) = &science.gas_phase {
        for component in &gas.components {
            if component.final_amount_mol > 0.0 {
                *amounts.entry(format!("{}(g)", component.id)).or_insert(0.0) +=
                    component.final_amount_mol;
            }
        }
    }
    amounts
}

/// Derive the net species change from before to after. This is a derived
/// stoichiometric difference, not a claimed reaction mechanism.
#[must_use]
pub fn derive_net_equation(before: &EngineScience, after: &EngineScience) -> NetEquation {
    let before_amounts = state_amounts(before);
    let after_amounts = state_amounts(after);
    let mut ids: Vec<&String> = before_amounts
        .keys()
        .chain(after_amounts.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    ids.sort();
    let mut reactants = Vec::new();
    let mut products = Vec::new();
    let mut omitted_trace_count = 0;
    for id in ids {
        let delta = after_amounts.get(id).copied().unwrap_or(0.0)
            - before_amounts.get(id).copied().unwrap_or(0.0);
        if delta.abs() <= 1.0e-12 {
            continue;
        }
        if delta < -1.0e-12 {
            reactants.push(EquationTerm {
                species: id.clone(),
                coefficient_mol: -delta,
            });
        } else if delta > 1.0e-12 {
            products.push(EquationTerm {
                species: id.clone(),
                coefficient_mol: delta,
            });
        } else {
            omitted_trace_count += 1;
        }
    }
    NetEquation {
        reactants,
        products,
        omitted_trace_count,
    }
}

/// One notebook entry for an applied command.
#[derive(Debug, Clone, PartialEq)]
pub struct NotebookEntry {
    /// One-based sequence number.
    pub index: usize,
    /// Command description.
    pub command: String,
    /// Conditions text.
    pub conditions: String,
    /// Net species-change equation text.
    pub equation: String,
    /// Result summary lines.
    pub results: Vec<String>,
    /// Accuracy label(s) from the solver.
    pub accuracy: String,
    /// Warnings.
    pub warnings: String,
}

/// Build notebook entries for all solver results up to `cursor`.
#[must_use]
pub fn notebook_entries(
    data: &GameData,
    timeline: &LabTimeline,
    results: &[Option<Result<EngineScience, String>>],
    cursor: usize,
) -> Vec<NotebookEntry> {
    let mut entries = Vec::new();
    let max_index = cursor
        .min(timeline.len())
        .min(results.len().saturating_sub(1));
    for index in 1..=max_index {
        let Some(entry) = timeline.entry(index - 1) else {
            continue;
        };
        let Some(Some(previous)) = results.get(index - 1) else {
            continue;
        };
        let Some(Some(current)) = results.get(index) else {
            continue;
        };
        match (previous, current) {
            (Ok(before), Ok(after)) => {
                let equation = derive_net_equation(before, after);
                let mut results_lines = Vec::new();
                if let Some(ph) = after.ph {
                    results_lines.push(format!("pH {ph:.4} [{}]", after.accuracy));
                } else {
                    results_lines.push("pH unavailable".to_owned());
                }
                if let Some(gas) = &after.gas_phase {
                    results_lines.push(format!(
                        "Gas pressure {:.2} Pa ({} component(s)) [{}]",
                        gas.total_pressure_pa,
                        gas.components.len(),
                        after.accuracy
                    ));
                }
                let solids: Vec<String> = after
                    .phases
                    .iter()
                    .filter(|phase| phase.final_amount_mol > 1.0e-12)
                    .map(|phase| format!("{} {:.6} mol", phase.name, phase.final_amount_mol))
                    .collect();
                if !solids.is_empty() {
                    results_lines.push(format!(
                        "Solids: {} [{}]",
                        solids.join(", "),
                        after.accuracy
                    ));
                }
                if after.heat.is_some() {
                    results_lines
                        .push("Reaction heat available (heat figures estimated)".to_owned());
                } else {
                    results_lines.push(format!(
                        "Heat unavailable: {}",
                        after
                            .heat_unavailable_reason
                            .as_deref()
                            .unwrap_or("no complete enthalpy data")
                    ));
                }
                entries.push(NotebookEntry {
                    index,
                    command: entry.description.clone(),
                    conditions: conditions_text(
                        data,
                        &entry.input,
                        entry.dispensed_ml,
                        &entry.vessel_id,
                    ),
                    equation: equation.text(),
                    results: results_lines,
                    accuracy: after.accuracy.clone(),
                    warnings: if after.warnings.is_empty() {
                        "none".to_owned()
                    } else {
                        after.warnings.join("; ")
                    },
                });
            }
            (Err(_), _) | (_, Err(_)) => {
                entries.push(NotebookEntry {
                    index,
                    command: entry.description.clone(),
                    conditions: conditions_text(
                        data,
                        &entry.input,
                        entry.dispensed_ml,
                        &entry.vessel_id,
                    ),
                    equation: "No equation: engine input was rejected.".to_owned(),
                    results: vec!["Engine result unavailable".to_owned()],
                    accuracy: "unknown".to_owned(),
                    warnings: "Command was not applied in the equilibrium state.".to_owned(),
                });
            }
        }
    }
    entries
}

fn conditions_text(
    data: &GameData,
    input: &super::protocol::EngineInput,
    dispensed_ml: f64,
    vessel_id: &str,
) -> String {
    let vessel = data
        .vessel(vessel_id)
        .map_or(vessel_id, |vessel| vessel.label.as_str());
    let additions = if input.additions.is_empty() {
        "none".to_owned()
    } else {
        input
            .additions
            .iter()
            .map(|addition| format!("{} {:.6} mol", addition.formula, addition.amount_mol))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let gases = if input.initial_gases.is_empty() {
        "none".to_owned()
    } else {
        input
            .initial_gases
            .iter()
            .map(|gas| format!("{} {:.6} mol", gas.gas_id, gas.amount_mol))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{vessel}; T = {:.2} K, P = {:.0} Pa; water {:.6} kg; dispensed {:.3} mL; headspace {:.3} mL; additions: {additions}; gases: {gases}.",
        input.temperature_k,
        input.pressure_pa,
        input.water_mass_kg,
        dispensed_ml,
        input.gas_volume_m3 * 1.0e6
    )
}

/// Render notebook entries as Markdown. This is the export format.
#[must_use]
pub fn notebook_markdown(
    data: &GameData,
    timeline: &LabTimeline,
    results: &[Option<Result<EngineScience, String>>],
    cursor: usize,
) -> String {
    let entries = notebook_entries(data, timeline, results, cursor);
    let mut out = String::new();
    let _ = writeln!(out, "# DamaLab lab notebook");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Game data set author: {}. Equilibrium state. Reaction timing: Unknown.",
        data.set_by
    );
    let _ = writeln!(
        out,
        "Equations below are **derived net species changes** (after minus before solver amounts, display cutoff 1e-12 mol), not claimed reaction mechanisms. Every numeric result carries the solver accuracy label; conditions and tracked dispensed volume are game inputs (`Scripted`)."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "Entries: {}", entries.len());
    let _ = writeln!(out);
    for entry in &entries {
        let _ = writeln!(out, "## {}. {}", entry.index, entry.command);
        let _ = writeln!(out);
        let _ = writeln!(out, "- **Conditions:** {}", entry.conditions);
        let _ = writeln!(out, "- **Net species change:** `{}`", entry.equation);
        for line in &entry.results {
            let _ = writeln!(out, "- **Result:** {line}");
        }
        let _ = writeln!(out, "- **Accuracy:** {}", entry.accuracy);
        let _ = writeln!(out, "- **Warnings:** {}", entry.warnings);
        let _ = writeln!(out);
    }
    if entries.is_empty() {
        let _ = writeln!(out, "No engine inputs have produced a logged reaction yet.");
        let _ = writeln!(out);
    }
    out
}

/// A short inspector explanation for the derived equation and badges.
#[must_use]
pub fn equation_inspector_note() -> &'static str {
    "Derived as after-minus-before solver species amounts (aqueous species, `(s)` phases and `(g)` gas components) with a 1e-12 mol display cutoff. It is a net stoichiometric change, not a reaction mechanism or kinetic pathway. Accuracy inherits the after-state solver label; conditions/tracked volumes are Scripted game inputs."
}

/// Badge for notebook equations: derived from solver changes, so the solver's
/// result-level label (never stronger than the after state).
#[must_use]
pub fn equation_badge(science: &EngineScience) -> AccuracyBadge {
    AccuracyBadge::from_engine(&science.accuracy)
}

/// Small helper used by tests/UI: pH badge text for the current result.
#[must_use]
pub fn notebook_ph_summary(science: &EngineScience) -> Option<String> {
    science
        .ph
        .map(|ph| ph_inspector(science, &format!("{ph:.4}"), equation_badge(science)).label_reason)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::data::GAME_PACK_KEY;
    use crate::bench::protocol::EngineJob;
    use crate::bench::session::{LabCommand, LabTimeline};
    use crate::bench::solver::{SolverEngine, run_job};

    fn timeline_setup() -> (GameData, LabTimeline, SolverEngine) {
        let data = GameData::load_embedded().unwrap();
        let engine = SolverEngine::load_embedded().unwrap();
        let checks = engine.check_bottles(&data);
        let solids = engine.check_solids(&data);
        let setup = crate::bench::session::LabSetup::sandbox(&data).unwrap();
        let timeline =
            LabTimeline::with_setup(std::sync::Arc::new(data.clone()), checks, solids, setup)
                .unwrap();
        (data, timeline, engine)
    }

    fn solve(engine: &SolverEngine, timeline: &LabTimeline) -> Result<EngineScience, String> {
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
    }

    #[test]
    fn agcl_net_equation_contains_reactants_and_solid_product() {
        let (_data, mut timeline, engine) = timeline_setup();
        let before = solve(&engine, &timeline).unwrap();
        timeline
            .append(LabCommand::AddSolid {
                solid_id: "agno3".to_owned(),
                heaps: 1,
            })
            .unwrap();
        timeline
            .append(LabCommand::AddSolid {
                solid_id: "nacl".to_owned(),
                heaps: 1,
            })
            .unwrap();
        let after = solve(&engine, &timeline).unwrap();
        // AgNO3 solid addition is not precipitated yet; use the second step.
        let equation = derive_net_equation(&before, &after);
        let text = equation.text();
        assert!(!equation.reactants.is_empty(), "{text}");
        assert!(!equation.products.is_empty(), "{text}");
        // Specifically the AgCl phase amount in the after state must appear.
        assert!(after.phases.iter().any(|phase| phase.id == "cerargyrite"));
        assert_eq!(
            equation_badge(&after),
            AccuracyBadge::from_engine(&after.accuracy)
        );
    }

    #[test]
    fn notebook_records_every_command_with_conditions_results_and_markdown() {
        let (data, mut timeline, engine) = timeline_setup();
        let mut results: Vec<Option<Result<EngineScience, String>>> =
            vec![Some(solve(&engine, &timeline))];
        for command in [
            LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: 2.0,
            },
            LabCommand::AddSolid {
                solid_id: "nacl".to_owned(),
                heaps: 1,
            },
        ] {
            timeline.append(command).unwrap();
            results.push(Some(solve(&engine, &timeline)));
        }
        let entries = notebook_entries(&data, &timeline, &results, timeline.cursor());
        assert_eq!(entries.len(), 2);
        assert!(entries[0].command.contains("Pour"));
        assert!(entries[0].conditions.contains("T = 298.15 K"));
        assert!(entries[0].results.iter().any(|line| line.contains("pH")));
        assert!(
            entries[0]
                .results
                .iter()
                .any(|line| line.to_ascii_lowercase().contains("heat"))
        );
        assert!(!entries[0].equation.is_empty());
        assert!(!entries[0].accuracy.is_empty());
        let md = notebook_markdown(&data, &timeline, &results, timeline.cursor());
        assert!(md.contains("# DamaLab lab notebook"));
        assert!(md.contains("derived net species changes"));
        assert!(md.contains("Reaction timing: Unknown"));
        assert!(md.contains("## 1. Pour 2.000 mL of 0.1 M HCl"));
        assert!(md.contains("## 2. Add 1 spatula heap(s) of NaCl"));
        assert!(md.contains("**Net species change:**"));
        assert!(md.contains("**Accuracy:** calculated"));
        assert!(md.contains("**Warnings:**"));
    }

    #[test]
    fn rewind_limits_notebook_to_applied_cursor() {
        let (data, mut timeline, engine) = timeline_setup();
        let mut results = vec![Some(solve(&engine, &timeline))];
        for _ in 0..2 {
            timeline
                .append(LabCommand::AddWater { volume_ml: 1.0 })
                .unwrap();
            results.push(Some(solve(&engine, &timeline)));
        }
        assert_eq!(notebook_entries(&data, &timeline, &results, 2).len(), 2);
        timeline.rewind_one();
        assert_eq!(
            notebook_entries(&data, &timeline, &results, timeline.cursor()).len(),
            1
        );
    }
}
