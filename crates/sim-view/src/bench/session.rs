//! Pure bench input history: commands, cumulative engine inputs, rewind and
//! exact replay. No graphics or timing state is stored here.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::data::{Bottle, GameData};
use super::protocol::{EngineInput, ReagentAddition};

/// One discrete engine-input command.
#[derive(Debug, Clone, PartialEq)]
pub enum LabCommand {
    /// Pour `volume_ml` from a reagent bottle.
    Pour {
        /// Bottle id from game data.
        bottle_id: String,
        /// Delivered volume in millilitres.
        volume_ml: f64,
    },
    /// Dispense pure water from the wash bottle.
    AddWater {
        /// Delivered volume in millilitres.
        volume_ml: f64,
    },
}

impl LabCommand {
    /// Human-readable notebook/history summary.
    #[must_use]
    pub fn description(&self, data: &GameData) -> String {
        match self {
            Self::Pour {
                bottle_id,
                volume_ml,
            } => {
                let label = data
                    .bottle(bottle_id)
                    .map_or(bottle_id.as_str(), |bottle| bottle.label.as_str());
                format!("Pour {volume_ml:.3} mL of {label}")
            }
            Self::AddWater { volume_ml } => format!("Add {volume_ml:.3} mL water"),
        }
    }
}

/// One applied engine input in the timeline.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineEntry {
    /// Command that produced this input.
    pub command: LabCommand,
    /// Cumulative engine input after the command.
    pub input: EngineInput,
    /// Total liquid volume dispensed/initial in millilitres.
    pub dispensed_ml: f64,
    /// Human-readable summary.
    pub description: String,
}

/// Game-facing status of one shelf bottle.
#[derive(Debug, Clone, PartialEq)]
pub struct BottleStatus {
    /// Bottle recipe.
    pub bottle: Bottle,
    /// `None` when the engine accepted the recipe; otherwise the engine's
    /// refusal text.
    pub locked_reason: Option<String>,
}

impl BottleStatus {
    /// Whether the bottle can deliver reagent.
    #[must_use]
    pub fn is_unlocked(&self) -> bool {
        self.locked_reason.is_none()
    }
}

/// Cumulative physical state derived from the initial setup and commands.
#[derive(Debug, Clone, PartialEq)]
struct AppliedState {
    input: EngineInput,
    dispensed_ml: f64,
    bottle_used_ml: BTreeMap<String, f64>,
    water_used_ml: f64,
}

/// Undoable input timeline. Rewinding and replaying the same commands rebuilds
/// the same cumulative inputs with no frame or animation state involved.
#[derive(Debug, Clone)]
pub struct LabTimeline {
    data: Arc<GameData>,
    bottles: Vec<BottleStatus>,
    initial: AppliedState,
    entries: Vec<TimelineEntry>,
    cursor: usize,
    current: AppliedState,
}

impl LabTimeline {
    /// Build the initial state (pure water fill) and check bottle recipes.
    pub fn new(
        data: Arc<GameData>,
        bottle_checks: Vec<(String, Result<(), String>)>,
    ) -> Result<Self, String> {
        let initial_mass = water_mass_kg_for_ml(data.initial_fill_ml, data.bench_temperature_k)?;
        let initial_input = EngineInput {
            water_mass_kg: initial_mass,
            additions: Vec::new(),
            temperature_k: data.bench_temperature_k,
            pressure_pa: data.bench_pressure_pa,
        };
        let checked: BTreeMap<String, Result<(), String>> = bottle_checks.into_iter().collect();
        let mut bottles = Vec::with_capacity(data.bottles.len());
        for bottle in &data.bottles {
            let locked_reason = match checked.get(&bottle.id) {
                Some(Ok(())) => None,
                Some(Err(reason)) => Some(reason.clone()),
                None => Some(format!(
                    "engine check missing for bottle `{}`; bottle locked rather than assumed valid",
                    bottle.id
                )),
            };
            bottles.push(BottleStatus {
                bottle: bottle.clone(),
                locked_reason,
            });
        }
        let initial = AppliedState {
            input: initial_input,
            dispensed_ml: data.initial_fill_ml,
            bottle_used_ml: BTreeMap::new(),
            water_used_ml: 0.0,
        };
        Ok(Self {
            data,
            bottles,
            initial: initial.clone(),
            entries: Vec::new(),
            cursor: 0,
            current: initial,
        })
    }

    /// Bottle statuses in shelf order.
    #[must_use]
    pub fn bottles(&self) -> &[BottleStatus] {
        &self.bottles
    }

    /// Find a bottle status by id.
    #[must_use]
    pub fn bottle_status(&self, bottle_id: &str) -> Option<&BottleStatus> {
        self.bottles
            .iter()
            .find(|status| status.bottle.id == bottle_id)
    }

