//! Direct-manipulation game bench screen (M-A: vessel, tilt-to-pour, pH probe
//! and live pH curve). All physical values come from worker solver replies.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::challenge::{ChallengeDef, ChallengeEvaluation, evaluate_challenge};
use super::data::{GAME_PACK_KEY, GameData, RgbColour, VesselSpec, VesselStyle};
use super::effects::{blend_solution_colour, effect_targets};
use super::mystery::{MysteryCandidate, MysteryCase};
use super::notebook::{notebook_entries, notebook_markdown};
use super::protocol::{EngineInput, EngineJob, EngineScience};
use super::render::{
    BALANCE_PAN, BURETTE_LOAD_ZONE, BURETTE_TIP, BottlePose, BubblePose, DESIGN_HEIGHT,
    DESIGN_WIDTH, DPoint, DropPose, FLAME_KNOB, GAS_VALVE_CENTER, METER_RECT, PipetteDragVisual,
    ProbePose, STIR_BUTTON, STOPCOCK_HANDLE, STOPCOCK_PIVOT, SceneLayout, SceneVisual,
    VesselGeometry, WASTE_RECT, attached_probe_pose, install_scene_pipeline, paint_scene,
    parked_probe_pose, parked_thermometer_pose, pipette_center, point_in_rect, shelf_bottle_center,
    solid_jar_center, wash_bottle_center,
};
use super::scene::{
    AccuracyBadge, QuantityInspector, QuantityView, SceneExtras, SceneTree, build_scene_tree,
    build_scene_tree_with,
};
use super::session::{LabCommand, LabSetup, LabTimeline, SharedInventory, engine_input_for_setup};
use super::sound::{SoundCue, play as play_sound};
use super::worker::{ClientEvent, SolverClient};

