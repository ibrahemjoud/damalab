//! Computed-state-driven visual effect targets.
//!
//! Every function here maps solver outputs to cosmetic presentation values.
//! The mapping constants live in `data/game/effects.toml` and
//! `data/game/species_colours.toml`; the solver never reads them.

use super::data::{GameData, RgbColour};
use super::protocol::EngineScience;

/// Result of the illustrative species-colour blend.
#[derive(Debug, Clone, PartialEq)]
pub struct SolutionColour {
    /// Blended illustrative tint.
    pub colour: RgbColour,
    /// Tint opacity from the strongest colour contribution.
    pub alpha: f32,
    /// Species that contributed colour, with visual weight.
    pub contributors: Vec<(String, f32)>,
    /// Active species with no colour assignment (drawn colourless).
    pub unassigned_species: Vec<String>,
}

/// Blend the illustrative solution tint from solver species molalities.
#[must_use]
pub fn blend_solution_colour(data: &GameData, science: &EngineScience) -> SolutionColour {
    let mut sum_r = 0.0_f64;
    let mut sum_g = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let mut sum_weight = 0.0_f64;
    let mut max_weight = 0.0_f64;
    let mut contributors = Vec::new();
    let mut unassigned = Vec::new();
    for species in &science.species {
        if species.id == "H2O" || species.molality_mol_per_kg <= 0.0 {
            continue;
        }
        let assignment = data
            .species_colours
            .iter()
            .find(|entry| entry.species == species.id);
        let Some(assignment) = assignment else {
            if species.amount_mol > 1.0e-10 {
                unassigned.push(species.id.clone());
            }
            continue;
        };
        if species.molality_mol_per_kg <= assignment.min_mol_per_kg {
            continue;
        }
        let weight = ((species.molality_mol_per_kg - assignment.min_mol_per_kg)
            / (assignment.full_mol_per_kg - assignment.min_mol_per_kg))
            .clamp(0.0, 1.0);
        if weight <= 0.0 {
            continue;
        }
        let colour = assignment.colour;
        sum_r += f64::from(colour.r) * weight;
        sum_g += f64::from(colour.g) * weight;
        sum_b += f64::from(colour.b) * weight;
        sum_weight += weight;
        max_weight = max_weight.max(weight);
        contributors.push((species.id.clone(), weight as f32));
    }
    unassigned.sort();
    contributors.sort_by(|a, b| a.0.cmp(&b.0));
    if sum_weight <= 0.0 {
        return SolutionColour {
            colour: data.effects.base_liquid_colour,
            alpha: data.effects.base_liquid_alpha,
            contributors,
            unassigned_species: unassigned,
        };
    }
    let colour = RgbColour {
        r: (sum_r / sum_weight).round().clamp(0.0, 255.0) as u8,
        g: (sum_g / sum_weight).round().clamp(0.0, 255.0) as u8,
        b: (sum_b / sum_weight).round().clamp(0.0, 255.0) as u8,
    };
    // Mix the illustrative species tint over the neutral water hue.
    let strength = (max_weight as f32).clamp(0.0, 1.0);
    let base = data.effects.base_liquid_colour;
    let mixed = RgbColour {
        r: (f32::from(base.r) * (1.0 - strength) + f32::from(colour.r) * strength).round() as u8,
        g: (f32::from(base.g) * (1.0 - strength) + f32::from(colour.g) * strength).round() as u8,
        b: (f32::from(base.b) * (1.0 - strength) + f32::from(colour.b) * strength).round() as u8,
    };
    SolutionColour {
        colour: mixed,
        alpha: (data.effects.base_liquid_alpha + 0.22 * strength).min(0.92),
        contributors,
        unassigned_species: unassigned,
    }
}

/// Cosmetic particle count for a computed total solid amount.
///
/// Returns zero when the solver reports no solid. The function is
/// non-decreasing with solid moles until the declared visual cap.
#[must_use]
pub fn particle_count(effects: &super::data::EffectsConfig, total_solid_mol: f64) -> u32 {
    if !total_solid_mol.is_finite() || total_solid_mol <= 0.0 {
        return 0;
    }
    let raw = (total_solid_mol / effects.solid_moles_per_particle).ceil();
    if !raw.is_finite() || raw <= f64::from(effects.solid_min_particles) {
        return effects.solid_min_particles;
    }
    let capped = raw.min(f64::from(effects.solid_max_particles));
    capped
        .round()
        .clamp(1.0, f64::from(effects.solid_max_particles)) as u32
}

