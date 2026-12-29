//! Embedded game-bench configuration and interaction curves.
//!
//! These files contain game conventions only. Scientific values always come
//! from the equilibrium solver and approved data packs.

use std::collections::BTreeSet;

use serde::Deserialize;

/// Equilibrium pack used by the game bench in M-A.
pub const GAME_PACK_KEY: &str = crate::packs::M6_LAB_PACK_KEY;

/// One parsed colour in sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbColour {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl RgbColour {
    /// Parse `#rrggbb`.
    pub fn parse_hex(text: &str) -> Result<Self, String> {
        let hex = text
            .strip_prefix('#')
            .ok_or_else(|| format!("colour `{text}` must start with `#`"))?;
        if hex.len() != 6 || !hex.is_ascii() {
            return Err(format!("colour `{text}` must have six hex digits"));
        }
        let byte = |range: std::ops::Range<usize>| -> Result<u8, String> {
            u8::from_str_radix(&hex[range], 16)
                .map_err(|_| format!("colour `{text}` contains non-hex digits"))
        };
        Ok(Self {
            r: byte(0..2)?,
            g: byte(2..4)?,
            b: byte(4..6)?,
        })
    }
}

/// One bottle recipe on the shelf.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BottleSpec {
    /// Stable bottle id.
    pub id: String,
    /// Label printed on the bottle.
    pub label: String,
    /// Neutral reagent formula passed to the engine.
    pub formula: String,
    /// Labelled concentration in mol/L (moles delivered per litre).
    pub concentration_mol_per_l: f64,
    /// Game bottle fill in millilitres.
    pub fill_ml: f64,
    /// Cosmetic cap colour.
    pub cap_colour: String,
    /// Shelf order.
    pub shelf_order: u32,
    /// Short provenance note.
    #[serde(default)]
    pub note: String,
}

/// Parsed bottle with validated colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Bottle {
    /// Stable bottle id.
    pub id: String,
    /// Label printed on the bottle.
    pub label: String,
    /// Neutral reagent formula passed to the engine.
    pub formula: String,
    /// Labelled concentration in mol/L.
    pub concentration_mol_per_l: f64,
    /// Game bottle fill in millilitres.
    pub fill_ml: f64,
    /// Cosmetic cap colour.
    pub cap_colour: RgbColour,
    /// Shelf order.
    pub shelf_order: u32,
    /// Short provenance note.
    pub note: String,
}