    /// Current cumulative engine input.
    #[must_use]
    pub fn current_input(&self) -> &EngineInput {
        &self.current.input
    }

    /// Cumulative engine input for state `index` (`0` = initial state).
    #[must_use]
    pub fn input_at(&self, index: usize) -> Option<&EngineInput> {
        if index == 0 {
            Some(&self.initial.input)
        } else {
            self.entries.get(index - 1).map(|entry| &entry.input)
        }
    }

    /// Tracked dispensed volume for state `index` (`0` = initial state).
    #[must_use]
    pub fn dispensed_ml_at(&self, index: usize) -> Option<f64> {
        if index == 0 {
            Some(self.initial.dispensed_ml)
        } else {
            self.entries.get(index - 1).map(|entry| entry.dispensed_ml)
        }
    }

    /// Current tracked liquid volume in millilitres.
    #[must_use]
    pub fn dispensed_ml(&self) -> f64 {
        self.current.dispensed_ml
    }

    /// Remaining reagent volume in a bottle, in millilitres.
    #[must_use]
    pub fn remaining_bottle_ml(&self, bottle_id: &str) -> f64 {
        let fill = self
            .bottles
            .iter()
            .find(|status| status.bottle.id == bottle_id)
            .map_or(0.0, |status| status.bottle.fill_ml);
        let used = self
            .current
            .bottle_used_ml
            .get(bottle_id)
            .copied()
            .unwrap_or(0.0);
        (fill - used).max(0.0)
    }

    /// Remaining wash-bottle water volume in millilitres.
    #[must_use]
    pub fn remaining_water_ml(&self) -> f64 {
        (self.data.wash_bottle.capacity_ml - self.current.water_used_ml).max(0.0)
    }

    /// Number of commands currently applied.
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Number of recorded commands, including redoable future entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no commands are recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// All recorded entries.
    #[must_use]
    pub fn entries(&self) -> &[TimelineEntry] {
        &self.entries
    }

    /// Entry at a zero-based command index.
    #[must_use]
    pub fn entry(&self, index: usize) -> Option<&TimelineEntry> {
        self.entries.get(index)
    }

    /// The command that produced the current state, when any.
    #[must_use]
    pub fn current_entry(&self) -> Option<&TimelineEntry> {
        self.cursor
            .checked_sub(1)
            .and_then(|index| self.entries.get(index))
    }

    /// Whether redo is available after a rewind.
    #[must_use]
    pub fn can_forward(&self) -> bool {
        self.cursor < self.entries.len()
    }

    /// Validate and append one command. Any redoable future is discarded.
    pub fn append(&mut self, command: LabCommand) -> Result<&TimelineEntry, String> {
        let next = apply_command(&self.data, &self.bottles, &self.current, &command)?;
        let description = command.description(&self.data);
        self.entries.truncate(self.cursor);
        self.entries.push(TimelineEntry {
            command,
            input: next.input.clone(),
            dispensed_ml: next.dispensed_ml,
            description,
        });
        self.current = next;
        self.cursor = self.entries.len();
        self.entries
            .last()
            .ok_or_else(|| "appended timeline entry is missing".to_owned())
    }

    /// Move back one command, if possible.
    pub fn rewind_one(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        self.rebuild_current();
        true
    }

    /// Move forward one previously recorded command, if possible.
    pub fn forward_one(&mut self) -> bool {
        if self.cursor >= self.entries.len() {
            return false;
        }
        self.cursor += 1;
        self.rebuild_current();
        true
    }

    /// Move to a zero-based command count (`0` is the initial state).
    pub fn rewind_to(&mut self, target: usize) -> bool {
        let target = target.min(self.entries.len());
        if target == self.cursor {
            return false;
        }
        self.cursor = target;
        self.rebuild_current();
        true
    }

    fn rebuild_current(&mut self) {
        let mut state = self.initial.clone();
        for entry in &self.entries[..self.cursor] {
            match apply_command(&self.data, &self.bottles, &state, &entry.command) {
                Ok(next) => state = next,
                Err(_) => {
                    // Entries were validated when first appended. Re-applying
                    // the same deterministic command cannot fail; if it does,
                    // stop at the last valid prefix rather than invent state.
                    break;
                }
            }
        }
        self.current = state;
    }
}

