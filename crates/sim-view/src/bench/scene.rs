//! Testable scene tree, numeric readouts, accuracy badges and inspector data.
//!
//! The 2D wgpu painter and the future 3D renderer consume the same solver
//! state and quantity model; neither renderer owns any scientific values.

use super::data::GameData;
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

/// Build the scene tree for the current bench state.
#[must_use]
pub fn build_scene_tree(
    data: &GameData,
    timeline: &LabTimeline,
    science: Option<&EngineScience>,
    probe_attached: bool,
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
        ],
    }
}

/// Quantity for the tracked dispensed volume (game accounting, not solver volume).
#[must_use]
pub fn volume_quantity(timeline: &LabTimeline, data: &GameData) -> QuantityView {
    let value_text = format!("{:.1}", timeline.dispensed_ml());
    let max_ml = data
        .vessel(&data.initial_vessel)
        .map_or(0.0, |vessel| vessel.capacity_ml);
    let inspector = QuantityInspector {
        title: "Dispensed liquid volume".to_owned(),
        value_text: value_text.clone(),
        unit: "mL".to_owned(),
        accuracy: AccuracyBadge::Scripted,
        source: format!(
            "data/game/tools.toml and data/game/flow.toml ({}); initial fill {} mL",
            data.set_by, data.initial_fill_ml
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
pub fn bottle_label_quantity(
    bottle: &super::data::Bottle,
    locked_reason: Option<&str>,
) -> QuantityView {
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
