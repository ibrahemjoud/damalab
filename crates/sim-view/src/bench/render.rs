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
    /// Build geometry from vessel metadata.
    #[must_use]
    pub fn from_spec(spec: &VesselSpec) -> Self {
        let height = spec.height_ratio * DESIGN_HEIGHT;
        let bottom_y = 652.0;
        Self {
            cx: 480.0,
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
        handle: DPoint::new(850.0, 438.0),
        tip: DPoint::new(850.0, 532.0),
        in_solution: false,
        wire: true,
    }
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

fn draw_vessel(mesh: &mut Mesh, visual: &SceneVisual, vessel_spec: Option<&VesselSpec>) {
    let vessel = visual.vessel;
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
    if visual.vessel_highlight {
        mesh.polygon(&outer, rgba([116, 190, 230], 0.20));
    } else {
        mesh.polygon(&outer, rgba([170, 205, 224], 0.11));
    }
    let fill = visual.fill_fraction.clamp(0.0, 1.0);
    if fill > 0.0 {
        let liquid = liquid_polygon(vessel, fill);
        mesh.polygon(&liquid, rgba([91, 166, 198], 0.62));
        if liquid.len() == 4 {
            mesh.line(liquid[0], liquid[1], 3.0, rgba([196, 235, 248], 0.72));
        }
        // Cosmetic ripple highlight near the surface.
        if visual.ripple > 0.01 && liquid.len() == 4 {
            let surface_y = liquid[0].y;
            let offset = (visual.time_s * 6.0).sin() * 4.0 * visual.ripple;
            let half = (liquid[1].x - liquid[0].x) * 0.30;
            mesh.line(
                DPoint::new(vessel.cx - half + offset, surface_y + 8.0),
                DPoint::new(vessel.cx + half * 0.4 + offset, surface_y + 8.0),
                2.0,
                rgba([220, 246, 252], 0.55 * visual.ripple),
            );
        }
    }
    // Glass outline.
    let glass_edge = rgba([202, 229, 241], 0.72);
    for pair in outer.windows(2) {
        mesh.line(pair[0], pair[1], 5.0, glass_edge);
    }
    mesh.line(outer[outer.len() - 1], outer[0], 5.0, glass_edge);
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
    let _ = vessel_spec;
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
    } else if pose.locked {
        [104, 110, 118]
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
        let tint = if pose.locked {
            [130, 135, 140]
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
        rgba([236, 239, 238], if pose.locked { 0.55 } else { 0.94 }),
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
    let edge = rgba([213, 235, 244], if pose.locked { 0.45 } else { 0.72 });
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
    let x0 = 720.0;
    let y0 = 252.0;
    let x1 = 978.0;
    let y1 = 348.0;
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
        y0 + 18.0,
        x1 - 14.0,
        y1 - 32.0,
        rgba([17, 42, 37], 1.0),
    );
    mesh.rect(
        x0 + 24.0,
        y0 + 12.0,
        x0 + 32.0,
        y0 + 17.0,
        rgba([106, 198, 223], 0.85),
    );
    mesh.circle(
        DPoint::new(x1 - 26.0, y0 + 20.0),
        5.0,
        rgba([104, 215, 138], 0.9),
        12,
    );
}

fn draw_probe(mesh: &mut Mesh, probe: &ProbePose, time_s: f32) {
    if probe.wire {
        let port = DPoint::new(820.0, 348.0);
        let handle = probe.handle;
        let control = DPoint::new(
            (port.x + handle.x) * 0.5 + 30.0 + (time_s * 1.7).sin() * 2.0,
            (port.y + handle.y) * 0.5 + 34.0,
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

fn build_mesh(visual: &SceneVisual, vessel_spec: Option<&VesselSpec>) -> Mesh {
    let mut mesh = Mesh::default();
    draw_background(&mut mesh);
    draw_meter(&mut mesh);
    draw_vessel(&mut mesh, visual, vessel_spec);
    for bottle in &visual.bottles {
        draw_bottle(&mut mesh, bottle);
    }
    draw_probe(&mut mesh, &visual.probe, visual.time_s);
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
                wash: false,
                shadow: true,
            }],
            probe: parked_probe_pose(),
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
