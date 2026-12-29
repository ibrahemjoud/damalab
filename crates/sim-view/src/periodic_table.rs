//! Periodic table and ground-state isotope viewer backed by the embedded IAEA
//! LiveChart ground_states snapshot.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Color32, RichText, ScrollArea, TextEdit, Ui};
use sim_data::{DataPack, SourceModelRecord, half_life_operator_is_estimated};

/// One ground-state isotope row shown in the isotope list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IsotopeRow {
    /// Nuclide name (`Co-60` style).
    pub name: String,
    /// Half-life display string including source operator/unit when present.
    pub half_life: String,
    /// Decay modes with branching percentages when stated.
    pub decay_modes: String,
    /// Source CSV line number.
    pub source_line: u32,
}

/// One element tile and its ground-state isotope records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementEntry {
    /// Proton number Z.
    pub z: u16,
    /// Element symbol as written in the IAEA snapshot.
    pub symbol: String,
    /// Ground-state nuclide rows for this Z.
    pub isotopes: Vec<IsotopeRow>,
}

/// State for the Periodic table and isotopes view.
#[derive(Debug)]
pub struct PeriodicTableState {
    pack: Option<Arc<DataPack>>,
    load_error: Option<String>,
    elements: BTreeMap<u16, ElementEntry>,
    positions: BTreeMap<(usize, usize), u16>,
    selected_z: Option<u16>,
    isotope_filter: String,
}

