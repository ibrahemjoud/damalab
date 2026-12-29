//! Data browser for the embedded generated data packs.

use std::collections::BTreeMap;
use std::sync::Arc;

use egui::{Color32, ComboBox, RichText, ScrollArea, TextEdit, Ui};
use sim_data::{DataPack, Log10KModelRecord};

use crate::packs::{EMBEDDED_PACKS, IAEA_PACK_KEY, kind_label, load_embedded_pack, record_summary};

#[derive(Debug)]
enum Loaded {
    Pack {
        index: usize,
        pack: Arc<DataPack>,
        records: Vec<(String, String, String)>,
        counts: Vec<(String, usize)>,
    },
    Error {
        index: usize,
        message: String,
    },
}

/// State for the Data Browser tab.
#[derive(Debug)]
pub struct DataBrowserState {
    iaea_pack: Option<Arc<DataPack>>,
    selected: usize,
    loaded: Option<Loaded>,
    filter: String,
}

impl DataBrowserState {
    /// Create browser state with the IAEA pack optionally reused.
    #[must_use]
    pub fn new(iaea_pack: Option<Arc<DataPack>>) -> Self {
        let selected = EMBEDDED_PACKS
            .iter()
            .position(|pack| pack.key == IAEA_PACK_KEY)
            .unwrap_or(0);
        Self {
            iaea_pack,
            selected,
            loaded: None,
            filter: String::new(),
        }
    }

