//! Embedded game-bench configuration and interaction curves.
//!
//! These files contain game conventions only. Scientific values always come
//! from the equilibrium solver and approved data packs.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

/// Equilibrium pack used by the game bench.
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
    /// Control angle in degrees.
    pub tilt_deg: f64,
    /// Flow in millilitres per second.
    pub flow_ml_per_s: f64,
}

/// One stopcock knot (angle to drops per second).
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StopcockKnot {
    /// Stopcock angle in degrees.
    pub angle_deg: f64,
    /// Drop frequency.
    pub drops_per_s: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BuretteFlowFile {
    drop_volume_ml: f64,
    min_angle_deg: f64,
    max_angle_deg: f64,
    #[serde(rename = "burette_curve")]
    curve: Vec<StopcockKnot>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GasValveFlowFile {
    flow_mol_per_s: f64,
    note: String,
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
    burette: BuretteFlowFile,
    gas_valve: GasValveFlowFile,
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
    /// Burette drop volume in mL.
    pub drop_volume_ml: f64,
    /// Stopcock angle below which no drops form.
    pub min_stopcock_deg: f64,
    /// Maximum stopcock angle.
    pub max_stopcock_deg: f64,
    /// Stopcock response curve.
    pub stopcock_curve: Vec<StopcockKnot>,
    /// CO2 valve flow in mol/s.
    pub gas_valve_flow_mol_per_s: f64,
}

impl FlowConfig {
    /// Interpolate a tilt-flow curve.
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

    /// Drops per second for a stopcock angle.
    #[must_use]
    pub fn drops_per_s(&self, angle_deg: f64) -> f64 {
        if !angle_deg.is_finite() || angle_deg <= self.min_stopcock_deg {
            return 0.0;
        }
        let angle = angle_deg.clamp(0.0, self.max_stopcock_deg);
        for pair in self.stopcock_curve.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if angle <= b.angle_deg {
                let span = b.angle_deg - a.angle_deg;
                if span <= 0.0 {
                    return b.drops_per_s.max(0.0);
                }
                let t = ((angle - a.angle_deg) / span).clamp(0.0, 1.0);
                return (a.drops_per_s + t * (b.drops_per_s - a.drops_per_s)).max(0.0);
            }
        }
        self.stopcock_curve
            .last()
            .map_or(0.0, |knot| knot.drops_per_s.max(0.0))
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
        (t * t * (3.0 - 2.0 * t)) as f32
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SandboxVesselFile {
    vessel: String,
    label: String,
    initial_fill_ml: f64,
    x: f64,
    bottom_y: f64,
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
    #[serde(default)]
    sandbox_vessels: Option<Vec<SandboxVesselFile>>,
    vessel: BTreeMap<String, VesselFile>,
    wash_bottle: WashBottleFile,
    ph_probe: ProbeFile,
    thermometer: LabelNoteFile,
    burette: BuretteFile,
    pipette: PipetteFile,
    gas_valve: GasValveFile,
    hotplate: LabelNoteFile,
    stirrer: LabelNoteFile,
    waste: LabelNoteFile,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VesselFile {
    label: String,
    capacity_ml: f64,
    width_ratio: f64,
    height_ratio: f64,
    style: String,
    #[serde(default)]
    sealed: bool,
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelNoteFile {
    label: String,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BuretteFile {
    label: String,
    capacity_ml: f64,
    default_bottle: String,
    note: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PipetteFile {
    label: String,
    volumes_ml: Vec<f64>,
    #[serde(rename = "note")]
    _note: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GasValveFile {
    label: String,
    gas_id: String,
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
    /// Sealed flask (stopper drawn; gas-tight in scenario narrative).
    pub sealed: bool,
}

/// One sandbox bench vessel placement and initial setup.
#[derive(Debug, Clone, PartialEq)]
pub struct SandboxVesselSpec {
    /// Vessel type/spec id from `tools.toml`.
    pub vessel_id: String,
    /// Display label for this bench instance (for example `Flask A`).
    pub label: String,
    /// Initial water fill in millilitres.
    pub initial_fill_ml: f64,
    /// Initial design-scene x position (game interaction layout only).
    pub x: f32,
    /// Initial design-scene bottom y position (game interaction layout only).
    pub bottom_y: f32,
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
    /// Vessels.
    pub vessels: Vec<VesselSpec>,
    /// Initial vessel id.
    pub initial_vessel: String,
    /// Initial water fill in millilitres.
    pub initial_fill_ml: f64,
    /// Configured starting sandbox bench vessels. An explicitly empty list
    /// means the Virtual Lab starts with a clean bench; containers are then
    /// added from the Tools cabinet. A missing list keeps the legacy
    /// single-vessel fallback built from `initial_vessel`/`initial_fill_ml`.
    pub sandbox_vessels: Vec<SandboxVesselSpec>,
    /// Wash bottle.
    pub wash_bottle: WashBottleSpec,
    /// pH probe label.
    pub ph_probe_label: String,
    /// pH probe provenance note.
    pub ph_probe_note: String,
    /// Thermometer label and note.
    pub thermometer_label: String,
    pub thermometer_note: String,
    /// Burette settings.
    pub burette_label: String,
    pub burette_capacity_ml: f64,
    pub burette_default_bottle: String,
    pub burette_note: String,
    /// Pipette fixed volumes.
    pub pipette_volumes_ml: Vec<f64>,
    pub pipette_label: String,
    /// Gas valve settings.
    pub gas_valve_label: String,
    pub gas_valve_id: String,
    pub gas_valve_note: String,
    /// Hotplate, stirrer and waste labels.
    pub hotplate_label: String,
    pub hotplate_note: String,
    pub stirrer_label: String,
    pub stirrer_note: String,
    pub waste_label: String,
    pub waste_note: String,
    /// Solid jars.
    pub solids: Vec<SolidSpec>,
    /// Illustrative species colour table.
    pub species_colours: Vec<SpeciesColourSpec>,
    /// Effect mapping rules.
    pub effects: EffectsConfig,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SolidsFile {
    schema_version: u32,
    set_by: String,
    note: String,
    solid: Vec<SolidFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SolidFile {
    id: String,
    label: String,
    formula: String,
    heap_mol: f64,
    nominal_molar_mass_g_per_mol: f64,
    colour: String,
    note: String,
}

/// One solid jar and spatula heap recipe.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidSpec {
    /// Stable solid id.
    pub id: String,
    /// Jar label.
    pub label: String,
    /// Neutral reagent formula sent to the engine.
    pub formula: String,
    /// Moles in one spatula heap.
    pub heap_mol: f64,
    /// Author-supplied nominal molar mass for balance display only.
    pub nominal_molar_mass_g_per_mol: f64,
    /// Cosmetic solid tint.
    pub colour: RgbColour,
    /// Provenance note.
    pub note: String,
}

impl SolidSpec {
    /// True mass in grams for one spatula heap under the declared recipe.
    #[must_use]
    pub fn heap_mass_g(&self) -> f64 {
        self.heap_mol * self.nominal_molar_mass_g_per_mol
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpeciesColoursFile {
    schema_version: u32,
    set_by: String,
    note: String,
    colour: Vec<SpeciesColourFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpeciesColourFile {
    species: String,
    colour: String,
    min_mol_per_kg: f64,
    full_mol_per_kg: f64,
    source: String,
}

/// Illustrative colour entry for one aqueous species.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeciesColourSpec {
    /// Species id.
    pub species: String,
    /// Illustrative sRGB colour.
    pub colour: RgbColour,
    /// Molality where the tint starts appearing.
    pub min_mol_per_kg: f64,
    /// Molality where the tint reaches full visual weight.
    pub full_mol_per_kg: f64,
    /// Provenance text.
    pub source: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectsFile {
    schema_version: u32,
    set_by: String,
    note: String,
    solid_moles_per_particle: f64,
    solid_min_particles: u32,
    solid_max_particles: u32,
    solid_settle_ms: u32,
    gas_bubbles_per_mol: f64,
    gas_max_bubbles: u32,
    gas_bubble_duration_ms: u32,
    gas_min_delta_mol: f64,
    base_liquid_colour: String,
    base_liquid_alpha: f64,
    thermal_tint_reference_k: f64,
    thermal_tint_span_k: f64,
    thermal_tint_cool: String,
    thermal_tint_warm: String,
    phase_colour: Vec<PhaseColourFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PhaseColourFile {
    phase: String,
    colour: String,
    source: String,
}

/// One illustrative solid-phase colour.
#[derive(Debug, Clone, PartialEq)]
pub struct PhaseColourSpec {
    /// Phase id.
    pub phase: String,
    /// Illustrative sRGB colour.
    pub colour: RgbColour,
    /// Provenance text.
    pub source: String,
}

/// Validated effect mapping settings.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectsConfig {
    /// Moles represented by one visual particle.
    pub solid_moles_per_particle: f64,
    /// Minimum particles when solid amount is positive.
    pub solid_min_particles: u32,
    /// Maximum particles drawn.
    pub solid_max_particles: u32,
    /// Cosmetic particle settling duration.
    pub solid_settle_ms: u32,
    /// Bubbles per mole of computed gas increase.
    pub gas_bubbles_per_mol: f64,
    /// Maximum simultaneous bubbles.
    pub gas_max_bubbles: u32,
    /// Bubble rise duration.
    pub gas_bubble_duration_ms: u32,
    /// Minimum gas-amount increase that produces bubbles.
    pub gas_min_delta_mol: f64,
    /// Base illustrative liquid colour.
    pub base_liquid_colour: RgbColour,
    /// Base illustrative liquid alpha.
    pub base_liquid_alpha: f32,
    /// Thermal tint reference temperature.
    pub thermal_tint_reference_k: f64,
    /// Temperature span for full warm/cool tint.
    pub thermal_tint_span_k: f64,
    /// Cool glass tint.
    pub thermal_tint_cool: RgbColour,
    /// Warm glass tint.
    pub thermal_tint_warm: RgbColour,
    /// Phase colours.
    pub phase_colours: Vec<PhaseColourSpec>,
}

impl EffectsConfig {
    /// Illustrative colour for a solid phase, if declared.
    #[must_use]
    pub fn phase_colour(&self, phase_id: &str) -> Option<RgbColour> {
        self.phase_colours
            .iter()
            .find(|entry| entry.phase == phase_id)
            .map(|entry| entry.colour)
    }
}

fn embedded_game_data() -> &'static Result<GameData, String> {
    static CACHE: std::sync::OnceLock<Result<GameData, String>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        GameData::parse_all(
            include_str!("../../../../data/game/sim.toml"),
            include_str!("../../../../data/game/flow.toml"),
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
            include_str!("../../../../data/game/solids.toml"),
            include_str!("../../../../data/game/species_colours.toml"),
            include_str!("../../../../data/game/effects.toml"),
        )
    })
}

impl GameData {
    /// Load all embedded game data, parsing and validating it once per
    /// process. The cached value is cloned so callers keep the existing owned
    /// API while avoiding repeated TOML parsing in UI and worker startup.
    pub fn load_embedded() -> Result<Self, String> {
        embedded_game_data().clone()
    }

    /// Parse and validate the original four configuration files (kept for
    /// existing tests; solids/colour/effects load with empty defaults).
    pub fn parse(
        sim_toml: &str,
        flow_toml: &str,
        bottles_toml: &str,
        tools_toml: &str,
    ) -> Result<Self, String> {
        let defaults = Self::parse_all(
            include_str!("../../../../data/game/sim.toml"),
            include_str!("../../../../data/game/flow.toml"),
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
            include_str!("../../../../data/game/solids.toml"),
            include_str!("../../../../data/game/species_colours.toml"),
            include_str!("../../../../data/game/effects.toml"),
        )?;
        let mut data = Self::parse_core(sim_toml, flow_toml, bottles_toml, tools_toml)?;
        data.solids = defaults.solids;
        data.species_colours = defaults.species_colours;
        data.effects = defaults.effects;
        Ok(data)
    }

    /// Parse every embedded configuration string.
    #[allow(clippy::too_many_arguments)]
    pub fn parse_all(
        sim_toml: &str,
        flow_toml: &str,
        bottles_toml: &str,
        tools_toml: &str,
        solids_toml: &str,
        colours_toml: &str,
        effects_toml: &str,
    ) -> Result<Self, String> {
        let mut data = Self::parse_core(sim_toml, flow_toml, bottles_toml, tools_toml)?;
        let solids_file: SolidsFile =
            toml::from_str(solids_toml).map_err(|error| format!("solids.toml: {error}"))?;
        let colours_file: SpeciesColoursFile = toml::from_str(colours_toml)
            .map_err(|error| format!("species_colours.toml: {error}"))?;
        let effects_file: EffectsFile =
            toml::from_str(effects_toml).map_err(|error| format!("effects.toml: {error}"))?;
        for (name, version) in [
            ("solids.toml", solids_file.schema_version),
            ("species_colours.toml", colours_file.schema_version),
            ("effects.toml", effects_file.schema_version),
        ] {
            if version != 1 {
                return Err(format!(
                    "{name}: unsupported schema_version {version}; expected 1"
                ));
            }
        }
        for (name, set_by, note) in [
            ("solids.toml", &solids_file.set_by, &solids_file.note),
            (
                "species_colours.toml",
                &colours_file.set_by,
                &colours_file.note,
            ),
            ("effects.toml", &effects_file.set_by, &effects_file.note),
        ] {
            if set_by.trim().is_empty() || note.trim().is_empty() {
                return Err(format!("{name}: set_by and note must not be empty"));
            }
        }

        let mut solid_ids = BTreeSet::new();
        let mut solids = Vec::with_capacity(solids_file.solid.len());
        for spec in solids_file.solid {
            if spec.id.trim().is_empty() || !solid_ids.insert(spec.id.clone()) {
                return Err(format!("solids.toml: duplicate or empty id `{}`", spec.id));
            }
            if spec.label.trim().is_empty() || spec.formula.trim().is_empty() {
                return Err(format!(
                    "solids.toml: solid `{}` needs label and formula",
                    spec.id
                ));
            }
            if !spec.heap_mol.is_finite() || spec.heap_mol <= 0.0 {
                return Err(format!(
                    "solids.toml: solid `{}` heap_mol must be finite and positive",
                    spec.id
                ));
            }
            if !spec.nominal_molar_mass_g_per_mol.is_finite()
                || spec.nominal_molar_mass_g_per_mol <= 0.0
            {
                return Err(format!(
                    "solids.toml: solid `{}` nominal molar mass must be finite and positive",
                    spec.id
                ));
            }
            if spec.note.trim().is_empty() {
                return Err(format!("solids.toml: solid `{}` needs a note", spec.id));
            }
            solids.push(SolidSpec {
                id: spec.id,
                label: spec.label,
                formula: spec.formula,
                heap_mol: spec.heap_mol,
                nominal_molar_mass_g_per_mol: spec.nominal_molar_mass_g_per_mol,
                colour: RgbColour::parse_hex(&spec.colour)
                    .map_err(|error| format!("solids.toml: {error}"))?,
                note: spec.note,
            });
        }

        let mut colour_species = BTreeSet::new();
        let mut species_colours = Vec::with_capacity(colours_file.colour.len());
        for spec in colours_file.colour {
            if spec.species.trim().is_empty() || !colour_species.insert(spec.species.clone()) {
                return Err(format!(
                    "species_colours.toml: duplicate or empty species `{}`",
                    spec.species
                ));
            }
            if !spec.min_mol_per_kg.is_finite()
                || !spec.full_mol_per_kg.is_finite()
                || spec.min_mol_per_kg < 0.0
                || spec.full_mol_per_kg <= spec.min_mol_per_kg
            {
                return Err(format!(
                    "species_colours.toml: species `{}` needs finite 0 <= min < full molality",
                    spec.species
                ));
            }
            if spec.source.trim().is_empty() {
                return Err(format!(
                    "species_colours.toml: species `{}` needs a source or author estimate",
                    spec.species
                ));
            }
            species_colours.push(SpeciesColourSpec {
                species: spec.species,
                colour: RgbColour::parse_hex(&spec.colour)
                    .map_err(|error| format!("species_colours.toml: {error}"))?,
                min_mol_per_kg: spec.min_mol_per_kg,
                full_mol_per_kg: spec.full_mol_per_kg,
                source: spec.source,
            });
        }

        if !effects_file.solid_moles_per_particle.is_finite()
            || effects_file.solid_moles_per_particle <= 0.0
            || effects_file.solid_min_particles == 0
            || effects_file.solid_max_particles < effects_file.solid_min_particles
        {
            return Err("effects.toml: invalid solid particle mapping".to_owned());
        }
        if !effects_file.gas_bubbles_per_mol.is_finite()
            || effects_file.gas_bubbles_per_mol < 0.0
            || !effects_file.gas_min_delta_mol.is_finite()
            || effects_file.gas_min_delta_mol <= 0.0
        {
            return Err("effects.toml: invalid gas bubble mapping".to_owned());
        }
        if !effects_file.base_liquid_alpha.is_finite()
            || !(0.0..=1.0).contains(&effects_file.base_liquid_alpha)
            || !effects_file.thermal_tint_reference_k.is_finite()
            || !effects_file.thermal_tint_span_k.is_finite()
            || effects_file.thermal_tint_span_k <= 0.0
        {
            return Err("effects.toml: invalid liquid/thermal tint settings".to_owned());
        }
        let mut phase_ids = BTreeSet::new();
        let mut phase_colours = Vec::new();
        for spec in effects_file.phase_colour {
            if spec.phase.trim().is_empty() || !phase_ids.insert(spec.phase.clone()) {
                return Err(format!(
                    "effects.toml: duplicate or empty phase `{}`",
                    spec.phase
                ));
            }
            if spec.source.trim().is_empty() {
                return Err(format!(
                    "effects.toml: phase `{}` needs a source or author estimate",
                    spec.phase
                ));
            }
            phase_colours.push(PhaseColourSpec {
                phase: spec.phase,
                colour: RgbColour::parse_hex(&spec.colour)
                    .map_err(|error| format!("effects.toml: {error}"))?,
                source: spec.source,
            });
        }
        let effects = EffectsConfig {
            solid_moles_per_particle: effects_file.solid_moles_per_particle,
            solid_min_particles: effects_file.solid_min_particles,
            solid_max_particles: effects_file.solid_max_particles,
            solid_settle_ms: effects_file.solid_settle_ms,
            gas_bubbles_per_mol: effects_file.gas_bubbles_per_mol,
            gas_max_bubbles: effects_file.gas_max_bubbles,
            gas_bubble_duration_ms: effects_file.gas_bubble_duration_ms,
            gas_min_delta_mol: effects_file.gas_min_delta_mol,
            base_liquid_colour: RgbColour::parse_hex(&effects_file.base_liquid_colour)
                .map_err(|error| format!("effects.toml: {error}"))?,
            base_liquid_alpha: effects_file.base_liquid_alpha as f32,
            thermal_tint_reference_k: effects_file.thermal_tint_reference_k,
            thermal_tint_span_k: effects_file.thermal_tint_span_k,
            thermal_tint_cool: RgbColour::parse_hex(&effects_file.thermal_tint_cool)
                .map_err(|error| format!("effects.toml: {error}"))?,
            thermal_tint_warm: RgbColour::parse_hex(&effects_file.thermal_tint_warm)
                .map_err(|error| format!("effects.toml: {error}"))?,
            phase_colours,
        };
        data.solids = solids;
        data.species_colours = species_colours;
        data.effects = effects;
        Ok(data)
    }

    fn parse_core(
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
        if flow_file.burette.curve.len() < 2 {
            return Err("flow.toml burette curve needs at least two knots".to_owned());
        }
        let mut previous_angle = f64::NEG_INFINITY;
        let mut previous_rate = 0.0;
        for knot in &flow_file.burette.curve {
            if !knot.angle_deg.is_finite()
                || !knot.drops_per_s.is_finite()
                || knot.angle_deg <= previous_angle
                || knot.drops_per_s < 0.0
                || knot.drops_per_s < previous_rate
            {
                return Err("flow.toml: burette curve must have increasing angle and non-decreasing non-negative rate".to_owned());
            }
            previous_angle = knot.angle_deg;
            previous_rate = knot.drops_per_s;
        }
        if !flow_file.burette.drop_volume_ml.is_finite()
            || flow_file.burette.drop_volume_ml <= 0.0
            || !flow_file.gas_valve.flow_mol_per_s.is_finite()
            || flow_file.gas_valve.flow_mol_per_s <= 0.0
            || flow_file.gas_valve.note.trim().is_empty()
        {
            return Err("flow.toml: invalid burette drop volume or gas-valve flow".to_owned());
        }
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
            drop_volume_ml: flow_file.burette.drop_volume_ml,
            min_stopcock_deg: flow_file.burette.min_angle_deg,
            max_stopcock_deg: flow_file.burette.max_angle_deg,
            stopcock_curve: flow_file.burette.curve,
            gas_valve_flow_mol_per_s: flow_file.gas_valve.flow_mol_per_s,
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
                sealed: vessel.sealed,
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
        let configured_entries = tools_file.sandbox_vessels.unwrap_or_else(|| {
            let initial = vessels
                .iter()
                .find(|vessel| vessel.id == tools_file.initial_vessel)
                .map(|vessel| SandboxVesselFile {
                    vessel: vessel.id.clone(),
                    label: vessel.label.clone(),
                    initial_fill_ml: tools_file.initial_fill_ml,
                    x: 500.0,
                    bottom_y: 600.0,
                });
            initial.into_iter().collect()
        });
        let mut sandbox_vessels = Vec::with_capacity(configured_entries.len());
        for entry in configured_entries {
            let Some(vessel) = vessels.iter().find(|vessel| vessel.id == entry.vessel) else {
                return Err(format!(
                    "tools.toml: sandbox vessel `{}` references unknown vessel type `{}`",
                    entry.label, entry.vessel
                ));
            };
            if entry.label.trim().is_empty() {
                return Err(format!(
                    "tools.toml: sandbox vessel `{}` needs a label",
                    entry.vessel
                ));
            }
            if !entry.initial_fill_ml.is_finite()
                || entry.initial_fill_ml < 0.0
                || entry.initial_fill_ml > vessel.capacity_ml + 1.0e-9
            {
                return Err(format!(
                    "tools.toml: sandbox vessel `{}` initial_fill_ml is invalid for {:.0} mL capacity",
                    entry.label, vessel.capacity_ml
                ));
            }
            if !entry.x.is_finite() || !entry.bottom_y.is_finite() {
                return Err(format!(
                    "tools.toml: sandbox vessel `{}` position must be finite",
                    entry.label
                ));
            }
            sandbox_vessels.push(SandboxVesselSpec {
                vessel_id: entry.vessel,
                label: entry.label,
                initial_fill_ml: entry.initial_fill_ml,
                x: entry.x as f32,
                bottom_y: entry.bottom_y as f32,
            });
        }
        if !tools_file.wash_bottle.capacity_ml.is_finite()
            || tools_file.wash_bottle.capacity_ml <= 0.0
        {
            return Err("tools.toml: wash bottle capacity must be finite and positive".to_owned());
        }
        if !tools_file.burette.capacity_ml.is_finite() || tools_file.burette.capacity_ml <= 0.0 {
            return Err("tools.toml: burette capacity must be finite and positive".to_owned());
        }
        if !bottles
            .iter()
            .any(|bottle| bottle.id == tools_file.burette.default_bottle)
        {
            return Err("tools.toml: burette default_bottle is not defined".to_owned());
        }
        if tools_file.pipette.volumes_ml.is_empty()
            || tools_file
                .pipette
                .volumes_ml
                .iter()
                .any(|volume| !volume.is_finite() || *volume <= 0.0)
        {
            return Err("tools.toml: pipette volumes must be finite and positive".to_owned());
        }
        if tools_file.gas_valve.gas_id.trim().is_empty()
            || tools_file.gas_valve.note.trim().is_empty()
        {
            return Err("tools.toml: gas valve needs gas_id and note".to_owned());
        }

        // Placeholder defaults for the extra files. `parse_all` fills these;
        // `parse` uses embedded defaults so legacy callers still get full data.
        let default_effects = EffectsConfig {
            solid_moles_per_particle: 1.0,
            solid_min_particles: 1,
            solid_max_particles: 1,
            solid_settle_ms: 1,
            gas_bubbles_per_mol: 0.0,
            gas_max_bubbles: 0,
            gas_bubble_duration_ms: 1,
            gas_min_delta_mol: 1.0,
            base_liquid_colour: RgbColour {
                r: 91,
                g: 166,
                b: 198,
            },
            base_liquid_alpha: 0.62,
            thermal_tint_reference_k: 298.15,
            thermal_tint_span_k: 80.0,
            thermal_tint_cool: RgbColour {
                r: 207,
                g: 233,
                b: 242,
            },
            thermal_tint_warm: RgbColour {
                r: 255,
                g: 210,
                b: 161,
            },
            phase_colours: Vec::new(),
        };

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
            sandbox_vessels,
            wash_bottle: WashBottleSpec {
                label: tools_file.wash_bottle.label,
                capacity_ml: tools_file.wash_bottle.capacity_ml,
                note: tools_file.wash_bottle.note,
            },
            ph_probe_label: tools_file.ph_probe.label,
            ph_probe_note: tools_file.ph_probe.note,
            thermometer_label: tools_file.thermometer.label,
            thermometer_note: tools_file.thermometer.note,
            burette_label: tools_file.burette.label,
            burette_capacity_ml: tools_file.burette.capacity_ml,
            burette_default_bottle: tools_file.burette.default_bottle,
            burette_note: tools_file.burette.note,
            pipette_volumes_ml: tools_file.pipette.volumes_ml,
            pipette_label: tools_file.pipette.label,
            gas_valve_label: tools_file.gas_valve.label,
            gas_valve_id: tools_file.gas_valve.gas_id,
            gas_valve_note: tools_file.gas_valve.note,
            hotplate_label: tools_file.hotplate.label,
            hotplate_note: tools_file.hotplate.note,
            stirrer_label: tools_file.stirrer.label,
            stirrer_note: tools_file.stirrer.note,
            waste_label: tools_file.waste.label,
            waste_note: tools_file.waste.note,
            solids: Vec::new(),
            species_colours: Vec::new(),
            effects: default_effects,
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

    /// Look up a solid jar by id.
    #[must_use]
    pub fn solid(&self, id: &str) -> Option<&SolidSpec> {
        self.solids.iter().find(|solid| solid.id == id)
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

    /// Solid ids keyed for fast membership checks.
    #[must_use]
    pub fn solid_ids(&self) -> BTreeSet<&str> {
        self.solids.iter().map(|solid| solid.id.as_str()).collect()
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
        let first = embedded_game_data().as_ref().unwrap();
        let second = embedded_game_data().as_ref().unwrap();
        assert!(
            std::ptr::eq(first, second),
            "embedded game data must be parsed and cached once"
        );
        let data = GameData::load_embedded().unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(data.bottles.len(), 9);
        assert_eq!(data.bottles[0].id, "hcl_0_1");
        assert!(data.bottle("h2so4_0_1").is_some());
        assert!(data.bottle("nacl_0_01").is_some());
        assert!(data.vessel("beaker").is_some());
        assert!(data.vessel("flask").is_some());
        assert!(data.vessel("sealed_flask").is_some());
        assert!(data.vessel("flask_a").is_some());
        assert!(data.vessel("flask_b").is_some());
        assert!(
            data.sandbox_vessels.is_empty(),
            "the Virtual Lab starts with a clean bench; glassware is added from Tools"
        );
        assert_eq!(data.solids.len(), 6);
        assert!(data.solid("fecl2").is_some());
        assert_eq!(data.species_colours.len(), 6);
        assert!(data.effects.phase_colour("calcite").is_some());
        assert_eq!(data.sim.fixed_step_ms, 100);
        assert_eq!(data.flow.drop_volume_ml, 0.05);
        assert_eq!(data.pipette_volumes_ml, vec![1.0, 5.0, 10.0]);
        assert!((data.bottle_flow_ml_per_s(0.0)).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(4.0)).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(20.0) - 1.2).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(32.5) - 3.1).abs() < 1.0e-12);
        assert!((data.bottle_flow_ml_per_s(1000.0) - 14.0).abs() < 1.0e-12);
        assert_eq!(data.flow.drops_per_s(0.0), 0.0);
        assert_eq!(data.flow.drops_per_s(10.0), 0.0);
        assert!((data.flow.drops_per_s(1000.0) - 30.0).abs() < 1.0e-12);
        let nacl = data.solid("nacl").unwrap();
        assert!((nacl.heap_mass_g() - 0.5844).abs() < 1.0e-12);
    }

    #[test]
    fn empty_sandbox_list_starts_clean_but_missing_list_keeps_legacy_fallback() {
        let sim = include_str!("../../../../data/game/sim.toml");
        let flow = include_str!("../../../../data/game/flow.toml");
        let bottles = include_str!("../../../../data/game/bottles.toml");
        let tools = include_str!("../../../../data/game/tools.toml");
        let clean = GameData::parse(sim, flow, bottles, tools).unwrap();
        assert!(clean.sandbox_vessels.is_empty());

        let legacy_tools = tools.replace("sandbox_vessels = []", "");
        let legacy = GameData::parse(sim, flow, bottles, &legacy_tools).unwrap();
        assert_eq!(legacy.sandbox_vessels.len(), 1);
        assert_eq!(legacy.sandbox_vessels[0].vessel_id, "beaker");
        assert_eq!(legacy.sandbox_vessels[0].initial_fill_ml, 100.0);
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

    #[test]
    fn rejects_unsourced_species_colour_or_unsorted_burette_curve() {
        let colours = include_str!("../../../../data/game/species_colours.toml").replace(
            "source = \"author estimate (illustrative pale green)\"",
            "source = \"\"",
        );
        let error = GameData::parse_all(
            include_str!("../../../../data/game/sim.toml"),
            include_str!("../../../../data/game/flow.toml"),
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
            include_str!("../../../../data/game/solids.toml"),
            &colours,
            include_str!("../../../../data/game/effects.toml"),
        )
        .unwrap_err();
        assert!(error.contains("source"), "{error}");

        let flow = include_str!("../../../../data/game/flow.toml")
            .replace("drops_per_s = 30.0", "drops_per_s = 1.0");
        let error = GameData::parse_all(
            include_str!("../../../../data/game/sim.toml"),
            &flow,
            include_str!("../../../../data/game/bottles.toml"),
            include_str!("../../../../data/game/tools.toml"),
            include_str!("../../../../data/game/solids.toml"),
            include_str!("../../../../data/game/species_colours.toml"),
            include_str!("../../../../data/game/effects.toml"),
        )
        .unwrap_err();
        assert!(error.contains("burette"), "{error}");
    }
}
