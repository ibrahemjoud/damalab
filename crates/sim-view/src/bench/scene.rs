//! Testable scene tree, numeric readouts, accuracy badges and inspector data.
//!
//! The 2D wgpu painter and the future 3D renderer consume the same solver
//! state and quantity model; neither renderer owns any scientific values.

use super::data::{Bottle, GameData, SolidSpec};
use super::protocol::EngineScience;
use super::session::LabTimeline;

/// The five accuracy badge classes. Engine values use the solver's label;
/// game-defined settings and accounting values use `Scripted` and say so in
/// the inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccuracyBadge {
    /// Direct experimental observation.
    Measured,
    /// Solver/model result within declared validity checks.
    Calculated,
    /// Solver/model result outside a validity threshold or from an estimated input.
    Estimated,
    /// Game rule, recipe, target or interaction accounting (not a chemistry result).
    Scripted,
    /// Insufficient data or no evaluated basis.
    Unknown,
}

impl AccuracyBadge {
    /// Parse the solver's stable snake_case label.
    #[must_use]
    pub fn from_engine(label: &str) -> Self {
        match label {
            "measured" => Self::Measured,
            "calculated" => Self::Calculated,
            "estimated" => Self::Estimated,
            "scripted" => Self::Scripted,
            _ => Self::Unknown,
        }
    }

    /// Display word.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Measured => "Measured",
            Self::Calculated => "Calculated",
            Self::Estimated => "Estimated",
            Self::Scripted => "Scripted",
            Self::Unknown => "Unknown",
        }
    }

    /// Badge RGB colour.
    #[must_use]
    pub const fn colour(self) -> [u8; 3] {
        match self {
            Self::Measured => [78, 180, 110],
            Self::Calculated => [82, 156, 219],
            Self::Estimated => [222, 163, 67],
            Self::Scripted => [163, 132, 214],
            Self::Unknown => [204, 111, 96],
        }
    }
}

/// Everything shown when a numeric value is tapped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantityInspector {
    /// Human-readable quantity title.
    pub title: String,
    /// Displayed value (without badge suffix).
    pub value_text: String,
    /// Unit or dimension.
    pub unit: String,
    /// Accuracy badge.
    pub accuracy: AccuracyBadge,
    /// Source/data attribution.
    pub source: String,
    /// Model or accounting method.
    pub method: String,
    /// Declared valid range.
    pub range: String,
    /// Assumptions and limitations.
    pub assumptions: String,
    /// Why this badge was assigned.
    pub label_reason: String,
    /// Solver/model warnings or "none".
    pub warnings: String,
}

impl QuantityInspector {
    /// Plain-text value used in inspector headers.
    #[must_use]
    pub fn display_value(&self) -> String {
        format!("{} {}", self.value_text, self.unit)
    }
}

/// One numeric scene/adjoining-panel label with a badge and inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuantityView {
    /// Stable id.
    pub id: String,
    /// Short visible label.
    pub label: String,
    /// Formatted number without unit.
    pub value_text: String,
    /// Visible unit.
    pub unit: String,
    /// Accuracy badge.
    pub accuracy: AccuracyBadge,
    /// Inspector payload.
    pub inspector: QuantityInspector,
}

impl QuantityView {
    /// Visible text excluding badge.
    #[must_use]
    pub fn value_with_unit(&self) -> String {
        if self.unit.is_empty() {
            self.value_text.clone()
        } else {
            format!("{} {}", self.value_text, self.unit)
        }
    }
}

/// Scene tree node. Numeric labels must be `Number` nodes, never raw text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneNode {
    /// Named grouping.
    Group {
        /// Group id.
        id: String,
        /// Human label.
        label: String,
        /// Child nodes.
        children: Vec<SceneNode>,
    },
    /// Non-numeric text.
    Text {
        /// Stable id.
        id: String,
        /// Text content (must not be a numeric readout).
        text: String,
    },
    /// Numeric readout with badge and inspector.
    Number(Box<QuantityView>),
}

