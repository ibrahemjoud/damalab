//! Direct-manipulation game bench screen (M-A: vessel, tilt-to-pour, pH probe
//! and live pH curve). All physical values come from worker solver replies.

use std::collections::BTreeSet;
use std::sync::Arc;

use egui::scroll_area::ScrollBarVisibility;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use sim_core::AccuracyLabel;
use sim_core::analytical::{TitrationCurve, TitrationPoint, endpoint_volume_from_ph_curve};

use super::challenge::{ChallengeDef, ChallengeEvaluation, evaluate_challenge};
use super::data::{GAME_PACK_KEY, GameData, RgbColour, VesselSpec, VesselStyle};
use super::effects::{blend_solution_colour, effect_targets};
use super::mystery::{MysteryCandidate, MysteryCase};
use super::notebook::{notebook_entries, notebook_markdown};
use super::protocol::{EngineInput, EngineJob, EngineScience};
use super::render::{
    BURETTE_LOAD_ZONE, BURETTE_TIP, BURETTE_X, BottlePose, BubblePose, DESIGN_HEIGHT, DESIGN_WIDTH,
    DPoint, DropPose, FLAME_KNOB, PipetteDragVisual, ProbePose, STIR_BUTTON, STOPCOCK_HANDLE,
    STOPCOCK_PIVOT, SceneLayout, SceneVisual, VesselGeometry, attached_probe_pose,
    install_scene_pipeline, paint_scene, parked_probe_pose, parked_thermometer_pose, point_in_rect,
};
use super::scene::{
    AccuracyBadge, QuantityInspector, QuantityView, SceneExtras, SceneTree, build_scene_tree,
    build_scene_tree_with,
};
use super::session::{LabCommand, LabSetup, LabTimeline, SharedInventory, engine_input_for_setup};
use super::sound::{SoundCue, play as play_sound};
use super::worker::{ClientEvent, SolverClient};

const TOOLS_PANEL_WIDTH: f32 = 216.0;
const CHEMICALS_PANEL_WIDTH: f32 = 232.0;
const COLLAPSED_TAB_WIDTH: f32 = 34.0;
const CARD_HEIGHT: f32 = 46.0;
const SHELF_SLOTS: usize = 5;
const CABINET_FILL: Color32 = Color32::from_rgb(25, 32, 39);
const CABINET_SHELF: Color32 = Color32::from_rgb(57, 47, 40);
const CABINET_STROKE: Color32 = Color32::from_rgb(76, 93, 106);
const CARD_FILL: Color32 = Color32::from_rgb(38, 48, 58);
const CARD_HOVER: Color32 = Color32::from_rgb(51, 65, 78);
const CARD_DISABLED: Color32 = Color32::from_rgb(31, 37, 44);
const CARD_STROKE: Color32 = Color32::from_rgb(68, 85, 99);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(231, 239, 245);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(167, 187, 202);
const TEXT_DIM: Color32 = Color32::from_rgb(113, 128, 142);
const ACCENT_CYAN: Color32 = Color32::from_rgb(113, 209, 205);
const ACCENT_GOLD: Color32 = Color32::from_rgb(226, 182, 112);
/// Glassware presented in the Tools cabinet. The flask entry reuses the
/// narrow multi-vessel flask geometry rather than the legacy single-vessel
/// template. All values come from `data/game/tools.toml`.
const GLASSWARE_SPECS: [&str; 3] = ["beaker", "flask_a", "sealed_flask"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolKind {
    Bottle(usize),
    Wash,
    Pipette(usize),
}

/// A draggable item stored in one of the two side cabinets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PanelItem {
    Bottle(usize),
    Solid(usize),
    Glassware(usize),
    Wash,
    Burette,
    Pipette(usize),
    PhProbe,
    Thermometer,
    Gas,
    StirBar,
    Waste,
}

#[derive(Debug, Clone, Copy)]
struct PanelDrag {
    item: PanelItem,
    press_pointer: Pos2,
    moved: bool,
}

#[derive(Debug, Clone, Copy)]
enum PanelEvent {
    Click(PanelItem),
    DragStart(PanelItem, Pos2),
}