impl Bottle {
    /// Moles delivered by a volume increment in millilitres.
    #[must_use]
    pub fn moles_for_ml(&self, volume_ml: f64) -> f64 {
        self.concentration_mol_per_l * volume_ml / 1000.0
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BottlesFile {
    schema_version: u32,
    set_by: String,
    note: String,
    bottle: Vec<BottleSpec>,
}

/// One knot of a piecewise-linear flow curve.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FlowKnot {
    /// Tilt angle in degrees.
    pub tilt_deg: f64,
    /// Flow in millilitres per second.
    pub flow_ml_per_s: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FlowFile {
    schema_version: u32,
    set_by: String,
    note: String,
    min_tilt_deg: f64,
    max_tilt_deg: f64,
    bottle_curve: Vec<FlowKnot>,
    water_curve: Vec<FlowKnot>,
}

/// Validated flow configuration.
#[derive(Debug, Clone, PartialEq)]
pub struct FlowConfig {
    /// Tilt below which no liquid flows.
    pub min_tilt_deg: f64,
    /// Maximum representable tilt.
    pub max_tilt_deg: f64,
    /// Reagent bottle response curve.
    pub bottle_curve: Vec<FlowKnot>,
    /// Wash-bottle response curve.
    pub water_curve: Vec<FlowKnot>,
}

impl FlowConfig {
    /// Flow in mL/s for a tilt in degrees.
    #[must_use]
    pub fn flow_ml_per_s(&self, curve: &[FlowKnot], tilt_deg: f64) -> f64 {
        if !tilt_deg.is_finite() || tilt_deg <= self.min_tilt_deg {
            return 0.0;
        }
        let tilt = tilt_deg.clamp(0.0, self.max_tilt_deg);
        for pair in curve.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if tilt <= b.tilt_deg {
                let span = b.tilt_deg - a.tilt_deg;
                if span <= 0.0 {
                    return b.flow_ml_per_s.max(0.0);
                }
                let t = ((tilt - a.tilt_deg) / span).clamp(0.0, 1.0);
                return (a.flow_ml_per_s + t * (b.flow_ml_per_s - a.flow_ml_per_s)).max(0.0);
            }
        }
        curve.last().map_or(0.0, |knot| knot.flow_ml_per_s.max(0.0))
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SimFile {
    schema_version: u32,
    set_by: String,
    note: String,
    fixed_step_ms: u32,
    transition_ms: u32,
    tool_return_ms: u32,
    graph_pen_ms: u32,
    graph_max_points: u32,
}

/// Validated timing settings.
#[derive(Debug, Clone, PartialEq)]
pub struct SimConfig {
    /// Fixed engine step in milliseconds.
    pub fixed_step_ms: u32,
    /// Easing duration for computed-state transitions.
    pub transition_ms: u32,
    /// Cosmetic tool-return duration.
    pub tool_return_ms: u32,
    /// Cosmetic pH graph pen easing.
    pub graph_pen_ms: u32,
    /// Maximum number of graph points.
    pub graph_max_points: u32,
}

impl SimConfig {
    /// Fixed engine increment in seconds.
    #[must_use]
    pub fn fixed_step_s(&self) -> f64 {
        f64::from(self.fixed_step_ms) / 1000.0
    }

    /// Easing alpha after `elapsed_s` seconds, clamped to 0..=1.
    #[must_use]
    pub fn ease(&self, elapsed_s: f64) -> f32 {
        if !elapsed_s.is_finite() || elapsed_s <= 0.0 {
            return 0.0;
        }
        let duration = f64::from(self.transition_ms) / 1000.0;
        if duration <= 0.0 || elapsed_s >= duration {
            return 1.0;
        }
        let t = (elapsed_s / duration).clamp(0.0, 1.0);
        // Smoothstep easing: zero slope at both ends.
        (t * t * (3.0 - 2.0 * t)) as f32
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolsFile {
    schema_version: u32,
    set_by: String,
    note: String,
    bench_temperature_k: f64,
    bench_pressure_pa: f64,
    initial_vessel: String,
    initial_fill_ml: f64,
    vessel: std::collections::BTreeMap<String, VesselFile>,
    wash_bottle: WashBottleFile,
    ph_probe: ProbeFile,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VesselFile {
    label: String,
    capacity_ml: f64,
    width_ratio: f64,
    height_ratio: f64,
    style: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WashBottleFile {
    label: String,
    capacity_ml: f64,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeFile {
    label: String,
    note: String,
}

/// Visual vessel style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselStyle {
    /// Straight-walled beaker.
    Beaker,
    /// Conical Erlenmeyer flask.
    Flask,
}

/// One bench vessel.
#[derive(Debug, Clone, PartialEq)]
pub struct VesselSpec {
    /// Stable vessel id.
    pub id: String,
    /// Display label.
    pub label: String,
    /// Capacity in millilitres.
    pub capacity_ml: f64,
    /// Width fraction of the scene.
    pub width_ratio: f32,
    /// Height fraction of the scene.
    pub height_ratio: f32,
    /// Visual style.
    pub style: VesselStyle,
}

/// Wash-bottle tool settings.
#[derive(Debug, Clone, PartialEq)]
pub struct WashBottleSpec {
    /// Display label.
    pub label: String,
    /// Capacity in millilitres.
    pub capacity_ml: f64,
    /// Provenance note.
    pub note: String,
}

/// All validated game data.
#[derive(Debug, Clone, PartialEq)]
pub struct GameData {
    /// Free-text author of the data set.
    pub set_by: String,
    /// Flow curves.
    pub flow: FlowConfig,
    /// Timing settings.
    pub sim: SimConfig,
    /// Reagents on the shelf.
    pub bottles: Vec<Bottle>,
    /// Bench temperature in kelvin.
    pub bench_temperature_k: f64,
    /// Bench pressure in pascal.
    pub bench_pressure_pa: f64,
    /// Vessels keyed by id.
    pub vessels: Vec<VesselSpec>,
    /// Initial vessel id.
    pub initial_vessel: String,
    /// Initial water fill in millilitres.
    pub initial_fill_ml: f64,
    /// Wash bottle.
    pub wash_bottle: WashBottleSpec,
    /// pH probe label.
    pub ph_probe_label: String,
    /// pH probe provenance note.
    pub ph_probe_note: String,
}

impl GameData {
    /// Load all embedded game data.
    pub fn load_embedded() -> Result<Self, String> {
        Self::parse(
            include_str!("../../../../data/game/sim.toml"),
            include_str!("../../../../data/game/flow.toml"),
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
        )
    }

    /// Parse and validate all four configuration files.
    pub fn parse(
        sim_toml: &str,
        flow_toml: &str,
        bottles_toml: &str,
        tools_toml: &str,
    ) -> Result<Self, String> {
        let sim_file: SimFile =
            toml::from_str(sim_toml).map_err(|error| format!("sim.toml: {error}"))?;
        let flow_file: FlowFile =
            toml::from_str(flow_toml).map_err(|error| format!("flow.toml: {error}"))?;
        let bottles_file: BottlesFile =
            toml::from_str(bottles_toml).map_err(|error| format!("bottles.toml: {error}"))?;
        let tools_file: ToolsFile =
            toml::from_str(tools_toml).map_err(|error| format!("tools.toml: {error}"))?;
        for (name, version) in [
            ("sim.toml", sim_file.schema_version),
            ("flow.toml", flow_file.schema_version),
            ("bottles.toml", bottles_file.schema_version),
            ("tools.toml", tools_file.schema_version),
        ] {
            if version != 1 {
                return Err(format!(
                    "{name}: unsupported schema_version {version}; expected 1"
                ));
            }
        }
        for (name, set_by, note) in [
            ("sim.toml", &sim_file.set_by, &sim_file.note),
            ("flow.toml", &flow_file.set_by, &flow_file.note),
            ("bottles.toml", &bottles_file.set_by, &bottles_file.note),
            ("tools.toml", &tools_file.set_by, &tools_file.note),
        ] {
            if set_by.trim().is_empty() || note.trim().is_empty() {
                return Err(format!("{name}: set_by and note must not be empty"));
            }
        }
        let sim = SimConfig {
            fixed_step_ms: sim_file.fixed_step_ms,
            transition_ms: sim_file.transition_ms,
            tool_return_ms: sim_file.tool_return_ms,
            graph_pen_ms: sim_file.graph_pen_ms,
            graph_max_points: sim_file.graph_max_points,
        };
        if sim.fixed_step_ms == 0 || sim.fixed_step_ms > 1000 {
            return Err("sim.toml: fixed_step_ms must be in 1..=1000".to_owned());
        }
        if !(500..=2000).contains(&sim.transition_ms) {
            return Err("sim.toml: transition_ms must stay in 500..=2000".to_owned());
        }
        if sim.tool_return_ms > 1000 {
            return Err("sim.toml: tool_return_ms must be <= 1000".to_owned());
        }
        if sim.graph_max_points < 2 {
            return Err("sim.toml: graph_max_points must be at least 2".to_owned());
        }

        validate_curve("flow.toml bottle_curve", &flow_file.bottle_curve)?;
        validate_curve("flow.toml water_curve", &flow_file.water_curve)?;
        if !flow_file.min_tilt_deg.is_finite()
            || !flow_file.max_tilt_deg.is_finite()
            || flow_file.min_tilt_deg < 0.0
            || flow_file.max_tilt_deg <= flow_file.min_tilt_deg
        {
            return Err("flow.toml: invalid tilt limits".to_owned());
        }
        if flow_file
            .bottle_curve
            .last()
            .is_some_and(|knot| knot.tilt_deg < flow_file.max_tilt_deg)
            || flow_file
                .water_curve
                .last()
                .is_some_and(|knot| knot.tilt_deg < flow_file.max_tilt_deg)
        {
            return Err("flow.toml: curves must reach max_tilt_deg".to_owned());
        }
        let flow = FlowConfig {
            min_tilt_deg: flow_file.min_tilt_deg,
            max_tilt_deg: flow_file.max_tilt_deg,
            bottle_curve: flow_file.bottle_curve,
            water_curve: flow_file.water_curve,
        };

        let mut ids = BTreeSet::new();
        let mut bottles = Vec::with_capacity(bottles_file.bottle.len());
        for spec in bottles_file.bottle {
            if spec.id.trim().is_empty() || !ids.insert(spec.id.clone()) {
                return Err(format!("bottles.toml: duplicate or empty id `{}`", spec.id));
            }
            if spec.label.trim().is_empty() || spec.formula.trim().is_empty() {
                return Err(format!(
                    "bottles.toml: bottle `{}` needs label and formula",
                    spec.id
                ));
            }
            if !spec.fill_ml.is_finite() || spec.fill_ml <= 0.0 {
                return Err(format!(
                    "bottles.toml: bottle `{}` fill_ml must be finite and positive",
                    spec.id
                ));
            }
            if !spec.concentration_mol_per_l.is_finite() || spec.concentration_mol_per_l <= 0.0 {
                return Err(format!(
                    "bottles.toml: bottle `{}` concentration must be finite and positive",
                    spec.id
                ));
            }
            bottles.push(Bottle {
                id: spec.id,
                label: spec.label,
                formula: spec.formula,
                concentration_mol_per_l: spec.concentration_mol_per_l,
                fill_ml: spec.fill_ml,
                cap_colour: RgbColour::parse_hex(&spec.cap_colour)
                    .map_err(|error| format!("bottles.toml: {error}"))?,
                shelf_order: spec.shelf_order,
                note: spec.note,
            });
        }
        bottles.sort_by_key(|bottle| (bottle.shelf_order, bottle.id.clone()));

        if !tools_file.bench_temperature_k.is_finite() || tools_file.bench_temperature_k <= 0.0 {
            return Err("tools.toml: bench_temperature_k must be finite and positive".to_owned());
        }
        if !tools_file.bench_pressure_pa.is_finite() || tools_file.bench_pressure_pa <= 0.0 {
            return Err("tools.toml: bench_pressure_pa must be finite and positive".to_owned());
        }
        let mut vessels = Vec::new();
        for (id, vessel) in tools_file.vessel {
            if !vessel.capacity_ml.is_finite()
                || vessel.capacity_ml <= 0.0
                || !vessel.width_ratio.is_finite()
                || vessel.width_ratio <= 0.0
                || !vessel.height_ratio.is_finite()
                || vessel.height_ratio <= 0.0
            {
                return Err(format!("tools.toml: vessel `{id}` has invalid dimensions"));
            }
            let style = match vessel.style.as_str() {
                "beaker" => VesselStyle::Beaker,
                "flask" => VesselStyle::Flask,
                other => {
                    return Err(format!(
                        "tools.toml: vessel `{id}` has unknown style `{other}`"
                    ));
                }
            };
            vessels.push(VesselSpec {
                id,
                label: vessel.label,
                capacity_ml: vessel.capacity_ml,
                width_ratio: vessel.width_ratio as f32,
                height_ratio: vessel.height_ratio as f32,
                style,
            });
        }
        vessels.sort_by_key(|vessel| vessel.id.clone());
        if !vessels
            .iter()
            .any(|vessel| vessel.id == tools_file.initial_vessel)
        {
            return Err("tools.toml: initial_vessel is not defined".to_owned());
        }
        if !tools_file.initial_fill_ml.is_finite() || tools_file.initial_fill_ml < 0.0 {
            return Err("tools.toml: initial_fill_ml must be finite and non-negative".to_owned());
        }
        if !tools_file.wash_bottle.capacity_ml.is_finite()
            || tools_file.wash_bottle.capacity_ml <= 0.0
        {
            return Err("tools.toml: wash bottle capacity must be finite and positive".to_owned());
        }

        Ok(Self {
            set_by: sim_file.set_by,
            flow,
            sim,
            bottles,
            bench_temperature_k: tools_file.bench_temperature_k,
            bench_pressure_pa: tools_file.bench_pressure_pa,
            vessels,
            initial_vessel: tools_file.initial_vessel,
            initial_fill_ml: tools_file.initial_fill_ml,
            wash_bottle: WashBottleSpec {
                label: tools_file.wash_bottle.label,
                capacity_ml: tools_file.wash_bottle.capacity_ml,
                note: tools_file.wash_bottle.note,
            },
            ph_probe_label: tools_file.ph_probe.label,
            ph_probe_note: tools_file.ph_probe.note,
        })
    }

    /// Look up a vessel by id.
    #[must_use]
    pub fn vessel(&self, id: &str) -> Option<&VesselSpec> {
        self.vessels.iter().find(|vessel| vessel.id == id)
    }

    /// Look up a bottle by id.
    #[must_use]
    pub fn bottle(&self, id: &str) -> Option<&Bottle> {
        self.bottles.iter().find(|bottle| bottle.id == id)
    }

    /// Bottle flow for a tilt in degrees.
    #[must_use]
    pub fn bottle_flow_ml_per_s(&self, tilt_deg: f64) -> f64 {
        self.flow.flow_ml_per_s(&self.flow.bottle_curve, tilt_deg)
    }

    /// Wash-bottle flow for a tilt in degrees.
    #[must_use]
    pub fn water_flow_ml_per_s(&self, tilt_deg: f64) -> f64 {
        self.flow.flow_ml_per_s(&self.flow.water_curve, tilt_deg)
    }
}

fn validate_curve(name: &str, curve: &[FlowKnot]) -> Result<(), String> {
    if curve.len() < 2 {
        return Err(format!("{name}: at least two knots are required"));
    }
    let mut previous_tilt = f64::NEG_INFINITY;
    let mut previous_flow = 0.0;
    for knot in curve {
        if !knot.tilt_deg.is_finite() || !knot.flow_ml_per_s.is_finite() {
            return Err(format!("{name}: knots must be finite"));
        }
        if knot.tilt_deg <= previous_tilt {
            return Err(format!("{name}: tilt_deg must strictly increase"));
        }
        if knot.flow_ml_per_s < 0.0 || knot.flow_ml_per_s < previous_flow {
            return Err(format!(
                "{name}: flow must be non-negative and non-decreasing"
            ));
        }
        previous_tilt = knot.tilt_deg;
        previous_flow = knot.flow_ml_per_s;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn embedded_game_data_is_valid_and_deterministic() {
        let data = GameData::load_embedded().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(data.bottles.len(), 8);
        assert_eq!(data.bottles[0].id, "hcl_0_1");
        assert!(data.bottle("h2so4_0_1").is_some());
        assert!(data.vessel("beaker").is_some());
        assert!(data.vessel("flask").is_some());
        assert_eq!(data.sim.fixed_step_ms, 100);
        assert!((data.bottle_flow_ml_per_s(0.0)).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(4.0)).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(20.0) - 1.2).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(32.5) - 3.1).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(1000.0) - 14.0).abs() < 1.0e-12);
    }

    #[test]
    fn rejects_missing_provenance_and_bad_colours() {
        let sim = include_str!("../../../../data/game/sim.toml").replace("DamaLab game design", "");
        let error = GameData::parse(
            &sim,
            include_str!("../../../../data/game/flow.toml"),
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
        )
        .unwrap_err();
        assert!(error.contains("set_by"), "{error}");

        let bottles =
            include_str!("../../../../data/game/bottles.toml").replace("\"#e46b5a\"", "\"red\"");
        let error = GameData::parse(
            include_str!("../../../../data/game/sim.toml"),
            include_str!("../../../../data/game/flow.toml"),
            &bottles,
            include_str!("../../../../data/game/tools.toml"),
        )
        .unwrap_err();
        assert!(error.contains("colour"), "{error}");
    }

    #[test]
    fn transition_window_is_enforced() {
        let sim = include_str!("../../../../data/game/sim.toml")
            .replace("transition_ms = 600", "transition_ms = 10");
        let error = GameData::parse(
            &sim,
            include_str!("../../../../data/game/flow.toml"),
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
        )
        .unwrap_err();
        assert!(error.contains("transition_ms"), "{error}");
    }
}
