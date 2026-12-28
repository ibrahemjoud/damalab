//! Shared interactive 2D vessel and gas/condensed chamber renderers.
//!
//! The drawings are schematic visualizations of calculated phase state. They
//! never replace or alter the equilibrium/kinetic calculation.

use egui::{Align2, Color32, FontId, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};

/// Vessel drawing style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselKind {
    /// Straight-walled beaker.
    Beaker,
    /// Conical/Erlenmeyer flask.
    Flask,
    /// Narrow test tube.
    TestTube,
    /// Round-bottom flask.
    RoundBottomFlask,
}

impl VesselKind {
    /// All selectable vessel styles.
    pub const ALL: [Self; 4] = [
        Self::Beaker,
        Self::Flask,
        Self::TestTube,
        Self::RoundBottomFlask,
    ];

    /// Label for selector.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Beaker => "Beaker",
            Self::Flask => "Erlenmeyer flask",
            Self::TestTube => "Test tube",
            Self::RoundBottomFlask => "Round-bottom flask",
        }
    }
}

/// Scene description for the shared 2D vessel renderer.
#[derive(Debug, Clone)]
pub struct VesselScene {
    /// Vessel style.
    pub vessel: VesselKind,
    /// Water mass in kg (drives schematic fill level).
    pub water_mass_kg: f32,
    /// Liquid colour (from computed pH in the caller).
    pub liquid_color: Color32,
    /// Total final solid amount in mol.
    pub solid_mol: f64,
    /// Total final gas amount in mol.
    pub gas_mol: f64,
    /// Total gas pressure in Pa when a gas phase is present.
    pub gas_pressure_pa: Option<f64>,
    /// Computed temperature in K when a state exists.
    pub temperature_k: Option<f64>,
    /// Stirrer operating state.
    pub stirring: bool,
    /// Stirrer speed in rpm.
    pub stirring_rpm: f32,
    /// Heater operating state.
    pub heater_on: bool,
    /// Illustrative effects enabled.
    pub effects_enabled: bool,
    /// Footer label (for example solid/gas summary).
    pub footer: Option<String>,
    /// Optional hover text with calculated values.
    pub hover_text: Option<String>,
}

impl VesselScene {
    /// Create a default empty scene for a vessel style.
    #[must_use]
    pub fn new(vessel: VesselKind) -> Self {
        Self {
            vessel,
            water_mass_kg: 1.0,
            liquid_color: illustrative_liquid_color(None),
            solid_mol: 0.0,
            gas_mol: 0.0,
            gas_pressure_pa: None,
            temperature_k: None,
            stirring: false,
            stirring_rpm: 0.0,
            heater_on: false,
            effects_enabled: true,
            footer: None,
            hover_text: None,
        }
    }
}

/// Schematic liquid tint from computed pH (illustrative only).
#[must_use]
pub fn illustrative_liquid_color(ph: Option<f64>) -> Color32 {
    match ph {
        Some(ph) if ph < 4.5 => Color32::from_rgba_unmultiplied(214, 150, 96, 190),
        Some(ph) if ph < 6.5 => Color32::from_rgba_unmultiplied(228, 190, 120, 185),
        Some(ph) if ph <= 8.5 => Color32::from_rgba_unmultiplied(120, 180, 220, 185),
        Some(_) => Color32::from_rgba_unmultiplied(160, 130, 210, 185),
        None => Color32::from_rgba_unmultiplied(150, 170, 190, 160),
    }
}