/// One item currently parked on the recessed storage shelf above the bench.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShelfEntry {
    /// A bench vessel (with its solution, timeline and solver cache) put away.
    Vessel(usize),
    /// A tool or chemical shortcut dragged from one of the side cabinets.
    Item(PanelItem),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressTarget {
    Vessel(usize),
    Burette,
    Shelf(usize),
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
struct BuretteMoveDrag {
    grab_offset: DPoint,
    press_pointer: DPoint,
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
    shelved: bool,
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
    tools_open: bool,
    chemicals_open: bool,
    zoom_open: bool,
    burette_deployed: bool,
    burette_offset: DPoint,
    drag_burette: Option<BuretteMoveDrag>,
    panel_drag: Option<PanelDrag>,
    last_pointer_screen: Option<Pos2>,
    last_pointer_design: Option<DPoint>,
    last_scene_rect: Rect,
    bottle_card_rects: Vec<(usize, Rect)>,
    solid_card_rects: Vec<(usize, Rect)>,
    waste_drop_rect: Option<Rect>,
    shelf: Vec<ShelfEntry>,
    shelf_rows: usize,
    shelf_open: bool,
    chemical_filter: String,
    chemical_section: u8,
    panel_generation: u64,
    hplc_mode: bool,
    hplc_lab: crate::hplc_lab::HplcLabState,
    compact_drawer: u8,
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
            tools_open: true,
            chemicals_open: true,
            zoom_open: false,
            burette_deployed: false,
            burette_offset: DPoint::new(0.0, 0.0),
            drag_burette: None,
            panel_drag: None,
            last_pointer_screen: None,
            last_pointer_design: None,
            last_scene_rect: Rect::NOTHING,
            bottle_card_rects: Vec::new(),
            solid_card_rects: Vec::new(),
            waste_drop_rect: None,
            shelf: Vec::new(),
            shelf_rows: 1,
            shelf_open: true,
            chemical_filter: String::new(),
            chemical_section: 0,
            panel_generation: 0,
            hplc_mode: false,
            hplc_lab: crate::hplc_lab::HplcLabState::new(),
            compact_drawer: 0,
        };
        match GameData::load_embedded() {
            Ok(data) => {
                if let Some(setup) = start_setup {
                    let label = data
                        .vessel(&setup.vessel_id)
                        .map(|vessel| vessel.label.clone())
                        .unwrap_or_else(|| setup.vessel_id.clone());
                    let position = DPoint::new(500.0, 600.0);
                    screen.vessels.push(VesselRuntime {
                        spec_id: setup.vessel_id.clone(),
                        label,
                        setup,
                        timeline: None,
                        results: Vec::new(),
                        position,
                        home_position: position,
                        shelved: false,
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
                                    shelved: false,
                                });
                            }
                            Err(error) => {
                                screen.setup_error = Some(error);
                                return screen;
                            }
                        }
                    }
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
        self.vessels
            .get(self.active_vessel)
            .filter(|slot| !slot.shelved)
    }

    fn active_slot_mut(&mut self) -> Option<&mut VesselRuntime> {
        self.vessels
            .get_mut(self.active_vessel)
            .filter(|slot| !slot.shelved)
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
        let vessel_id = slot
            .timeline
            .as_ref()
            .map_or(slot.spec_id.as_str(), LabTimeline::vessel_id);
        data.vessel(vessel_id)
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

    fn burette_tip(&self) -> DPoint {
        DPoint::new(
            BURETTE_TIP.x + self.burette_offset.x,
            BURETTE_TIP.y + self.burette_offset.y,
        )
    }

    fn burette_stopcock_handle(&self) -> DPoint {
        DPoint::new(
            STOPCOCK_HANDLE.x + self.burette_offset.x,
            STOPCOCK_HANDLE.y + self.burette_offset.y,
        )
    }

    fn burette_stopcock_pivot(&self) -> DPoint {
        DPoint::new(
            STOPCOCK_PIVOT.x + self.burette_offset.x,
            STOPCOCK_PIVOT.y + self.burette_offset.y,
        )
    }

    fn burette_load_zone(&self) -> (f32, f32, f32, f32) {
        (
            BURETTE_LOAD_ZONE.0 + self.burette_offset.x,
            BURETTE_LOAD_ZONE.1 + self.burette_offset.y,
            BURETTE_LOAD_ZONE.2 + self.burette_offset.x,
            BURETTE_LOAD_ZONE.3 + self.burette_offset.y,
        )
    }

    fn burette_body_hit(&self, point: DPoint) -> bool {
        let ox = self.burette_offset.x;
        let oy = self.burette_offset.y;
        point.x >= 84.0 + ox
            && point.x <= 188.0 + ox
            && point.y >= 156.0 + oy
            && point.y <= 706.0 + oy
    }

    fn clamp_burette_offset(&self, offset: DPoint) -> DPoint {
        DPoint::new(offset.x.clamp(-30.0, 750.0), offset.y.clamp(-20.0, 8.0))
    }

    fn active_vessel_on_heater(&self) -> bool {
        if self.active_slot().is_none() {
            return false;
        }
        self.vessel_geometry(self.active_vessel)
            .is_some_and(|vessel| vessel.bottom_y >= 585.0 && (vessel.cx - 500.0).abs() <= 105.0)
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
        // The bootstrap job loads the worker, runs stock acceptance checks and
        // (for fixed modes) solves the initial vessel. A clean sandbox bench has
        // no vessel yet, so use the hidden bootstrap trial recipe instead; its
        // result is not shown as a bench vessel.
        let input = if let Some(slot) = self.vessels.first() {
            engine_input_for_setup(data, &slot.setup)
        } else {
            LabSetup::with_load(
                data,
                &data.initial_vessel,
                data.initial_fill_ml,
                Vec::new(),
                Vec::new(),
            )
            .and_then(|setup| engine_input_for_setup(data, &setup))
        };
        let input = match input {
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
            self.handle_client_event(event, now_s);
        }
        if self.pending.is_none() {
            self.request_active_state_if_missing();
        }
    }

    fn handle_client_event(&mut self, event: ClientEvent, now_s: f64) {
        match event {
            ClientEvent::Reply(reply) => {
                let Some(pending) = self.pending else {
                    return;
                };
                if pending.seq != reply.seq {
                    // A reply from an older in-flight request must never
                    // overwrite the result of the current request.
                    return;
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
        self.next_step_at = None;
        self.last_reply_s = None;
        self.probe_attached = false;
        self.thermometer_attached = false;
        self.stirring = false;
        self.carried_heap = None;
        self.burette_drag = None;
        self.burette_angle_deg = 0.0;
        self.drop_budget_ml = 0.0;
        self.drag_burette = None;
        self.burette_offset = DPoint::new(0.0, 0.0);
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
        self.burette_bottle = data
            .bottles
            .iter()
            .position(|bottle| bottle.id == data.burette_default_bottle);
        self.burette_deployed = false;
        self.burette_remaining_ml = data.burette_capacity_ml;
        self.panel_drag = None;
        self.last_pointer_screen = None;
        self.last_pointer_design = None;
        self.shelf.clear();
        self.message = None;
        self.selected_inspector_id = None;
        self.active_vessel = 0;
        if !self.fixed_vessel_mode() {
            // The sandbox starts with a clean, glassware-free bench, so Reset
            // removes vessels added from Tools and clears the shelf.
            self.vessels.clear();
            self.message =
                Some("Bench reset: clean bench. Add glassware from Tools when ready.".to_owned());
            return;
        }
        let mut failure = None;
        for slot in &mut self.vessels {
            slot.spec_id = slot.setup.vessel_id.clone();
            slot.position = slot.home_position;
            slot.shelved = false;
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

    fn latest_science(&self) -> Option<&EngineScience> {
        self.slot_science(self.active_vessel)
    }

    fn latest_result(&self) -> Option<&Result<EngineScience, String>> {
        let slot = self.active_slot()?;
        let cursor = slot.timeline.as_ref()?.cursor();
        for index in (0..=cursor).rev() {
            if let Some(result) = slot.results.get(index).and_then(Option::as_ref) {
                return Some(result);
            }
        }
        None
    }

    fn current_vessel_spec(&self) -> Option<&VesselSpec> {
        let data = self.data.as_ref()?;
        self.slot_spec(self.active_vessel)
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
        let Some(data) = self.data.as_ref() else {
            return 0.0;
        };
        match kind {
            ToolKind::Bottle(index) => {
                let Some(bottle) = data.bottles.get(index) else {
                    return 0.0;
                };
                self.shared_inventory().map_or(bottle.fill_ml, |inventory| {
                    inventory.bottle_remaining_ml(&bottle.id)
                })
            }
            ToolKind::Wash => self
                .shared_inventory()
                .map_or(data.wash_bottle.capacity_ml, |inventory| {
                    inventory.water_remaining_ml()
                }),
            ToolKind::Pipette(_) => 0.0,
        }
    }

    fn glassware_spec_id(option: usize) -> Option<&'static str> {
        GLASSWARE_SPECS.get(option).copied()
    }

    fn glassware_label(spec_id: &str) -> &'static str {
        match spec_id {
            "beaker" => "Beaker (250 mL)",
            "flask_a" | "flask" => "Erlenmeyer flask (250 mL)",
            "sealed_flask" => "Sealed flask (1 L)",
            _ => "Glassware",
        }
    }

    fn glassware_title(spec_id: &str) -> &'static str {
        match spec_id {
            "beaker" => "Beaker",
            "flask_a" | "flask" => "Erlenmeyer flask",
            "sealed_flask" => "Sealed flask",
            _ => "Glassware",
        }
    }

    fn glassware_capacity(spec_id: &str) -> &'static str {
        match spec_id {
            "beaker" | "flask_a" | "flask" => "250 mL",
            "sealed_flask" => "1 L",
            _ => "",
        }
    }

    fn worker_ready(&self) -> bool {
        !self.bottle_checks.is_empty() && self.pending.is_none()
    }

    fn pipeline_ready(&self) -> bool {
        self.active_timeline().is_some() && self.pending.is_none()
    }

    fn bottle_draggable(&self, index: usize) -> bool {
        self.bottle_allowed(index)
            && self.remaining_for_kind(ToolKind::Bottle(index)) > 0.05
            && self
                .active_timeline()
                .and_then(|timeline| {
                    timeline.bottle_status(&self.data.as_ref()?.bottles.get(index)?.id)
                })
                .is_none_or(|status| status.is_unlocked())
    }

    fn solid_draggable(&self, index: usize) -> bool {
        if !self.tool_allowed("solids") {
            return false;
        }
        let Some(data) = self.data.as_ref() else {
            return false;
        };
        let Some(solid) = data.solids.get(index) else {
            return false;
        };
        self.active_timeline()
            .and_then(|timeline| timeline.solid_status(&solid.id))
            .is_none_or(|status| status.is_unlocked())
    }

    fn panel_item_draggable(&self, item: PanelItem) -> bool {
        match item {
            PanelItem::Bottle(index) => self.bottle_draggable(index),
            PanelItem::Solid(index) => self.solid_draggable(index),
            PanelItem::Glassware(option) => {
                !self.fixed_vessel_mode()
                    && Self::glassware_spec_id(option).is_some()
                    && self.worker_ready()
            }
            PanelItem::Wash => {
                self.tool_allowed("wash_bottle")
                    && self.remaining_for_kind(ToolKind::Wash) > 0.05
                    && self.pipeline_ready()
            }
            PanelItem::Burette => self.tool_allowed("burette") && self.worker_ready(),
            PanelItem::Pipette(slot) => {
                self.tool_allowed("pipettes")
                    && slot < self.pipette_fills.len()
                    && self.pipeline_ready()
            }
            PanelItem::PhProbe => self.tool_allowed("ph_probe"),
            PanelItem::Thermometer => self.tool_allowed("thermometer"),
            PanelItem::Gas => self.tool_allowed("gas_valve") && self.pipeline_ready(),
            PanelItem::StirBar => self.tool_allowed("stirrer"),
            PanelItem::Waste => false,
        }
    }

    fn bottle_card_at_screen(&self, pos: Pos2) -> Option<usize> {
        self.bottle_card_rects
            .iter()
            .find(|(_, rect)| rect.contains(pos))
            .map(|(index, _)| *index)
    }

    fn screen_in_waste_drop(&self, pos: Pos2) -> bool {
        self.waste_drop_rect.is_some_and(|rect| rect.contains(pos))
    }

    fn probe_handle_position(&self, kind: ProbeKind) -> Option<DPoint> {
        let attached = match kind {
            ProbeKind::Ph => self.probe_attached,
            ProbeKind::Thermometer => self.thermometer_attached,
        };
        if !attached {
            return None;
        }
        let vessel = self.vessel_geometry(self.active_vessel)?;
        Some(attached_probe_pose(vessel, self.current_fill_fraction()).handle)
    }

    fn shelf_capacity(&self) -> usize {
        SHELF_SLOTS * self.shelf_rows.clamp(1, 3)
    }

    fn shelf_chip_rect_design(&self, slot: usize) -> (f32, f32, f32, f32) {
        let column = slot % SHELF_SLOTS;
        let row = (slot / SHELF_SLOTS).min(self.shelf_rows.saturating_sub(1));
        let x = 166.0 + column as f32 * 136.0;
        let (top, bottom) = match (self.shelf_rows, row) {
            (1, _) => (150.0, 202.0),
            (2, 0) => (68.0, 118.0),
            (2, _) => (166.0, 216.0),
            (_, 0) => (36.0, 76.0),
            (_, 1) => (102.0, 142.0),
            _ => (168.0, 208.0),
        };
        (x, top, x + 124.0, bottom)
    }

    fn shelf_drop_zone(&self) -> (f32, f32, f32, f32) {
        match self.shelf_rows.clamp(1, 3) {
            1 => (116.0, 48.0, 884.0, 232.0),
            2 => (116.0, 8.0, 884.0, 250.0),
            _ => (116.0, 0.0, 884.0, 246.0),
        }
    }

    fn point_on_shelf(&self, point: DPoint) -> bool {
        self.shelf_open && point_in_rect(point, self.shelf_drop_zone())
    }

    fn shelf_slot_at(&self, point: DPoint) -> Option<usize> {
        if !self.shelf_open {
            return None;
        }
        (0..self.shelf.len()).find(|slot| point_in_rect(point, self.shelf_chip_rect_design(*slot)))
    }

    fn store_panel_item(&mut self, item: PanelItem, _now_s: f64) {
        if matches!(item, PanelItem::Waste) {
            return;
        }
        if self
            .shelf
            .iter()
            .any(|entry| matches!(entry, ShelfEntry::Item(existing) if *existing == item))
        {
            self.message = Some("That item is already stored on the shelf.".to_owned());
            return;
        }
        if self.shelf.len() >= self.shelf_capacity() {
            self.message = Some(format!(
                "Shelf is full ({} items). Add a shelf row, drag something out, or restore a vessel first.",
                self.shelf_capacity()
            ));
            return;
        }
        match item {
            PanelItem::Burette => {
                self.burette_deployed = false;
                self.burette_drag = None;
                self.burette_angle_deg = 0.0;
                self.drop_budget_ml = 0.0;
                self.drag_burette = None;
                self.burette_offset = DPoint::new(0.0, 0.0);
            }
            PanelItem::PhProbe => self.probe_attached = false,
            PanelItem::Thermometer => self.thermometer_attached = false,
            PanelItem::Gas => {
                self.gas_valve_hold = false;
                self.valve_next_at = None;
            }
            _ => {}
        }
        let title = self.panel_ghost_info(item).0;
        self.shelf.push(ShelfEntry::Item(item));
        self.message = Some(format!(
            "Stored {title} on the shelf. Drag it back to the bench or click it for its action."
        ));
    }

    fn clear_active_tool_state(&mut self) {
        self.probe_attached = false;
        self.thermometer_attached = false;
        self.drag_tool = None;
        self.drag_probe = None;
        self.drag_vessel = None;
        self.next_step_at = None;
        self.burette_drag = None;
        self.burette_angle_deg = 0.0;
        self.drop_budget_ml = 0.0;
        self.gas_valve_hold = false;
        self.heater_hold = false;
    }

    fn remove_vessel(&mut self, index: usize, _now_s: f64) -> bool {
        if self.fixed_vessel_mode() {
            self.message = Some("Glassware is fixed in this challenge or mystery.".to_owned());
            return false;
        }
        if index >= self.vessels.len() {
            return false;
        }
        if self.pending.is_some() {
            self.message =
                Some("Solver is busy; wait a moment before removing glassware.".to_owned());
            return false;
        }
        let label = self.vessels[index].label.clone();
        let was_active = index == self.active_vessel && !self.vessels[index].shelved;
        let old_active = self.active_vessel;
        self.vessels.remove(index);
        // Shelf references to vessel indices must follow the Vec shift.
        self.shelf
            .retain(|entry| !matches!(entry, ShelfEntry::Vessel(v) if *v == index));
        for entry in &mut self.shelf {
            if let ShelfEntry::Vessel(v) = entry
                && *v > index
            {
                *v -= 1;
            }
        }
        if was_active {
            if let Some(next) = (0..self.vessels.len()).find(|i| !self.vessels[*i].shelved) {
                self.active_vessel = usize::MAX;
                self.select_vessel(next);
                self.clear_active_tool_state();
            } else {
                self.active_vessel = 0;
                self.clear_active_tool_state();
                self.refresh_challenge_eval();
            }
        } else if old_active > index {
            self.active_vessel = old_active - 1;
        } else if old_active == index {
            self.active_vessel = (0..self.vessels.len())
                .find(|i| !self.vessels[*i].shelved)
                .unwrap_or(0);
        }
        self.message = Some(format!(
            "Removed {label} from the bench and discarded its contents. Nothing was sent to the engine; stock inventory was restored."
        ));
        true
    }

    fn shelve_vessel(&mut self, index: usize, _now_s: f64) -> bool {
        if self.fixed_vessel_mode() {
            self.message = Some(
                "Vessels are fixed in this challenge or mystery and cannot be shelved.".to_owned(),
            );
            return false;
        }
        if self.vessels.get(index).is_none_or(|slot| slot.shelved) {
            return false;
        }
        if self.shelf.len() >= self.shelf_capacity() {
            self.message = Some(format!(
                "Shelf is full ({} items). Add a shelf row, drag something out, or restore a vessel first.",
                self.shelf_capacity()
            ));
            return false;
        }
        let was_active = index == self.active_vessel && self.active_slot().is_some();
        if was_active {
            if let Some(next) = self
                .vessels
                .iter()
                .enumerate()
                .find(|(candidate, slot)| *candidate != index && !slot.shelved)
                .map(|(candidate, _)| candidate)
            {
                self.select_vessel(next);
            } else {
                // The bench is now glassware-free: drop active tool state so
                // the clean bench is inert until a vessel is restored/added.
                self.clear_active_tool_state();
            }
        }
        let label = self.vessels[index].label.clone();
        if let Some(slot) = self.vessels.get_mut(index) {
            slot.shelved = true;
            slot.position = slot.home_position;
        }
        self.shelf.push(ShelfEntry::Vessel(index));
        self.message = Some(format!(
            "Stored {label} on the shelf with its solution and timeline intact. Click it or drag it back to the bench to restore."
        ));
        true
    }

    fn restore_shelved_vessel(&mut self, index: usize, at: Option<DPoint>, _now_s: f64) -> bool {
        let Some(position) = self
            .shelf
            .iter()
            .position(|entry| matches!(entry, ShelfEntry::Vessel(vessel) if *vessel == index))
        else {
            return false;
        };
        if self.vessels.get(index).is_none_or(|slot| !slot.shelved) {
            return false;
        }
        self.shelf.remove(position);
        let home = self.vessels[index].home_position;
        if let Some(slot) = self.vessels.get_mut(index) {
            slot.shelved = false;
            slot.position = home;
        }
        if let Some(point) = at {
            let clamped = self.clamp_vessel_position(index, point);
            if let Some(slot) = self.vessels.get_mut(index) {
                slot.position = clamped;
            }
        }
        let label = self.vessels[index].label.clone();
        if self.active_vessel != index || self.active_slot().is_none() {
            self.select_vessel(index);
        }
        self.message = Some(format!("Restored {label} from the shelf."));
        true
    }

    fn shelf_chip_info(&self, entry: &ShelfEntry) -> Option<(String, String, Color32, PanelIcon)> {
        match *entry {
            ShelfEntry::Vessel(index) => {
                let slot = self.vessels.get(index)?;
                let spec = self.slot_spec(index)?;
                let volume = slot
                    .timeline
                    .as_ref()
                    .map_or(slot.setup.water_fill_ml, LabTimeline::dispensed_ml);
                let has_water = slot
                    .timeline
                    .as_ref()
                    .map_or(slot.setup.water_fill_ml > 0.0, |timeline| {
                        timeline.current_input().water_mass_kg > 0.0
                    });
                let computed = self.slot_science(index).is_some();
                let detail = format!(
                    "{volume:.0} mL · {}",
                    if computed {
                        "ready"
                    } else if has_water {
                        "solving"
                    } else if volume > 0.0 {
                        "no water"
                    } else {
                        "empty"
                    }
                );
                let accent = if computed {
                    ACCENT_CYAN
                } else {
                    Color32::from_rgb(143, 164, 181)
                };
                Some((
                    slot.label.clone(),
                    detail,
                    accent,
                    PanelIcon::Glassware(spec.style),
                ))
            }
            ShelfEntry::Item(item) => match item {
                PanelItem::Bottle(index) => {
                    let bottle = self.data.as_ref()?.bottles.get(index)?;
                    let remaining = self.shared_inventory().map_or(bottle.fill_ml, |inventory| {
                        inventory.bottle_remaining_ml(&bottle.id)
                    });
                    let colour = rgb_colour32(bottle.cap_colour);
                    Some((
                        bottle.label.clone(),
                        format!("{remaining:.0} mL left"),
                        colour,
                        PanelIcon::Bottle(colour),
                    ))
                }
                PanelItem::Solid(index) => {
                    let solid = self.data.as_ref()?.solids.get(index)?;
                    let colour = rgb_colour32(solid.colour);
                    Some((
                        solid.label.clone(),
                        format!("{:.3} g / heap", solid.heap_mass_g()),
                        colour,
                        PanelIcon::Solid(colour),
                    ))
                }
                PanelItem::Glassware(option) => {
                    let spec_id = Self::glassware_spec_id(option)?;
                    let style = self
                        .data
                        .as_ref()
                        .and_then(|data| data.vessel(spec_id))
                        .map_or(VesselStyle::Beaker, |spec| spec.style);
                    Some((
                        Self::glassware_title(spec_id).to_owned(),
                        Self::glassware_capacity(spec_id).to_owned(),
                        ACCENT_GOLD,
                        PanelIcon::Glassware(style),
                    ))
                }
                PanelItem::Wash => {
                    let remaining = self.remaining_for_kind(ToolKind::Wash);
                    Some((
                        "Wash bottle".to_owned(),
                        format!("{remaining:.0} mL water"),
                        Color32::from_rgb(86, 154, 224),
                        PanelIcon::Wash,
                    ))
                }
                PanelItem::Burette => {
                    let capacity = self
                        .data
                        .as_ref()
                        .map_or(0.0, |data| data.burette_capacity_ml);
                    Some((
                        "Burette".to_owned(),
                        format!("{capacity:.0} mL tool"),
                        ACCENT_GOLD,
                        PanelIcon::Burette,
                    ))
                }
                PanelItem::Pipette(slot) => {
                    let volume = self
                        .data
                        .as_ref()
                        .and_then(|data| data.pipette_volumes_ml.get(slot).copied())
                        .unwrap_or(0.0);
                    let filled = self
                        .pipette_fills
                        .get(slot)
                        .and_then(|fill| *fill)
                        .and_then(|index| self.data.as_ref()?.bottles.get(index));
                    let colour =
                        filled.map_or(ACCENT_CYAN, |bottle| rgb_colour32(bottle.cap_colour));
                    Some((
                        format!("Pipette {volume:.0} mL"),
                        filled.map_or("empty".to_owned(), |bottle| bottle.label.clone()),
                        colour,
                        PanelIcon::Pipette(filled.map(|bottle| bottle.cap_colour)),
                    ))
                }
                PanelItem::PhProbe => Some((
                    "pH probe".to_owned(),
                    "tool".to_owned(),
                    ACCENT_CYAN,
                    PanelIcon::Probe,
                )),
                PanelItem::Thermometer => Some((
                    "Thermometer".to_owned(),
                    "tool".to_owned(),
                    Color32::from_rgb(224, 150, 132),
                    PanelIcon::Thermometer,
                )),
                PanelItem::Gas => Some((
                    "CO2 gas".to_owned(),
                    "hold on vessel".to_owned(),
                    Color32::from_rgb(117, 205, 196),
                    PanelIcon::Gas,
                )),
                PanelItem::StirBar => Some((
                    "Stir bar".to_owned(),
                    if self.stirring { "on" } else { "off" }.to_owned(),
                    ACCENT_CYAN,
                    PanelIcon::StirBar,
                )),
                PanelItem::Waste => None,
            },
        }
    }

    fn start_shelf_drag(&mut self, slot: usize, pointer: DPoint, now_s: f64) {
        self.press_target = None;
        self.press_pointer = None;
        let Some(entry) = self.shelf.get(slot).copied() else {
            return;
        };
        match entry {
            ShelfEntry::Vessel(index) => {
                if self.restore_shelved_vessel(index, Some(pointer), now_s)
                    && self.active_vessel == index
                {
                    self.drag_vessel = Some(VesselDrag {
                        index,
                        offset: DPoint::new(0.0, 80.0),
                        press_pointer: pointer,
                        moved: true,
                    });
                }
            }
            ShelfEntry::Item(item) => {
                self.shelf.remove(slot);
                self.panel_drag = Some(PanelDrag {
                    item,
                    press_pointer: Pos2::ZERO,
                    moved: true,
                });
            }
        }
    }

    fn handle_panel_click(&mut self, item: PanelItem, now_s: f64) {
        match item {
            PanelItem::Bottle(index) => {
                let Some(data) = self.data.as_ref() else {
                    return;
                };
                let Some(bottle) = data.bottles.get(index) else {
                    return;
                };
                let bottle_id = bottle.id.clone();
                let label = bottle.label.clone();
                let allowed = self.bottle_allowed(index);
                let reason = self
                    .active_timeline()
                    .and_then(|timeline| timeline.bottle_status(&bottle_id))
                    .and_then(|status| status.locked_reason.clone());
                if allowed {
                    self.inspect(&format!("bottle_label_{bottle_id}"));
                }
                self.message = Some(if !allowed {
                    "That reagent is not used in this challenge or mystery.".to_owned()
                } else if let Some(reason) = reason {
                    format!("{label} is locked by the engine: {reason}")
                } else if self.remaining_for_kind(ToolKind::Bottle(index)) <= 0.05 {
                    "This bottle is empty. Rewind or reset the bench.".to_owned()
                } else {
                    format!(
                        "{label}: drag from Chemicals to a vessel and swing in an arc to pour. Drag onto a deployed burette to load it."
                    )
                });
            }
            PanelItem::Solid(index) => {
                if !self.tool_allowed("solids") {
                    self.message = Some(
                        "Solid dosing is not available in this challenge or mystery.".to_owned(),
                    );
                } else {
                    self.scoop_heap(index, now_s);
                }
            }
            PanelItem::Glassware(option) => {
                let Some(spec_id) = Self::glassware_spec_id(option) else {
                    return;
                };
                let _ = self.add_vessel(spec_id, None, now_s);
            }
            PanelItem::Wash => {
                if !self.tool_allowed("wash_bottle") {
                    self.message = Some(
                        "The wash bottle is not available in this challenge or mystery.".to_owned(),
                    );
                } else if self.remaining_for_kind(ToolKind::Wash) <= 0.05 {
                    self.message =
                        Some("The wash bottle is empty. Rewind or reset the bench.".to_owned());
                } else {
                    self.message = Some(
                        "Wash bottle: drag it from Tools to a vessel and swing the pointer in an arc to add pure solvent water."
                            .to_owned(),
                    );
                }
            }
            PanelItem::Burette => {
                if !self.tool_allowed("burette") {
                    self.message = Some(
                        "The burette is not available in this challenge or mystery.".to_owned(),
                    );
                } else if !self.worker_ready() {
                    self.message = Some(
                        "Solver is still loading; wait a moment before placing the burette."
                            .to_owned(),
                    );
                } else if !self.burette_deployed {
                    self.burette_deployed = true;
                    self.burette_offset = DPoint::new(0.0, 0.0);
                    self.message = Some(
                        "Burette placed on the bench. Drag a reagent bottle from Chemicals onto it to load, then drag the gold stopcock in an arc."
                            .to_owned(),
                    );
                } else {
                    self.message = Some(
                        "Burette is already on the bench. Drag its stopcock in an arc to deliver drops."
                            .to_owned(),
                    );
                }
            }
            PanelItem::Pipette(slot) => {
                let filled = self.pipette_fills.get(slot).and_then(|fill| *fill);
                self.message = Some(if let Some(index) = filled {
                    let label = self
                        .data
                        .as_ref()
                        .and_then(|data| data.bottles.get(index))
                        .map_or("reagent", |bottle| bottle.label.as_str());
                    format!(
                        "Pipette is filled with {label}. Drag it to a vessel to deliver its fixed volume, or to Waste to discard."
                    )
                } else {
                    "Empty pipette. Drag it from Tools onto a reagent bottle in Chemicals to fill it, then drag it to a vessel."
                        .to_owned()
                });
            }
            PanelItem::PhProbe => {
                self.message = Some(if self.tool_allowed("ph_probe") {
                    "pH probe: drag from Tools into a vessel's liquid. The tip must finish below the surface."
                        .to_owned()
                } else {
                    "The pH probe is not available in this challenge or mystery.".to_owned()
                });
            }
            PanelItem::Thermometer => {
                self.message = Some(if self.tool_allowed("thermometer") {
                    "Thermometer: drag from Tools into a vessel's liquid. No temperature is shown when the engine has no heat estimate."
                        .to_owned()
                } else {
                    "The thermometer is not available in this challenge or mystery.".to_owned()
                });
            }
            PanelItem::Gas => {
                self.message = Some(if self.tool_allowed("gas_valve") {
                    "CO2 gas: drag from Chemicals onto a vessel and keep holding to add gas while the valve is open."
                        .to_owned()
                } else {
                    "The CO2 valve is not available in this challenge or mystery.".to_owned()
                });
            }
            PanelItem::StirBar => {
                if !self.tool_allowed("stirrer") {
                    self.message = Some(
                        "The stirrer is not available in this challenge or mystery.".to_owned(),
                    );
                } else {
                    self.stirring = !self.stirring;
                    self.message = Some(if self.stirring {
                        "Stir bar on. Mixing is cosmetic: the equilibrium solver always assumes perfect mixing.".to_owned()
                    } else {
                        "Stir bar off. Mixing is still assumed perfect by the equilibrium solver."
                            .to_owned()
                    });
                }
            }
            PanelItem::Waste => {
                self.message = Some(
                    "Waste beaker: drop a filled pipette, a solid jar, or an on-bench glassware vessel here to remove/discard it. Nothing reaches the engine."
                        .to_owned(),
                );
            }
        }
    }

    fn clamp_position_for_spec(spec: &VesselSpec, position: DPoint) -> DPoint {
        let half_width = spec.width_ratio * DESIGN_WIDTH * 0.5;
        let height = spec.height_ratio * DESIGN_HEIGHT;
        let min_x = half_width + 20.0;
        let max_x = (DESIGN_WIDTH - half_width - 20.0).max(min_x);
        let min_y = 250.0 + height;
        let max_y = 600.0_f32.max(min_y);
        DPoint::new(
            position.x.clamp(min_x, max_x),
            position.y.clamp(min_y, max_y),
        )
    }

    fn next_vessel_label(&self, spec: &VesselSpec) -> String {
        let sealed = spec.sealed;
        let style = spec.style;
        let title = if sealed {
            "Sealed flask"
        } else {
            match style {
                VesselStyle::Beaker => "Beaker",
                VesselStyle::Flask => "Flask",
            }
        };
        let count = (0..self.vessels.len())
            .filter(|index| {
                self.slot_spec(*index).is_some_and(|other| {
                    if sealed {
                        other.sealed
                    } else {
                        !other.sealed && other.style == style
                    }
                })
            })
            .count();
        format!("{title} {}", count + 1)
    }

    fn position_overlaps_vessels(&self, spec: &VesselSpec, position: DPoint) -> bool {
        let half = spec.width_ratio * DESIGN_WIDTH * 0.5;
        let height = spec.height_ratio * DESIGN_HEIGHT;
        let left = position.x - half - 12.0;
        let right = position.x + half + 12.0;
        let top = position.y - height - 12.0;
        let bottom = position.y + 12.0;
        (0..self.vessels.len()).any(|index| {
            if self.vessels[index].shelved {
                return false;
            }
            let Some(other) = self.vessel_geometry(index) else {
                return false;
            };
            left < other.cx + other.half_width
                && right > other.cx - other.half_width
                && top < other.bottom_y
                && bottom > other.top_y
        })
    }

    fn next_free_vessel_position(&self, spec: &VesselSpec) -> DPoint {
        let xs = [
            500.0_f32, 250.0, 750.0, 140.0, 860.0, 320.0, 680.0, 430.0, 570.0, 200.0, 800.0, 110.0,
            890.0,
        ];
        let ys = [600.0_f32, 525.0, 450.0, 375.0, 300.0, 250.0];
        for y in ys {
            for x in xs {
                let position = Self::clamp_position_for_spec(spec, DPoint::new(x, y));
                if !self.position_overlaps_vessels(spec, position) {
                    return position;
                }
            }
        }
        let index = self.vessels.len();
        Self::clamp_position_for_spec(
            spec,
            DPoint::new(140.0 + ((index * 67) % 720) as f32, 600.0),
        )
    }

    fn add_vessel(&mut self, spec_id: &str, at: Option<DPoint>, _now_s: f64) -> bool {
        if self.fixed_vessel_mode() {
            self.message = Some("The vessel is fixed in this challenge or mystery.".to_owned());
            return false;
        }
        let Some(data) = self.data.clone() else {
            return false;
        };
        let Some(spec) = data.vessel(spec_id).cloned() else {
            self.message = Some(format!("Unknown glassware `{spec_id}`."));
            return false;
        };
        if !self.worker_ready() {
            self.message = Some(
                "Solver is busy or still loading; wait a moment before adding glassware."
                    .to_owned(),
            );
            return false;
        }
        let setup = match LabSetup::with_load(&data, spec_id, 0.0, Vec::new(), Vec::new()) {
            Ok(setup) => setup,
            Err(error) => {
                self.message = Some(error);
                return false;
            }
        };
        let timeline = match LabTimeline::with_setup(
            Arc::clone(&data),
            self.bottle_checks.clone(),
            self.solid_checks.clone(),
            setup.clone(),
        ) {
            Ok(timeline) => timeline,
            Err(error) => {
                self.message = Some(error);
                return false;
            }
        };
        let label = self.next_vessel_label(&spec);
        let position = match at {
            Some(point) => Self::clamp_position_for_spec(&spec, point),
            None => self.next_free_vessel_position(&spec),
        };
        let index = self.vessels.len();
        self.vessels.push(VesselRuntime {
            spec_id: spec_id.to_owned(),
            label: label.clone(),
            setup,
            timeline: Some(timeline),
            results: vec![None],
            position,
            home_position: position,
            shelved: false,
        });
        // Force select_vessel to run and reset active probes/tools even when
        // this is the first vessel (index 0 == previous active_vessel).
        self.active_vessel = usize::MAX;
        self.select_vessel(index);
        self.message = Some(format!(
            "Added {label} to the bench (empty, {:.0} mL capacity). Drag the Wash bottle from Tools to add water, or drag a reagent/solid onto it.",
            spec.capacity_ml
        ));
        true
    }

    fn fill_pipette(&mut self, slot: usize, bottle_index: usize) -> bool {
        let Some(bottle) = self
            .data
            .as_ref()
            .and_then(|data| data.bottles.get(bottle_index))
        else {
            return false;
        };
        let label = bottle.label.clone();
        let bottle_id = bottle.id.clone();
        let allowed = self.bottle_allowed(bottle_index);
        let locked = self
            .active_timeline()
            .and_then(|timeline| timeline.bottle_status(&bottle_id))
            .is_some_and(|status| !status.is_unlocked());
        if !allowed {
            self.message = Some(format!(
                "Cannot fill pipette from {label}: not used in this mode."
            ));
            return false;
        }
        if locked {
            self.message = Some(format!(
                "Cannot fill pipette from {label}: locked by the engine."
            ));
            return false;
        }
        if let Some(fill) = self.pipette_fills.get_mut(slot) {
            *fill = Some(bottle_index);
            self.message = Some(format!(
                "Pipette filled with {label}. Drag it from Tools to a vessel."
            ));
            true
        } else {
            false
        }
    }

    fn deliver_pipette(
        &mut self,
        slot: usize,
        bottle_index: usize,
        vessel_index: usize,
        now_s: f64,
    ) -> bool {
        let Some(volume) = self
            .data
            .as_ref()
            .and_then(|data| data.pipette_volumes_ml.get(slot).copied())
        else {
            return false;
        };
        let Some(bottle_id) = self
            .data
            .as_ref()
            .and_then(|data| data.bottles.get(bottle_index))
            .map(|bottle| bottle.id.clone())
        else {
            return false;
        };
        if vessel_index != self.active_vessel {
            self.select_vessel(vessel_index);
        }
        if self.append_command(
            LabCommand::PipetteDispense {
                bottle_id,
                volume_ml: volume,
            },
            now_s,
        ) {
            if let Some(fill) = self.pipette_fills.get_mut(slot) {
                *fill = None;
            }
            self.message = Some(format!("Pipette delivered {volume:.1} mL to the vessel."));
            true
        } else {
            self.message = Some("Could not deliver the pipette volume to the vessel.".to_owned());
            false
        }
    }

    fn handle_panel_drop(
        &mut self,
        item: PanelItem,
        design: Option<DPoint>,
        screen: Option<Pos2>,
        now_s: f64,
    ) {
        if let Some(point) = design
            && self.point_on_shelf(point)
        {
            if !matches!(item, PanelItem::Waste) {
                self.store_panel_item(item, now_s);
            }
            return;
        }
        match item {
            PanelItem::Glassware(option) => {
                let Some(spec_id) = Self::glassware_spec_id(option) else {
                    return;
                };
                if self.fixed_vessel_mode() {
                    self.message =
                        Some("The vessel is fixed in this challenge or mystery.".to_owned());
                    return;
                }
                let Some(point) = design else {
                    return;
                };
                let _ = self.add_vessel(spec_id, Some(point), now_s);
            }
            PanelItem::Solid(index) => {
                if !self.tool_allowed("solids") {
                    self.message = Some(
                        "Solid dosing is not available in this challenge or mystery.".to_owned(),
                    );
                    return;
                }
                if screen.is_some_and(|pos| self.screen_in_waste_drop(pos)) {
                    self.message =
                        Some("Solid heap discarded; nothing was added to the engine.".to_owned());
                    return;
                }
                let Some(point) = design else {
                    return;
                };
                let Some(vessel_index) = self.vessel_at_point(point) else {
                    return;
                };
                let Some(solid_id) = self
                    .data
                    .as_ref()
                    .and_then(|data| data.solids.get(index))
                    .map(|solid| solid.id.clone())
                else {
                    return;
                };
                let label = self
                    .data
                    .as_ref()
                    .and_then(|data| data.solids.get(index))
                    .map(|solid| solid.label.clone())
                    .unwrap_or_else(|| solid_id.clone());
                if vessel_index != self.active_vessel {
                    self.select_vessel(vessel_index);
                }
                if self.append_command(LabCommand::AddSolid { solid_id, heaps: 1 }, now_s) {
                    self.cue(SoundCue::Clink);
                    self.message = Some(format!(
                        "Added one spatula heap of {label} to the selected vessel."
                    ));
                }
            }
            PanelItem::Burette => {
                if !self.tool_allowed("burette") {
                    self.message = Some(
                        "The burette is not available in this challenge or mystery.".to_owned(),
                    );
                    return;
                }
                if !self.worker_ready() {
                    return;
                }
                if let Some(point) = design {
                    self.burette_deployed = true;
                    self.burette_offset =
                        self.clamp_burette_offset(DPoint::new(point.x - BURETTE_X, 0.0));
                    self.message = Some(
                        "Burette placed on the bench. Drag its stand/tube to move it, and drag a reagent bottle from Chemicals onto it to load."
                            .to_owned(),
                    );
                }
            }
            PanelItem::StirBar => {
                if !self.tool_allowed("stirrer") {
                    return;
                }
                if let Some(point) = design
                    && let Some(vessel_index) = self.vessel_at_point(point)
                {
                    if vessel_index != self.active_vessel {
                        self.select_vessel(vessel_index);
                    }
                    self.stirring = !self.stirring;
                    self.message = Some(if self.stirring {
                        "Stir bar dropped in: cosmetic stirring on. Equilibrium always assumes perfect mixing.".to_owned()
                    } else {
                        "Stir bar removed: stirring off. Equilibrium still assumes perfect mixing."
                            .to_owned()
                    });
                }
            }
            PanelItem::Pipette(slot) => {
                if screen.is_some_and(|pos| self.screen_in_waste_drop(pos)) {
                    if self.pipette_fills.get(slot).is_some_and(Option::is_some) {
                        if let Some(fill) = self.pipette_fills.get_mut(slot) {
                            *fill = None;
                        }
                        self.message =
                            Some("Pipette contents discarded (no engine input).".to_owned());
                    }
                    return;
                }
                let Some(screen_pos) = screen else {
                    return;
                };
                if let Some(bottle_index) = self.bottle_card_at_screen(screen_pos) {
                    if self.pipette_fills.get(slot).is_some_and(Option::is_none) {
                        let _ = self.fill_pipette(slot, bottle_index);
                    }
                    return;
                }
                let Some(point) = design else {
                    return;
                };
                let Some(vessel_index) = self.vessel_at_point(point) else {
                    if self.pipette_fills.get(slot).is_some_and(Option::is_some) {
                        self.message = Some(
                            "Drag the filled pipette to a vessel to deliver its fixed volume."
                                .to_owned(),
                        );
                    }
                    return;
                };
                if let Some(bottle_index) = self.pipette_fills.get(slot).and_then(|fill| *fill) {
                    let _ = self.deliver_pipette(slot, bottle_index, vessel_index, now_s);
                }
            }
            PanelItem::PhProbe | PanelItem::Thermometer => {
                let Some(point) = design else {
                    return;
                };
                let kind = if matches!(item, PanelItem::PhProbe) {
                    ProbeKind::Ph
                } else {
                    ProbeKind::Thermometer
                };
                let tip = DPoint::new(point.x, point.y + 58.0);
                if !self.try_attach_probe(kind, point, tip) {
                    match kind {
                        ProbeKind::Ph => self.probe_attached = false,
                        ProbeKind::Thermometer => self.thermometer_attached = false,
                    }
                }
            }
            PanelItem::Bottle(_) | PanelItem::Wash | PanelItem::Gas | PanelItem::Waste => {}
        }
    }

    fn fill_fraction_for(&self, index: usize) -> f32 {
        let Some(slot) = self.vessels.get(index) else {
            return 0.0;
        };
        let Some(spec) = self.slot_spec(index) else {
            return 0.0;
        };
        let volume = slot
            .timeline
            .as_ref()
            .map_or(slot.setup.water_fill_ml, LabTimeline::dispensed_ml);
        (volume / spec.capacity_ml).clamp(0.0, 1.0) as f32
    }

    fn vessel_has_solvent(&self, index: usize) -> bool {
        self.vessels
            .get(index)
            .filter(|slot| !slot.shelved)
            .and_then(|slot| slot.timeline.as_ref())
            .is_some_and(|timeline| timeline.current_input().water_mass_kg > 0.0)
    }

    fn pointer_in_vessel_interior(&self, index: usize, point: DPoint) -> bool {
        let Some(vessel) = self.vessel_geometry(index) else {
            return false;
        };
        let inner_top = vessel.top_y - 26.0;
        let inner_bottom = vessel.bottom_y + 24.0;
        if point.y < inner_top || point.y > inner_bottom {
            return false;
        }
        let t = ((vessel.bottom_y - 8.0 - point.y) / (vessel.bottom_y - vessel.top_y - 18.0))
            .clamp(0.0, 1.0);
        let half = vessel.inner_half_width_at(t).max(vessel.half_width * 0.82) + 22.0;
        (point.x - vessel.cx).abs() <= half
    }

    fn tip_inside_liquid_for(&self, index: usize, tip: DPoint) -> bool {
        if !self.vessel_has_solvent(index) {
            return false;
        }
        let Some(spec) = self.slot_spec(index) else {
            return false;
        };
        let Some(vessel) = self.vessel_geometry(index) else {
            return false;
        };
        let fill = self.fill_fraction_for(index);
        if fill <= 0.01 {
            return false;
        }
        let inner_height = (vessel.bottom_y - vessel.top_y - 18.0).max(1.0);
        let height = super::render::liquid_height_fraction(spec.style, fill);
        let surface_y = vessel.bottom_y - 9.0 - inner_height * height;
        if tip.y < surface_y + 4.0 || tip.y > vessel.bottom_y - 3.0 {
            return false;
        }
        let t = ((vessel.bottom_y - 8.0 - tip.y) / inner_height).clamp(0.0, 1.0);
        (tip.x - vessel.cx).abs() < vessel.inner_half_width_at(t) + 6.0
    }

    fn tip_inside_liquid(&self, tip: DPoint) -> bool {
        self.tip_inside_liquid_for(self.active_vessel, tip)
    }

    fn try_attach_probe(&mut self, kind: ProbeKind, pointer: DPoint, tip: DPoint) -> bool {
        let (tool_key, probe_name) = match kind {
            ProbeKind::Ph => ("ph_probe", "pH probe"),
            ProbeKind::Thermometer => ("thermometer", "thermometer"),
        };
        if !self.tool_allowed(tool_key) {
            self.message = Some(format!(
                "The {probe_name} is not available in this challenge or mystery."
            ));
            return false;
        }
        let target = self
            .vessel_at_point(pointer)
            .or_else(|| self.vessel_drop_at_point(pointer))
            .unwrap_or(self.active_vessel);
        if self
            .vessels
            .get(target)
            .is_none_or(|slot| slot.shelved || slot.timeline.is_none())
        {
            self.message = Some(format!(
                "Drag the {probe_name} into a vessel with liquid to attach it."
            ));
            return false;
        }
        let label = self.vessels[target].label.clone();
        let has_water = self.vessel_has_solvent(target);
        let fill = self.fill_fraction_for(target);
        let inside = self.pointer_in_vessel_interior(target, pointer)
            || self.tip_inside_liquid_for(target, tip);
        if !has_water || fill <= 0.01 {
            self.message = Some(format!(
                "Add water to {label} before inserting the {probe_name}."
            ));
            return false;
        }
        if !inside {
            self.message = Some(format!(
                "Drop the {probe_name} into {label}'s liquid — anywhere on the vessel works."
            ));
            return false;
        }
        if target != self.active_vessel && !self.fixed_vessel_mode() {
            self.select_vessel(target);
        }
        if target != self.active_vessel {
            return false;
        }
        match kind {
            ProbeKind::Ph => {
                self.probe_attached = true;
                self.message = Some(format!(
                    "pH probe attached to {label}. Click the thought bubble to zoom in."
                ));
            }
            ProbeKind::Thermometer => {
                self.thermometer_attached = true;
                self.message = Some(format!("Thermometer attached to {label}."));
            }
        }
        true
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
            if self.vessels.get(index).is_none_or(|slot| slot.shelved) {
                continue;
            }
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
            if self.vessels.get(index).is_none_or(|slot| slot.shelved) {
                continue;
            }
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
        Self::clamp_position_for_spec(spec, position)
    }

    fn select_vessel(&mut self, index: usize) {
        if index >= self.vessels.len() || self.vessels[index].shelved {
            return;
        }
        if index == self.active_vessel && self.active_slot().is_some() {
            return;
        }
        self.active_vessel = index;
        self.probe_attached = false;
        self.thermometer_attached = false;
        self.drag_tool = None;
        self.drag_probe = None;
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

    fn update_pointer(&mut self, ui: &Ui, layout: &SceneLayout, now_s: f64, blocked: &[Rect]) {
        let Some(data) = self.data.clone() else {
            return;
        };
        let (pressed, down, released, pointer_pos) = ui.input(|input| {
            (
                input.pointer.primary_pressed(),
                input.pointer.primary_down(),
                input.pointer.primary_released(),
                input.pointer.interact_pos(),
            )
        });
        self.last_pointer_screen = pointer_pos;
        let pointer = pointer_pos.map(|pos| layout.to_design(pos));
        self.last_pointer_design = pointer;
        let blocked_hit =
            pointer_pos.is_some_and(|pos| blocked.iter().any(|rect| rect.contains(pos)));
        let scene_pointer = pointer
            .filter(|_| pointer_pos.is_some_and(|pos| layout.rect.contains(pos)) && !blocked_hit);
        let drag_pointer = if blocked_hit { None } else { pointer };

        // Cabinet card drags take priority until they enter the scene.
        if let Some(mut drag) = self.panel_drag {
            if released || !down {
                let dropped_design = scene_pointer;
                self.panel_drag = None;
                self.gas_valve_hold = false;
                self.valve_next_at = None;
                self.handle_panel_drop(drag.item, dropped_design, pointer_pos, now_s);
            } else {
                if let Some(pos) = pointer_pos
                    && (pos - drag.press_pointer).length() > 4.0
                {
                    drag.moved = true;
                }
                let mut transferred = false;
                if let Some(dpoint) = scene_pointer.filter(|point| !self.point_on_shelf(*point)) {
                    match drag.item {
                        PanelItem::Bottle(index) => {
                            if self.drag_tool.is_none() {
                                self.drag_tool = Some(ToolDrag {
                                    kind: ToolKind::Bottle(index),
                                    grab_offset: DPoint::new(0.0, 0.0),
                                    press_pointer: dpoint,
                                    moved: true,
                                    docked: false,
                                    center: dpoint,
                                    angle_deg: 0.0,
                                    tilt_deg: 0.0,
                                });
                                self.panel_drag = None;
                                self.press_target = None;
                                self.message = None;
                                transferred = true;
                            }
                        }
                        PanelItem::Wash => {
                            if self.drag_tool.is_none() {
                                self.drag_tool = Some(ToolDrag {
                                    kind: ToolKind::Wash,
                                    grab_offset: DPoint::new(0.0, 0.0),
                                    press_pointer: dpoint,
                                    moved: true,
                                    docked: false,
                                    center: dpoint,
                                    angle_deg: 0.0,
                                    tilt_deg: 0.0,
                                });
                                self.panel_drag = None;
                                self.press_target = None;
                                self.message = None;
                                transferred = true;
                            }
                        }
                        PanelItem::Pipette(slot) => {
                            if self.drag_tool.is_none() {
                                self.drag_tool = Some(ToolDrag {
                                    kind: ToolKind::Pipette(slot),
                                    grab_offset: DPoint::new(0.0, 0.0),
                                    press_pointer: dpoint,
                                    moved: true,
                                    docked: false,
                                    center: dpoint,
                                    angle_deg: 0.0,
                                    tilt_deg: 0.0,
                                });
                                self.panel_drag = None;
                                self.press_target = None;
                                self.message = None;
                                transferred = true;
                            }
                        }
                        PanelItem::PhProbe | PanelItem::Thermometer => {
                            if self.drag_probe.is_none() {
                                let kind = if drag.item == PanelItem::PhProbe {
                                    ProbeKind::Ph
                                } else {
                                    ProbeKind::Thermometer
                                };
                                let handle = DPoint::new(dpoint.x, dpoint.y - 36.0);
                                let tip = DPoint::new(dpoint.x, dpoint.y + 58.0);
                                self.drag_probe = Some(ProbeDrag {
                                    kind,
                                    grab_offset: DPoint::new(0.0, -36.0),
                                    press_pointer: dpoint,
                                    moved: true,
                                    was_attached: false,
                                    handle,
                                    tip,
                                });
                                self.panel_drag = None;
                                self.press_target = None;
                                self.message = None;
                                transferred = true;
                            }
                        }
                        PanelItem::Gas => {
                            if let Some(target) = self
                                .vessel_at_point(dpoint)
                                .or_else(|| self.vessel_drop_at_point(dpoint))
                            {
                                if target != self.active_vessel && !self.fixed_vessel_mode() {
                                    self.select_vessel(target);
                                }
                                let over_active = self
                                    .vessel_geometry(self.active_vessel)
                                    .is_some_and(|vessel| {
                                        (dpoint.x - vessel.cx).abs() <= vessel.half_width + 40.0
                                            && dpoint.y >= vessel.top_y - 100.0
                                            && dpoint.y <= vessel.bottom_y + 28.0
                                    });
                                if over_active && self.tool_allowed("gas_valve") {
                                    if !self.gas_valve_hold {
                                        self.message = Some(
                                            "CO2 valve open — keep holding over the vessel to add gas."
                                                .to_owned(),
                                        );
                                    }
                                    self.gas_valve_hold = true;
                                } else {
                                    self.gas_valve_hold = false;
                                    self.valve_next_at = None;
                                }
                            } else {
                                self.gas_valve_hold = false;
                                self.valve_next_at = None;
                            }
                        }
                        PanelItem::Solid(_)
                        | PanelItem::Glassware(_)
                        | PanelItem::Burette
                        | PanelItem::StirBar
                        | PanelItem::Waste => {}
                    }
                } else {
                    if matches!(drag.item, PanelItem::Gas) {
                        self.gas_valve_hold = false;
                        self.valve_next_at = None;
                    }
                    if matches!(drag.item, PanelItem::PhProbe | PanelItem::Thermometer)
                        && self.drag_probe.is_none()
                    {
                        self.drag_probe = None;
                    }
                }
                if !transferred {
                    self.panel_drag = Some(drag);
                }
            }
        }

        if pressed && blocked_hit && self.message.is_some() {
            self.message = None;
        }
        if pressed && self.panel_drag.is_none() {
            self.message = None;
            if let Some(pointer) = scene_pointer {
                self.handle_press(&data, pointer);
            }
        }

        // Pressing a shelf chip and moving starts a drag from storage.
        if down
            && self.panel_drag.is_none()
            && self.drag_tool.is_none()
            && self.drag_probe.is_none()
            && self.drag_vessel.is_none()
            && let Some(PressTarget::Shelf(slot)) = self.press_target
            && let (Some(pointer), Some(start)) = (drag_pointer, self.press_pointer)
            && ((pointer.x - start.x).powi(2) + (pointer.y - start.y).powi(2)).sqrt() > 8.0
        {
            self.start_shelf_drag(slot, pointer, now_s);
        }

        // Burette stopcock drag.
        if let Some(drag) = self.burette_drag.as_mut() {
            if let Some(pointer) = drag_pointer {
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

        // Dragging the deployed burette stand/tube repositions or stores it.
        if let Some(mut drag) = self.drag_burette {
            if let Some(pointer) = drag_pointer {
                let distance = ((pointer.x - drag.press_pointer.x).powi(2)
                    + (pointer.y - drag.press_pointer.y).powi(2))
                .sqrt();
                if distance > 8.0 {
                    drag.moved = true;
                }
                if drag.moved {
                    let raw = DPoint::new(
                        pointer.x - drag.grab_offset.x,
                        pointer.y - drag.grab_offset.y,
                    );
                    self.burette_offset = self.clamp_burette_offset(raw);
                }
            }
            self.drag_burette = Some(drag);
            if released || !down {
                let drag = self.drag_burette.take().unwrap_or(drag);
                if drag.moved {
                    self.press_target = None;
                    let dropped_on_waste = self
                        .last_pointer_screen
                        .is_some_and(|pos| self.screen_in_waste_drop(pos));
                    let dropped_on_shelf = self
                        .last_pointer_design
                        .is_some_and(|point| self.point_on_shelf(point));
                    if dropped_on_waste {
                        self.burette_deployed = false;
                        self.burette_drag = None;
                        self.burette_angle_deg = 0.0;
                        self.drop_budget_ml = 0.0;
                        self.burette_offset = DPoint::new(0.0, 0.0);
                        self.message = Some(
                            "Burette removed from the bench and returned to the Tools cabinet."
                                .to_owned(),
                        );
                    } else if dropped_on_shelf {
                        let already = self
                            .shelf
                            .iter()
                            .any(|entry| matches!(entry, ShelfEntry::Item(PanelItem::Burette)));
                        if already {
                            self.message =
                                Some("Burette is already stored on the shelf.".to_owned());
                        } else if self.shelf.len() >= self.shelf_capacity() {
                            self.message = Some(format!(
                                "Shelf is full ({} items). Add a shelf row or remove something first.",
                                self.shelf_capacity()
                            ));
                        } else {
                            self.burette_deployed = false;
                            self.burette_drag = None;
                            self.burette_angle_deg = 0.0;
                            self.drop_budget_ml = 0.0;
                            self.burette_offset = DPoint::new(0.0, 0.0);
                            self.shelf.push(ShelfEntry::Item(PanelItem::Burette));
                            self.message = Some(
                                "Stored Burette on the shelf. Click or drag it back to deploy it."
                                    .to_owned(),
                            );
                        }
                    } else {
                        self.message = Some(
                            "Moved the burette. Drag its gold stopcock to titrate; drop the burette on the shelf to store it or on Waste to remove it."
                                .to_owned(),
                        );
                    }
                }
            }
        }

        let active_vessel_geometry = self.vessel_geometry(self.active_vessel);
        if let Some(mut drag) = self.drag_vessel {
            if let Some(pointer) = drag_pointer {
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
                    let dropped_on_waste = self
                        .last_pointer_screen
                        .is_some_and(|pos| self.screen_in_waste_drop(pos));
                    if dropped_on_waste {
                        let _ = self.remove_vessel(drag.index, now_s);
                    } else if pointer.is_some_and(|point| self.point_on_shelf(point)) {
                        let _ = self.shelve_vessel(drag.index, now_s);
                    } else {
                        if let Some(position) =
                            self.vessels.get(drag.index).map(|slot| slot.position)
                        {
                            let clamped = self.clamp_vessel_position(drag.index, position);
                            if let Some(slot) = self.vessels.get_mut(drag.index) {
                                slot.position = clamped;
                            }
                        }
                        if let Some(slot) = self.vessels.get(drag.index) {
                            self.message = Some(format!(
                                "Moved {}. Drag to reposition; tap to select; drop on the shelf to store it, or on Waste to remove it.",
                                slot.label
                            ));
                        }
                    }
                }
            }
        }

        let active_shelf_zone = if self.shelf_open {
            Some(self.shelf_drop_zone())
        } else {
            None
        };
        if let Some(drag) = self.drag_tool.as_mut() {
            if let Some(pointer) = drag_pointer {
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
                        // The shelf sits above the vessel mouth; hovering over
                        // it means "store", not "dock and pour".
                        if !active_shelf_zone.is_some_and(|zone| point_in_rect(pointer, zone)) {
                            let dock_target = DPoint::new(vessel.cx, vessel.top_y - 88.0);
                            let dock_distance = ((center.x - dock_target.x).powi(2)
                                + (center.y - dock_target.y).powi(2))
                            .sqrt();
                            if dock_distance < 105.0 {
                                drag.docked = true;
                            }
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
                    if drag.moved {
                        let pointer_design = self.last_pointer_design;
                        if pointer_design.is_some_and(|point| self.point_on_shelf(point)) {
                            let item = match drag.kind {
                                ProbeKind::Ph => PanelItem::PhProbe,
                                ProbeKind::Thermometer => PanelItem::Thermometer,
                            };
                            match drag.kind {
                                ProbeKind::Ph => self.probe_attached = false,
                                ProbeKind::Thermometer => self.thermometer_attached = false,
                            }
                            self.store_panel_item(item, now_s);
                        } else if let Some(pointer) = pointer_design
                            && !self.try_attach_probe(drag.kind, pointer, drag.tip)
                        {
                            match drag.kind {
                                ProbeKind::Ph => self.probe_attached = false,
                                ProbeKind::Thermometer => self.thermometer_attached = false,
                            }
                        }
                    } else {
                        match drag.kind {
                            ProbeKind::Ph => self.probe_attached = drag.was_attached,
                            ProbeKind::Thermometer => {
                                self.thermometer_attached = drag.was_attached;
                            }
                        }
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
        let Some(handle) = self.probe_handle_position(kind) else {
            return;
        };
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
        let _ = data;
        self.press_target = None;
        self.press_pointer = Some(pointer);
        self.drag_vessel = None;

        if let Some(slot) = self.shelf_slot_at(pointer) {
            self.press_target = Some(PressTarget::Shelf(slot));
            return;
        }

        // Attached probe handles can be grabbed and moved or removed.
        if self.tool_allowed("ph_probe")
            && let Some(handle) = self.probe_handle_position(ProbeKind::Ph)
            && (pointer.x - handle.x).powi(2) + (pointer.y - handle.y).powi(2) <= 30.0 * 30.0
        {
            self.start_probe_drag(ProbeKind::Ph, pointer);
            return;
        }
        if self.tool_allowed("thermometer")
            && let Some(handle) = self.probe_handle_position(ProbeKind::Thermometer)
            && (pointer.x - handle.x).powi(2) + (pointer.y - handle.y).powi(2) <= 30.0 * 30.0
        {
            self.start_probe_drag(ProbeKind::Thermometer, pointer);
            return;
        }

        if self.tool_allowed("burette") && self.burette_deployed {
            let handle = self.burette_stopcock_handle();
            if (pointer.x - handle.x).powi(2) + (pointer.y - handle.y).powi(2) <= 34.0 * 34.0 {
                self.burette_drag = Some(BuretteDrag {
                    pivot: self.burette_stopcock_pivot(),
                    angle_deg: 0.0,
                    moved: false,
                });
                self.burette_angle_deg = 0.0;
                self.drop_budget_ml = 0.0;
                return;
            }
            if self.burette_body_hit(pointer) {
                // Dragging the stand/tube moves the deployed burette; a tap
                // still opens its volume inspector via press_target.
                self.press_target = Some(PressTarget::Burette);
                self.drag_burette = Some(BuretteMoveDrag {
                    grab_offset: DPoint::new(
                        pointer.x - self.burette_offset.x,
                        pointer.y - self.burette_offset.y,
                    ),
                    press_pointer: pointer,
                    moved: false,
                });
                return;
            }
        }
        let near_flame =
            (pointer.x - FLAME_KNOB.x).powi(2) + (pointer.y - FLAME_KNOB.y).powi(2) <= 27.0 * 27.0;
        let near_stir = (pointer.x - STIR_BUTTON.x).powi(2) + (pointer.y - STIR_BUTTON.y).powi(2)
            <= 27.0 * 27.0;
        if (near_flame || near_stir) && self.active_slot().is_none() {
            self.message =
                Some("Add glassware from Tools before using the heater or stirrer.".to_owned());
            return;
        }
        if (near_flame || near_stir) && !self.active_vessel_on_heater() {
            self.message = Some(
                "Heater and Stir apply only to the active vessel seated on the heater plate. Drag it onto the center plate (or tap the vessel on the plate) first."
                    .to_owned(),
            );
            return;
        }
        if self.tool_allowed("hotplate") && near_flame {
            self.heater_hold = true;
            self.heater_next_at = None;
            return;
        }
        if self.tool_allowed("stirrer") && near_stir {
            self.stirring = !self.stirring;
            self.message = Some(if self.stirring {
                "Stirrer on. Mixing is cosmetic: the equilibrium solver always assumes perfect mixing.".to_owned()
            } else {
                "Stirrer off. Mixing is still assumed perfect by the equilibrium solver.".to_owned()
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
        let last_screen = self.last_pointer_screen;
        if !drag.docked
            && self
                .last_pointer_design
                .is_some_and(|point| self.point_on_shelf(point))
        {
            let item = match drag.kind {
                ToolKind::Bottle(index) => Some(PanelItem::Bottle(index)),
                ToolKind::Wash => Some(PanelItem::Wash),
                ToolKind::Pipette(slot) => Some(PanelItem::Pipette(slot)),
            };
            if let Some(item) = item {
                self.store_panel_item(item, now_s);
            }
            return;
        }
        if let ToolKind::Pipette(slot) = drag.kind {
            if last_screen.is_some_and(|pos| self.screen_in_waste_drop(pos)) {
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
                    } else {
                        self.message =
                            Some("Could not deliver the pipette volume to the vessel.".to_owned());
                    }
                } else {
                    self.message = Some(
                        "Drag the filled pipette to a vessel to deliver its fixed volume."
                            .to_owned(),
                    );
                }
                return;
            }
            // Empty pipette: fill when dropped on a reagent card in Chemicals.
            if drag.moved
                && let Some(pos) = last_screen
                && let Some(index) = self.bottle_card_at_screen(pos)
            {
                let Some(data) = self.data.as_ref() else {
                    return;
                };
                let Some(bottle) = data.bottles.get(index) else {
                    return;
                };
                let allowed = self.bottle_allowed(index);
                let locked = self
                    .active_timeline()
                    .and_then(|timeline| timeline.bottle_status(&bottle.id))
                    .is_some_and(|status| !status.is_unlocked());
                let label = bottle.label.clone();
                if allowed && !locked {
                    if let Some(fill) = self.pipette_fills.get_mut(slot) {
                        *fill = Some(index);
                    }
                    self.message = Some(format!(
                        "Pipette filled with {label}. Drag it from Tools to a vessel."
                    ));
                } else if !allowed {
                    self.message = Some(format!(
                        "Cannot fill pipette from {label}: not used in this mode."
                    ));
                } else {
                    self.message = Some(format!(
                        "Cannot fill pipette from {label}: locked by the engine."
                    ));
                }
                return;
            }
            if drag.moved {
                self.message = Some(
                    "Drop an empty pipette on a reagent card in Chemicals to fill it.".to_owned(),
                );
            }
            return;
        }

        if !drag.docked {
            if self.tool_allowed("burette")
                && self.burette_deployed
                && point_in_rect(release_pointer, self.burette_load_zone())
                && let ToolKind::Bottle(index) = drag.kind
                && let Some(data) = self.data.as_ref()
                && let Some(bottle) = data.bottles.get(index)
            {
                if self.bottle_allowed(index) && self.bottle_draggable(index) {
                    let label = bottle.label.clone();
                    self.burette_bottle = Some(index);
                    if let Some(data) = self.data.as_ref() {
                        self.burette_remaining_ml = data.burette_capacity_ml;
                    }
                    self.drop_budget_ml = 0.0;
                    self.message = Some(format!(
                        "Burette loaded with {label}. Drag its gold stopcock in an arc to deliver drops."
                    ));
                }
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
                            "Wash bottle: drag it to a vessel and swing the pointer in an arc to add pure water."
                                .to_owned(),
                        );
                    }
                    ToolKind::Pipette(_) => {}
                }
            }
        }
    }

    fn scoop_heap(&mut self, index: usize, now_s: f64) {
        let _ = now_s;
        if !self.tool_allowed("solids") {
            self.message =
                Some("Solid dosing is not available in this challenge or mystery.".to_owned());
            return;
        }
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let Some(solid) = data.solids.get(index) else {
            return;
        };
        let label = solid.label.clone();
        let mass = solid.heap_mass_g();
        let locked_reason = self
            .active_timeline()
            .and_then(|timeline| timeline.solid_status(&solid.id))
            .and_then(|status| status.locked_reason.clone());
        if let Some(reason) = locked_reason {
            self.message = Some(format!("{label} is locked by the engine: {reason}"));
            return;
        }
        self.carried_heap = Some(index);
        self.message = Some(format!(
            "Balance: {mass:.4} g ({label}). Tap a vessel to add it, drop it on Waste to discard, or drag the solid jar directly from Chemicals."
        ));
    }

    fn handle_tap(&mut self, _data: &GameData, target: PressTarget, now_s: f64) {
        match target {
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
            PressTarget::Burette => {
                if self
                    .scene_tree()
                    .and_then(|tree| tree.number("burette_volume").cloned())
                    .is_some()
                {
                    self.inspect("burette_volume");
                } else {
                    self.message = Some(
                        "Drag the Burette from Tools onto the bench, then drop a reagent bottle on it."
                            .to_owned(),
                    );
                }
            }
            PressTarget::Shelf(slot) => {
                let Some(entry) = self.shelf.get(slot).copied() else {
                    return;
                };
                match entry {
                    ShelfEntry::Vessel(index) => {
                        let _ = self.restore_shelved_vessel(index, None, now_s);
                    }
                    ShelfEntry::Item(item) => {
                        if matches!(item, PanelItem::Burette)
                            && self.tool_allowed("burette")
                            && self.pipeline_ready()
                        {
                            self.shelf.remove(slot);
                        }
                        self.handle_panel_click(item, now_s);
                    }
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
                .map_or(self.burette_tip().x, |vessel| vessel.cx),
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
        let has_active = self.active_slot().is_some();
        let vessel = if has_active {
            self.vessel_geometry(self.active_vessel)?
        } else {
            VesselGeometry::from_spec(spec)
        };
        let fill_fraction = if has_active {
            self.current_fill_fraction()
        } else {
            0.0
        };
        // The bench is clean by default: reagent and wash bottles exist in
        // the scene only while being dragged out of a cabinet.
        let mut bottles = Vec::new();
        if let Some(drag) = self.drag_tool.as_ref() {
            match drag.kind {
                ToolKind::Bottle(index) => {
                    if let Some(bottle) = data.bottles.get(index) {
                        let status = self
                            .active_timeline()
                            .and_then(|timeline| timeline.bottle_status(&bottle.id));
                        let engine_locked = status.is_some_and(|status| !status.is_unlocked());
                        let unavailable = !self.bottle_allowed(index);
                        let remaining = self.remaining_for_kind(ToolKind::Bottle(index));
                        bottles.push(BottlePose {
                            label: bottle.label.clone(),
                            center: drag.center,
                            angle_deg: drag.angle_deg,
                            cap: bottle.cap_colour,
                            fill_fraction: (remaining / bottle.fill_ml).clamp(0.0, 1.0) as f32,
                            locked: engine_locked,
                            unavailable,
                            wash: false,
                            shadow: false,
                        });
                    }
                }
                ToolKind::Wash => {
                    let wash_remaining = self.remaining_for_kind(ToolKind::Wash);
                    bottles.push(BottlePose {
                        label: "Wash bottle".to_owned(),
                        center: drag.center,
                        angle_deg: drag.angle_deg,
                        cap: RgbColour {
                            r: 86,
                            g: 154,
                            b: 224,
                        },
                        fill_fraction: (wash_remaining / data.wash_bottle.capacity_ml)
                            .clamp(0.0, 1.0) as f32,
                        locked: false,
                        unavailable: false,
                        wash: true,
                        shadow: false,
                    });
                }
                ToolKind::Pipette(_) => {}
            }
        }

        let probe = if let Some(drag) = self.drag_probe.as_ref()
            && drag.kind == ProbeKind::Ph
        {
            ProbePose {
                handle: drag.handle,
                tip: drag.tip,
                in_solution: self.tip_inside_liquid(drag.tip),
                wire: true,
                visible: true,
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
                visible: true,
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
            if self.vessels.get(index).is_none_or(|slot| slot.shelved)
                || (has_active && index == self.active_vessel)
            {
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
        let burette_tip = self.burette_tip();
        let active_drops: Vec<DropPose> = self
            .drops
            .iter()
            .filter_map(|drop| {
                let progress = ((now_s - drop.started_s) / 0.28).clamp(0.0, 1.0) as f32;
                if progress >= 1.0 {
                    return None;
                }
                Some(DropPose {
                    x: burette_tip.x + (drop.target_x - burette_tip.x) * progress,
                    y: burette_tip.y + (drop.target_y - burette_tip.y) * progress,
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
                vessel_visible: has_active,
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
                stir_on: self.stirring && self.active_vessel_on_heater(),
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
                burette_visible: self.burette_deployed,
                burette_offset: self.burette_offset,
                time_s: now_s as f32,
            },
            spec,
        ))
    }

    /// Render the complete Virtual Lab screen.
    pub fn show(&mut self, ui: &mut Ui) {
        let now_s = ui.input(|input| input.time);
        self.poll_worker(now_s);

        if let Some(error) = self.setup_error.clone() {
            ui.heading("Virtual Lab unavailable");
            ui.colored_label(Color32::from_rgb(230, 120, 100), error);
            return;
        }
        if self.hplc_mode {
            if self.hplc_lab.show(ui) {
                self.hplc_mode = false;
            }
            return;
        }
        if self.science_view {
            self.show_science_view(ui);
            return;
        }

        if self.zoom_open {
            // Zoom view: hide both cabinets and the toolbar so the left
            // readout panel and enlarged glassware/probe fill the workspace.
            self.show_scene(ui, ui.available_size(), now_s);
            self.paint_drag_ghost(ui);
            if self.pending.is_some()
                || self.drag_tool.is_some()
                || self.drag_probe.is_some()
                || self.drag_vessel.is_some()
                || self.panel_drag.is_some()
                || self.burette_drag.is_some()
                || self.drag_burette.is_some()
                || self.gas_valve_hold
                || self.heater_hold
                || !self.drops.is_empty()
            {
                ui.ctx().request_repaint();
            }
            return;
        }

        let compact = ui.available_width() < 760.0;
        if compact {
            // Phone/tablet layout: never reserve two fixed side cabinets on a
            // narrow viewport. Cabinets become a single bottom drawer so the
            // scene gets the full screen width.
            let drawer_height = (ui.available_height() * 0.42).clamp(170.0, 380.0);
            if self.compact_drawer != 0 {
                egui::Panel::bottom("virtual_lab_compact_drawer")
                    .resizable(false)
                    .exact_size(drawer_height)
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| match self.compact_drawer {
                        1 => {
                            self.tools_open = true;
                            self.show_tools_cabinet(ui, now_s);
                            if !self.tools_open {
                                self.compact_drawer = 0;
                            }
                        }
                        2 => {
                            self.chemicals_open = true;
                            self.show_chemicals_cabinet(ui, now_s);
                            if !self.chemicals_open {
                                self.compact_drawer = 0;
                            }
                        }
                        _ => {}
                    });
            }
            ui.vertical(|ui| {
                self.show_center_toolbar(ui, now_s);
                ui.horizontal_wrapped(|ui| {
                    ui.small("Phone layout:");
                    if ui
                        .selectable_label(self.compact_drawer == 1, "Tools")
                        .clicked()
                    {
                        self.compact_drawer = if self.compact_drawer == 1 { 0 } else { 1 };
                    }
                    if ui
                        .selectable_label(self.compact_drawer == 2, "Chemicals")
                        .clicked()
                    {
                        self.compact_drawer = if self.compact_drawer == 2 { 0 } else { 2 };
                    }
                    if self.compact_drawer != 0 && ui.button("Hide drawer").clicked() {
                        self.compact_drawer = 0;
                    }
                });
                let size = ui.available_size();
                self.show_scene(ui, size, now_s);
            });
        } else {
            let tools_width = if self.tools_open {
                TOOLS_PANEL_WIDTH
            } else {
                COLLAPSED_TAB_WIDTH
            };
            egui::Panel::left("virtual_lab_tools_cabinet")
                .resizable(false)
                .exact_size(tools_width)
                .show_separator_line(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    self.show_tools_cabinet(ui, now_s);
                });
            let chemicals_width = if self.chemicals_open {
                CHEMICALS_PANEL_WIDTH
            } else {
                COLLAPSED_TAB_WIDTH
            };
            egui::Panel::right("virtual_lab_chemicals_cabinet")
                .resizable(false)
                .exact_size(chemicals_width)
                .show_separator_line(false)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    self.show_chemicals_cabinet(ui, now_s);
                });

            ui.vertical(|ui| {
                self.show_center_toolbar(ui, now_s);
                let size = ui.available_size();
                self.show_scene(ui, size, now_s);
            });
        }
        self.paint_drag_ghost(ui);

        if self.pending.is_some()
            || self.drag_tool.is_some()
            || self.drag_probe.is_some()
            || self.drag_vessel.is_some()
            || self.panel_drag.is_some()
            || self.burette_drag.is_some()
            || self.drag_burette.is_some()
            || self.gas_valve_hold
            || self.heater_hold
            || !self.drops.is_empty()
        {
            ui.ctx().request_repaint();
        }
    }

    fn apply_panel_events(&mut self, events: Vec<PanelEvent>, now_s: f64) {
        for event in events {
            match event {
                PanelEvent::Click(item) => self.handle_panel_click(item, now_s),
                PanelEvent::DragStart(item, pos) => {
                    if self.panel_item_draggable(item) {
                        self.panel_drag = Some(PanelDrag {
                            item,
                            press_pointer: pos,
                            moved: false,
                        });
                        self.drag_tool = None;
                        self.drag_probe = None;
                        self.press_target = None;
                        self.message = None;
                    } else {
                        self.handle_panel_click(item, now_s);
                    }
                }
            }
        }
    }

    fn show_tools_cabinet(&mut self, ui: &mut Ui, now_s: f64) {
        self.waste_drop_rect = None;
        if !self.tools_open {
            if show_collapsed_cabinet(ui, "TOOLS", ACCENT_GOLD, false) {
                self.tools_open = true;
            }
            return;
        }
        let Some(data) = self.data.clone() else {
            return;
        };
        let wash_allowed = self.tool_allowed("wash_bottle");
        let wash_remaining = self.remaining_for_kind(ToolKind::Wash);
        let fixed = self.fixed_vessel_mode();
        let worker_ready = self.worker_ready();
        let ready = self.pipeline_ready();
        let glassware_styles: Vec<(bool, VesselStyle)> = GLASSWARE_SPECS
            .iter()
            .map(|id| match data.vessel(id) {
                Some(spec) => (true, spec.style),
                None => (false, VesselStyle::Beaker),
            })
            .collect();
        let pipette_cards: Vec<(String, Option<RgbColour>)> = self
            .pipette_fills
            .iter()
            .map(|fill| {
                fill.and_then(|index| data.bottles.get(index)).map_or_else(
                    || ("empty · drag to a bottle".to_owned(), None),
                    |bottle| {
                        (
                            format!("filled · {}", bottle.label),
                            Some(bottle.cap_colour),
                        )
                    },
                )
            })
            .collect();
        let burette_allowed = self.tool_allowed("burette");
        let probe_allowed = self.tool_allowed("ph_probe");
        let thermometer_allowed = self.tool_allowed("thermometer");
        let stir_allowed = self.tool_allowed("stirrer");
        let pipettes_allowed = self.tool_allowed("pipettes");
        let burette_deployed = self.burette_deployed;
        let burette_ml = self.burette_remaining_ml;
        let stirring = self.stirring;
        let pipette_volumes = data.pipette_volumes_ml.clone();
        let panel_generation = self.panel_generation;

        let mut events = Vec::new();
        let mut collapse = false;
        let mut waste_rect = None;
        egui::Frame::new()
            .fill(CABINET_FILL)
            .stroke(Stroke::new(1.0, CABINET_STROKE))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                configure_cabinet_scroll(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("TOOLS")
                            .strong()
                            .size(18.0)
                            .color(ACCENT_GOLD),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("◀")
                            .on_hover_text("Collapse Tools cabinet")
                            .clicked()
                        {
                            collapse = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("drag out · scroll ↕")
                        .small()
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                let scroll_height = (ui.available_height() - 2.0).max(100.0);
                ScrollArea::vertical()
                    .id_salt(("virtual_lab_tools_scroll", panel_generation))
                    .max_height(scroll_height)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        cabinet_section_header(ui, "GLASSWARE", "click or drag to add");
                        for (option, spec_id) in GLASSWARE_SPECS.iter().enumerate() {
                            let (exists, style) = glassware_styles[option];
                            let draggable = !fixed && exists && worker_ready;
                            let detail = if fixed {
                                "fixed in this mode".to_owned()
                            } else if !exists {
                                "not configured".to_owned()
                            } else if !worker_ready {
                                "loading solver…".to_owned()
                            } else {
                                format!("{} · add to bench", Self::glassware_capacity(spec_id))
                            };
                            panel_card(
                                ui,
                                ("tool_glassware", option),
                                &CardSpec {
                                    title: Self::glassware_title(spec_id),
                                    detail: &detail,
                                    item: PanelItem::Glassware(option),
                                    icon: PanelIcon::Glassware(style),
                                    accent: ACCENT_GOLD,
                                    draggable,
                                    locked: false,
                                },
                                &mut events,
                            );
                            ui.add_space(5.0);
                        }

                        cabinet_section_header(ui, "TOOLS", "drag out");
                        let wash_detail = if !wash_allowed {
                            "not in this mode".to_owned()
                        } else {
                            format!("{wash_remaining:.1} mL · pure water")
                        };
                        panel_card(
                            ui,
                            "tool_wash",
                            &CardSpec {
                                title: "Wash bottle",
                                detail: &wash_detail,
                                item: PanelItem::Wash,
                                icon: PanelIcon::Wash,
                                accent: Color32::from_rgb(86, 154, 224),
                                locked: false,
                                draggable: wash_allowed && wash_remaining > 0.05 && ready,
                            },
                            &mut events,
                        );
                        ui.add_space(5.0);
                        let burette_detail = if !burette_allowed {
                            "not in this mode".to_owned()
                        } else if burette_deployed {
                            format!("on bench · {burette_ml:.0} mL tool")
                        } else {
                            "drag to bench or tap".to_owned()
                        };
                        panel_card(
                            ui,
                            "tool_burette",
                            &CardSpec {
                                title: "Burette",
                                detail: &burette_detail,
                                item: PanelItem::Burette,
                                icon: PanelIcon::Burette,
                                accent: ACCENT_GOLD,
                                locked: false,
                                draggable: burette_allowed && worker_ready,
                            },
                            &mut events,
                        );
                        ui.add_space(5.0);
                        pipette_group_card(
                            ui,
                            &pipette_volumes,
                            &pipette_cards,
                            pipettes_allowed && ready,
                            &mut events,
                        );
                        ui.add_space(5.0);
                        let probe_detail = if probe_allowed {
                            "drag into liquid"
                        } else {
                            "not in this mode"
                        };
                        panel_card(
                            ui,
                            "tool_ph_probe",
                            &CardSpec {
                                title: "pH probe",
                                detail: probe_detail,
                                item: PanelItem::PhProbe,
                                icon: PanelIcon::Probe,
                                accent: ACCENT_CYAN,
                                locked: false,
                                draggable: probe_allowed,
                            },
                            &mut events,
                        );
                        ui.add_space(5.0);
                        let thermometer_detail = if thermometer_allowed {
                            "drag into liquid"
                        } else {
                            "not in this mode"
                        };
                        panel_card(
                            ui,
                            "tool_thermometer",
                            &CardSpec {
                                title: "Thermometer",
                                detail: thermometer_detail,
                                item: PanelItem::Thermometer,
                                icon: PanelIcon::Thermometer,
                                accent: Color32::from_rgb(224, 150, 132),
                                locked: false,
                                draggable: thermometer_allowed,
                            },
                            &mut events,
                        );
                        ui.add_space(5.0);
                        let stir_detail = if !stir_allowed {
                            "not in this mode".to_owned()
                        } else if stirring {
                            "on · tap or drop".to_owned()
                        } else {
                            "off · tap or drop".to_owned()
                        };
                        panel_card(
                            ui,
                            "tool_stir_bar",
                            &CardSpec {
                                title: "Stir bar",
                                detail: &stir_detail,
                                item: PanelItem::StirBar,
                                icon: PanelIcon::StirBar,
                                accent: ACCENT_CYAN,
                                locked: false,
                                draggable: stir_allowed,
                            },
                            &mut events,
                        );
                        ui.add_space(5.0);

                        cabinet_section_header(ui, "DISPOSAL", "drop here");
                        let rect = panel_card(
                            ui,
                            "tool_waste",
                            &CardSpec {
                                title: "Waste beaker",
                                detail: "drop pipette, solid or vessel",
                                item: PanelItem::Waste,
                                icon: PanelIcon::Waste,
                                accent: Color32::from_rgb(190, 120, 110),
                                locked: false,
                                draggable: false,
                            },
                            &mut events,
                        );
                        waste_rect = Some(rect);
                        ui.add_space(10.0);
                    });
            });
        if collapse {
            self.tools_open = false;
        }
        self.waste_drop_rect = waste_rect;
        self.apply_panel_events(events, now_s);
    }

    fn show_chemicals_cabinet(&mut self, ui: &mut Ui, now_s: f64) {
        if !self.chemicals_open {
            if show_collapsed_cabinet(ui, "CHEMICALS", ACCENT_CYAN, true) {
                self.chemicals_open = true;
            }
            return;
        }
        let Some(data) = self.data.clone() else {
            return;
        };
        let inventory = self.shared_inventory();
        let ready = self.pipeline_ready();
        let solids_allowed = self.tool_allowed("solids");
        let gas_allowed = self.tool_allowed("gas_valve") && ready;
        // (title, detail, accent, draggable, engine_locked, lowercase search text)
        let bottle_cards: Vec<(String, String, Color32, bool, bool, String)> = data
            .bottles
            .iter()
            .enumerate()
            .map(|(index, bottle)| {
                let allowed = self.bottle_allowed(index);
                let locked = self
                    .active_timeline()
                    .and_then(|timeline| timeline.bottle_status(&bottle.id))
                    .is_some_and(|status| status.locked_reason.is_some());
                let remaining = inventory.as_ref().map_or(bottle.fill_ml, |inventory| {
                    inventory.bottle_remaining_ml(&bottle.id)
                });
                let detail = if !allowed {
                    "not used in this mode".to_owned()
                } else if locked {
                    "engine-locked · inspect".to_owned()
                } else if remaining <= 0.05 {
                    "empty · rewind or reset".to_owned()
                } else {
                    format!("{} · {:.1} mL left", bottle.formula, remaining)
                };
                let draggable = allowed && !locked && remaining > 0.05 && ready;
                (
                    bottle.label.clone(),
                    detail,
                    rgb_colour32(bottle.cap_colour),
                    draggable,
                    locked,
                    format!("{} {} {}", bottle.label, bottle.formula, bottle.id).to_lowercase(),
                )
            })
            .collect();
        let solid_cards: Vec<(String, String, Color32, bool, bool, String)> = data
            .solids
            .iter()
            .map(|solid| {
                let locked = self
                    .active_timeline()
                    .and_then(|timeline| timeline.solid_status(&solid.id))
                    .is_some_and(|status| status.locked_reason.is_some());
                let detail = if !solids_allowed {
                    "not in this mode".to_owned()
                } else if locked {
                    "engine-locked · inspect".to_owned()
                } else {
                    format!("{} · {:.4} g per heap", solid.formula, solid.heap_mass_g())
                };
                let draggable = solids_allowed && !locked && ready;
                (
                    solid.label.clone(),
                    detail,
                    rgb_colour32(solid.colour),
                    draggable,
                    locked,
                    format!("{} {} {}", solid.label, solid.formula, solid.id).to_lowercase(),
                )
            })
            .collect();

        let mut filter_text = self.chemical_filter.clone();
        let mut section = self.chemical_section.min(3);
        let panel_generation = self.panel_generation;
        let mut events = Vec::new();
        let mut collapse = false;
        let mut bottle_rects = Vec::with_capacity(bottle_cards.len());
        let mut solid_rects = Vec::with_capacity(solid_cards.len());
        egui::Frame::new()
            .fill(CABINET_FILL)
            .stroke(Stroke::new(1.0, CABINET_STROKE))
            .corner_radius(CornerRadius::same(9))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_min_height(ui.available_height());
                configure_cabinet_scroll(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("CHEMICALS")
                            .strong()
                            .size(18.0)
                            .color(ACCENT_CYAN),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .small_button("▶")
                            .on_hover_text("Collapse Chemicals cabinet")
                            .clicked()
                        {
                            collapse = true;
                        }
                    });
                });
                ui.label(
                    RichText::new("drag out · scroll ↕")
                        .small()
                        .color(TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let edit_width = (ui.available_width() - 26.0).max(80.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut filter_text)
                            .hint_text("filter chemicals…")
                            .desired_width(edit_width)
                            .font(FontId::proportional(11.0))
                            .text_color(TEXT_PRIMARY)
                            .background_color(Color32::from_rgb(30, 39, 48)),
                    );
                    if ui.small_button("×").on_hover_text("Clear filter").clicked() {
                        filter_text.clear();
                    }
                });
                ui.horizontal(|ui| {
                    for (value, label) in
                        [(0_u8, "All"), (1, "Solutions"), (2, "Solids"), (3, "Gas")]
                    {
                        let selected = section == value;
                        let button =
                            egui::Button::new(RichText::new(label).size(10.0).color(if selected {
                                Color32::from_rgb(12, 22, 28)
                            } else {
                                TEXT_SECONDARY
                            }))
                            .fill(if selected {
                                ACCENT_CYAN
                            } else {
                                Color32::from_rgb(38, 48, 58)
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if selected { ACCENT_CYAN } else { CARD_STROKE },
                            ))
                            .corner_radius(CornerRadius::same(4));
                        if ui.add(button).clicked() {
                            section = value;
                        }
                    }
                });
                ui.add_space(2.0);
                let needle = filter_text.trim().to_lowercase();
                let show_solutions = section == 0 || section == 1;
                let show_solids = section == 0 || section == 2;
                let show_gases = section == 0 || section == 3;
                let bottle_matches: Vec<usize> = bottle_cards
                    .iter()
                    .enumerate()
                    .filter(|(_, card)| {
                        show_solutions && (needle.is_empty() || card.5.contains(&needle))
                    })
                    .map(|(index, _)| index)
                    .collect();
                let solid_matches: Vec<usize> = solid_cards
                    .iter()
                    .enumerate()
                    .filter(|(_, card)| {
                        show_solids && (needle.is_empty() || card.5.contains(&needle))
                    })
                    .map(|(index, _)| index)
                    .collect();
                let gas_matches = show_gases
                    && (needle.is_empty() || "co2 gas co2_gas carbon dioxide".contains(&needle));
                let scroll_height = (ui.available_height() - 2.0).max(100.0);
                ScrollArea::vertical()
                    .id_salt(("virtual_lab_chemicals_scroll", panel_generation))
                    .max_height(scroll_height)
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if !bottle_matches.is_empty() {
                            cabinet_section_header(ui, "SOLUTIONS", "drag to pour");
                            for &index in &bottle_matches {
                                let (title, detail, accent, draggable, locked, _) =
                                    &bottle_cards[index];
                                let rect = panel_card(
                                    ui,
                                    ("chemical_bottle", index),
                                    &CardSpec {
                                        title,
                                        detail,
                                        item: PanelItem::Bottle(index),
                                        icon: PanelIcon::Bottle(*accent),
                                        accent: *accent,
                                        draggable: *draggable,
                                        locked: *locked,
                                    },
                                    &mut events,
                                );
                                bottle_rects.push((index, rect));
                                ui.add_space(5.0);
                            }
                        }

                        if !solid_matches.is_empty() {
                            cabinet_section_header(ui, "SOLIDS", "drag to add a heap");
                            for &index in &solid_matches {
                                let (title, detail, accent, draggable, locked, _) =
                                    &solid_cards[index];
                                let rect = panel_card(
                                    ui,
                                    ("chemical_solid", index),
                                    &CardSpec {
                                        title,
                                        detail,
                                        item: PanelItem::Solid(index),
                                        icon: PanelIcon::Solid(*accent),
                                        accent: *accent,
                                        draggable: *draggable,
                                        locked: *locked,
                                    },
                                    &mut events,
                                );
                                solid_rects.push((index, rect));
                                ui.add_space(5.0);
                            }
                        }

                        if gas_matches {
                            cabinet_section_header(ui, "GASES", "drag & hold on vessel");
                            let gas_detail = if gas_allowed {
                                "hold on a vessel to open valve"
                            } else {
                                "not in this mode"
                            };
                            panel_card(
                                ui,
                                "chemical_co2_gas",
                                &CardSpec {
                                    title: "CO2 gas",
                                    detail: gas_detail,
                                    item: PanelItem::Gas,
                                    icon: PanelIcon::Gas,
                                    accent: Color32::from_rgb(117, 205, 196),
                                    draggable: gas_allowed,
                                    locked: false,
                                },
                                &mut events,
                            );
                            ui.add_space(10.0);
                        }

                        if bottle_matches.is_empty() && solid_matches.is_empty() && !gas_matches {
                            ui.add_space(10.0);
                            ui.colored_label(TEXT_DIM, "No chemicals match this filter.");
                        }
                    });
            });
        self.chemical_filter = filter_text;
        self.chemical_section = section;
        if collapse {
            self.chemicals_open = false;
        }
        self.bottle_card_rects = bottle_rects;
        self.solid_card_rects = solid_rects;
        self.apply_panel_events(events, now_s);
    }

    fn show_center_toolbar(&mut self, ui: &mut Ui, _now_s: f64) {
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            let title = self
                .mystery_def
                .as_ref()
                .map(|def| def.title.as_str())
                .or_else(|| self.challenge_def.as_ref().map(|def| def.title.as_str()))
                .unwrap_or("Virtual Lab");
            ui.label(RichText::new(title).strong().size(19.0));
            let status = if self.pending.is_some() {
                "solver working"
            } else {
                "solver ready"
            };
            ui.small(status);
            let idle = self.pending.is_none() && self.active_timeline().is_some();
            let can_rewind = idle
                && self
                    .active_timeline()
                    .is_some_and(|timeline| timeline.cursor() > 0);
            if ui
                .add_enabled(can_rewind, egui::Button::new("↶ Rewind"))
                .on_hover_text("Step back one engine input. History stores inputs, not frames.")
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
            let can_reset = self.pending.is_none() && self.worker_ready();
            if ui
                .add_enabled(can_reset, egui::Button::new("Reset bench"))
                .on_hover_text(
                    "Sandbox: return to the clean empty bench. Challenge/Mystery: restore the initial vessel, contents and stock.",
                )
                .clicked()
            {
                self.reset_bench();
            }
            if ui
                .button("HPLC bench")
                .on_hover_text("Open the gesture-only HPLC Virtual Bench (synthetic teaching method).")
                .clicked()
            {
                self.hplc_mode = true;
            }
            let mystery_locked = self.mystery_def.is_some() && !self.mystery_solved;
            if ui
                .add_enabled(!mystery_locked, egui::Button::new("Science view"))
                .on_hover_text("Inspect computed species, history and provenance.")
                .on_disabled_hover_text(
                    "Science view would reveal the hidden species. Identify the solution first.",
                )
                .clicked()
            {
                self.science_view = true;
            }
            if ui
                .button(if self.sound_enabled {
                    "Sound: on"
                } else {
                    "Sound: off"
                })
                .on_hover_text(
                    "Optional cosmetic sound cues; off by default and never affects calculations.",
                )
                .clicked()
            {
                self.sound_enabled = !self.sound_enabled;
                if self.sound_enabled {
                    self.cue(SoundCue::Clink);
                }
            }
            // Shelf controls live in the toolbar (next to Sound) so they use
            // no extra vertical space and never open a floating dropdown.
            ui.separator();
            let rows = self.shelf_rows.clamp(1, 3);
            let can_add = rows < 3;
            let can_remove = rows > 1 && self.shelf.len() <= (rows - 1) * SHELF_SLOTS;
            let mut toggle_shelf = false;
            let mut add_row = false;
            let mut remove_row = false;
            if ui
                .button(if self.shelf_open {
                    "Hide shelf"
                } else {
                    "Show shelf"
                })
                .on_hover_text(if self.shelf_open {
                    "Hide shelf: bench focus view gets more room"
                } else {
                    "Show storage shelf"
                })
                .clicked()
            {
                toggle_shelf = true;
            }
            if ui
                .add_enabled(can_remove, egui::Button::new("− Row"))
                .on_hover_text("Remove an empty shelf storage row")
                .clicked()
            {
                remove_row = true;
            }
            if ui
                .add_enabled(can_add, egui::Button::new("+ Row"))
                .on_hover_text("Add a shelf storage row (+5 slots)")
                .clicked()
            {
                add_row = true;
            }
            ui.label(
                RichText::new(format!("Shelf {}/{}", self.shelf.len(), self.shelf_capacity()))
                    .small()
                    .color(TEXT_SECONDARY),
            )
            .on_hover_text("Stored items / shelf capacity");
            if toggle_shelf {
                self.shelf_open = !self.shelf_open;
                self.message = Some(if self.shelf_open {
                    "Shelf reopened. Drop tools, chemicals or prepared vessels here to tidy the bench."
                        .to_owned()
                } else {
                    "Shelf tucked away: bench focus view enlarged. Use Show shelf to restore it."
                        .to_owned()
                });
            }
            if add_row {
                self.shelf_rows = (self.shelf_rows + 1).min(3);
                self.shelf_open = true;
                self.message = Some(format!(
                    "Shelf expanded to {} rows ({} storage slots).",
                    self.shelf_rows,
                    self.shelf_capacity()
                ));
            }
            if remove_row {
                self.shelf_rows = (self.shelf_rows - 1).max(1);
                self.message = Some(format!(
                    "Empty shelf row removed. {} row{} · {} slots.",
                    self.shelf_rows,
                    if self.shelf_rows == 1 { "" } else { "s" },
                    self.shelf_capacity()
                ));
            }
        });
        ui.add_space(3.0);
    }

    fn toast_rect(&self, scene_rect: Rect) -> Option<Rect> {
        let message = self.message.as_ref()?;
        // Keep the toast centered and compact; if the pH thought bubble is
        // present at top-right, reserve its lane so the toast never covers it.
        let reserve = if self.thought_bubble_rect(scene_rect).is_some() {
            196.0
        } else {
            0.0
        };
        let max_center_width = (scene_rect.width() - 2.0 * (reserve + 10.0)).max(220.0);
        let ideal = (message.chars().count() as f32 * 6.9 + 84.0).max(240.0);
        let width = ideal
            .min(max_center_width)
            .min((scene_rect.width() - 16.0).max(160.0));
        let chars_per_line = ((width - 56.0) / 6.2).max(16.0);
        let lines = (message.chars().count() as f32 / chars_per_line)
            .ceil()
            .max(1.0);
        let height = (lines * 15.0 + 18.0).clamp(38.0, 80.0);
        Some(Rect::from_min_size(
            pos2(scene_rect.center().x - width * 0.5, scene_rect.top() + 8.0),
            vec2(width, height),
        ))
    }

    fn mission_overlay_rect(&self, scene_rect: Rect) -> Option<Rect> {
        if self.challenge_def.is_none() && self.mystery_def.is_none() {
            return None;
        }
        let width = (scene_rect.width() * 0.40)
            .clamp(220.0, 340.0)
            .min((scene_rect.width() - 20.0).max(120.0));
        let height = (scene_rect.height() * 0.38)
            .clamp(130.0, 240.0)
            .min((scene_rect.height() - 20.0).max(100.0));
        Some(Rect::from_min_size(
            scene_rect.min + vec2(10.0, 10.0),
            vec2(width, height),
        ))
    }

    fn close_zoom(&mut self) {
        self.zoom_open = false;
        // Force fresh scroll areas and visible cabinets when returning so the
        // panel layout can never inherit a stale zoom-mode layout pass.
        self.panel_generation = self.panel_generation.wrapping_add(1);
        self.tools_open = true;
        self.chemicals_open = true;
        self.panel_drag = None;
        self.drag_tool = None;
        self.drag_probe = None;
        self.drag_vessel = None;
        self.drag_burette = None;
        self.press_target = None;
        self.press_pointer = None;
        self.message = None;
    }

    fn open_zoom(&mut self) {
        self.zoom_open = true;
        self.message = None;
    }

    fn thought_bubble_rect(&self, scene_rect: Rect) -> Option<Rect> {
        if self.zoom_open || !self.probe_attached || self.active_slot().is_none() {
            return None;
        }
        let width = 180.0_f32.min((scene_rect.width() - 24.0).max(120.0));
        Some(Rect::from_min_size(
            pos2(scene_rect.right() - width - 14.0, scene_rect.top() + 14.0),
            vec2(width, 56.0),
        ))
    }

    fn paint_thought_bubble(&mut self, ui: &mut Ui, scene_rect: Rect, bubble: Rect) {
        let response = ui.interact(
            bubble,
            ui.make_persistent_id("ph_probe_thought_bubble"),
            Sense::click(),
        );
        if response.clicked() {
            self.open_zoom();
            ui.ctx().request_repaint();
            return;
        }
        let painter = ui.painter_at(scene_rect);
        // Thought-tail dots toward the vessel/probe below-left.
        for (dx, dy, radius) in [
            (2.0_f32, 4.0_f32, 5.0_f32),
            (-8.0, 13.0, 3.8),
            (-15.0, 21.0, 2.7),
        ] {
            let center = pos2(bubble.left() + dx, bubble.bottom() + dy);
            painter.circle_filled(
                center,
                radius,
                Color32::from_rgba_unmultiplied(24, 35, 46, 235),
            );
            painter.circle_stroke(
                center,
                radius,
                Stroke::new(1.2, Color32::from_rgb(132, 188, 205)),
            );
        }
        painter.rect_filled(
            bubble,
            CornerRadius::same(18),
            Color32::from_rgba_unmultiplied(23, 34, 45, 242),
        );
        painter.rect_stroke(
            bubble,
            CornerRadius::same(18),
            Stroke::new(1.5, Color32::from_rgb(132, 188, 205)),
            StrokeKind::Inside,
        );
        painter.rect_stroke(
            bubble.shrink(3.0),
            CornerRadius::same(15),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(132, 188, 205, 70)),
            StrokeKind::Inside,
        );

        let active_label = self
            .active_slot()
            .map_or("No glassware", |slot| slot.label.as_str());
        painter.text(
            pos2(bubble.left() + 14.0, bubble.top() + 13.0),
            Align2::LEFT_CENTER,
            format!("pH probe · {active_label}"),
            FontId::proportional(8.8),
            Color32::from_rgb(160, 205, 220),
        );
        painter.text(
            pos2(bubble.right() - 12.0, bubble.top() + 13.0),
            Align2::RIGHT_CENTER,
            "zoom ▸",
            FontId::proportional(8.0),
            Color32::from_rgb(140, 182, 200),
        );

        let no_solvent = self
            .active_timeline()
            .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0);
        let mut badge: Option<AccuracyBadge> = None;
        let (value_text, value_colour, mono) = if self.active_slot().is_none() {
            (
                "No glassware".to_owned(),
                Color32::from_rgb(226, 182, 112),
                false,
            )
        } else if no_solvent {
            (
                "No solvent water".to_owned(),
                Color32::from_rgb(238, 170, 120),
                false,
            )
        } else if !self.probe_attached {
            (
                "Probe out · pH —".to_owned(),
                Color32::from_rgb(173, 202, 213),
                false,
            )
        } else {
            match self.latest_result() {
                Some(Ok(science)) => {
                    if let Some(ph) = science.ph {
                        badge = Some(AccuracyBadge::from_engine(&science.accuracy));
                        (
                            format!("{ph:.3} pH"),
                            Color32::from_rgb(195, 247, 228),
                            true,
                        )
                    } else {
                        (
                            "pH unavailable".to_owned(),
                            Color32::from_rgb(238, 170, 120),
                            false,
                        )
                    }
                }
                Some(Err(_)) => (
                    "Engine error".to_owned(),
                    Color32::from_rgb(240, 130, 115),
                    false,
                ),
                None => (
                    "Solving…".to_owned(),
                    Color32::from_rgb(173, 202, 213),
                    false,
                ),
            }
        };
        painter.text(
            pos2(bubble.left() + 14.0, bubble.top() + 35.0),
            Align2::LEFT_CENTER,
            value_text,
            if mono {
                FontId::monospace(14.0)
            } else {
                FontId::proportional(12.0)
            },
            value_colour,
        );
        if let Some(badge) = badge {
            let colour = badge.colour();
            let chip = Rect::from_min_size(
                pos2(bubble.right() - 76.0, bubble.top() + 27.0),
                vec2(64.0, 16.0),
            );
            painter.rect_filled(
                chip,
                CornerRadius::same(5),
                Color32::from_rgb(colour[0], colour[1], colour[2]),
            );
            painter.text(
                chip.center(),
                Align2::CENTER_CENTER,
                badge.label(),
                FontId::proportional(8.0),
                Color32::from_rgb(14, 20, 27),
            );
        } else {
            painter.text(
                pos2(bubble.right() - 12.0, bubble.top() + 36.0),
                Align2::RIGHT_CENTER,
                "click to open",
                FontId::proportional(8.0),
                Color32::from_rgb(140, 170, 186),
            );
        }
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let _ = response.on_hover_text(
            "pH probe thought bubble — click to zoom the active glassware and probe with the readout box above them.",
        );
    }

    fn zoom_layout(&self, area: Rect) -> SceneLayout {
        let aspect = (area.width() / area.height().max(1.0)).clamp(0.6, 3.0);
        let (mut left, mut right, mut top, mut bottom) =
            if let Some(vessel) = self.vessel_geometry(self.active_vessel) {
                let probe_top = if self.probe_attached {
                    attached_probe_pose(vessel, self.current_fill_fraction())
                        .handle
                        .y
                        - 16.0
                } else if let Some(drag) = self
                    .drag_probe
                    .as_ref()
                    .filter(|drag| drag.kind == ProbeKind::Ph)
                {
                    drag.handle.y - 16.0
                } else {
                    vessel.top_y - 14.0
                };
                (
                    vessel.cx - vessel.half_width - 48.0,
                    vessel.cx + vessel.half_width + 112.0,
                    probe_top.min(vessel.top_y - 18.0),
                    vessel.bottom_y + 30.0,
                )
            } else {
                (210.0, 800.0, 390.0, 680.0)
            };
        if self.burette_deployed {
            // Keep the deployed burette reachable in zoom mode too.
            left = left.min(82.0 + self.burette_offset.x);
            right = right.max(190.0 + self.burette_offset.x);
            top = top.min(164.0 + self.burette_offset.y);
            bottom = bottom.max(704.0 + self.burette_offset.y);
        }
        let bounds_w = (right - left).max(190.0);
        let bounds_h = (bottom - top).max(230.0);
        let mut h = (bounds_h * 1.08).max(250.0);
        let mut w = (h * aspect).max(bounds_w * 1.06);
        h = (w / aspect).max(h);
        if w > 1000.0 {
            w = 1000.0;
            h = (w / aspect).min(720.0);
            w = (h * aspect).min(1000.0);
        }
        if h > 720.0 {
            h = 720.0;
            w = (h * aspect).min(1000.0);
            h = (w / aspect).min(720.0);
        }
        if w > 1000.0 {
            w = 1000.0;
            h = (w / aspect).clamp(220.0, 720.0);
        }
        let cx = ((left + right) * 0.5).clamp(w * 0.5, 1000.0 - w * 0.5);
        let cy = ((top + bottom) * 0.5).clamp(h * 0.5, 720.0 - h * 0.5);
        SceneLayout::with_view(area, cx - w * 0.5, cy - h * 0.5, w, h)
    }

    fn show_toast_overlay(&mut self, ui: &mut Ui, toast_rect: Option<Rect>) {
        if let Some(toast) = toast_rect
            && let Some(message) = self.message.clone()
        {
            let mut overlay = ui.new_child(
                UiBuilder::new()
                    .max_rect(toast)
                    .layout(Layout::top_down(Align::Min)),
            );
            egui::Frame::new()
                .fill(Color32::from_rgb(31, 37, 45))
                .stroke(Stroke::new(1.0, Color32::from_rgb(170, 112, 72)))
                .corner_radius(CornerRadius::same(16))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(&mut overlay, |ui| {
                    ui.set_width((toast.width() - 24.0).max(100.0));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(message)
                                    .size(11.5)
                                    .color(Color32::from_rgb(255, 214, 173)),
                            )
                            .wrap(),
                        );
                        if ui
                            .small_button("×")
                            .on_hover_text("Dismiss notification")
                            .clicked()
                        {
                            self.message = None;
                        }
                    });
                });
        }
    }

    fn show_zoom_readout_box(&mut self, ui: &mut Ui, readout_rect: Rect, now_s: f64) {
        let mut overlay = ui.new_child(
            UiBuilder::new()
                .max_rect(readout_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 24, 31))
            .stroke(Stroke::new(1.0, Color32::from_rgb(110, 170, 190)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(8.0)
            .show(&mut overlay, |ui| {
                // The zoom readout box is dark; use dark widget/text visuals
                // for its contents so helper text and buttons stay readable.
                *ui.visuals_mut() = egui::Visuals::dark();
                ui.set_width((readout_rect.width() - 16.0).max(140.0));
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("pH probe zoom")
                            .strong()
                            .size(17.0)
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button("← Bench")
                            .on_hover_text(
                                "Back to bench: close the zoom and show Tools and Chemicals again",
                            )
                            .clicked()
                        {
                            self.close_zoom();
                            ui.ctx().request_repaint();
                        }
                    });
                });
                if let Some(slot) = self.active_slot() {
                    ui.small(format!("Zoomed glassware: {}", slot.label));
                }
                ui.separator();
                let scroll_h = (readout_rect.height() - 50.0).max(50.0);
                ScrollArea::vertical()
                    .id_salt("virtual_lab_zoom_readouts")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        self.show_readouts_contents(ui, now_s);
                    });
            });
    }

    fn show_scene(&mut self, ui: &mut Ui, size: Vec2, now_s: f64) {
        let size = vec2(size.x.max(280.0), size.y.max(240.0));
        let (rect, _response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.last_scene_rect = rect;

        // Zoom view: the active glassware and probe are enlarged in a gallery
        // below a readout box placed above them.
        if self.zoom_open {
            ui.painter_at(rect).rect_filled(
                rect,
                CornerRadius::same(8),
                Color32::from_rgb(16, 23, 30),
            );
            // Readout panel on the left, enlarged glassware/probe on the right.
            let readout_width = (rect.width() * 0.30)
                .clamp(250.0, 380.0)
                .min((rect.width() - 240.0).max(180.0));
            let readout_rect = Rect::from_min_max(
                pos2(rect.left() + 8.0, rect.top() + 8.0),
                pos2(rect.left() + 8.0 + readout_width, rect.bottom() - 8.0),
            );
            let gallery = Rect::from_min_max(
                pos2(readout_rect.right() + 8.0, rect.top() + 8.0),
                pos2(rect.right() - 8.0, rect.bottom() - 8.0),
            );
            let layout = self.zoom_layout(gallery);
            let toast_rect = self.toast_rect(rect);
            let mut blocked = vec![readout_rect];
            if let Some(toast) = toast_rect {
                blocked.push(toast);
            }
            self.update_pointer(ui, &layout, now_s, &blocked);
            self.tick_simulation(now_s);
            if let Some((visual, spec)) = self.build_visual(now_s) {
                paint_scene(ui, gallery, &layout, &visual, Some(spec));
                self.paint_scene_overlays(ui, &layout, &visual, spec);
            }
            self.show_zoom_readout_box(ui, readout_rect, now_s);
            self.show_toast_overlay(ui, toast_rect);
            return;
        }

        // Normal bench. With the shelf tucked away, crop the empty wall and
        // enlarge the apparatus view. Reopening restores the full canvas.
        let layout = if self.shelf_open {
            SceneLayout::new(rect)
        } else {
            SceneLayout::with_view(rect, 60.0, 150.0, 880.0, 570.0)
        };
        let mission_rect = self.mission_overlay_rect(rect);
        let bubble_rect = self.thought_bubble_rect(rect);
        let toast_rect = self.toast_rect(rect);
        let mut blocked = Vec::new();
        if let Some(mission) = mission_rect {
            blocked.push(mission);
        }
        if let Some(bubble) = bubble_rect {
            blocked.push(bubble);
        }
        if let Some(toast) = toast_rect {
            blocked.push(toast);
        }
        self.update_pointer(ui, &layout, now_s, &blocked);
        self.tick_simulation(now_s);
        if let Some((visual, spec)) = self.build_visual(now_s) {
            paint_scene(ui, rect, &layout, &visual, Some(spec));
            self.paint_scene_overlays(ui, &layout, &visual, spec);
        }
        if let Some(mission) = mission_rect {
            let mut overlay = ui.new_child(
                UiBuilder::new()
                    .max_rect(mission)
                    .layout(Layout::top_down(Align::Min)),
            );
            ScrollArea::vertical()
                .id_salt("virtual_lab_mission_scroll")
                .max_height(mission.height())
                .auto_shrink([false, false])
                .show(&mut overlay, |ui| {
                    ui.set_width((mission.width() - 8.0).max(120.0));
                    if self.challenge_def.is_some() {
                        self.show_challenge_card(ui);
                    } else {
                        self.show_mystery_card(ui);
                    }
                });
        }
        if let Some(bubble) = bubble_rect {
            self.paint_thought_bubble(ui, rect, bubble);
        }
        self.show_toast_overlay(ui, toast_rect);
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
        if !self.zoom_open {
            self.paint_shelf_overlay(&painter, layout);
        }
        self.paint_burette_overlay(&painter, layout, visual);

        // Only a dragged bottle/wash bottle exists in the scene; label it.
        for pose in &visual.bottles {
            let screen = layout.to_screen(pose.center);
            let text = if pose.unavailable {
                format!("{} · not used", pose.label)
            } else if pose.locked {
                format!("{} · LOCKED", pose.label)
            } else {
                pose.label.clone()
            };
            paint_text_centered(
                &painter,
                pos2(screen.x, screen.y + 54.0 * scale),
                &text,
                FontId::proportional((9.2 * scale).max(7.2)),
                if pose.locked {
                    Color32::from_rgb(246, 188, 100)
                } else {
                    Color32::from_rgb(213, 226, 238)
                },
            );
        }

        // Non-active vessel labels above each rim (always shown when present).
        for extra in &visual.extra_vessels {
            let label_pos =
                layout.to_screen(DPoint::new(extra.vessel.cx, extra.vessel.top_y - 18.0));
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
                Color32::from_rgba_unmultiplied(186, 204, 219, 180),
            );
        }

        let vessel = visual.vessel;
        if visual.vessel_visible {
            // Vessel scale ticks.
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
                    Color32::from_rgba_unmultiplied(209, 225, 236, 170),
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
                Color32::from_rgba_unmultiplied(209, 225, 236, 170),
            );

            let active_no_solvent = self
                .active_timeline()
                .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0);
            let vessel_hint = if self.carried_heap.is_some() {
                "tap to add weighed heap"
            } else if active_no_solvent {
                "add water to solve"
            } else if self.fixed_vessel_mode() {
                "challenge vessel"
            } else {
                "tap to select · drag to arrange"
            };
            let active_label = self
                .active_slot()
                .map_or(spec.label.as_str(), |slot| slot.label.as_str());
            paint_text_centered(
                &painter,
                layout.to_screen(DPoint::new(vessel.cx, vessel.top_y - 18.0)),
                &format!("{active_label} · {vessel_hint}"),
                FontId::proportional((10.0 * scale).max(7.4)),
                Color32::from_rgba_unmultiplied(206, 222, 236, 210),
            );
        } else {
            paint_text_centered(
                &painter,
                layout.to_screen(DPoint::new(500.0, 520.0)),
                "Clean bench · add a beaker or flask from Tools",
                FontId::proportional((12.0 * scale).max(9.0)),
                Color32::from_rgba_unmultiplied(206, 222, 236, 225),
            );
            paint_text_centered(
                &painter,
                layout.to_screen(DPoint::new(500.0, 545.0)),
                "Click a glassware card to place it, or drag it onto the bench",
                FontId::proportional((9.5 * scale).max(7.2)),
                Color32::from_rgba_unmultiplied(156, 178, 196, 220),
            );
        }

        // Clean-bench fixture labels.
        if visual.burette_visible {
            let ox = self.burette_offset.x;
            let oy = self.burette_offset.y;
            paint_text_centered(
                &painter,
                layout.to_screen(DPoint::new(BURETTE_X + ox, 160.0 + oy)),
                "Burette · drag stopcock · drag stand to move",
                FontId::proportional((8.4 * scale).max(7.0)),
                Color32::from_rgb(196, 214, 229),
            );
            let burette_text = format!("{:.2} mL", self.burette_remaining_ml.max(0.0));
            paint_scene_value_badge(
                &painter,
                layout.to_screen(DPoint::new(BURETTE_X + 26.0 + ox, 188.0 + oy)),
                &burette_text,
                AccuracyBadge::Scripted,
                scale,
            );
        }
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(FLAME_KNOB.x, FLAME_KNOB.y + 27.0)),
            "Hold flame",
            FontId::proportional((8.2 * scale).max(6.8)),
            Color32::from_rgb(226, 202, 180),
        );
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(STIR_BUTTON.x, STIR_BUTTON.y + 27.0)),
            "Stir",
            FontId::proportional((8.2 * scale).max(6.8)),
            Color32::from_rgb(226, 202, 180),
        );
        let holder_pos = layout.to_screen(DPoint::new(172.0, 615.0));
        painter.text(
            holder_pos,
            Align2::LEFT_CENTER,
            "GLASSWARE HOLDER",
            FontId::proportional((7.2 * scale).max(6.2)),
            Color32::from_rgba_unmultiplied(166, 186, 204, 205),
        );
        let heater_on_plate = self.active_vessel_on_heater();
        paint_text_centered(
            &painter,
            layout.to_screen(DPoint::new(500.0, 688.0)),
            if heater_on_plate {
                "HEATER · active vessel on plate"
            } else {
                "HEATER · place active vessel on plate"
            },
            FontId::proportional((7.0 * scale).max(6.0)),
            if heater_on_plate {
                ACCENT_CYAN
            } else {
                Color32::from_rgba_unmultiplied(166, 186, 204, 205)
            },
        );

        // Thermometer state text near the active vessel.
        if self.thermometer_attached && visual.vessel_visible {
            let heat = self
                .latest_science()
                .and_then(|science| science.heat.as_ref());
            let anchor = DPoint::new(
                (vessel.cx + vessel.half_width + 34.0).min(900.0),
                (vessel.top_y + 24.0).max(300.0),
            );
            if let Some(temperature) = heat.and_then(|heat| heat.estimated_final_temperature_k) {
                let badge = heat.map_or(AccuracyBadge::Unknown, |heat| {
                    AccuracyBadge::from_engine(&heat.accuracy)
                });
                paint_scene_value_badge(
                    &painter,
                    layout.to_screen(anchor),
                    &format!("{temperature:.2} K"),
                    badge,
                    scale,
                );
            } else {
                paint_text_centered(
                    &painter,
                    layout.to_screen(anchor),
                    "Heat unavailable",
                    FontId::proportional((8.8 * scale).max(7.0)),
                    Color32::from_rgb(238, 170, 120),
                );
            }
        }

        // Compact bottom HUD pills replace the old stacked status bar.
        let hud_y = layout.rect.bottom() - 7.0;
        let mut hud_x = layout.rect.left() + 10.0;
        if let Some(slot) = self.active_slot() {
            hud_x += paint_hud_pill(
                &painter,
                pos2(hud_x, hud_y),
                &format!("Active: {}", slot.label),
                ACCENT_CYAN,
            ) + 6.0;
        } else if !self.fixed_vessel_mode() {
            hud_x += paint_hud_pill(
                &painter,
                pos2(hud_x, hud_y),
                "Clean bench · add glassware from Tools",
                ACCENT_GOLD,
            ) + 6.0;
        }
        let no_solvent = self
            .active_timeline()
            .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0);
        if no_solvent {
            let _ = paint_hud_pill(
                &painter,
                pos2(hud_x, hud_y),
                "No solvent water · add water to solve",
                Color32::from_rgb(238, 170, 120),
            );
        } else if hud_x + 230.0 < layout.rect.right() {
            let _ = paint_hud_pill(
                &painter,
                pos2(hud_x, hud_y),
                "Equilibrium state · Reaction timing: Unknown",
                Color32::from_rgb(176, 198, 214),
            );
        }
    }

    fn paint_burette_overlay(
        &self,
        painter: &egui::Painter,
        layout: &SceneLayout,
        visual: &SceneVisual,
    ) {
        if !visual.burette_visible {
            return;
        }
        let scale = layout.scale;
        let ox = visual.burette_offset.x;
        let oy = visual.burette_offset.y;
        let point = |x: f32, y: f32| layout.to_screen(DPoint::new(x + ox, y + oy));
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32, colour: Color32| {
            painter.rect_filled(
                Rect::from_min_max(point(x0, y0), point(x1, y1)),
                CornerRadius::ZERO,
                colour,
            );
        };
        let line = |x0: f32, y0: f32, x1: f32, y1: f32, width: f32, colour: Color32| {
            painter.line_segment(
                [point(x0, y0), point(x1, y1)],
                Stroke::new((width * scale).max(1.0), colour),
            );
        };

        // Stand, clamp and tube. Painted after the shelf so a moved burette is
        // never hidden behind shelf furniture.
        rect(88.0, 688.0, 182.0, 700.0, Color32::from_rgb(54, 63, 74));
        rect(114.0, 190.0, 122.0, 694.0, Color32::from_rgb(104, 119, 134));
        rect(120.0, 286.0, 160.0, 294.0, Color32::from_rgb(84, 96, 110));
        rect(
            122.0,
            174.0,
            142.0,
            312.0,
            Color32::from_rgba_unmultiplied(180, 210, 224, 62),
        );
        let fill = visual.burette_fill.clamp(0.0, 1.0);
        if fill > 0.001 {
            let colour = visual
                .burette_colour
                .map_or([126, 176, 198], |c| [c.r, c.g, c.b]);
            let top = 308.0 - 126.0 * fill;
            rect(
                125.0,
                top,
                139.0,
                308.0,
                Color32::from_rgba_unmultiplied(colour[0], colour[1], colour[2], 175),
            );
        }
        rect(
            121.0,
            170.0,
            143.0,
            176.0,
            Color32::from_rgba_unmultiplied(219, 238, 247, 220),
        );
        line(
            122.0,
            178.0,
            122.0,
            310.0,
            2.2,
            Color32::from_rgba_unmultiplied(213, 235, 244, 195),
        );
        line(
            142.0,
            178.0,
            142.0,
            310.0,
            2.2,
            Color32::from_rgba_unmultiplied(213, 235, 244, 195),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                point(122.0, 310.0),
                point(142.0, 310.0),
                point(BURETTE_TIP.x, BURETTE_TIP.y),
            ],
            Color32::from_rgba_unmultiplied(187, 214, 226, 110),
            Stroke::NONE,
        ));
        rect(
            120.0,
            308.0,
            154.0,
            326.0,
            Color32::from_rgba_unmultiplied(74, 90, 105, 250),
        );
        let radians = visual.burette_angle_deg.to_radians();
        let length = 32.0;
        let end = DPoint::new(
            STOPCOCK_PIVOT.x + length * radians.sin(),
            STOPCOCK_PIVOT.y - length * radians.cos(),
        );
        painter.line_segment(
            [
                point(STOPCOCK_PIVOT.x, STOPCOCK_PIVOT.y),
                point(end.x, end.y),
            ],
            Stroke::new((9.0 * scale).max(2.0), Color32::from_rgb(236, 205, 132)),
        );
        painter.circle_filled(
            point(end.x, end.y),
            (7.0 * scale).max(2.5),
            Color32::from_rgb(255, 228, 160),
        );
        for drop in &visual.drops {
            painter.circle_filled(
                layout.to_screen(DPoint::new(drop.x, drop.y)),
                (4.2 * scale).max(1.5),
                Color32::from_rgba_unmultiplied(drop.colour.r, drop.colour.g, drop.colour.b, 235),
            );
        }
    }

    fn paint_shelf_overlay(&self, painter: &egui::Painter, layout: &SceneLayout) {
        if !self.shelf_open {
            return;
        }
        let scale = layout.scale;
        let design_rect = |x0: f32, y0: f32, x1: f32, y1: f32| {
            Rect::from_min_max(
                layout.to_screen(DPoint::new(x0, y0)),
                layout.to_screen(DPoint::new(x1, y1)),
            )
        };
        let rows = self.shelf_rows.clamp(1, 3);
        let (outer_top, outer_bottom, header_y, boards): (f32, f32, f32, &[f32]) = match rows {
            1 => (50.0, 228.0, 84.0, &[200.0]),
            2 => (12.0, 248.0, 28.0, &[118.0, 216.0]),
            _ => (2.0, 240.0, 16.0, &[76.0, 142.0, 210.0]),
        };
        // Recessed cabinet niche with perspective depth.
        painter.rect_filled(
            design_rect(118.0, outer_top - 4.0, 882.0, outer_bottom + 4.0),
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(11, 17, 24, 150),
        );
        painter.rect_filled(
            design_rect(126.0, outer_top, 874.0, outer_bottom),
            CornerRadius::same(4),
            Color32::from_rgb(22, 31, 41),
        );
        painter.rect_filled(
            design_rect(154.0, outer_top + 8.0, 846.0, outer_bottom - 12.0),
            CornerRadius::ZERO,
            Color32::from_rgb(14, 21, 29),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                layout.to_screen(DPoint::new(154.0, outer_top + 8.0)),
                layout.to_screen(DPoint::new(126.0, outer_top)),
                layout.to_screen(DPoint::new(126.0, outer_bottom)),
                layout.to_screen(DPoint::new(154.0, outer_bottom - 12.0)),
            ],
            Color32::from_rgb(29, 41, 54),
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![
                layout.to_screen(DPoint::new(846.0, outer_top + 8.0)),
                layout.to_screen(DPoint::new(874.0, outer_top)),
                layout.to_screen(DPoint::new(874.0, outer_bottom)),
                layout.to_screen(DPoint::new(846.0, outer_bottom - 12.0)),
            ],
            Color32::from_rgb(27, 38, 51),
            Stroke::NONE,
        ));
        painter.add(egui::Shape::convex_polygon(
            vec![
                layout.to_screen(DPoint::new(126.0, outer_top)),
                layout.to_screen(DPoint::new(874.0, outer_top)),
                layout.to_screen(DPoint::new(846.0, outer_top + 8.0)),
                layout.to_screen(DPoint::new(154.0, outer_top + 8.0)),
            ],
            Color32::from_rgb(17, 25, 34),
            Stroke::NONE,
        ));
        // Subtle bay dividers on the back panel.
        for bay in 0..=SHELF_SLOTS {
            let x = 156.0 + bay as f32 * 136.0;
            painter.line_segment(
                [
                    layout.to_screen(DPoint::new(x, outer_top + 10.0)),
                    layout.to_screen(DPoint::new(x, outer_bottom - 14.0)),
                ],
                Stroke::new((1.6 * scale).max(1.0), Color32::from_rgb(31, 44, 57)),
            );
        }
        // Shelf boards: each row has its own receding top surface and front lip.
        for &board_y in boards {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    layout.to_screen(DPoint::new(154.0, board_y)),
                    layout.to_screen(DPoint::new(846.0, board_y)),
                    layout.to_screen(DPoint::new(874.0, board_y + 9.0)),
                    layout.to_screen(DPoint::new(126.0, board_y + 9.0)),
                ],
                Color32::from_rgb(63, 80, 96),
                Stroke::NONE,
            ));
            painter.rect_filled(
                design_rect(124.0, board_y + 9.0, 876.0, board_y + 16.0),
                CornerRadius::ZERO,
                Color32::from_rgb(42, 54, 67),
            );
            painter.line_segment(
                [
                    layout.to_screen(DPoint::new(124.0, board_y + 9.0)),
                    layout.to_screen(DPoint::new(876.0, board_y + 9.0)),
                ],
                Stroke::new((1.6 * scale).max(1.0), Color32::from_rgb(148, 173, 192)),
            );
        }
        painter.rect_filled(
            design_rect(126.0, outer_bottom + 2.0, 874.0, outer_bottom + 12.0),
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(11, 17, 23, 90),
        );

        let heading_size = if rows >= 3 { 8.6 } else { 9.5 };
        painter.text(
            layout.to_screen(DPoint::new(166.0, header_y)),
            Align2::LEFT_CENTER,
            "STORAGE SHELF",
            FontId::proportional((heading_size * scale).max(7.0)),
            Color32::from_rgb(202, 222, 236),
        );
        let hint_size = if rows >= 3 { 7.4 } else { 8.0 };
        painter.text(
            layout.to_screen(DPoint::new(834.0, header_y)),
            Align2::RIGHT_CENTER,
            format!(
                "{}/{} · drop tools, chemicals or prepared vessels here",
                self.shelf.len(),
                self.shelf_capacity()
            ),
            FontId::proportional((hint_size * scale).max(6.2)),
            Color32::from_rgba_unmultiplied(156, 178, 196, 225),
        );

        for slot in 0..self.shelf_capacity() {
            let chip = self.shelf_chip_rect_design(slot);
            let rect = design_rect(chip.0, chip.1, chip.2, chip.3);
            painter.rect_filled(
                rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(18, 26, 35, 185),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(50, 69, 86, 185)),
                StrokeKind::Inside,
            );
            let Some(entry) = self.shelf.get(slot) else {
                continue;
            };
            let Some((title, detail, accent, icon)) = self.shelf_chip_info(entry) else {
                continue;
            };
            painter.rect_filled(
                rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(39, 51, 63, 242),
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.0, accent.gamma_multiply(0.85)),
                StrokeKind::Inside,
            );
            let icon_side = (25.0 * scale).max(15.0).min(rect.height() - 4.0);
            let icon_rect = Rect::from_min_size(
                rect.min + vec2(4.0 * scale, (rect.height() - icon_side) * 0.5),
                vec2(icon_side, icon_side),
            );
            paint_panel_icon(painter, icon_rect, icon, accent, true);
            let text_x = icon_rect.right() + 4.0 * scale;
            let text_w = (rect.right() - text_x - 3.0 * scale).max(18.0);
            let title_font = (8.6 * scale).max(6.6).min(rect.height() * 0.36);
            let detail_font = (7.3 * scale).max(5.8).min(rect.height() * 0.30);
            painter.text(
                pos2(text_x, rect.top() + rect.height() * 0.34),
                Align2::LEFT_CENTER,
                fit_card_text(&title, text_w, title_font),
                FontId::proportional(title_font),
                TEXT_PRIMARY,
            );
            painter.text(
                pos2(text_x, rect.top() + rect.height() * 0.72),
                Align2::LEFT_CENTER,
                fit_card_text(&detail, text_w, detail_font),
                FontId::proportional(detail_font),
                TEXT_SECONDARY,
            );
        }

        let dragging = self.panel_drag.is_some()
            || self.drag_tool.is_some()
            || self.drag_vessel.is_some()
            || self.drag_probe.is_some()
            || self.drag_burette.is_some();
        let over_shelf = dragging
            && self
                .last_pointer_screen
                .is_some_and(|pos| self.point_on_shelf(layout.to_design(pos)));
        if over_shelf {
            let zone = self.shelf_drop_zone();
            let drop_rect = design_rect(zone.0, zone.1, zone.2, zone.3);
            painter.rect_filled(
                drop_rect,
                CornerRadius::same(6),
                Color32::from_rgba_unmultiplied(113, 209, 205, 28),
            );
            painter.rect_stroke(
                drop_rect,
                CornerRadius::same(6),
                Stroke::new(2.0, ACCENT_CYAN),
                StrokeKind::Inside,
            );
            painter.text(
                pos2(drop_rect.center().x, drop_rect.top() + 6.0 * scale),
                Align2::CENTER_TOP,
                "Drop to store on the shelf",
                FontId::proportional((10.0 * scale).max(7.5)),
                ACCENT_CYAN,
            );
        }
    }

    fn paint_drag_ghost(&self, ui: &Ui) {
        let Some(pos) = self
            .last_pointer_screen
            .or_else(|| ui.input(|input| input.pointer.interact_pos()))
        else {
            return;
        };
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("virtual_lab_drag_ghost"),
        ));
        if let Some(drag) = self.panel_drag.as_ref() {
            let (title, detail, accent, icon) = self.panel_ghost_info(drag.item);
            draw_ghost_card(&painter, pos, &title, &detail, accent, icon);
            return;
        }
        if let Some(drag) = self.drag_tool.as_ref() {
            let (title, detail) = match drag.kind {
                ToolKind::Bottle(index) => {
                    let label = self
                        .data
                        .as_ref()
                        .and_then(|data| data.bottles.get(index))
                        .map_or("Reagent", |bottle| bottle.label.as_str());
                    let hint = if drag.docked {
                        "swing pointer in an arc to pour"
                    } else {
                        "move over a vessel to dock"
                    };
                    (label.to_owned(), hint.to_owned())
                }
                ToolKind::Wash => (
                    "Wash bottle".to_owned(),
                    if drag.docked {
                        "swing pointer in an arc to pour water".to_owned()
                    } else {
                        "move over a vessel to dock".to_owned()
                    },
                ),
                ToolKind::Pipette(slot) => {
                    let filled = self.pipette_fills.get(slot).and_then(|fill| *fill);
                    match filled {
                        Some(index) => {
                            let label = self
                                .data
                                .as_ref()
                                .and_then(|data| data.bottles.get(index))
                                .map_or("reagent", |bottle| bottle.label.as_str());
                            (format!("Pipette · {label}"), "drop on a vessel".to_owned())
                        }
                        None => (
                            "Empty pipette".to_owned(),
                            "drop on a reagent card in Chemicals".to_owned(),
                        ),
                    }
                }
            };
            draw_ghost_hint(&painter, pos, &title, &detail, ACCENT_CYAN);
            return;
        }
        if let Some(heap) = self.carried_heap
            && let Some(data) = self.data.as_ref()
            && let Some(solid) = data.solids.get(heap)
            && self.last_scene_rect.contains(pos)
        {
            let offset = pos + vec2(18.0, 16.0);
            painter.circle_filled(offset, 8.0, rgb_colour32(solid.colour));
            painter.circle_stroke(
                offset,
                8.0,
                Stroke::new(1.0, Color32::from_rgb(220, 232, 240)),
            );
            draw_ghost_hint(
                &painter,
                pos,
                &format!("{} · {:.4} g", solid.label, solid.heap_mass_g()),
                "tap a vessel to add it",
                ACCENT_GOLD,
            );
        }
    }

    fn panel_ghost_info(&self, item: PanelItem) -> (String, String, Color32, PanelIcon) {
        match item {
            PanelItem::Bottle(index) => {
                let bottle = self.data.as_ref().and_then(|data| data.bottles.get(index));
                let colour = bottle.map_or(ACCENT_CYAN, |bottle| rgb_colour32(bottle.cap_colour));
                (
                    bottle.map_or("Reagent".to_owned(), |bottle| bottle.label.clone()),
                    "move over a vessel, then swing to pour".to_owned(),
                    colour,
                    PanelIcon::Bottle(colour),
                )
            }
            PanelItem::Solid(index) => {
                let solid = self.data.as_ref().and_then(|data| data.solids.get(index));
                let colour = solid.map_or(ACCENT_GOLD, |solid| rgb_colour32(solid.colour));
                (
                    solid.map_or("Solid".to_owned(), |solid| solid.label.clone()),
                    "drop on a vessel to add one heap".to_owned(),
                    colour,
                    PanelIcon::Solid(colour),
                )
            }
            PanelItem::Glassware(option) => {
                let spec_id = Self::glassware_spec_id(option).unwrap_or("beaker");
                let style = self
                    .data
                    .as_ref()
                    .and_then(|data| data.vessel(spec_id))
                    .map_or(VesselStyle::Beaker, |spec| spec.style);
                (
                    Self::glassware_label(spec_id).to_owned(),
                    "click or drop on the bench to add".to_owned(),
                    ACCENT_GOLD,
                    PanelIcon::Glassware(style),
                )
            }
            PanelItem::Wash => (
                "Wash bottle".to_owned(),
                "move over a vessel, then swing to pour".to_owned(),
                Color32::from_rgb(86, 154, 224),
                PanelIcon::Wash,
            ),
            PanelItem::Burette => (
                "Burette".to_owned(),
                "drop on the bench to deploy".to_owned(),
                ACCENT_GOLD,
                PanelIcon::Burette,
            ),
            PanelItem::Pipette(slot) => {
                let filled = self
                    .pipette_fills
                    .get(slot)
                    .and_then(|fill| *fill)
                    .and_then(|index| self.data.as_ref()?.bottles.get(index));
                (
                    "Pipette".to_owned(),
                    match filled {
                        Some(bottle) => format!("{} · drop on a vessel", bottle.label),
                        None => "drop on a reagent in Chemicals".to_owned(),
                    },
                    filled.map_or(ACCENT_CYAN, |bottle| rgb_colour32(bottle.cap_colour)),
                    PanelIcon::Pipette(filled.map(|bottle| bottle.cap_colour)),
                )
            }
            PanelItem::PhProbe => (
                "pH probe".to_owned(),
                "drop tip in liquid to read pH".to_owned(),
                ACCENT_CYAN,
                PanelIcon::Probe,
            ),
            PanelItem::Thermometer => (
                "Thermometer".to_owned(),
                "drop tip in liquid to attach".to_owned(),
                Color32::from_rgb(224, 150, 132),
                PanelIcon::Thermometer,
            ),
            PanelItem::Gas => (
                "CO2 gas".to_owned(),
                "hold over a vessel to open valve".to_owned(),
                Color32::from_rgb(117, 205, 196),
                PanelIcon::Gas,
            ),
            PanelItem::StirBar => (
                "Stir bar".to_owned(),
                "drop on a vessel to toggle stirring".to_owned(),
                ACCENT_CYAN,
                PanelIcon::StirBar,
            ),
            PanelItem::Waste => (
                "Waste beaker".to_owned(),
                "drop pipette or solid to discard".to_owned(),
                Color32::from_rgb(190, 120, 110),
                PanelIcon::Waste,
            ),
        }
    }

    fn show_readouts_contents(&mut self, ui: &mut Ui, _now_s: f64) {
        let Some(data) = self.data.clone() else {
            return;
        };
        ui.small("Equilibrium state. Reaction timing: Unknown.");
        if self.vessels.is_empty() && !self.fixed_vessel_mode() {
            ui.colored_label(
                ACCENT_GOLD,
                "No glassware on the bench yet. Use the Tools cabinet (left) to add a beaker or flask; add as many as you need.",
            );
        }
        if let Some(slot) = self.active_slot() {
            if self.fixed_vessel_mode() {
                ui.small(format!("Active vessel: {}", slot.label));
            } else {
                ui.small(format!(
                    "Active vessel: {}. Tap another vessel to select it; drag vessels in the holder to arrange them.",
                    slot.label
                ));
            }
        }
        if self
            .active_timeline()
            .is_some_and(|timeline| timeline.current_input().water_mass_kg <= 0.0)
        {
            ui.small("No solvent water in this vessel yet. Drag the Wash bottle from Tools and pour water before equilibrium can be calculated.");
        }

        let tree = self.scene_tree();
        ui.add_space(3.0);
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
            ui.small("Drag the pH probe from Tools into the active vessel's liquid.");
        }
        if let Some(indicator_id) = self
            .challenge_def
            .as_ref()
            .and_then(|def| def.indicator.as_deref())
            && let Some(ph) = self.latest_science().and_then(|science| science.ph)
        {
            let text = super::indicator::bench_indicator_text(indicator_id, ph);
            if indicator_id == "phenolphthalein"
                && let Some(visual) = super::indicator::phenolphthalein_visual(ph)
            {
                ui.colored_label(
                    Color32::from_rgb(visual.colour[0], visual.colour[1], visual.colour[2]),
                    text,
                );
                ui.small(format!(
                    "Illustrative indicator colour; recorded source: {}",
                    visual.source
                ));
            } else {
                ui.small(text);
            }
        }
        if self.thermometer_attached
            && tree
                .as_ref()
                .and_then(|tree| tree.number("thermometer_reading"))
                .is_none()
        {
            ui.small("Heat unavailable: no computed heat temperature is provided for this state.");
        }
        if self.burette_deployed && self.burette_bottle.is_none() {
            ui.small("Burette is on the bench with no reagent loaded. Drag a reagent card from Chemicals onto it.");
        }

        ui.add_space(6.0);
        self.draw_ph_graph(ui, &data, tree.as_ref());
        ui.add_space(6.0);
        self.show_inspector(ui, tree.as_ref());
        ui.add_space(8.0);
        ui.separator();
        ui.small("Tools cabinet (left): click a glassware card to add a new empty beaker/flask, or drag it onto the bench; add as many as you need. Drag the wash bottle/burette/pipettes/probes/stir bar onto the bench. Drop a filled pipette, solid jar or whole vessel on the Waste beaker to remove it. Chemicals cabinet (right): drag a reagent onto the active vessel and swing in an arc to pour; drop a reagent on a deployed burette to load it; drag a solid jar onto a vessel to add one spatula heap; drag CO2 onto a vessel and keep holding to add gas.");
        ui.small("Storage shelf (top): drop tools, chemicals or prepared vessels to tidy the bench; click a stored item for its action or drag it back. Scroll either cabinet up/down for more storage. Burette: drag its gold stopcock in an arc; one drop = 0.05 mL. Filled pipettes: drag to a vessel to deliver their fixed volume. The pH curve plots solver results only; axis ticks are chart markings; numeric readouts carry accuracy badges. Colours, particles, bubbles, stirring and easing are illustrative presentation driven by solver outputs.");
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
        let initial_volume_ml = timeline.dispensed_ml_at(0).unwrap_or(0.0);
        let mut points: Vec<(f64, f64)> = Vec::new();
        let mut titration_points: Vec<TitrationPoint> = Vec::new();
        for index in 0..=cursor {
            let Some(Some(Ok(science))) = active_results.get(index) else {
                continue;
            };
            let Some(ph) = science.ph else {
                continue;
            };
            if let Some(volume) = timeline.dispensed_ml_at(index) {
                points.push((volume, ph));
                let point_accuracy = match science.accuracy.as_str() {
                    "calculated" => AccuracyLabel::Calculated,
                    "estimated" => AccuracyLabel::Estimated,
                    "unknown" => AccuracyLabel::Unknown,
                    _ => AccuracyLabel::Estimated,
                };
                titration_points.push(TitrationPoint {
                    volume_ml: (volume - initial_volume_ml).max(0.0),
                    true_ph: ph,
                    observed_ph: ph,
                    ph_noise_standard_deviation: 0.0,
                    accuracy: point_accuracy,
                    converged: science.residuals.converged,
                    max_element_relative_residual: science.residuals.max_element_relative_residual,
                    charge_balance_mol: science.residuals.charge_balance_mol,
                    iterations: science.iterations,
                });
            }
        }
        let endpoint_text = if self.probe_attached && titration_points.len() >= 2 {
            let curve = TitrationCurve {
                points: titration_points,
                method: "Bench pH-probe observations".to_owned(),
                assumptions: Vec::new(),
                warnings: Vec::new(),
                accuracy: AccuracyLabel::Estimated,
                max_element_relative_residual: 0.0,
                max_charge_balance_mol: 0.0,
                all_converged: true,
            };
            endpoint_volume_from_ph_curve(&curve)
                .ok()
                .map(|endpoint| {
                    format!(
                        "Observed pH endpoint: {:.3} mL titrant (±{:.3} mL; Estimated, analysis of observed pH only — not equivalence)",
                        endpoint.endpoint_volume_ml,
                        endpoint.volume_uncertainty_ml.unwrap_or(0.0)
                    )
                })
        } else {
            None
        };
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
        if let Some(text) = endpoint_text {
            ui.small(text);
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

#[derive(Debug, Clone, Copy)]
enum PanelIcon {
    Glassware(VesselStyle),
    Bottle(Color32),
    Solid(Color32),
    Wash,
    Burette,
    Pipette(Option<RgbColour>),
    Probe,
    Thermometer,
    Gas,
    StirBar,
    Waste,
}

struct CardSpec<'a> {
    title: &'a str,
    detail: &'a str,
    item: PanelItem,
    icon: PanelIcon,
    accent: Color32,
    draggable: bool,
    locked: bool,
}