fn apply_command(
    data: &GameData,
    bottles: &[BottleStatus],
    state: &AppliedState,
    command: &LabCommand,
) -> Result<AppliedState, String> {
    match command {
        LabCommand::Pour {
            bottle_id,
            volume_ml,
        } => {
            if !volume_ml.is_finite() || *volume_ml <= 0.0 {
                return Err("pour volume must be finite and positive".to_owned());
            }
            let status = bottles
                .iter()
                .find(|status| status.bottle.id == *bottle_id)
                .ok_or_else(|| format!("unknown bottle `{bottle_id}`"))?;
            if let Some(reason) = &status.locked_reason {
                return Err(format!(
                    "bottle `{}` is locked: {reason}",
                    status.bottle.label
                ));
            }
            let used = state.bottle_used_ml.get(bottle_id).copied().unwrap_or(0.0);
            let remaining = status.bottle.fill_ml - used;
            if *volume_ml > remaining + 1.0e-9 {
                return Err(format!(
                    "bottle `{}` does not contain enough liquid for this pour",
                    status.bottle.label
                ));
            }
            let mut next = state.clone();
            let moles = status.bottle.moles_for_ml(*volume_ml);
            add_moles(&mut next.input.additions, &status.bottle.formula, moles);
            next.dispensed_ml += volume_ml;
            *next.bottle_used_ml.entry(bottle_id.clone()).or_insert(0.0) += volume_ml;
            Ok(next)
        }
        LabCommand::AddWater { volume_ml } => {
            if !volume_ml.is_finite() || *volume_ml <= 0.0 {
                return Err("water volume must be finite and positive".to_owned());
            }
            let remaining = data.wash_bottle.capacity_ml - state.water_used_ml;
            if *volume_ml > remaining + 1.0e-9 {
                return Err("wash bottle does not contain enough water for this pour".to_owned());
            }
            let mass_kg = water_mass_kg_for_ml(*volume_ml, data.bench_temperature_k)?;
            let mut next = state.clone();
            next.input.water_mass_kg += mass_kg;
            next.dispensed_ml += volume_ml;
            next.water_used_ml += volume_ml;
            Ok(next)
        }
    }
}

fn add_moles(additions: &mut Vec<ReagentAddition>, formula: &str, moles: f64) {
    if let Some(existing) = additions
        .iter_mut()
        .find(|addition| addition.formula == formula)
    {
        existing.amount_mol += moles;
    } else {
        additions.push(ReagentAddition {
            formula: formula.to_owned(),
            amount_mol: moles,
        });
        additions.sort_by(|left, right| left.formula.cmp(&right.formula));
    }
}

/// Initial engine input for a fresh bench (initial water fill only).
pub fn initial_engine_input(data: &GameData) -> Result<EngineInput, String> {
    let initial_mass = water_mass_kg_for_ml(data.initial_fill_ml, data.bench_temperature_k)?;
    Ok(EngineInput {
        water_mass_kg: initial_mass,
        additions: Vec::new(),
        temperature_k: data.bench_temperature_k,
        pressure_pa: data.bench_pressure_pa,
    })
}

