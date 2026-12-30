//! Pure bench input history: commands, cumulative engine inputs, rewind and
//! exact replay. No graphics or timing state is stored here.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::data::{Bottle, GameData, SolidSpec};
use super::protocol::{EngineInput, GasAmount, ReagentAddition};

/// Initial vessel loading for the sandbox or a challenge.
#[derive(Debug, Clone, PartialEq)]
pub struct LabSetup {
    /// Vessel id.
    pub vessel_id: String,
    /// Initial water fill in millilitres.
    pub water_fill_ml: f64,
    /// Initial reagent additions in moles.
    pub additions: Vec<ReagentAddition>,
    /// Initial headspace gases in moles.
    pub initial_gases: Vec<GasAmount>,
    /// Initial temperature in kelvin.
    pub temperature_k: f64,
    /// Pressure in pascal.
    pub pressure_pa: f64,
}

impl LabSetup {
    /// Sandbox setup from game data.
    pub fn sandbox(data: &GameData) -> Result<Self, String> {
        let vessel = data
            .vessel(&data.initial_vessel)
            .ok_or_else(|| "initial vessel is not defined".to_owned())?;
        if data.initial_fill_ml > vessel.capacity_ml {
            return Err("initial fill exceeds initial vessel capacity".to_owned());
        }
        Ok(Self {
            vessel_id: data.initial_vessel.clone(),
            water_fill_ml: data.initial_fill_ml,
            additions: Vec::new(),
            initial_gases: Vec::new(),
            temperature_k: data.bench_temperature_k,
            pressure_pa: data.bench_pressure_pa,
        })
    }

    /// Build a setup with an initial volume and neutral reagent amounts.
    pub fn with_load(
        data: &GameData,
        vessel_id: &str,
        water_fill_ml: f64,
        additions: Vec<(String, f64)>,
        initial_gases: Vec<(String, f64)>,
    ) -> Result<Self, String> {
        let vessel = data
            .vessel(vessel_id)
            .ok_or_else(|| format!("vessel `{vessel_id}` is not defined"))?;
        if !water_fill_ml.is_finite() || water_fill_ml < 0.0 {
            return Err("initial fill must be finite and non-negative".to_owned());
        }
        if water_fill_ml > vessel.capacity_ml + 1.0e-9 {
            return Err(format!(
                "initial fill {water_fill_ml} mL exceeds vessel capacity {} mL",
                vessel.capacity_ml
            ));
        }
        let mut setup = Self {
            vessel_id: vessel_id.to_owned(),
            water_fill_ml,
            additions: Vec::new(),
            initial_gases: Vec::new(),
            temperature_k: data.bench_temperature_k,
            pressure_pa: data.bench_pressure_pa,
        };
        for (formula, amount_mol) in additions {
            if !amount_mol.is_finite() || amount_mol < 0.0 {
                return Err(format!("initial reagent `{formula}` amount is invalid"));
            }
            if amount_mol > 0.0 {
                add_moles(&mut setup.additions, &formula, amount_mol);
            }
        }
        for (gas_id, amount_mol) in initial_gases {
            if !amount_mol.is_finite() || amount_mol < 0.0 {
                return Err(format!("initial gas `{gas_id}` amount is invalid"));
            }
            if amount_mol > 0.0 {
                add_gas(&mut setup.initial_gases, &gas_id, amount_mol);
            }
        }
        Ok(setup)
    }
}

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
    /// Dispense one or more burette drops of `volume_ml` (total).
    BuretteDrop {
        /// Bottle id loaded in the burette.
        bottle_id: String,
        /// Total delivered volume in millilitres.
        volume_ml: f64,
    },
    /// Deliver one fixed pipette volume from a bottle.
    PipetteDispense {
        /// Bottle id drawn into the pipette.
        bottle_id: String,
        /// Delivered volume in millilitres.
        volume_ml: f64,
    },
    /// Dispense pure water from the wash bottle.
    AddWater {
        /// Delivered volume in millilitres.
        volume_ml: f64,
    },
    /// Add spatula heaps of a solid reagent.
    AddSolid {
        /// Solid jar id.
        solid_id: String,
        /// Number of heaps.
        heaps: u32,
    },
    /// Add gas to the fixed headspace.
    AddGas {
        /// Gas id (for example `co2_gas`).
        gas_id: String,
        /// Added amount in moles.
        amount_mol: f64,
    },
    /// Request an equilibrium temperature boundary.
    SetTemperature {
        /// Absolute temperature in kelvin.
        temperature_k: f64,
    },
    /// Move the vessel (changes available headspace volume).
    SetVessel {
        /// Vessel id.
        vessel_id: String,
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
            Self::BuretteDrop {
                bottle_id,
                volume_ml,
            } => {
                let label = data
                    .bottle(bottle_id)
                    .map_or(bottle_id.as_str(), |bottle| bottle.label.as_str());
                format!("Burette drop {volume_ml:.3} mL of {label}")
            }
            Self::PipetteDispense {
                bottle_id,
                volume_ml,
            } => {
                let label = data
                    .bottle(bottle_id)
                    .map_or(bottle_id.as_str(), |bottle| bottle.label.as_str());
                format!("Pipette {volume_ml:.3} mL of {label}")
            }
            Self::AddWater { volume_ml } => format!("Add {volume_ml:.3} mL water"),
            Self::AddSolid { solid_id, heaps } => match data.solid(solid_id) {
                Some(solid) => format!(
                    "Add {} spatula heap(s) of {} ({:.4} g)",
                    heaps,
                    solid.label,
                    solid.heap_mass_g() * f64::from(*heaps)
                ),
                None => format!("Add {heaps} heap(s) of unknown solid `{solid_id}`"),
            },
            Self::AddGas { gas_id, amount_mol } => {
                format!("Add {amount_mol:.6} mol of gas `{gas_id}`")
            }
            Self::SetTemperature { temperature_k } => {
                format!("Set temperature boundary to {temperature_k:.2} K")
            }
            Self::SetVessel { vessel_id } => format!("Move to vessel `{vessel_id}`"),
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
    /// Vessel id after the command.
    pub vessel_id: String,
    /// Human-readable summary.
    pub description: String,
}

