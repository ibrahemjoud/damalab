//! Custom wgpu painter for the vessel, liquid and bench tools.
//!
//! Geometry is generated in a resolution-independent design space and then
//! projected into the egui paint-callback rectangle. A future 3D renderer can
//! consume the same `SceneVisual`/solver state without changing session or
//! chemistry code.

use std::sync::Mutex;

use egui::{Rect, pos2, vec2};
use egui_wgpu::wgpu;
use egui_wgpu::wgpu::util::DeviceExt as _;

use super::data::{RgbColour, VesselSpec, VesselStyle};

/// Design-space width.
pub const DESIGN_WIDTH: f32 = 1000.0;
/// Design-space height.
pub const DESIGN_HEIGHT: f32 = 720.0;

/// pH meter screen rectangle (x0, y0, x1, y1) in design coordinates.
pub const METER_RECT: (f32, f32, f32, f32) = (720.0, 178.0, 990.0, 252.0);
/// Burette tube x coordinate.
pub const BURETTE_X: f32 = 345.0;
/// Burette tip y coordinate (drop start).
pub const BURETTE_TIP: DPoint = DPoint::new(345.0, 338.0);
/// Burette stopcock pivot.
pub const STOPCOCK_PIVOT: DPoint = DPoint::new(350.0, 318.0);
/// Burette stopcock handle centre.
pub const STOPCOCK_HANDLE: DPoint = DPoint::new(350.0, 286.0);
/// Region where releasing a dragged bottle over the burette loads it.
pub const BURETTE_LOAD_ZONE: (f32, f32, f32, f32) = (305.0, 175.0, 395.0, 340.0);
/// Hotplate flame control centre.
pub const FLAME_KNOB: DPoint = DPoint::new(330.0, 686.0);
/// Stirrer toggle centre.
pub const STIR_BUTTON: DPoint = DPoint::new(430.0, 686.0);
/// CO2 valve press-and-hold centre.
pub const GAS_VALVE_CENTER: DPoint = DPoint::new(928.0, 558.0);
/// Waste bin rectangle (x0, y0, x1, y1).
pub const WASTE_RECT: (f32, f32, f32, f32) = (882.0, 648.0, 986.0, 710.0);
/// Balance pan centre.
pub const BALANCE_PAN: DPoint = DPoint::new(138.0, 614.0);

/// Design-space point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DPoint {
    /// X coordinate.
    pub x: f32,
    /// Y coordinate (downwards).
    pub y: f32,
}

impl DPoint {
    /// Construct a point.
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Maps design coordinates to screen and paint-callback space.
#[derive(Debug, Clone, Copy)]
pub struct SceneLayout {
    /// Screen rectangle assigned to the scene.
    pub rect: Rect,
    /// Uniform scale from design units to points.
    pub scale: f32,
    /// Offset of the design canvas inside the scene rectangle.
    pub offset: egui::Vec2,
}

impl SceneLayout {
    /// Fit the 1000x720 design canvas inside `rect`.
    #[must_use]
    pub fn new(rect: Rect) -> Self {
        let scale = (rect.width() / DESIGN_WIDTH)
            .min(rect.height() / DESIGN_HEIGHT)
            .max(0.01);
        let used = vec2(DESIGN_WIDTH * scale, DESIGN_HEIGHT * scale);
        let offset = vec2(
            (rect.width() - used.x) * 0.5,
            (rect.height() - used.y) * 0.5,
        );
        Self {
            rect,
            scale,
            offset,
        }
    }

    /// Design point to screen point.
    #[must_use]
    pub fn to_screen(&self, point: DPoint) -> egui::Pos2 {
        pos2(
            self.rect.min.x + self.offset.x + point.x * self.scale,
            self.rect.min.y + self.offset.y + point.y * self.scale,
        )
    }

    /// Screen point to design point.
    #[must_use]
    pub fn to_design(&self, point: egui::Pos2) -> DPoint {
        DPoint::new(
            (point.x - self.rect.min.x - self.offset.x) / self.scale,
            (point.y - self.rect.min.y - self.offset.y) / self.scale,
        )
    }

    /// Design point to normalized callback coordinates (0..1, y down).
    #[must_use]
    pub fn to_normalized(&self, point: DPoint) -> [f32; 2] {
        let x = (self.offset.x + point.x * self.scale) / self.rect.width().max(1.0);
        let y = (self.offset.y + point.y * self.scale) / self.rect.height().max(1.0);
        [x, y]
    }
}

/// Vessel geometry in design coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VesselGeometry {
    /// Centre x.
    pub cx: f32,
    /// Bottom y.
    pub bottom_y: f32,
    /// Top rim y.
    pub top_y: f32,
    /// Half width at the widest point.
    pub half_width: f32,
    /// Style.
    pub style: VesselStyle,
}

impl VesselGeometry {
    /// Build geometry from vessel metadata at the default bench position.
    #[must_use]
    pub fn from_spec(spec: &VesselSpec) -> Self {
        Self::from_spec_at(spec, 480.0, 652.0)
    }

    /// Build geometry from vessel metadata at an explicit design-space position.
    #[must_use]
    pub fn from_spec_at(spec: &VesselSpec, cx: f32, bottom_y: f32) -> Self {
        let height = spec.height_ratio * DESIGN_HEIGHT;
        let bottom_y = if bottom_y.is_finite() {
            bottom_y
        } else {
            652.0
        };
        let cx = if cx.is_finite() { cx } else { 480.0 };
        Self {
            cx,
            bottom_y,
            top_y: bottom_y - height,
            half_width: spec.width_ratio * DESIGN_WIDTH * 0.5,
            style: spec.style,
        }
    }

    /// Inner liquid half-width at normalized height `t` (0 bottom, 1 top).
    #[must_use]
    pub fn inner_half_width_at(&self, t: f32) -> f32 {
        let inner_max = (self.half_width - 9.0).max(12.0);
        match self.style {
            VesselStyle::Beaker => inner_max,
            VesselStyle::Flask => {
                let neck = inner_max * 0.38;
                let shoulder = 0.76;
                if t <= shoulder {
                    inner_max + (neck - inner_max) * (t / shoulder)
                } else {
                    neck
                }
            }
        }
    }
}

/// Bottle pose in the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct BottlePose {
    /// Design-space centre.
    pub center: DPoint,
    /// Clockwise rotation in degrees.
    pub angle_deg: f32,
    /// Cap colour (cosmetic).
    pub cap: RgbColour,
    /// Remaining fraction 0..1.
    pub fill_fraction: f32,
    /// Locked by the engine.
    pub locked: bool,
    /// Not available in the current challenge (presentation only).
    pub unavailable: bool,
    /// Wash bottle (rather than reagent bottle).
    pub wash: bool,
    /// Draw a soft shadow (on shelf).
    pub shadow: bool,
}

/// pH probe pose.
#[derive(Debug, Clone, PartialEq)]
pub struct ProbePose {
    /// Handle centre.
    pub handle: DPoint,
    /// Probe tip.
    pub tip: DPoint,
    /// Tip is immersed.
    pub in_solution: bool,
    /// Draw the wire to the meter.
    pub wire: bool,
}

/// One computed precipitate particle in design space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParticlePose {
    /// Design-space centre.
    pub center: DPoint,
    /// Radius in design units.
    pub radius: f32,
    /// Illustrative particle colour.
    pub colour: RgbColour,
}

/// One computed-gas-driven bubble in design space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BubblePose {
    /// Design-space centre.
    pub center: DPoint,
    /// Radius in design units.
    pub radius: f32,
}