/// Cosmetic bubble count driven by a positive computed gas-amount increase.
///
/// A zero or negative change produces no bubbles. Rate/count mapping is
/// cosmetic; the engine supplies no kinetic timescale.
#[must_use]
pub fn bubble_count(effects: &super::data::EffectsConfig, gas_delta_mol: f64) -> u32 {
    if !gas_delta_mol.is_finite()
        || gas_delta_mol < effects.gas_min_delta_mol
        || effects.gas_bubbles_per_mol <= 0.0
    {
        return 0;
    }
    let raw = (gas_delta_mol * effects.gas_bubbles_per_mol).ceil();
    if !raw.is_finite() || raw <= 0.0 {
        return 0;
    }
    raw.min(f64::from(effects.gas_max_bubbles)) as u32
}

/// Thermal glass tint from the computed equilibrium temperature.
#[must_use]
pub fn thermal_tint(
    effects: &super::data::EffectsConfig,
    temperature_k: Option<f64>,
) -> Option<RgbColour> {
    let temperature_k = temperature_k?;
    if !temperature_k.is_finite() {
        return None;
    }
    let fraction = ((temperature_k - effects.thermal_tint_reference_k)
        / effects.thermal_tint_span_k)
        .clamp(-1.0, 1.0) as f32;
    let (base, target, t) = if fraction >= 0.0 {
        (
            effects.thermal_tint_reference_colour(),
            effects.thermal_tint_warm,
            fraction,
        )
    } else {
        (
            effects.thermal_tint_reference_colour(),
            effects.thermal_tint_cool,
            -fraction,
        )
    };
    Some(RgbColour {
        r: (f32::from(base.r) * (1.0 - t) + f32::from(target.r) * t).round() as u8,
        g: (f32::from(base.g) * (1.0 - t) + f32::from(target.g) * t).round() as u8,
        b: (f32::from(base.b) * (1.0 - t) + f32::from(target.b) * t).round() as u8,
    })
}

impl super::data::EffectsConfig {
    fn thermal_tint_reference_colour(&self) -> RgbColour {
        RgbColour {
            r: 178,
            g: 207,
            b: 220,
        }
    }
}

/// Effect targets derived from one engine result and its predecessor.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectTargets {
    /// Illustrative liquid colour.
    pub liquid_colour: RgbColour,
    /// Liquid tint alpha.
    pub liquid_alpha: f32,
    /// Illustrative colour notes.
    pub colour_info: SolutionColour,
    /// Number of solid particles to draw (zero if no solid).
    pub particles: u32,
    /// Colour of the dominant solid phase.
    pub particle_colour: RgbColour,
    /// True if the dominant solid phase has no colour assignment.
    pub particle_colour_unassigned: bool,
    /// Number of bubbles triggered by a positive gas increase.
    pub bubbles: u32,
    /// Total gas-phase pressure if present.
    pub gas_pressure_pa: Option<f64>,
    /// Change in total gas moles from the previous result.
    pub gas_delta_mol: f64,
    /// Thermal glass tint, when a computed heat temperature exists.
    pub thermal_tint: Option<RgbColour>,
}