/// Draw a schematic 2D vessel from a scene description.
pub fn draw_vessel(ui: &mut Ui, scene: &VesselScene) -> egui::Response {
    let vessel = scene.vessel;
    let stirring = scene.stirring;
    let stirring_rpm = scene.stirring_rpm;
    let heater_on = scene.heater_on;
    let effects_enabled = scene.effects_enabled;
    let width = ui.available_width().clamp(260.0, 400.0);
    let (response, painter) = ui.allocate_painter(vec2(width, 320.0), Sense::hover());
    let rect = response.rect;
    let time = ui.input(|input| input.time) as f32;
    let rpm_factor = (stirring_rpm / 600.0).clamp(0.15, 2.5);
    let has_bubbles = scene.gas_mol > 1.0e-7;
    let animating =
        effects_enabled && ((stirring && stirring_rpm > 0.0) || heater_on || has_bubbles);
    if animating {
        ui.ctx().request_repaint();
    }
    let glass = Color32::from_rgb(180, 200, 215);
    let glass_stroke = Stroke::new(2.0, glass);
    let liquid_color = if effects_enabled {
        scene.liquid_color
    } else {
        Color32::from_rgba_unmultiplied(140, 165, 185, 150)
    };
    let table_y = rect.bottom() - 18.0;
    painter.line_segment(
        [
            pos2(rect.left() + 15.0, table_y),
            pos2(rect.right() - 15.0, table_y),
        ],
        Stroke::new(3.0, Color32::from_rgb(70, 75, 85)),
    );
    let center_x = rect.center().x;
    let top_y = rect.top() + 22.0;
    let bottom_y = table_y - 6.0;
    let body_height = bottom_y - top_y;
    let liquid_level_fraction = (0.55 + scene.water_mass_kg * 0.08).clamp(0.45, 0.85);
    let liquid_top_y = bottom_y - body_height * liquid_level_fraction;
    let liquid_rect = match vessel {
        VesselKind::Beaker => {
            let body_w = (width * 0.52).clamp(150.0, 230.0);
            let body_rect = Rect::from_min_max(
                pos2(center_x - body_w / 2.0, top_y + 18.0),
                pos2(center_x + body_w / 2.0, bottom_y),
            );
            painter.rect_filled(
                body_rect,
                8.0,
                Color32::from_rgba_unmultiplied(35, 42, 50, 90),
            );
            let liquid = Rect::from_min_max(
                pos2(
                    body_rect.left() + 5.0,
                    liquid_top_y.max(body_rect.top() + 4.0),
                ),
                pos2(body_rect.right() - 5.0, body_rect.bottom() - 5.0),
            );
            painter.rect_filled(liquid, 4.0, liquid_color);
            painter.rect_stroke(body_rect, 8.0, glass_stroke, StrokeKind::Inside);
            painter.line_segment(
                [
                    pos2(body_rect.left() - 8.0, body_rect.top()),
                    pos2(body_rect.left() - 8.0, body_rect.top() + 20.0),
                ],
                glass_stroke,
            );
            painter.line_segment(
                [
                    pos2(body_rect.right() + 8.0, body_rect.top()),
                    pos2(body_rect.right() + 8.0, body_rect.top() + 20.0),
                ],
                glass_stroke,
            );
            // Volume graduation marks (schematic).
            for index in 1..=4 {
                let y = body_rect.top() + (body_rect.height() - 12.0) * (index as f32 / 5.0) + 6.0;
                painter.line_segment(
                    [
                        pos2(body_rect.right() - 22.0, y),
                        pos2(body_rect.right() - 6.0, y),
                    ],
                    Stroke::new(1.0, glass),
                );
            }
            liquid
        }
        VesselKind::Flask => {
            let neck_w = (width * 0.16).clamp(42.0, 64.0);
            let body_w = (width * 0.60).clamp(170.0, 260.0);
            let neck_bottom = top_y + body_height * 0.34;
            let body_top = neck_bottom + body_height * 0.18;
            let points = vec![
                pos2(center_x - neck_w / 2.0, top_y),
                pos2(center_x + neck_w / 2.0, top_y),
                pos2(center_x + neck_w / 2.0, neck_bottom),
                pos2(center_x + body_w / 2.0, body_top + 22.0),
                pos2(center_x + body_w / 2.0, bottom_y),
                pos2(center_x - body_w / 2.0, bottom_y),
                pos2(center_x - body_w / 2.0, body_top + 22.0),
                pos2(center_x - neck_w / 2.0, neck_bottom),
            ];
            painter.add(Shape::convex_polygon(
                points.clone(),
                Color32::from_rgba_unmultiplied(35, 42, 50, 90),
                glass_stroke,
            ));
            // Approximate liquid in the lower body as a trapezoid clipped by
            // the conical shoulders.
            let left_at = |y: f32| -> f32 {
                if y >= body_top + 22.0 {
                    center_x - body_w / 2.0
                } else {
                    let t = ((y - neck_bottom) / (body_top + 22.0 - neck_bottom)).clamp(0.0, 1.0);
                    center_x - (neck_w / 2.0 + (body_w / 2.0 - neck_w / 2.0) * t)
                }
            };
            let right_at = |y: f32| -> f32 {
                if y >= body_top + 22.0 {
                    center_x + body_w / 2.0
                } else {
                    let t = ((y - neck_bottom) / (body_top + 22.0 - neck_bottom)).clamp(0.0, 1.0);
                    center_x + (neck_w / 2.0 + (body_w / 2.0 - neck_w / 2.0) * t)
                }
            };
            let liquid_top = liquid_top_y.max(neck_bottom + 2.0);
            let liquid_points = vec![
                pos2(left_at(liquid_top) + 4.0, liquid_top),
                pos2(right_at(liquid_top) - 4.0, liquid_top),
                pos2(center_x + body_w / 2.0 - 5.0, bottom_y - 5.0),
                pos2(center_x - body_w / 2.0 + 5.0, bottom_y - 5.0),
            ];
            painter.add(Shape::convex_polygon(
                liquid_points,
                liquid_color,
                Stroke::NONE,
            ));
            painter.line_segment(
                [
                    pos2(center_x - neck_w / 2.0 - 6.0, top_y),
                    pos2(center_x - neck_w / 2.0 - 6.0, top_y + 12.0),
                ],
                glass_stroke,
            );
            for index in 1..=4 {
                let y = body_top + 22.0 + (bottom_y - body_top - 22.0) * (index as f32 / 5.0);
                painter.line_segment(
                    [
                        pos2(center_x + body_w / 2.0 - 24.0, y),
                        pos2(center_x + body_w / 2.0 - 8.0, y),
                    ],
                    Stroke::new(1.0, glass),
                );
            }
            Rect::from_min_max(
                pos2(center_x - body_w / 2.0 + 8.0, liquid_top + 4.0),
                pos2(center_x + body_w / 2.0 - 8.0, bottom_y - 8.0),
            )
        }
        VesselKind::TestTube => {
            let tube_w = (width * 0.22).clamp(48.0, 72.0);
            let tube_top = top_y + 10.0;
            let tube_rect = Rect::from_min_max(
                pos2(center_x - tube_w / 2.0, tube_top),
                pos2(center_x + tube_w / 2.0, bottom_y),
            );
            painter.rect_filled(
                tube_rect,
                tube_w * 0.42,
                Color32::from_rgba_unmultiplied(35, 42, 50, 90),
            );
            let liquid = Rect::from_min_max(
                pos2(
                    tube_rect.left() + 4.0,
                    liquid_top_y.max(tube_rect.top() + tube_w * 0.3),
                ),
                pos2(tube_rect.right() - 4.0, tube_rect.bottom() - 4.0),
            );
            painter.rect_filled(liquid, tube_w * 0.4, liquid_color);
            painter.rect_stroke(tube_rect, tube_w * 0.42, glass_stroke, StrokeKind::Inside);
            for index in 1..=4 {
                let y = tube_rect.top() + tube_rect.height() * (0.2 + index as f32 * 0.15);
                painter.line_segment(
                    [
                        pos2(tube_rect.right() - 12.0, y),
                        pos2(tube_rect.right() - 3.0, y),
                    ],
                    Stroke::new(1.0, glass),
                );
            }
            liquid
        }
        VesselKind::RoundBottomFlask => {
            let neck_w = (width * 0.14).clamp(34.0, 54.0);
            let bulb_r = (width * 0.28).clamp(74.0, 112.0);
            let neck_bottom = top_y + body_height * 0.34;
            let bulb_center = pos2(center_x, bottom_y - bulb_r * 0.72);
            let neck = Rect::from_min_max(
                pos2(center_x - neck_w / 2.0, top_y),
                pos2(center_x + neck_w / 2.0, neck_bottom + 10.0),
            );
            painter.rect_filled(
                neck.union(Rect::from_center_size(
                    bulb_center,
                    vec2(bulb_r * 2.0, bulb_r * 2.0),
                )),
                bulb_r,
                Color32::from_rgba_unmultiplied(35, 42, 50, 90),
            );
            painter.circle_stroke(bulb_center, bulb_r, glass_stroke);
            painter.rect_stroke(neck, 4.0, glass_stroke, StrokeKind::Inside);
            // Liquid fills the spherical bulb below the schematic liquid level.
            let liquid_top = (liquid_top_y + body_height * 0.16)
                .max(bulb_center.y - bulb_r + 8.0)
                .min(bulb_center.y + bulb_r - 4.0);
            let dy = (liquid_top - bulb_center.y) / bulb_r;
            let angle = (-dy).clamp(-1.0, 1.0).asin();
            let mut points = vec![
                pos2(bulb_center.x - (bulb_r - 4.0) * angle.cos(), liquid_top),
                pos2(bulb_center.x + (bulb_r - 4.0) * angle.cos(), liquid_top),
            ];
            let steps = 20usize;
            for step in 0..=steps {
                let theta =
                    angle + (std::f32::consts::PI - 2.0 * angle) * step as f32 / steps as f32;
                points.push(pos2(
                    bulb_center.x + (bulb_r - 4.0) * theta.cos(),
                    bulb_center.y + (bulb_r - 4.0) * theta.sin(),
                ));
            }
            painter.add(Shape::convex_polygon(points, liquid_color, Stroke::NONE));
            for index in 1..=3 {
                let y = bulb_center.y - bulb_r * 0.15 + bulb_r * 0.35 * index as f32;
                painter.line_segment(
                    [
                        pos2(center_x + bulb_r - 20.0, y),
                        pos2(center_x + bulb_r - 6.0, y),
                    ],
                    Stroke::new(1.0, glass),
                );
            }
            Rect::from_center_size(bulb_center, vec2(bulb_r * 1.6, bulb_r * 1.3))
        }
    };

    // Solid deposit layer (schematic).
    if effects_enabled && scene.solid_mol > 1.0e-12 {
        let layer_height = (scene.solid_mol * 90.0).clamp(4.0, 22.0) as f32;
        let layer = Rect::from_min_max(
            pos2(
                liquid_rect.left() + 2.0,
                liquid_rect.bottom() - layer_height,
            ),
            pos2(liquid_rect.right() - 2.0, liquid_rect.bottom() - 1.0),
        );
        painter.rect_filled(
            layer,
            3.0,
            Color32::from_rgba_unmultiplied(230, 228, 215, 205),
        );
    }
    // Precipitate particles (schematic).
    if effects_enabled && scene.solid_mol > 1.0e-12 {
        let count = (scene.solid_mol * 50_000.0).clamp(4.0, 60.0) as usize;
        for index in 0..count {
            let fx = ((index as f32 * 0.618_034) % 1.0).clamp(0.05, 0.95);
            let fy = ((index as f32 * 0.381_966) % 1.0).clamp(0.0, 0.28);
            let x = liquid_rect.left() + liquid_rect.width() * fx;
            let y = liquid_rect.bottom() - liquid_rect.height() * fy - 6.0;
            painter.circle_filled(
                pos2(x, y),
                2.0 + (index % 3) as f32 * 0.6,
                Color32::from_rgb(240, 240, 235),
            );
        }
    }
    // Headspace gas cloud/dots (schematic) when gas pressure is computed.
    if effects_enabled
        && let Some(pressure) = scene.gas_pressure_pa
        && pressure > 1.0e-3
    {
        let head_top = top_y + 12.0;
        let head_bottom = (liquid_top_y - 6.0).max(head_top + 8.0);
        let dots = (scene.gas_mol * 4000.0).clamp(3.0, 18.0) as usize;
        for index in 0..dots {
            let fx = ((index as f32 * 0.618_034 + 0.13) % 1.0).clamp(0.12, 0.88);
            let fy = ((index as f32 * 0.381_966 + 0.2) % 1.0).clamp(0.1, 0.9);
            let x = liquid_rect.left() + liquid_rect.width() * fx;
            let y = head_bottom - (head_bottom - head_top) * fy;
            painter.circle_filled(
                pos2(x, y),
                1.6 + (index % 3) as f32 * 0.5,
                Color32::from_rgba_unmultiplied(210, 230, 245, 115),
            );
        }
    }
    // Bubbles: animated upward from computed gas amount.
    if effects_enabled && has_bubbles {
        let count = (scene.gas_mol * 6_000.0).clamp(4.0, 36.0) as usize;
        for index in 0..count {
            let phase = (time * 0.45 + index as f32 * 0.37).fract();
            let fx = ((index as f32 * 0.754_877 + (time * 0.2 + index as f32).sin() * 0.12)
                .rem_euclid(1.0))
            .clamp(0.08, 0.92);
            let x = liquid_rect.left() + liquid_rect.width() * fx;
            let y = liquid_rect.bottom() - phase * liquid_rect.height() * 0.85;
            painter.circle_stroke(
                pos2(x, y),
                2.5 + (index % 4) as f32 * 0.7,
                Stroke::new(1.2, Color32::from_rgba_unmultiplied(235, 245, 255, 190)),
            );
        }
    }
    // Stir bar / rotation mark.
    let stir_center = pos2(center_x, bottom_y - 16.0);
    painter.line_segment(
        [
            pos2(stir_center.x - 24.0, stir_center.y),
            pos2(stir_center.x + 24.0, stir_center.y),
        ],
        Stroke::new(4.0, Color32::from_rgb(120, 130, 145)),
    );
    if stirring && effects_enabled && stirring_rpm > 0.0 {
        let angle = time * 3.0 * rpm_factor;
        let dx = angle.cos() * 20.0;
        let dy = angle.sin() * 5.0;
        painter.line_segment(
            [
                pos2(stir_center.x - dx, stir_center.y - dy),
                pos2(stir_center.x + dx, stir_center.y + dy),
            ],
            Stroke::new(2.0, Color32::from_rgb(210, 220, 230)),
        );
        // Schematic vortex ripples on the liquid surface.
        let ripple_y = liquid_rect.top() + 6.0;
        for ripple in 0..2 {
            let phase = time * 1.6 * rpm_factor + ripple as f32 * 1.7;
            let rx = liquid_rect.width() * (0.22 + 0.08 * ripple as f32);
            let ry = 4.0 + ripple as f32 * 2.0;
            let mut points = Vec::new();
            for step in 0..=24 {
                let theta = std::f32::consts::TAU * step as f32 / 24.0;
                let wobble = 1.0 + 0.08 * (theta * 3.0 + phase).sin();
                points.push(pos2(
                    center_x + rx * wobble * theta.cos(),
                    ripple_y + ry * wobble * theta.sin(),
                ));
            }
            painter.add(Shape::line(
                points,
                Stroke::new(1.1, Color32::from_rgba_unmultiplied(235, 245, 255, 130)),
            ));
        }
    }
    // Heater glow.
    if heater_on {
        let pulse = if effects_enabled {
            0.65 + 0.35 * (time * 4.0).sin().abs()
        } else {
            0.8
        };
        let glow_color =
            Color32::from_rgba_unmultiplied(255, (125.0 * pulse) as u8, 50, (150.0 * pulse) as u8);
        painter.line_segment(
            [
                pos2(center_x - width * 0.28, table_y - 12.0),
                pos2(center_x + width * 0.28, table_y - 12.0),
            ],
            Stroke::new(6.0, glow_color),
        );
    }
    // Labels
    painter.text(
        pos2(rect.center().x, rect.top() + 4.0),
        Align2::CENTER_TOP,
        match vessel {
            VesselKind::Beaker => "Beaker (schematic)",
            VesselKind::Flask => "Erlenmeyer flask (schematic)",
            VesselKind::TestTube => "Test tube (schematic)",
            VesselKind::RoundBottomFlask => "Round-bottom flask (schematic)",
        },
        FontId::proportional(12.0),
        Color32::from_gray(190),
    );
    if let Some(footer) = &scene.footer {
        painter.text(
            pos2(rect.center().x, rect.bottom() - 14.0),
            Align2::CENTER_BOTTOM,
            footer,
            FontId::proportional(11.5),
            Color32::from_gray(180),
        );
    }
    if let Some(temperature_k) = scene.temperature_k {
        painter.text(
            pos2(rect.center().x, rect.top() + 20.0),
            Align2::CENTER_TOP,
            format!(
                "T = {temperature_k:.2} K ({:.1} °C) · stir {:.0} rpm",
                temperature_k - 273.15,
                scene.stirring_rpm
            ),
            FontId::proportional(11.0),
            Color32::from_gray(170),
        );
    }
    if let Some(hover) = &scene.hover_text {
        response.on_hover_text(hover)
    } else {
        response
    }
}