fn draw_lock_glyph(painter: &egui::Painter, center: Pos2, colour: Color32) {
    let body = Rect::from_center_size(center + vec2(0.0, 2.0), vec2(11.0, 8.0));
    painter.rect_filled(body, CornerRadius::same(2), colour);
    painter.circle_stroke(center + vec2(0.0, -3.0), 3.8, Stroke::new(1.5, colour));
    painter.circle_filled(center + vec2(0.0, 2.0), 1.3, Color32::from_rgb(24, 27, 31));
}

fn rgb_colour32(colour: RgbColour) -> Color32 {
    Color32::from_rgb(colour.r, colour.g, colour.b)
}

fn configure_cabinet_scroll(ui: &mut Ui) {
    let mut scroll = egui::style::ScrollStyle::solid();
    scroll.bar_width = 8.0;
    scroll.bar_inner_margin = 3.0;
    scroll.bar_outer_margin = 2.0;
    scroll.dormant_background_opacity = 0.35;
    scroll.dormant_handle_opacity = 0.75;
    scroll.active_background_opacity = 0.55;
    scroll.active_handle_opacity = 1.0;
    scroll.interact_background_opacity = 0.7;
    scroll.interact_handle_opacity = 1.0;
    ui.spacing_mut().scroll = scroll;
    ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(94, 116, 135);
    ui.visuals_mut().widgets.hovered.bg_fill = Color32::from_rgb(132, 160, 181);
    ui.visuals_mut().widgets.active.bg_fill = Color32::from_rgb(156, 188, 209);
}