/// Compute all effect targets from solver outputs.
#[must_use]
pub fn effect_targets(
    data: &GameData,
    previous: Option<&EngineScience>,
    current: &EngineScience,
) -> EffectTargets {
    let colour_info = blend_solution_colour(data, current);
    let particles = particle_count(&data.effects, current.total_solid_mol());
    let dominant_phase = current
        .phases
        .iter()
        .filter(|phase| phase.final_amount_mol > 0.0)
        .max_by(|a, b| a.final_amount_mol.total_cmp(&b.final_amount_mol));
    let (particle_colour, particle_colour_unassigned) = match dominant_phase {
        Some(phase) => match data.effects.phase_colour(&phase.id) {
            Some(colour) => (colour, false),
            None => (
                RgbColour {
                    r: 240,
                    g: 240,
                    b: 240,
                },
                true,
            ),
        },
        None => (
            RgbColour {
                r: 240,
                g: 240,
                b: 240,
            },
            true,
        ),
    };
    let gas_delta_mol = current.total_gas_mol()
        - previous.map_or(current.total_gas_mol(), EngineScience::total_gas_mol);
    let bubbles = bubble_count(&data.effects, gas_delta_mol);
    let thermal_tint = thermal_tint(
        &data.effects,
        current
            .heat
            .as_ref()
            .and_then(|heat| heat.estimated_final_temperature_k),
    );
    EffectTargets {
        liquid_colour: colour_info.colour,
        liquid_alpha: colour_info.alpha,
        colour_info,
        particles,
        particle_colour,
        particle_colour_unassigned,
        bubbles,
        gas_pressure_pa: current.gas_phase.as_ref().map(|gas| gas.total_pressure_pa),
        gas_delta_mol,
        thermal_tint,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::protocol::{EngineInput, ReagentAddition};
    use crate::bench::solver::SolverEngine;

    fn engine() -> SolverEngine {
        SolverEngine::load_embedded().unwrap()
    }

    fn input(additions: &[(&str, f64)]) -> EngineInput {
        EngineInput {
            water_mass_kg: 0.1,
            additions: additions
                .iter()
                .map(|(formula, moles)| ReagentAddition {
                    formula: (*formula).to_owned(),
                    amount_mol: *moles,
                })
                .collect(),
            temperature_k: 298.15,
            pressure_pa: 100_000.0,
            gas_volume_m3: 0.0,
            initial_gases: Vec::new(),
        }
    }

    #[test]
    fn particle_count_is_zero_for_no_solid_and_non_decreasing_with_moles() {
        let data = GameData::load_embedded().unwrap();
        assert_eq!(particle_count(&data.effects, 0.0), 0);
        assert_eq!(particle_count(&data.effects, -1.0), 0);
        let mut previous = 0;
        for step in 1..=40 {
            let count = particle_count(&data.effects, f64::from(step) * 0.00001);
            assert!(count >= previous, "{count} < {previous}");
            assert!(count <= data.effects.solid_max_particles);
            previous = count;
        }
        assert!(previous > 1);
    }

    #[test]
    fn bubbles_require_a_positive_gas_change() {
        let data = GameData::load_embedded().unwrap();
        assert_eq!(bubble_count(&data.effects, 0.0), 0);
        assert_eq!(bubble_count(&data.effects, -0.01), 0);
        assert_eq!(bubble_count(&data.effects, 1.0e-9), 0);
        assert!(bubble_count(&data.effects, 0.0001) > 0);
        assert_eq!(
            bubble_count(&data.effects, 100.0),
            data.effects.gas_max_bubbles
        );
    }

    #[test]
    fn solver_agcl_precipitate_creates_particles_and_colour_notes() {
        let data = GameData::load_embedded().unwrap();
        let engine = engine();
        let before = engine.solve(&input(&[("AgNO3", 0.001)])).unwrap();
        let after = engine
            .solve(&input(&[("AgNO3", 0.001), ("NaCl", 0.001)]))
            .unwrap();
        let targets = effect_targets(&data, Some(&before), &after);
        assert!(targets.particles > 0, "AgCl solid should create particles");
        assert!(after.total_solid_mol() > 0.0);
        assert!(!targets.particle_colour_unassigned);
        assert!(targets.gas_pressure_pa.is_none());
        assert_eq!(targets.bubbles, 0);
        // Colourless ions are reported as having no colour assignment.
        assert!(
            targets
                .colour_info
                .unassigned_species
                .iter()
                .any(|id| id == "Ag+")
        );
        assert!(
            targets
                .colour_info
                .unassigned_species
                .iter()
                .any(|id| id == "Cl-")
        );
    }

    #[test]
    fn fe_solutions_get_an_illustrative_tint_and_no_unknown_colour_is_invented() {
        let data = GameData::load_embedded().unwrap();
        let engine = engine();
        let fe2 = engine.solve(&input(&[("FeCl2", 0.005)])).unwrap();
        let fe3 = engine.solve(&input(&[("FeCl3", 0.005)])).unwrap();
        let colour2 = blend_solution_colour(&data, &fe2);
        let colour3 = blend_solution_colour(&data, &fe3);
        assert!(!colour2.contributors.is_empty());
        assert!(!colour3.contributors.is_empty());
        assert_ne!(colour2.colour, colour3.colour);
        assert!(colour2.unassigned_species.iter().any(|id| id == "Cl-"));
        let pure = engine.solve(&input(&[])).unwrap();
        let pure_colour = blend_solution_colour(&data, &pure);
        assert_eq!(pure_colour.colour, data.effects.base_liquid_colour);
        assert!(pure_colour.contributors.is_empty());
    }
}