/// Shared bench tool inventory derived from all vessel timelines.
///
/// Shelf bottles and the wash bottle are shared across independent vessels:
/// their remaining volume is the declared fill/capacity minus the sum of all
/// currently applied commands on every vessel.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedInventory {
    bottle_remaining_ml: BTreeMap<String, f64>,
    water_remaining_ml: f64,
}

impl SharedInventory {
    /// Build the inventory from every timeline currently loaded on the bench.
    #[must_use]
    pub fn from_timelines<'a>(
        data: &GameData,
        timelines: impl IntoIterator<Item = &'a LabTimeline>,
    ) -> Self {
        let mut bottle_used = BTreeMap::new();
        let mut water_used = 0.0;
        for timeline in timelines {
            water_used += timeline.water_used_ml();
            for bottle in &data.bottles {
                *bottle_used.entry(bottle.id.clone()).or_insert(0.0) +=
                    timeline.bottle_used_ml(&bottle.id);
            }
        }
        let bottle_remaining_ml = data
            .bottles
            .iter()
            .map(|bottle| {
                let used = bottle_used.get(&bottle.id).copied().unwrap_or(0.0);
                (bottle.id.clone(), (bottle.fill_ml - used).max(0.0))
            })
            .collect();
        Self {
            bottle_remaining_ml,
            water_remaining_ml: (data.wash_bottle.capacity_ml - water_used).max(0.0),
        }
    }

    /// Remaining millilitres in one shelf bottle.
    #[must_use]
    pub fn bottle_remaining_ml(&self, bottle_id: &str) -> f64 {
        self.bottle_remaining_ml
            .get(bottle_id)
            .copied()
            .unwrap_or(0.0)
    }

    /// Remaining wash-bottle water in millilitres.
    #[must_use]
    pub fn water_remaining_ml(&self) -> f64 {
        self.water_remaining_ml
    }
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

/// Game-facing status of one solid jar.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidStatus {
    /// Jar recipe.
    pub solid: SolidSpec,
    /// Engine refusal text, if locked.
    pub locked_reason: Option<String>,
}

impl SolidStatus {
    /// Whether the jar can be used.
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
    vessel_id: String,
    bottle_used_ml: BTreeMap<String, f64>,
    water_used_ml: f64,
}

/// Undoable input timeline. Rewinding and replaying the same commands rebuilds
/// the same cumulative inputs with no frame or animation state involved.
#[derive(Debug, Clone)]
pub struct LabTimeline {
    data: Arc<GameData>,
    bottles: Vec<BottleStatus>,
    solids: Vec<SolidStatus>,
    setup: LabSetup,
    initial: AppliedState,
    entries: Vec<TimelineEntry>,
    cursor: usize,
    current: AppliedState,
}

impl LabTimeline {
    /// Build the sandbox initial state and check bottle recipes.
    pub fn new(
        data: Arc<GameData>,
        bottle_checks: Vec<(String, Result<(), String>)>,
    ) -> Result<Self, String> {
        let setup = LabSetup::sandbox(&data)?;
        Self::with_setup(data, bottle_checks, Vec::new(), setup)
    }

