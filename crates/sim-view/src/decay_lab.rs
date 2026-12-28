//! Interactive M2 decay lab built on the embedded IAEA ground-state pack.

use std::sync::Arc;

use egui::{Color32, ComboBox, RichText, ScrollArea, TextEdit, Ui};
use sim_core::decay::{DecayNetwork, DecayState};
use sim_data::{DataPack, Dimension, IaeaGroundStateDataset, Unit};

const TIME_UNITS: [Unit; 5] = [
    Unit::Second,
    Unit::Minute,
    Unit::Hour,
    Unit::Day,
    Unit::JulianYear,
];

/// Computed decay result shown in the UI.
#[derive(Debug, Clone)]
pub struct DecayDisplay {
    /// Solver network for the reachable chain.
    pub network: DecayNetwork,
    /// Atom inventory at the requested time.
    pub state: DecayState,
    /// Adaptation/sink warnings.
    pub warnings: Vec<String>,
    /// Requested time in seconds.
    pub time_seconds: f64,
    /// User-entered time label.
    pub time_label: String,
    /// Initial atom count.
    pub initial_atoms: f64,
    /// Initial nuclide name.
    pub nuclide_name: String,
}

/// Parse inputs and run one decay calculation against the IAEA dataset.
pub fn run_decay(
    dataset: &IaeaGroundStateDataset,
    nuclide_name: &str,
    atoms_text: &str,
    time_text: &str,
    time_unit: Unit,
) -> Result<DecayDisplay, String> {
    let nuclide = dataset
        .find_by_name(nuclide_name)
        .ok_or_else(|| format!("nuclide `{nuclide_name}` is not in the embedded IAEA data"))?;
    let atoms = atoms_text
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("initial atoms `{atoms_text}` is not a number"))?;
    if !atoms.is_finite() || atoms < 0.0 {
        return Err("initial atoms must be finite and non-negative".to_owned());
    }
    if time_unit.dimension() != Dimension::Time {
        return Err(format!("unit `{}` is not a time unit", time_unit.symbol()));
    }
    let time_value = time_text
        .trim()
        .parse::<f64>()
        .map_err(|_| format!("time value `{time_text}` is not a number"))?;
    if !time_value.is_finite() || time_value < 0.0 {
        return Err("time value must be finite and non-negative".to_owned());
    }
    let seconds = time_unit.to_si(time_value);
    if !seconds.is_finite() || seconds < 0.0 {
        return Err("time conversion produced an invalid number of seconds".to_owned());
    }
    let (network, warnings) = dataset.build_decay_network(&[(nuclide.id, atoms)])?;
    let state = network
        .solve(&[(nuclide.id, atoms)], seconds)
        .map_err(|error| format!("decay solve failed: {error}"))?;
    Ok(DecayDisplay {
        network,
        state,
        warnings,
        time_seconds: seconds,
        time_label: format!("{time_text} {}", time_unit.symbol()),
        initial_atoms: atoms,
        nuclide_name: nuclide.name.clone(),
    })
}

/// State for the Decay Lab tab.
#[derive(Debug)]
pub struct DecayLabState {
    pack: Option<Arc<DataPack>>,
    dataset: Option<Arc<IaeaGroundStateDataset>>,
    load_error: Option<String>,
    nuclide_names: Vec<String>,
    nuclide_filter: String,
    selected_nuclide: Option<String>,
    atoms_text: String,
    time_text: String,
    time_unit: Unit,
    result: Option<Result<DecayDisplay, String>>,
}

impl DecayLabState {
    /// Build the state from the embedded IAEA pack.
    #[must_use]
    pub fn new(pack: Option<Arc<DataPack>>, load_error: Option<String>) -> Self {
        let mut state = Self {
            pack,
            dataset: None,
            load_error,
            nuclide_names: Vec::new(),
            nuclide_filter: String::new(),
            selected_nuclide: None,
            atoms_text: "1e12".to_owned(),
            time_text: "1".to_owned(),
            time_unit: Unit::Day,
            result: None,
        };
        if let Some(pack) = &state.pack {
            match IaeaGroundStateDataset::from_pack(pack) {
                Ok(dataset) => {
                    state.nuclide_names = dataset.names().map(str::to_owned).collect();
                    state.selected_nuclide = if dataset.find_by_name("Co-60").is_some() {
                        Some("Co-60".to_owned())
                    } else {
                        state.nuclide_names.first().cloned()
                    };
                    state.dataset = Some(Arc::new(dataset));
                }
                Err(error) => state.load_error = Some(error),
            }
        }
        state
    }

