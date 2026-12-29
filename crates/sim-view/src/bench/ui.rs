//! Direct-manipulation game bench screen (M-A: vessel, tilt-to-pour, pH probe
//! and live pH curve). All physical values come from worker solver replies.

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};

use super::data::{GAME_PACK_KEY, GameData, VesselSpec, VesselStyle};
use super::protocol::{EngineInput, EngineJob, EngineScience};
use super::render::{
    BottlePose, DESIGN_HEIGHT, DESIGN_WIDTH, DPoint, ProbePose, SceneLayout, SceneVisual,
    VesselGeometry, attached_probe_pose, install_scene_pipeline, paint_scene, parked_probe_pose,
    shelf_bottle_center, wash_bottle_center,
};
use super::scene::{AccuracyBadge, QuantityInspector, QuantityView, SceneTree, build_scene_tree};
use super::session::{LabCommand, LabTimeline, initial_engine_input};
use super::worker::{ClientEvent, SolverClient};

const PANEL_WIDTH: f32 = 342.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolKind {
    Bottle(usize),
    Wash,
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
    Vessel,
    Tool(ToolKind),
    LockedBottle(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingTarget {
    Bootstrap,
    State(usize),
}

#[derive(Debug, Clone, Copy)]
struct PendingJob {
    seq: u64,
    target: PendingTarget,
}

/// Persistent game-bench screen.
pub struct BenchScreen {
    data: Option<Arc<GameData>>,
    client: Option<SolverClient>,
    setup_error: Option<String>,
    timeline: Option<LabTimeline>,
    bottle_checks: Vec<(String, Result<(), String>)>,
    results: Vec<Option<Result<EngineScience, String>>>,
    pending: Option<PendingJob>,
    next_seq: u64,
    solver_last_ms: Option<f64>,
    last_reply_s: Option<f64>,
    message: Option<String>,
    selected_inspector_id: Option<String>,
    vessel_id: String,
    probe_attached: bool,
    drag_tool: Option<ToolDrag>,
    drag_probe: Option<ProbeDrag>,
    press_target: Option<PressTarget>,
    press_pointer: Option<DPoint>,
    return_anim: Option<ReturnAnim>,
    next_step_at: Option<f64>,
}

impl std::fmt::Debug for BenchScreen {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BenchScreen")
            .field("has_timeline", &self.timeline.is_some())
            .field("pending", &self.pending)
            .finish_non_exhaustive()
    }
}

impl BenchScreen {
    /// Create the bench and start the solver worker.
    #[must_use]
    pub fn new() -> Self {
        let mut screen = Self {
            data: None,
            client: None,
            setup_error: None,
            timeline: None,
            bottle_checks: Vec::new(),
            results: Vec::new(),
            pending: None,
            next_seq: 1,
            solver_last_ms: None,
            last_reply_s: None,
            message: None,
            selected_inspector_id: None,
            vessel_id: String::new(),
            probe_attached: false,
            drag_tool: None,
            drag_probe: None,
            press_target: None,
            press_pointer: None,
            return_anim: None,
            next_step_at: None,
        };
        match GameData::load_embedded() {
            Ok(data) => {
                screen.vessel_id = data.initial_vessel.clone();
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

    /// Install the wgpu paint pipeline. Call once from the eframe creation
    /// context; headless tests skip this and never execute GPU callbacks.
    pub fn install_renderer(render_state: &egui_wgpu::RenderState) {
        install_scene_pipeline(render_state);
    }

    fn submit_bootstrap(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let input = match initial_engine_input(data) {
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
            PendingTarget::State(index) => {
                if let Some(slot) = self.results.get_mut(index) {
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
                    self.last_reply_s = Some(now_s);
                    match pending.target {
                        PendingTarget::Bootstrap => self.finish_bootstrap(*reply),
                        PendingTarget::State(index) => {
                            if let Some(slot) = self.results.get_mut(index) {
                                *slot = Some(reply.result);
                            }
                        }
                    }
                }
                ClientEvent::TransportError(error) => {
                    self.message = Some(error.clone());
                    if let Some(pending) = self.pending.take() {
                        match pending.target {
                            PendingTarget::Bootstrap => self.setup_error = Some(error),
                            PendingTarget::State(index) => {
                                if let Some(slot) = self.results.get_mut(index) {
                                    *slot = Some(Err(error));
                                }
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
        match LabTimeline::new(Arc::clone(data), reply.bottle_checks.clone()) {
            Ok(timeline) => {
                self.bottle_checks = reply.bottle_checks;
                self.timeline = Some(timeline);
                self.results = vec![Some(reply.result)];
                if let Some(Err(error)) = self.results.first().and_then(Option::as_ref) {
                    self.message = Some(error.clone());
                }
            }
            Err(error) => self.setup_error = Some(error),
        }
    }

    fn append_command(&mut self, command: LabCommand, now_s: f64) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let Some(timeline) = self.timeline.as_mut() else {
            return false;
        };
        if let Err(error) = timeline.append(command) {
            self.message = Some(error);
            return false;
        }
        let cursor = timeline.cursor();
        self.results.truncate(timeline.len());
        self.results.push(None);
        self.return_anim = None;
        self.message = None;
        self.request_state(cursor);
        let _ = now_s;
        true
    }

    fn request_state(&mut self, index: usize) {
        if self.pending.is_some() {
            return;
        }
        let input = self
            .timeline
            .as_ref()
            .and_then(|timeline| timeline.input_at(index))
            .cloned();
        let Some(input) = input else {
            return;
        };
        self.submit_job(PendingTarget::State(index), input, false);
    }

    fn reset_bench(&mut self) {
        let Some(data) = self.data.clone() else {
            return;
        };
        self.pending = None;
        self.drag_tool = None;
        self.drag_probe = None;
        self.press_target = None;
        self.press_pointer = None;
        self.return_anim = None;
        self.next_step_at = None;
        self.probe_attached = false;
        self.vessel_id = data.initial_vessel.clone();
        self.message = None;
        self.selected_inspector_id = None;
        match LabTimeline::new(data, self.bottle_checks.clone()) {
            Ok(timeline) => {
                self.timeline = Some(timeline);
                self.results = vec![None];
                self.request_state(0);
            }
            Err(error) => self.message = Some(error),
        }
    }

    fn latest_science(&self) -> Option<&EngineScience> {
        let timeline = self.timeline.as_ref()?;
        let cursor = timeline.cursor();
        for index in (0..=cursor).rev() {
            if let Some(Some(Ok(science))) = self.results.get(index) {
                return Some(science);
            }
        }
        None
    }

    fn latest_result(&self) -> Option<&Result<EngineScience, String>> {
        let timeline = self.timeline.as_ref()?;
        let cursor = timeline.cursor();
        for index in (0..=cursor).rev() {
            if let Some(result) = self.results.get(index).and_then(Option::as_ref) {
                return Some(result);
            }
        }
        None
    }

    fn current_vessel_spec(&self) -> Option<&VesselSpec> {
        let data = self.data.as_ref()?;
        data.vessel(&self.vessel_id)
            .or_else(|| data.vessel(&data.initial_vessel))
    }

    fn current_fill_fraction(&self) -> f32 {
        let (Some(data), Some(vessel)) = (self.data.as_ref(), self.current_vessel_spec()) else {
            return 0.0;
        };
        let volume = self
            .timeline
            .as_ref()
            .map_or(data.initial_fill_ml, LabTimeline::dispensed_ml);
        (volume / vessel.capacity_ml).clamp(0.0, 1.0) as f32
    }

    fn scene_tree(&self) -> Option<SceneTree> {
        let data = self.data.as_ref()?;
        let timeline = self.timeline.as_ref()?;
        Some(build_scene_tree(
            data,
            timeline,
            self.latest_science(),
            self.probe_attached,
        ))
    }

    fn inspect(&mut self, id: &str) {
        self.selected_inspector_id = Some(id.to_owned());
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

    fn remaining_for_kind(&self, kind: ToolKind) -> f64 {
        let Some(timeline) = self.timeline.as_ref() else {
            return 0.0;
        };
        match kind {
            ToolKind::Bottle(index) => self
                .data
                .as_ref()
                .and_then(|data| data.bottles.get(index))
                .map_or(0.0, |bottle| timeline.remaining_bottle_ml(&bottle.id)),
            ToolKind::Wash => timeline.remaining_water_ml(),
        }
    }

    fn tool_shelf_center(&self, kind: ToolKind) -> DPoint {
        match kind {
            ToolKind::Bottle(index) => shelf_bottle_center(index),
            ToolKind::Wash => wash_bottle_center(),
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
        None
    }

    fn probe_handle_position(&self) -> DPoint {
        if self.probe_attached
            && let Some(vessel) = self.current_vessel_spec()
        {
            return attached_probe_pose(
                VesselGeometry::from_spec(vessel),
                self.current_fill_fraction(),
            )
            .handle;
        }
        parked_probe_pose().handle
    }

    fn tip_inside_liquid(&self, tip: DPoint) -> bool {
        let Some(spec) = self.current_vessel_spec() else {
            return false;
        };
        let vessel = VesselGeometry::from_spec(spec);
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

    fn cycle_vessel(&mut self) {
        let Some(data) = self.data.as_ref() else {
            return;
        };
        let current_index = data
            .vessels
            .iter()
            .position(|vessel| vessel.id == self.vessel_id)
            .unwrap_or(0);
        let next = &data.vessels[(current_index + 1) % data.vessels.len()];
        let volume = self
            .timeline
            .as_ref()
            .map_or(data.initial_fill_ml, LabTimeline::dispensed_ml);
        if volume > next.capacity_ml {
            self.message = Some(format!(
                "{} cannot hold the tracked liquid volume; choose a larger vessel.",
                next.label
            ));
            return;
        }
        self.vessel_id = next.id.clone();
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

        let vessel_spec_for_drag = self.current_vessel_spec().cloned();
        if let Some(drag) = self.drag_tool.as_mut() {
            if let Some(pointer) = pointer {
                let distance_from_press = ((pointer.x - drag.press_pointer.x).powi(2)
                    + (pointer.y - drag.press_pointer.y).powi(2))
                .sqrt();
                if distance_from_press > 8.0 {
                    drag.moved = true;
                }
                let vessel_spec = vessel_spec_for_drag
                    .clone()
                    .unwrap_or_else(|| data.vessels[0].clone());
                let vessel = VesselGeometry::from_spec(&vessel_spec);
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
                    drag.center = DPoint::new(pivot.x - offset_y * sin, pivot.y + offset_y * cos);
                    drag.angle_deg = signed;
                    drag.tilt_deg = magnitude;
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
                        self.probe_attached = self.tip_inside_liquid(drag.tip);
                        if !self.probe_attached {
                            self.message = Some(
                                "Move the probe tip down into the liquid to take a reading."
                                    .to_owned(),
                            );
                        }
                    } else {
                        self.probe_attached = drag.was_attached;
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
                    self.handle_tap(&data, target);
                }
            }
            self.press_pointer = None;
        }
    }

    fn handle_press(&mut self, data: &GameData, pointer: DPoint) {
        self.press_target = None;
        self.press_pointer = Some(pointer);
        let probe_handle = self.probe_handle_position();
        if (pointer.x - probe_handle.x).powi(2) + (pointer.y - probe_handle.y).powi(2)
            <= 32.0 * 32.0
        {
            self.drag_probe = Some(ProbeDrag {
                grab_offset: DPoint::new(probe_handle.x - pointer.x, probe_handle.y - pointer.y),
                press_pointer: pointer,
                moved: false,
                was_attached: self.probe_attached,
                handle: probe_handle,
                tip: DPoint::new(probe_handle.x, probe_handle.y + 94.0),
            });
            self.probe_attached = false;
            return;
        }
        if (718.0..=980.0).contains(&pointer.x) && (248.0..=352.0).contains(&pointer.y) {
            self.press_target = Some(PressTarget::Meter);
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
            let index = match kind {
                ToolKind::Bottle(index) => index,
                ToolKind::Wash => usize::MAX,
            };
            let locked = index != usize::MAX
                && self
                    .timeline
                    .as_ref()
                    .and_then(|timeline| timeline.bottles().get(index))
                    .is_some_and(|status| !status.is_unlocked());
            if locked {
                self.press_target = Some(PressTarget::LockedBottle(index));
                return;
            }
            if self.remaining_for_kind(kind) <= 0.05 {
                self.press_target = Some(PressTarget::Tool(kind));
                self.message = Some("This tool is empty. Rewind or reset the bench.".to_owned());
                return;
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
        if let Some(spec) = self.current_vessel_spec() {
            let vessel = VesselGeometry::from_spec(spec);
            let half = vessel.half_width + 16.0;
            if (pointer.x - vessel.cx).abs() <= half
                && pointer.y >= vessel.top_y - 26.0
                && pointer.y <= vessel.bottom_y + 28.0
            {
                self.press_target = Some(PressTarget::Vessel);
            }
        }
        let _ = data;
    }

    fn release_tool(&mut self, now_s: f64) {
        let Some(drag) = self.drag_tool.take() else {
            return;
        };
        self.next_step_at = None;
        if !drag.docked {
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

    fn handle_tap(&mut self, _data: &GameData, target: PressTarget) {
        match target {
            PressTarget::Meter => self.open_quantity("ph_reading"),
            PressTarget::Vessel => self.cycle_vessel(),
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
            PressTarget::LockedBottle(index) => {
                let found = self.data.as_ref().and_then(|data| {
                    data.bottles.get(index).map(|bottle| {
                        let reason = self
                            .timeline
                            .as_ref()
                            .and_then(|timeline| timeline.bottle_status(&bottle.id))
                            .and_then(|status| status.locked_reason.clone());
                        (bottle.id.clone(), bottle.label.clone(), reason)
                    })
                });
                if let Some((bottle_id, label, reason)) = found {
                    self.inspect(&format!("bottle_label_{bottle_id}"));
                    if let Some(reason) = reason {
                        self.message = Some(format!("{label} is locked: {reason}"));
                    }
                }
            }
        }
    }

    fn tick_flow(&mut self, now_s: f64) {
        if self.pending.is_some() || self.timeline.is_none() {
            return;
        }
        let Some(data) = self.data.clone() else {
            return;
        };
        let Some(drag) = self.drag_tool.as_ref() else {
            self.next_step_at = None;
            return;
        };
        if !drag.docked {
            self.next_step_at = None;
            return;
        }
        let flow = match drag.kind {
            ToolKind::Bottle(_) => data.bottle_flow_ml_per_s(f64::from(drag.tilt_deg)),
            ToolKind::Wash => data.water_flow_ml_per_s(f64::from(drag.tilt_deg)),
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
        };
        if let Some(command) = command {
            let _ = self.append_command(command, now_s);
        }
    }

    fn build_visual(&self, now_s: f64) -> Option<(SceneVisual, &VesselSpec)> {
        let data = self.data.as_ref()?;
        let spec = self.current_vessel_spec()?;
        let vessel = VesselGeometry::from_spec(spec);
        let fill_fraction = self.current_fill_fraction();
        let return_eased = self
            .return_anim
            .as_ref()
            .map(|animation| data.sim.ease((now_s - animation.started_s).max(0.0)));
        let mut bottles = Vec::with_capacity(data.bottles.len() + 1);
        for (index, bottle) in data.bottles.iter().enumerate() {
            let shelf_center = shelf_bottle_center(index);
            let status = self
                .timeline
                .as_ref()
                .and_then(|timeline| timeline.bottle_status(&bottle.id));
            let locked = status.is_some_and(|status| !status.is_unlocked());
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
                fill_fraction: if locked { 0.85 } else { fill_fraction },
                locked,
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
            cap: super::data::RgbColour {
                r: 86,
                g: 154,
                b: 224,
            },
            fill_fraction: wash_fill,
            locked: false,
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

        let probe = if let Some(drag) = self.drag_probe.as_ref() {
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
        let highlight = self.drag_tool.as_ref().is_some_and(|drag| drag.docked);
        let ripple = self
            .last_reply_s
            .map(|time| {
                let elapsed = (now_s - time).max(0.0);
                (1.0 - elapsed / (f64::from(data.sim.transition_ms) / 1000.0)).clamp(0.0, 1.0)
                    as f32
            })
            .unwrap_or(0.0);
        Some((
            SceneVisual {
                vessel,
                fill_fraction,
                ripple,
                vessel_highlight: highlight,
                bottles,
                probe,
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
            || self.return_anim.is_some()
        {
            ui.ctx().request_repaint();
        }
    }

    fn show_scene(&mut self, ui: &mut Ui, size: Vec2, now_s: f64) {
        let (rect, _response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let layout = SceneLayout::new(rect);
        self.update_pointer(ui, &layout, now_s);
        self.tick_flow(now_s);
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

        // Bottle labels and scripted badges. The dragged/returning tool uses
        // its animated pose; all others use the shelf.
        for (index, bottle) in data.bottles.iter().enumerate() {
            let Some(pose) = visual.bottles.get(index) else {
                continue;
            };
            let screen = layout.to_screen(pose.center);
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
        // Wash bottle label.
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

        // Vessel scale ticks and live volume label.
        let vessel = visual.vessel;
        let tick_font = FontId::monospace((8.5 * scale).max(7.0));
        for index in 1..=5 {
            let value = spec.capacity_ml as f32 * index as f32 / 5.0;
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
        // Vessel hint.
        let hint_pos = layout.to_screen(DPoint::new(vessel.cx, vessel.bottom_y + 30.0));
        paint_text_centered(
            &painter,
            hint_pos,
            &format!("{} · tap to swap vessel", spec.label),
            FontId::proportional((10.5 * scale).max(7.5)),
            Color32::from_rgba_unmultiplied(198, 214, 228, 190),
        );

        // pH meter face.
        let meter_center = layout.to_screen(DPoint::new(849.0, 290.0));
        let value_font = FontId::monospace((30.0 * scale).max(15.0));
        match self.latest_result() {
            Some(Ok(science)) if self.probe_attached => {
                if let Some(ph) = science.ph {
                    painter.text(
                        layout.to_screen(DPoint::new(736.0, 266.0)),
                        Align2::LEFT_TOP,
                        "pH",
                        FontId::proportional((12.0 * scale).max(8.0)),
                        Color32::from_rgb(124, 189, 213),
                    );
                    painter.text(
                        meter_center + vec2(-10.0 * scale, 4.0 * scale),
                        Align2::CENTER_CENTER,
                        format!("{ph:.3}"),
                        value_font,
                        Color32::from_rgb(183, 248, 222),
                    );
                    let badge = AccuracyBadge::from_engine(&science.accuracy);
                    paint_badge_center(
                        &painter,
                        layout.to_screen(DPoint::new(905.0, 334.0)),
                        badge,
                        scale,
                    );
                } else {
                    paint_text_centered(
                        &painter,
                        meter_center,
                        "pH unavailable",
                        FontId::proportional((15.0 * scale).max(10.0)),
                        Color32::from_rgb(238, 170, 120),
                    );
                }
            }
            Some(Err(_)) => {
                paint_text_centered(
                    &painter,
                    meter_center,
                    "Engine error",
                    FontId::proportional((15.0 * scale).max(10.0)),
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
                    FontId::proportional((15.0 * scale).max(10.0)),
                    Color32::from_rgb(173, 202, 213),
                );
            }
        }

        // Help strip in the lower-left of the scene.
        let help_x = layout.to_screen(DPoint::new(28.0, 190.0)).x;
        let help_y = layout.to_screen(DPoint::new(28.0, 190.0)).y;
        let help_font = FontId::proportional((10.5 * scale).max(7.5));
        for (index, line) in [
            "Drag a bottle over the vessel,",
            "then swing in an arc to tilt.",
            "Drag the pH probe into the liquid.",
        ]
        .iter()
        .enumerate()
        {
            painter.text(
                pos2(help_x, help_y + index as f32 * 15.0 * scale.max(0.8)),
                Align2::LEFT_TOP,
                *line,
                help_font.clone(),
                Color32::from_rgba_unmultiplied(181, 197, 211, 190),
            );
        }
    }

    fn show_panel(&mut self, ui: &mut Ui, _now_s: f64) {
        let Some(data) = self.data.clone() else {
            return;
        };
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Bench").strong());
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
        ui.add_space(4.0);

        let tree = self.scene_tree();
        ui.horizontal_wrapped(|ui| {
            self.readout_button(ui, tree.as_ref(), "ph_reading", "pH probe");
            self.readout_button(ui, tree.as_ref(), "dispensed_volume", "Volume");
        });
        if !self.probe_attached {
            ui.small("Drag the pH probe by its round handle into the liquid.");
        }

        ui.add_space(6.0);
        self.draw_ph_graph(ui, &data, tree.as_ref());
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            let idle = self.pending.is_none() && self.timeline.is_some();
            let can_rewind = idle
                && self
                    .timeline
                    .as_ref()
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
            let can_forward = idle && self.timeline.as_ref().is_some_and(LabTimeline::can_forward);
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
            egui::Frame::new()
                .fill(Color32::from_rgb(61, 42, 33))
                .stroke(Stroke::new(1.0, Color32::from_rgb(160, 97, 62)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.colored_label(Color32::from_rgb(255, 203, 160), message);
                });
            ui.add_space(4.0);
        }

        self.show_inspector(ui, tree.as_ref());
        ui.add_space(8.0);
        ui.separator();
        ui.small("Pour gesture: drag a bottle to the vessel mouth; the bottle docks upright. Swing the pointer sideways/around the rim to tilt. Flow follows the game tilt curve. Release to stop.");
        ui.small("The pH curve plots solver results only. Axis ticks are chart markings; the current pH carries the solver accuracy badge.");
    }

    fn rewind(&mut self) {
        self.cancel_gestures();
        let Some(timeline) = self.timeline.as_mut() else {
            return;
        };
        if timeline.rewind_one() {
            let cursor = timeline.cursor();
            self.after_cursor_move(cursor);
        }
    }

    fn redo(&mut self) {
        self.cancel_gestures();
        let Some(timeline) = self.timeline.as_mut() else {
            return;
        };
        if timeline.forward_one() {
            let cursor = timeline.cursor();
            self.after_cursor_move(cursor);
        }
    }

    fn after_cursor_move(&mut self, cursor: usize) {
        self.message = None;
        let cached = self.results.get(cursor).is_some_and(Option::is_some);
        if !cached {
            self.request_state(cursor);
        }
    }

    fn cancel_gestures(&mut self) {
        self.drag_tool = None;
        self.drag_probe = None;
        self.press_target = None;
        self.return_anim = None;
        self.next_step_at = None;
    }

    fn readout_button(&mut self, ui: &mut Ui, tree: Option<&SceneTree>, id: &str, title: &str) {
        let Some(quantity) = tree.and_then(|tree| tree.number(id)) else {
            if id == "ph_reading" {
                ui.add_enabled(false, egui::Button::new("pH —"));
            }
            return;
        };
        let label = format!("{title}: {}", quantity.value_with_unit());
        if ui
            .button(RichText::new(label).monospace())
            .on_hover_text("Tap to open the inspector")
            .clicked()
        {
            self.inspect(id);
        }
        paint_badge_inline(ui, quantity.accuracy);
    }

    fn draw_ph_graph(&mut self, ui: &mut Ui, data: &GameData, tree: Option<&SceneTree>) {
        let Some(timeline) = self.timeline.as_ref() else {
            return;
        };
        let cursor = timeline.cursor();
        let mut points: Vec<(f64, f64)> = Vec::new();
        for index in 0..=cursor {
            let Some(Some(Ok(science))) = self.results.get(index) else {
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
}

impl Default for BenchScreen {
    fn default() -> Self {
        Self::new()
    }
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

    #[test]
    fn headless_scene_probe_is_honest() {
        assert!(headless_scene_probe());
    }
}