/// Testable scene tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneTree {
    /// Top-level groups/nodes.
    pub nodes: Vec<SceneNode>,
}

impl SceneTree {
    /// Visit every numeric node.
    pub fn visit_numbers<'a>(&'a self, visitor: &mut impl FnMut(&'a QuantityView)) {
        fn walk<'a>(nodes: &'a [SceneNode], visitor: &mut impl FnMut(&'a QuantityView)) {
            for node in nodes {
                match node {
                    SceneNode::Group { children, .. } => walk(children, visitor),
                    SceneNode::Text { .. } => {}
                    SceneNode::Number(quantity) => visitor(quantity.as_ref()),
                }
            }
        }
        walk(&self.nodes, visitor);
    }

    /// Find a numeric node by id.
    #[must_use]
    pub fn number(&self, id: &str) -> Option<&QuantityView> {
        fn find<'a>(nodes: &'a [SceneNode], id: &str) -> Option<&'a QuantityView> {
            for node in nodes {
                match node {
                    SceneNode::Group { children, .. } => {
                        if let Some(found) = find(children, id) {
                            return Some(found);
                        }
                    }
                    SceneNode::Number(quantity) if quantity.id == id => {
                        return Some(quantity.as_ref());
                    }
                    SceneNode::Text { .. } | SceneNode::Number(_) => {}
                }
            }
            None
        }
        find(&self.nodes, id)
    }
}

/// Extra readout state for tools beyond the M-A scene tree.
#[derive(Debug, Clone, Default)]
pub struct SceneExtras<'a> {
    /// Whether the thermometer probe is immersed.
    pub thermometer_attached: bool,
    /// Solid heap currently on the spatula.
    pub carried_solid: Option<&'a SolidSpec>,
    /// Bottle currently loaded in the burette.
    pub burette_bottle: Option<&'a Bottle>,
    /// UI-tracked remaining burette volume in mL.
    pub burette_remaining_ml: f64,
}

/// Build the scene tree for the current bench state with M-A defaults.
#[must_use]
pub fn build_scene_tree(
    data: &GameData,
    timeline: &LabTimeline,
    science: Option<&EngineScience>,
    probe_attached: bool,
) -> SceneTree {
    let burette_bottle = data.bottle(&data.burette_default_bottle);
    build_scene_tree_with(
        data,
        timeline,
        science,
        probe_attached,
        SceneExtras {
            burette_bottle,
            burette_remaining_ml: data.burette_capacity_ml,
            ..SceneExtras::default()
        },
    )
}

/// Build the scene tree for the current bench state.
#[must_use]
pub fn build_scene_tree_with(
    data: &GameData,
    timeline: &LabTimeline,
    science: Option<&EngineScience>,
    probe_attached: bool,
    extras: SceneExtras<'_>,
) -> SceneTree {
    let volume = volume_quantity(timeline, data);
    let mut bench_children = vec![SceneNode::Number(Box::new(volume))];
    for status in timeline.bottles() {
        let bottle = &status.bottle;
        bench_children.push(SceneNode::Number(Box::new(bottle_label_quantity(
            bottle,
            status.locked_reason.as_deref(),
        ))));
    }
    bench_children.push(SceneNode::Number(Box::new(balance_quantity(
        extras.carried_solid,
    ))));
    bench_children.push(SceneNode::Number(Box::new(burette_quantity(
        data,
        extras.burette_bottle,
        extras.burette_remaining_ml,
    ))));

    let mut meter_children = Vec::new();
    if probe_attached {
        if let Some(science) = science {
            if let Some(ph) = science.ph {
                meter_children.push(SceneNode::Number(Box::new(ph_quantity(science, ph))));
            } else {
                meter_children.push(SceneNode::Text {
                    id: "ph_unavailable".to_owned(),
                    text: "pH unavailable in this model".to_owned(),
                });
            }
        } else {
            meter_children.push(SceneNode::Text {
                id: "ph_solving".to_owned(),
                text: "Waiting for the solver".to_owned(),
            });
        }
    } else {
        meter_children.push(SceneNode::Text {
            id: "probe_out".to_owned(),
            text: "Probe out of solution".to_owned(),
        });
    }

    let mut probe_children = Vec::new();
    if let Some(science) = science {
        if extras.thermometer_attached {
            if let Some(quantity) = thermometer_quantity(science) {
                probe_children.push(SceneNode::Number(Box::new(quantity)));
            } else {
                probe_children.push(SceneNode::Text {
                    id: "heat_unavailable".to_owned(),
                    text: format!(
                        "Heat unavailable: {}",
                        science
                            .heat_unavailable_reason
                            .as_deref()
                            .unwrap_or("no computed heat temperature")
                    ),
                });
            }
        }
        if let Some(quantity) = pressure_quantity(science) {
            probe_children.push(SceneNode::Number(Box::new(quantity)));
        }
    }

    SceneTree {
        nodes: vec![
            SceneNode::Group {
                id: "bench".to_owned(),
                label: "Bench readouts".to_owned(),
                children: bench_children,
            },
            SceneNode::Group {
                id: "ph_meter".to_owned(),
                label: "pH meter".to_owned(),
                children: meter_children,
            },
            SceneNode::Group {
                id: "probes".to_owned(),
                label: "Probes and gas".to_owned(),
                children: probe_children,
            },
        ],
    }
}