/// One falling burette drop.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropPose {
    /// Design-space x coordinate.
    pub x: f32,
    /// Design-space y coordinate.
    pub y: f32,
    /// Illustrative drop colour.
    pub colour: RgbColour,
}

/// A pipette being dragged by the player.
#[derive(Debug, Clone, PartialEq)]
pub struct PipetteDragVisual {
    /// Design-space centre.
    pub center: DPoint,
    /// Rotation in degrees.
    pub angle_deg: f32,
    /// Filled reagent tint, when loaded.
    pub colour: Option<RgbColour>,
}

/// Appearance of a non-active bench vessel (for example an empty or prepared
/// flask) drawn alongside the active vessel.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtraVesselVisual {
    /// Display label for the vessel.
    pub label: String,
    /// Geometry at its current bench position.
    pub vessel: VesselGeometry,
    /// Fill fraction 0..1.
    pub fill_fraction: f32,
    /// Illustrative liquid colour.
    pub liquid_colour: RgbColour,
    /// Liquid alpha.
    pub liquid_alpha: f32,
    /// Optional thermal glass tint.
    pub glass_tint: Option<RgbColour>,
    /// Computed precipitate particles, when present.
    pub particles: Vec<ParticlePose>,
    /// Whether a solver result with solvent water is available for this vessel.
    pub computed: bool,
}

/// Everything the 2D painter needs. No chemistry values are stored here; the
/// caller converts solver outputs into visual properties.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneVisual {
    /// Active vessel geometry.
    pub vessel: VesselGeometry,
    /// Fill fraction 0..1 (clamped by painter).
    pub fill_fraction: f32,
    /// Cosmetic surface ripple strength 0..1.
    pub ripple: f32,
    /// Vessel highlight (drag target).
    pub vessel_highlight: bool,
    /// Reagent and wash bottle poses.
    pub bottles: Vec<BottlePose>,
    /// pH probe.
    pub probe: ProbePose,
    /// Thermometer pose.
    pub thermometer: ProbePose,
    /// Illustrative liquid colour from the effect module.
    pub liquid_colour: RgbColour,
    /// Liquid tint alpha.
    pub liquid_alpha: f32,
    /// Optional thermal glass tint.
    pub glass_tint: Option<RgbColour>,
    /// Computed precipitate particles (empty when no solid).
    pub particles: Vec<ParticlePose>,
    /// Computed-gas-driven bubbles.
    pub bubbles: Vec<BubblePose>,
    /// Cosmetic stirrer state.
    pub stir_on: bool,
    /// Heater glow strength 0..1.
    pub heater_glow: f32,
    /// Burette stopcock angle in degrees.
    pub burette_angle_deg: f32,
    /// Burette fill fraction.
    pub burette_fill: f32,
    /// Burette fluid tint.
    pub burette_colour: Option<RgbColour>,
    /// Falling drops.
    pub drops: Vec<DropPose>,
    /// Filled pipette slots.
    pub pipette_fills: Vec<Option<RgbColour>>,
    /// Dragged pipette, if any.
    pub dragged_pipette: Option<PipetteDragVisual>,
    /// Solid colours for jars.
    pub solid_colours: Vec<RgbColour>,
    /// Heap currently on the balance pan.
    pub carried_heap: Option<RgbColour>,
    /// CO2 valve currently held.
    pub gas_valve_active: bool,
    /// Flame control currently held.
    pub heater_active: bool,
    /// Stirrer button toggled.
    pub stirrer_active: bool,
    /// Non-active vessels drawn alongside the active vessel.
    pub extra_vessels: Vec<ExtraVesselVisual>,
    /// Cosmetic animation time in seconds.
    pub time_s: f32,
}

/// Shelf centre for a bottle index.
#[must_use]
pub fn shelf_bottle_center(index: usize) -> DPoint {
    DPoint::new(72.0 + index as f32 * 104.0, 78.0)
}

/// Shelf centre for the wash bottle.
#[must_use]
pub fn wash_bottle_center() -> DPoint {
    DPoint::new(925.0, 78.0)
}

/// Parked pH probe pose.
#[must_use]
pub fn parked_probe_pose() -> ProbePose {
    ProbePose {
        handle: DPoint::new(890.0, 316.0),
        tip: DPoint::new(890.0, 408.0),
        in_solution: false,
        wire: true,
    }
}

/// Parked thermometer pose.
#[must_use]
pub fn parked_thermometer_pose() -> ProbePose {
    ProbePose {
        handle: DPoint::new(950.0, 316.0),
        tip: DPoint::new(950.0, 408.0),
        in_solution: false,
        wire: false,
    }
}

/// Shelf centre for a solid jar (two rows of three).
#[must_use]
pub fn solid_jar_center(index: usize) -> DPoint {
    let column = index % 3;
    let row = index / 3;
    DPoint::new(70.0 + column as f32 * 68.0, 472.0 + row as f32 * 70.0)
}

/// Rack centre for a pipette slot.
#[must_use]
pub fn pipette_center(slot: usize) -> DPoint {
    DPoint::new(758.0 + slot as f32 * 36.0, 566.0)
}

/// Axis-aligned design hit test helper.
#[must_use]
pub fn point_in_rect(point: DPoint, rect: (f32, f32, f32, f32)) -> bool {
    point.x >= rect.0 && point.x <= rect.2 && point.y >= rect.1 && point.y <= rect.3
}

/// Attached probe pose for a vessel/fill.
#[must_use]
pub fn attached_probe_pose(vessel: VesselGeometry, fill_fraction: f32) -> ProbePose {
    let fill_fraction = fill_fraction.clamp(0.0, 1.0);
    let inner_height = (vessel.bottom_y - vessel.top_y - 18.0).max(10.0);
    let surface_y = vessel.bottom_y - 9.0 - inner_height * fill_fraction;
    let handle = DPoint::new(
        vessel.cx + vessel.half_width * 0.28,
        (surface_y - 82.0).max(vessel.top_y - 64.0),
    );
    ProbePose {
        tip: DPoint::new(
            handle.x + 12.0,
            (surface_y + 40.0).min(vessel.bottom_y - 22.0),
        ),
        handle,
        in_solution: true,
        wire: true,
    }
}

/// Visual liquid surface height fraction for a volume fraction.
///
/// Beakers are linear. Flask geometry narrows toward the neck, so the same
/// volume increment raises the level more near the top. This is illustrative
/// geometry, not a density/volume model.
#[must_use]
pub fn liquid_height_fraction(style: VesselStyle, volume_fraction: f32) -> f32 {
    let volume_fraction = volume_fraction.clamp(0.0, 1.0);
    if volume_fraction <= 0.0 {
        return 0.0;
    }
    if volume_fraction >= 1.0 {
        return 1.0;
    }
    match style {
        VesselStyle::Beaker => volume_fraction,
        VesselStyle::Flask => {
            let mut low = 0.0_f32;
            let mut high = 1.0_f32;
            for _ in 0..40 {
                let mid = 0.5 * (low + high);
                if flask_volume_fraction(mid) < volume_fraction {
                    low = mid;
                } else {
                    high = mid;
                }
            }
            0.5 * (low + high)
        }
    }
}

fn flask_volume_fraction(height_fraction: f32) -> f32 {
    let shoulder = 0.76_f32;
    let neck_ratio = 0.38_f32;
    let top = height_fraction.min(shoulder);
    // The width is linear in t: w(t) = 1 - (1-r) * t / shoulder.
    // Integral w(t)^2 dt = t - (1-r) t^2 / shoulder + (1-r)^2 t^3/(3 shoulder^2).
    let k = 1.0 - neck_ratio;
    let body =
        top - k * top * top / shoulder + k * k * top * top * top / (3.0 * shoulder * shoulder);
    let shoulder_volume = shoulder - k * shoulder + k * k * shoulder / 3.0;
    let neck_volume = neck_ratio * neck_ratio * (height_fraction - top);
    let total = shoulder_volume + neck_ratio * neck_ratio * (1.0 - shoulder);
    (body + neck_volume) / total
}