impl PeriodicTableState {
    /// Build the viewer from the embedded IAEA ground-state pack.
    #[must_use]
    pub fn new(pack: Option<Arc<DataPack>>, load_error: Option<String>) -> Self {
        let mut state = Self {
            pack,
            load_error,
            elements: BTreeMap::new(),
            positions: BTreeMap::new(),
            selected_z: None,
            isotope_filter: String::new(),
        };
        if let Some(pack) = &state.pack {
            for record in &pack.source_models {
                if let SourceModelRecord::IaeaGroundState {
                    z,
                    mass_number,
                    symbol,
                    half_life_text,
                    half_life_operator,
                    half_life_unit,
                    stable,
                    decay_modes,
                    source_line,
                    ..
                } = record
                {
                    if *z == 0 {
                        continue; // free neutron record, not an element tile
                    }
                    let operator = half_life_operator
                        .as_deref()
                        .map(str::trim)
                        .filter(|op| !op.is_empty());
                    let estimated = operator.is_some_and(half_life_operator_is_estimated);
                    let half_life = match (half_life_text, half_life_unit, *stable) {
                        (Some(text), unit, _) => format!(
                            "{}{} {}{}",
                            operator.map(|op| format!("{op} ")).unwrap_or_default(),
                            text,
                            unit.as_deref().unwrap_or(""),
                            if estimated { " [estimated]" } else { "" }
                        ),
                        (None, _, true) => "STABLE".to_owned(),
                        (None, _, false) => "not stated".to_owned(),
                    };
                    let modes = decay_modes
                        .iter()
                        .map(|mode| match mode.branch_percent {
                            Some(percent) => format!("{} {percent}%", mode.mode),
                            None => mode.mode.clone(),
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let row = IsotopeRow {
                        name: format!("{symbol}-{mass_number}"),
                        half_life: half_life.trim().to_owned(),
                        decay_modes: if modes.is_empty() {
                            "—".to_owned()
                        } else {
                            modes
                        },
                        source_line: *source_line,
                    };
                    let entry = state.elements.entry(*z).or_insert_with(|| ElementEntry {
                        z: *z,
                        symbol: symbol.clone(),
                        isotopes: Vec::new(),
                    });
                    entry.isotopes.push(row);
                }
            }
            for element in state.elements.values_mut() {
                element
                    .isotopes
                    .sort_by(|left, right| left.name.cmp(&right.name));
            }
            for &z in state.elements.keys() {
                if let Some(position) = periodic_position(z) {
                    state.positions.insert(position, z);
                }
            }
            state.selected_z = if state.elements.contains_key(&27) {
                Some(27)
            } else {
                state.elements.keys().next().copied()
            };
        }
        state
    }

    /// Look up an element entry (used by tests).
    #[must_use]
    pub fn element(&self, z: u16) -> Option<&ElementEntry> {
        self.elements.get(&z)
    }

    /// Draw the Periodic table and isotopes view.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.heading("Periodic table and isotopes");
        ui.label("Element symbols and ground-state nuclide records from the embedded IAEA LiveChart ground_states snapshot (2023-10-18). The periodic layout is conventional display geometry; element names are not supplied by this snapshot.");
        if let Some(pack) = &self.pack {
            for source in &pack.sources {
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
        if self.elements.is_empty() {
            ui.label("No IAEA ground-state records are loaded.");
            return;
        }

        ui.separator();
        ScrollArea::horizontal()
            .id_salt("periodic_table_scroll")
            .show(ui, |ui| {
                egui::Grid::new("periodic_table_grid")
                    .spacing([3.0, 3.0])
                    .show(ui, |ui| {
                        for row in 1..=9 {
                            for col in 1..=18 {
                                if let Some(&z) = self.positions.get(&(col, row)) {
                                    let symbol = self
                                        .elements
                                        .get(&z)
                                        .map(|element| element.symbol.as_str())
                                        .unwrap_or("?");
                                    let selected = self.selected_z == Some(z);
                                    let fill = if selected {
                                        Color32::from_rgb(58, 104, 154)
                                    } else {
                                        Color32::from_rgb(38, 44, 54)
                                    };
                                    let button = egui::Button::new(
                                        RichText::new(symbol).strong().size(11.5),
                                    )
                                    .fill(fill)
                                    .min_size(egui::vec2(28.0, 24.0));
                                    if ui.add(button).on_hover_text(format!("Z = {z}")).clicked() {
                                        self.selected_z = Some(z);
                                        self.isotope_filter.clear();
                                    }
                                } else {
                                    ui.add_sized(egui::vec2(28.0, 24.0), egui::Label::new(""));
                                }
                            }
                            ui.end_row();
                        }
                    });
            });

        let Some(z) = self.selected_z else {
            return;
        };
        let Some(element) = self.elements.get(&z) else {
            return;
        };
        ui.separator();
        ui.label(
            RichText::new(format!(
                "Selected: {} (Z = {}) — {} ground-state isotopes",
                element.symbol,
                element.z,
                element.isotopes.len()
            ))
            .strong(),
        );
        ui.horizontal(|ui| {
            ui.label("Filter isotopes:");
            ui.add(
                TextEdit::singleline(&mut self.isotope_filter)
                    .hint_text("e.g. 60, Co")
                    .desired_width(160.0),
            );
        });
        let filter = self.isotope_filter.trim().to_ascii_lowercase();
        let matching: Vec<&IsotopeRow> = element
            .isotopes
            .iter()
            .filter(|row| {
                filter.is_empty()
                    || row.name.to_ascii_lowercase().contains(&filter)
                    || row.decay_modes.to_ascii_lowercase().contains(&filter)
            })
            .collect();
        ui.small(format!(
            "Showing {} of {} ground-state isotope records; base accuracy label unknown (source snapshot states no per-record accuracy), with half-life values carrying LT/AP/GT/GE operators labelled estimated. Ground states only: no isomers or excited levels.",
            matching.len(),
            element.isotopes.len()
        ));
        ScrollArea::vertical()
            .id_salt("isotope_table_scroll")
            .max_height(260.0)
            .show(ui, |ui| {
                egui::Grid::new("isotope_table_grid")
                    .num_columns(4)
                    .striped(true)
                    .show(ui, |ui| {
                        ui.strong("Nuclide");
                        ui.strong("Half-life");
                        ui.strong("Decay modes");
                        ui.strong("Source line");
                        ui.end_row();
                        for row in matching {
                            ui.monospace(&row.name);
                            ui.monospace(&row.half_life);
                            ui.monospace(&row.decay_modes);
                            ui.monospace(format!("{}", row.source_line));
                            ui.end_row();
                        }
                    });
            });
    }
}

/// Conventional periodic-table display position `(column 1..=18, row 1..=9)`.
/// Returns `None` for Z = 0 and Z > 118.
#[must_use]
pub fn periodic_position(z: u16) -> Option<(usize, usize)> {
    let position = match z {
        0 | 119.. => return None,
        1 => (1, 1),
        2 => (18, 1),
        3..=4 => ((z - 2) as usize, 2),
        5..=10 => ((z + 8) as usize, 2),
        11..=12 => ((z - 10) as usize, 3),
        13..=18 => (z as usize, 3),
        19..=20 => ((z - 18) as usize, 4),
        21..=36 => ((z - 18) as usize, 4),
        37..=38 => ((z - 36) as usize, 5),
        39..=54 => ((z - 36) as usize, 5),
        55..=56 => ((z - 54) as usize, 6),
        72..=86 => ((z - 68) as usize, 6),
        87..=88 => ((z - 86) as usize, 7),
        104..=118 => ((z - 100) as usize, 7),
        57..=71 => ((z - 54) as usize, 8),
        89..=103 => ((z - 86) as usize, 9),
    };
    Some(position)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::packs::{IAEA_PACK_KEY, embedded_pack, load_embedded_pack};

    #[test]
    fn periodic_table_uses_iaea_ground_states_and_selects_cobalt() {
        assert_eq!(periodic_position(1), Some((1, 1)));
        assert_eq!(periodic_position(27), Some((9, 4)));
        assert_eq!(periodic_position(118), Some((18, 7)));
        assert_eq!(periodic_position(0), None);
        let descriptor = embedded_pack(IAEA_PACK_KEY).unwrap();
        let pack = load_embedded_pack(descriptor).unwrap();
        let state = PeriodicTableState::new(Some(Arc::new(pack)), None);
        let cobalt = state.element(27).unwrap();
        assert_eq!(cobalt.symbol, "Co");
        assert!(cobalt.isotopes.iter().any(|row| row.name == "Co-60"));
        assert!(state.element(1).unwrap().symbol == "H");
        assert!(state.element(92).is_some());
        let estimated_row = state
            .elements
            .values()
            .flat_map(|element| element.isotopes.iter())
            .find(|row| row.half_life.contains("[estimated]"))
            .unwrap();
        assert!(
            estimated_row.half_life.contains("LT")
                || estimated_row.half_life.contains("AP")
                || estimated_row.half_life.contains("GT")
                || estimated_row.half_life.contains("GE"),
            "{}",
            estimated_row.half_life
        );
    }
}