    fn load_selected(&mut self) {
        let descriptor = EMBEDDED_PACKS[self.selected];
        if let Some(Loaded::Pack { index, .. } | Loaded::Error { index, .. }) = &self.loaded
            && *index == self.selected
        {
            return;
        }
        let pack = if descriptor.key == IAEA_PACK_KEY {
            self.iaea_pack
                .clone()
                .map(Ok)
                .unwrap_or_else(|| load_embedded_pack(&descriptor).map(Arc::new))
        } else {
            load_embedded_pack(&descriptor).map(Arc::new)
        };
        self.loaded = Some(match pack {
            Ok(pack) => {
                let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
                let mut records = Vec::with_capacity(pack.source_models.len());
                for record in &pack.source_models {
                    let kind = kind_label(record);
                    *counts.entry(kind).or_insert(0) += 1;
                    let (title, detail) = record_summary(record);
                    records.push((kind.to_owned(), title, detail));
                }
                if let Some(equilibrium) = &pack.equilibrium {
                    for species in &pack.species {
                        let kind = "equilibrium_species";
                        *counts.entry(kind).or_insert(0) += 1;
                        records.push((
                            kind.to_owned(),
                            format!("{} ({})", species.id, species.name),
                            format!(
                                "formula {} | charge {} | phase {:?}",
                                species.formula, species.charge, species.phase
                            ),
                        ));
                    }
                    for reaction in &pack.reactions {
                        let kind = "equilibrium_reaction";
                        *counts.entry(kind).or_insert(0) += 1;
                        let side = |terms: &[sim_data::StoichiometricTerm]| {
                            terms
                                .iter()
                                .map(|term| format!("{} {}", term.coefficient, term.species))
                                .collect::<Vec<_>>()
                                .join(" + ")
                        };
                        records.push((
                            kind.to_owned(),
                            reaction.id.clone(),
                            format!("{} -> {}", side(&reaction.lhs), side(&reaction.rhs)),
                        ));
                    }
                    for record in &equilibrium.log_k_models {
                        let kind = "equilibrium_log_k";
                        *counts.entry(kind).or_insert(0) += 1;
                        let model = match &record.model {
                            Log10KModelRecord::Constant { log10_k } => {
                                format!("constant log10K = {log10_k}")
                            }
                            Log10KModelRecord::VanTHoff {
                                log10_k_298,
                                delta_h_j_per_mol,
                            } => format!(
                                "van't Hoff log10K(298.15 K) = {log10_k_298}, delta H = {delta_h_j_per_mol} J/mol"
                            ),
                            Log10KModelRecord::Analytical { coefficients } => format!(
                                "PHREEQC analytical expression coefficients {:?}",
                                coefficients
                            ),
                            Log10KModelRecord::NasaPolynomial { intervals } => format!(
                                "NASA polynomial log10K with {} temperature interval(s)",
                                intervals.len()
                            ),
                        };
                        records.push((
                            kind.to_owned(),
                            record.reaction.clone(),
                            format!(
                                "{model} | source {} line {:?} | accuracy {}",
                                record.source,
                                record.source_line,
                                record.accuracy.as_str()
                            ),
                        ));
                    }
                    for phase in &equilibrium.phases {
                        let kind = "equilibrium_phase";
                        *counts.entry(kind).or_insert(0) += 1;
                        let model = match &phase.model {
                            Log10KModelRecord::Constant { log10_k } => {
                                format!("constant log10K = {log10_k}")
                            }
                            Log10KModelRecord::VanTHoff {
                                log10_k_298,
                                delta_h_j_per_mol,
                            } => format!(
                                "van't Hoff log10K(298.15 K) = {log10_k_298}, delta H = {delta_h_j_per_mol} J/mol"
                            ),
                            Log10KModelRecord::Analytical { coefficients } => format!(
                                "PHREEQC analytical expression coefficients {:?}",
                                coefficients
                            ),
                            Log10KModelRecord::NasaPolynomial { intervals } => format!(
                                "NASA polynomial log10K with {} temperature interval(s)",
                                intervals.len()
                            ),
                        };
                        records.push((
                            kind.to_owned(),
                            format!("{} ({})", phase.id, phase.formula),
                            format!(
                                "solid + lhs = rhs | {model} | source {} line {:?} | accuracy {}",
                                phase.source,
                                phase.source_line,
                                phase.accuracy.as_str()
                            ),
                        ));
                    }
                    for gas in &equilibrium.gases {
                        let kind = "equilibrium_gas";
                        *counts.entry(kind).or_insert(0) += 1;
                        let model = match &gas.model {
                            Log10KModelRecord::Constant { log10_k } => {
                                format!("constant log10K = {log10_k}")
                            }
                            Log10KModelRecord::VanTHoff {
                                log10_k_298,
                                delta_h_j_per_mol,
                            } => format!(
                                "van't Hoff log10K(298.15 K) = {log10_k_298}, delta H = {delta_h_j_per_mol} J/mol"
                            ),
                            Log10KModelRecord::Analytical { coefficients } => format!(
                                "PHREEQC analytical expression coefficients {:?}",
                                coefficients
                            ),
                            Log10KModelRecord::NasaPolynomial { intervals } => format!(
                                "NASA polynomial log10K with {} temperature interval(s)",
                                intervals.len()
                            ),
                        };
                        records.push((
                            kind.to_owned(),
                            format!("{} ({})", gas.id, gas.formula),
                            format!(
                                "gas + lhs = rhs | {model} | source {} line {:?} | accuracy {}",
                                gas.source,
                                gas.source_line,
                                gas.accuracy.as_str()
                            ),
                        ));
                    }
                    if let Some(capacity) = &equilibrium.solvent_heat_capacity {
                        let kind = "equilibrium_heat_capacity";
                        *counts.entry(kind).or_insert(0) += 1;
                        records.push((
                            kind.to_owned(),
                            format!(
                                "solvent heat capacity: {} {}",
                                capacity.value,
                                capacity.unit.symbol()
                            ),
                            format!(
                                "source {} | accuracy {} | note: {}",
                                capacity.source,
                                capacity.accuracy.as_str(),
                                capacity.note.as_deref().unwrap_or("")
                            ),
                        ));
                    }
                    for couple in &equilibrium.redox_couples {
                        let kind = "equilibrium_redox_couple";
                        *counts.entry(kind).or_insert(0) += 1;
                        records.push((
                            kind.to_owned(),
                            format!("{} ({:?})", couple.id, couple.status),
                            format!(
                                "{} | elements {} | reactions {} | source {} | note: {}",
                                couple.name,
                                couple.elements.join(", "),
                                if couple.reaction_ids.is_empty() {
                                    "none".to_owned()
                                } else {
                                    couple.reaction_ids.join(", ")
                                },
                                couple.source,
                                couple.note.as_deref().unwrap_or("")
                            ),
                        ));
                    }
                    records.push((
                        "equilibrium_model".to_owned(),
                        equilibrium.name.clone(),
                        format!(
                            "solvent {} | basis {} | water activity {:?} | standard state: {}",
                            equilibrium.solvent_species,
                            equilibrium.basis_species.join(", "),
                            equilibrium.water_activity_model,
                            equilibrium.standard_state_note
                        ),
                    ));
                    *counts.entry("equilibrium_model").or_insert(0) += 1;
                }
                Loaded::Pack {
                    index: self.selected,
                    pack,
                    records,
                    counts: counts
                        .into_iter()
                        .map(|(kind, count)| (kind.to_owned(), count))
                        .collect(),
                }
            }
            Err(message) => Loaded::Error {
                index: self.selected,
                message,
            },
        });
    }