// ---------------------------------------------------------------------------
// Geometry primitives
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct DVertex {
    x: f32,
    y: f32,
    color: [f32; 4],
}

#[derive(Default)]
struct Mesh {
    vertices: Vec<DVertex>,
}

impl Mesh {
    fn push_tri(&mut self, a: DPoint, b: DPoint, c: DPoint, color: [f32; 4]) {
        self.vertices.push(DVertex {
            x: a.x,
            y: a.y,
            color,
        });
        self.vertices.push(DVertex {
            x: b.x,
            y: b.y,
            color,
        });
        self.vertices.push(DVertex {
            x: c.x,
            y: c.y,
            color,
        });
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, color: [f32; 4]) {
        let a = DPoint::new(x0, y0);
        let b = DPoint::new(x1, y0);
        let c = DPoint::new(x1, y1);
        let d = DPoint::new(x0, y1);
        self.push_tri(a, b, c, color);
        self.push_tri(a, c, d, color);
    }

    fn polygon(&mut self, points: &[DPoint], color: [f32; 4]) {
        if points.len() < 3 {
            return;
        }
        for index in 1..points.len() - 1 {
            self.push_tri(points[0], points[index], points[index + 1], color);
        }
    }

    fn circle(&mut self, center: DPoint, radius: f32, color: [f32; 4], segments: usize) {
        self.ellipse(center, radius, radius, color, segments);
    }

    fn ellipse(
        &mut self,
        center: DPoint,
        radius_x: f32,
        radius_y: f32,
        color: [f32; 4],
        segments: usize,
    ) {
        let segments = segments.max(6);
        let mut previous = DPoint::new(center.x + radius_x, center.y);
        for index in 1..=segments {
            let angle = std::f32::consts::TAU * index as f32 / segments as f32;
            let next = DPoint::new(
                center.x + radius_x * angle.cos(),
                center.y + radius_y * angle.sin(),
            );
            self.push_tri(center, previous, next, color);
            previous = next;
        }
    }

    fn line(&mut self, from: DPoint, to: DPoint, width: f32, color: [f32; 4]) {
        let dx = to.x - from.x;
        let dy = to.y - from.y;
        let length = (dx * dx + dy * dy).sqrt();
        if length <= 1.0e-6 {
            return;
        }
        let nx = -dy / length * width * 0.5;
        let ny = dx / length * width * 0.5;
        let a = DPoint::new(from.x + nx, from.y + ny);
        let b = DPoint::new(to.x + nx, to.y + ny);
        let c = DPoint::new(to.x - nx, to.y - ny);
        let d = DPoint::new(from.x - nx, from.y - ny);
        self.push_tri(a, b, c, color);
        self.push_tri(a, c, d, color);
    }
}

fn rgba(colour: [u8; 3], alpha: f32) -> [f32; 4] {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    [
        linear(colour[0]),
        linear(colour[1]),
        linear(colour[2]),
        alpha,
    ]
}

fn rgb(colour: RgbColour) -> [u8; 3] {
    [colour.r, colour.g, colour.b]
}

fn rotate(point: DPoint, center: DPoint, angle_rad: f32) -> DPoint {
    let dx = point.x - center.x;
    let dy = point.y - center.y;
    let (sin, cos) = angle_rad.sin_cos();
    DPoint::new(
        center.x + dx * cos - dy * sin,
        center.y + dx * sin + dy * cos,
    )
}

fn vessel_outer_polygon(vessel: VesselGeometry) -> Vec<DPoint> {
    let top_half = match vessel.style {
        VesselStyle::Beaker => vessel.half_width,
        VesselStyle::Flask => vessel.inner_half_width_at(1.0) + 14.0,
    };
    let bottom_half = vessel.half_width;
    let shoulder_y = vessel.bottom_y - (vessel.bottom_y - vessel.top_y) * 0.76;
    match vessel.style {
        VesselStyle::Beaker => vec![
            DPoint::new(vessel.cx - vessel.half_width, vessel.top_y),
            DPoint::new(vessel.cx + vessel.half_width, vessel.top_y),
            DPoint::new(vessel.cx + bottom_half, vessel.bottom_y),
            DPoint::new(vessel.cx - bottom_half, vessel.bottom_y),
        ],
        VesselStyle::Flask => vec![
            DPoint::new(vessel.cx - top_half, vessel.top_y),
            DPoint::new(vessel.cx + top_half, vessel.top_y),
            DPoint::new(vessel.cx + bottom_half, shoulder_y),
            DPoint::new(vessel.cx + bottom_half, vessel.bottom_y),
            DPoint::new(vessel.cx - bottom_half, vessel.bottom_y),
            DPoint::new(vessel.cx - bottom_half, shoulder_y),
        ],
    }
}

fn liquid_polygon(vessel: VesselGeometry, fill_fraction: f32) -> Vec<DPoint> {
    if fill_fraction <= 0.0 {
        return Vec::new();
    }
    let height = liquid_height_fraction(vessel.style, fill_fraction);
    let inner_height = vessel.bottom_y - 8.0 - (vessel.top_y + 8.0);
    let bottom_y = vessel.bottom_y - 8.0;
    let surface_y = bottom_y - inner_height * height;
    let t_surface = ((bottom_y - surface_y) / inner_height).clamp(0.0, 1.0);
    let half = vessel.inner_half_width_at(t_surface);
    vec![
        DPoint::new(vessel.cx - half, surface_y),
        DPoint::new(vessel.cx + half, surface_y),
        DPoint::new(vessel.cx + vessel.inner_half_width_at(0.0), bottom_y),
        DPoint::new(vessel.cx - vessel.inner_half_width_at(0.0), bottom_y),
    ]
}

fn draw_background(mesh: &mut Mesh) {
    mesh.rect(
        0.0,
        0.0,
        DESIGN_WIDTH,
        DESIGN_HEIGHT,
        rgba([20, 27, 36], 1.0),
    );
    mesh.rect(0.0, 0.0, DESIGN_WIDTH, 190.0, rgba([27, 38, 51], 1.0));
    mesh.rect(0.0, 158.0, DESIGN_WIDTH, 190.0, rgba([36, 49, 63], 1.0));
    // Backsplash vertical panels.
    for index in 0..10 {
        let x = 30.0 + index as f32 * 100.0;
        mesh.line(
            DPoint::new(x, 8.0),
            DPoint::new(x, 138.0),
            2.0,
            rgba([44, 59, 75], 0.6),
        );
    }
    // Shelf.
    mesh.rect(0.0, 140.0, DESIGN_WIDTH, 160.0, rgba([104, 75, 50], 1.0));
    mesh.rect(0.0, 140.0, DESIGN_WIDTH, 145.0, rgba([157, 118, 81], 0.9));
    mesh.rect(0.0, 156.0, DESIGN_WIDTH, 160.0, rgba([57, 40, 27], 0.8));
    // Bench surface.
    mesh.rect(
        0.0,
        160.0,
        DESIGN_WIDTH,
        DESIGN_HEIGHT,
        rgba([38, 47, 58], 1.0),
    );
    mesh.rect(
        18.0,
        172.0,
        DESIGN_WIDTH - 18.0,
        DESIGN_HEIGHT - 12.0,
        rgba([31, 39, 49], 1.0),
    );
    mesh.rect(
        220.0,
        330.0,
        720.0,
        DESIGN_HEIGHT - 24.0,
        rgba([48, 58, 69], 1.0),
    );
    mesh.rect(
        224.0,
        334.0,
        716.0,
        DESIGN_HEIGHT - 28.0,
        rgba([35, 44, 54], 1.0),
    );
    for index in 0..8 {
        let x = 244.0 + index as f32 * 58.0;
        mesh.line(
            DPoint::new(x, 344.0),
            DPoint::new(x, DESIGN_HEIGHT - 38.0),
            2.0,
            rgba([45, 56, 68], 0.55),
        );
    }
}