/// Convert a dispensed water volume to solvent mass with the IAPWS liquid
/// water density at the bench temperature.
pub fn water_mass_kg_for_ml(volume_ml: f64, temperature_k: f64) -> Result<f64, String> {
    if !volume_ml.is_finite() || volume_ml < 0.0 {
        return Err("water volume must be finite and non-negative".to_owned());
    }
    let density = sim_core::water::liquid_water_density_0_1mpa(temperature_k)
        .map_err(|error| format!("water density unavailable: {error}"))?;
    Ok(volume_ml * 1.0e-6 * density)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::protocol::EngineJob;
    use crate::bench::solver::{SolverEngine, run_job};

    fn setup() -> (Arc<GameData>, LabTimeline) {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let checks = engine.check_bottles(&data);
        let timeline = LabTimeline::new(data.clone(), checks).unwrap();
        (data, timeline)
    }

    #[test]
    fn poured_volume_times_concentration_equals_moles_within_tolerance() {
        let (data, mut timeline) = setup();
        let step_s = data.sim.fixed_step_s();
        let bottle = data.bottle("naoh_1_0").unwrap();
        let mut total_volume_ml = 0.0;
        let mut expected_moles = 0.0;
        let mut tilt = 12.0;
        for _ in 0..137 {
            let volume_ml = data.bottle_flow_ml_per_s(tilt) * step_s;
            tilt = (tilt + 0.4).min(84.0);
            timeline
                .append(LabCommand::Pour {
                    bottle_id: bottle.id.clone(),
                    volume_ml,
                })
                .unwrap();
            total_volume_ml += volume_ml;
            expected_moles += volume_ml * bottle.concentration_mol_per_l / 1000.0;
        }
        let delivered = timeline
            .current_input()
            .additions
            .iter()
            .find(|addition| addition.formula == bottle.formula)
            .map_or(0.0, |addition| addition.amount_mol);
        let relative = (delivered - expected_moles).abs() / expected_moles.max(1.0e-300);
        assert!(relative < 1.0e-9, "relative moles error {relative}");
        assert!(relative < 1.0e-9 && total_volume_ml > 0.0);
        assert!((timeline.dispensed_ml() - data.initial_fill_ml - total_volume_ml).abs() < 1.0e-9);
    }

    #[test]
    fn fixed_step_pours_solve_each_increment_and_curve_falls_monotonically() {
        let (data, mut timeline) = setup();
        let engine = SolverEngine::load_embedded().unwrap();
        let step_s = data.sim.fixed_step_s();
        let mut curve = Vec::new();
        let initial = run_job(
            &engine,
            &EngineJob {
                seq: 0,
                pack_key: crate::bench::data::GAME_PACK_KEY.to_owned(),
                input: timeline.current_input().clone(),
                check_bottles: false,
            },
        );
        curve.push(initial.result.unwrap().ph.unwrap());
        let volume_per_step = data.bottle_flow_ml_per_s(80.0) * step_s;
        for _ in 0..8 {
            timeline
                .append(LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: volume_per_step,
                })
                .unwrap();
            let reply = run_job(
                &engine,
                &EngineJob {
                    seq: 0,
                    pack_key: crate::bench::data::GAME_PACK_KEY.to_owned(),
                    input: timeline.current_input().clone(),
                    check_bottles: false,
                },
            );
            curve.push(reply.result.unwrap().ph.unwrap());
        }
        for pair in curve.windows(2) {
            assert!(pair[1] < pair[0], "pH curve did not fall: {curve:?}");
        }
        assert_eq!(curve.len(), 9);
        assert!(curve[0] > 6.9 && curve[8] < 2.3, "curve {curve:?}");
    }

    #[test]
    fn wash_bottle_adds_density_derived_water_mass() {
        let (data, mut timeline) = setup();
        let before = timeline.current_input().water_mass_kg;
        timeline
            .append(LabCommand::AddWater { volume_ml: 25.0 })
            .unwrap();
        let added = timeline.current_input().water_mass_kg - before;
        let expected = sim_core::water::liquid_water_density_0_1mpa(data.bench_temperature_k)
            .unwrap()
            * 25.0e-6;
        assert!((added - expected).abs() <= expected.abs() * 1.0e-12);
    }

    #[test]
    fn locked_bottle_cannot_be_poured_and_keeps_engine_reason() {
        let (_data, mut timeline) = setup();
        let status = timeline.bottle_status("h2so4_0_1").unwrap();
        assert!(!status.is_unlocked());
        let reason = status.locked_reason.clone().unwrap();
        assert!(!reason.trim().is_empty());
        let error = timeline
            .append(LabCommand::Pour {
                bottle_id: "h2so4_0_1".to_owned(),
                volume_ml: 1.0,
            })
            .unwrap_err();
        assert!(error.contains(&reason), "{error} should contain {reason}");
        assert_eq!(timeline.cursor(), 0);
        assert!(timeline.is_empty());
    }

    #[test]
    fn rewind_and_replay_reproduce_identical_engine_results() {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let checks = engine.check_bottles(&data);
        let mut timeline = LabTimeline::new(data.clone(), checks).unwrap();
        let commands: Vec<LabCommand> = (1..=6)
            .map(|index| LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: f64::from(index) * 0.37,
            })
            .collect();
        let mut first = Vec::new();
        for command in &commands {
            timeline.append(command.clone()).unwrap();
            let input = timeline.current_input().clone();
            let reply = run_job(
                &engine,
                &EngineJob {
                    seq: 0,
                    pack_key: crate::bench::data::GAME_PACK_KEY.to_owned(),
                    input,
                    check_bottles: false,
                },
            );
            first.push(reply.result.unwrap());
        }
        while timeline.rewind_one() {}
        assert_eq!(timeline.cursor(), 0);
        assert!(timeline.can_forward());
        let mut replayed = Vec::new();
        while timeline.forward_one() {
            let input = timeline.current_input().clone();
            let reply = run_job(
                &engine,
                &EngineJob {
                    seq: 0,
                    pack_key: crate::bench::data::GAME_PACK_KEY.to_owned(),
                    input,
                    check_bottles: false,
                },
            );
            replayed.push(reply.result.unwrap());
        }
        assert_eq!(first, replayed);
    }

    #[test]
    fn appending_after_rewind_discards_redo_branch() {
        let (_data, mut timeline) = setup();
        timeline
            .append(LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: 1.0,
            })
            .unwrap();
        timeline
            .append(LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: 1.0,
            })
            .unwrap();
        assert!(timeline.rewind_one());
        assert!(timeline.can_forward());
        timeline
            .append(LabCommand::AddWater { volume_ml: 1.0 })
            .unwrap();
        assert_eq!(timeline.len(), 2);
        assert!(!timeline.can_forward());
    }
}