/// One species entry used in the 2D gas/condensed chamber.
#[derive(Debug, Clone)]
pub struct ChamberSpecies {
    /// Display label (species id).
    pub label: String,
    /// Amount in moles.
    pub amount_mol: f64,
    /// Illustrative particle/layer colour.
    pub color: Color32,
}

/// Scene description for the 2D gas/condensed equilibrium chamber.
#[derive(Debug, Clone)]
pub struct GasChamberScene {
    /// Computed temperature in K.
    pub temperature_k: f64,
    /// Computed pressure in Pa.
    pub pressure_pa: f64,
    /// Gas species sorted or unsorted; proportions drive particles.
    pub gas_species: Vec<ChamberSpecies>,
    /// Condensed phases; present amounts deposit at the chamber floor.
    pub condensed_phases: Vec<ChamberSpecies>,
    /// Total gas amount in mol.
    pub total_gas_mol: f64,
    /// Optional hover text with calculated values.
    pub hover_text: Option<String>,
}

/// Illustrative particle colours for gas/condensed species.
#[must_use]
pub fn chamber_species_color(index: usize) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(110, 205, 255),
        Color32::from_rgb(255, 178, 86),
        Color32::from_rgb(130, 230, 160),
        Color32::from_rgb(205, 160, 255),
        Color32::from_rgb(255, 230, 110),
        Color32::from_rgb(255, 130, 130),
        Color32::from_rgb(120, 225, 215),
        Color32::from_rgb(245, 165, 220),
    ];
    PALETTE[index % PALETTE.len()]
}