struct VesselPaint<'a> {
    vessel: VesselGeometry,
    fill_fraction: f32,
    ripple: f32,
    highlight: bool,
    liquid_colour: RgbColour,
    liquid_alpha: f32,
    glass_tint: Option<RgbColour>,
    particles: &'a [ParticlePose],
    bubbles: &'a [BubblePose],
    stir_on: bool,
    heater_glow: f32,
    time_s: f32,
    show_ticks: bool,
}

fn draw_vessel_paint(mesh: &mut Mesh, paint: &VesselPaint<'_>) {
    let vessel = paint.vessel;
    let outer = vessel_outer_polygon(vessel);
    // Shadow.
    mesh.ellipse(
        DPoint::new(vessel.cx, vessel.bottom_y + 13.0),
        vessel.half_width + 18.0,
        15.0,
        rgba([8, 11, 15], 0.40),
        28,
    );
    // Glass body and contents.
    if paint.highlight {
        mesh.polygon(&outer, rgba([116, 190, 230], 0.20));
    } else {
        mesh.polygon(&outer, rgba([170, 205, 224], 0.11));
    }
    let fill = paint.fill_fraction.clamp(0.0, 1.0);
    if fill > 0.0 {
        let liquid = liquid_polygon(vessel, fill);
        mesh.polygon(
            &liquid,
            rgba(rgb(paint.liquid_colour), paint.liquid_alpha.clamp(0.0, 1.0)),
        );
        if let Some(tint) = paint.glass_tint {
            mesh.polygon(&liquid, rgba(rgb(tint), 0.13));
        }
        if paint.heater_glow > 0.01 {
            mesh.polygon(&liquid, rgba([255, 142, 74], 0.15 * paint.heater_glow));
        }
        if liquid.len() == 4 {
            mesh.line(liquid[0], liquid[1], 3.0, rgba([196, 235, 248], 0.72));
        }
        // Computed precipitate particles (empty unless the solver reports solid).
        for particle in paint.particles {
            mesh.circle(
                particle.center,
                particle.radius,
                rgba(rgb(particle.colour), 0.90),
                10,
            );
        }
        // Computed-gas-driven bubbles.
        for bubble in paint.bubbles {
            mesh.circle(
                bubble.center,
                bubble.radius,
                rgba([205, 238, 248], 0.48),
                12,
            );
            mesh.circle(
                bubble.center,
                bubble.radius * 0.35,
                rgba([245, 253, 255], 0.65),
                8,
            );
        }
        if paint.stir_on && liquid.len() == 4 {
            let surface_y = liquid[0].y;
            let bottom = liquid[2].y;
            let centre = DPoint::new(vessel.cx, bottom - 16.0);
            mesh.rect(
                centre.x - 26.0,
                centre.y - 4.0,
                centre.x + 26.0,
                centre.y + 4.0,
                rgba([235, 244, 248], 0.80),
            );
            let angle = (paint.time_s * 4.0).sin() * 26.0;
            let mid_y = (surface_y + bottom) * 0.5;
            mesh.line(
                DPoint::new(vessel.cx, surface_y + 8.0),
                DPoint::new(vessel.cx + angle, mid_y),
                3.0,
                rgba([204, 237, 246], 0.36),
            );
        }
        // Cosmetic ripple highlight near the surface.
        if paint.ripple > 0.01 && liquid.len() == 4 {
            let surface_y = liquid[0].y;
            let offset = (paint.time_s * 6.0).sin() * 4.0 * paint.ripple;
            let half = (liquid[1].x - liquid[0].x) * 0.30;
            mesh.line(
                DPoint::new(vessel.cx - half + offset, surface_y + 8.0),
                DPoint::new(vessel.cx + half * 0.4 + offset, surface_y + 8.0),
                2.0,
                rgba([220, 246, 252], 0.55 * paint.ripple),
            );
        }
    }
    // Glass outline.
    let edge_width = if vessel.half_width < 60.0 { 3.5 } else { 5.0 };
    let glass_edge = rgba([202, 229, 241], 0.72);
    for pair in outer.windows(2) {
        mesh.line(pair[0], pair[1], edge_width, glass_edge);
    }
    mesh.line(outer[outer.len() - 1], outer[0], edge_width, glass_edge);
    // Rim.
    let rim_y = vessel.top_y;
    match vessel.style {
        VesselStyle::Beaker => {
            let spout = 18.0;
            mesh.line(
                DPoint::new(vessel.cx - vessel.half_width - 6.0, rim_y),
                DPoint::new(vessel.cx + vessel.half_width + 6.0, rim_y),
                8.0,
                rgba([229, 244, 250], 0.92),
            );
            mesh.line(
                DPoint::new(vessel.cx + vessel.half_width + 6.0, rim_y),
                DPoint::new(vessel.cx + vessel.half_width + spout, rim_y + 8.0),
                5.0,
                rgba([229, 244, 250], 0.85),
            );
        }
        VesselStyle::Flask => {
            let top_half = vessel.inner_half_width_at(1.0) + 14.0;
            mesh.line(
                DPoint::new(vessel.cx - top_half - 5.0, rim_y),
                DPoint::new(vessel.cx + top_half + 5.0, rim_y),
                8.0,
                rgba([229, 244, 250], 0.92),
            );
        }
    }
    // Graduation ticks on the right side.
    let tick_half = (vessel.half_width - 26.0).max(vessel.inner_half_width_at(0.1) - 22.0);
    if paint.show_ticks {
        for index in 1..=10 {
            let fraction = index as f32 / 10.0;
            let t = liquid_height_fraction(vessel.style, fraction);
            let y = vessel.bottom_y - 8.0 - (vessel.bottom_y - vessel.top_y - 16.0) * t;
            let x_right = vessel.cx + vessel.inner_half_width_at(t) - 6.0;
            let length = if index % 5 == 0 { 26.0 } else { 14.0 };
            mesh.line(
                DPoint::new(x_right - length, y),
                DPoint::new(x_right, y),
                2.6,
                rgba([225, 240, 247], 0.62),
            );
        }
        // Glass shine.
        mesh.line(
            DPoint::new(vessel.cx - tick_half + 10.0, vessel.top_y + 34.0),
            DPoint::new(vessel.cx - tick_half + 10.0, vessel.bottom_y - 48.0),
            5.0,
            rgba([255, 255, 255], 0.16),
        );
    } else if vessel.half_width > 55.0 {
        mesh.line(
            DPoint::new(vessel.cx - vessel.half_width * 0.55, vessel.top_y + 28.0),
            DPoint::new(vessel.cx - vessel.half_width * 0.55, vessel.bottom_y - 36.0),
            3.0,
            rgba([255, 255, 255], 0.16),
        );
    }
}