/// Quantity for the tracked dispensed volume (game accounting, not solver volume).
#[must_use]
pub fn volume_quantity(timeline: &LabTimeline, data: &GameData) -> QuantityView {
    let value_text = format!("{:.1}", timeline.dispensed_ml());
    let vessel = data.vessel(timeline.vessel_id());
    let max_ml = vessel.map_or(0.0, |vessel| vessel.capacity_ml);
    let vessel_label = vessel.map_or(timeline.vessel_id(), |vessel| vessel.label.as_str());
    let inspector = QuantityInspector {
        title: "Dispensed liquid volume".to_owned(),
        value_text: value_text.clone(),
        unit: "mL".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        source: format!(
            "data/game/tools.toml and data/game/flow.toml ({}); active vessel {}; initial fill {} mL",
            data.set_by,
            vessel_label,
            timeline.setup().water_fill_ml
        ),
        method: "Sum of the initial fill and discrete flow-curve increments (flow × fixed step); wash-bottle water also adds solvent mass using the IAPWS liquid-water density.".to_owned(),
        range: format!("Displayed vessel capacity {:.0} mL; level is clamped visually if exceeded.", max_ml),
        assumptions: "Tracked dispensed volume, not a solver-computed equilibrium solution volume (no solution-density model). Aqueous reagent bottles deliver solute moles only; the wash bottle changes solvent water mass. Equilibrium state. Reaction timing: Unknown.".to_owned(),
        label_reason: "Scripted: this is game interaction accounting defined by the game data, not an engine-computed chemical quantity.".to_owned(),
        warnings: "Solver-computed concentrations are molalities on the modelled solvent mass; no solution-volume/density model is available.".to_owned(),
    };
    QuantityView {
        id: "dispensed_volume".to_owned(),
        label: "Volume".to_owned(),
        value_text,
        unit: "mL".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        inspector,
    }
}