const PANEL_WIDTH: f32 = 342.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolKind {
    Bottle(usize),
    Wash,
    Pipette(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeKind {
    Ph,
    Thermometer,
}

#[derive(Debug, Clone)]
struct ToolDrag {
    kind: ToolKind,
    grab_offset: DPoint,
    press_pointer: DPoint,
    moved: bool,
    docked: bool,
    center: DPoint,
    angle_deg: f32,
    tilt_deg: f32,
}

#[derive(Debug, Clone)]
struct ProbeDrag {
    kind: ProbeKind,
    grab_offset: DPoint,
    press_pointer: DPoint,
    moved: bool,
    was_attached: bool,
    handle: DPoint,
    tip: DPoint,
}

#[derive(Debug, Clone)]
struct ReturnAnim {
    kind: ToolKind,
    from_center: DPoint,
    from_angle_deg: f32,
    started_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressTarget {
    Meter,
    Vessel(usize),
    Tool(ToolKind),
    LockedBottle(usize),
    SolidJar(usize),
    Burette,
    Waste,
}

#[derive(Debug, Clone, Copy)]
struct VesselDrag {
    index: usize,
    offset: DPoint,
    press_pointer: DPoint,
    moved: bool,
}

#[derive(Debug, Clone, Copy)]
struct BuretteDrag {
    pivot: DPoint,
    angle_deg: f32,
    moved: bool,
}

#[derive(Debug, Clone, Copy)]
struct DropAnim {
    started_s: f64,
    target_x: f32,
    target_y: f32,
    colour: RgbColour,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingTarget {
    Bootstrap,
    State { vessel: usize, index: usize },
}

#[derive(Debug, Clone, Copy)]
struct PendingJob {
    seq: u64,
    target: PendingTarget,
}

#[derive(Debug, Clone)]
struct VesselRuntime {
    spec_id: String,
    label: String,
    setup: LabSetup,
    timeline: Option<LabTimeline>,
    results: Vec<Option<Result<EngineScience, String>>>,
    position: DPoint,
    home_position: DPoint,
}

/// Persistent game-bench screen.
pub struct BenchScreen {
    data: Option<Arc<GameData>>,
    client: Option<SolverClient>,
    setup_error: Option<String>,
    vessels: Vec<VesselRuntime>,
    active_vessel: usize,
    bottle_checks: Vec<(String, Result<(), String>)>,
    pending: Option<PendingJob>,
    next_seq: u64,
    solver_last_ms: Option<f64>,
    last_reply_s: Option<f64>,
    message: Option<String>,
    selected_inspector_id: Option<String>,
    probe_attached: bool,
    thermometer_attached: bool,
    drag_tool: Option<ToolDrag>,
    drag_probe: Option<ProbeDrag>,
    drag_vessel: Option<VesselDrag>,
    press_target: Option<PressTarget>,
    press_pointer: Option<DPoint>,
    return_anim: Option<ReturnAnim>,
    next_step_at: Option<f64>,
    solid_checks: Vec<(String, Result<(), String>)>,
    challenge_def: Option<ChallengeDef>,
    challenge_eval: Option<ChallengeEvaluation>,
    mystery_def: Option<MysteryCase>,
    mystery_candidates: Vec<MysteryCandidate>,
    mystery_choice: Option<String>,
    mystery_solved: bool,
    mystery_feedback: Option<String>,
    challenge_reported_ph: Option<f64>,
    challenge_submitted: bool,
    allowed_bottles: Option<BTreeSet<String>>,
    allowed_tools: Option<BTreeSet<String>>,
    science_view: bool,
    sound_enabled: bool,
    stirring: bool,
    carried_heap: Option<usize>,
    pipette_fills: Vec<Option<usize>>,
    burette_bottle: Option<usize>,
    burette_remaining_ml: f64,
    burette_drag: Option<BuretteDrag>,
    burette_angle_deg: f32,
    drop_budget_ml: f64,
    drops: Vec<DropAnim>,
    gas_valve_hold: bool,
    valve_next_at: Option<f64>,
    heater_hold: bool,
    heater_next_at: Option<f64>,
    last_tick_s: Option<f64>,
}

impl std::fmt::Debug for BenchScreen {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BenchScreen")
            .field("has_timeline", &self.active_timeline().is_some())
            .field("vessels", &self.vessels.len())
            .field("active_vessel", &self.active_vessel)
            .field("pending", &self.pending)
            .finish_non_exhaustive()
    }
}

impl BenchScreen {
    /// Create the bench and start the solver worker.
    #[must_use]
    pub fn new() -> Self {
        Self::new_internal(None)
    }

    /// Create a challenge bench with the challenge's initial vessel loading
    /// and restricted reagents/tools.
    #[must_use]
    pub fn new_challenge(def: &ChallengeDef) -> Self {
        let setup = GameData::load_embedded()
            .ok()
            .and_then(|data| def.setup(&data).ok());
        let mut screen = Self::new_internal(setup);
        screen.challenge_def = Some(def.clone());
        screen.allowed_bottles = Some(def.available_bottles.iter().cloned().collect());
        screen.allowed_tools = Some(def.available_tools.iter().cloned().collect());
        screen
    }

    /// Create a mystery bench with hidden initial loading and restricted test
    /// reagents/tools. The composition is not shown in the friendly bench.
    #[must_use]
    pub fn new_mystery(case: &MysteryCase, candidates: &[MysteryCandidate]) -> Self {
        let setup = GameData::load_embedded()
            .ok()
            .and_then(|data| case.setup(&data).ok());
        let mut screen = Self::new_internal(setup);
        screen.mystery_def = Some(case.clone());
        screen.mystery_candidates = candidates.to_vec();
        screen.allowed_bottles = Some(case.available_bottles.iter().cloned().collect());
        screen.allowed_tools = Some(case.available_tools.iter().cloned().collect());
        screen
    }

    fn new_internal(start_setup: Option<LabSetup>) -> Self {
        let mut screen = Self {
            data: None,
            client: None,
            setup_error: None,
            vessels: Vec::new(),
            active_vessel: 0,
            bottle_checks: Vec::new(),
            pending: None,
            next_seq: 1,
            solver_last_ms: None,
            last_reply_s: None,
            message: None,
            selected_inspector_id: None,
            probe_attached: false,
            thermometer_attached: false,
            drag_tool: None,
            drag_probe: None,
            drag_vessel: None,
            press_target: None,
            press_pointer: None,
            return_anim: None,
            next_step_at: None,
            solid_checks: Vec::new(),
            challenge_def: None,
            challenge_eval: None,
            mystery_def: None,
            mystery_candidates: Vec::new(),
            mystery_choice: None,
            mystery_solved: false,
            mystery_feedback: None,
            challenge_reported_ph: None,
            challenge_submitted: false,
            allowed_bottles: None,
            allowed_tools: None,
            science_view: false,
            sound_enabled: false,
            stirring: false,
            carried_heap: None,
            pipette_fills: Vec::new(),
            burette_bottle: None,
            burette_remaining_ml: 0.0,
            burette_drag: None,
            burette_angle_deg: 0.0,
            drop_budget_ml: 0.0,
            drops: Vec::new(),
            gas_valve_hold: false,
            valve_next_at: None,
            heater_hold: false,
            heater_next_at: None,
            last_tick_s: None,
        };
        match GameData::load_embedded() {
            Ok(data) => {
                if let Some(setup) = start_setup {
                    let label = data
                        .vessel(&setup.vessel_id)
                        .map(|vessel| vessel.label.clone())
                        .unwrap_or_else(|| setup.vessel_id.clone());
                    let position = DPoint::new(480.0, 652.0);
                    screen.vessels.push(VesselRuntime {
                        spec_id: setup.vessel_id.clone(),
                        label,
                        setup,
                        timeline: None,
                        results: Vec::new(),
                        position,
                        home_position: position,
                    });
                } else {
                    for entry in &data.sandbox_vessels {
                        match LabSetup::with_load(
                            &data,
                            &entry.vessel_id,
                            entry.initial_fill_ml,
                            Vec::new(),
                            Vec::new(),
                        ) {
                            Ok(setup) => {
                                let position = DPoint::new(entry.x, entry.bottom_y);
                                screen.vessels.push(VesselRuntime {
                                    spec_id: entry.vessel_id.clone(),
                                    label: entry.label.clone(),
                                    setup,
                                    timeline: None,
                                    results: Vec::new(),
                                    position,
                                    home_position: position,
                                });
                            }
                            Err(error) => {
                                screen.setup_error = Some(error);
                                return screen;
                            }
                        }
                    }
                }
                if screen.vessels.is_empty() {
                    screen.setup_error = Some("game data defines no bench vessels".to_owned());
                    return screen;
                }
                screen.pipette_fills = vec![None; data.pipette_volumes_ml.len()];
                screen.burette_bottle = data
                    .bottles
                    .iter()
                    .position(|bottle| bottle.id == data.burette_default_bottle);
                screen.burette_remaining_ml = data.burette_capacity_ml;
                screen.data = Some(Arc::new(data));
            }
            Err(error) => {
                screen.setup_error = Some(format!("game data failed to load: {error}"));
                return screen;
            }
        }
        match SolverClient::spawn() {
            Ok(client) => {
                screen.client = Some(client);
                screen.submit_bootstrap();
            }
            Err(error) => {
                screen.setup_error = Some(format!("solver worker unavailable: {error}"));
            }
        }
        screen
    }

    fn fixed_vessel_mode(&self) -> bool {
        self.challenge_def.is_some() || self.mystery_def.is_some()
    }

    fn active_slot(&self) -> Option<&VesselRuntime> {
        self.vessels.get(self.active_vessel)
    }

    fn active_slot_mut(&mut self) -> Option<&mut VesselRuntime> {
        self.vessels.get_mut(self.active_vessel)
    }

    fn active_timeline(&self) -> Option<&LabTimeline> {
        self.active_slot().and_then(|slot| slot.timeline.as_ref())
    }

    fn active_timeline_mut(&mut self) -> Option<&mut LabTimeline> {
        self.active_slot_mut()
            .and_then(|slot| slot.timeline.as_mut())
    }

    fn active_results(&self) -> &[Option<Result<EngineScience, String>>] {
        self.active_slot()
            .map_or(&[], |slot| slot.results.as_slice())
    }

    fn slot_spec(&self, index: usize) -> Option<&VesselSpec> {
        let data = self.data.as_ref()?;
        let slot = self.vessels.get(index)?;
        data.vessel(&slot.spec_id)
    }

    fn vessel_geometry(&self, index: usize) -> Option<VesselGeometry> {
        let spec = self.slot_spec(index)?;
        let slot = self.vessels.get(index)?;
        Some(VesselGeometry::from_spec_at(
            spec,
            slot.position.x,
            slot.position.y,
        ))
    }

    fn shared_inventory(&self) -> Option<SharedInventory> {
        let data = self.data.as_ref()?;
        let timelines: Vec<&LabTimeline> = self
            .vessels
            .iter()
            .filter_map(|slot| slot.timeline.as_ref())
            .collect();
        if timelines.is_empty() {
            return None;
        }
        Some(SharedInventory::from_timelines(data, timelines))
    }

    /// Whether this screen is a challenge.
    #[must_use]
    pub fn challenge_title(&self) -> Option<&str> {
        self.challenge_def.as_ref().map(|def| def.title.as_str())
    }
    /// True while a mystery is unsolved (hidden composition must not leak).
    #[must_use]
    pub fn mystery_locked(&self) -> bool {
        self.mystery_def.is_some() && !self.mystery_solved
    }

    /// Install the wgpu paint pipeline. Call once from the eframe creation
    /// context; headless tests skip this and never execute GPU callbacks.
    pub fn install_renderer(render_state: &egui_wgpu::RenderState) {
        install_scene_pipeline(render_state);
    }

    fn submit_bootstrap(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let Some(slot) = self.vessels.first() else {
            self.setup_error = Some("game data defines no bench vessels".to_owned());
            return;
        };
        let input = match engine_input_for_setup(data, &slot.setup) {
            Ok(input) => input,
            Err(error) => {
                self.setup_error = Some(error);
                return;
            }
        };
        self.submit_job(PendingTarget::Bootstrap, input, true);
    }

    fn submit_job(&mut self, target: PendingTarget, input: EngineInput, check_bottles: bool) {
        let Some(client) = self.client.as_ref() else {
            return;
        };
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        let job = EngineJob {
            seq,
            pack_key: GAME_PACK_KEY.to_owned(),
            input,
            check_bottles,
        };
        match client.submit(job) {
            Ok(()) => self.pending = Some(PendingJob { seq, target }),
            Err(error) => self.handle_submit_failure(target, error),
        }
    }

    fn handle_submit_failure(&mut self, target: PendingTarget, error: String) {
        match target {
            PendingTarget::Bootstrap => {
                self.setup_error = Some(error);
            }
            PendingTarget::State { vessel, index } => {
                if let Some(slot) = self
                    .vessels
                    .get_mut(vessel)
                    .and_then(|slot| slot.results.get_mut(index))
                {
                    *slot = Some(Err(error.clone()));
                }
                self.message = Some(error);
            }
        }
    }

    fn poll_worker(&mut self, now_s: f64) {
        let Some(client) = self.client.as_ref() else {
            return;
        };
        let mut events = Vec::new();
        while let Some(event) = client.try_recv() {
            events.push(event);
        }
        for event in events {
            match event {
                ClientEvent::Reply(reply) => {
                    let Some(pending) = self.pending else {
                        continue;
                    };
                    if pending.seq != reply.seq {
                        continue;
                    }
                    self.pending = None;
                    self.solver_last_ms = reply.solve_ms;
                    match pending.target {
                        PendingTarget::Bootstrap => {
                            self.last_reply_s = Some(now_s);
                            self.finish_bootstrap(*reply);
                        }
                        PendingTarget::State { vessel, index } => {
                            if vessel == self.active_vessel {
                                self.last_reply_s = Some(now_s);
                            }
                            if let Some(slot) = self.vessels.get_mut(vessel)
                                && let Some(entry) = slot.results.get_mut(index)
                            {
                                *entry = Some(reply.result);
                            }
                            if vessel == self.active_vessel
                                && self
                                    .active_timeline()
                                    .is_some_and(|timeline| timeline.cursor() == index)
                            {
                                self.refresh_challenge_eval();
                            }
                        }
                    }
                }
                ClientEvent::TransportError(error) => {
                    self.message = Some(error.clone());
                    if let Some(pending) = self.pending.take() {
                        match pending.target {
                            PendingTarget::Bootstrap => self.setup_error = Some(error),
                            PendingTarget::State { vessel, index } => {
                                if let Some(slot) = self.vessels.get_mut(vessel)
                                    && let Some(entry) = slot.results.get_mut(index)
                                {
                                    *entry = Some(Err(error));
                                }
                            }
                        }
                    }
                }
            }
        }
        if self.pending.is_none() {
            self.request_active_state_if_missing();
        }
    }

    fn finish_bootstrap(&mut self, reply: super::protocol::EngineReply) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        if let Some((_, Err(error))) = reply
            .bottle_checks
            .iter()
            .find(|(id, result)| id == "_data" && result.is_err())
        {
            self.setup_error = Some(error.clone());
            return;
        }
        if reply.bottle_checks.is_empty() {
            self.setup_error =
                Some("solver worker returned no bottle acceptance checks".to_owned());
            return;
        }
        if let Some((_, Err(error))) = reply
            .solid_checks
            .iter()
            .find(|(id, result)| id == "_data" && result.is_err())
        {
            self.setup_error = Some(error.clone());
            return;
        }
        let setups: Vec<LabSetup> = self.vessels.iter().map(|slot| slot.setup.clone()).collect();
        let mut built = Vec::with_capacity(setups.len());
        for setup in setups {
            match LabTimeline::with_setup(
                Arc::clone(data),
                reply.bottle_checks.clone(),
                reply.solid_checks.clone(),
                setup,
            ) {
                Ok(timeline) => built.push(timeline),
                Err(error) => {
                    self.setup_error = Some(error);
                    return;
                }
            }
        }
        self.bottle_checks = reply.bottle_checks;
        self.solid_checks = reply.solid_checks;
        for (index, timeline) in built.into_iter().enumerate() {
            let slot = &mut self.vessels[index];
            slot.timeline = Some(timeline);
            slot.results = vec![None];
        }
        if let Some(first) = self.vessels.first_mut() {
            first.results = vec![Some(reply.result)];
            if let Some(Err(error)) = first.results.first().and_then(Option::as_ref) {
                self.message = Some(error.clone());
            }
        }
        self.refresh_challenge_eval();
        if self.pending.is_none() {
            self.request_active_state_if_missing();
        }
    }

    fn refresh_challenge_eval(&mut self) {
        let Some(def) = self.challenge_def.as_ref() else {
            self.challenge_eval = None;
            return;
        };
        let Some(timeline) = self.active_timeline() else {
            return;
        };
        let cursor = timeline.cursor();
        let input = timeline.input_at(cursor).cloned();
        let science = self
            .active_results()
            .get(cursor)
            .and_then(Option::as_ref)
            .and_then(|result| result.as_ref().ok())
            .cloned();
        self.challenge_eval = match (input, science) {
            (Some(input), Some(science)) => Some(evaluate_challenge(
                def,
                &input,
                &science,
                self.challenge_reported_ph,
            )),
            _ => Some(super::challenge::empty_evaluation()),
        };
    }

    fn append_command(&mut self, command: LabCommand, now_s: f64) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let Some(inventory) = self.shared_inventory() else {
            self.message = Some("Bench timeline is not ready yet.".to_owned());
            return false;
        };
        let cursor = {
            let Some(slot) = self.vessels.get_mut(self.active_vessel) else {
                return false;
            };
            let Some(timeline) = slot.timeline.as_mut() else {
                return false;
            };
            if let Err(error) = timeline.append_with_inventory(command, &inventory) {
                self.message = Some(error);
                return false;
            }
            let cursor = timeline.cursor();
            let len = timeline.len();
            slot.results.truncate(len);
            if slot.results.len() < len {
                slot.results.resize(len, None);
            }
            slot.results.push(None);
            cursor
        };
        self.return_anim = None;
        self.message = None;
        self.request_state(cursor);
        let _ = now_s;
        true
    }

    fn request_state(&mut self, index: usize) {
        let _ = self.request_state_for(self.active_vessel, index);
    }

    fn request_state_for(&mut self, vessel_index: usize, index: usize) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let input = {
            let Some(slot) = self.vessels.get(vessel_index) else {
                return false;
            };
            let Some(timeline) = slot.timeline.as_ref() else {
                return false;
            };
            if slot.results.get(index).is_some_and(Option::is_some) {
                return false;
            }
            let Some(input) = timeline.input_at(index).cloned() else {
                return false;
            };
            if input.water_mass_kg <= 0.0 {
                return false;
            }
            input
        };
        self.submit_job(
            PendingTarget::State {
                vessel: vessel_index,
                index,
            },
            input,
            false,
        );
        true
    }

    fn request_active_state_if_missing(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let Some(cursor) = self.active_timeline().map(LabTimeline::cursor) else {
            return;
        };
        let _ = self.request_state_for(self.active_vessel, cursor);
    }

    fn reset_bench(&mut self) {
        let Some(data) = self.data.clone() else {
            return;
        };
        self.pending = None;
        self.drag_tool = None;
        self.drag_probe = None;
        self.drag_vessel = None;
        self.press_target = None;
        self.press_pointer = None;
        self.return_anim = None;
        self.next_step_at = None;
        self.last_reply_s = None;
        self.probe_attached = false;
        self.thermometer_attached = false;
        self.stirring = false;
        self.carried_heap = None;
        self.burette_drag = None;
        self.burette_angle_deg = 0.0;
        self.drop_budget_ml = 0.0;
        self.drops.clear();
        self.gas_valve_hold = false;
        self.heater_hold = false;
        self.heater_next_at = None;
        self.challenge_reported_ph = None;
        self.challenge_submitted = false;
        self.challenge_eval = None;
        self.mystery_choice = None;
        self.mystery_solved = false;
        self.mystery_feedback = None;
        self.pipette_fills = vec![None; self.pipette_fills.len()];
        self.burette_remaining_ml = data.burette_capacity_ml;
        self.message = None;
        self.selected_inspector_id = None;
        self.active_vessel = 0;
        let mut failure = None;
        for slot in &mut self.vessels {
            slot.position = slot.home_position;
            match LabTimeline::with_setup(
                Arc::clone(&data),
                self.bottle_checks.clone(),
                self.solid_checks.clone(),
                slot.setup.clone(),
            ) {
                Ok(timeline) => {
                    slot.timeline = Some(timeline);
                    slot.results = vec![None];
                }
                Err(error) => {
                    slot.timeline = None;
                    failure = Some(error);
                }
            }
        }
        if let Some(error) = failure {
            self.message = Some(error);
        } else {
            self.request_state(0);
        }
    }

    fn slot_science(&self, vessel_index: usize) -> Option<&EngineScience> {
        let slot = self.vessels.get(vessel_index)?;
        let timeline = slot.timeline.as_ref()?;
        let cursor = timeline.cursor();
        for index in (0..=cursor).rev() {
            if let Some(Some(Ok(science))) = slot.results.get(index) {
                return Some(science);
            }
        }
        None
    }

    fn slot_result(&self, vessel_index: usize) -> Option<&Result<EngineScience, String>> {
        let slot = self.vessels.get(vessel_index)?;
        let timeline = slot.timeline.as_ref()?;
        let cursor = timeline.cursor();
        for index in (0..=cursor).rev() {
            if let Some(result) = slot.results.get(index).and_then(Option::as_ref) {
                return Some(result);
            }
        }
        None
    }

    fn latest_science(&self) -> Option<&EngineScience> {
        self.slot_science(self.active_vessel)
    }

    fn latest_result(&self) -> Option<&Result<EngineScience, String>> {
        self.slot_result(self.active_vessel)
    }

    fn current_vessel_spec(&self) -> Option<&VesselSpec> {
        let data = self.data.as_ref()?;
        self.active_slot()
            .and_then(|slot| data.vessel(&slot.spec_id))
            .or_else(|| data.vessel(&data.initial_vessel))
    }

    fn current_fill_fraction(&self) -> f32 {
        let Some(vessel) = self.current_vessel_spec() else {
            return 0.0;
        };
        let volume = self
            .active_timeline()
            .map(LabTimeline::dispensed_ml)
            .or_else(|| self.active_slot().map(|slot| slot.setup.water_fill_ml))
            .unwrap_or(0.0);
        (volume / vessel.capacity_ml).clamp(0.0, 1.0) as f32
    }

    fn scene_tree(&self) -> Option<SceneTree> {
        let data = self.data.as_ref()?;
        let timeline = self.active_timeline()?;
        let has_solvent = timeline.current_input().water_mass_kg > 0.0;
        let burette_bottle = self
            .burette_bottle
            .and_then(|index| data.bottles.get(index));
        let carried_solid = self.carried_heap.and_then(|index| data.solids.get(index));
        Some(build_scene_tree_with(
            data,
            timeline,
            self.latest_science(),
            self.probe_attached && has_solvent,
            SceneExtras {
                thermometer_attached: self.thermometer_attached && has_solvent,
                carried_solid,
                burette_bottle,
                burette_remaining_ml: self.burette_remaining_ml,
            },
        ))
    }

    fn inspect(&mut self, id: &str) {
        self.selected_inspector_id = Some(id.to_owned());
    }

    fn cue(&self, cue: SoundCue) {
        if self.sound_enabled {
            play_sound(cue);
        }
    }

    fn open_quantity(&mut self, id: &str) {
        if let Some(tree) = self.scene_tree() {
            if tree.number(id).is_some() {
                self.inspect(id);
            } else {
                self.message =
                    Some("No solver value is available for that reading yet.".to_owned());
            }
        }
    }

    fn tool_allowed(&self, key: &str) -> bool {
        self.allowed_tools
            .as_ref()
            .is_none_or(|tools| tools.contains(key))
    }

    fn bottle_allowed(&self, index: usize) -> bool {
        let Some(data) = self.data.as_ref() else {
            return false;
        };
        let Some(bottle) = data.bottles.get(index) else {
            return false;
        };
        self.allowed_bottles
            .as_ref()
            .is_none_or(|bottles| bottles.contains(&bottle.id))
    }

    fn remaining_for_kind(&self, kind: ToolKind) -> f64 {
        let Some(inventory) = self.shared_inventory() else {
            return 0.0;
        };
        match kind {
            ToolKind::Bottle(index) => self
                .data
                .as_ref()
                .and_then(|data| data.bottles.get(index))
                .map_or(0.0, |bottle| inventory.bottle_remaining_ml(&bottle.id)),
            ToolKind::Wash => inventory.water_remaining_ml(),
            ToolKind::Pipette(_) => 0.0,
        }
    }

    fn tool_shelf_center(&self, kind: ToolKind) -> DPoint {
        match kind {
            ToolKind::Bottle(index) => shelf_bottle_center(index),
            ToolKind::Wash => wash_bottle_center(),
            ToolKind::Pipette(slot) => pipette_center(slot),
        }
    }

    fn tool_hit(&self, point: DPoint) -> Option<ToolKind> {
        let data = self.data.as_ref()?;
        for index in 0..data.bottles.len() {
            let center = shelf_bottle_center(index);
            if (point.x - center.x).abs() <= 32.0 && (point.y - center.y).abs() <= 58.0 {
                return Some(ToolKind::Bottle(index));
            }
        }
        let wash = wash_bottle_center();
        if (point.x - wash.x).abs() <= 43.0 && (point.y - wash.y).abs() <= 62.0 {
            return Some(ToolKind::Wash);
        }
        for slot in 0..self.pipette_fills.len() {
            let center = pipette_center(slot);
            if (point.x - center.x).abs() <= 17.0 && (point.y - center.y).abs() <= 72.0 {
                return Some(ToolKind::Pipette(slot));
            }
        }
        None
    }

    fn probe_handle_position(&self, kind: ProbeKind) -> DPoint {
        let attached = match kind {
            ProbeKind::Ph => self.probe_attached,
            ProbeKind::Thermometer => self.thermometer_attached,
        };
        if attached && let Some(vessel) = self.vessel_geometry(self.active_vessel) {
            return attached_probe_pose(vessel, self.current_fill_fraction()).handle;
        }
        match kind {
            ProbeKind::Ph => parked_probe_pose().handle,
            ProbeKind::Thermometer => parked_thermometer_pose().handle,
        }
    }

    fn tip_inside_liquid(&self, tip: DPoint) -> bool {
        if self
            .active_timeline()
            .is_none_or(|timeline| timeline.current_input().water_mass_kg <= 0.0)
        {
            return false;
        }
        let Some(vessel) = self.vessel_geometry(self.active_vessel) else {
            return false;
        };
        let fill = self.current_fill_fraction();
        if fill <= 0.01 {
            return false;
        }
        let inner_height = vessel.bottom_y - vessel.top_y - 18.0;
        let surface_y = vessel.bottom_y - 9.0 - inner_height * fill;
        if tip.y < surface_y + 8.0 || tip.y > vessel.bottom_y - 4.0 {
            return false;
        }
        let t = ((vessel.bottom_y - 8.0 - tip.y) / inner_height).clamp(0.0, 1.0);
        (tip.x - vessel.cx).abs() < vessel.inner_half_width_at(t)
    }

    fn liquid_surface_y(&self) -> f32 {
        let Some(spec) = self.current_vessel_spec() else {
            return 0.0;
        };
        let Some(vessel) = self.vessel_geometry(self.active_vessel) else {
            return 0.0;
        };
        let fill = self.current_fill_fraction();
        let height = super::render::liquid_height_fraction(spec.style, fill);
        vessel.bottom_y - 9.0 - (vessel.bottom_y - vessel.top_y - 18.0) * height
    }

    fn vessel_at_point(&self, point: DPoint) -> Option<usize> {
        let mut order = Vec::with_capacity(self.vessels.len());
        if self.active_vessel < self.vessels.len() {
            order.push(self.active_vessel);
        }
        for index in (0..self.vessels.len()).rev() {
            if index != self.active_vessel {
                order.push(index);
            }
        }
        for index in order {
            let Some(vessel) = self.vessel_geometry(index) else {
                continue;
            };
            let half = vessel.half_width + 16.0;
            if (point.x - vessel.cx).abs() <= half
                && point.y >= vessel.top_y - 26.0
                && point.y <= vessel.bottom_y + 28.0
            {
                return Some(index);
            }
        }
        None
    }

    fn vessel_drop_at_point(&self, point: DPoint) -> Option<usize> {
        let mut order = Vec::with_capacity(self.vessels.len());
        if self.active_vessel < self.vessels.len() {
            order.push(self.active_vessel);
        }
        for index in (0..self.vessels.len()).rev() {
            if index != self.active_vessel {
                order.push(index);
            }
        }
        for index in order {
            let Some(vessel) = self.vessel_geometry(index) else {
                continue;
            };
            if (point.x - vessel.cx).abs() <= vessel.half_width + 30.0
                && point.y >= vessel.top_y - 70.0
                && point.y <= vessel.bottom_y + 20.0
            {
                return Some(index);
            }
        }
        None
    }

    fn clamp_vessel_position(&self, index: usize, position: DPoint) -> DPoint {
        let Some(spec) = self.slot_spec(index) else {
            return position;
        };
        let half_width = spec.width_ratio * DESIGN_WIDTH * 0.5;
        let height = spec.height_ratio * DESIGN_HEIGHT;
        let min_x = half_width + 18.0;
        let max_x = (DESIGN_WIDTH - half_width - 18.0).max(min_x);
        let min_y = 220.0 + height;
        let max_y = 668.0_f32.max(min_y);
        DPoint::new(
            position.x.clamp(min_x, max_x),
            position.y.clamp(min_y, max_y),
        )
    }

    fn select_vessel(&mut self, index: usize) {
        if index >= self.vessels.len() || index == self.active_vessel {
            return;
        }
        self.active_vessel = index;
        self.probe_attached = false;
        self.thermometer_attached = false;
        self.drag_tool = None;
        self.drag_probe = None;
        self.return_anim = None;
        self.next_step_at = None;
        self.burette_drag = None;
        self.burette_angle_deg = 0.0;
        self.gas_valve_hold = false;
        self.heater_hold = false;
        self.message = None;
        self.refresh_challenge_eval();
        if self.pending.is_none() {
            self.request_active_state_if_missing();
        }
    }

    fn update_pointer(&mut self, ui: &Ui, layout: &SceneLayout, now_s: f64) {
        let Some(data) = self.data.clone() else {
            return;
        };
        let input = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.primary_down(),
                input.pointer.primary_released(),
                input.pointer.interact_pos(),
            )
        });
        let (pressed, down, released, pointer_pos) = input;
        let pointer = pointer_pos.map(|pos| layout.to_design(pos));

        if pressed {
            self.message = None;
            if let Some(pointer) = pointer
                && layout.rect.contains(layout.to_screen(pointer))
            {
                self.handle_press(&data, pointer);
            }
        }

        // Burette stopcock drag.
        if let Some(drag) = self.burette_drag.as_mut() {
            if let Some(pointer) = pointer {
                let dx = (pointer.x - drag.pivot.x).abs();
                let dy_up = drag.pivot.y - pointer.y;
                drag.angle_deg = dx
                    .atan2(dy_up.max(1.0))
                    .to_degrees()
                    .clamp(0.0, data.flow.max_stopcock_deg as f32);
                drag.moved = drag.angle_deg > 3.0;
                self.burette_angle_deg = drag.angle_deg;
            }
            if released || !down {
                self.burette_drag = None;
                self.burette_angle_deg = 0.0;
                self.drop_budget_ml = 0.0;
            }
        }
        if self.gas_valve_hold && (released || !down) {
            self.gas_valve_hold = false;
            self.valve_next_at = None;
        }
        if self.heater_hold && (released || !down) {
            self.heater_hold = false;
            self.heater_next_at = None;
        }

        let active_vessel_geometry = self.vessel_geometry(self.active_vessel);
        if let Some(mut drag) = self.drag_vessel {
            if let Some(pointer) = pointer {
                let distance_from_press = ((pointer.x - drag.press_pointer.x).powi(2)
                    + (pointer.y - drag.press_pointer.y).powi(2))
                .sqrt();
                if distance_from_press > 8.0 {
                    drag.moved = true;
                }
                if drag.moved {
                    if drag.index != self.active_vessel {
                        self.select_vessel(drag.index);
                    }
                    let raw = DPoint::new(pointer.x - drag.offset.x, pointer.y - drag.offset.y);
                    let clamped = self.clamp_vessel_position(drag.index, raw);
                    if let Some(slot) = self.vessels.get_mut(drag.index) {
                        slot.position = clamped;
                    }
                }
            }
            self.drag_vessel = Some(drag);
            if released || !down {
                let drag = self.drag_vessel.take().unwrap_or(drag);
                if drag.moved {
                    self.press_target = None;
                    if let Some(slot) = self.vessels.get(drag.index) {
                        self.message = Some(format!(
                            "Moved {}. Drag to reposition; tap a vessel to select it.",
                            slot.label
                        ));
                    }
                }
            }
        }

        if let Some(drag) = self.drag_tool.as_mut() {
            if let Some(pointer) = pointer {
                let distance_from_press = ((pointer.x - drag.press_pointer.x).powi(2)
                    + (pointer.y - drag.press_pointer.y).powi(2))
                .sqrt();
                if distance_from_press > 8.0 {
                    drag.moved = true;
                }
                if matches!(drag.kind, ToolKind::Pipette(_)) {
                    drag.center = DPoint::new(
                        pointer.x - drag.grab_offset.x,
                        pointer.y - drag.grab_offset.y,
                    );
                    drag.angle_deg = ((pointer.x - drag.press_pointer.x) * 0.35).clamp(-25.0, 25.0);
                    drag.tilt_deg = 0.0;
                } else {
                    let vessel = active_vessel_geometry
                        .unwrap_or_else(|| VesselGeometry::from_spec(&data.vessels[0]));
                    if !drag.docked {
                        let center = DPoint::new(
                            pointer.x - drag.grab_offset.x,
                            pointer.y - drag.grab_offset.y,
                        );
                        drag.center = center;
                        drag.angle_deg = 0.0;
                        drag.tilt_deg = 0.0;
                        let dock_target = DPoint::new(vessel.cx, vessel.top_y - 88.0);
                        let dock_distance = ((center.x - dock_target.x).powi(2)
                            + (center.y - dock_target.y).powi(2))
                        .sqrt();
                        if dock_distance < 105.0 {
                            drag.docked = true;
                        }
                    }
                    if drag.docked {
                        let pivot = DPoint::new(vessel.cx, vessel.top_y - 20.0);
                        let dx = pointer.x - pivot.x;
                        let dy_up = pivot.y - pointer.y;
                        let sign = if dx >= 0.0 { 1.0_f32 } else { -1.0_f32 };
                        let magnitude = dx
                            .abs()
                            .atan2(dy_up.max(1.0))
                            .to_degrees()
                            .clamp(0.0, data.flow.max_tilt_deg as f32);
                        let signed = sign * magnitude;
                        let radians = signed.to_radians();
                        let (sin, cos) = radians.sin_cos();
                        let offset_y = -62.0_f32;
                        drag.center =
                            DPoint::new(pivot.x - offset_y * sin, pivot.y + offset_y * cos);
                        drag.angle_deg = signed;
                        drag.tilt_deg = magnitude;
                    }
                }
            }
            if released || !down {
                self.release_tool(now_s);
            }
        }

        if let Some(drag) = self.drag_probe.as_mut() {
            if let Some(pointer) = pointer {
                let distance_from_press = ((pointer.x - drag.press_pointer.x).powi(2)
                    + (pointer.y - drag.press_pointer.y).powi(2))
                .sqrt();
                if distance_from_press > 8.0 {
                    drag.moved = true;
                }
                drag.handle = DPoint::new(
                    pointer.x + drag.grab_offset.x,
                    pointer.y + drag.grab_offset.y,
                );
                drag.tip = DPoint::new(drag.handle.x, drag.handle.y + 94.0);
            }
            if released || !down {
                let drag = self.drag_probe.take();
                if let Some(drag) = drag {
                    let inside = if drag.moved {
                        self.tip_inside_liquid(drag.tip)
                    } else {
                        drag.was_attached
                    };
                    match drag.kind {
                        ProbeKind::Ph => self.probe_attached = inside,
                        ProbeKind::Thermometer => self.thermometer_attached = inside,
                    }
                    if drag.moved && !inside {
                        self.message = Some(
                            "Move the probe tip down into the liquid to take a reading.".to_owned(),
                        );
                    }
                }
            }
        }

        if released {
            if let Some(target) = self.press_target.take() {
                let near = match (pointer, self.press_pointer) {
                    (Some(pointer), Some(start)) => {
                        ((pointer.x - start.x).powi(2) + (pointer.y - start.y).powi(2)).sqrt()
                            < 14.0
                    }
                    _ => false,
                };
                if near {
                    self.handle_tap(&data, target, now_s);
                }
            }
            self.press_pointer = None;
        }
    }

    fn start_probe_drag(&mut self, kind: ProbeKind, pointer: DPoint) {
        let handle = self.probe_handle_position(kind);
        let was_attached = match kind {
            ProbeKind::Ph => self.probe_attached,
            ProbeKind::Thermometer => self.thermometer_attached,
        };
        self.drag_probe = Some(ProbeDrag {
            kind,
            grab_offset: DPoint::new(handle.x - pointer.x, handle.y - pointer.y),
            press_pointer: pointer,
            moved: false,
            was_attached,
            handle,
            tip: DPoint::new(handle.x, handle.y + 94.0),
        });
        match kind {
            ProbeKind::Ph => self.probe_attached = false,
            ProbeKind::Thermometer => self.thermometer_attached = false,
        }
    }

    fn handle_press(&mut self, data: &GameData, pointer: DPoint) {
        self.press_target = None;
        self.press_pointer = Some(pointer);
        self.drag_vessel = None;

        // Probe handles (nearest within hit radius).
        if self.tool_allowed("ph_probe") {
            let handle = self.probe_handle_position(ProbeKind::Ph);
            if (pointer.x - handle.x).powi(2) + (pointer.y - handle.y).powi(2) <= 30.0 * 30.0 {
                self.start_probe_drag(ProbeKind::Ph, pointer);
                return;
            }
        }
        if self.tool_allowed("thermometer") {
            let handle = self.probe_handle_position(ProbeKind::Thermometer);
            if (pointer.x - handle.x).powi(2) + (pointer.y - handle.y).powi(2) <= 30.0 * 30.0 {
                self.start_probe_drag(ProbeKind::Thermometer, pointer);
                return;
            }
        }

        if self.tool_allowed("burette")
            && (pointer.x - STOPCOCK_HANDLE.x).powi(2) + (pointer.y - STOPCOCK_HANDLE.y).powi(2)
                <= 34.0 * 34.0
        {
            self.burette_drag = Some(BuretteDrag {
                pivot: STOPCOCK_PIVOT,
                angle_deg: 0.0,
                moved: false,
            });
            self.burette_angle_deg = 0.0;
            self.drop_budget_ml = 0.0;
            return;
        }
        if self.tool_allowed("gas_valve")
            && (pointer.x - GAS_VALVE_CENTER.x).powi(2) + (pointer.y - GAS_VALVE_CENTER.y).powi(2)
                <= 31.0 * 31.0
        {
            self.gas_valve_hold = true;
            self.valve_next_at = None;
            self.cue(SoundCue::Fizz);
            return;
        }
        if self.tool_allowed("hotplate")
            && (pointer.x - FLAME_KNOB.x).powi(2) + (pointer.y - FLAME_KNOB.y).powi(2)
                <= 27.0 * 27.0
        {
            self.heater_hold = true;
            self.heater_next_at = None;
            return;
        }
        if self.tool_allowed("stirrer")
            && (pointer.x - STIR_BUTTON.x).powi(2) + (pointer.y - STIR_BUTTON.y).powi(2)
                <= 27.0 * 27.0
        {
            self.stirring = !self.stirring;
            self.message = Some(if self.stirring {
                "Stirrer on. Mixing is cosmetic: the equilibrium solver always assumes perfect mixing.".to_owned()
            } else {
                "Stirrer off. Mixing is still assumed perfect by the equilibrium solver.".to_owned()
            });
            return;
        }

        let (mx0, my0, mx1, my1) = METER_RECT;
        if pointer.x >= mx0 && pointer.x <= mx1 && pointer.y >= my0 && pointer.y <= my1 {
            self.press_target = Some(PressTarget::Meter);
            return;
        }
        if point_in_rect(pointer, WASTE_RECT) {
            self.press_target = Some(PressTarget::Waste);
            return;
        }
        for index in 0..data.solids.len() {
            let center = solid_jar_center(index);
            if (pointer.x - center.x).abs() <= 28.0 && (pointer.y - center.y).abs() <= 38.0 {
                if self.tool_allowed("solids") {
                    self.press_target = Some(PressTarget::SolidJar(index));
                } else {
                    self.message =
                        Some("Solid dosing is not available in this challenge.".to_owned());
                }
                return;
            }
        }
        if self.tool_allowed("burette") && point_in_rect(pointer, BURETTE_LOAD_ZONE) {
            self.press_target = Some(PressTarget::Burette);
            return;
        }
        if let Some(kind) = self.tool_hit(pointer) {
            let is_returning = self
                .return_anim
                .as_ref()
                .is_some_and(|animation| animation.kind == kind);
            if is_returning {
                return;
            }
            match kind {
                ToolKind::Bottle(index) => {
                    if !self.bottle_allowed(index) {
                        self.press_target = Some(PressTarget::LockedBottle(index));
                        self.message =
                            Some("That reagent is not available in this challenge.".to_owned());
                        return;
                    }
                    let locked = self
                        .active_timeline()
                        .and_then(|timeline| timeline.bottles().get(index))
                        .is_some_and(|status| !status.is_unlocked());
                    if locked {
                        self.press_target = Some(PressTarget::LockedBottle(index));
                        return;
                    }
                    if self.remaining_for_kind(kind) <= 0.05 {
                        self.press_target = Some(PressTarget::Tool(kind));
                        self.message =
                            Some("This bottle is empty. Rewind or reset the bench.".to_owned());
                        return;
                    }
                }
                ToolKind::Pipette(slot) => {
                    if !self.tool_allowed("pipettes") {
                        self.message =
                            Some("Pipettes are not available in this challenge.".to_owned());
                        return;
                    }
                    let _ = slot;
                }
                ToolKind::Wash => {}
            }
            let center = self.tool_shelf_center(kind);
            self.drag_tool = Some(ToolDrag {
                kind,
                grab_offset: DPoint::new(center.x - pointer.x, center.y - pointer.y),
                press_pointer: pointer,
                moved: false,
                docked: false,
                center,
                angle_deg: 0.0,
                tilt_deg: 0.0,
            });
            return;
        }
        if let Some(index) = self.vessel_at_point(pointer) {
            self.press_target = Some(PressTarget::Vessel(index));
            if !self.fixed_vessel_mode()
                && let Some(slot) = self.vessels.get(index)
            {
                let position = slot.position;
                self.drag_vessel = Some(VesselDrag {
                    index,
                    offset: DPoint::new(pointer.x - position.x, pointer.y - position.y),
                    press_pointer: pointer,
                    moved: false,
                });
            }
        }
    }

    fn release_tool(&mut self, now_s: f64) {
        let Some(drag) = self.drag_tool.take() else {
            return;
        };
        self.next_step_at = None;
        let release_pointer = DPoint::new(
            drag.center.x + drag.grab_offset.x,
            drag.center.y + drag.grab_offset.y,
        );
        if let ToolKind::Pipette(slot) = drag.kind {
            if point_in_rect(release_pointer, WASTE_RECT) {
                if self.pipette_fills.get(slot).is_some_and(Option::is_some) {
                    if let Some(fill) = self.pipette_fills.get_mut(slot) {
                        *fill = None;
                    }
                    self.message = Some("Pipette contents discarded (no engine input).".to_owned());
                }
                return;
            }
            let filled = self.pipette_fills.get(slot).and_then(|fill| *fill);
            if let Some(bottle_index) = filled {
                let target_vessel = self
                    .vessel_drop_at_point(release_pointer)
                    .unwrap_or(self.active_vessel);
                let Some(vessel) = self.vessel_geometry(target_vessel) else {
                    return;
                };
                let in_vessel = (release_pointer.x - vessel.cx).abs() <= vessel.half_width + 30.0
                    && release_pointer.y >= vessel.top_y - 70.0
                    && release_pointer.y <= vessel.bottom_y + 20.0;
                if in_vessel && drag.moved {
                    if target_vessel != self.active_vessel {
                        self.select_vessel(target_vessel);
                    }
                    let volume = self
                        .data
                        .as_ref()
                        .and_then(|data| data.pipette_volumes_ml.get(slot).copied());
                    let bottle_id = self
                        .data
                        .as_ref()
                        .and_then(|data| data.bottles.get(bottle_index))
                        .map(|bottle| bottle.id.clone());
                    if let (Some(volume), Some(bottle_id)) = (volume, bottle_id)
                        && self.append_command(
                            LabCommand::PipetteDispense {
                                bottle_id,
                                volume_ml: volume,
                            },
                            now_s,
                        )
                    {
                        if let Some(fill) = self.pipette_fills.get_mut(slot) {
                            *fill = None;
                        }
                        self.message =
                            Some(format!("Pipette delivered {volume:.1} mL to the vessel."));
                    }
                } else if !drag.moved {
                    self.message = Some(
                        "Drag the filled pipette to the vessel to deliver its fixed volume."
                            .to_owned(),
                    );
                }
                return;
            }
            // Empty pipette: fill from a bottle if released over one.
            if drag.moved
                && let Some(data) = self.data.as_ref()
                && let Some(ToolKind::Bottle(index)) = self.tool_hit(release_pointer)
            {
                let cassette = data.bottles.get(index);
                let allowed = self.bottle_allowed(index);
                let locked = self
                    .active_timeline()
                    .and_then(|timeline| timeline.bottles().get(index))
                    .is_some_and(|status| !status.is_unlocked());
                if allowed
                    && !locked
                    && let Some(bottle) = cassette
                {
                    if let Some(fill) = self.pipette_fills.get_mut(slot) {
                        *fill = Some(index);
                    }
                    self.message = Some(format!(
                        "Pipette filled with {}. Drag it to the vessel.",
                        bottle.label
                    ));
                } else if let Some(bottle) = cassette {
                    self.message = Some(format!("Cannot fill pipette from {}.", bottle.label));
                }
            }
            return;
        }

        if !drag.docked {
            if self.tool_allowed("burette")
                && point_in_rect(release_pointer, BURETTE_LOAD_ZONE)
                && let ToolKind::Bottle(index) = drag.kind
                && let Some(data) = self.data.as_ref()
                && let Some(bottle) = data.bottles.get(index)
            {
                if self.bottle_allowed(index) {
                    self.burette_bottle = Some(index);
                    if let Some(data) = self.data.as_ref() {
                        self.burette_remaining_ml = data.burette_capacity_ml;
                    }
                    self.drop_budget_ml = 0.0;
                    self.message = Some(format!(
                        "Burette loaded with {}. Drag its stopcock in an arc to deliver drops.",
                        bottle.label
                    ));
                }
                self.return_anim = Some(ReturnAnim {
                    kind: drag.kind,
                    from_center: drag.center,
                    from_angle_deg: drag.angle_deg,
                    started_s: now_s,
                });
                return;
            }
            if !drag.moved {
                match drag.kind {
                    ToolKind::Bottle(index) => {
                        let bottle_id = self
                            .data
                            .as_ref()
                            .and_then(|data| data.bottles.get(index))
                            .map(|bottle| bottle.id.clone());
                        if let Some(bottle_id) = bottle_id {
                            self.inspect(&format!("bottle_label_{bottle_id}"));
                        }
                    }
                    ToolKind::Wash => {
                        self.message = Some(
                            "Wash bottle: drag it over the vessel and swing the pointer in an arc to add pure water."
                                .to_owned(),
                        );
                    }
                    ToolKind::Pipette(_) => {}
                }
            } else {
                self.return_anim = Some(ReturnAnim {
                    kind: drag.kind,
                    from_center: drag.center,
                    from_angle_deg: drag.angle_deg,
                    started_s: now_s,
                });
            }
        } else {
            self.return_anim = Some(ReturnAnim {
                kind: drag.kind,
                from_center: drag.center,
                from_angle_deg: drag.angle_deg,
                started_s: now_s,
            });
        }
    }

    fn scoop_heap(&mut self, index: usize, now_s: f64) {
        let _ = now_s;
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let Some(solid) = data.solids.get(index) else {
            return;
        };
        let locked_reason = self
            .active_timeline()
            .and_then(|timeline| timeline.solid_status(&solid.id))
            .and_then(|status| status.locked_reason.clone());
        if let Some(reason) = locked_reason {
            self.message = Some(format!("{} is locked by the engine: {reason}", solid.label));
            return;
        }
        self.carried_heap = Some(index);
        self.message = Some(format!(
            "Balance: {:.4} g ({}). Tap a vessel to add, or the waste bin to discard.",
            solid.heap_mass_g(),
            solid.label
        ));
    }

    fn handle_tap(&mut self, _data: &GameData, target: PressTarget, now_s: f64) {
        match target {
            PressTarget::Meter => self.open_quantity("ph_reading"),
            PressTarget::Vessel(vessel_index) => {
                if let Some(heap_index) = self.carried_heap.take() {
                    let solid_id = self
                        .data
                        .as_ref()
                        .and_then(|data| data.solids.get(heap_index))
                        .map(|solid| solid.id.clone());
                    let Some(solid_id) = solid_id else {
                        return;
                    };
                    if vessel_index != self.active_vessel {
                        self.select_vessel(vessel_index);
                    }
                    if !self.append_command(LabCommand::AddSolid { solid_id, heaps: 1 }, now_s) {
                        self.carried_heap = Some(heap_index);
                    } else {
                        self.cue(SoundCue::Clink);
                    }
                } else if self.fixed_vessel_mode() {
                    if vessel_index == self.active_vessel {
                        self.message = Some("The vessel is fixed by this challenge.".to_owned());
                    }
                } else {
                    self.select_vessel(vessel_index);
                }
            }
            PressTarget::Tool(ToolKind::Bottle(index)) => {
                if let Some(data) = self.data.as_ref()
                    && let Some(bottle) = data.bottles.get(index)
                {
                    self.inspect(&format!("bottle_label_{}", bottle.id));
                }
            }
            PressTarget::Tool(ToolKind::Wash) => {
                self.message =
                    Some("Wash bottle adds pure solvent water to the engine.".to_owned());
            }
            PressTarget::Tool(ToolKind::Pipette(slot)) => {
                let filled = self.pipette_fills.get(slot).and_then(|fill| *fill);
                self.message = Some(if let Some(index) = filled {
                    let label = self
                        .data
                        .as_ref()
                        .and_then(|data| data.bottles.get(index))
                        .map_or("reagent", |bottle| bottle.label.as_str());
                    format!("Filled pipette ({label}). Drag it to the vessel to deliver.")
                } else {
                    "Empty pipette. Drag it onto a reagent bottle to fill.".to_owned()
                });
            }
            PressTarget::LockedBottle(index) => {
                let found = self.data.as_ref().and_then(|data| {
                    data.bottles.get(index).map(|bottle| {
                        let reason = self
                            .active_timeline()
                            .and_then(|timeline| timeline.bottle_status(&bottle.id))
                            .and_then(|status| status.locked_reason.clone());
                        (bottle.id.clone(), bottle.label.clone(), reason)
                    })
                });
                if let Some((bottle_id, label, reason)) = found {
                    self.inspect(&format!("bottle_label_{bottle_id}"));
                    if !self.bottle_allowed(index) {
                        self.message =
                            Some("That reagent is not available in this challenge.".to_owned());
                    } else if let Some(reason) = reason {
                        self.message = Some(format!("{label} is locked: {reason}"));
                    }
                }
            }
            PressTarget::SolidJar(index) => self.scoop_heap(index, now_s),
            PressTarget::Burette => {
                if self
                    .scene_tree()
                    .and_then(|tree| tree.number("burette_volume").cloned())
                    .is_some()
                {
                    self.inspect("burette_volume");
                } else {
                    self.message =
                        Some("Drag a reagent bottle onto the burette to load it.".to_owned());
                }
            }
            PressTarget::Waste => {
                if self.carried_heap.take().is_some() {
                    self.message =
                        Some("Solid heap discarded; nothing was added to the engine.".to_owned());
                } else {
                    self.message = Some(
                        "Drop a filled pipette on the waste bin to discard its contents."
                            .to_owned(),
                    );
                }
            }
        }
    }

    fn tick_simulation(&mut self, now_s: f64) {
        let dt = self
            .last_tick_s
            .map_or(0.0, |last| (now_s - last).clamp(0.001, 0.1));
        self.last_tick_s = Some(now_s);
        self.drops.retain(|drop| now_s - drop.started_s <= 0.30);
        if self.pending.is_some() {
            return;
        }
        self.tick_pour(now_s);
        if self.pending.is_some() {
            return;
        }
        self.tick_burette(now_s, dt);
        if self.pending.is_some() {
            return;
        }
        self.tick_gas_valve(now_s);
        if self.pending.is_some() {
            return;
        }
        self.tick_heater(now_s);
    }

    fn tick_pour(&mut self, now_s: f64) {
        let Some(data) = self.data.clone() else {
            return;
        };
        let Some(drag) = self.drag_tool.as_ref() else {
            self.next_step_at = None;
            return;
        };
        if !drag.docked || matches!(drag.kind, ToolKind::Pipette(_)) {
            self.next_step_at = None;
            return;
        }
        let flow = match drag.kind {
            ToolKind::Bottle(_) => data.bottle_flow_ml_per_s(f64::from(drag.tilt_deg)),
            ToolKind::Wash => data.water_flow_ml_per_s(f64::from(drag.tilt_deg)),
            ToolKind::Pipette(_) => 0.0,
        };
        if flow <= 0.0 {
            self.next_step_at = None;
            return;
        }
        let remaining = self.remaining_for_kind(drag.kind);
        if remaining <= 1.0e-7 {
            self.next_step_at = None;
            self.message = Some("This tool is empty.".to_owned());
            return;
        }
        if self.next_step_at.is_none() {
            self.cue(SoundCue::Hiss);
        }
        let due = *self.next_step_at.get_or_insert(now_s);
        if now_s + 1.0e-9 < due {
            return;
        }
        let step_s = f64::from(data.sim.fixed_step_ms) / 1000.0;
        let volume_ml = (flow * step_s).min(remaining);
        self.next_step_at = Some(now_s + step_s);
        if volume_ml <= 1.0e-9 {
            return;
        }
        let command = match drag.kind {
            ToolKind::Bottle(index) => data.bottles.get(index).map(|bottle| LabCommand::Pour {
                bottle_id: bottle.id.clone(),
                volume_ml,
            }),
            ToolKind::Wash => Some(LabCommand::AddWater { volume_ml }),
            ToolKind::Pipette(_) => None,
        };
        if let Some(command) = command {
            let _ = self.append_command(command, now_s);
        }
    }

    fn tick_burette(&mut self, now_s: f64, dt: f64) {
        let Some(data) = self.data.clone() else {
            return;
        };
        if self.burette_drag.is_none() {
            return;
        }
        let angle = f64::from(self.burette_angle_deg);
        let rate = data.flow.drops_per_s(angle);
        if rate <= 0.0 {
            return;
        }
        let drop_ml = data.flow.drop_volume_ml;
        if self.burette_remaining_ml < drop_ml - 1.0e-9 {
            self.message =
                Some("Burette is empty. Drag a reagent bottle onto it to refill.".to_owned());
            return;
        }
        let accumulated = self.drop_budget_ml + rate * drop_ml * dt;
        self.drop_budget_ml = accumulated.min(drop_ml * 2.0);
        if self.drop_budget_ml + 1.0e-9 < drop_ml {
            return;
        }
        let Some(bottle_index) = self.burette_bottle else {
            self.message = Some("Burette has no reagent loaded.".to_owned());
            return;
        };
        let Some(bottle) = data.bottles.get(bottle_index) else {
            return;
        };
        if !self.append_command(
            LabCommand::BuretteDrop {
                bottle_id: bottle.id.clone(),
                volume_ml: drop_ml,
            },
            now_s,
        ) {
            return;
        }
        self.drop_budget_ml = (self.drop_budget_ml - drop_ml).max(0.0);
        self.burette_remaining_ml = (self.burette_remaining_ml - drop_ml).max(0.0);
        self.drops.push(DropAnim {
            started_s: now_s,
            target_x: self
                .vessel_geometry(self.active_vessel)
                .map_or(BURETTE_TIP.x, |vessel| vessel.cx),
            target_y: self.liquid_surface_y(),
            colour: bottle.cap_colour,
        });
    }

    fn tick_gas_valve(&mut self, now_s: f64) {
        if !self.gas_valve_hold {
            self.valve_next_at = None;
            return;
        }
        let Some(data) = self.data.clone() else {
            return;
        };
        let due = *self.valve_next_at.get_or_insert(now_s);
        if now_s + 1.0e-9 < due {
            return;
        }
        let step_s = f64::from(data.sim.fixed_step_ms) / 1000.0;
        self.valve_next_at = Some(now_s + step_s);
        let amount = data.flow.gas_valve_flow_mol_per_s * step_s;
        let _ = self.append_command(
            LabCommand::AddGas {
                gas_id: data.gas_valve_id.clone(),
                amount_mol: amount,
            },
            now_s,
        );
    }

    fn tick_heater(&mut self, now_s: f64) {
        if !self.heater_hold {
            self.heater_next_at = None;
            return;
        }
        let due = *self.heater_next_at.get_or_insert(now_s);
        if now_s + 1.0e-9 < due {
            return;
        }
        self.heater_next_at = Some(now_s + 0.6);
        let current = self
            .active_timeline()
            .map_or(298.15, |timeline| timeline.current_input().temperature_k);
        let Some((min_k, max_k)) = self
            .latest_science()
            .and_then(|science| science.valid_temperature_range_k)
        else {
            self.message = Some(
                "Heater refused: the active model declares no finite valid temperature range."
                    .to_owned(),
            );
            return;
        };
        if current >= max_k - 1.0e-6 {
            let narrow = (max_k - min_k) < 0.1;
            self.message = Some(format!(
                "Heater refused at the declared upper limit: {current:.2} K is already the maximum of the engine's valid range [{min_k:.2}, {max_k:.2}] K.{}",
                if narrow {
                    " This curated data pack is valid at 298.15 K only. External heat input is not modelled."
                } else {
                    ""
                }
            ));
            return;
        }
        let target = (current + 5.0).min(max_k);
        let _ = self.append_command(
            LabCommand::SetTemperature {
                temperature_k: target,
            },
            now_s,
        );
    }

    fn latest_science_index(&self) -> Option<usize> {
        let timeline = self.active_timeline()?;
        let cursor = timeline.cursor();
        for index in (0..=cursor).rev() {
            if let Some(Some(Ok(_))) = self.active_results().get(index) {
                return Some(index);
            }
        }
        None
    }

    fn build_visual(&self, now_s: f64) -> Option<(SceneVisual, &VesselSpec)> {
        let data = self.data.as_ref()?;
        let spec = self.current_vessel_spec()?;
        let vessel = self.vessel_geometry(self.active_vessel)?;
        let fill_fraction = self.current_fill_fraction();
        let return_eased = self
            .return_anim
            .as_ref()
            .map(|animation| data.sim.ease((now_s - animation.started_s).max(0.0)));
        let mut bottles = Vec::with_capacity(data.bottles.len() + 1);
        for (index, bottle) in data.bottles.iter().enumerate() {
            let shelf_center = shelf_bottle_center(index);
            let status = self
                .active_timeline()
                .and_then(|timeline| timeline.bottle_status(&bottle.id));
            let engine_locked = status.is_some_and(|status| !status.is_unlocked());
            let unavailable = !self.bottle_allowed(index);
            let remaining = self.remaining_for_kind(ToolKind::Bottle(index));
            let fill_fraction = (remaining / bottle.fill_ml).clamp(0.0, 1.0) as f32;
            let mut center = shelf_center;
            let mut angle_deg = 0.0;
            let mut shadow = true;
            if let Some(drag) = self.drag_tool.as_ref()
                && drag.kind == ToolKind::Bottle(index)
            {
                center = drag.center;
                angle_deg = drag.angle_deg;
                shadow = false;
            }
            if let (Some(animation), Some(eased)) = (self.return_anim.as_ref(), return_eased)
                && animation.kind == ToolKind::Bottle(index)
            {
                center = lerp_point(animation.from_center, shelf_center, eased);
                angle_deg = animation.from_angle_deg * (1.0 - eased);
                shadow = eased > 0.85;
            }
            bottles.push(BottlePose {
                center,
                angle_deg,
                cap: bottle.cap_colour,
                fill_fraction: if engine_locked || unavailable {
                    0.85
                } else {
                    fill_fraction
                },
                locked: engine_locked,
                unavailable,
                wash: false,
                shadow,
            });
        }
        let wash_center = wash_bottle_center();
        let wash_remaining = self.remaining_for_kind(ToolKind::Wash);
        let wash_fill = (wash_remaining / data.wash_bottle.capacity_ml).clamp(0.0, 1.0) as f32;
        let mut wash_pose = BottlePose {
            center: wash_center,
            angle_deg: 0.0,
            cap: RgbColour {
                r: 86,
                g: 154,
                b: 224,
            },
            fill_fraction: wash_fill,
            locked: false,
            unavailable: false,
            wash: true,
            shadow: true,
        };
        if let Some(drag) = self.drag_tool.as_ref()
            && drag.kind == ToolKind::Wash
        {
            wash_pose.center = drag.center;
            wash_pose.angle_deg = drag.angle_deg;
            wash_pose.shadow = false;
        }
        if let (Some(animation), Some(eased)) = (self.return_anim.as_ref(), return_eased)
            && animation.kind == ToolKind::Wash
        {
            wash_pose.center = lerp_point(animation.from_center, wash_center, eased);
            wash_pose.angle_deg = animation.from_angle_deg * (1.0 - eased);
            wash_pose.shadow = eased > 0.85;
        }
        bottles.push(wash_pose);

        let probe = if let Some(drag) = self.drag_probe.as_ref()
            && drag.kind == ProbeKind::Ph
        {
            ProbePose {
                handle: drag.handle,
                tip: drag.tip,
                in_solution: self.tip_inside_liquid(drag.tip),
                wire: true,
            }
        } else if self.probe_attached {
            attached_probe_pose(vessel, fill_fraction)
        } else {
            parked_probe_pose()
        };
        let thermometer = if let Some(drag) = self.drag_probe.as_ref()
            && drag.kind == ProbeKind::Thermometer
        {
            ProbePose {
                handle: drag.handle,
                tip: drag.tip,
                in_solution: self.tip_inside_liquid(drag.tip),
                wire: false,
            }
        } else if self.thermometer_attached {
            let mut pose = attached_probe_pose(vessel, fill_fraction);
            pose.wire = false;
            pose
        } else {
            parked_thermometer_pose()
        };
        let highlight = self.drag_tool.as_ref().is_some_and(|drag| drag.docked);

        let current_index = self.latest_science_index();
        let active_results = self.active_results();
        let current = current_index.and_then(|index| active_results.get(index));
        let previous = current_index
            .and_then(|index| index.checked_sub(1))
            .and_then(|index| active_results.get(index));
        let current_science = current
            .and_then(|entry| entry.as_ref())
            .and_then(|result| result.as_ref().ok());
        let previous_science = previous
            .and_then(|entry| entry.as_ref())
            .and_then(|result| result.as_ref().ok());
        let targets =
            current_science.map(|science| effect_targets(data, previous_science, science));
        let liquid_colour = targets
            .as_ref()
            .map_or(data.effects.base_liquid_colour, |targets| {
                targets.liquid_colour
            });
        let liquid_alpha = targets
            .as_ref()
            .map_or(data.effects.base_liquid_alpha, |targets| {
                targets.liquid_alpha
            });
        let particle_count = targets.as_ref().map_or(0, |targets| targets.particles);
        let particle_colour = targets.as_ref().map_or(
            RgbColour {
                r: 240,
                g: 240,
                b: 240,
            },
            |targets| targets.particle_colour,
        );
        let inner_height = (vessel.bottom_y - vessel.top_y - 18.0).max(1.0);
        let height_fraction = super::render::liquid_height_fraction(spec.style, fill_fraction);
        let surface_y = vessel.bottom_y - 9.0 - inner_height * height_fraction;
        let settle_s = f64::from(data.effects.solid_settle_ms) / 1000.0;
        let settle_progress =
            self.last_reply_s.map_or(1.0, |time| {
                let elapsed = (now_s - time).max(0.0);
                f64::from(data.sim.ease(
                    elapsed / settle_s.max(1.0e-6) * f64::from(data.sim.transition_ms) / 1000.0,
                )) as f32
            });
        let mut particles = Vec::new();
        if fill_fraction > 0.0 && particle_count > 0 {
            for index in 0..particle_count {
                let a = deterministic_unit(u64::from(index) * 2 + 1);
                let b = deterministic_unit(u64::from(index) * 2 + 2);
                let start_y = surface_y + (vessel.bottom_y - 9.0 - surface_y) * (0.22 + 0.58 * a);
                let settled_y = vessel.bottom_y - 13.0 - a * 22.0;
                let y = start_y + (settled_y - start_y) * settle_progress;
                let t = ((vessel.bottom_y - 8.0 - y) / inner_height).clamp(0.0, 1.0);
                let half = vessel.inner_half_width_at(t) * 0.78;
                let x = vessel.cx + (b * 2.0 - 1.0) * half;
                particles.push(super::render::ParticlePose {
                    center: DPoint::new(x, y),
                    radius: 2.6 + 1.6 * b,
                    colour: particle_colour,
                });
            }
        }
        let bubble_count = targets.as_ref().map_or(0, |targets| targets.bubbles);
        let mut bubbles = Vec::new();
        if fill_fraction > 0.0
            && bubble_count > 0
            && let Some(reply_time) = self.last_reply_s
        {
            let duration = f64::from(data.effects.gas_bubble_duration_ms) / 1000.0;
            let elapsed = (now_s - reply_time).max(0.0);
            if elapsed < duration {
                for index in 0..bubble_count {
                    let a = deterministic_unit(u64::from(index) * 3 + 11);
                    let b = deterministic_unit(u64::from(index) * 3 + 12);
                    let delay = f64::from(a) * 0.25 * duration;
                    let local = (elapsed - delay) / (0.75 * duration);
                    if local <= 0.0 || local >= 1.0 {
                        continue;
                    }
                    let y = (vessel.bottom_y - 16.0)
                        + (surface_y + 8.0 - (vessel.bottom_y - 16.0)) * local as f32;
                    let t = ((vessel.bottom_y - 8.0 - y) / inner_height).clamp(0.0, 1.0);
                    let half = vessel.inner_half_width_at(t) * 0.72;
                    bubbles.push(BubblePose {
                        center: DPoint::new(vessel.cx + (b * 2.0 - 1.0) * half, y),
                        radius: 2.8 + 3.0 * b,
                    });
                }
            }
        }
        let mut extra_vessels = Vec::new();
        for index in 0..self.vessels.len() {
            if index == self.active_vessel {
                continue;
            }
            let Some(extra_spec) = self.slot_spec(index) else {
                continue;
            };
            let Some(extra_geometry) = self.vessel_geometry(index) else {
                continue;
            };
            let Some(slot) = self.vessels.get(index) else {
                continue;
            };
            let fill_volume = slot
                .timeline
                .as_ref()
                .map_or(slot.setup.water_fill_ml, LabTimeline::dispensed_ml);
            let extra_fill = (fill_volume / extra_spec.capacity_ml).clamp(0.0, 1.0) as f32;
            let extra_science = self.slot_science(index);
            let extra_targets = extra_science.map(|science| effect_targets(data, None, science));
            let extra_colour = extra_targets
                .as_ref()
                .map_or(data.effects.base_liquid_colour, |targets| {
                    targets.liquid_colour
                });
            let extra_alpha = extra_targets
                .as_ref()
                .map_or(data.effects.base_liquid_alpha, |targets| {
                    targets.liquid_alpha
                });
            let extra_particles_count = extra_targets
                .as_ref()
                .map_or(0, |targets| targets.particles);
            let extra_particle_colour = extra_targets.as_ref().map_or(
                RgbColour {
                    r: 240,
                    g: 240,
                    b: 240,
                },
                |targets| targets.particle_colour,
            );
            let extra_inner_height =
                (extra_geometry.bottom_y - extra_geometry.top_y - 18.0).max(1.0);
            let extra_height_fraction =
                super::render::liquid_height_fraction(extra_spec.style, extra_fill);
            let extra_surface_y =
                extra_geometry.bottom_y - 9.0 - extra_inner_height * extra_height_fraction;
            let mut extra_particles = Vec::new();
            if extra_fill > 0.0 && extra_particles_count > 0 {
                for particle_index in 0..extra_particles_count {
                    let a = deterministic_unit(u64::from(particle_index) * 2 + 1);
                    let b = deterministic_unit(u64::from(particle_index) * 2 + 2);
                    let settled_y = extra_geometry.bottom_y - 13.0 - a * 22.0;
                    let y = settled_y.max(extra_surface_y + 2.0);
                    let t =
                        ((extra_geometry.bottom_y - 8.0 - y) / extra_inner_height).clamp(0.0, 1.0);
                    let half = extra_geometry.inner_half_width_at(t) * 0.78;
                    let x = extra_geometry.cx + (b * 2.0 - 1.0) * half;
                    extra_particles.push(super::render::ParticlePose {
                        center: DPoint::new(x, y),
                        radius: 2.0 + 1.2 * b,
                        colour: extra_particle_colour,
                    });
                }
            }
            extra_vessels.push(super::render::ExtraVesselVisual {
                label: slot.label.clone(),
                vessel: extra_geometry,
                fill_fraction: extra_fill,
                liquid_colour: extra_colour,
                liquid_alpha: extra_alpha,
                glass_tint: extra_targets
                    .as_ref()
                    .and_then(|targets| targets.thermal_tint),
                particles: extra_particles,
                computed: extra_science.is_some(),
            });
        }
        let active_drops: Vec<DropPose> = self
            .drops
            .iter()
            .filter_map(|drop| {
                let progress = ((now_s - drop.started_s) / 0.28).clamp(0.0, 1.0) as f32;
                if progress >= 1.0 {
                    return None;
                }
                Some(DropPose {
                    x: BURETTE_TIP.x + (drop.target_x - BURETTE_TIP.x) * progress,
                    y: BURETTE_TIP.y + (drop.target_y - BURETTE_TIP.y) * progress,
                    colour: drop.colour,
                })
            })
            .collect();
        let pipette_fills: Vec<Option<RgbColour>> = self
            .pipette_fills
            .iter()
            .map(|fill| {
                fill.and_then(|index| data.bottles.get(index))
                    .map(|bottle| bottle.cap_colour)
            })
            .collect();
        let dragged_pipette = self.drag_tool.as_ref().and_then(|drag| {
            if let ToolKind::Pipette(slot) = drag.kind {
                Some(PipetteDragVisual {
                    center: drag.center,
                    angle_deg: drag.angle_deg,
                    colour: pipette_fills.get(slot).copied().flatten(),
                })
            } else {
                None
            }
        });
        let solid_colours = data.solids.iter().map(|solid| solid.colour).collect();
        let carried_heap = self
            .carried_heap
            .and_then(|index| data.solids.get(index))
            .map(|solid| solid.colour);
        let burette_colour = self
            .burette_bottle
            .and_then(|index| data.bottles.get(index))
            .map(|bottle| bottle.cap_colour);
        let temperature_k = current_science.map(|science| science.temperature_k);
        let heater_glow = if temperature_k.is_some_and(|temperature| temperature > 298.16) {
            0.75 + 0.12 * (now_s * 8.0).sin() as f32
        } else {
            0.0
        };
        Some((
            SceneVisual {
                vessel,
                fill_fraction,
                ripple: self
                    .last_reply_s
                    .map(|time| {
                        let elapsed = (now_s - time).max(0.0);
                        (1.0 - elapsed / (f64::from(data.sim.transition_ms) / 1000.0))
                            .clamp(0.0, 1.0) as f32
                    })
                    .unwrap_or(0.0),
                vessel_highlight: highlight,
                bottles,
                probe,
                thermometer,
                liquid_colour,
                liquid_alpha,
                glass_tint: targets.as_ref().and_then(|targets| targets.thermal_tint),
                particles,
                bubbles,
                stir_on: self.stirring,
                heater_glow,
                burette_angle_deg: self.burette_angle_deg,
                burette_fill: if data.burette_capacity_ml > 0.0 {
                    (self.burette_remaining_ml / data.burette_capacity_ml).clamp(0.0, 1.0) as f32
                } else {
                    0.0
                },
                burette_colour,
                drops: active_drops,
                pipette_fills,
                dragged_pipette,
                solid_colours,
                carried_heap,
                gas_valve_active: self.gas_valve_hold,
                heater_active: self.heater_hold,
                stirrer_active: self.stirring,
                extra_vessels,
                time_s: now_s as f32,
            },
            spec,
        ))
    }

    /// Render the complete bench screen.
    pub fn show(&mut self, ui: &mut Ui) {
        let now_s = ui.input(|input| input.time);
        self.poll_worker(now_s);
        if let Some(animation) = self.return_anim.as_ref()
            && let Some(data) = self.data.as_ref()
            && (now_s - animation.started_s) >= f64::from(data.sim.tool_return_ms) / 1000.0 + 0.02
        {
            self.return_anim = None;
        }

        if let Some(error) = self.setup_error.clone() {
            ui.heading("Bench unavailable");
            ui.colored_label(Color32::from_rgb(230, 120, 100), error);
            return;
        }
        if self.science_view {
            self.show_science_view(ui);
            return;
        }

        let available = ui.available_size();
        let wide = available.x >= 860.0;
        if wide {
            ui.horizontal_top(|ui| {
                let scene_width = (available.x - PANEL_WIDTH - 34.0).max(360.0);
                let scene_height = available.y.max(360.0);
                ui.allocate_ui_with_layout(
                    vec2(scene_width, scene_height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        self.show_scene(ui, vec2(scene_width, scene_height), now_s);
                    },
                );
                ui.add_space(4.0);
                ui.separator();
                ScrollArea::vertical()
                    .id_salt("game_bench_side_panel")
                    .max_height(available.y.max(360.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(PANEL_WIDTH);
                            self.show_panel(ui, now_s);
                        });
                    });
            });
        } else {
            let scene_width = available.x.max(300.0);
            let scene_height = (scene_width * DESIGN_HEIGHT / DESIGN_WIDTH)
                .clamp(260.0, (available.y * 0.58).max(260.0));
            self.show_scene(ui, vec2(scene_width, scene_height), now_s);
            ui.add_space(6.0);
            ScrollArea::vertical()
                .id_salt("game_bench_stacked_panel")
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        self.show_panel(ui, now_s);
                    });
                });
        }
        if self.pending.is_some()
            || self.drag_tool.is_some()
            || self.drag_probe.is_some()
            || self.drag_vessel.is_some()
            || self.return_anim.is_some()
            || self.burette_drag.is_some()
            || self.gas_valve_hold
            || self.heater_hold
            || !self.drops.is_empty()
        {
            ui.ctx().request_repaint();
        }
    }

    fn show_scene(&mut self, ui: &mut Ui, size: Vec2, now_s: f64) {
        let (rect, _response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let layout = SceneLayout::new(rect);
        self.update_pointer(ui, &layout, now_s);
        self.tick_simulation(now_s);
        let Some((visual, spec)) = self.build_visual(now_s) else {
            return;
        };
        paint_scene(ui, rect, &visual, Some(spec));
        self.paint_scene_overlays(ui, &layout, &visual, spec);
    }

    fn paint_scene_overlays(
        &self,
        ui: &Ui,
        layout: &SceneLayout,
        visual: &SceneVisual,
        spec: &VesselSpec,
    ) {
        let painter = ui.painter_at(layout.rect);
        let scale = layout.scale;
        let Some(data) = self.data.as_ref() else {
            return;
        };

        // Bottle labels and scripted badges.
        for (index, bottle) in data.bottles.iter().enumerate() {
            let Some(pose) = visual.bottles.get(index) else {
                continue;
            };
            let screen = layout.to_screen(pose.center);
            if pose.unavailable {
                paint_text_centered(
                    &painter,
                    pos2(screen.x, screen.y + 30.0 * scale),
                    "not used",
                    FontId::proportional((8.5 * scale).max(7.0)),
                    Color32::from_rgb(156, 166, 178),
                );
                continue;
            }
            if pose.locked {
                paint_text_centered(
                    &painter,
                    pos2(screen.x, screen.y + 30.0 * scale),
                    "LOCKED",
                    FontId::proportional((10.0 * scale).max(7.5)),
                    Color32::from_rgb(246, 188, 100),
                );
                continue;
            }
            if !pose.shadow {
                continue;
            }
            let tokens: Vec<&str> = bottle.label.split_whitespace().collect();
            let (value_text, name_text) = if tokens.len() >= 3 && tokens[1] == "M" {
                (format!("{} M", tokens[0]), tokens[2..].join(" "))
            } else {
                (bottle.label.clone(), String::new())
            };
            let base_y = screen.y + 52.0 * scale;
            let font = FontId::proportional((10.0 * scale).max(7.5));
            let galley =
                painter.layout_no_wrap(value_text, font.clone(), Color32::from_rgb(231, 238, 244));
            let badge_font = FontId::proportional((7.4 * scale).max(6.5));
            let badge_galley = painter.layout_no_wrap(
                "Scripted".to_owned(),
                badge_font.clone(),
                Color32::from_rgb(229, 219, 255),
            );
            let total_w = galley.size().x + 3.0 + badge_galley.size().x + 6.0;
            let start_x = screen.x - total_w * 0.5;
            painter.galley(pos2(start_x, base_y), galley.clone(), Color32::WHITE);
            let badge_pos = pos2(start_x + galley.size().x + 3.0, base_y + 2.0 * scale);
            let chip_rect = Rect::from_min_size(
                badge_pos,
                vec2(badge_galley.size().x + 6.0, badge_galley.size().y + 1.0),
            );
            painter.rect_filled(
                chip_rect,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(120, 84, 190, 180),
            );
            painter.galley(
                badge_pos + vec2(3.0, 0.0),
                badge_galley.clone(),
                Color32::WHITE,
            );
            if !name_text.is_empty() {
                paint_text_centered(
                    &painter,
                    pos2(screen.x, base_y + 15.0 * scale),
                    &name_text,
                    FontId::proportional((9.0 * scale).max(7.0)),
                    Color32::from_rgb(205, 217, 229),
                );
            }
        }
        if let Some(wash_pose) = visual.bottles.last()
            && wash_pose.shadow
        {
            let screen = layout.to_screen(wash_pose.center);
            paint_text_centered(
                &painter,
                pos2(screen.x, screen.y + 56.0 * scale),
                "Wash",
                FontId::proportional((9.5 * scale).max(7.5)),
                Color32::from_rgb(207, 224, 240),
            );
        }

        // Vessel scale ticks.
        let vessel = visual.vessel;
        let tick_font = FontId::monospace((8.5 * scale).max(7.0));
        let tick_step = (spec.capacity_ml / 5.0).max(1.0);
        for index in 1..=5 {
            let value = tick_step * index as f64;
            let fraction = index as f32 / 5.0;
            let t = super::render::liquid_height_fraction(spec.style, fraction);
            let y = vessel.bottom_y - 8.0 - (vessel.bottom_y - vessel.top_y - 16.0) * t;
            let x = vessel.cx + vessel.inner_half_width_at(t) + 12.0;
            let screen = layout.to_screen(DPoint::new(x, y));
            painter.text(
                screen,
                Align2::LEFT_CENTER,
                format!("{value:.0}"),
                tick_font.clone(),
                Color32::from_rgba_unmultiplied(209, 225, 236, 180),
            );
        }
        let unit_pos = layout.to_screen(DPoint::new(
            vessel.cx + vessel.half_width + 12.0,
            vessel.bottom_y,
        ));
        painter.text(
            unit_pos,
            Align2::LEFT_BOTTOM,
            "mL",
            tick_font,
            Color32::from_rgba_unmultiplied(209, 225, 236, 180),
        );
        // Non-active vessel labels.
        for extra in &visual.extra_vessels {
            let label_pos =
                layout.to_screen(DPoint::new(extra.vessel.cx, extra.vessel.bottom_y + 28.0));
            let extra_state = if extra.computed {
                "tap to select"
            } else if extra.fill_fraction > 0.0 {
                "not calculated · no solvent water"
            } else {
                "empty · tap to select"
            };
            paint_text_centered(
                &painter,
                label_pos,
                &format!("{} · {extra_state}", extra.label),
                FontId::proportional((8.5 * scale).max(6.8)),
                Color32::from_rgba_unmultiplied(186, 204, 219, 170),
            );
        }

        let active_no_solvent = self
            .active_timeline()
            .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0);
        let vessel_hint = if self.carried_heap.is_some() {
            "Tap vessel to add the weighed heap"
        } else if active_no_solvent {
            "add water to solve"
        } else if self.fixed_vessel_mode() {
            "Challenge vessel"
        } else {
            "tap to select · drag to arrange"
        };
        let active_label = self
            .active_slot()
            .map_or(spec.label.as_str(), |slot| slot.label.as_str());
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(vessel.cx, vessel.bottom_y + 30.0)),
            &format!("{active_label} · {vessel_hint}"),
            FontId::proportional((10.5 * scale).max(7.5)),
            Color32::from_rgba_unmultiplied(198, 214, 228, 190),
        );

        // pH meter face.
        let (mx0, my0, mx1, my1) = METER_RECT;
        let meter_center = layout.to_screen(DPoint::new(
            (mx0 + mx1) * 0.5 - 6.0,
            my0 + 26.0 + (my1 - my0 - 36.0) * 0.5,
        ));
        let value_font = FontId::monospace((27.0 * scale).max(14.0));
        let active_no_solvent = self
            .active_timeline()
            .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0);
        if active_no_solvent && self.probe_attached {
            paint_text_centered(
                &painter,
                meter_center,
                "No solvent water",
                FontId::proportional((12.0 * scale).max(8.5)),
                Color32::from_rgb(238, 170, 120),
            );
        } else {
            match self.latest_result() {
                Some(Ok(science)) if self.probe_attached => {
                    if let Some(ph) = science.ph {
                        painter.text(
                            layout.to_screen(DPoint::new(mx0 + 18.0, my0 + 5.0)),
                            Align2::LEFT_TOP,
                            "pH",
                            FontId::proportional((10.5 * scale).max(7.5)),
                            Color32::from_rgb(124, 189, 213),
                        );
                        painter.text(
                            meter_center,
                            Align2::CENTER_CENTER,
                            format!("{ph:.3}"),
                            value_font,
                            Color32::from_rgb(183, 248, 222),
                        );
                        let badge = AccuracyBadge::from_engine(&science.accuracy);
                        paint_badge_center(
                            &painter,
                            layout.to_screen(DPoint::new(mx1 - 56.0, my1 - 18.0)),
                            badge,
                            scale,
                        );
                    } else {
                        paint_text_centered(
                            &painter,
                            meter_center,
                            "pH unavailable",
                            FontId::proportional((14.0 * scale).max(9.5)),
                            Color32::from_rgb(238, 170, 120),
                        );
                    }
                }
                Some(Err(_)) => {
                    paint_text_centered(
                        &painter,
                        meter_center,
                        "Engine error",
                        FontId::proportional((14.0 * scale).max(9.5)),
                        Color32::from_rgb(240, 130, 115),
                    );
                }
                _ => {
                    paint_text_centered(
                        &painter,
                        meter_center,
                        if self.probe_attached {
                            "Solving…"
                        } else {
                            "Probe out"
                        },
                        FontId::proportional((14.0 * scale).max(9.5)),
                        Color32::from_rgb(173, 202, 213),
                    );
                }
            }
        }

        // Burette title and tracked volume with a Scripted badge.
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(345.0, 160.0)),
            "Burette · drag stopcock",
            FontId::proportional((8.6 * scale).max(7.0)),
            Color32::from_rgb(196, 214, 229),
        );
        let burette_text = format!("{:.2} mL", self.burette_remaining_ml.max(0.0));
        paint_scene_value_badge(
            &painter,
            layout.to_screen(DPoint::new(362.0, 188.0)),
            &burette_text,
            AccuracyBadge::Scripted,
            scale,
        );

        // Balance display.
        let balance_text = format!(
            "{:.4} g",
            self.carried_heap
                .and_then(|index| data.solids.get(index))
                .map_or(0.0, |solid| solid.heap_mass_g())
        );
        let balance_center = layout.to_screen(DPoint::new(BALANCE_PAN.x, 680.0));
        painter.text(
            pos2(balance_center.x, balance_center.y - 4.0 * scale),
            Align2::CENTER_CENTER,
            &balance_text,
            FontId::monospace((13.0 * scale).max(8.0)),
            Color32::from_rgb(184, 247, 221),
        );
        paint_badge_center(
            &painter,
            pos2(balance_center.x, balance_center.y + 12.0 * scale),
            AccuracyBadge::Scripted,
            scale * 0.86,
        );
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(138.0, 592.0)),
            "Balance",
            FontId::proportional((8.6 * scale).max(7.0)),
            Color32::from_rgb(196, 214, 229),
        );

        // Solid jar labels.
        for (index, solid) in data.solids.iter().enumerate() {
            let center = layout.to_screen(solid_jar_center(index));
            paint_text_centered(
                &painter,
                pos2(center.x, center.y + 35.0 * scale),
                &solid.label,
                FontId::proportional((8.2 * scale).max(6.8)),
                Color32::from_rgb(202, 216, 230),
            );
        }

        // Pipette rack, gas valve, hotplate controls and waste labels.
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(787.0, 642.0)),
            &data.pipette_label,
            FontId::proportional((8.6 * scale).max(7.0)),
            Color32::from_rgb(196, 214, 229),
        );
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(930.0, 634.0)),
            "CO2 valve · hold",
            FontId::proportional((8.6 * scale).max(7.0)),
            Color32::from_rgb(196, 214, 229),
        );
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(FLAME_KNOB.x, 708.0)),
            "Hold flame",
            FontId::proportional((8.2 * scale).max(6.8)),
            Color32::from_rgb(226, 202, 180),
        );
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(STIR_BUTTON.x, 708.0)),
            "Stir",
            FontId::proportional((8.2 * scale).max(6.8)),
            Color32::from_rgb(226, 202, 180),
        );
        let waste_center = layout.to_screen(DPoint::new(
            (WASTE_RECT.0 + WASTE_RECT.2) * 0.5,
            (WASTE_RECT.1 + WASTE_RECT.3) * 0.5,
        ));
        paint_text_centered(
            &painter,
            pos2(waste_center.x, waste_center.y + 18.0 * scale),
            &data.waste_label,
            FontId::proportional((8.6 * scale).max(7.0)),
            Color32::from_rgb(206, 218, 230),
        );

        // Thermometer state text.
        if self.thermometer_attached {
            let heat = self
                .latest_science()
                .and_then(|science| science.heat.as_ref());
            if let Some(temperature) = heat.and_then(|heat| heat.estimated_final_temperature_k) {
                let badge = heat.map_or(AccuracyBadge::Unknown, |heat| {
                    AccuracyBadge::from_engine(&heat.accuracy)
                });
                paint_scene_value_badge(
                    &painter,
                    layout.to_screen(DPoint::new(774.0, 430.0)),
                    &format!("{temperature:.2} K"),
                    badge,
                    scale,
                );
            } else {
                paint_text_centered(
                    &painter,
                    layout.to_screen(DPoint::new(870.0, 428.0)),
                    "Heat unavailable",
                    FontId::proportional((8.8 * scale).max(7.0)),
                    Color32::from_rgb(238, 170, 120),
                );
            }
        }

        // Help strip.
        let help_x = layout.to_screen(DPoint::new(28.0, 196.0)).x;
        let help_y = layout.to_screen(DPoint::new(28.0, 196.0)).y;
        let help_font = FontId::proportional((9.6 * scale).max(7.2));
        for (index, line) in [
            "Drag a bottle over the active vessel,",
            "then swing in an arc to tilt.",
            "Tap a flask to select; drag to arrange.",
            "Tap a jar, then tap a vessel to add it.",
            "Drag probes by their round handles.",
        ]
        .iter()
        .enumerate()
        {
            painter.text(
                pos2(help_x, help_y + index as f32 * 13.5 * scale.max(0.8)),
                Align2::LEFT_TOP,
                *line,
                help_font.clone(),
                Color32::from_rgba_unmultiplied(181, 197, 211, 180),
            );
        }
    }

    fn show_panel(&mut self, ui: &mut Ui, _now_s: f64) {
        let Some(data) = self.data.clone() else {
            return;
        };
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.heading(
                RichText::new(
                    self.mystery_def
                        .as_ref()
                        .map(|def| def.title.as_str())
                        .or_else(|| self.challenge_def.as_ref().map(|def| def.title.as_str()))
                        .unwrap_or("Bench"),
                )
                .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let status = if self.pending.is_some() {
                    "solver working"
                } else {
                    "solver ready"
                };
                ui.small(status);
            });
        });
        ui.small("Equilibrium state. Reaction timing: Unknown.");
        if let Some(slot) = self.active_slot() {
            if self.fixed_vessel_mode() {
                ui.small(format!("Active vessel: {}", slot.label));
            } else {
                ui.small(format!(
                    "Active vessel: {}. Tap another flask to select it; drag a vessel to arrange it.",
                    slot.label
                ));
            }
        }
        if self
            .active_timeline()
            .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0)
        {
            ui.small("No solvent water in this vessel yet. Add water with the wash bottle before equilibrium can be calculated.");
        }
        let mystery_locked = self.mystery_def.is_some() && !self.mystery_solved;
        if ui
            .add_enabled(!mystery_locked, egui::Button::new("Science view →"))
            .on_disabled_hover_text(
                "Science view would reveal the hidden species. Identify the solution first.",
            )
            .clicked()
        {
            self.science_view = true;
        }
        if mystery_locked {
            ui.small("Science view and hidden species are locked until the mystery is identified.");
        }
        if ui
            .button(if self.sound_enabled {
                "Sound: on"
            } else {
                "Sound: off"
            })
            .on_hover_text("Optional cosmetic sound cues (original CC0-dedicated WAV files). Off by default; never affects calculations.")
            .clicked()
        {
            self.sound_enabled = !self.sound_enabled;
            if self.sound_enabled {
                self.cue(SoundCue::Clink);
            }
        }
        ui.add_space(4.0);

        if self.challenge_def.is_some() {
            self.show_challenge_card(ui);
            ui.add_space(4.0);
        }
        if self.mystery_def.is_some() {
            self.show_mystery_card(ui);
            ui.add_space(4.0);
        }

        let tree = self.scene_tree();
        ui.vertical(|ui| {
            self.readout_button(ui, tree.as_ref(), "ph_reading", "pH probe");
            self.readout_button(ui, tree.as_ref(), "dispensed_volume", "Volume");
            self.readout_button(ui, tree.as_ref(), "burette_volume", "Burette");
            self.readout_button(ui, tree.as_ref(), "balance_mass", "Balance");
            if tree
                .as_ref()
                .and_then(|tree| tree.number("gas_pressure"))
                .is_some()
            {
                self.readout_button(ui, tree.as_ref(), "gas_pressure", "Pressure");
            }
            if tree
                .as_ref()
                .and_then(|tree| tree.number("thermometer_reading"))
                .is_some()
            {
                self.readout_button(ui, tree.as_ref(), "thermometer_reading", "Thermometer");
            }
        });
        if !self.probe_attached {
            ui.small("Drag the pH probe by its round handle into the liquid.");
        }
        if self.thermometer_attached
            && tree
                .as_ref()
                .and_then(|tree| tree.number("thermometer_reading"))
                .is_none()
        {
            ui.small("Heat unavailable: no computed heat temperature is provided for this state.");
        }

        ui.add_space(6.0);
        self.draw_ph_graph(ui, &data, tree.as_ref());
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            let idle = self.pending.is_none() && self.active_timeline().is_some();
            let can_rewind = idle
                && self
                    .active_timeline()
                    .is_some_and(|timeline| timeline.cursor() > 0);
            if ui
                .add_enabled(can_rewind, egui::Button::new("↶ Rewind"))
                .on_hover_text(
                    "Step back one engine input. Rewind history stores inputs, not frames.",
                )
                .clicked()
            {
                self.rewind();
            }
            let can_forward = idle && self.can_redo_active();
            if ui
                .add_enabled(can_forward, egui::Button::new("↷ Redo"))
                .clicked()
            {
                self.redo();
            }
            if ui
                .add_enabled(idle, egui::Button::new("Reset bench"))
                .clicked()
            {
                self.reset_bench();
            }
        });
        ui.add_space(6.0);

        if let Some(message) = self.message.as_ref() {
            let dark = ui.visuals().dark_mode;
            let (fill, stroke, text) = if dark {
                (
                    Color32::from_rgb(61, 42, 33),
                    Color32::from_rgb(160, 97, 62),
                    Color32::from_rgb(255, 203, 160),
                )
            } else {
                (
                    Color32::from_rgb(255, 241, 229),
                    Color32::from_rgb(190, 120, 70),
                    Color32::from_rgb(112, 57, 22),
                )
            };
            egui::Frame::new()
                .fill(fill)
                .stroke(Stroke::new(1.0, stroke))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.colored_label(text, message);
                });
            ui.add_space(4.0);
        }

        self.show_inspector(ui, tree.as_ref());
        ui.add_space(8.0);
        ui.separator();
        ui.small("Pour: drag a bottle to the active vessel mouth, then swing the pointer in an arc to tilt; release to stop. Burette: drag a bottle onto the burette, then drag the stopcock in an arc. One drop = 0.05 mL.");
        ui.small("Solids: tap a jar to scoop one weighed heap, then tap any vessel to add it. Pipettes: drag to a bottle to fill, then drag to a vessel. Tap stirrer; hold flame to request heating; hold CO2 valve to add gas.");
        ui.small("Empty flasks: tap a flask to select it, drag it to arrange; add wash-bottle water and shelf reagents or solids to prepare a custom solution volume. Reagent pours add solute moles and tracked volume only; only the wash bottle adds solvent water mass.");
        ui.small("The pH curve plots solver results only. Axis ticks are chart markings; numeric readouts carry accuracy badges. Colours, particles, bubbles, stirring and easing are illustrative presentation driven by solver outputs.");
    }

    fn show_challenge_card(&mut self, ui: &mut Ui) {
        let Some(def) = self.challenge_def.clone() else {
            return;
        };
        let evaluation = self
            .challenge_eval
            .clone()
            .unwrap_or_else(super::challenge::empty_evaluation);
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Challenge").strong());
                ui.add(egui::Label::new(RichText::new(&def.brief)).wrap());
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{}/3 ★", evaluation.stars)).strong());
                    paint_badge_inline(ui, AccuracyBadge::Scripted);
                });
                ui.add(egui::Label::new(RichText::new(&evaluation.headline).strong()).wrap());
                for row in &evaluation.rows {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{}:", row.label)).strong());
                        ui.label(&row.actual);
                        paint_badge_inline(ui, row.actual_badge);
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("Target (Scripted): {}", row.target)).small(),
                        )
                        .wrap(),
                    );
                }
                ui.add_space(3.0);
                let idle = self.pending.is_none();
                if ui
                    .add_enabled(
                        idle && !self.challenge_submitted,
                        egui::Button::new("Submit result"),
                    )
                    .clicked()
                {
                    self.submit_challenge(&def);
                }
                if self.challenge_submitted {
                    ui.small("Submitted. The score above is based on the recorded solver state.");
                }
                let _ = &def;
            });
    }

    fn show_mystery_card(&mut self, ui: &mut Ui) {
        let Some(case) = self.mystery_def.clone() else {
            return;
        };
        egui::Frame::new()
            .fill(ui.visuals().faint_bg_color)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Mystery solution").strong());
                ui.add(egui::Label::new(RichText::new(&case.brief)).wrap());
                ui.small("Run tests with the available reagents and pH probe. The friendly view hides which species are present; the engine still computes every result.");
                if let Some(feedback) = &self.mystery_feedback {
                    ui.add(egui::Label::new(RichText::new(feedback).strong()).wrap());
                }
                if self.mystery_solved {
                    if let Some(choice) = &self.mystery_choice {
                        ui.label(format!("Identified as: {choice}"));
                    }
                    return;
                }
                ui.add_space(3.0);
                for candidate in &self.mystery_candidates {
                    if ui
                        .add_enabled(self.pending.is_none(), egui::Button::new(&candidate.label))
                        .clicked()
                    {
                        self.mystery_choice = Some(candidate.label.clone());
                        if case.identifies(&candidate.id) {
                            self.mystery_solved = true;
                            self.mystery_feedback = Some(format!(
                                "Correct — the engine tests are consistent with {}.",
                                candidate.label
                            ));
                        } else {
                            self.mystery_feedback = Some(format!(
                                "Not {} — keep testing pH, precipitates and gas.",
                                candidate.label
                            ));
                        }
                    }
                }
            });
    }

    fn submit_challenge(&mut self, def: &ChallengeDef) {
        let Some(cursor) = self.active_timeline().map(LabTimeline::cursor) else {
            return;
        };
        let science = self
            .active_results()
            .get(cursor)
            .and_then(Option::as_ref)
            .and_then(|result| result.as_ref().ok())
            .cloned();
        let Some(science) = science else {
            self.message = Some("No solver result is ready to submit.".to_owned());
            return;
        };
        if def.kind() == super::challenge::ChallengeKind::CalciteReport {
            if !self.probe_attached {
                self.message =
                    Some("Insert the pH probe into the liquid before reporting pH.".to_owned());
                return;
            }
            let Some(ph) = science.ph else {
                self.message = Some("The solver provides no pH for this state.".to_owned());
                return;
            };
            self.challenge_reported_ph = Some(ph);
        }
        self.challenge_submitted = true;
        self.refresh_challenge_eval();
        if let Some(evaluation) = &self.challenge_eval {
            self.message = Some(format!("Submitted: {}", evaluation.headline));
        }
    }

    fn rewind(&mut self) {
        self.cancel_gestures();
        let Some(timeline) = self.active_timeline_mut() else {
            return;
        };
        if timeline.rewind_one() {
            let cursor = timeline.cursor();
            self.after_cursor_move(cursor);
        }
    }

    fn can_redo_active(&self) -> bool {
        let Some(timeline) = self.active_timeline() else {
            return false;
        };
        if !timeline.can_forward() {
            return false;
        }
        let Some(inventory) = self.shared_inventory() else {
            return false;
        };
        timeline.can_forward_with_inventory(&inventory).is_ok()
    }

    fn redo(&mut self) {
        self.cancel_gestures();
        let Some(inventory) = self.shared_inventory() else {
            return;
        };
        let Some(timeline) = self.active_timeline_mut() else {
            return;
        };
        if let Err(error) = timeline.can_forward_with_inventory(&inventory) {
            self.message = Some(error);
            return;
        }
        if timeline.forward_one() {
            let cursor = timeline.cursor();
            self.after_cursor_move(cursor);
        }
    }

    fn after_cursor_move(&mut self, cursor: usize) {
        self.message = None;
        self.refresh_challenge_eval();
        let cached = self
            .active_results()
            .get(cursor)
            .is_some_and(Option::is_some);
        if !cached {
            self.request_state(cursor);
        }
    }

    fn cancel_gestures(&mut self) {
        self.drag_tool = None;
        self.drag_probe = None;
        self.drag_vessel = None;
        self.press_target = None;
        self.return_anim = None;
        self.next_step_at = None;
        self.burette_drag = None;
        self.burette_angle_deg = 0.0;
        self.drop_budget_ml = 0.0;
        self.gas_valve_hold = false;
        self.valve_next_at = None;
        self.heater_hold = false;
        self.heater_next_at = None;
        self.drops.clear();
    }

    fn readout_button(&mut self, ui: &mut Ui, tree: Option<&SceneTree>, id: &str, title: &str) {
        let Some(quantity) = tree.and_then(|tree| tree.number(id)) else {
            if id == "ph_reading" {
                ui.add_enabled(false, egui::Button::new("pH —"));
            }
            return;
        };
        let label = format!("{title}: {}", quantity.value_with_unit());
        ui.horizontal(|ui| {
            if ui
                .button(RichText::new(label).monospace())
                .on_hover_text("Tap to open the inspector")
                .clicked()
            {
                self.inspect(id);
            }
            paint_badge_inline(ui, quantity.accuracy);
        });
    }

    fn draw_ph_graph(&mut self, ui: &mut Ui, data: &GameData, tree: Option<&SceneTree>) {
        let Some(timeline) = self.active_timeline() else {
            return;
        };
        let cursor = timeline.cursor();
        let active_results = self.active_results();
        let mut points: Vec<(f64, f64)> = Vec::new();
        for index in 0..=cursor {
            let Some(Some(Ok(science))) = active_results.get(index) else {
                continue;
            };
            let Some(ph) = science.ph else {
                continue;
            };
            if let Some(volume) = timeline.dispensed_ml_at(index) {
                points.push((volume, ph));
            }
        }
        let current_badge = self
            .latest_science()
            .map(|science| AccuracyBadge::from_engine(&science.accuracy))
            .unwrap_or(AccuracyBadge::Unknown);
        ui.horizontal(|ui| {
            let title = ui.button(RichText::new("pH curve").strong()).on_hover_text(
                "Solver pH at each discrete poured increment. Tap to inspect the current pH.",
            );
            if title.clicked() {
                self.open_quantity("ph_reading");
            }
            paint_badge_inline(ui, current_badge);
            if self.probe_attached && self.latest_science().is_some() {
                // Badge already shown; no duplicate text.
            }
        });
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width().max(220.0), 188.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(22, 29, 38));
        painter.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, Color32::from_rgb(56, 72, 89)),
            StrokeKind::Inside,
        );
        let plot = rect.shrink2(vec2(40.0, 18.0));
        let capacity = self
            .current_vessel_spec()
            .map_or(250.0, |spec| spec.capacity_ml);
        let x_max = capacity.max(20.0);
        let y_min = 0.0_f64;
        let y_max = 14.0_f64;
        let axis = Color32::from_rgb(120, 142, 160);
        let grid = Color32::from_rgb(45, 59, 73);
        for ph_tick in [0.0, 7.0, 14.0] {
            let y = plot.bottom() - ((ph_tick - y_min) / (y_max - y_min)) as f32 * plot.height();
            painter.line_segment(
                [pos2(plot.left(), y), pos2(plot.right(), y)],
                Stroke::new(1.0, grid),
            );
            painter.text(
                pos2(plot.left() - 6.0, y),
                Align2::RIGHT_CENTER,
                format!("{ph_tick:.0}"),
                FontId::monospace(9.0),
                axis,
            );
        }
        for x_fraction in [0.0, 0.5, 1.0] {
            let x = plot.left() + x_fraction * plot.width();
            painter.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0, grid),
            );
            painter.text(
                pos2(x, plot.bottom() + 5.0),
                Align2::CENTER_TOP,
                format!("{:.0}", x_max * f64::from(x_fraction)),
                FontId::monospace(9.0),
                axis,
            );
        }
        painter.text(
            pos2(plot.left() + 2.0, rect.top() + 3.0),
            Align2::LEFT_TOP,
            "pH (Calculated solver result)",
            FontId::proportional(9.0),
            axis,
        );
        painter.text(
            pos2(rect.right() - 8.0, rect.top() + 3.0),
            Align2::RIGHT_TOP,
            "vs volume (mL, Scripted) →",
            FontId::proportional(9.0),
            axis,
        );
        let to_screen = |(volume, ph): (f64, f64)| -> Pos2 {
            let x = plot.left() + ((volume / x_max).clamp(0.0, 1.0) as f32) * plot.width();
            let y = plot.bottom()
                - (((ph - y_min) / (y_max - y_min)).clamp(0.0, 1.0) as f32) * plot.height();
            pos2(x, y)
        };
        let screen_points: Vec<Pos2> = points.iter().copied().map(to_screen).collect();
        if screen_points.len() >= 2 {
            painter.add(egui::Shape::line(
                screen_points.clone(),
                Stroke::new(2.0, Color32::from_rgb(121, 211, 190)),
            ));
        }
        for (index, point) in screen_points.iter().enumerate() {
            let is_last = index + 1 == screen_points.len();
            painter.circle_filled(
                *point,
                if is_last { 4.2 } else { 2.4 },
                if is_last {
                    Color32::from_rgb(232, 250, 236)
                } else {
                    Color32::from_rgb(121, 211, 190)
                },
            );
        }
        if screen_points.is_empty() {
            painter.text(
                plot.center(),
                Align2::CENTER_CENTER,
                "No solver pH yet",
                FontId::proportional(12.0),
                axis,
            );
        }
        let _ = data;
        let _ = tree;
    }

    fn show_inspector(&mut self, ui: &mut Ui, tree: Option<&SceneTree>) {
        let id = self.selected_inspector_id.clone();
        let quantity: Option<&QuantityView> = id
            .as_deref()
            .and_then(|id| tree.and_then(|tree| tree.number(id)));
        let inspector: Option<QuantityInspector> =
            quantity.map(|quantity| quantity.inspector.clone());
        ui.separator();
        ui.label(RichText::new("Inspector").strong().size(15.0));
        let Some(inspector) = inspector else {
            ui.small("Tap a reading, the pH meter, a bottle label or the volume value to inspect its source, method, units, range and accuracy label.");
            return;
        };
        let inspector_fill = ui.visuals().faint_bg_color;
        let inspector_stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        egui::Frame::new()
            .fill(inspector_fill)
            .stroke(inspector_stroke)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&inspector.title).strong());
                    paint_badge_inline(ui, inspector.accuracy);
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{} {}", inspector.value_text, inspector.unit))
                            .monospace()
                            .size(16.0),
                    )
                    .wrap(),
                );
                inspector_field(ui, "Why this label", &inspector.label_reason);
                inspector_field(ui, "Method", &inspector.method);
                inspector_field(ui, "Source", &inspector.source);
                inspector_field(ui, "Units", &inspector.unit);
                inspector_field(ui, "Range", &inspector.range);
                inspector_field(ui, "Assumptions", &inspector.assumptions);
                inspector_field(ui, "Warnings", &inspector.warnings);
            });
    }

    /// Export-ready Markdown for the active vessel's applied engine-input history.
    #[must_use]
    pub fn notebook_markdown(&self) -> String {
        match (self.data.as_ref(), self.active_timeline()) {
            (Some(data), Some(timeline)) => {
                notebook_markdown(data, timeline, self.active_results(), timeline.cursor())
            }
            _ => "# DamaLab lab notebook\n\nNo bench timeline is loaded.\n".to_owned(),
        }
    }

    /// Show the lab notebook and Markdown export controls.
    pub fn show_notebook(&mut self, ui: &mut Ui) {
        if self.mystery_locked() {
            ui.heading("Lab notebook");
            ui.label("The notebook is locked until the mystery is identified so hidden species are not revealed.");
            return;
        }
        ui.heading("Lab notebook");
        ui.small("Every applied engine input is logged from real before/after solver states. Equations are derived net species changes, not claimed mechanisms. Equilibrium state. Reaction timing: Unknown.");
        if let Some(slot) = self.active_slot() {
            ui.small(format!(
                "Showing the active vessel's timeline: {}.",
                slot.label
            ));
        }
        ui.add_space(4.0);
        let markdown = self.notebook_markdown();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Export Markdown").clicked() {
                self.message = Some(match export_markdown_text(&markdown) {
                    Ok(path) => format!("Notebook exported: {path}"),
                    Err(error) => format!("Notebook export failed: {error}"),
                });
            }
            if ui.button("Copy Markdown").clicked() {
                ui.ctx().copy_text(markdown.clone());
                self.message = Some("Notebook Markdown copied to clipboard.".to_owned());
            }
        });
        if let Some(message) = self.message.as_ref() {
            ui.colored_label(Color32::from_rgb(180, 215, 235), message);
        }
        ui.separator();
        let entries = match (self.data.as_ref(), self.active_timeline()) {
            (Some(data), Some(timeline)) => {
                notebook_entries(data, timeline, self.active_results(), timeline.cursor())
            }
            _ => Vec::new(),
        };
        if entries.is_empty() {
            ui.label("No reactions logged yet. Add reagents in the Bench or a Challenge; each solved input appears here.");
        }
        ScrollArea::vertical()
            .id_salt("notebook_entries")
            .show(ui, |ui| {
                for entry in &entries {
                    egui::Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(7.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("{}. {}", entry.index, entry.command))
                                        .strong(),
                                );
                                paint_badge_inline(ui, AccuracyBadge::from_engine(&entry.accuracy));
                            });
                            ui.add(
                                egui::Label::new(RichText::new(&entry.conditions).small()).wrap(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "Net species change: {}",
                                        entry.equation
                                    ))
                                    .monospace(),
                                )
                                .wrap(),
                            );
                            for result in &entry.results {
                                ui.add(egui::Label::new(RichText::new(result).small()).wrap());
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("Warnings: {}", entry.warnings)).small(),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(4.0);
                }
            });
    }

    fn show_science_view(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Science view");
            if ui.button("← Back to bench").clicked() {
                self.science_view = false;
            }
        });
        ui.small("Friendly scene swapped for the solver's species, activities, phases, gas, residuals and convergence data. Equilibrium state. Reaction timing: Unknown.");
        ui.separator();
        let Some(data) = self.data.clone() else {
            return;
        };
        let Some(science) = self.latest_science().cloned() else {
            ui.label("No solver result is ready yet.");
            return;
        };
        let colour_info = blend_solution_colour(&data, &science);
        let badge = AccuracyBadge::from_engine(&science.accuracy);
        ScrollArea::vertical().id_salt("science_view_scroll").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Solver result: {}", science.pack_name)).strong());
                paint_badge_inline(ui, badge);
            });
            ui.label(format!(
                "Method: {}; activity model: {}. Converged={} (solver); iterations={}; active-set iterations={}.",
                science.method, science.activity_model, science.residuals.converged, science.iterations, science.active_set_iterations
            ));
            ui.label(format!(
                "Conditions: T = {:.2} K; P = {:.0} Pa; water = {:.6} kg; pH = {}; ionic strength = {:.6} mol/kg; water activity = {:.6}.",
                science.temperature_k,
                science.pressure_pa,
                science.water_mass_kg,
                science.ph.map_or_else(|| "unavailable".to_owned(), |ph| format!("{ph:.4}")),
                science.ionic_strength_mol_per_kg,
                science.water_activity
            ));
            ui.label(format!(
                "Declared temperature range: {}; standard-state note: {}",
                science.valid_temperature_range_k.map_or_else(|| "not finite".to_owned(), |(a,b)| format!("{a:.2}–{b:.2} K")),
                science.standard_state_note
            ));
            if !science.warnings.is_empty() {
                ui.colored_label(Color32::from_rgb(225, 170, 90), format!("Warnings: {}", science.warnings.join("; ")));
            }
            ui.add_space(5.0);
            ui.label(RichText::new("Species (molality, activity coefficient, activity, amount)").strong());
            egui::Grid::new("science_species_grid").striped(true).num_columns(6).show(ui, |ui| {
                for header in ["Species", "molality mol/kg", "gamma", "activity", "amount mol", "illustrative colour"] {
                    ui.label(RichText::new(header).strong().small());
                }
                ui.end_row();
                for species in &science.species {
                    ui.label(&species.id);
                    ui.monospace(format!("{:.6e}", species.molality_mol_per_kg));
                    ui.monospace(format!("{:.5}", species.activity_coefficient));
                    ui.monospace(format!("{:.6e}", species.activity));
                    ui.monospace(format!("{:.6e}", species.amount_mol));
                    let colour_text = data
                        .species_colours
                        .iter()
                        .find(|entry| entry.species == species.id)
                        .map_or_else(
                            || "none assigned → colourless".to_owned(),
                            |entry| format!("{} ({})", colour_info.contributors.iter().find(|(id,_)| id == &species.id).map_or("below tint threshold".to_owned(), |(_,w)| format!("illustrative weight {w:.2}")), entry.source),
                        );
                    ui.add(egui::Label::new(RichText::new(colour_text).small()).wrap());
                    ui.end_row();
                }
            });
            ui.small(format!(
                "Colour mapping: illustrative only. Contributors: {}. Active species with no colour assignment (drawn colourless): {}.",
                if colour_info.contributors.is_empty() { "none".to_owned() } else { colour_info.contributors.iter().map(|(id,w)| format!("{id} ({w:.2})")).collect::<Vec<_>>().join(", ") },
                if colour_info.unassigned_species.is_empty() { "none".to_owned() } else { colour_info.unassigned_species.join(", ") }
            ));
            ui.add_space(5.0);
            ui.label(RichText::new("Solid phases").strong());
            if science.phases.is_empty() {
                ui.label("No solid phases declared.");
            } else {
                egui::Grid::new("science_phase_grid").striped(true).num_columns(5).show(ui, |ui| {
                    for header in ["Phase", "formula", "initial mol", "final mol", "saturation index"] { ui.label(RichText::new(header).strong().small()); }
                    ui.end_row();
                    for phase in &science.phases {
                        ui.label(format!("{} ({})", phase.name, phase.id));
                        ui.label(&phase.formula);
                        ui.monospace(format!("{:.6e}", phase.initial_amount_mol));
                        ui.monospace(format!("{:.6e}", phase.final_amount_mol));
                        ui.monospace(phase.saturation_index.map_or_else(|| "n/a".to_owned(), |si| format!("{si:.4}")));
                        ui.end_row();
                    }
                });
            }
            ui.add_space(5.0);
            ui.label(RichText::new("Gas phase").strong());
            if let Some(gas) = &science.gas_phase {
                ui.label(format!("Volume {:.3} mL; total pressure {:.2} Pa [{}].", gas.volume_m3 * 1.0e6, gas.total_pressure_pa, science.accuracy));
                for component in &gas.components {
                    ui.monospace(format!("{}: {:.6e} mol, partial {:.2} Pa", component.id, component.final_amount_mol, component.partial_pressure_pa));
                }
            } else {
                ui.label("No fixed gas phase in this state.");
            }
            ui.add_space(5.0);
            ui.label(RichText::new("Convergence, residuals and element balances").strong());
            ui.monospace(format!(
                "converged={} | max mass-action log10 residual={:.3e} | max phase residual={:.3e} | max gas residual={:.3e} | max relative element residual={:.3e} | charge residual={:.3e} mol ({:.3e} relative)",
                science.residuals.converged,
                science.residuals.max_mass_action_log10_residual,
                science.residuals.max_phase_equilibrium_log10_residual,
                science.residuals.max_gas_equilibrium_log10_residual,
                science.residuals.max_element_relative_residual,
                science.residuals.charge_balance_mol,
                science.residuals.charge_relative_residual
            ));
            for balance in &science.residuals.element_balances {
                ui.monospace(format!(
                    "element {}: input {:.8e} mol, calculated {:.8e} mol, residual {:.3e} mol (relative {:.3e})",
                    balance.element, balance.input_mol, balance.calculated_mol, balance.residual_mol, balance.relative_residual
                ));
            }
            ui.add_space(5.0);
            ui.label(RichText::new("Thermochemistry").strong());
            if let Some(heat) = &science.heat {
                ui.label(format!("Heat estimate available [{}]: ΔH = {:.6} J; T_est = {}; note: {}.", heat.accuracy, heat.delta_h_j, heat.estimated_final_temperature_k.map_or_else(|| "n/a".to_owned(), |t| format!("{t:.2} K")), heat.note.as_deref().unwrap_or("none")));
            } else {
                ui.label(format!("Heat unavailable: {}.", science.heat_unavailable_reason.as_deref().unwrap_or("no complete enthalpy data")));
            }
            ui.add_space(5.0);
            ui.label(RichText::new("Sources and licences").strong());
            for source in &science.sources {
                ui.add(egui::Label::new(RichText::new(format!("{} — version {}; licence {}; attribution: {}", source.title, source.version, source.licence, source.attribution)).small()).wrap());
            }
            ui.small(format!("Pack: {}; version {}; licence {}.", science.pack_name, science.pack_version, science.pack_licence));
            ui.add_space(5.0);
            ui.small("Presentation-only items not computed by the engine: illustrative species/phase colours, particles, bubbles, stirring animation, liquid level from tracked dispensed volume, easing and tool-return timing, and bottle/jar recipes.");
        });
    }
}