fn draw_vessel(mesh: &mut Mesh, visual: &SceneVisual, vessel_spec: Option<&VesselSpec>) {
    let _ = vessel_spec;
    draw_vessel_paint(
        mesh,
        &VesselPaint {
            vessel: visual.vessel,
            fill_fraction: visual.fill_fraction,
            ripple: visual.ripple,
            highlight: visual.vessel_highlight,
            liquid_colour: visual.liquid_colour,
            liquid_alpha: visual.liquid_alpha,
            glass_tint: visual.glass_tint,
            particles: &visual.particles,
            bubbles: &visual.bubbles,
            stir_on: visual.stir_on,
            heater_glow: visual.heater_glow,
            time_s: visual.time_s,
            show_ticks: true,
        },
    );
}

fn draw_extra_vessel(mesh: &mut Mesh, extra: &ExtraVesselVisual) {
    draw_vessel_paint(
        mesh,
        &VesselPaint {
            vessel: extra.vessel,
            fill_fraction: extra.fill_fraction,
            ripple: 0.0,
            highlight: false,
            liquid_colour: extra.liquid_colour,
            liquid_alpha: extra.liquid_alpha,
            glass_tint: extra.glass_tint,
            particles: &extra.particles,
            bubbles: &[],
            stir_on: false,
            heater_glow: 0.0,
            time_s: 0.0,
            show_ticks: false,
        },
    );
}

fn draw_bottle(mesh: &mut Mesh, pose: &BottlePose) {
    let width = if pose.wash { 64.0 } else { 54.0 };
    let height = if pose.wash { 94.0 } else { 88.0 };
    let center = pose.center;
    let angle = pose.angle_deg.to_radians();
    let half_w = width * 0.5;
    let half_h = height * 0.5;
    if pose.shadow {
        mesh.circle(
            DPoint::new(center.x, center.y + half_h + 6.0),
            half_w * 0.86,
            rgba([7, 10, 14], 0.38),
            18,
        );
    }
    let cap_colour = if pose.wash {
        [86, 154, 224]
    } else if pose.locked || pose.unavailable {
        [92, 99, 108]
    } else {
        rgb(pose.cap)
    };
    let transform = |x: f32, y: f32| rotate(DPoint::new(center.x + x, center.y + y), center, angle);
    let quad = |mesh: &mut Mesh, x0: f32, y0: f32, x1: f32, y1: f32, colour: [f32; 4]| {
        let points = [
            transform(x0, y0),
            transform(x1, y0),
            transform(x1, y1),
            transform(x0, y1),
        ];
        mesh.polygon(&points, colour);
    };
    // Body.
    quad(
        mesh,
        -half_w,
        -half_h + 14.0,
        half_w,
        half_h,
        rgba([180, 210, 224], 0.22),
    );
    // Remaining liquid inside body.
    let fill = pose.fill_fraction.clamp(0.0, 1.0);
    if fill > 0.001 {
        let body_bottom = half_h - 5.0;
        let body_top = -half_h + 20.0;
        let liquid_top = body_bottom - (body_bottom - body_top) * fill;
        let tint = if pose.locked || pose.unavailable {
            [116, 122, 129]
        } else {
            cap_colour
        };
        quad(
            mesh,
            -half_w + 4.0,
            liquid_top,
            half_w - 4.0,
            body_bottom,
            rgba(tint, 0.58),
        );
    }
    // Label.
    quad(
        mesh,
        -half_w + 6.0,
        -8.0,
        half_w - 6.0,
        24.0,
        rgba(
            [236, 239, 238],
            if pose.locked || pose.unavailable {
                0.48
            } else {
                0.94
            },
        ),
    );
    // Neck and cap.
    quad(
        mesh,
        -9.0,
        -half_h,
        9.0,
        -half_h + 18.0,
        rgba([187, 215, 226], 0.30),
    );
    quad(
        mesh,
        -13.0,
        -half_h - 8.0,
        13.0,
        -half_h + 2.0,
        rgba(cap_colour, 0.98),
    );
    // Edge outlines.
    let edge = rgba(
        [213, 235, 244],
        if pose.locked || pose.unavailable {
            0.42
        } else {
            0.72
        },
    );
    let corners = [
        transform(-half_w, -half_h + 14.0),
        transform(half_w, -half_h + 14.0),
        transform(half_w, half_h),
        transform(-half_w, half_h),
    ];
    for pair in corners.windows(2) {
        mesh.line(pair[0], pair[1], 2.4, edge);
    }
    mesh.line(corners[3], corners[0], 2.4, edge);
    if pose.wash {
        // Bent wash nozzle.
        let base = transform(8.0, -half_h - 4.0);
        let elbow = transform(30.0, -half_h - 26.0);
        let tip = transform(58.0, -half_h - 20.0);
        mesh.line(base, elbow, 6.0, rgba(cap_colour, 0.95));
        mesh.line(elbow, tip, 5.0, rgba(cap_colour, 0.95));
    }
    if pose.locked {
        // Simple padlock glyph on the label.
        let lock_center = transform(0.0, 8.0);
        mesh.rect(
            lock_center.x - 8.0,
            lock_center.y - 4.0,
            lock_center.x + 8.0,
            lock_center.y + 10.0,
            rgba([67, 73, 82], 0.95),
        );
        mesh.line(
            DPoint::new(lock_center.x - 5.0, lock_center.y - 4.0),
            DPoint::new(lock_center.x - 5.0, lock_center.y - 10.0),
            3.0,
            rgba([67, 73, 82], 0.95),
        );
        mesh.line(
            DPoint::new(lock_center.x - 5.0, lock_center.y - 10.0),
            DPoint::new(lock_center.x + 5.0, lock_center.y - 10.0),
            3.0,
            rgba([67, 73, 82], 0.95),
        );
        mesh.line(
            DPoint::new(lock_center.x + 5.0, lock_center.y - 10.0),
            DPoint::new(lock_center.x + 5.0, lock_center.y - 4.0),
            3.0,
            rgba([67, 73, 82], 0.95),
        );
    }
}

fn draw_meter(mesh: &mut Mesh) {
    let (x0, y0, x1, y1) = METER_RECT;
    mesh.rect(
        x0 - 4.0,
        y0 - 4.0,
        x1 + 4.0,
        y1 + 4.0,
        rgba([11, 15, 20], 0.55),
    );
    mesh.rect(x0, y0, x1, y1, rgba([45, 55, 67], 1.0));
    mesh.rect(
        x0 + 14.0,
        y0 + 26.0,
        x1 - 14.0,
        y1 - 10.0,
        rgba([17, 42, 37], 1.0),
    );
    mesh.rect(
        x0 + 22.0,
        y0 + 12.0,
        x0 + 58.0,
        y0 + 18.0,
        rgba([106, 198, 223], 0.70),
    );
    mesh.circle(
        DPoint::new(x1 - 24.0, y0 + 16.0),
        4.5,
        rgba([104, 215, 138], 0.9),
        12,
    );
}