    /// Build a timeline with an explicit setup and engine acceptance checks.
    pub fn with_setup(
        data: Arc<GameData>,
        bottle_checks: Vec<(String, Result<(), String>)>,
        solid_checks: Vec<(String, Result<(), String>)>,
        setup: LabSetup,
    ) -> Result<Self, String> {
        let initial_mass = water_mass_kg_for_ml(setup.water_fill_ml, setup.temperature_k)?;
        let vessel = data
            .vessel(&setup.vessel_id)
            .ok_or_else(|| format!("vessel `{}` is not defined", setup.vessel_id))?;
        let gas_volume_m3 = headspace_volume_m3(vessel.capacity_ml, setup.water_fill_ml);
        let mut additions = setup.additions.clone();
        additions.sort_by(|left, right| left.formula.cmp(&right.formula));
        let mut initial_gases = setup.initial_gases.clone();
        initial_gases.sort_by(|left, right| left.gas_id.cmp(&right.gas_id));
        let initial_input = EngineInput {
            water_mass_kg: initial_mass,
            additions,
            temperature_k: setup.temperature_k,
            pressure_pa: setup.pressure_pa,
            gas_volume_m3,
            initial_gases,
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
        let checked_solids: BTreeMap<String, Result<(), String>> =
            solid_checks.into_iter().collect();
        let solids = data
            .solids
            .iter()
            .map(|solid| SolidStatus {
                solid: solid.clone(),
                locked_reason: match checked_solids.get(&solid.id) {
                    Some(Ok(())) => None,
                    Some(Err(reason)) => Some(reason.clone()),
                    None => Some(format!(
                        "engine check missing for solid `{}`; jar locked rather than assumed valid",
                        solid.id
                    )),
                },
            })
            .collect();
        let initial = AppliedState {
            input: initial_input,
            dispensed_ml: setup.water_fill_ml,
            vessel_id: setup.vessel_id.clone(),
            bottle_used_ml: BTreeMap::new(),
            water_used_ml: 0.0,
        };
        Ok(Self {
            data,
            bottles,
            solids,
            setup,
            initial: initial.clone(),
            entries: Vec::new(),
            cursor: 0,
            current: initial,
        })
    }

    /// Initial setup.
    #[must_use]
    pub fn setup(&self) -> &LabSetup {
        &self.setup
    }

    /// Bottle statuses in shelf order.
    #[must_use]
    pub fn bottles(&self) -> &[BottleStatus] {
        &self.bottles
    }

    /// Solid jar statuses.
    #[must_use]
    pub fn solids(&self) -> &[SolidStatus] {
        &self.solids
    }

    /// Find a bottle status by id.
    #[must_use]
    pub fn bottle_status(&self, bottle_id: &str) -> Option<&BottleStatus> {
        self.bottles
            .iter()
            .find(|status| status.bottle.id == bottle_id)
    }

    /// Find a solid status by id.
    #[must_use]
    pub fn solid_status(&self, solid_id: &str) -> Option<&SolidStatus> {
        self.solids
            .iter()
            .find(|status| status.solid.id == solid_id)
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

    /// Vessel id for state `index` (`0` = initial state).
    #[must_use]
    pub fn vessel_id_at(&self, index: usize) -> Option<&str> {
        if index == 0 {
            Some(&self.initial.vessel_id)
        } else {
            self.entries
                .get(index - 1)
                .map(|entry| entry.vessel_id.as_str())
        }
    }

    /// Current tracked liquid volume in millilitres.
    #[must_use]
    pub fn dispensed_ml(&self) -> f64 {
        self.current.dispensed_ml
    }

    /// Current vessel id.
    #[must_use]
    pub fn vessel_id(&self) -> &str {
        &self.current.vessel_id
    }

    /// Remaining headspace in millilitres (vessel capacity minus tracked liquid).
    #[must_use]
    pub fn headspace_ml(&self) -> f64 {
        self.data
            .vessel(&self.current.vessel_id)
            .map_or(0.0, |vessel| {
                (vessel.capacity_ml - self.current.dispensed_ml).max(0.0)
            })
    }

    /// Current volume drawn from one shelf bottle on this vessel timeline.
    #[must_use]
    pub fn bottle_used_ml(&self, bottle_id: &str) -> f64 {
        self.current
            .bottle_used_ml
            .get(bottle_id)
            .copied()
            .unwrap_or(0.0)
    }

    /// Current wash-bottle water used on this vessel timeline.
    #[must_use]
    pub fn water_used_ml(&self) -> f64 {
        self.current.water_used_ml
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

    /// Number of recorded commands.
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
        self.append_internal(command, None)
    }

    /// Append a command while enforcing shared shelf-bottle/wash-bottle
    /// remaining volumes from all vessels on the bench.
    pub fn append_with_inventory(
        &mut self,
        command: LabCommand,
        inventory: &SharedInventory,
    ) -> Result<&TimelineEntry, String> {
        self.append_internal(command, Some(inventory))
    }

    fn append_internal(
        &mut self,
        command: LabCommand,
        inventory: Option<&SharedInventory>,
    ) -> Result<&TimelineEntry, String> {
        let next = apply_command(
            &self.data,
            &self.bottles,
            &self.solids,
            &self.current,
            &command,
            inventory,
        )?;
        let description = command.description(&self.data);
        self.entries.truncate(self.cursor);
        self.entries.push(TimelineEntry {
            command,
            input: next.input.clone(),
            dispensed_ml: next.dispensed_ml,
            vessel_id: next.vessel_id.clone(),
            description,
        });
        self.current = next;
        self.cursor = self.entries.len();
        self.entries
            .last()
            .ok_or_else(|| "appended timeline entry is missing".to_owned())
    }

    /// Check whether the next redoable command still fits the shared
    /// shelf-bottle/wash-bottle inventory.
    pub fn can_forward_with_inventory(&self, inventory: &SharedInventory) -> Result<(), String> {
        let Some(entry) = self.entries.get(self.cursor) else {
            return Err("no redoable input".to_owned());
        };
        match &entry.command {
            LabCommand::Pour {
                bottle_id,
                volume_ml,
            }
            | LabCommand::BuretteDrop {
                bottle_id,
                volume_ml,
            }
            | LabCommand::PipetteDispense {
                bottle_id,
                volume_ml,
            } => {
                let label = self
                    .bottles
                    .iter()
                    .find(|status| status.bottle.id == *bottle_id)
                    .map_or(bottle_id.as_str(), |status| status.bottle.label.as_str());
                if *volume_ml > inventory.bottle_remaining_ml(bottle_id) + 1.0e-9 {
                    return Err(format!(
                        "bottle `{label}` does not contain enough liquid to redo this addition"
                    ));
                }
            }
            LabCommand::AddWater { volume_ml } => {
                if *volume_ml > inventory.water_remaining_ml + 1.0e-9 {
                    return Err(
                        "wash bottle does not contain enough water to redo this addition"
                            .to_owned(),
                    );
                }
            }
            LabCommand::AddSolid { .. }
            | LabCommand::AddGas { .. }
            | LabCommand::SetTemperature { .. }
            | LabCommand::SetVessel { .. } => {}
        }
        Ok(())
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
            match apply_command(
                &self.data,
                &self.bottles,
                &self.solids,
                &state,
                &entry.command,
                None,
            ) {
                Ok(next) => state = next,
                Err(_) => break,
            }
        }
        self.current = state;
    }
}

fn apply_command(
    data: &GameData,
    bottles: &[BottleStatus],
    solids: &[SolidStatus],
    state: &AppliedState,
    command: &LabCommand,
    inventory: Option<&SharedInventory>,
) -> Result<AppliedState, String> {
    match command {
        LabCommand::Pour {
            bottle_id,
            volume_ml,
        }
        | LabCommand::BuretteDrop {
            bottle_id,
            volume_ml,
        }
        | LabCommand::PipetteDispense {
            bottle_id,
            volume_ml,
        } => add_solution(data, bottles, state, bottle_id, *volume_ml, inventory),
        LabCommand::AddWater { volume_ml } => {
            if !volume_ml.is_finite() || *volume_ml <= 0.0 {
                return Err("water volume must be finite and positive".to_owned());
            }
            let remaining = inventory.map_or(
                data.wash_bottle.capacity_ml - state.water_used_ml,
                SharedInventory::water_remaining_ml,
            );
            if *volume_ml > remaining + 1.0e-9 {
                return Err("wash bottle does not contain enough water for this pour".to_owned());
            }
            ensure_vessel_capacity(data, &state.vessel_id, state.dispensed_ml + *volume_ml)?;
            let mass_kg = water_mass_kg_for_ml(*volume_ml, data.bench_temperature_k)?;
            let mut next = state.clone();
            next.input.water_mass_kg += mass_kg;
            next.dispensed_ml += *volume_ml;
            next.water_used_ml += *volume_ml;
            refresh_gas_volume(data, &mut next);
            Ok(next)
        }
        LabCommand::AddSolid { solid_id, heaps } => {
            if *heaps == 0 {
                return Err("solid heap count must be positive".to_owned());
            }
            let status = solids
                .iter()
                .find(|status| status.solid.id == *solid_id)
                .ok_or_else(|| format!("unknown solid jar `{solid_id}`"))?;
            if let Some(reason) = &status.locked_reason {
                return Err(format!(
                    "solid jar `{}` is locked: {reason}",
                    status.solid.label
                ));
            }
            let mut next = state.clone();
            add_moles(
                &mut next.input.additions,
                &status.solid.formula,
                status.solid.heap_mol * f64::from(*heaps),
            );
            Ok(next)
        }
        LabCommand::AddGas { gas_id, amount_mol } => {
            if !amount_mol.is_finite() || *amount_mol <= 0.0 {
                return Err("gas amount must be finite and positive".to_owned());
            }
            if gas_id.trim().is_empty() {
                return Err("gas id must not be empty".to_owned());
            }
            let mut next = state.clone();
            add_gas(&mut next.input.initial_gases, gas_id, *amount_mol);
            Ok(next)
        }
        LabCommand::SetTemperature { temperature_k } => {
            if !temperature_k.is_finite() || *temperature_k <= 0.0 {
                return Err("temperature must be finite and positive".to_owned());
            }
            let mut next = state.clone();
            next.input.temperature_k = *temperature_k;
            Ok(next)
        }
        LabCommand::SetVessel { vessel_id } => {
            let vessel = data
                .vessel(vessel_id)
                .ok_or_else(|| format!("unknown vessel `{vessel_id}`"))?;
            if state.dispensed_ml > vessel.capacity_ml + 1.0e-9 {
                return Err(format!(
                    "{} cannot hold the tracked liquid volume",
                    vessel.label
                ));
            }
            let mut next = state.clone();
            next.vessel_id = vessel_id.clone();
            refresh_gas_volume(data, &mut next);
            Ok(next)
        }
    }
}

fn add_solution(
    data: &GameData,
    bottles: &[BottleStatus],
    state: &AppliedState,
    bottle_id: &str,
    volume_ml: f64,
    inventory: Option<&SharedInventory>,
) -> Result<AppliedState, String> {
    if !volume_ml.is_finite() || volume_ml <= 0.0 {
        return Err("pour volume must be finite and positive".to_owned());
    }
    let status = bottles
        .iter()
        .find(|status| status.bottle.id == bottle_id)
        .ok_or_else(|| format!("unknown bottle `{bottle_id}`"))?;
    if let Some(reason) = &status.locked_reason {
        return Err(format!(
            "bottle `{}` is locked: {reason}",
            status.bottle.label
        ));
    }
    let remaining = inventory.map_or_else(
        || {
            let used = state.bottle_used_ml.get(bottle_id).copied().unwrap_or(0.0);
            status.bottle.fill_ml - used
        },
        |inventory| inventory.bottle_remaining_ml(bottle_id),
    );
    if volume_ml > remaining + 1.0e-9 {
        return Err(format!(
            "bottle `{}` does not contain enough liquid for this addition",
            status.bottle.label
        ));
    }
    ensure_vessel_capacity(data, &state.vessel_id, state.dispensed_ml + volume_ml)?;
    let mut next = state.clone();
    let moles = status.bottle.moles_for_ml(volume_ml);
    add_moles(&mut next.input.additions, &status.bottle.formula, moles);
    next.dispensed_ml += volume_ml;
    *next
        .bottle_used_ml
        .entry(bottle_id.to_owned())
        .or_insert(0.0) += volume_ml;
    refresh_gas_volume(data, &mut next);
    Ok(next)
}

fn ensure_vessel_capacity(data: &GameData, vessel_id: &str, volume_ml: f64) -> Result<(), String> {
    let Some(vessel) = data.vessel(vessel_id) else {
        return Err(format!("unknown vessel `{vessel_id}`"));
    };
    if volume_ml > vessel.capacity_ml + 1.0e-9 {
        return Err(format!(
            "{} would overflow its {:.0} mL capacity",
            vessel.label, vessel.capacity_ml
        ));
    }
    Ok(())
}

fn refresh_gas_volume(data: &GameData, state: &mut AppliedState) {
    let capacity = data
        .vessel(&state.vessel_id)
        .map_or(0.0, |vessel| vessel.capacity_ml);
    state.input.gas_volume_m3 = headspace_volume_m3(capacity, state.dispensed_ml);
}

fn headspace_volume_m3(capacity_ml: f64, dispensed_ml: f64) -> f64 {
    ((capacity_ml - dispensed_ml).max(0.0)) * 1.0e-6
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

fn add_gas(gases: &mut Vec<GasAmount>, gas_id: &str, amount_mol: f64) {
    if let Some(existing) = gases.iter_mut().find(|gas| gas.gas_id == gas_id) {
        existing.amount_mol += amount_mol;
    } else {
        gases.push(GasAmount {
            gas_id: gas_id.to_owned(),
            amount_mol,
        });
        gases.sort_by(|left, right| left.gas_id.cmp(&right.gas_id));
    }
}

/// Initial sandbox engine input (initial water fill only).
pub fn initial_engine_input(data: &GameData) -> Result<EngineInput, String> {
    let setup = LabSetup::sandbox(data)?;
    let initial_mass = water_mass_kg_for_ml(setup.water_fill_ml, setup.temperature_k)?;
    let capacity = data
        .vessel(&setup.vessel_id)
        .map_or(0.0, |vessel| vessel.capacity_ml);
    Ok(EngineInput {
        water_mass_kg: initial_mass,
        additions: Vec::new(),
        temperature_k: setup.temperature_k,
        pressure_pa: setup.pressure_pa,
        gas_volume_m3: headspace_volume_m3(capacity, setup.water_fill_ml),
        initial_gases: Vec::new(),
    })
}

/// Build the initial engine input for an explicit setup.
pub fn engine_input_for_setup(data: &GameData, setup: &LabSetup) -> Result<EngineInput, String> {
    let vessel = data
        .vessel(&setup.vessel_id)
        .ok_or_else(|| format!("vessel `{}` is not defined", setup.vessel_id))?;
    let initial_mass = water_mass_kg_for_ml(setup.water_fill_ml, setup.temperature_k)?;
    let mut additions = setup.additions.clone();
    additions.sort_by(|left, right| left.formula.cmp(&right.formula));
    let mut initial_gases = setup.initial_gases.clone();
    initial_gases.sort_by(|left, right| left.gas_id.cmp(&right.gas_id));
    Ok(EngineInput {
        water_mass_kg: initial_mass,
        additions,
        temperature_k: setup.temperature_k,
        pressure_pa: setup.pressure_pa,
        gas_volume_m3: headspace_volume_m3(vessel.capacity_ml, setup.water_fill_ml),
        initial_gases,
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

    type CheckList = Vec<(String, Result<(), String>)>;

    fn checks(engine: &SolverEngine, data: &GameData) -> (CheckList, CheckList) {
        (engine.check_bottles(data), engine.check_solids(data))
    }

    fn setup_full() -> (Arc<GameData>, LabTimeline) {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let (bottle_checks, solid_checks) = checks(&engine, &data);
        let timeline = LabTimeline::new(data.clone(), bottle_checks).unwrap();
        let _ = solid_checks;
        (data, timeline)
    }

    fn setup_with_solids() -> (Arc<GameData>, LabTimeline) {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let (bottle_checks, solid_checks) = checks(&engine, &data);
        let setup = LabSetup::sandbox(&data).unwrap();
        let timeline =
            LabTimeline::with_setup(data.clone(), bottle_checks, solid_checks, setup).unwrap();
        (data, timeline)
    }

    fn solve(engine: &SolverEngine, timeline: &LabTimeline) -> crate::bench::protocol::EngineReply {
        run_job(
            engine,
            &EngineJob {
                seq: 0,
                pack_key: crate::bench::data::GAME_PACK_KEY.to_owned(),
                input: timeline.current_input().clone(),
                check_bottles: false,
            },
        )
    }

    #[test]
    fn poured_volume_times_concentration_equals_moles_within_tolerance() {
        let (data, mut timeline) = setup_full();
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
        assert!(total_volume_ml > 0.0);
        assert!((timeline.dispensed_ml() - data.initial_fill_ml - total_volume_ml).abs() < 1.0e-9);
    }

    #[test]
    fn drop_sequence_volume_times_concentration_equals_moles_within_tolerance() {
        let (data, mut timeline) = setup_full();
        let bottle = data.bottle("naoh_1_0").unwrap();
        let drop_ml = data.flow.drop_volume_ml;
        assert!((drop_ml - 0.05).abs() < 1.0e-12);
        for _ in 0..200 {
            timeline
                .append(LabCommand::BuretteDrop {
                    bottle_id: bottle.id.clone(),
                    volume_ml: drop_ml,
                })
                .unwrap();
        }
        let expected = 200.0 * drop_ml * bottle.concentration_mol_per_l / 1000.0;
        let delivered = timeline
            .current_input()
            .additions
            .iter()
            .find(|addition| addition.formula == bottle.formula)
            .unwrap()
            .amount_mol;
        let relative = (delivered - expected).abs() / expected;
        assert!(relative < 1.0e-9, "relative error {relative}");
        assert!((timeline.dispensed_ml() - data.initial_fill_ml - 10.0).abs() < 1.0e-9);
    }

    #[test]
    fn pipette_delivery_and_solid_heap_reach_engine_exactly() {
        let (data, mut timeline) = setup_with_solids();
        let bottle = data.bottle("hcl_0_1").unwrap();
        timeline
            .append(LabCommand::PipetteDispense {
                bottle_id: bottle.id.clone(),
                volume_ml: 5.0,
            })
            .unwrap();
        let solid = data.solid("cacl2").unwrap();
        timeline
            .append(LabCommand::AddSolid {
                solid_id: solid.id.clone(),
                heaps: 2,
            })
            .unwrap();
        let input = timeline.current_input();
        let hcl = input
            .additions
            .iter()
            .find(|addition| addition.formula == "HCl")
            .unwrap()
            .amount_mol;
        let cacl2 = input
            .additions
            .iter()
            .find(|addition| addition.formula == "CaCl2")
            .unwrap()
            .amount_mol;
        assert!((hcl - 5.0 * 0.1 / 1000.0).abs() < 1.0e-15);
        assert!((cacl2 - 2.0 * solid.heap_mol).abs() < 1.0e-15);
        assert!((solid.heap_mass_g() - 0.11098).abs() < 1.0e-12);
        assert_eq!(timeline.dispensed_ml(), data.initial_fill_ml + 5.0);
    }

    #[test]
    fn gas_headspace_and_vessel_change_are_part_of_engine_input() {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let (bottle_checks, solid_checks) = checks(&engine, &data);
        let setup =
            LabSetup::with_load(&data, "sealed_flask", 500.0, Vec::new(), Vec::new()).unwrap();
        let mut timeline =
            LabTimeline::with_setup(data.clone(), bottle_checks, solid_checks, setup).unwrap();
        assert!((timeline.headspace_ml() - 500.0).abs() < 1.0e-9);
        assert!((timeline.current_input().gas_volume_m3 - 500.0e-6).abs() < 1.0e-12);
        timeline
            .append(LabCommand::AddGas {
                gas_id: "co2_gas".to_owned(),
                amount_mol: 0.01,
            })
            .unwrap();
        assert_eq!(timeline.current_input().initial_gases.len(), 1);
        let smaller = timeline.append(LabCommand::SetVessel {
            vessel_id: "beaker".to_owned(),
        });
        assert!(smaller.is_err());
        timeline
            .append(LabCommand::AddWater { volume_ml: 100.0 })
            .unwrap();
        assert!((timeline.headspace_ml() - 400.0).abs() < 1.0e-9);
    }

    #[test]
    fn overflow_and_locked_reagent_are_refused() {
        let (data, mut timeline) = setup_full();
        let status = timeline.bottle_status("h2so4_0_1").unwrap();
        assert!(!status.is_unlocked());
        let reason = status.locked_reason.clone().unwrap();
        let error = timeline
            .append(LabCommand::Pour {
                bottle_id: "h2so4_0_1".to_owned(),
                volume_ml: 1.0,
            })
            .unwrap_err();
        assert!(error.contains(&reason), "{error} should contain {reason}");
        let error = timeline
            .append(LabCommand::AddWater { volume_ml: 1000.0 })
            .unwrap_err();
        assert!(
            error.contains("capacity") || error.contains("enough water"),
            "{error}"
        );
        assert_eq!(timeline.cursor(), 0);
        let _ = data;
    }

    #[test]
    fn wash_bottle_adds_density_derived_water_mass() {
        let (data, mut timeline) = setup_full();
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
    fn fixed_step_pours_solve_each_increment_and_curve_falls_monotonically() {
        let (data, mut timeline) = setup_full();
        let engine = SolverEngine::load_embedded().unwrap();
        let step_s = data.sim.fixed_step_s();
        let mut curve = Vec::new();
        curve.push(solve(&engine, &timeline).result.unwrap().ph.unwrap());
        let volume_per_step = data.bottle_flow_ml_per_s(80.0) * step_s;
        for _ in 0..8 {
            timeline
                .append(LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: volume_per_step,
                })
                .unwrap();
            curve.push(solve(&engine, &timeline).result.unwrap().ph.unwrap());
        }
        for pair in curve.windows(2) {
            assert!(pair[1] < pair[0], "pH curve did not fall: {curve:?}");
        }
        assert_eq!(curve.len(), 9);
        assert!(curve[0] > 6.9 && curve[8] < 2.3, "curve {curve:?}");
    }

    #[test]
    fn rewind_and_replay_reproduce_identical_engine_results() {
        let (data, mut timeline) = setup_full();
        let engine = SolverEngine::load_embedded().unwrap();
        let commands: Vec<LabCommand> = (1..=6)
            .map(|index| LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: f64::from(index) * 0.37,
            })
            .collect();
        let mut first = Vec::new();
        for command in &commands {
            timeline.append(command.clone()).unwrap();
            first.push(solve(&engine, &timeline).result.unwrap());
        }
        while timeline.rewind_one() {}
        assert_eq!(timeline.cursor(), 0);
        assert!(timeline.can_forward());
        let mut replayed = Vec::new();
        while timeline.forward_one() {
            replayed.push(solve(&engine, &timeline).result.unwrap());
        }
        assert_eq!(first, replayed);
        let _ = data;
    }

    #[test]
    fn empty_flask_prepares_independent_custom_solution() {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let (bottle_checks, solid_checks) = checks(&engine, &data);
        let beaker_setup = LabSetup::sandbox(&data).unwrap();
        let flask_setup =
            LabSetup::with_load(&data, "flask_a", 0.0, Vec::new(), Vec::new()).unwrap();
        let beaker = LabTimeline::with_setup(
            data.clone(),
            bottle_checks.clone(),
            solid_checks.clone(),
            beaker_setup,
        )
        .unwrap();
        let mut flask =
            LabTimeline::with_setup(data.clone(), bottle_checks, solid_checks, flask_setup)
                .unwrap();
        assert_eq!(flask.dispensed_ml(), 0.0);
        assert_eq!(flask.current_input().water_mass_kg, 0.0);
        assert!((beaker.dispensed_ml() - 100.0).abs() < 1.0e-12);

        let inventory = SharedInventory::from_timelines(&data, [&beaker, &flask]);
        flask
            .append_with_inventory(LabCommand::AddWater { volume_ml: 100.0 }, &inventory)
            .unwrap();
        let expected_water = sim_core::water::liquid_water_density_0_1mpa(data.bench_temperature_k)
            .unwrap()
            * 100.0e-6;
        assert!(
            (flask.current_input().water_mass_kg - expected_water).abs()
                <= expected_water * 1.0e-12
        );
        assert!(
            (beaker.current_input().water_mass_kg - expected_water).abs()
                <= expected_water * 1.0e-12
        );

        let inventory = SharedInventory::from_timelines(&data, [&beaker, &flask]);
        flask
            .append_with_inventory(
                LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: 5.0,
                },
                &inventory,
            )
            .unwrap();
        let hcl = flask
            .current_input()
            .additions
            .iter()
            .find(|addition| addition.formula == "HCl")
            .unwrap()
            .amount_mol;
        assert!((hcl - 5.0 * 0.1 / 1000.0).abs() < 1.0e-15);
        assert!((flask.dispensed_ml() - 105.0).abs() < 1.0e-12);
        assert!(
            beaker
                .current_input()
                .additions
                .iter()
                .all(|addition| addition.formula != "HCl")
        );
        let science = engine.solve(flask.current_input()).unwrap();
        assert!(science.ph.is_some());
        assert!(science.residuals.converged);
    }

    #[test]
    fn shared_bottle_and_wash_inventory_across_vessels_and_redo_gate() {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let (bottle_checks, solid_checks) = checks(&engine, &data);
        let setup_a = LabSetup::with_load(&data, "flask_a", 0.0, Vec::new(), Vec::new()).unwrap();
        let setup_b = LabSetup::with_load(&data, "flask_b", 0.0, Vec::new(), Vec::new()).unwrap();
        let setup_beaker = LabSetup::sandbox(&data).unwrap();
        let mut flask_a = LabTimeline::with_setup(
            data.clone(),
            bottle_checks.clone(),
            solid_checks.clone(),
            setup_a,
        )
        .unwrap();
        let mut flask_b = LabTimeline::with_setup(
            data.clone(),
            bottle_checks.clone(),
            solid_checks.clone(),
            setup_b,
        )
        .unwrap();
        let mut beaker =
            LabTimeline::with_setup(data.clone(), bottle_checks, solid_checks, setup_beaker)
                .unwrap();

        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b, &beaker]);
        assert!((inventory.water_remaining_ml() - 500.0).abs() < 1.0e-12);
        flask_a
            .append_with_inventory(
                LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: 200.0,
                },
                &inventory,
            )
            .unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b, &beaker]);
        flask_b
            .append_with_inventory(
                LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: 200.0,
                },
                &inventory,
            )
            .unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b, &beaker]);
        assert!((inventory.bottle_remaining_ml("hcl_0_1") - 100.0).abs() < 1.0e-12);
        let error = flask_b
            .append_with_inventory(
                LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: 101.0,
                },
                &inventory,
            )
            .unwrap_err();
        assert!(error.contains("enough liquid"), "{error}");

        assert!(flask_a.rewind_one());
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b, &beaker]);
        assert!((inventory.bottle_remaining_ml("hcl_0_1") - 300.0).abs() < 1.0e-12);
        flask_b
            .append_with_inventory(
                LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: 50.0,
                },
                &inventory,
            )
            .unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b, &beaker]);
        assert!((inventory.bottle_remaining_ml("hcl_0_1") - 250.0).abs() < 1.0e-12);
        beaker
            .append_with_inventory(
                LabCommand::Pour {
                    bottle_id: "hcl_0_1".to_owned(),
                    volume_ml: 100.0,
                },
                &inventory,
            )
            .unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b, &beaker]);
        assert!((inventory.bottle_remaining_ml("hcl_0_1") - 150.0).abs() < 1.0e-12);
        let error = flask_a.can_forward_with_inventory(&inventory).unwrap_err();
        assert!(error.contains("enough liquid"), "{error}");
    }

    #[test]
    fn shared_wash_bottle_inventory_across_vessels() {
        let data = Arc::new(GameData::load_embedded().unwrap());
        let engine = SolverEngine::load_embedded().unwrap();
        let (bottle_checks, solid_checks) = checks(&engine, &data);
        let setup_a = LabSetup::with_load(&data, "flask_a", 0.0, Vec::new(), Vec::new()).unwrap();
        let setup_b = LabSetup::with_load(&data, "flask_b", 0.0, Vec::new(), Vec::new()).unwrap();
        let mut flask_a = LabTimeline::with_setup(
            data.clone(),
            bottle_checks.clone(),
            solid_checks.clone(),
            setup_a,
        )
        .unwrap();
        let mut flask_b =
            LabTimeline::with_setup(data.clone(), bottle_checks, solid_checks, setup_b).unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b]);
        flask_a
            .append_with_inventory(LabCommand::AddWater { volume_ml: 200.0 }, &inventory)
            .unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b]);
        flask_b
            .append_with_inventory(LabCommand::AddWater { volume_ml: 250.0 }, &inventory)
            .unwrap();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b]);
        assert!((inventory.water_remaining_ml() - 50.0).abs() < 1.0e-12);
        let error = flask_b
            .append_with_inventory(LabCommand::AddWater { volume_ml: 51.0 }, &inventory)
            .unwrap_err();
        assert!(error.contains("enough water"), "{error}");
        flask_b.rewind_one();
        let inventory = SharedInventory::from_timelines(&data, [&flask_a, &flask_b]);
        assert!((inventory.water_remaining_ml() - 300.0).abs() < 1.0e-12);
    }

    #[test]
    fn appending_after_rewind_discards_redo_branch() {
        let (_data, mut timeline) = setup_full();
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