    fn apply_preset(&mut self, name: &str) {
        let Some(dataset) = self.dataset.as_ref().map(Arc::clone) else {
            return;
        };
        let Some(nuclide) = dataset.find_by_name(name) else {
            return;
        };
        self.selected_nuclide = Some(nuclide.name.clone());
        self.result = None;
        if let Some(half_life) = nuclide.half_life_seconds {
            let (unit, value) = if half_life >= Unit::JulianYear.factor_to_si() {
                (
                    Unit::JulianYear,
                    half_life / Unit::JulianYear.factor_to_si(),
                )
            } else if half_life >= Unit::Day.factor_to_si() {
                (Unit::Day, half_life / Unit::Day.factor_to_si())
            } else if half_life >= Unit::Hour.factor_to_si() {
                (Unit::Hour, half_life / Unit::Hour.factor_to_si())
            } else {
                (Unit::Second, half_life)
            };
            self.time_unit = unit;
            self.time_text = format!("{value:.8}");
        }
    }

    fn run(&mut self) {
        let Some(dataset) = self.dataset.as_ref().map(Arc::clone) else {
            self.result = Some(Err("IAEA ground-state data is not loaded".to_owned()));
            return;
        };
        let Some(name) = self.selected_nuclide.clone() else {
            self.result = Some(Err("select a nuclide first".to_owned()));
            return;
        };
        self.result = Some(run_decay(
            dataset.as_ref(),
            &name,
            &self.atoms_text,
            &self.time_text,
            self.time_unit,
        ));
    }