fn show_collapsed_cabinet(ui: &mut Ui, title: &str, accent: Color32, right: bool) -> bool {
    let size = vec2(ui.available_width(), ui.available_height().max(120.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(8), CABINET_FILL);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, CABINET_STROKE),
        StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + 92.0)),
        CornerRadius::same(8),
        CABINET_SHELF,
    );
    for (index, character) in title.chars().enumerate() {
        painter.text(
            pos2(rect.center().x, rect.top() + 17.0 + index as f32 * 11.5),
            Align2::CENTER_CENTER,
            character.to_string(),
            FontId::proportional(11.0),
            accent,
        );
    }
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if right { "‹" } else { "›" },
        FontId::proportional(18.0),
        TEXT_PRIMARY,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 16.0),
        Align2::CENTER_CENTER,
        "drag",
        FontId::proportional(8.0),
        TEXT_DIM,
    );
    let clicked = response.clicked();
    let _ = response.on_hover_text(format!("Open {title} cabinet"));
    clicked
}

fn cabinet_section_header(ui: &mut Ui, label: &str, hint: &str) {
    ui.add_space(2.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.left(), rect.bottom() - 3.0),
            pos2(rect.right(), rect.bottom()),
        ),
        CornerRadius::ZERO,
        CABINET_SHELF,
    );
    painter.text(
        pos2(rect.left() + 2.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.0),
        ACCENT_GOLD,
    );
    painter.text(
        pos2(rect.right() - 2.0, rect.center().y),
        Align2::RIGHT_CENTER,
        hint,
        FontId::proportional(8.2),
        TEXT_DIM,
    );
    ui.add_space(3.0);
}