fn wrap_coord(value: f32, span: f32) -> f32 {
    if span <= 0.0 {
        return 0.0;
    }
    let folded = value.rem_euclid(2.0 * span);
    if folded <= span {
        folded
    } else {
        2.0 * span - folded
    }
}

/// Draw an interactive schematic 2D gas/condensed chamber.
///
/// The returned response uses click-and-drag sensing; callers may read
/// `response.drag_delta().y` to implement drag-to-heat interaction. The visual
/// particles and condensed deposit are schematic only and never alter the
/// computed equilibrium.
pub fn draw_gas_chamber(ui: &mut Ui, scene: &GasChamberScene) -> egui::Response {
    let width = ui.available_width().clamp(280.0, 430.0);
    let (response, painter) = ui.allocate_painter(vec2(width, 310.0), Sense::click_and_drag());
    let rect = response.rect;
    let time = ui.input(|input| input.time) as f32;
    if scene.total_gas_mol > 1.0e-15 || !scene.condensed_phases.is_empty() {
        ui.ctx().request_repaint();
    }
    let chamber = Rect::from_min_max(
        pos2(rect.left() + 42.0, rect.top() + 34.0),
        pos2(rect.right() - 42.0, rect.bottom() - 42.0),
    );

    // Temperature-tinted chamber background (cool blue to hot amber).
    let t_norm = ((scene.temperature_k - 300.0) / 3000.0).clamp(0.0, 1.0) as f32;
    let background = Color32::from_rgba_unmultiplied(
        (28.0 + 80.0 * t_norm) as u8,
        (36.0 + 24.0 * (1.0 - t_norm)) as u8,
        (52.0 - 20.0 * t_norm) as u8,
        210,
    );
    painter.rect_filled(chamber, 10.0, background);
    painter.rect_stroke(
        chamber,
        10.0,
        Stroke::new(2.0, Color32::from_rgb(170, 195, 215)),
        StrokeKind::Inside,
    );
    // Chamber wall ticks.
    for index in 1..=4 {
        let y = chamber.top() + chamber.height() * index as f32 / 5.0;
        painter.line_segment(
            [pos2(chamber.left() - 7.0, y), pos2(chamber.left(), y)],
            Stroke::new(1.0, Color32::from_rgb(120, 140, 155)),
        );
    }

    // Condensed phase layers at the bottom of the chamber.
    let condensed_total: f64 = scene
        .condensed_phases
        .iter()
        .map(|phase| phase.amount_mol.max(0.0))
        .sum();
    let mut layer_bottom = chamber.bottom() - 3.0;
    if condensed_total > 1.0e-12 {
        let stack_height = (condensed_total.sqrt() * 34.0).clamp(5.0, 34.0) as f32;
        for phase in &scene.condensed_phases {
            if phase.amount_mol <= 1.0e-12 || condensed_total <= 0.0 {
                continue;
            }
            let fraction = (phase.amount_mol / condensed_total) as f32;
            let height = (stack_height * fraction).max(2.0);
            let layer = Rect::from_min_max(
                pos2(chamber.left() + 4.0, layer_bottom - height),
                pos2(chamber.right() - 4.0, layer_bottom),
            );
            painter.rect_filled(layer, 2.0, phase.color);
            if height >= 8.0 {
                painter.text(
                    layer.center(),
                    Align2::CENTER_CENTER,
                    &phase.label,
                    FontId::proportional(9.5),
                    Color32::from_rgb(20, 24, 30),
                );
            }
            layer_bottom -= height;
        }
    }

    // Gas particles: colour shares and count follow computed mole amounts.
    let condensed_height = if condensed_total > 1.0e-12 {
        (condensed_total.sqrt() * 34.0).clamp(5.0, 34.0) as f32
    } else {
        0.0
    };
    let gas_floor = chamber.bottom() - 6.0 - condensed_height;
    let active: Vec<&ChamberSpecies> = scene
        .gas_species
        .iter()
        .filter(|species| species.amount_mol > 1.0e-12)
        .collect();
    let total: f64 = active.iter().map(|species| species.amount_mol).sum();
    if total > 0.0 && gas_floor > chamber.top() + 8.0 {
        let target = ((total * 250.0).sqrt() * 46.0).clamp(10.0, 110.0) as usize;
        let mut particle_index = 0usize;
        for species in &active {
            let share = (species.amount_mol / total) as f32;
            let count = ((target as f32 * share).round() as usize).max(1);
            for local in 0..count {
                let seed = (particle_index * 37 + local * 101 + 17) as f32;
                let base_x = ((seed * 0.618_034) % 1.0).clamp(0.04, 0.96);
                let base_y = ((seed * 0.381_966 + 0.27) % 1.0).clamp(0.05, 0.95);
                let speed = (scene.temperature_k / 1000.0).sqrt().clamp(0.2, 3.0) as f32;
                let phase_x = base_x + time * 0.18 * speed * (0.6 + (local % 5) as f32 * 0.14);
                let phase_y = base_y + time * 0.13 * speed * (0.5 + (local % 3) as f32 * 0.21);
                let fx = wrap_coord(phase_x, 1.0);
                let fy = wrap_coord(phase_y, 1.0);
                let x = chamber.left() + 8.0 + (chamber.width() - 16.0) * fx;
                let y = chamber.top() + 8.0 + (gas_floor - chamber.top() - 14.0) * fy;
                let radius = 2.1 + (local % 4) as f32 * 0.55;
                painter.circle_filled(pos2(x, y), radius, species.color);
            }
            particle_index += count;
        }
    }

    // Thermometer bar on the left.
    let thermo = Rect::from_min_max(
        pos2(rect.left() + 8.0, chamber.top() + 8.0),
        pos2(rect.left() + 26.0, chamber.bottom() - 8.0),
    );
    painter.rect_filled(
        thermo,
        6.0,
        Color32::from_rgba_unmultiplied(30, 36, 44, 220),
    );
    painter.rect_stroke(
        thermo,
        6.0,
        Stroke::new(1.0, Color32::from_rgb(150, 170, 185)),
        StrokeKind::Inside,
    );
    let fill_fraction = t_norm;
    let fill_height = thermo.height() * fill_fraction;
    let fill = Rect::from_min_max(
        pos2(thermo.left() + 3.0, thermo.bottom() - 3.0 - fill_height),
        pos2(thermo.right() - 3.0, thermo.bottom() - 3.0),
    );
    let fill_color = Color32::from_rgb(
        (90.0 + 165.0 * fill_fraction) as u8,
        (170.0 - 90.0 * fill_fraction) as u8,
        (235.0 - 190.0 * fill_fraction) as u8,
    );
    painter.rect_filled(fill, 4.0, fill_color);
    painter.text(
        pos2(thermo.center().x, thermo.top() - 4.0),
        Align2::CENTER_BOTTOM,
        "T",
        FontId::proportional(10.5),
        Color32::from_gray(190),
    );

    // Pressure gauge on the right.
    let gauge_center = pos2(rect.right() - 21.0, chamber.center().y);
    let gauge_radius = 14.0;
    painter.circle_stroke(
        gauge_center,
        gauge_radius,
        Stroke::new(2.0, Color32::from_rgb(150, 170, 185)),
    );
    let pressure_norm = ((scene.pressure_pa.max(0.0).log10() - 1.0) / 8.0).clamp(0.0, 1.0) as f32;
    let needle_angle = std::f32::consts::PI * (1.0 - pressure_norm);
    painter.line_segment(
        [
            gauge_center,
            pos2(
                gauge_center.x + gauge_radius * needle_angle.cos(),
                gauge_center.y - gauge_radius * needle_angle.sin(),
            ),
        ],
        Stroke::new(2.0, Color32::from_rgb(255, 180, 90)),
    );
    painter.circle_filled(gauge_center, 2.5, Color32::from_rgb(220, 230, 240));
    painter.text(
        pos2(gauge_center.x, chamber.bottom() - 26.0),
        Align2::CENTER_TOP,
        "P",
        FontId::proportional(10.5),
        Color32::from_gray(190),
    );

    // Titles/readouts.
    painter.text(
        pos2(rect.center().x, rect.top() + 4.0),
        Align2::CENTER_TOP,
        "Gas / condensed chamber (schematic)",
        FontId::proportional(12.0),
        Color32::from_gray(195),
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 22.0),
        Align2::CENTER_BOTTOM,
        format!(
            "T = {:.1} K ({:.1} °C) · P = {:.4e} Pa · n_gas = {:.3e} mol",
            scene.temperature_k,
            scene.temperature_k - 273.15,
            scene.pressure_pa,
            scene.total_gas_mol
        ),
        FontId::proportional(10.5),
        Color32::from_gray(185),
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 10.0),
        Align2::CENTER_BOTTOM,
        "drag up/down inside the chamber to change temperature",
        FontId::proportional(10.0),
        Color32::from_gray(140),
    );

    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if let Some(hover) = &scene.hover_text {
        response.on_hover_text(hover)
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn shared_vessel_and_gas_chamber_render_headlessly() {
        let ctx = egui::Context::default();
        let mut scene = VesselScene::new(VesselKind::Flask);
        scene.temperature_k = Some(323.15);
        scene.gas_mol = 0.02;
        scene.solid_mol = 0.001;
        scene.stirring = true;
        scene.stirring_rpm = 900.0;
        scene.heater_on = true;
        scene.footer = Some("gas 2.0e-2 mol".to_owned());
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let response = draw_vessel(ui, &scene);
            assert!(response.rect.height() > 100.0);
            let chamber = GasChamberScene {
                temperature_k: 1200.0,
                pressure_pa: 100_000.0,
                gas_species: vec![
                    ChamberSpecies {
                        label: "CO2".to_owned(),
                        amount_mol: 0.03,
                        color: chamber_species_color(0),
                    },
                    ChamberSpecies {
                        label: "H2O".to_owned(),
                        amount_mol: 0.01,
                        color: chamber_species_color(1),
                    },
                ],
                condensed_phases: vec![ChamberSpecies {
                    label: "C(gr)".to_owned(),
                    amount_mol: 0.002,
                    color: Color32::from_gray(220),
                }],
                total_gas_mol: 0.04,
                hover_text: Some("computed state".to_owned()),
            };
            let response = draw_gas_chamber(ui, &chamber);
            assert!(response.rect.height() > 100.0);
        });
        output.textures_delta.clear();
    }
}