/// Quantity for a numeric bottle label printed on the shelf.
#[must_use]
pub fn bottle_label_quantity(bottle: &Bottle, locked_reason: Option<&str>) -> QuantityView {
    let value_text = format!("{:.4} M", bottle.concentration_mol_per_l)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned();
    let warnings = match locked_reason {
        Some(reason) => format!("Bottle locked by the engine: {reason}"),
        None => "Engine trial accepted this recipe; thermodynamic coverage is limited to species in the active pack.".to_owned(),
    };
    let label_reason = match locked_reason {
        Some(_) => "Scripted: recipe label fixed by game data. The bottle is locked; the engine refused this reagent when checked.".to_owned(),
        None => "Scripted: recipe value fixed by game data; thermodynamic acceptance is checked separately by the engine.".to_owned(),
    };
    let inspector = QuantityInspector {
        title: format!("{} concentration", bottle.label),
        value_text: value_text.trim_end_matches(" M").to_owned(),
        unit: "mol/L".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        source: "data/game/bottles.toml (bottle recipe; author game design)".to_owned(),
        method: format!(
            "Recipe label for {}. Delivered solute moles = concentration × delivered volume. {}",
            bottle.formula, bottle.note
        ),
        range: format!("Bottle fill {:.0} mL (game setting).", bottle.fill_ml),
        assumptions: "Bottle concentration is a prepared recipe input, not a solver result. The active curated model is valid at 298.15 K and 1 bar. Equilibrium state. Reaction timing: Unknown.".to_owned(),
        label_reason,
        warnings,
    };
    QuantityView {
        id: format!("bottle_label_{}", bottle.id),
        label: bottle.label.clone(),
        value_text,
        unit: "M".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        inspector,
    }
}

/// Build the pH quantity from the solver result.
#[must_use]
pub fn ph_quantity(science: &EngineScience, ph: f64) -> QuantityView {
    let value_text = format!("{ph:.3}");
    let accuracy = AccuracyBadge::from_engine(&science.accuracy);
    let inspector = ph_inspector(science, &value_text, accuracy);
    QuantityView {
        id: "ph_reading".to_owned(),
        label: "pH".to_owned(),
        value_text,
        unit: "pH".to_owned(),
        accuracy,
        inspector,
    }
}