impl Default for BenchScreen {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn export_markdown_text(markdown: &str) -> Result<String, String> {
    let path = "damalab-notebook.md";
    std::fs::write(path, markdown).map_err(|error| format!("{path}: {error}"))?;
    Ok(path.to_owned())
}

#[cfg(target_arch = "wasm32")]
fn export_markdown_text(markdown: &str) -> Result<String, String> {
    use wasm_bindgen::JsCast;
    let window = web_sys::window().ok_or_else(|| "no browser window".to_owned())?;
    let document = window
        .document()
        .ok_or_else(|| "no browser document".to_owned())?;
    let encoded = js_sys::encode_uri_component(markdown);
    let href = format!("data:text/markdown;charset=utf-8,{}", String::from(encoded));
    let anchor = document
        .create_element("a")
        .map_err(|error| format!("create anchor: {error:?}"))?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "created element is not an anchor".to_owned())?;
    anchor.set_href(&href);
    anchor.set_download("damalab-notebook.md");
    anchor.click();
    Ok("damalab-notebook.md downloaded".to_owned())
}

fn deterministic_unit(seed: u64) -> f32 {
    let mut value = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^= value >> 31;
    ((value >> 40) as f32) / ((1_u32 << 24) as f32)
}

fn lerp_point(a: DPoint, b: DPoint, t: f32) -> DPoint {
    DPoint::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn inspector_field(ui: &mut Ui, label: &str, value: &str) {
    ui.add_space(3.0);
    ui.label(RichText::new(label).strong().size(11.5));
    ui.add(egui::Label::new(RichText::new(value).size(11.5)).wrap());
}

fn paint_text_centered(
    painter: &egui::Painter,
    center: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    painter.text(center, Align2::CENTER_CENTER, text, font, color);
}

fn paint_badge_center(painter: &egui::Painter, center: Pos2, badge: AccuracyBadge, scale: f32) {
    let colour = badge.colour();
    let text_color = Color32::from_rgb(14, 20, 27);
    let font = FontId::proportional((9.0 * scale).max(7.0));
    let galley = painter.layout_no_wrap(badge.label().to_owned(), font, text_color);
    let rect = Rect::from_center_size(center, vec2(galley.size().x + 10.0, galley.size().y + 4.0));
    painter.rect_filled(
        rect,
        CornerRadius::same(4),
        Color32::from_rgb(colour[0], colour[1], colour[2]),
    );
    painter.galley(rect.center() - galley.size() * 0.5, galley, text_color);
}

fn paint_scene_value_badge(
    painter: &egui::Painter,
    top_left: Pos2,
    value: &str,
    badge: AccuracyBadge,
    scale: f32,
) {
    let font = FontId::monospace((9.0 * scale).max(7.0));
    let galley = painter.layout_no_wrap(value.to_owned(), font, Color32::from_rgb(226, 236, 244));
    let badge_colour = badge.colour();
    let badge_font = FontId::proportional((7.2 * scale).max(6.4));
    let badge_galley = painter.layout_no_wrap(
        badge.label().to_owned(),
        badge_font,
        Color32::from_rgb(14, 20, 27),
    );
    painter.galley(top_left, galley.clone(), Color32::WHITE);
    let badge_pos = pos2(top_left.x + galley.size().x + 3.0, top_left.y + 1.0);
    let chip = Rect::from_min_size(
        badge_pos,
        vec2(badge_galley.size().x + 6.0, badge_galley.size().y + 2.0),
    );
    painter.rect_filled(
        chip,
        CornerRadius::same(3),
        Color32::from_rgb(badge_colour[0], badge_colour[1], badge_colour[2]),
    );
    painter.galley(
        badge_pos + vec2(3.0, 1.0),
        badge_galley,
        Color32::from_rgb(14, 20, 27),
    );
}

fn paint_badge_inline(ui: &mut Ui, badge: AccuracyBadge) {
    let colour = badge.colour();
    egui::Frame::new()
        .fill(Color32::from_rgb(colour[0], colour[1], colour[2]))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| {
            ui.label(
                RichText::new(badge.label())
                    .size(10.5)
                    .color(Color32::from_rgb(14, 20, 27)),
            );
        });
}

