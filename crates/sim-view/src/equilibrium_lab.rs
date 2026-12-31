//! Interactive M3 equilibrium lab for the embedded curated aqueous acid/base model.

use std::sync::Arc;

use egui::{Color32, RichText, ScrollArea, TextEdit, Ui};
use sim_core::equilibrium::{EquilibriumSolution, solve_equilibrium};
use sim_data::{DataPack, PreparedEquilibrium, build_aqueous_input, prepare_equilibrium_pack};

const M3_TEMPERATURE_K: f64 = 298.15;
const M3_PRESSURE_PA: f64 = 100_000.0;

/// Computed equilibrium result shown in the UI.
#[derive(Debug)]
pub struct EquilibriumDisplay {
    /// Solver solution.
    pub solution: EquilibriumSolution,
    /// Reagent formula, or `None` for pure water.
    pub reagent_formula: Option<String>,
    /// Reagent amount in moles.
    pub amount_mol: f64,
    /// Water mass in kilograms.
    pub water_mass_kg: f64,
    /// Solvent species identifier.
    pub solvent_species: String,
}

/// Run one equilibrium calculation for the curated model.
pub fn run_equilibrium(
    prepared: &PreparedEquilibrium,
    reagent_formula: &str,
    amount_mol: f64,
    water_mass_kg: f64,
) -> Result<EquilibriumDisplay, String> {
    if !amount_mol.is_finite() || amount_mol < 0.0 {
        return Err("reagent amount must be finite and non-negative".to_owned());
    }
    if !water_mass_kg.is_finite() || water_mass_kg <= 0.0 {
        return Err("water mass must be finite and positive".to_owned());
    }
    let additions = if amount_mol == 0.0 {
        Vec::new()
    } else {
        let formula = reagent_formula.trim();
        if formula.is_empty() {
            return Err("enter a reagent formula when amount is greater than zero".to_owned());
        }
        vec![(formula.to_owned(), amount_mol)]
    };
    let input = build_aqueous_input(M3_TEMPERATURE_K, M3_PRESSURE_PA, water_mass_kg, &additions)?;
    let solution = solve_equilibrium(&prepared.model, prepared.activity.as_ref(), &input)
        .map_err(|error| format!("equilibrium calculation failed: {error}"))?;
    let solvent_species = prepared
        .model
        .species
        .get(prepared.model.solvent_index)
        .map(|species| species.id.clone())
        .unwrap_or_else(|| "solvent".to_owned());
    Ok(EquilibriumDisplay {
        solution,
        solvent_species,
        reagent_formula: if amount_mol == 0.0 {
            None
        } else {
            Some(reagent_formula.trim().to_owned())
        },
        amount_mol,
        water_mass_kg,
    })
}

/// State for the Equilibrium Lab tab.
#[derive(Debug)]
pub struct EquilibriumLabState {
    pack: Option<Arc<DataPack>>,
    prepared: Option<PreparedEquilibrium>,
    load_error: Option<String>,
    reagent_formula: String,
    amount_text: String,
    water_mass_text: String,
    result: Option<Result<EquilibriumDisplay, String>>,
    result_input_key: Option<(String, String, String)>,
}

impl EquilibriumLabState {
    /// Build state from the embedded curated equilibrium pack.
    #[must_use]
    pub fn new(pack: Option<Arc<DataPack>>, load_error: Option<String>) -> Self {
        let mut state = Self {
            prepared: None,
            pack,
            load_error,
            reagent_formula: "HCl".to_owned(),
            amount_text: "0.001".to_owned(),
            water_mass_text: "1.0".to_owned(),
            result: None,
            result_input_key: None,
        };
        if state.load_error.is_none()
            && let Some(pack) = &state.pack
        {
            match prepare_equilibrium_pack(pack) {
                Ok(prepared) => state.prepared = Some(prepared),
                Err(error) => state.load_error = Some(error),
            }
        }
        state
    }

    fn apply_preset(&mut self, formula: &str, amount: &str) {
        self.reagent_formula = formula.to_owned();
        self.amount_text = amount.to_owned();
        self.result = None;
        self.result_input_key = None;
    }

    fn input_key(&self) -> (String, String, String) {
        (
            self.reagent_formula.clone(),
            self.amount_text.clone(),
            self.water_mass_text.clone(),
        )
    }

    fn result_is_stale(&self) -> bool {
        self.result.is_some() && self.result_input_key.as_ref() != Some(&self.input_key())
    }