fn fit_card_text(text: &str, max_width: f32, font_size: f32) -> String {
    let max_chars = ((max_width / (font_size * 0.56)).floor() as usize).max(4);
    let count = text.chars().count();
    if count <= max_chars {
        text.to_owned()
    } else {
        let mut trimmed: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        trimmed.push('…');
        trimmed
    }
}

fn pipette_group_card(
    ui: &mut Ui,
    volumes: &[f64],
    cards: &[(String, Option<RgbColour>)],
    draggable: bool,
    events: &mut Vec<PanelEvent>,
) {
    let width = ui.available_width().max(60.0);
    let height = 66.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), CARD_FILL);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, CARD_STROKE),
        StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min + vec2(0.0, 6.0), vec2(3.5, height - 12.0)),
        CornerRadius::same(2),
        ACCENT_CYAN.gamma_multiply(if draggable { 0.9 } else { 0.3 }),
    );
    paint_panel_icon(
        &painter,
        Rect::from_min_size(rect.min + vec2(9.0, 5.0), vec2(24.0, 24.0)),
        PanelIcon::Pipette(None),
        ACCENT_CYAN,
        draggable,
    );
    painter.text(
        pos2(rect.left() + 40.0, rect.top() + 13.0),
        Align2::LEFT_CENTER,
        "Pipettes",
        FontId::proportional(12.0),
        if draggable { TEXT_PRIMARY } else { TEXT_DIM },
    );
    painter.text(
        pos2(rect.right() - 8.0, rect.top() + 13.0),
        Align2::RIGHT_CENTER,
        "drag 1 / 5 / 10 mL",
        FontId::proportional(8.2),
        TEXT_DIM,
    );

    let gap = 5.0;
    let inner_left = rect.left() + 8.0;
    let inner_right = rect.right() - 8.0;
    let count = volumes.len().clamp(1, 3) as f32;
    let mini_w = ((inner_right - inner_left) - gap * (count - 1.0)).max(20.0) / count;
    let mini_top = rect.top() + 26.0;
    let mini_h = (rect.bottom() - 5.0 - mini_top).max(18.0);
    for (slot, volume) in volumes.iter().take(3).enumerate() {
        let mini = Rect::from_min_size(
            pos2(inner_left + slot as f32 * (mini_w + gap), mini_top),
            vec2(mini_w, mini_h),
        );
        let can_drag = draggable && slot < cards.len();
        let response = ui.interact(
            mini,
            ui.make_persistent_id(("tool_pipette", slot)),
            if can_drag {
                Sense::click_and_drag()
            } else {
                Sense::click()
            },
        );
        if response.clicked() {
            events.push(PanelEvent::Click(PanelItem::Pipette(slot)));
        }
        if can_drag && response.drag_started() {
            events.push(PanelEvent::DragStart(
                PanelItem::Pipette(slot),
                response
                    .interact_pointer_pos()
                    .unwrap_or_else(|| mini.center()),
            ));
        }
        let (detail, colour) = cards
            .get(slot)
            .cloned()
            .unwrap_or_else(|| ("empty".to_owned(), None));
        let accent = colour.map_or(ACCENT_CYAN, rgb_colour32);
        let hovered = response.hovered();
        painter.rect_filled(
            mini,
            CornerRadius::same(4),
            if !can_drag {
                CARD_DISABLED
            } else if hovered {
                CARD_HOVER
            } else {
                Color32::from_rgb(30, 39, 48)
            },
        );
        painter.rect_stroke(
            mini,
            CornerRadius::same(4),
            Stroke::new(
                1.0,
                if hovered && can_drag {
                    accent
                } else {
                    CARD_STROKE
                },
            ),
            StrokeKind::Inside,
        );
        painter.circle_filled(
            pos2(mini.left() + 10.0, mini.center().y),
            3.8,
            if colour.is_some() {
                accent
            } else {
                Color32::from_rgb(80, 95, 108)
            },
        );
        painter.text(
            pos2(mini.left() + 17.0, mini.top() + mini.height() * 0.35),
            Align2::LEFT_CENTER,
            format!("{volume:.0} mL"),
            FontId::proportional(9.8),
            if can_drag { TEXT_PRIMARY } else { TEXT_DIM },
        );
        painter.text(
            pos2(mini.left() + 17.0, mini.top() + mini.height() * 0.72),
            Align2::LEFT_CENTER,
            if colour.is_some() { "filled" } else { "empty" },
            FontId::proportional(8.0),
            if colour.is_some() {
                TEXT_SECONDARY
            } else {
                TEXT_DIM
            },
        );
        let response = if can_drag {
            response.on_hover_cursor(CursorIcon::Grab)
        } else {
            response.on_hover_cursor(CursorIcon::PointingHand)
        };
        let _ = response.on_hover_text(if can_drag {
            format!(
                "Pipette {volume:.0} mL — {detail}. Drag to a vessel, or to a reagent card to fill."
            )
        } else {
            format!("Pipette {volume:.0} mL unavailable — {detail}.")
        });
    }
}