/// Headless status used by shell tests (no GPU required).
#[must_use]
pub fn headless_scene_probe() -> bool {
    let data = match GameData::load_embedded() {
        Ok(data) => data,
        Err(_) => return false,
    };
    let engine = match super::solver::SolverEngine::load_embedded() {
        Ok(engine) => engine,
        Err(_) => return false,
    };
    let checks = engine.check_bottles(&data);
    let timeline = match LabTimeline::new(Arc::new(data.clone()), checks) {
        Ok(timeline) => timeline,
        Err(_) => return false,
    };
    let science = match engine.solve(timeline.current_input()) {
        Ok(science) => science,
        Err(_) => return false,
    };
    let tree = build_scene_tree(&data, &timeline, Some(&science), true);
    let mut ok = true;
    tree.visit_numbers(&mut |quantity| {
        if quantity.accuracy.label().is_empty() || quantity.inspector.source.is_empty() {
            ok = false;
        }
    });
    let _ = VesselStyle::Beaker;
    let _ = DESIGN_WIDTH;
    ok
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use std::thread;
    use std::time::{Duration, Instant};

    fn pump_until_solved(screen: &mut BenchScreen, vessel: usize, cursor: usize) {
        let started = Instant::now();
        loop {
            screen.poll_worker(started.elapsed().as_secs_f64());
            let ready = screen
                .vessels
                .get(vessel)
                .and_then(|slot| slot.results.get(cursor))
                .is_some_and(|result| result.is_some());
            if ready && screen.pending.is_none() {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "solver did not finish bench state"
            );
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn headless_scene_probe_is_honest() {
        assert!(headless_scene_probe());
    }

    #[test]
    fn sandbox_vessels_prepare_independently_and_share_inventory() {
        let mut screen = BenchScreen::new();
        let started = Instant::now();
        loop {
            screen.poll_worker(started.elapsed().as_secs_f64());
            if screen.vessels.iter().all(|slot| slot.timeline.is_some()) {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "worker did not bootstrap bench: {:?}",
                screen.setup_error
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(screen.vessels.len(), 3);
        assert_eq!(screen.active_vessel, 0);
        assert_eq!(screen.vessels[0].label, "Beaker");
        assert_eq!(screen.vessels[1].label, "Flask A");
        assert_eq!(screen.vessels[2].label, "Flask B");
        assert_eq!(screen.vessels[1].setup.water_fill_ml, 0.0);
        assert_eq!(screen.vessels[2].setup.water_fill_ml, 0.0);
        assert!(screen.latest_science().is_some());

        // Select Flask A; it is empty and has no solver result until solvent water is added.
        screen.select_vessel(1);
        assert_eq!(screen.active_vessel, 1);
        assert!(screen.latest_science().is_none());
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 100.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 1, cursor);
        let flask_science = screen.latest_science().cloned().unwrap();
        assert!(flask_science.ph.is_some());
        // The beaker's independent timeline is untouched.
        assert_eq!(screen.vessels[0].timeline.as_ref().unwrap().cursor(), 0);

        // Pour acid into Flask A only.
        assert!(screen.append_command(
            LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: 5.0,
            },
            0.0
        ));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 1, cursor);
        assert!(
            screen.vessels[1]
                .timeline
                .as_ref()
                .unwrap()
                .current_input()
                .additions
                .iter()
                .any(|addition| addition.formula == "HCl")
        );
        assert!(
            screen.vessels[0]
                .timeline
                .as_ref()
                .unwrap()
                .current_input()
                .additions
                .is_empty()
        );
        let held = screen
            .data
            .as_ref()
            .unwrap()
            .bottles
            .iter()
            .position(|bottle| bottle.id == "hcl_0_1")
            .unwrap();
        assert!((screen.remaining_for_kind(ToolKind::Bottle(held)) - 495.0).abs() < 1.0e-9);

        // A weighed solid can be tapped into another flask; it becomes active and records the heap.
        let data = screen.data.as_ref().unwrap().clone();
        let solid_index = data
            .solids
            .iter()
            .position(|solid| solid.id == "cacl2")
            .unwrap();
        screen.carried_heap = Some(solid_index);
        screen.handle_tap(&data, PressTarget::Vessel(2), 0.0);
        assert_eq!(screen.active_vessel, 2);
        assert!(screen.carried_heap.is_none());
        let flask_b_input = screen.vessels[2]
            .timeline
            .as_ref()
            .unwrap()
            .current_input()
            .clone();
        assert!(
            flask_b_input
                .additions
                .iter()
                .any(|addition| addition.formula == "CaCl2")
        );
        // Without solvent water, Flask B stays explicitly uncalculated until water is added.
        assert!(screen.latest_science().is_none());
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 100.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 2, cursor);
        assert!(screen.latest_science().is_some());

        // Vessel hit testing follows arranged positions.
        let flask_b = screen.vessel_geometry(2).unwrap();
        assert_eq!(
            screen.vessel_at_point(DPoint::new(flask_b.cx, flask_b.bottom_y - 60.0)),
            Some(2)
        );
        let clamped = screen.clamp_vessel_position(2, DPoint::new(-500.0, 5000.0));
        assert!(clamped.x >= 0.0 && clamped.x <= DESIGN_WIDTH);
        assert!(clamped.y >= 0.0 && clamped.y <= DESIGN_HEIGHT);
    }
}