/// Build the full pH inspector from solver provenance and diagnostics.
#[must_use]
pub fn ph_inspector(
    science: &EngineScience,
    value_text: &str,
    accuracy: AccuracyBadge,
) -> QuantityInspector {
    let sources = science
        .sources
        .iter()
        .map(|source| {
            format!(
                "{} (version {}; licence {})\nAttribution: {}",
                source.title, source.version, source.licence, source.attribution
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let valid_t = science.valid_temperature_range_k.map_or_else(
        || "not declared as a finite intersection".to_owned(),
        |(min_k, max_k)| format!("{min_k:.2}–{max_k:.2} K"),
    );
    let warnings = if science.warnings.is_empty() {
        "none".to_owned()
    } else {
        science.warnings.join("; ")
    };
    let label_reason = match accuracy {
        AccuracyBadge::Measured => {
            "Measured: direct experimental observation (not emitted by the equilibrium solver)."
                .to_owned()
        }
        AccuracyBadge::Calculated => format!(
            "Calculated: solver converged={} with maximum relative element residual {:.3e}; the input/model passed the declared range and activity checks and has an evaluated source basis with documented validation.",
            science.residuals.converged, science.residuals.max_element_relative_residual
        ),
        AccuracyBadge::Estimated => "Estimated: the solver flagged this result outside a declared validity/accuracy threshold, or an input/model is explicitly estimated. See warnings.".to_owned(),
        AccuracyBadge::Scripted => {
            "Scripted: game rule or accounting value, not an engine result.".to_owned()
        }
        AccuracyBadge::Unknown => {
            "Unknown: no evaluated accuracy-bearing source basis exists, or required data are missing."
                .to_owned()
        }
    };
    let assumptions = format!(
        "pH = -log10(a_H+), using hydrogen-ion activity (not concentration). Conditions: {:.2} K ({:.2} °C), {:.0} Pa; solvent water {:.6} kg. {} Equilibrium state. Reaction timing: Unknown. Aqueous reagent pours do not add solvent water mass; only the wash bottle changes it. Dispensed volume is tracked for the vessel scale and is not an equilibrium solution volume.",
        science.temperature_k,
        science.temperature_k - 273.15,
        science.pressure_pa,
        science.water_mass_kg,
        science.standard_state_note
    );
    QuantityInspector {
        title: "pH probe".to_owned(),
        value_text: value_text.to_owned(),
        unit: "pH (dimensionless, -log10 activity)".to_owned(),
        accuracy,
        source: format!(
            "Pack: {} (version {}; licence {}).\n{}",
            science.pack_name, science.pack_version, science.pack_licence, sources
        ),
        method: format!(
            "{}; activity model: {}. Converged={}; iterations={}; active-set iterations={}.",
            science.method,
            science.activity_model,
            science.residuals.converged,
            science.iterations,
            science.active_set_iterations
        ),
        range: format!(
            "Declared model temperature range intersection: {valid_t}. Pressure 1 bar (curated model); ionic strength {:.4} mol/kg (Davies warning threshold 0.5 mol/kg).",
            science.ionic_strength_mol_per_kg
        ),
        assumptions,
        label_reason,
        warnings,
    }
}

/// Balance reading: true mass of the spatula heap under the game recipe.
#[must_use]
pub fn balance_quantity(carried_solid: Option<&SolidSpec>) -> QuantityView {
    let mass = carried_solid.map_or(0.0, SolidSpec::heap_mass_g);
    let value_text = format!("{mass:.4}");
    let (method, source, warnings) = match carried_solid {
        Some(solid) => (
            format!(
                "One spatula heap = {:.6} mol {}; mass = heap moles × nominal molar mass {:.2} g/mol (author setting).",
                solid.heap_mol, solid.label, solid.nominal_molar_mass_g_per_mol
            ),
            format!(
                "data/game/solids.toml, set_by {}; jar note: {}",
                "DamaLab game design", solid.note
            ),
            "Balance mass is a game weighing display from an author-supplied nominal molar mass, not sourced thermodynamic data. The engine receives only the heap moles via the reagent formula.".to_owned(),
        ),
        None => (
            "Spatula is empty; zero displayed for this game balance.".to_owned(),
            "data/game/solids.toml (game weighing recipe)".to_owned(),
            "Empty gauge reading, not a chemical measurement.".to_owned(),
        ),
    };
    let inspector = QuantityInspector {
        title: "Balance".to_owned(),
        value_text: value_text.clone(),
        unit: "g".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        source,
        method,
        range: "One heap mass per listed solid recipe; repeated heaps are delivered one at a time.".to_owned(),
        assumptions: "Mass is computed from the declared heap moles and nominal molar mass for this game recipe. The solver receives moles, never the displayed mass. Equilibrium state. Reaction timing: Unknown.".to_owned(),
        label_reason: "Scripted: game recipe/accounting value derived from data/game/solids.toml, not an engine result.".to_owned(),
        warnings,
    };
    QuantityView {
        id: "balance_mass".to_owned(),
        label: "Balance".to_owned(),
        value_text,
        unit: "g".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        inspector,
    }
}

/// Burette remaining-volume readout (UI-tracked tool fill).
#[must_use]
pub fn burette_quantity(
    data: &GameData,
    bottle: Option<&Bottle>,
    remaining_ml: f64,
) -> QuantityView {
    let value_text = format!("{:.2}", remaining_ml.max(0.0));
    let loaded = bottle.map_or("empty", |bottle| bottle.label.as_str());
    let inspector = QuantityInspector {
        title: "Burette".to_owned(),
        value_text: value_text.clone(),
        unit: "mL".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        source: format!(
            "data/game/tools.toml and flow.toml ({}); loaded: {loaded}",
            data.set_by
        ),
        method: format!(
            "UI tool fill ({:.1} mL capacity) minus whole drops delivered since loading. Each drop is {:.2} mL and becomes its own engine input.",
            data.burette_capacity_ml, data.flow.drop_volume_ml
        ),
        range: format!("0 to {:.1} mL; one drop = {:.2} mL.", data.burette_capacity_ml, data.flow.drop_volume_ml),
        assumptions: "Burette loading/remaining volume is tool state, not an engine input. Delivered drops add solute moles = concentration × delivered volume exactly like a pour. Equilibrium state. Reaction timing: Unknown.".to_owned(),
        label_reason: "Scripted: tool fill and drop accounting defined by game data, not a solver-computed solution volume.".to_owned(),
        warnings: "Loading the burette from a bottle is a game tool action and is not part of the engine input history; delivered drops are.".to_owned(),
    };
    QuantityView {
        id: "burette_volume".to_owned(),
        label: "Burette".to_owned(),
        value_text,
        unit: "mL".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        inspector,
    }
}

/// Computed gas-phase pressure, when the solver reports a gas phase.
#[must_use]
pub fn pressure_quantity(science: &EngineScience) -> Option<QuantityView> {
    let gas = science.gas_phase.as_ref()?;
    let value_text = format!("{:.2}", gas.total_pressure_pa);
    let accuracy = AccuracyBadge::from_engine(&science.accuracy);
    let components = gas
        .components
        .iter()
        .map(|component| {
            format!(
                "{} {:.6} mol, partial {:.2} Pa",
                component.id, component.final_amount_mol, component.partial_pressure_pa
            )
        })
        .collect::<Vec<_>>()
        .join("; ");
    let inspector = QuantityInspector {
        title: "Gas pressure gauge".to_owned(),
        value_text: value_text.clone(),
        unit: "Pa".to_owned(),
        accuracy,
        source: format!(
            "Equilibrium data pack {} (version {}; licence {})",
            science.pack_name, science.pack_version, science.pack_licence
        ),
        method: format!(
            "Fixed-volume ideal-gas phase equilibrium (p = nRT/V, fugacity p/1 bar) solved with aqueous/gas mass action and element balances. Headspace {:.3} mL. Components: {components}.",
            gas.volume_m3 * 1.0e6
        ),
        range: format!(
            "Declared model temperature range: {}; pressure standard state 1 bar.",
            science
                .valid_temperature_range_k
                .map_or_else(|| "not finite".to_owned(), |(a, b)| format!("{a:.2}–{b:.2} K"))
        ),
        assumptions: "Ideal gas in the fixed vessel headspace; no Peng-Robinson nonideality or water-vapour model. Total pressure is the sum of computed component partial pressures. Equilibrium state. Reaction timing: Unknown.".to_owned(),
        label_reason: label_reason(accuracy, science),
        warnings: if science.warnings.is_empty() {
            "none".to_owned()
        } else {
            science.warnings.join("; ")
        },
    };
    Some(QuantityView {
        id: "gas_pressure".to_owned(),
        label: "Pressure".to_owned(),
        value_text,
        unit: "Pa".to_owned(),
        accuracy,
        inspector,
    })
}

/// Thermometer reading from a computed heat estimate, when available.
#[must_use]
pub fn thermometer_quantity(science: &EngineScience) -> Option<QuantityView> {
    let heat = science.heat.as_ref()?;
    let temperature_k = heat.estimated_final_temperature_k?;
    let accuracy = AccuracyBadge::from_engine(&heat.accuracy);
    let value_text = format!("{temperature_k:.2}");
    let inspector = QuantityInspector {
        title: "Thermometer".to_owned(),
        value_text: value_text.clone(),
        unit: "K".to_owned(),
        accuracy,
        source: format!(
            "Reaction enthalpy/heat-capacity data in {}; enthalpy note: {}",
            science.pack_name,
            heat.enthalpy_source_note.as_deref().unwrap_or("not stated")
        ),
        method: "Engine heat estimate (constant reaction enthalpy and modelled solvent heat capacity) from the solved equilibrium state.".to_owned(),
        range: "Valid only within the active model's declared temperature range and thermochemical coverage.".to_owned(),
        assumptions: "Heat figures are estimates; solute partial heat capacities and re-equilibration at shifted temperature are not included. If heat is unavailable no temperature is shown. Equilibrium state. Reaction timing: Unknown.".to_owned(),
        label_reason: label_reason(accuracy, science),
        warnings: heat.note.clone().unwrap_or_else(|| {
            if science.warnings.is_empty() {
                "none".to_owned()
            } else {
                science.warnings.join("; ")
            }
        }),
    };
    Some(QuantityView {
        id: "thermometer_reading".to_owned(),
        label: "Thermometer".to_owned(),
        value_text,
        unit: "K".to_owned(),
        accuracy,
        inspector,
    })
}

fn label_reason(accuracy: AccuracyBadge, science: &EngineScience) -> String {
    match accuracy {
        AccuracyBadge::Calculated => format!(
            "Calculated: solver converged={} with maximum relative element residual {:.3e}; declared range/activity checks passed and the model has an evaluated source basis with documented validation.",
            science.residuals.converged, science.residuals.max_element_relative_residual
        ),
        AccuracyBadge::Estimated => "Estimated: the solver flagged this result outside a declared validity/accuracy threshold, or it is a heat estimate / estimated input.".to_owned(),
        AccuracyBadge::Unknown => "Unknown: no evaluated accuracy-bearing source basis exists, or required data are missing.".to_owned(),
        AccuracyBadge::Measured => "Measured: direct experimental observation.".to_owned(),
        AccuracyBadge::Scripted => "Scripted: game rule or accounting value.".to_owned(),
    }
}

/// Build a Scripted inspector entry for game-only labels (used by the UI
/// help/status chrome when a value has no on-scene badge button).
#[must_use]
pub fn game_rule_inspector(
    title: &str,
    value_text: &str,
    unit: &str,
    set_by: &str,
) -> QuantityInspector {
    QuantityInspector {
        title: title.to_owned(),
        value_text: value_text.to_owned(),
        unit: unit.to_owned(),
        accuracy: AccuracyBadge::Scripted,
        source: format!("Game data (set_by: {set_by})"),
        method: "Game presentation or interaction rule; no solver result is involved.".to_owned(),
        range: "As declared in data/game files.".to_owned(),
        assumptions: "Equilibrium state. Reaction timing: Unknown. This value does not assert chemical kinetics or a measured property.".to_owned(),
        label_reason: "Scripted: game rule, target or accounting value.".to_owned(),
        warnings: "none".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::session::{LabCommand, LabTimeline};
    use crate::bench::solver::SolverEngine;

    fn timeline() -> (GameData, LabTimeline) {
        let data = GameData::load_embedded().unwrap();
        let engine = SolverEngine::load_embedded().unwrap();
        let checks = engine.check_bottles(&data);
        let timeline = LabTimeline::new(std::sync::Arc::new(data.clone()), checks).unwrap();
        (data, timeline)
    }

    #[test]
    fn every_numeric_node_has_badge_and_inspector() {
        let (data, mut timeline) = timeline();
        timeline
            .append(LabCommand::Pour {
                bottle_id: "hcl_0_1".to_owned(),
                volume_ml: 2.0,
            })
            .unwrap();
        let engine = SolverEngine::load_embedded().unwrap();
        let science = engine.solve(timeline.current_input()).unwrap();
        let tree = build_scene_tree(&data, &timeline, Some(&science), true);
        let mut count = 0;
        tree.visit_numbers(&mut |quantity| {
            count += 1;
            assert!(!quantity.accuracy.label().is_empty());
            assert_eq!(quantity.accuracy, quantity.inspector.accuracy);
            assert!(!quantity.inspector.source.trim().is_empty());
            assert!(!quantity.inspector.method.trim().is_empty());
            assert!(!quantity.inspector.range.trim().is_empty());
            assert!(!quantity.inspector.label_reason.trim().is_empty());
            assert!(
                quantity
                    .inspector
                    .assumptions
                    .contains("Reaction timing: Unknown"),
                "missing timing honesty note on {}",
                quantity.id
            );
            assert!(
                quantity
                    .value_text
                    .chars()
                    .any(|character| character.is_ascii_digit()),
                "non-numeric value node {}",
                quantity.id
            );
        });
        assert!(count >= data.bottles.len() + 2);
        assert_eq!(
            tree.number("ph_reading").unwrap().accuracy,
            AccuracyBadge::Calculated
        );
        assert_eq!(
            tree.number("dispensed_volume").unwrap().accuracy,
            AccuracyBadge::Scripted
        );
        let locked = tree.number("bottle_label_h2so4_0_1").unwrap();
        assert!(
            locked
                .inspector
                .warnings
                .contains("Bottle locked by the engine:"),
            "{}",
            locked.inspector.warnings
        );
        let note = &locked.inspector.label_reason;
        assert!(note.contains("locked"), "{note}");
    }

    #[test]
    fn gas_pressure_is_badged_and_unavailable_heat_never_has_a_temperature_number() {
        let (data, mut timeline) = timeline();
        timeline
            .append(LabCommand::AddGas {
                gas_id: "co2_gas".to_owned(),
                amount_mol: 0.001,
            })
            .unwrap();
        let engine = SolverEngine::load_embedded().unwrap();
        let science = engine.solve(timeline.current_input()).unwrap();
        assert!(science.gas_phase.is_some());
        let tree = build_scene_tree_with(
            &data,
            &timeline,
            Some(&science),
            true,
            SceneExtras {
                thermometer_attached: true,
                carried_solid: data.solid("cacl2"),
                burette_bottle: data.bottle("naoh_1_0"),
                burette_remaining_ml: 12.5,
            },
        );
        let pressure = tree.number("gas_pressure").unwrap();
        assert_eq!(pressure.accuracy, AccuracyBadge::Calculated);
        assert!(!pressure.inspector.method.is_empty());
        if let Some(thermometer) = tree.number("thermometer_reading") {
            assert_eq!(
                thermometer.accuracy,
                AccuracyBadge::from_engine(&science.heat.as_ref().unwrap().accuracy)
            );
        }
        let mut no_heat = science.clone();
        no_heat.heat = None;
        no_heat.heat_unavailable_reason = Some("synthetic test: no enthalpy data".to_owned());
        let no_heat_tree = build_scene_tree_with(
            &data,
            &timeline,
            Some(&no_heat),
            true,
            SceneExtras {
                thermometer_attached: true,
                ..SceneExtras::default()
            },
        );
        assert!(no_heat_tree.number("thermometer_reading").is_none());
        fn has_unavailable(nodes: &[SceneNode]) -> bool {
            nodes.iter().any(|node| match node {
                SceneNode::Group { children, .. } => has_unavailable(children),
                SceneNode::Text { text, .. } => text.contains("Heat unavailable"),
                SceneNode::Number(_) => false,
            })
        }
        assert!(has_unavailable(&no_heat_tree.nodes));
        let balance = tree.number("balance_mass").unwrap();
        assert_eq!(balance.accuracy, AccuracyBadge::Scripted);
        assert!((balance.value_text.parse::<f64>().unwrap() - 0.1110).abs() < 1.0e-9);
        let burette = tree.number("burette_volume").unwrap();
        assert_eq!(burette.accuracy, AccuracyBadge::Scripted);
        tree.visit_numbers(&mut |quantity| {
            assert!(!quantity.accuracy.label().is_empty());
            assert!(!quantity.inspector.source.trim().is_empty());
            assert!(!quantity.inspector.method.trim().is_empty());
            assert!(!quantity.inspector.range.trim().is_empty());
            assert!(!quantity.inspector.label_reason.trim().is_empty());
            assert!(
                quantity
                    .inspector
                    .assumptions
                    .contains("Reaction timing: Unknown")
            );
        });
    }

    #[test]
    fn probe_out_shows_no_ph_number_and_no_engine_value_is_invented() {
        let (data, timeline) = timeline();
        let tree = build_scene_tree(&data, &timeline, None, false);
        assert!(tree.number("ph_reading").is_none());
        let meter = tree
            .nodes
            .iter()
            .find_map(|node| match node {
                SceneNode::Group { id, children, .. } if id == "ph_meter" => Some(children),
                _ => None,
            })
            .unwrap();
        assert!(matches!(meter.first(), Some(SceneNode::Text { .. })));
    }

    #[test]
    fn unknown_engine_label_falls_back_to_unknown_badge() {
        assert_eq!(
            AccuracyBadge::from_engine("something-new"),
            AccuracyBadge::Unknown
        );
        assert_eq!(
            AccuracyBadge::from_engine("estimated"),
            AccuracyBadge::Estimated
        );
    }
}