fn panel_card(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    spec: &CardSpec<'_>,
    events: &mut Vec<PanelEvent>,
) -> Rect {
    let width = ui.available_width().max(60.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, CARD_HEIGHT), Sense::hover());
    let sense = if spec.draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let response = ui.interact(rect, ui.make_persistent_id(id_salt), sense);
    if response.clicked() {
        events.push(PanelEvent::Click(spec.item));
    }
    if spec.draggable && response.drag_started() {
        let pos = response
            .interact_pointer_pos()
            .unwrap_or_else(|| rect.center());
        events.push(PanelEvent::DragStart(spec.item, pos));
    }
    let hovered = response.hovered();
    let fill = if !spec.draggable {
        if spec.locked {
            Color32::from_rgb(33, 34, 36)
        } else {
            CARD_DISABLED
        }
    } else if hovered {
        CARD_HOVER
    } else {
        CARD_FILL
    };
    let locked_stroke = Color32::from_rgb(136, 103, 66);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(
            1.0,
            if spec.locked {
                locked_stroke.gamma_multiply(if hovered { 1.0 } else { 0.65 })
            } else if hovered && spec.draggable {
                spec.accent
            } else {
                CARD_STROKE
            },
        ),
        StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_min_size(
            rect.min + vec2(0.0, 6.0),
            vec2(3.5, (rect.height() - 12.0).max(4.0)),
        ),
        CornerRadius::same(2),
        if spec.locked {
            locked_stroke.gamma_multiply(0.55)
        } else {
            spec.accent
                .gamma_multiply(if spec.draggable { 0.9 } else { 0.3 })
        },
    );
    let icon_rect = Rect::from_min_size(rect.min + vec2(9.0, 8.0), vec2(30.0, 30.0));
    paint_panel_icon(
        &painter,
        icon_rect,
        spec.icon,
        if spec.locked {
            locked_stroke
        } else {
            spec.accent
        },
        spec.draggable && !spec.locked,
    );
    if spec.locked {
        draw_lock_glyph(
            &painter,
            pos2(rect.right() - 15.0, rect.top() + 15.0),
            Color32::from_rgb(196, 154, 102),
        );
    }
    let text_x = rect.left() + 46.0;
    let text_width = (rect.right() - text_x - if spec.locked { 26.0 } else { 8.0 }).max(24.0);
    let title = fit_card_text(spec.title, text_width, 12.0);
    let detail = fit_card_text(spec.detail, text_width, 9.5);
    painter.text(
        pos2(text_x, rect.top() + 15.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.0),
        if spec.draggable {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        },
    );
    painter.text(
        pos2(text_x, rect.top() + 32.0),
        Align2::LEFT_CENTER,
        detail,
        FontId::proportional(9.5),
        if spec.locked {
            Color32::from_rgb(190, 155, 112)
        } else if spec.draggable {
            TEXT_SECONDARY
        } else {
            TEXT_DIM
        },
    );
    if spec.draggable {
        let _ = response.on_hover_cursor(CursorIcon::Grab);
    } else {
        let _ = response.on_hover_cursor(CursorIcon::PointingHand);
    }
    rect
}