fn draw_probe(mesh: &mut Mesh, probe: &ProbePose, time_s: f32) {
    if probe.wire {
        let port = DPoint::new(860.0, METER_RECT.3);
        let handle = probe.handle;
        let control = DPoint::new(
            (port.x + handle.x) * 0.5 + 26.0 + (time_s * 1.7).sin() * 2.0,
            (port.y + handle.y) * 0.5 + 30.0,
        );
        let mut previous = port;
        for index in 1..=14 {
            let t = index as f32 / 14.0;
            let a = DPoint::new(
                (1.0 - t) * (1.0 - t) * port.x + 2.0 * (1.0 - t) * t * control.x + t * t * handle.x,
                (1.0 - t) * (1.0 - t) * port.y + 2.0 * (1.0 - t) * t * control.y + t * t * handle.y,
            );
            mesh.line(previous, a, 2.2, rgba([22, 29, 37], 0.95));
            previous = a;
        }
    }
    mesh.line(probe.handle, probe.tip, 8.0, rgba([198, 213, 221], 0.96));
    mesh.line(
        DPoint::new(
            probe.handle.x + (probe.tip.x - probe.handle.x) * 0.72,
            probe.handle.y + (probe.tip.y - probe.handle.y) * 0.72,
        ),
        probe.tip,
        7.0,
        rgba([66, 151, 169], 0.95),
    );
    mesh.circle(probe.handle, 16.0, rgba([49, 63, 78], 1.0), 18);
    mesh.circle(probe.handle, 10.0, rgba([143, 178, 201], 0.95), 18);
    let tip_colour = if probe.in_solution {
        [104, 214, 197]
    } else {
        [179, 193, 204]
    };
    mesh.circle(probe.tip, 7.0, rgba(tip_colour, 0.98), 14);
}

fn draw_hotplate(mesh: &mut Mesh, visual: &SceneVisual) {
    mesh.rect(282.0, 646.0, 678.0, 668.0, rgba([63, 72, 83], 1.0));
    mesh.rect(294.0, 668.0, 666.0, 704.0, rgba([40, 49, 60], 1.0));
    mesh.rect(300.0, 672.0, 660.0, 676.0, rgba([70, 82, 96], 0.65));
    if visual.heater_glow > 0.01 {
        mesh.ellipse(
            DPoint::new(480.0, 650.0),
            176.0,
            18.0,
            rgba([255, 120, 48], 0.30 * visual.heater_glow),
            24,
        );
    }
    if visual.heater_active {
        mesh.circle(FLAME_KNOB, 21.0, rgba([255, 154, 74], 0.38), 20);
    }
    mesh.circle(FLAME_KNOB, 15.0, rgba([93, 64, 48], 1.0), 20);
    mesh.circle(FLAME_KNOB, 11.0, rgba([222, 126, 70], 0.95), 20);
    mesh.line(
        FLAME_KNOB,
        DPoint::new(FLAME_KNOB.x, FLAME_KNOB.y - 11.0),
        3.0,
        rgba([255, 226, 190], 0.9),
    );
    if visual.stirrer_active {
        mesh.circle(STIR_BUTTON, 21.0, rgba([100, 205, 224], 0.35), 20);
    }
    mesh.circle(STIR_BUTTON, 15.0, rgba([44, 82, 97], 1.0), 20);
    mesh.circle(
        STIR_BUTTON,
        10.0,
        if visual.stir_on {
            rgba([104, 220, 197], 1.0)
        } else {
            rgba([104, 128, 143], 1.0)
        },
        20,
    );
}

fn draw_burette(mesh: &mut Mesh, visual: &SceneVisual) {
    // Stand.
    mesh.rect(255.0, 684.0, 340.0, 698.0, rgba([54, 63, 74], 1.0));
    mesh.rect(286.0, 184.0, 294.0, 690.0, rgba([104, 119, 134], 1.0));
    mesh.rect(292.0, 286.0, 336.0, 294.0, rgba([84, 96, 110], 1.0));
    // Tube.
    mesh.rect(335.0, 174.0, 355.0, 312.0, rgba([180, 210, 224], 0.20));
    let fill = visual.burette_fill.clamp(0.0, 1.0);
    if fill > 0.001 {
        let colour = visual.burette_colour.map_or([126, 176, 198], rgb);
        let top = 308.0 - 126.0 * fill;
        mesh.rect(338.0, top, 352.0, 308.0, rgba(colour, 0.62));
    }
    mesh.rect(334.0, 170.0, 356.0, 176.0, rgba([219, 238, 247], 0.82));
    mesh.line(
        DPoint::new(335.0, 178.0),
        DPoint::new(335.0, 310.0),
        2.2,
        rgba([213, 235, 244], 0.75),
    );
    mesh.line(
        DPoint::new(355.0, 178.0),
        DPoint::new(355.0, 310.0),
        2.2,
        rgba([213, 235, 244], 0.75),
    );
    // Stopcock body and tapered tip.
    mesh.polygon(
        &[
            DPoint::new(335.0, 310.0),
            DPoint::new(355.0, 310.0),
            DPoint::new(345.0, 338.0),
        ],
        rgba([187, 214, 226], 0.42),
    );
    mesh.rect(333.0, 308.0, 367.0, 326.0, rgba([74, 90, 105], 0.98));
    let pivot = STOPCOCK_PIVOT;
    let radians = visual.burette_angle_deg.to_radians();
    let length = 32.0;
    let end = DPoint::new(
        pivot.x + length * radians.sin(),
        pivot.y - length * radians.cos(),
    );
    mesh.line(pivot, end, 9.0, rgba([236, 205, 132], 0.98));
    mesh.circle(end, 7.0, rgba([255, 228, 160], 1.0), 14);
    // Falling drops.
    for drop in &visual.drops {
        mesh.circle(
            DPoint::new(drop.x, drop.y),
            4.2,
            rgba(rgb(drop.colour), 0.92),
            12,
        );
    }
}

fn draw_solid_station(mesh: &mut Mesh, visual: &SceneVisual) {
    for (index, colour) in visual.solid_colours.iter().enumerate() {
        let center = solid_jar_center(index);
        let half_w = 20.0;
        let top = center.y - 26.0;
        mesh.rect(
            center.x - half_w,
            top,
            center.x + half_w,
            center.y + 26.0,
            rgba([178, 205, 219], 0.22),
        );
        mesh.rect(
            center.x - half_w + 3.0,
            center.y - 6.0,
            center.x + half_w - 3.0,
            center.y + 22.0,
            rgba(rgb(*colour), 0.86),
        );
        mesh.rect(
            center.x - half_w - 3.0,
            top - 8.0,
            center.x + half_w + 3.0,
            top + 1.0,
            rgba([109, 126, 143], 0.98),
        );
        mesh.rect(
            center.x - 13.0,
            center.y - 2.0,
            center.x + 13.0,
            center.y + 12.0,
            rgba([238, 241, 240], 0.95),
        );
        mesh.line(
            DPoint::new(center.x - half_w, top),
            DPoint::new(center.x - half_w, center.y + 26.0),
            2.0,
            rgba([213, 235, 244], 0.65),
        );
        mesh.line(
            DPoint::new(center.x + half_w, top),
            DPoint::new(center.x + half_w, center.y + 26.0),
            2.0,
            rgba([213, 235, 244], 0.65),
        );
    }
    // Balance.
    mesh.rect(34.0, 640.0, 240.0, 704.0, rgba([37, 46, 57], 1.0));
    mesh.rect(66.0, 606.0, 210.0, 620.0, rgba([152, 171, 187], 1.0));
    mesh.rect(128.0, 620.0, 148.0, 642.0, rgba([88, 102, 118], 1.0));
    mesh.rect(76.0, 656.0, 198.0, 696.0, rgba([15, 37, 32], 1.0));
    mesh.rect(80.0, 660.0, 194.0, 692.0, rgba([19, 48, 41], 1.0));
    if let Some(colour) = visual.carried_heap {
        mesh.polygon(
            &[
                DPoint::new(BALANCE_PAN.x - 20.0, BALANCE_PAN.y - 2.0),
                DPoint::new(BALANCE_PAN.x + 20.0, BALANCE_PAN.y - 2.0),
                DPoint::new(BALANCE_PAN.x + 5.0, BALANCE_PAN.y - 18.0),
                DPoint::new(BALANCE_PAN.x - 9.0, BALANCE_PAN.y - 13.0),
            ],
            rgba(rgb(colour), 0.96),
        );
    }
}