    fn run(&mut self) {
        self.result_input_key = Some(self.input_key());
        let Some(prepared) = &self.prepared else {
            self.result = Some(Err("equilibrium data is not loaded".to_owned()));
            return;
        };
        let amount = match self.amount_text.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => {
                self.result = Some(Err(format!(
                    "reagent amount `{}` is not a number",
                    self.amount_text
                )));
                return;
            }
        };
        let water_mass = match self.water_mass_text.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => {
                self.result = Some(Err(format!(
                    "water mass `{}` is not a number",
                    self.water_mass_text
                )));
                return;
            }
        };
        self.result = Some(run_equilibrium(
            prepared,
            &self.reagent_formula,
            amount,
            water_mass,
        ));
    }

    /// Draw the Equilibrium Lab tab.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.heading("Equilibrium Lab");
        ui.label(
            "M3 Gibbs-energy minimisation with Davies activity at 25 °C using the embedded curated PHREEQC + CHNOSZ water/HCl/NaOH/acetic-acid model.",
        );
        if let Some(pack) = &self.pack {
            for source in &pack.sources {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Source: {} | licence: {} | version: {}",
                            source.title, source.licence, source.version
                        ))
                        .small(),
                    )
                    .wrap(),
                );
            }
            ui.small(format!("Data pack: {}", pack.pack.id));
        }
        if let Some(error) = &self.load_error {
            ui.colored_label(
                Color32::from_rgb(220, 80, 80),
                format!("Data error: {error}"),
            );
            return;
        }
        if self.prepared.is_none() {
            ui.label("No curated equilibrium dataset is loaded.");
            return;
        }

        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Presets:");
            if ui.button("Pure water").clicked() {
                self.apply_preset("HCl", "0.0");
            }
            if ui.button("0.001 mol HCl").clicked() {
                self.apply_preset("HCl", "0.001");
            }
            if ui.button("0.1 mol HCl").clicked() {
                self.apply_preset("HCl", "0.1");
            }
            if ui.button("0.001 mol NaOH").clicked() {
                self.apply_preset("NaOH", "0.001");
            }
            if ui.button("0.1 mol acetic acid").clicked() {
                self.apply_preset("CH3COOH", "0.1");
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Water mass (kg):");
            ui.add(TextEdit::singleline(&mut self.water_mass_text).desired_width(90.0));
            ui.label("Reagent formula:");
            ui.add(TextEdit::singleline(&mut self.reagent_formula).desired_width(100.0));
            ui.label("Amount (mol):");
            ui.add(TextEdit::singleline(&mut self.amount_text).desired_width(100.0));
        });
        ui.small(format!(
            "Fixed conditions: T = {M3_TEMPERATURE_K} K (25 °C), P = {M3_PRESSURE_PA} Pa (1 bar). M3 curated data are valid at 298.15 K only."
        ));
        ui.small("Presets cover water, HCl, NaOH and acetic acid; free formula input accepts neutral reagents present in the curated model.");
        if ui.button("Run equilibrium").clicked() {
            self.run();
        }
        ui.small("Timing: Unknown (equilibrium state only; no time or kinetics modelled in M3).");
        if self.result_is_stale() {
            ui.colored_label(
                Color32::from_rgb(220, 150, 40),
                "Inputs changed — the result below is stale. Run equilibrium again.",
            );
        }
        ui.separator();
        match &self.result {
            None => {
                ui.label("Choose a preset or enter a reagent, then run equilibrium.");
            }
            Some(Err(error)) => {
                ui.colored_label(
                    Color32::from_rgb(220, 80, 80),
                    format!("Equilibrium error: {error}"),
                );
            }
            Some(Ok(display)) => Self::show_result(ui, display),
        }
    }

    fn show_result(ui: &mut Ui, display: &EquilibriumDisplay) {
        let solution = &display.solution;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(match solution.ph {
                    Some(ph) => format!("pH = {ph:.3}"),
                    None => "pH unavailable".to_owned(),
                })
                .strong()
                .size(22.0),
            );
            ui.label(format!("accuracy: {}", solution.accuracy.as_str()));
            ui.label(format!(
                "converged: {} ({} iterations)",
                solution.residuals.converged, solution.iterations
            ));
        });
        ui.horizontal_wrapped(|ui| {
            match &display.reagent_formula {
                Some(formula) => {
                    ui.label(format!(
                        "{} mol {} in {} kg water",
                        display.amount_mol, formula, display.water_mass_kg
                    ));
                }
                None => {
                    ui.label(format!("pure water, {} kg", display.water_mass_kg));
                }
            };
            ui.label(format!(
                "I = {:.3e} mol/kg",
                solution.ionic_strength_mol_per_kg
            ));
            ui.label(format!("a_w = {:.6}", solution.water_activity));
        });
        if !solution.warnings.is_empty() {
            for warning in &solution.warnings {
                ui.colored_label(
                    Color32::from_rgb(220, 150, 40),
                    format!("Warning: {warning}"),
                );
            }
        }
        ui.add_space(4.0);
        ScrollArea::vertical()
            .id_salt("equilibrium_results_table")
            .max_height(240.0)
            .show(ui, |ui| {
                egui::Grid::new("equilibrium_results_grid")
                    .num_columns(6)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Species");
                        ui.strong("z");
                        ui.strong("Molality (mol/kg)");
                        ui.strong("gamma");
                        ui.strong("Activity");
                        ui.strong("Amount (mol)");
                        ui.end_row();
                        for species in &solution.species {
                            ui.monospace(&species.id);
                            ui.monospace(format!("{}", species.charge));
                            if species.id == display.solvent_species {
                                ui.monospace("solvent");
                            } else {
                                ui.monospace(format!("{:.5e}", species.molality_mol_per_kg));
                            }
                            ui.monospace(format!("{:.6}", species.activity_coefficient));
                            ui.monospace(format!("{:.5e}", species.activity));
                            ui.monospace(format!("{:.5e}", species.amount_mol));
                            ui.end_row();
                        }
                    });
            });
        if !solution.excluded_species.is_empty() {
            ui.small(format!(
                "Excluded (zero element total): {}",
                solution.excluded_species.join(", ")
            ));
        }
        ui.small(format!(
            "Residuals: mass action {:.2e} log10 | max element {:.2e} relative | charge {:.2e} mol",
            solution.residuals.max_mass_action_log10_residual,
            solution.residuals.max_element_relative_residual,
            solution.residuals.charge_balance_mol
        ));
        egui::CollapsingHeader::new("Model, assumptions and sources")
            .default_open(false)
            .show(ui, |ui| {
                ui.small(solution.method);
                ui.small(format!("Activity model: {}", solution.activity_model));
                ui.small(&solution.standard_state_note);
                ui.small(
                    "Water activity uses the ideal mole-fraction model. Accuracy is the weakest input label; PHREEQC and CHNOSZ records currently carry `unknown` because the sources state no per-record accuracy. Acetic-acid dissociation logK is derived from CHNOSZ v2.3.0 organic_aq.csv Gibbs energies (Shock, 1995) with explicit provenance. Davies A(T) is derived from IAPWS SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97 static dielectric constant (A ≈ 0.5098 at 25 °C; accuracy calculated); warning threshold I = 0.5 mol/kg (estimated project-specification threshold). This curated M3 pack is still restricted to 298.15 K by its curated logK ranges. Phases, gases, redox and heat are not included in M3.",
                );
                for (element, balance) in &solution.residuals.element_balances {
                    ui.small(format!(
                        "{element}: input {:.9e} mol, calculated {:.9e} mol, relative residual {:.2e}",
                        balance.input_mol, balance.calculated_mol, balance.relative_residual
                    ));
                }
            });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::packs::{EQUILIBRIUM_PACK_KEY, embedded_pack, load_embedded_pack};

    #[test]
    fn embedded_equilibrium_lab_computes_pure_water_and_hcl() {
        let descriptor = embedded_pack(EQUILIBRIUM_PACK_KEY).unwrap();
        let pack = load_embedded_pack(descriptor).unwrap();
        let prepared = prepare_equilibrium_pack(&pack).unwrap();
        let pure = run_equilibrium(&prepared, "HCl", 0.0, 1.0).unwrap();
        let ph = pure.solution.ph.unwrap();
        assert!((ph - 7.0).abs() <= 0.02, "pH = {ph}");
        let acid = run_equilibrium(&prepared, "HCl", 0.001, 1.0).unwrap();
        let ph = acid.solution.ph.unwrap();
        assert!((ph - 3.02).abs() <= 0.05, "pH = {ph}");
        let acetic = run_equilibrium(&prepared, "CH3COOH", 0.1, 1.0).unwrap();
        let ph = acetic.solution.ph.unwrap();
        assert!((ph - 2.88).abs() <= 0.05, "acetic acid pH = {ph}");
    }

    #[test]
    fn changing_inputs_marks_displayed_result_stale() {
        let descriptor = embedded_pack(EQUILIBRIUM_PACK_KEY).unwrap();
        let pack = Arc::new(load_embedded_pack(descriptor).unwrap());
        let mut state = EquilibriumLabState::new(Some(pack), None);
        state.run();
        assert!(state.result.is_some());
        assert!(!state.result_is_stale());

        state.amount_text = "0.002".to_owned();
        assert!(state.result_is_stale());
        state.apply_preset("NaOH", "0.001");
        assert!(state.result.is_none());
        assert!(!state.result_is_stale());
    }
}