    /// Draw the Data Browser tab.
    pub fn show(&mut self, ui: &mut Ui) {
        ui.heading("Data Browser");
        ui.label(
            "Embedded validated generated packs (schema v11) from the approved imported datasets.",
        );
        ui.separator();
        let mut selected_label = EMBEDDED_PACKS[self.selected].label;
        ComboBox::from_id_salt("data_browser_pack")
            .selected_text(selected_label)
            .width(420.0)
            .show_ui(ui, |ui| {
                for (index, pack) in EMBEDDED_PACKS.iter().enumerate() {
                    if ui
                        .selectable_value(&mut self.selected, index, pack.label)
                        .changed()
                    {
                        selected_label = pack.label;
                    }
                }
            });
        self.load_selected();

        match &self.loaded {
            None => {
                ui.label("Select a pack.");
            }
            Some(Loaded::Error { message, .. }) => {
                ui.colored_label(
                    Color32::from_rgb(220, 80, 80),
                    format!("Could not load pack: {message}"),
                );
            }
            Some(Loaded::Pack {
                pack,
                records,
                counts,
                ..
            }) => {
                ui.add_space(6.0);
                ui.label(RichText::new(&pack.pack.name).strong());
                ui.small(format!(
                    "pack id: {} | origin: {:?} | schema v{}",
                    pack.pack.id, pack.pack.origin, pack.schema_version
                ));
                if let Some(source) = pack.sources.first() {
                    ui.small(format!(
                        "source: {} | licence: {} | version: {}",
                        source.title, source.licence, source.version
                    ));
                    ui.small(format!("attribution: {}", source.attribution));
                }
                if let Some(transformation) = pack.transformations.first() {
                    ui.small(format!(
                        "conversion: {} -> {} (input SHA-256 {})",
                        transformation.input_file,
                        transformation.method,
                        transformation.input_sha256
                    ));
                }
                ui.horizontal_wrapped(|ui| {
                    for (kind, count) in counts {
                        ui.label(format!("{kind}: {count}"));
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Filter records:");
                    ui.add(
                        TextEdit::singleline(&mut self.filter)
                            .hint_text("nuclide, species, phase, reaction, reference...")
                            .desired_width(320.0),
                    );
                    if ui.button("Clear").clicked() {
                        self.filter.clear();
                    }
                });
                let filter = self.filter.trim().to_ascii_lowercase();
                let matching: Vec<&(String, String, String)> = records
                    .iter()
                    .filter(|(kind, title, detail)| {
                        filter.is_empty()
                            || kind.to_ascii_lowercase().contains(&filter)
                            || title.to_ascii_lowercase().contains(&filter)
                            || detail.to_ascii_lowercase().contains(&filter)
                    })
                    .take(150)
                    .collect();
                let total_matches = records
                    .iter()
                    .filter(|(kind, title, detail)| {
                        filter.is_empty()
                            || kind.to_ascii_lowercase().contains(&filter)
                            || title.to_ascii_lowercase().contains(&filter)
                            || detail.to_ascii_lowercase().contains(&filter)
                    })
                    .count();
                ui.small(format!(
                    "{} records total | showing {} of {total_matches} matching records",
                    records.len(),
                    matching.len()
                ));
                ScrollArea::vertical()
                    .id_salt("data_browser_records")
                    .show(ui, |ui| {
                        for (kind, title, detail) in matching {
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(RichText::new(format!("[{kind}]")).weak());
                                ui.label(RichText::new(title).strong());
                            });
                            ui.small(detail);
                            ui.separator();
                        }
                    });
            }
        }
    }
}