fn draw_pipette(mesh: &mut Mesh, center: DPoint, angle_deg: f32, fill: Option<RgbColour>) {
    let radians = angle_deg.to_radians();
    let transform =
        |x: f32, y: f32| rotate(DPoint::new(center.x + x, center.y + y), center, radians);
    let top = transform(0.0, -60.0);
    let bulb = transform(0.0, -38.0);
    let bottom = transform(0.0, 66.0);
    mesh.line(top, bottom, 8.0, rgba([187, 215, 226], 0.42));
    mesh.circle(bulb, 13.0, rgba([187, 215, 226], 0.42), 16);
    mesh.line(
        bottom,
        transform(0.0, 82.0),
        4.0,
        rgba([213, 235, 244], 0.72),
    );
    if let Some(colour) = fill {
        let fill_top = transform(0.0, -8.0);
        let fill_bottom = transform(0.0, 62.0);
        mesh.line(fill_top, fill_bottom, 4.0, rgba(rgb(colour), 0.90));
        mesh.circle(bulb, 9.0, rgba(rgb(colour), 0.58), 14);
    }
}

fn draw_pipette_rack(mesh: &mut Mesh, visual: &SceneVisual) {
    mesh.rect(724.0, 620.0, 866.0, 632.0, rgba([65, 78, 92], 1.0));
    mesh.rect(724.0, 498.0, 866.0, 508.0, rgba([102, 119, 136], 1.0));
    mesh.line(
        DPoint::new(732.0, 508.0),
        DPoint::new(732.0, 620.0),
        5.0,
        rgba([82, 96, 111], 1.0),
    );
    mesh.line(
        DPoint::new(858.0, 508.0),
        DPoint::new(858.0, 620.0),
        5.0,
        rgba([82, 96, 111], 1.0),
    );
    for (slot, fill) in visual.pipette_fills.iter().enumerate() {
        draw_pipette(mesh, pipette_center(slot), 0.0, *fill);
    }
    if let Some(drag) = &visual.dragged_pipette {
        draw_pipette(mesh, drag.center, drag.angle_deg, drag.colour);
    }
}

fn draw_gas_and_waste(mesh: &mut Mesh, visual: &SceneVisual) {
    // CO2 canister and hold valve.
    mesh.rect(892.0, 528.0, 968.0, 626.0, rgba([70, 93, 108], 0.95));
    mesh.rect(902.0, 512.0, 922.0, 530.0, rgba([126, 148, 164], 0.95));
    mesh.circle(
        GAS_VALVE_CENTER,
        25.0,
        if visual.gas_valve_active {
            rgba([113, 222, 204], 0.45)
        } else {
            rgba([39, 58, 70], 0.65)
        },
        22,
    );
    mesh.circle(
        GAS_VALVE_CENTER,
        17.0,
        if visual.gas_valve_active {
            rgba([162, 241, 225], 1.0)
        } else {
            rgba([104, 136, 153], 1.0)
        },
        22,
    );
    mesh.rect(921.0, 528.0, 935.0, 550.0, rgba([181, 204, 216], 0.85));
    // Waste bin.
    let (x0, y0, x1, y1) = WASTE_RECT;
    mesh.polygon(
        &[
            DPoint::new(x0, y0),
            DPoint::new(x1, y0),
            DPoint::new(x1 - 10.0, y1),
            DPoint::new(x0 + 10.0, y1),
        ],
        rgba([66, 80, 94], 1.0),
    );
    mesh.rect(
        x0 - 4.0,
        y0 - 6.0,
        x1 + 4.0,
        y0 + 4.0,
        rgba([108, 124, 140], 1.0),
    );
    for offset in [0.0_f32, 1.0] {
        let y = y0 + 16.0 + offset * 16.0;
        mesh.line(
            DPoint::new(x0 + 22.0 + offset * 4.0, y),
            DPoint::new(x1 - 22.0 - offset * 4.0, y),
            3.0,
            rgba([96, 112, 127], 0.90),
        );
    }
}

fn build_mesh(visual: &SceneVisual, vessel_spec: Option<&VesselSpec>) -> Mesh {
    let mut mesh = Mesh::default();
    draw_background(&mut mesh);
    draw_hotplate(&mut mesh, visual);
    draw_burette(&mut mesh, visual);
    draw_solid_station(&mut mesh, visual);
    draw_pipette_rack(&mut mesh, visual);
    draw_gas_and_waste(&mut mesh, visual);
    draw_meter(&mut mesh);
    for extra in &visual.extra_vessels {
        draw_extra_vessel(&mut mesh, extra);
    }
    draw_vessel(&mut mesh, visual, vessel_spec);
    for bottle in &visual.bottles {
        draw_bottle(&mut mesh, bottle);
    }
    draw_probe(&mut mesh, &visual.probe, visual.time_s);
    draw_probe(&mut mesh, &visual.thermometer, visual.time_s);
    mesh
}

#[derive(Debug, Clone, Copy)]
struct ClipVertex {
    pos: [f32; 2],
    colour: [f32; 4],
}

#[cfg(not(target_arch = "wasm32"))]
type VertexBytes = Vec<u8>;
#[cfg(target_arch = "wasm32")]
type VertexBytes = Vec<u8>;

fn vertex_bytes(vertices: &[ClipVertex], target_is_srgb: bool) -> VertexBytes {
    let mut bytes = Vec::with_capacity(vertices.len() * 24);
    for vertex in vertices {
        bytes.extend_from_slice(&vertex.pos[0].to_le_bytes());
        bytes.extend_from_slice(&vertex.pos[1].to_le_bytes());
        let colour = if target_is_srgb {
            vertex.colour
        } else {
            let encode = |value: f32| {
                if value <= 0.003_130_8 {
                    value * 12.92
                } else {
                    1.055 * value.powf(1.0 / 2.4) - 0.055
                }
            };
            [
                encode(vertex.colour[0]),
                encode(vertex.colour[1]),
                encode(vertex.colour[2]),
                vertex.colour[3],
            ]
        };
        for channel in colour {
            bytes.extend_from_slice(&channel.to_le_bytes());
        }
    }
    bytes
}

/// Build callback vertices from a visual state and layout.
fn clip_vertices(
    visual: &SceneVisual,
    layout: &SceneLayout,
    spec: Option<&VesselSpec>,
) -> Vec<ClipVertex> {
    let mesh = build_mesh(visual, spec);
    mesh.vertices
        .iter()
        .map(|vertex| {
            let normal = layout.to_normalized(DPoint::new(vertex.x, vertex.y));
            ClipVertex {
                pos: [normal[0] * 2.0 - 1.0, 1.0 - normal[1] * 2.0],
                colour: vertex.color,
            }
        })
        .collect()
}

/// GPU pipeline stored in egui-wgpu callback resources.
pub struct ScenePipeline {
    pipeline: wgpu::RenderPipeline,
    target_is_srgb: bool,
}

impl ScenePipeline {
    /// Create the pipeline for egui's render target format.
    #[must_use]
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("damalab bench scene shader"),
            source: wgpu::ShaderSource::Wgsl(
                r#"
struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
};

@vertex
fn vs_main(
    @location(0) position: vec2<f32>,
    @location(1) colour: vec4<f32>,
) -> VertexOut {
    var out: VertexOut;
    out.position = vec4<f32>(position, 0.0, 1.0);
    out.colour = colour;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return in.colour;
}
"#
                .into(),
            ),
        });
        let layout = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 8,
                    shader_location: 1,
                },
            ],
        };
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("damalab bench scene layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("damalab bench scene pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(layout)],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            target_is_srgb: target_format.is_srgb(),
        }
    }
}