fn paint_panel_icon(
    painter: &egui::Painter,
    rect: Rect,
    icon: PanelIcon,
    accent: Color32,
    enabled: bool,
) {
    let glass = Color32::from_rgb(198, 224, 236).gamma_multiply(if enabled { 1.0 } else { 0.42 });
    let stroke = Stroke::new(1.6, glass);
    let fill = accent.gamma_multiply(if enabled { 0.55 } else { 0.22 });
    let faint = accent.gamma_multiply(if enabled { 0.28 } else { 0.10 });
    let cx = rect.center().x;
    let top = rect.top() + 3.0;
    let bottom = rect.bottom() - 4.0;
    match icon {
        PanelIcon::Glassware(VesselStyle::Beaker) => {
            let body = Rect::from_min_max(pos2(cx - 8.0, top + 7.0), pos2(cx + 8.0, bottom));
            painter.rect_stroke(body, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.line_segment(
                [pos2(cx - 10.0, top + 7.0), pos2(cx + 10.0, top + 7.0)],
                stroke,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(body.left() + 2.0, body.bottom() - 8.0),
                    pos2(body.right() - 2.0, body.bottom() - 1.5),
                ),
                CornerRadius::same(1),
                fill,
            );
        }
        PanelIcon::Glassware(VesselStyle::Flask) => {
            let points = vec![
                pos2(cx - 3.0, top + 4.0),
                pos2(cx + 3.0, top + 4.0),
                pos2(cx + 3.0, top + 14.0),
                pos2(cx + 10.5, bottom),
                pos2(cx - 10.5, bottom),
                pos2(cx - 3.0, top + 14.0),
            ];
            painter.add(egui::Shape::convex_polygon(points, faint, stroke));
        }
        PanelIcon::Bottle(colour) => {
            let body = Rect::from_min_max(pos2(cx - 7.0, top + 9.0), pos2(cx + 7.0, bottom));
            let cap = Rect::from_min_max(pos2(cx - 4.0, top), pos2(cx + 4.0, top + 6.0));
            painter.rect_filled(
                cap,
                CornerRadius::same(1),
                colour.gamma_multiply(if enabled { 0.95 } else { 0.35 }),
            );
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(body.left() + 2.0, body.center().y),
                    pos2(body.right() - 2.0, body.bottom() - 2.0),
                ),
                CornerRadius::same(2),
                fill,
            );
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(body.left() + 3.0, body.top() + 8.0),
                    pos2(body.right() - 3.0, body.top() + 12.0),
                ),
                CornerRadius::same(1),
                Color32::from_rgb(232, 236, 236).gamma_multiply(if enabled { 0.9 } else { 0.4 }),
            );
        }
        PanelIcon::Solid(colour) => {
            let points = vec![
                pos2(cx - 9.0, bottom),
                pos2(cx - 5.0, bottom - 9.0),
                pos2(cx, bottom - 13.0),
                pos2(cx + 6.0, bottom - 7.0),
                pos2(cx + 10.0, bottom),
            ];
            painter.add(egui::Shape::convex_polygon(
                points,
                colour.gamma_multiply(if enabled { 0.88 } else { 0.35 }),
                Stroke::new(
                    1.2,
                    Color32::from_rgb(235, 241, 244).gamma_multiply(if enabled {
                        0.8
                    } else {
                        0.35
                    }),
                ),
            ));
            painter.line_segment(
                [pos2(cx - 11.0, bottom + 1.0), pos2(cx + 11.0, bottom + 1.0)],
                Stroke::new(1.4, glass),
            );
        }
        PanelIcon::Wash => {
            let body = Rect::from_min_max(pos2(cx - 7.0, top + 10.0), pos2(cx + 7.0, bottom));
            painter.rect_stroke(body, CornerRadius::same(3), stroke, StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(body.left() + 2.0, body.bottom() - 8.0),
                    pos2(body.right() - 2.0, body.bottom() - 1.5),
                ),
                CornerRadius::same(2),
                fill,
            );
            painter.line_segment(
                [pos2(cx - 2.0, top + 10.0), pos2(cx - 2.0, top + 3.0)],
                stroke,
            );
            painter.line_segment(
                [pos2(cx - 2.0, top + 3.0), pos2(cx + 10.0, top + 6.0)],
                Stroke::new(2.0, accent.gamma_multiply(if enabled { 0.95 } else { 0.4 })),
            );
        }
        PanelIcon::Burette => {
            painter.line_segment(
                [pos2(cx - 8.0, top + 4.0), pos2(cx - 8.0, bottom + 2.0)],
                stroke,
            );
            painter.line_segment(
                [pos2(cx - 12.0, bottom + 2.0), pos2(cx + 1.0, bottom + 2.0)],
                stroke,
            );
            let tube = Rect::from_min_max(pos2(cx - 2.0, top + 1.0), pos2(cx + 3.0, bottom - 7.0));
            painter.rect_stroke(tube, CornerRadius::same(1), stroke, StrokeKind::Inside);
            painter.line_segment([pos2(cx, bottom - 6.0), pos2(cx, bottom + 2.0)], stroke);
            painter.line_segment(
                [pos2(cx - 5.0, bottom - 8.0), pos2(cx + 9.0, bottom - 8.0)],
                Stroke::new(2.2, accent.gamma_multiply(if enabled { 0.95 } else { 0.4 })),
            );
            painter.circle_filled(
                pos2(cx + 9.0, bottom - 8.0),
                2.4,
                accent.gamma_multiply(if enabled { 1.0 } else { 0.45 }),
            );
        }
        PanelIcon::Pipette(colour) => {
            painter.line_segment([pos2(cx, top + 9.0), pos2(cx, bottom - 2.0)], stroke);
            painter.circle_stroke(pos2(cx, top + 8.0), 5.0, stroke);
            painter.line_segment(
                [pos2(cx, top + 15.0), pos2(cx, bottom - 5.0)],
                Stroke::new(
                    3.0,
                    colour.map_or(fill, |colour| {
                        rgb_colour32(colour).gamma_multiply(if enabled { 0.9 } else { 0.35 })
                    }),
                ),
            );
            painter.line_segment(
                [pos2(cx, bottom - 5.0), pos2(cx, bottom + 1.0)],
                Stroke::new(1.4, glass),
            );
        }
        PanelIcon::Probe => {
            painter.line_segment([pos2(cx, top + 8.0), pos2(cx, bottom)], stroke);
            painter.circle_filled(pos2(cx, top + 7.0), 5.0, fill);
            painter.circle_stroke(pos2(cx, top + 7.0), 5.0, stroke);
            painter.circle_filled(
                pos2(cx, bottom),
                2.6,
                Color32::from_rgb(104, 214, 197).gamma_multiply(if enabled { 1.0 } else { 0.4 }),
            );
        }
        PanelIcon::Thermometer => {
            painter.line_segment([pos2(cx, top + 3.0), pos2(cx, bottom - 4.0)], stroke);
            painter.circle_filled(pos2(cx, bottom - 3.0), 4.8, fill);
            painter.circle_stroke(pos2(cx, bottom - 3.0), 4.8, stroke);
            painter.line_segment(
                [pos2(cx, bottom - 10.0), pos2(cx, bottom - 3.0)],
                Stroke::new(2.6, accent.gamma_multiply(if enabled { 0.95 } else { 0.4 })),
            );
        }
        PanelIcon::Gas => {
            let body = Rect::from_min_max(pos2(cx - 6.0, top + 6.0), pos2(cx + 6.0, bottom));
            painter.rect_stroke(body, CornerRadius::same(4), stroke, StrokeKind::Inside);
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(body.left() + 2.0, body.center().y),
                    pos2(body.right() - 2.0, body.bottom() - 2.0),
                ),
                CornerRadius::same(2),
                fill,
            );
            painter.rect_stroke(
                Rect::from_min_max(pos2(cx - 3.0, top), pos2(cx + 3.0, top + 5.0)),
                CornerRadius::same(1),
                stroke,
                StrokeKind::Inside,
            );
            painter.circle_filled(
                pos2(cx + 7.0, top + 8.0),
                2.6,
                accent.gamma_multiply(if enabled { 0.95 } else { 0.4 }),
            );
            painter.text(
                pos2(cx, body.center().y + 2.0),
                Align2::CENTER_CENTER,
                "CO2",
                FontId::proportional(6.8),
                TEXT_PRIMARY.gamma_multiply(if enabled { 1.0 } else { 0.45 }),
            );
        }
        PanelIcon::StirBar => {
            painter.line_segment(
                [pos2(cx - 9.0, bottom - 4.0), pos2(cx + 9.0, bottom - 4.0)],
                Stroke::new(4.5, fill),
            );
            painter.circle_filled(pos2(cx - 9.0, bottom - 4.0), 2.8, glass);
            painter.circle_filled(pos2(cx + 9.0, bottom - 4.0), 2.8, glass);
        }
        PanelIcon::Waste => {
            let points = vec![
                pos2(cx - 7.0, top + 4.0),
                pos2(cx + 7.0, top + 4.0),
                pos2(cx + 10.0, bottom),
                pos2(cx - 10.0, bottom),
            ];
            painter.add(egui::Shape::convex_polygon(points, faint, stroke));
            painter.line_segment(
                [pos2(cx - 9.0, top + 4.0), pos2(cx + 9.0, top + 4.0)],
                Stroke::new(2.0, glass),
            );
            painter.line_segment(
                [pos2(cx, top + 8.0), pos2(cx, bottom - 3.0)],
                Stroke::new(1.2, glass),
            );
        }
    }
}

fn draw_ghost_card(
    painter: &egui::Painter,
    pointer: Pos2,
    title: &str,
    detail: &str,
    accent: Color32,
    icon: PanelIcon,
) {
    let rect = Rect::from_min_size(pointer + vec2(18.0, 16.0), vec2(204.0, 50.0));
    painter.rect_filled(
        rect,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(15, 21, 28, 238),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, accent),
        StrokeKind::Inside,
    );
    paint_panel_icon(
        painter,
        Rect::from_min_size(rect.min + vec2(8.0, 10.0), vec2(30.0, 30.0)),
        icon,
        accent,
        true,
    );
    painter.text(
        pos2(rect.left() + 45.0, rect.top() + 16.0),
        Align2::LEFT_CENTER,
        fit_card_text(title, 150.0, 12.0),
        FontId::proportional(12.0),
        TEXT_PRIMARY,
    );
    painter.text(
        pos2(rect.left() + 45.0, rect.top() + 34.0),
        Align2::LEFT_CENTER,
        fit_card_text(detail, 150.0, 9.0),
        FontId::proportional(9.0),
        TEXT_SECONDARY,
    );
}

fn draw_ghost_hint(
    painter: &egui::Painter,
    pointer: Pos2,
    title: &str,
    detail: &str,
    accent: Color32,
) {
    let text = fit_card_text(&format!("{title} · {detail}"), 250.0, 10.0);
    let width = (text.chars().count() as f32 * 5.9 + 18.0).clamp(120.0, 268.0);
    let rect = Rect::from_min_size(pointer + vec2(16.0, 14.0), vec2(width, 24.0));
    painter.rect_filled(
        rect,
        CornerRadius::same(6),
        Color32::from_rgba_unmultiplied(15, 21, 28, 225),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, accent.gamma_multiply(0.8)),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        TEXT_PRIMARY,
    );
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

fn inspector_field(ui: &mut Ui, label: &str, value: &str) {
    ui.add_space(3.0);
    ui.label(RichText::new(label).strong().size(11.5));
    ui.add(egui::Label::new(RichText::new(value).size(11.5)).wrap());
}