    /// Draw the Decay Lab tab.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.heading("Decay Lab");
        ui.label("M2 Bateman solver using the embedded IAEA LiveChart ground_states snapshot.");
        if let Some(pack) = &self.pack {
            if let Some(source) = pack.sources.first() {
                ui.small(format!(
                    "Source: {} | licence: {} | version: {}",
                    source.title, source.licence, source.version
                ));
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
        let Some(dataset) = self.dataset.as_ref().map(Arc::clone) else {
            ui.label("No IAEA decay dataset is loaded.");
            return;
        };

        ui.separator();
        let presets: Vec<&str> = ["Co-60", "U-238", "K-40", "Cs-137", "I-131"]
            .into_iter()
            .filter(|name| dataset.find_by_name(name).is_some())
            .collect();
        let mut preset_clicked: Option<&str> = None;
        ui.horizontal_wrapped(|ui| {
            ui.label("Quick presets (one half-life):");
            for name in presets {
                if ui.button(name).clicked() {
                    preset_clicked = Some(name);
                }
            }
        });
        if let Some(name) = preset_clicked {
            self.apply_preset(name);
        }

        ui.separator();
        if let Some(name) = &self.selected_nuclide
            && let Some(nuclide) = dataset.find_by_name(name)
        {
            let half_life = match (
                &nuclide.half_life_text,
                &nuclide.half_life_unit,
                nuclide.half_life_seconds,
            ) {
                (Some(text), unit, Some(seconds)) => format!(
                    "{}{} {} ({seconds:.6e} s)",
                    nuclide
                        .half_life_operator
                        .as_deref()
                        .map(|operator| format!("{operator} "))
                        .unwrap_or_default(),
                    text,
                    unit.as_deref().unwrap_or("")
                ),
                (Some(text), unit, None) => format!("{text} {}", unit.as_deref().unwrap_or("")),
                (None, _, Some(seconds)) => format!("{seconds:.6e} s"),
                (None, _, None) => "not stated".to_owned(),
            };
            ui.label(RichText::new(format!("Selected: {} ({half_life})", nuclide.name)).strong());
            if !nuclide.decay_modes.is_empty() {
                let modes = nuclide
                    .decay_modes
                    .iter()
                    .map(|mode| match mode.branch_percent {
                        Some(percent) => format!("{} {percent}%", mode.mode),
                        None => mode.mode.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                ui.small(format!("Decay modes: {modes}"));
            }
        }

        ui.horizontal(|ui| {
            ui.label("Find nuclide:");
            ui.add(
                TextEdit::singleline(&mut self.nuclide_filter)
                    .hint_text("e.g. Co-60, U-238, symbol or mass")
                    .desired_width(220.0),
            );
            if ui.button("Clear").clicked() {
                self.nuclide_filter.clear();
            }
        });
        let filter = self.nuclide_filter.trim().to_ascii_lowercase();
        let matching: Vec<String> = self
            .nuclide_names
            .iter()
            .filter(|name| filter.is_empty() || name.to_ascii_lowercase().contains(&filter))
            .take(80)
            .cloned()
            .collect();
        let total_matches = self
            .nuclide_names
            .iter()
            .filter(|name| filter.is_empty() || name.to_ascii_lowercase().contains(&filter))
            .count();
        ScrollArea::vertical()
            .id_salt("nuclide_matches")
            .max_height(120.0)
            .show(ui, |ui| {
                for name in &matching {
                    let selected = self.selected_nuclide.as_deref() == Some(name.as_str());
                    if ui.selectable_label(selected, name).clicked() {
                        self.selected_nuclide = Some(name.clone());
                        self.result = None;
                    }
                }
            });
        if total_matches > matching.len() {
            ui.small(format!(
                "Showing {} of {total_matches} matching nuclides; refine the filter to narrow the list.",
                matching.len()
            ));
        } else {
            ui.small(format!("{total_matches} matching nuclides"));
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Initial atoms:");
            ui.add(TextEdit::singleline(&mut self.atoms_text).desired_width(120.0));
        });
        ui.horizontal(|ui| {
            ui.label("Time:");
            ui.add(TextEdit::singleline(&mut self.time_text).desired_width(100.0));
            ComboBox::from_id_salt("decay_time_unit")
                .selected_text(self.time_unit.symbol())
                .show_ui(ui, |ui| {
                    for unit in TIME_UNITS {
                        ui.selectable_value(&mut self.time_unit, unit, unit.symbol());
                    }
                });
        });
        if ui.button("Run decay").clicked() {
            self.run();
        }
        ui.separator();
        match &self.result {
            None => {
                ui.label("Choose a nuclide and time, then run decay.");
            }
            Some(Err(error)) => {
                ui.colored_label(
                    Color32::from_rgb(220, 80, 80),
                    format!("Decay error: {error}"),
                );
            }
            Some(Ok(result)) => Self::show_result(ui, result),
        }
    }

    fn show_result(ui: &mut Ui, result: &DecayDisplay) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "Time: {} ({:.6e} s)",
                    result.time_label, result.time_seconds
                ))
                .strong(),
            );
            ui.label(format!(
                "| Initial: {} {:.6e} atoms",
                result.nuclide_name, result.initial_atoms
            ));
        });
        if result.warnings.is_empty() {
            ui.small("Warnings: none");
        } else {
            egui::CollapsingHeader::new(format!("Warnings ({})", result.warnings.len()))
                .default_open(false)
                .show(ui, |ui| {
                    for warning in &result.warnings {
                        ui.small(format!("- {warning}"));
                    }
                });
        }
        let mut rows: Vec<(&str, f64, f64)> = result
            .state
            .atoms
            .iter()
            .filter_map(|(&id, &atoms)| {
                let nuclide = result.network.nuclide(id)?;
                let lambda = result.network.decay_constant(id).unwrap_or(0.0);
                Some((nuclide.name.as_str(), atoms, lambda * atoms))
            })
            .collect();
        rows.sort_by(|left, right| right.1.total_cmp(&left.1));
        ScrollArea::vertical()
            .id_salt("decay_results_table")
            .max_height(280.0)
            .show(ui, |ui| {
                egui::Grid::new("decay_results_grid")
                    .num_columns(3)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Nuclide");
                        ui.strong("Atoms");
                        ui.strong("Activity (Bq)");
                        ui.end_row();
                        for (name, atoms, activity) in &rows {
                            ui.monospace(*name);
                            ui.monospace(format!("{atoms:.6e}"));
                            ui.monospace(format!("{activity:.6e}"));
                            ui.end_row();
                        }
                    });
            });
        ui.small(format!(
            "Tracked total: {:.6e} atoms | unmodelled sink: {:.6e} atoms",
            result.state.total_atoms(),
            result.state.sink_atoms()
        ));
        egui::CollapsingHeader::new("Model and assumptions")
            .default_open(false)
            .show(ui, |ui| {
                ui.small(
                    "Bateman matrix exponential via uniformization + scaling/squaring with quad-double arithmetic (minimum rate ratio 1e-48), explicit sink compartment, and post-solve atom-conservation check.",
                );
                ui.small(
                    "Ground-state IAEA nuclides only; branch fractions = source branch_percent / sum(branch_percent) per nuclide; unmodelled branches (SF, cluster, unsupported modes) are reported sinks.",
                );
                ui.small(
                    "Accuracy label: unknown (input model records carry accuracy=unknown; source uncertainties are retained in the packed data).",
                );
            });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::packs::{IAEA_PACK_KEY, embedded_pack, load_embedded_pack};

    #[test]
    fn embedded_iaea_decay_lab_computes_co60_half_life() {
        let descriptor = embedded_pack(IAEA_PACK_KEY).unwrap();
        let pack = load_embedded_pack(descriptor).unwrap();
        let dataset = IaeaGroundStateDataset::from_pack(&pack).unwrap();
        let result = run_decay(&dataset, "Co-60", "1e6", "1925.28", Unit::Day).unwrap();
        let cobalt = sim_core::decay::NuclideId::new(27, 33);
        let remaining = result.state.atoms.get(&cobalt).copied().unwrap_or(0.0);
        assert!((remaining / 1.0e6 - 0.5).abs() < 1.0e-6);
    }
}