/// Install the scene pipeline into eframe/egui-wgpu callback resources.
pub fn install_scene_pipeline(render_state: &egui_wgpu::RenderState) {
    let pipeline = ScenePipeline::new(&render_state.device, render_state.target_format);
    render_state
        .renderer
        .write()
        .callback_resources
        .insert(pipeline);
}

struct PreparedScene {
    buffer: wgpu::Buffer,
    vertex_count: u32,
}

struct SceneCallback {
    vertices: Vec<ClipVertex>,
    prepared: Mutex<Option<PreparedScene>>,
}

impl egui_wgpu::CallbackTrait for SceneCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _screen_descriptor: &egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(pipeline) = callback_resources.get::<ScenePipeline>() else {
            return Vec::new();
        };
        if self.vertices.is_empty() {
            return Vec::new();
        }
        let bytes = vertex_bytes(&self.vertices, pipeline.target_is_srgb);
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("damalab bench scene vertices"),
            contents: &bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        if let Ok(mut guard) = self.prepared.lock() {
            *guard = Some(PreparedScene {
                buffer,
                vertex_count: self.vertices.len() as u32,
            });
        }
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &egui_wgpu::CallbackResources,
    ) {
        let Some(pipeline) = callback_resources.get::<ScenePipeline>() else {
            return;
        };
        let Ok(guard) = self.prepared.lock() else {
            return;
        };
        let Some(prepared) = guard.as_ref() else {
            return;
        };
        render_pass.set_pipeline(&pipeline.pipeline);
        render_pass.set_vertex_buffer(0, prepared.buffer.slice(..));
        render_pass.draw(0..prepared.vertex_count, 0..1);
    }
}

/// Paint the scene into `rect` using the custom wgpu callback.
pub fn paint_scene(ui: &egui::Ui, rect: Rect, visual: &SceneVisual, spec: Option<&VesselSpec>) {
    let layout = SceneLayout::new(rect);
    let vertices = clip_vertices(visual, &layout, spec);
    let callback = SceneCallback {
        vertices,
        prepared: Mutex::new(None),
    };
    ui.painter()
        .add(egui_wgpu::Callback::new_paint_callback(rect, callback));
}

/// Convert ink-style design geometry to points for overlay ticks/labels.
#[must_use]
pub fn layout_for(rect: Rect) -> SceneLayout {
    SceneLayout::new(rect)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn flask_level_rises_monotonically_and_reaches_full() {
        let mut previous = 0.0;
        for step in 0..=20 {
            let fraction = step as f32 / 20.0;
            let height = liquid_height_fraction(VesselStyle::Flask, fraction);
            assert!(height + 1.0e-5 >= previous);
            previous = height;
        }
        assert!(liquid_height_fraction(VesselStyle::Flask, 0.0).abs() < 1.0e-6);
        assert!((liquid_height_fraction(VesselStyle::Flask, 1.0) - 1.0).abs() < 1.0e-6);
        assert!(liquid_height_fraction(VesselStyle::Flask, 0.5) < 0.5);
    }

    #[test]
    fn scene_geometry_produces_triangles_for_primary_objects() {
        let spec = VesselSpec {
            id: "beaker".to_owned(),
            label: "Beaker".to_owned(),
            capacity_ml: 250.0,
            width_ratio: 0.34,
            height_ratio: 0.42,
            style: VesselStyle::Beaker,
            sealed: false,
        };
        let visual = SceneVisual {
            vessel: VesselGeometry::from_spec(&spec),
            fill_fraction: 0.4,
            ripple: 0.0,
            vessel_highlight: false,
            bottles: vec![BottlePose {
                center: shelf_bottle_center(0),
                angle_deg: 0.0,
                cap: RgbColour {
                    r: 220,
                    g: 100,
                    b: 90,
                },
                fill_fraction: 1.0,
                locked: false,
                unavailable: false,
                wash: false,
                shadow: true,
            }],
            probe: parked_probe_pose(),
            thermometer: parked_thermometer_pose(),
            liquid_colour: RgbColour {
                r: 91,
                g: 166,
                b: 198,
            },
            liquid_alpha: 0.62,
            glass_tint: None,
            particles: vec![ParticlePose {
                center: DPoint::new(480.0, 630.0),
                radius: 3.0,
                colour: RgbColour {
                    r: 243,
                    g: 245,
                    b: 246,
                },
            }],
            bubbles: vec![BubblePose {
                center: DPoint::new(460.0, 610.0),
                radius: 4.0,
            }],
            stir_on: true,
            heater_glow: 0.0,
            burette_angle_deg: 30.0,
            burette_fill: 0.8,
            burette_colour: Some(RgbColour {
                r: 176,
                g: 123,
                b: 232,
            }),
            drops: vec![DropPose {
                x: 345.0,
                y: 380.0,
                colour: RgbColour {
                    r: 176,
                    g: 123,
                    b: 232,
                },
            }],
            pipette_fills: vec![
                None,
                Some(RgbColour {
                    r: 228,
                    g: 107,
                    b: 90,
                }),
                None,
            ],
            dragged_pipette: None,
            solid_colours: vec![RgbColour {
                r: 219,
                g: 232,
                b: 239,
            }],
            carried_heap: Some(RgbColour {
                r: 233,
                g: 238,
                b: 242,
            }),
            gas_valve_active: false,
            heater_active: false,
            stirrer_active: true,
            extra_vessels: vec![ExtraVesselVisual {
                label: "Flask A".to_owned(),
                vessel: VesselGeometry::from_spec_at(&spec, 280.0, 652.0),
                fill_fraction: 0.3,
                liquid_colour: RgbColour {
                    r: 91,
                    g: 166,
                    b: 198,
                },
                liquid_alpha: 0.62,
                glass_tint: None,
                particles: Vec::new(),
                computed: true,
            }],
            time_s: 0.0,
        };
        let layout = SceneLayout::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 720.0)));
        let vertices = clip_vertices(&visual, &layout, Some(&spec));
        assert!(vertices.len() > 100);
        assert!(vertices.iter().all(|vertex| {
            vertex.pos[0].is_finite()
                && vertex.pos[1].is_finite()
                && vertex.pos[0] >= -1.0
                && vertex.pos[0] <= 1.0
                && vertex.pos[1] >= -1.0
                && vertex.pos[1] <= 1.0
        }));
        // Empty vessel and non-empty vessel produce different geometry.
        let empty = SceneVisual {
            fill_fraction: 0.0,
            ..visual.clone()
        };
        assert_ne!(
            vertices.len(),
            clip_vertices(&empty, &layout, Some(&spec)).len()
        );
        // Extra flasks are drawn in the scene.
        let no_extras = SceneVisual {
            extra_vessels: Vec::new(),
            ..visual.clone()
        };
        assert!(
            clip_vertices(&no_extras, &layout, Some(&spec)).len() < vertices.len(),
            "extra vessel geometry should add vertices"
        );
        let bytes = vertex_bytes(&vertices, true);
        assert_eq!(bytes.len(), vertices.len() * 24);
    }

    #[test]
    fn bottle_hit_geometry_is_distinct_for_all_shelf_slots() {
        let points: Vec<_> = (0..8).map(shelf_bottle_center).collect();
        for (index, point) in points.iter().enumerate() {
            assert!(point.x > 0.0 && point.x < DESIGN_WIDTH);
            for other in &points[index + 1..] {
                assert!((point.x - other.x).abs() > 60.0);
            }
        }
        assert!(wash_bottle_center().x > points[7].x);
    }
}