fn paint_hud_pill(painter: &egui::Painter, left_bottom: Pos2, text: &str, colour: Color32) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.0), colour);
    let size = vec2(galley.size().x + 14.0, galley.size().y + 6.0);
    let rect = Rect::from_min_size(pos2(left_bottom.x, left_bottom.y - size.y), size);
    painter.rect_filled(
        rect,
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(12, 18, 25, 205),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(70, 88, 104, 180)),
        StrokeKind::Inside,
    );
    painter.galley(rect.min + vec2(7.0, 3.0), galley, colour);
    size.x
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

    fn bootstrap_sandbox() -> (BenchScreen, Arc<GameData>) {
        let mut screen = BenchScreen::new();
        let started = Instant::now();
        loop {
            screen.poll_worker(started.elapsed().as_secs_f64());
            if screen.worker_ready() {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "worker did not bootstrap bench: {:?}",
                screen.setup_error
            );
            thread::sleep(Duration::from_millis(5));
        }
        let data = screen.data.clone().unwrap();
        (screen, data)
    }

    fn add_glass(screen: &mut BenchScreen, option: usize) -> usize {
        let before = screen.vessels.len();
        screen.handle_panel_click(PanelItem::Glassware(option), 0.0);
        assert_eq!(screen.vessels.len(), before + 1);
        screen.active_vessel
    }

    #[test]
    fn compact_phone_layout_renders_with_bottom_drawer() {
        let (mut screen, _) = bootstrap_sandbox();
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(390.0, 844.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input.clone(), |ui| screen.show(ui));
        output.textures_delta.clear();
        screen.compact_drawer = 1;
        let mut output = ctx.run_ui(input.clone(), |ui| screen.show(ui));
        output.textures_delta.clear();
        screen.compact_drawer = 2;
        let mut output = ctx.run_ui(input, |ui| screen.show(ui));
        output.textures_delta.clear();
    }

    #[test]
    fn headless_scene_probe_is_honest() {
        assert!(headless_scene_probe());
    }

    fn test_reply(seq: u64, message: &str) -> ClientEvent {
        ClientEvent::Reply(Box::new(super::super::protocol::EngineReply {
            seq,
            result: Err(message.to_owned()),
            solve_ms: Some(1.0),
            bottle_checks: Vec::new(),
            solid_checks: Vec::new(),
        }))
    }

    #[test]
    fn stale_solver_reply_is_discarded() {
        let (mut screen, _) = bootstrap_sandbox();
        add_glass(&mut screen, 1);
        screen.vessels[0].results = vec![None];
        screen.pending = Some(PendingJob {
            seq: 10,
            target: PendingTarget::State {
                vessel: 0,
                index: 0,
            },
        });

        screen.handle_client_event(test_reply(9, "stale"), 1.0);
        assert_eq!(screen.pending.unwrap().seq, 10);
        assert!(screen.vessels[0].results[0].is_none());

        screen.handle_client_event(test_reply(10, "fresh"), 2.0);
        assert!(screen.pending.is_none());
        assert_eq!(screen.vessels[0].results[0], Some(Err("fresh".to_owned())));
    }

    #[test]
    fn worker_transport_error_is_surfaced_and_fails_pending_job() {
        let (mut screen, _) = bootstrap_sandbox();
        add_glass(&mut screen, 1);
        screen.vessels[0].results = vec![None];
        screen.pending = Some(PendingJob {
            seq: 11,
            target: PendingTarget::State {
                vessel: 0,
                index: 0,
            },
        });

        screen.handle_client_event(ClientEvent::TransportError("worker failed".to_owned()), 1.0);
        assert!(screen.pending.is_none());
        assert_eq!(screen.message.as_deref(), Some("worker failed"));
        assert_eq!(
            screen.vessels[0].results[0],
            Some(Err("worker failed".to_owned()))
        );
    }

    #[test]
    fn empty_sandbox_adds_glassware_from_tools_without_limit() {
        let (mut screen, data) = bootstrap_sandbox();
        assert!(
            screen.vessels.is_empty(),
            "the Virtual Lab must start without a default beaker/glassware"
        );
        assert!(screen.active_slot().is_none());
        assert!(screen.latest_science().is_none());
        assert!(screen.shelf.is_empty());
        let empty_visual = screen.build_visual(0.0).unwrap().0;
        assert!(!empty_visual.vessel_visible);

        // Glassware cards are usable immediately after bootstrap, before any
        // vessel exists on the bench.
        assert!(screen.panel_item_draggable(PanelItem::Glassware(0)));
        assert!(screen.panel_item_draggable(PanelItem::Glassware(1)));
        assert!(screen.panel_item_draggable(PanelItem::Burette));

        // Clicking a flask card adds a new empty flask and makes it active.
        let first = add_glass(&mut screen, 1);
        assert_eq!(first, 0);
        assert_eq!(screen.vessels[0].label, "Flask 1");
        assert_eq!(screen.active_timeline().unwrap().vessel_id(), "flask_a");
        assert_eq!(
            screen.active_timeline().unwrap().dispensed_ml(),
            0.0,
            "new glassware starts empty"
        );
        assert_eq!(
            screen
                .active_timeline()
                .unwrap()
                .current_input()
                .water_mass_kg,
            0.0
        );
        assert!(screen.latest_science().is_none());
        assert!(
            screen.message.as_deref().unwrap().contains("Added Flask 1"),
            "{:?}",
            screen.message
        );
        let visual = screen.build_visual(0.0).unwrap().0;
        assert!(
            visual.vessel_visible,
            "an added vessel is drawn on the bench"
        );

        // Add beakers, sealed flasks and many more flasks: no fixed cap.
        add_glass(&mut screen, 0);
        add_glass(&mut screen, 2);
        add_glass(&mut screen, 1);
        add_glass(&mut screen, 0);
        for _ in 0..7 {
            add_glass(&mut screen, 1);
        }
        assert_eq!(screen.vessels.len(), 12);
        let labels: BTreeSet<String> = screen
            .vessels
            .iter()
            .map(|slot| slot.label.clone())
            .collect();
        assert_eq!(labels.len(), screen.vessels.len(), "labels must be unique");
        for label in [
            "Beaker 1",
            "Beaker 2",
            "Flask 1",
            "Flask 2",
            "Sealed flask 1",
        ] {
            assert!(labels.contains(label), "missing {label}: {labels:?}");
        }
        assert!(screen.vessels.iter().all(|slot| {
            !slot.shelved
                && slot.timeline.is_some()
                && slot.position.x >= 0.0
                && slot.position.x <= DESIGN_WIDTH
                && slot.position.y >= 0.0
                && slot.position.y <= 600.0
        }));
        assert!(data.vessel("sealed_flask").is_some());

        // Reset returns the sandbox to a clean, empty bench.
        screen.reset_bench();
        assert!(screen.vessels.is_empty());
        assert!(screen.active_slot().is_none());
        assert!(screen.shelf.is_empty());
        assert!(!screen.build_visual(0.0).unwrap().0.vessel_visible);

        // Dragging a glassware card onto the bench adds a vessel at that spot.
        screen.handle_panel_drop(
            PanelItem::Glassware(0),
            Some(DPoint::new(300.0, 520.0)),
            None,
            0.0,
        );
        assert_eq!(screen.vessels.len(), 1);
        assert_eq!(screen.vessels[0].label, "Beaker 1");
        assert!((screen.vessels[0].position.x - 300.0).abs() < 1.0e-6);
        assert!((screen.vessels[0].position.y - 523.6).abs() < 0.2);
        assert_eq!(screen.slot_spec(0).unwrap().id, "beaker");
    }

    #[test]
    fn sandbox_vessels_prepare_independently_and_share_inventory() {
        let (mut screen, _) = bootstrap_sandbox();
        add_glass(&mut screen, 0); // index 0: Beaker 1
        add_glass(&mut screen, 1); // index 1: Flask 1
        add_glass(&mut screen, 1); // index 2: Flask 2
        assert_eq!(screen.vessels[0].label, "Beaker 1");
        assert_eq!(screen.vessels[1].label, "Flask 1");
        assert_eq!(screen.vessels[2].label, "Flask 2");
        assert!(screen.vessels.iter().all(|slot| {
            slot.timeline
                .as_ref()
                .is_some_and(|timeline| timeline.dispensed_ml() == 0.0)
        }));

        // Select Flask 1; it is empty and has no solver result until water is added.
        screen.select_vessel(1);
        assert_eq!(screen.active_vessel, 1);
        assert!(screen.latest_science().is_none());
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 100.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 1, cursor);
        let flask_science = screen.latest_science().cloned().unwrap();
        assert!(flask_science.ph.is_some());
        // The other vessels' independent timelines are untouched.
        assert_eq!(screen.vessels[0].timeline.as_ref().unwrap().cursor(), 0);
        assert_eq!(screen.vessels[2].timeline.as_ref().unwrap().cursor(), 0);

        // Pour acid into Flask 1 only.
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

        // A weighed solid can be tapped into Flask 2; it becomes active and records the heap.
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
        // Without solvent water, Flask 2 stays explicitly uncalculated until water is added.
        assert!(screen.latest_science().is_none());
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 100.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 2, cursor);
        assert!(screen.latest_science().is_some());

        // Vessel hit testing follows arranged positions.
        let flask = screen.vessel_geometry(2).unwrap();
        assert_eq!(
            screen.vessel_at_point(DPoint::new(flask.cx, flask.bottom_y - 60.0)),
            Some(2)
        );
        let clamped = screen.clamp_vessel_position(2, DPoint::new(-500.0, 5000.0));
        assert!(clamped.x >= 0.0 && clamped.x <= DESIGN_WIDTH);
        assert!(clamped.y >= 0.0 && clamped.y <= DESIGN_HEIGHT);
    }

    #[test]
    fn dragging_solid_pipette_and_burette_from_cabinets_uses_active_engine_inputs() {
        let (mut screen, data) = bootstrap_sandbox();
        let solid_index = data
            .solids
            .iter()
            .position(|solid| solid.id == "cacl2")
            .unwrap();
        let bottle_index = data
            .bottles
            .iter()
            .position(|bottle| bottle.id == "hcl_0_1")
            .unwrap();

        // Drop a flask card on the bench, then drag a solid card onto it.
        screen.handle_panel_drop(
            PanelItem::Glassware(1),
            Some(DPoint::new(500.0, 560.0)),
            None,
            0.0,
        );
        assert_eq!(screen.vessels.len(), 1);
        assert_eq!(screen.active_vessel, 0);
        let flask_point = {
            let geometry = screen.vessel_geometry(0).unwrap();
            DPoint::new(geometry.cx, geometry.bottom_y - 70.0)
        };
        screen.handle_panel_drop(PanelItem::Solid(solid_index), Some(flask_point), None, 0.0);
        assert_eq!(screen.active_vessel, 0);
        assert!(
            screen
                .active_timeline()
                .unwrap()
                .current_input()
                .additions
                .iter()
                .any(|addition| addition.formula == "CaCl2")
        );
        assert!(
            screen.carried_heap.is_none(),
            "dragging a solid must not leave it stuck on the spatula"
        );

        // Add water, fill a 5 mL pipette from the HCl card, and drop it on the flask.
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 100.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 0, cursor);
        assert!(screen.fill_pipette(1, bottle_index));
        let cursor = screen.active_timeline().unwrap().cursor();
        assert!(screen.deliver_pipette(1, bottle_index, 0, 0.0));
        assert!(screen.pipette_fills[1].is_none());
        let new_cursor = screen.active_timeline().unwrap().cursor();
        assert!(new_cursor > cursor);
        pump_until_solved(&mut screen, 0, new_cursor);
        let hcl = screen
            .active_timeline()
            .unwrap()
            .current_input()
            .additions
            .iter()
            .find(|addition| addition.formula == "HCl")
            .unwrap()
            .amount_mol;
        assert!((hcl - 5.0 * 0.1 / 1000.0).abs() < 1.0e-15);
        assert!(screen.latest_science().is_some());

        // Burette is not on the clean bench until it is taken from Tools.
        assert!(!screen.burette_deployed);
        screen.handle_panel_click(PanelItem::Burette, 0.0);
        assert!(screen.burette_deployed);
        screen.handle_panel_click(PanelItem::StirBar, 0.0);
        assert!(screen.stirring);
        screen.handle_panel_click(PanelItem::StirBar, 0.0);
        assert!(!screen.stirring);

        // Engine-locked and unsupported controls cannot start a cabinet drag.
        let sulfur_index = data
            .bottles
            .iter()
            .position(|bottle| bottle.id == "h2so4_0_1")
            .unwrap();
        assert!(!screen.bottle_draggable(sulfur_index));
        assert!(!screen.panel_item_draggable(PanelItem::Waste));
    }

    #[test]
    fn challenge_mode_locks_glassware_and_restricts_cabinet_items() {
        let data = GameData::load_embedded().unwrap();
        let set = super::super::challenge::ChallengeSet::load_embedded(&data).unwrap();
        let mut screen = BenchScreen::new_challenge(&set.challenges[0]);
        let started = Instant::now();
        loop {
            screen.poll_worker(started.elapsed().as_secs_f64());
            if screen.active_timeline().is_some() && screen.pending.is_none() {
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "worker did not bootstrap challenge: {:?}",
                screen.setup_error
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(screen.vessels.len(), 1);
        let hcl = data
            .bottles
            .iter()
            .position(|bottle| bottle.id == "hcl_0_1")
            .unwrap();
        let naoh = data
            .bottles
            .iter()
            .position(|bottle| bottle.id == "naoh_1_0")
            .unwrap();
        assert!(!screen.bottle_draggable(hcl));
        assert!(screen.bottle_draggable(naoh));
        assert!(!screen.panel_item_draggable(PanelItem::Glassware(0)));
        assert!(!screen.panel_item_draggable(PanelItem::Wash));
        assert!(screen.panel_item_draggable(PanelItem::PhProbe));
        assert!(screen.panel_item_draggable(PanelItem::Burette));
        assert!(!screen.panel_item_draggable(PanelItem::Thermometer));
        assert!(!screen.panel_item_draggable(PanelItem::Gas));
        screen.handle_panel_drop(
            PanelItem::Glassware(2),
            Some(DPoint::new(500.0, 560.0)),
            None,
            0.0,
        );
        assert_eq!(screen.vessels.len(), 1);
        assert_eq!(screen.active_timeline().unwrap().vessel_id(), "beaker");
        assert!(!screen.shelve_vessel(0, 0.0));
        assert!(screen.message.as_deref().unwrap().contains("fixed"));
    }

    #[test]
    fn shelf_stores_items_and_prepared_solutions_without_losing_state() {
        let (mut screen, data) = bootstrap_sandbox();
        add_glass(&mut screen, 1); // index 0: Flask 1
        add_glass(&mut screen, 1); // index 1: Flask 2
        add_glass(&mut screen, 0); // index 2: Beaker 1

        // Prepare a real solution in Flask 1 (water + acid) and solve it.
        screen.select_vessel(0);
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 100.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 0, cursor);
        assert!(screen.append_command(
            LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: 1.0,
            },
            0.0
        ));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 0, cursor);
        let ph_before = screen.latest_science().unwrap().ph.unwrap();
        let shelf_point = DPoint::new(500.0, 170.0);
        let old_position = screen.vessels[0].position;

        // Drop/drag the prepared vessel onto the shelf: it leaves the bench
        // but keeps its timeline, cache and computed pH.
        assert!(screen.shelve_vessel(0, 0.0));
        assert!(screen.vessels[0].shelved);
        assert_ne!(screen.active_vessel, 0);
        assert!(screen.active_slot().is_some());
        assert_ne!(
            screen.vessel_at_point(DPoint::new(old_position.x, old_position.y - 60.0)),
            Some(0)
        );
        let shelf_slot = screen
            .shelf
            .iter()
            .position(|entry| matches!(entry, ShelfEntry::Vessel(0)))
            .unwrap();
        let (title, detail, _, _) = screen.shelf_chip_info(&screen.shelf[shelf_slot]).unwrap();
        assert_eq!(title, "Flask 1");
        assert!(detail.contains("101 mL"), "{detail}");
        assert!(detail.contains("ready"), "{detail}");
        assert_eq!(
            screen.vessels[0].timeline.as_ref().unwrap().cursor(),
            cursor
        );

        // Tap the shelf chip to restore it; the same engine result is still there.
        screen.handle_tap(&data, PressTarget::Shelf(shelf_slot), 0.0);
        assert_eq!(screen.active_vessel, 0);
        assert!(!screen.vessels[0].shelved);
        assert!(
            screen
                .shelf
                .iter()
                .all(|entry| !matches!(entry, ShelfEntry::Vessel(0)))
        );
        assert!((screen.latest_science().unwrap().ph.unwrap() - ph_before).abs() < 1.0e-12);

        // Tools/chemicals dropped on the shelf become stored shortcuts.
        for item in [
            PanelItem::Bottle(0),
            PanelItem::Solid(0),
            PanelItem::Wash,
            PanelItem::Burette,
            PanelItem::Gas,
        ] {
            screen.handle_panel_drop(item, Some(shelf_point), None, 0.0);
        }
        assert_eq!(screen.shelf.len(), SHELF_SLOTS);
        assert!(!screen.burette_deployed);
        // A full shelf refuses another item instead of dropping it silently.
        screen.handle_panel_drop(PanelItem::StirBar, Some(shelf_point), None, 0.0);
        assert_eq!(screen.shelf.len(), SHELF_SLOTS);
        assert!(screen.message.as_deref().unwrap().contains("full"));
        // Duplicate storage is refused without changing the shelf.
        screen.handle_panel_drop(PanelItem::Bottle(0), Some(shelf_point), None, 0.0);
        assert_eq!(screen.shelf.len(), SHELF_SLOTS);

        // Dragging a stored shortcut from the shelf turns it into a normal drag.
        let slot = screen
            .shelf
            .iter()
            .position(|entry| matches!(entry, ShelfEntry::Item(PanelItem::Wash)))
            .unwrap();
        screen.start_shelf_drag(slot, DPoint::new(300.0, 170.0), 0.0);
        assert_eq!(screen.shelf.len(), SHELF_SLOTS - 1);
        assert!(matches!(
            screen.panel_drag.map(|drag| drag.item),
            Some(PanelItem::Wash)
        ));
        screen.panel_drag = None;

        // Every vessel can be shelved, leaving a clean glassware-free bench.
        let (mut empty_screen, _) = bootstrap_sandbox();
        add_glass(&mut empty_screen, 1); // index 0: Flask 1
        add_glass(&mut empty_screen, 0); // index 1: Beaker 1
        assert!(empty_screen.shelve_vessel(0, 0.0));
        assert!(empty_screen.shelve_vessel(1, 0.0));
        assert!(empty_screen.vessels.iter().all(|slot| slot.shelved));
        assert!(empty_screen.active_slot().is_none());
        assert!(empty_screen.active_timeline().is_none());
        assert!(!empty_screen.build_visual(0.0).unwrap().0.vessel_visible);
        let staged: Vec<usize> = empty_screen
            .shelf
            .iter()
            .filter_map(|entry| match entry {
                ShelfEntry::Vessel(index) => Some(*index),
                ShelfEntry::Item(_) => None,
            })
            .collect();
        assert_eq!(staged.len(), 2);

        // Tap a shelved vessel chip to restore it to the bench and make it active.
        empty_screen.handle_tap(&data, PressTarget::Shelf(0), 0.0);
        assert_eq!(empty_screen.active_vessel, 0);
        assert!(!empty_screen.vessels[0].shelved);
        assert!(empty_screen.active_slot().is_some());
        assert!(empty_screen.build_visual(0.0).unwrap().0.vessel_visible);

        // Dragging a shelved vessel from the shelf restores it into a bench drag.
        let slot = empty_screen
            .shelf
            .iter()
            .position(|entry| matches!(entry, ShelfEntry::Vessel(1)))
            .unwrap();
        empty_screen.start_shelf_drag(slot, DPoint::new(400.0, 170.0), 0.0);
        assert!(!empty_screen.vessels[1].shelved);
        assert_eq!(empty_screen.active_vessel, 1);
        assert!(empty_screen.drag_vessel.is_some());
        empty_screen.drag_vessel = None;
        assert!(
            empty_screen
                .shelf
                .iter()
                .all(|entry| !matches!(entry, ShelfEntry::Vessel(_)))
        );
    }

    #[test]
    fn shelf_rows_expand_and_collapse_and_heater_requires_vessel_on_plate() {
        let (mut screen, _) = bootstrap_sandbox();
        assert_eq!(screen.shelf_rows, 1);
        assert_eq!(screen.shelf_capacity(), SHELF_SLOTS);
        assert!(screen.shelf_open);
        let shelf_point = DPoint::new(500.0, 170.0);

        // One extra row doubles capacity; a third row adds five more slots.
        screen.shelf_rows = 2;
        assert_eq!(screen.shelf_capacity(), 10);
        for bottle in 0..8 {
            screen.handle_panel_drop(PanelItem::Bottle(bottle), Some(shelf_point), None, 0.0);
        }
        for solid in 0..2 {
            screen.handle_panel_drop(PanelItem::Solid(solid), Some(shelf_point), None, 0.0);
        }
        assert_eq!(screen.shelf.len(), 10);
        screen.handle_panel_drop(PanelItem::Solid(2), Some(shelf_point), None, 0.0);
        assert_eq!(screen.shelf.len(), 10);
        assert!(screen.message.as_deref().unwrap().contains("full"));

        screen.shelf_rows = 3;
        assert_eq!(screen.shelf_capacity(), 15);
        for solid in 2..6 {
            screen.handle_panel_drop(PanelItem::Solid(solid), Some(shelf_point), None, 0.0);
        }
        screen.handle_panel_drop(PanelItem::Glassware(0), Some(shelf_point), None, 0.0);
        assert_eq!(screen.shelf.len(), 15);
        screen.handle_panel_drop(PanelItem::StirBar, Some(shelf_point), None, 0.0);
        assert_eq!(screen.shelf.len(), 15);

        // With the shelf tucked away it accepts no drops and the layout uses
        // the larger focus viewport.
        screen.shelf_open = false;
        assert!(!screen.point_on_shelf(shelf_point));
        assert_eq!(screen.shelf_slot_at(shelf_point), None);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(936.0, 650.0));
        let normal = SceneLayout::new(rect);
        let focus = SceneLayout::with_view(rect, 60.0, 150.0, 880.0, 570.0);
        assert!(focus.scale > normal.scale);

        // Heater and Stir only act on the active vessel seated on the plate.
        let (mut lab, _) = bootstrap_sandbox();
        add_glass(&mut lab, 0); // first vessel auto-places on the heater plate
        add_glass(&mut lab, 1); // second vessel sits beside it, not on the plate
        assert!(!lab.active_vessel_on_heater());
        lab.handle_press(&lab.data.clone().unwrap(), FLAME_KNOB);
        assert!(!lab.heater_hold);
        assert!(lab.message.as_deref().unwrap().contains("heater plate"));
        lab.handle_press(&lab.data.clone().unwrap(), STIR_BUTTON);
        assert!(!lab.stirring);
        assert!(lab.message.as_deref().unwrap().contains("heater plate"));

        let data = lab.data.clone().unwrap();
        lab.select_vessel(0);
        assert!(lab.active_vessel_on_heater());
        lab.handle_press(&data, FLAME_KNOB);
        assert!(lab.heater_hold);
        lab.heater_hold = false;
        lab.handle_press(&data, STIR_BUTTON);
        assert!(lab.stirring);
        assert!(lab.build_visual(0.0).unwrap().0.stir_on);
        lab.handle_press(&data, STIR_BUTTON);
        assert!(!lab.stirring);
    }

    #[test]
    fn glassware_removal_updates_active_vessel_and_shelf_references_and_burette_moves() {
        let (mut screen, data) = bootstrap_sandbox();
        add_glass(&mut screen, 1); // index 0: Flask 1
        add_glass(&mut screen, 1); // index 1: Flask 2
        add_glass(&mut screen, 0); // index 2: Beaker 1
        assert_eq!(screen.active_vessel, 2);
        assert!(screen.shelve_vessel(0, 0.0)); // shelf: Vessel(0)
        assert_eq!(screen.shelf, vec![ShelfEntry::Vessel(0)]);

        // Removing a non-active vessel shifts the active index and shelf refs.
        assert!(screen.remove_vessel(1, 0.0));
        assert_eq!(screen.vessels.len(), 2);
        assert_eq!(screen.active_vessel, 1);
        assert_eq!(screen.active_slot().unwrap().label, "Beaker 1");
        assert_eq!(screen.shelf, vec![ShelfEntry::Vessel(0)]);

        // Removing the active vessel while the only remaining one is shelved
        // leaves no active vessel on the bench; restoring brings one back.
        assert!(screen.remove_vessel(1, 0.0));
        assert_eq!(screen.vessels.len(), 1);
        assert!(screen.vessels[0].shelved);
        assert!(screen.active_slot().is_none());
        assert!(!screen.build_visual(0.0).unwrap().0.vessel_visible);
        screen.handle_tap(&data, PressTarget::Shelf(0), 0.0);
        assert_eq!(screen.active_vessel, 0);
        assert!(screen.active_slot().is_some());
        assert!(screen.vessels[0].label.starts_with("Flask"));

        // Dropping the last vessel on Waste leaves a completely clean bench.
        assert!(screen.remove_vessel(0, 0.0));
        assert!(screen.vessels.is_empty());
        assert!(screen.shelf.is_empty());
        assert!(!screen.build_visual(0.0).unwrap().0.vessel_visible);

        // Burette deploys at a dropped x position, is draggable from its
        // stand/tube, and keeps its stopcock controls translated with it.
        let (mut lab, _) = bootstrap_sandbox();
        lab.handle_panel_drop(
            PanelItem::Burette,
            Some(DPoint::new(600.0, 300.0)),
            None,
            0.0,
        );
        assert!(lab.burette_deployed);
        assert!((lab.burette_offset.x - (600.0 - BURETTE_X)).abs() < 1.0e-6);
        assert_eq!(lab.burette_offset.y, 0.0);
        assert_eq!(
            lab.burette_tip(),
            DPoint::new(BURETTE_TIP.x + lab.burette_offset.x, BURETTE_TIP.y)
        );
        let body = DPoint::new(140.0 + lab.burette_offset.x, 400.0);
        assert!(lab.burette_body_hit(body));
        lab.handle_press(&lab.data.clone().unwrap(), body);
        assert!(lab.drag_burette.is_some());
        assert!(lab.burette_drag.is_none());
        lab.drag_burette = None;
        let handle = lab.burette_stopcock_handle();
        lab.handle_press(&lab.data.clone().unwrap(), handle);
        assert!(lab.burette_drag.is_some());
        assert!(lab.drag_burette.is_none());
        assert_eq!(
            lab.burette_drag.unwrap().pivot,
            lab.burette_stopcock_pivot()
        );
        lab.burette_drag = None;
        let loaded_zone = lab.burette_load_zone();
        assert!(point_in_rect(
            DPoint::new(
                (loaded_zone.0 + loaded_zone.2) * 0.5,
                (loaded_zone.1 + loaded_zone.3) * 0.5
            ),
            loaded_zone
        ));
        // Clamp keeps the burette inside the visible bench.
        let clamped = lab.clamp_burette_offset(DPoint::new(5000.0, -500.0));
        assert!(clamped.x <= 750.0 && clamped.y >= -20.0);
    }

    #[test]
    fn thought_bubble_zoom_layout_enlarges_active_glassware_and_probe() {
        let (mut screen, _) = bootstrap_sandbox();
        add_glass(&mut screen, 1);
        let scene = Rect::from_min_size(pos2(0.0, 0.0), vec2(928.0, 650.0));
        let normal = SceneLayout::new(scene);
        // Gallery left below the readout box in zoom mode.
        let gallery = Rect::from_min_size(pos2(4.0, 190.0), vec2(920.0, 470.0));
        let zoom = screen.zoom_layout(gallery);
        assert!(
            zoom.scale > normal.scale * 1.2,
            "zoom scale {} should clearly exceed bench scale {}",
            zoom.scale,
            normal.scale
        );
        // The active vessel/probe must be inside the zoom viewport.
        let vessel = screen.vessel_geometry(0).unwrap();
        let screen_center = zoom.to_screen(DPoint::new(vessel.cx, vessel.bottom_y - 60.0));
        assert!(gallery.contains(screen_center));
        // With a probe attached, the viewport still includes the probe handle.
        screen.probe_attached = true;
        let zoom_probe = screen.zoom_layout(gallery);
        let handle = attached_probe_pose(vessel, screen.current_fill_fraction()).handle;
        assert!(gallery.contains(zoom_probe.to_screen(handle)));

        // The thought bubble only exists while the pH probe is on the bench
        // (attached to the active vessel), and never in zoom mode.
        screen.probe_attached = false;
        assert!(screen.thought_bubble_rect(scene).is_none());
        screen.probe_attached = true;
        let bubble = screen.thought_bubble_rect(scene).unwrap();
        assert!(scene.contains(bubble.min) && scene.contains(bubble.max));
        screen.zoom_open = true;
        assert!(screen.thought_bubble_rect(scene).is_none());

        // Deploying the burette includes it in the zoom viewport so it stays
        // reachable in zoom mode.
        screen.zoom_open = false;
        screen.probe_attached = false;
        screen.handle_panel_click(PanelItem::Burette, 0.0);
        assert!(screen.burette_deployed);
        let zoom_with_burette = screen.zoom_layout(gallery);
        let tip = screen.burette_tip();
        let handle = screen.burette_stopcock_handle();
        assert!(gallery.contains(zoom_with_burette.to_screen(tip)));
        assert!(gallery.contains(zoom_with_burette.to_screen(handle)));
        // Closing zoom restores both cabinets with fresh panel scroll state.
        let generation = screen.panel_generation;
        screen.tools_open = false;
        screen.chemicals_open = false;
        screen.zoom_open = true;
        screen.close_zoom();
        assert!(!screen.zoom_open);
        assert!(screen.tools_open && screen.chemicals_open);
        assert_eq!(screen.panel_generation, generation + 1);
    }

    #[test]
    fn probe_attaches_anywhere_inside_a_vessel_with_liquid() {
        let (mut screen, _) = bootstrap_sandbox();
        add_glass(&mut screen, 1); // Flask 1, auto-placed on the heater
        let vessel = screen.vessel_geometry(0).unwrap();
        // No water yet: probe placement is refused with an actionable message.
        let point = DPoint::new(vessel.cx, vessel.bottom_y - 30.0);
        let tip = DPoint::new(vessel.cx, vessel.top_y);
        assert!(!screen.try_attach_probe(ProbeKind::Ph, point, tip));
        assert!(!screen.probe_attached);
        assert!(screen.message.as_deref().unwrap().contains("Add water"));

        // With even a small volume of water, dropping the probe pointer
        // anywhere on the vessel attaches it (no pixel-hunting for the tip).
        assert!(screen.append_command(LabCommand::AddWater { volume_ml: 10.0 }, 0.0));
        let cursor = screen.active_timeline().unwrap().cursor();
        pump_until_solved(&mut screen, 0, cursor);
        let vessel = screen.vessel_geometry(0).unwrap();
        let point = DPoint::new(vessel.cx, vessel.bottom_y - 20.0);
        let tip = DPoint::new(vessel.cx, vessel.top_y);
        assert!(screen.try_attach_probe(ProbeKind::Ph, point, tip));
        assert!(screen.probe_attached);
        let scene = Rect::from_min_size(pos2(0.0, 0.0), vec2(928.0, 650.0));
        assert!(screen.thought_bubble_rect(scene).is_some());

        // The attached probe pose tracks the rendered liquid height style.
        let pose = attached_probe_pose(vessel, screen.current_fill_fraction());
        let surface = vessel.bottom_y
            - 9.0
            - (vessel.bottom_y - vessel.top_y - 18.0)
                * crate::bench::render::liquid_height_fraction(
                    VesselStyle::Flask,
                    screen.current_fill_fraction(),
                );
        assert!(pose.handle.y < surface);
        assert!(pose.tip.y > surface);
        assert!(pose.tip.y < vessel.bottom_y);
    }
}
