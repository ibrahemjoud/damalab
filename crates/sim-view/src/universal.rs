//! Universal Lab view: per-source catalogs, automatic element-driven species
//! and model assembly, coverage reporting, gas equilibrium runner and tiered
//! molecule pipeline UI.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use egui::{Color32, RichText, ScrollArea, TextEdit, Ui};
use sim_core::gas_equilibrium::GasEquilibriumSolution;
use sim_data::{
    CodCrystalStructureCatalog, DataPack, JplKineticCatalog, ModelBuildOptions, MoleculeAnalysis,
    OrdReactionCatalog, ResolvedReactionNetwork, ThermoCatalog, analyze_molecule,
    build_model_from_catalog, generate_coverage_report, reaction_network_from_pack, solve_gas_pack,
};

use crate::legacy_bench::BenchState;
use crate::vessel::{ChamberSpecies, GasChamberScene, chamber_species_color, draw_gas_chamber};

/// Action returned by the Universal Lab view to the shell.
pub enum UniversalAction {
    /// Load an automatically assembled aqueous model into the Lab Bench.
    LoadAqueous(DataPack),
}

/// State of the Universal Lab view.
#[derive(Debug)]
pub struct UniversalLabState {
    catalogs: Vec<ThermoCatalog>,
    catalog_errors: Vec<String>,
    selected_catalog: usize,
    selected_elements: BTreeSet<String>,
    species_filter: String,
    molecule_input: String,
    molecule_result: Option<MoleculeAnalysis>,
    coverage_summary: Option<String>,
    last_pack: Option<DataPack>,
    build_status: Option<Result<String, String>>,
    network_result: Option<Result<ResolvedReactionNetwork, String>>,
    cod_catalog: Option<CodCrystalStructureCatalog>,
    jpl_catalog: Option<JplKineticCatalog>,
    ord_catalog: Option<OrdReactionCatalog>,
    gas_temperature_text: String,
    gas_pressure_text: String,
    gas_elements_text: String,
    gas_result: Option<Result<String, String>>,
    gas_solution: Option<GasEquilibriumSolution>,
    gas_error: Option<String>,
    embedded_bench: Option<BenchState>,
    auto_model_attempted: bool,
}

impl UniversalLabState {
    /// Load embedded catalogs.
    #[must_use]
    pub fn new() -> Self {
        let mut catalogs = Vec::new();
        let mut errors = Vec::new();
        for descriptor in crate::packs::EMBEDDED_CATALOGS {
            match crate::packs::load_embedded_catalog(descriptor) {
                Ok(catalog) => catalogs.push(catalog),
                Err(error) => errors.push(format!("{}: {error}", descriptor.label)),
            }
        }
        let cod_catalog: Option<CodCrystalStructureCatalog> =
            serde_json::from_str(crate::packs::COD_CATALOG_JSON)
                .map_err(|error| format!("COD catalog: {error}"))
                .ok();
        if let Some(catalog) = &cod_catalog
            && let Err(error) = catalog.validate()
        {
            errors.push(format!("COD catalog: {error}"));
        }
        let jpl_catalog: Option<JplKineticCatalog> =
            serde_json::from_str(crate::packs::JPL_CATALOG_JSON)
                .map_err(|error| format!("JPL catalog: {error}"))
                .ok();
        if let Some(catalog) = &jpl_catalog
            && let Err(error) = catalog.validate()
        {
            errors.push(format!("JPL catalog: {error}"));
        }
        let ord_catalog: Option<OrdReactionCatalog> =
            serde_json::from_str(crate::packs::ORD_CATALOG_JSON)
                .map_err(|error| format!("ORD catalog: {error}"))
                .ok();
        if let Some(catalog) = &ord_catalog
            && let Err(error) = catalog.validate()
        {
            errors.push(format!("ORD catalog: {error}"));
        }
        let mut selected_elements = BTreeSet::new();
        for element in ["H", "O", "Na", "Cl"] {
            selected_elements.insert(element.to_owned());
        }
        Self {
            catalogs,
            catalog_errors: errors,
            selected_catalog: 0,
            selected_elements,
            species_filter: String::new(),
            molecule_input: "CC(=O)O".to_owned(),
            molecule_result: None,
            coverage_summary: None,
            last_pack: None,
            build_status: None,
            network_result: None,
            cod_catalog,
            jpl_catalog,
            ord_catalog,
            gas_temperature_text: "1000".to_owned(),
            gas_pressure_text: "100000".to_owned(),
            gas_elements_text: "C=0.1,H=0.4,O=0.2".to_owned(),
            gas_result: None,
            gas_solution: None,
            gas_error: None,
            embedded_bench: None,
            auto_model_attempted: false,
        }
    }

    /// Build the default automatic aqueous pack used by the Lab Bench at
    /// startup, if the embedded catalogs are available.
    #[must_use]
    pub fn default_auto_pack(&self) -> Option<DataPack> {
        let catalog = self
            .catalogs
            .iter()
            .find(|catalog| catalog.catalog.id.contains("wateq4f"))
            .or_else(|| self.catalogs.first())?;
        let elements: Vec<String> = ["H", "O", "Na", "Cl", "Ag", "N", "Ca", "K", "F", "C", "Fe"]
            .into_iter()
            .filter(|element| catalog.elements.iter().any(|present| present == element))
            .map(str::to_owned)
            .collect();
        build_model_from_catalog(catalog, &elements, &ModelBuildOptions::default())
            .ok()
            .map(|built| built.pack)
    }

    fn build_selected_model(&mut self) {
        let catalog = self.catalogs[self.selected_catalog].clone();
        let selected_vec: Vec<String> = self.selected_elements.iter().cloned().collect();
        let built =
            build_model_from_catalog(&catalog, &selected_vec, &ModelBuildOptions::default());
        match built {
            Ok(built) => {
                let status = format!(
                    "Built {} model: {} species, {} reactions, {} phases, {} gases, {} omitted record(s).{}",
                    built.mode,
                    built.pack.species.len(),
                    built.pack.reactions.len(),
                    built
                        .pack
                        .equilibrium
                        .as_ref()
                        .map_or(0, |eq| eq.phases.len()),
                    built
                        .pack
                        .equilibrium
                        .as_ref()
                        .map_or(0, |eq| eq.gases.len()),
                    built.omitted.len(),
                    if built.omitted.is_empty() {
                        String::new()
                    } else {
                        format!(" Omitted: {}", built.omitted.join("; "))
                    }
                );
                let pack = built.pack;
                self.build_status = Some(Ok(status));
                self.network_result = Some(reaction_network_from_pack(&pack));
                self.last_pack = Some(pack.clone());
                self.gas_result = None;
                self.gas_solution = None;
                self.gas_error = None;
                if pack.equilibrium.is_some() {
                    self.embedded_bench = Some(BenchState::new(Some(Arc::new(pack.clone())), None));
                } else {
                    self.embedded_bench = None;
                }
                if pack.gas_equilibrium.is_some() {
                    self.run_gas(&pack);
                }
            }
            Err(error) => {
                self.build_status = Some(Err(error));
                self.last_pack = None;
                self.network_result = None;
                self.embedded_bench = None;
                self.gas_solution = None;
                self.gas_error = None;
            }
        }
    }

    /// Draw the Universal Lab view.
    pub fn show(&mut self, ui: &mut Ui) -> Option<UniversalAction> {
        let mut action = None;
        ui.heading("Universal Lab");
        ui.add(egui::Label::new(
            RichText::new(
                "Build a chemistry model from validated per-source catalogs instead of hand-curated experiment packs. Choose a source catalog and elements; species, reactions, phases and gases are assembled automatically. Unsupported chemistry is reported explicitly, never invented.",
            )
            .small(),
        ).wrap());
        for error in &self.catalog_errors {
            wrapped_colored(ui, Color32::from_rgb(220, 80, 80), error);
        }
        if self.catalogs.is_empty() {
            ui.label("No embedded thermodynamic catalogs are available.");
            return None;
        }
        if !self.auto_model_attempted {
            self.auto_model_attempted = true;
            self.build_selected_model();
        }
        ui.add_space(6.0);

        // 1. Catalog selection.
        ui.label(RichText::new("1 · Source catalog").strong().size(16.0));
        let catalog = self.catalogs[self.selected_catalog].clone();
        let catalog_labels: Vec<String> = self.catalogs.iter().map(catalog_choice_label).collect();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            egui::ComboBox::from_id_salt("universal_catalog_selector")
                .width(ui.available_width().clamp(240.0, 620.0))
                .selected_text(catalog_choice_label(&catalog))
                .show_ui(ui, |ui| {
                    for (index, label) in catalog_labels.iter().enumerate() {
                        if ui
                            .selectable_value(&mut self.selected_catalog, index, label)
                            .changed()
                        {
                            self.last_pack = None;
                            self.build_status = None;
                            self.network_result = None;
                            self.coverage_summary = None;
                            self.gas_result = None;
                            self.gas_solution = None;
                            self.gas_error = None;
                            self.embedded_bench = None;
                            self.auto_model_attempted = true;
                        }
                    }
                });
            wrapped_small(
                ui,
                &format!(
                    "Licence: {} · source pack: {} · kind: {:?}",
                    catalog.catalog.licence,
                    catalog.catalog.source_pack_id,
                    catalog.catalog.kind
                ),
            );
            wrapped_small(
                ui,
                &format!(
                    "Catalog elements ({}): {}",
                    catalog.elements.len(),
                    catalog.elements.join(", ")
                ),
            );
            if catalog.catalog.kind == sim_data::CatalogKind::OrganicAqueousChnosz {
                wrapped_colored(
                    ui,
                    Color32::from_rgb(220, 150, 40),
                    "CHNOSZ is a lookup/coverage catalog only; it does not define a standalone solvent equilibrium model.",
                );
            }
        });
        ui.add_space(6.0);

        // 2. Element selection.
        ui.label(RichText::new("2 · Elements").strong().size(16.0));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Select all available").clicked() {
                    self.selected_elements = catalog.elements.iter().cloned().collect();
                    self.coverage_summary = None;
                }
                if ui.button("Clear").clicked() {
                    self.selected_elements.clear();
                    self.coverage_summary = None;
                }
                let mut selected_list: Vec<String> = self.selected_elements.iter().cloned().collect();
                selected_list.sort();
                ui.label(format!(
                    "Selected ({}): {}",
                    selected_list.len(),
                    if selected_list.is_empty() {
                        "none".to_owned()
                    } else {
                        selected_list.join(", ")
                    }
                ));
            });
            ScrollArea::vertical()
                .id_salt("universal_elements")
                .max_height(190.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (index, symbol) in sim_data::formula::ELEMENT_SYMBOLS.iter().enumerate() {
                            let atomic = u8::try_from(index + 1).unwrap_or(1);
                            let present = catalog.elements.iter().any(|item| item == symbol);
                            let selected = self.selected_elements.contains(*symbol);
                            let color = if selected {
                                Color32::from_rgb(20, 70, 140)
                            } else if present {
                                Color32::from_rgb(40, 120, 70)
                            } else {
                                Color32::from_gray(130)
                            };
                            let text = RichText::new(format!("{atomic}:{symbol}"))
                                .small()
                                .color(color);
                            if ui.selectable_label(selected, text).clicked() {
                                if selected {
                                    self.selected_elements.remove(*symbol);
                                } else {
                                    self.selected_elements.insert((*symbol).to_owned());
                                }
                                self.coverage_summary = None;
                            }
                        }
                    });
                });
            wrapped_small(
                ui,
                "Blue = selected · green = available in this catalog · grey = no approved data (selecting it returns an explicit unavailable error).",
            );
        });
        ui.add_space(6.0);

        // 3. Automatic species list and model assembly.
        ui.label(RichText::new("3 · Automatic model").strong().size(16.0));
        let selected_vec: Vec<String> = self.selected_elements.iter().cloned().collect();
        let species_list: Vec<&sim_data::CatalogSpecies> = catalog
            .species
            .iter()
            .filter(|species| {
                if catalog.catalog.kind == sim_data::CatalogKind::GasCondensedNasa {
                    species
                        .composition
                        .keys()
                        .all(|element| self.selected_elements.contains(element))
                } else {
                    species.composition.keys().all(|element| {
                        self.selected_elements.contains(element)
                            || matches!(element.as_str(), "H" | "O")
                    })
                }
            })
            .collect();
        let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        for species in &species_list {
            let key = match species.phase {
                sim_data::Phase::Aqueous => "aqueous",
                sim_data::Phase::Gas => "gas",
                sim_data::Phase::Liquid => "liquid",
                sim_data::Phase::Solid => "solid",
            };
            *counts.entry(key).or_insert(0) += 1;
        }
        let gas_pack_for_button = self.last_pack.clone();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            wrapped_small(
                ui,
                &format!(
                    "{} species match this selection ({}).",
                    species_list.len(),
                    if counts.is_empty() {
                        "none".to_owned()
                    } else {
                        counts
                            .iter()
                            .map(|(phase, count)| format!("{phase}: {count}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                ),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.button("Build automatic model").clicked() {
                    self.build_selected_model();
                }
                if ui.button("Coverage report").clicked() {
                    let refs: Vec<&ThermoCatalog> = self.catalogs.iter().collect();
                    let report = generate_coverage_report(&refs, Some(&selected_vec), None);
                    let available = report
                        .elements
                        .iter()
                        .filter(|element| element.status == "available")
                        .count();
                    let selection_status: Vec<String> = selected_vec
                        .iter()
                        .map(|symbol| {
                            let row = report
                                .elements
                                .iter()
                                .find(|row| &row.symbol == symbol);
                            match row {
                                Some(row) => format!("{symbol}: {}", row.status),
                                None => format!("{symbol}: unknown"),
                            }
                        })
                        .collect();
                    self.coverage_summary = Some(format!(
                        "Coverage: {}/118 elements available across {} catalogs · selection species incl. H/O solvent closure: {} · selection status: {}",
                        available,
                        report.catalogs.len(),
                        report.selection_species.unwrap_or(0),
                        selection_status.join(", ")
                    ));
                }
                if let Some(pack) = &self.last_pack
                    && pack.equilibrium.is_some()
                    && ui.button("Load into Bench").clicked()
                {
                    action = Some(UniversalAction::LoadAqueous(pack.clone()));
                }
                if let Some(pack) = &gas_pack_for_button
                    && pack.gas_equilibrium.is_some()
                    && ui.button("Run gas equilibrium").clicked()
                {
                    self.run_gas(pack);
                }
            });
            if let Some(status) = &self.build_status {
                match status {
                    Ok(message) => wrapped_colored(ui, Color32::from_rgb(40, 120, 70), message),
                    Err(error) => wrapped_colored(
                        ui,
                        Color32::from_rgb(220, 80, 80),
                        &format!("Auto model error: {error}"),
                    ),
                }
            }
            if let Some(summary) = &self.coverage_summary {
                wrapped_small(ui, summary);
            }
            if let Some(network) = &self.network_result {
                match network {
                    Ok(resolved) => {
                        let mut phase_counts: BTreeMap<&str, usize> = BTreeMap::new();
                        for species in &resolved.network.species {
                            *phase_counts.entry(species.phase.as_str()).or_insert(0) += 1;
                        }
                        let phase_summary = phase_counts
                            .iter()
                            .map(|(phase, count)| format!("{phase}={count}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        wrapped_colored(
                            ui,
                            Color32::from_rgb(40, 120, 70),
                            &format!(
                                "Reaction network: {} species ({phase_summary}), {} reactions ({} solid/gas dissolution) · stoichiometric matrix {}x{} (species × reactions, products positive) · all reactions conserve elements/components and charge",
                                resolved.network.species.len(),
                                resolved.network.reactions.len(),
                                resolved
                                    .links
                                    .iter()
                                    .filter(|link| !matches!(link.origin, sim_data::ReactionOrigin::DeclaredReaction))
                                    .count(),
                                resolved.network.stoichiometry.dimensions().0,
                                resolved.network.stoichiometry.dimensions().1
                            ),
                        );
                        ScrollArea::vertical()
                            .id_salt("universal_network")
                            .max_height(190.0)
                            .show(ui, |ui| {
                                let non_aqueous: Vec<String> = resolved
                                    .network
                                    .species
                                    .iter()
                                    .filter(|species| species.phase != sim_core::species::SpeciesPhase::Aqueous)
                                    .map(|species| {
                                        format!(
                                            "{} {}{}",
                                            species.id,
                                            species.phase.suffix(),
                                            species
                                                .formula
                                                .as_deref()
                                                .map(|formula| format!(" [{formula}]"))
                                                .unwrap_or_default()
                                        )
                                    })
                                    .collect();
                                if !non_aqueous.is_empty() {
                                    wrapped_small(
                                        ui,
                                        &format!(
                                            "phases/gases in network: {}",
                                            non_aqueous.join(", ")
                                        ),
                                    );
                                }
                                for reaction in &resolved.network.reactions {
                                    let mut lhs = Vec::new();
                                    let mut rhs = Vec::new();
                                    for term in &reaction.terms {
                                        let species = &resolved.network.species[term.species_index];
                                        let coefficient = term.coefficient.abs();
                                        let factor = if (coefficient - 1.0).abs() <= 1.0e-12 {
                                            String::new()
                                        } else {
                                            format!("{coefficient:.4} ")
                                        };
                                        let label = if species.phase
                                            == sim_core::species::SpeciesPhase::Aqueous
                                        {
                                            species.id.clone()
                                        } else {
                                            format!("{}{}", species.id, species.phase.suffix())
                                        };
                                        if term.coefficient < 0.0 {
                                            lhs.push(format!("{factor}{label}"));
                                        } else {
                                            rhs.push(format!("{factor}{label}"));
                                        }
                                    }
                                    let origin = resolved
                                        .links
                                        .iter()
                                        .find(|link| link.reaction == reaction.id)
                                        .map_or("unknown", |link| link.origin.as_str());
                                    wrapped_small(
                                        ui,
                                        &format!(
                                            "{}: {} = {} · conserved · origin {} · reversibility {} · source {} · eq_ref {} · rate_ref {}",
                                            reaction.id,
                                            lhs.join(" + "),
                                            rhs.join(" + "),
                                            origin,
                                            reaction.reversibility,
                                            reaction.provenance_ref.as_deref().unwrap_or("none"),
                                            reaction
                                                .equilibrium_constant_ref
                                                .as_deref()
                                                .unwrap_or("none"),
                                            reaction.rate_law_ref.as_deref().unwrap_or("none")
                                        ),
                                    );
                                }
                                if resolved.redox_couples.is_empty() {
                                    wrapped_small(ui, "redox couples: none declared");
                                } else {
                                    for couple in &resolved.redox_couples {
                                        wrapped_small(
                                            ui,
                                            &format!(
                                                "redox couple {} [{}] · {} · elements [{}] · reactions [{}] · source {}{}",
                                                couple.id,
                                                couple.name,
                                                if couple.enabled {
                                                    "enabled"
                                                } else {
                                                    "disabled"
                                                },
                                                couple.elements.join(", "),
                                                couple.reaction_ids.join(", "),
                                                couple.source,
                                                couple
                                                    .note
                                                    .as_deref()
                                                    .map(|note| format!(" · note: {note}"))
                                                    .unwrap_or_default()
                                            ),
                                        );
                                    }
                                }
                                for warning in &resolved.warnings {
                                    wrapped_small(
                                        ui,
                                        &format!("network note: {warning}"),
                                    );
                                }
                            });
                    }
                    Err(error) => wrapped_colored(
                        ui,
                        Color32::from_rgb(220, 80, 80),
                        &format!("Reaction network unavailable: {error}"),
                    ),
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Filter species list:");
                ui.add(TextEdit::singleline(&mut self.species_filter).desired_width(160.0));
                ui.small(format!("{} listed", species_list.len()));
            });
            let filter = self.species_filter.trim().to_ascii_lowercase();
            ScrollArea::vertical()
                .id_salt("universal_species")
                .max_height(180.0)
                .show(ui, |ui| {
                    for species in species_list.iter().filter(|species| {
                        filter.is_empty()
                            || species.id.to_ascii_lowercase().contains(&filter)
                            || species.name.to_ascii_lowercase().contains(&filter)
                    }) {
                        wrapped_small(
                            ui,
                            &format!(
                                "{} [{}] formula {} charge {} — source {} line {:?} ({})",
                                species.id,
                                match species.phase {
                                    sim_data::Phase::Aqueous => "aq",
                                    sim_data::Phase::Gas => "gas",
                                    sim_data::Phase::Liquid => "liq",
                                    sim_data::Phase::Solid => "solid",
                                },
                                species.formula,
                                species.charge,
                                species.source,
                                species.source_line,
                                species.accuracy.as_str()
                            ),
                        );
                    }
                });
        });
        ui.add_space(6.0);

        // 4. Interactive 2D aqueous model.
        if let Some(pack) = self.last_pack.clone() {
            ui.label(
                RichText::new("4 · Interactive 2D aqueous lab model")
                    .strong()
                    .size(16.0),
            );
            egui::Frame::group(ui.style()).show(ui, |ui| {
                if let Some(bench) = self.embedded_bench.as_mut() {
                    wrapped_small(
                        ui,
                        "Interactive 2D vessel for the automatically assembled aqueous model: choose the vessel, adjust stirring RPM and heater setpoint, dose reagents, add pure solids or gases, then run the equilibrium experiment. Calculated liquid/gas/solid results and schematic effects update together.",
                    );
                    bench.show_embedded(ui);
                } else if pack.gas_equilibrium.is_some() {
                    wrapped_small(
                        ui,
                        "This NASA CEA gas/condensed model uses the interactive 2D chamber in section 5 below.",
                    );
                } else {
                    wrapped_small(
                        ui,
                        "This pack exposes lookup data only; it declares no aqueous equilibrium model for a 2D vessel.",
                    );
                }
            });
            ui.add_space(6.0);
        }

        // 5. NASA CEA gas equilibrium.
        if let Some(pack) = self
            .last_pack
            .clone()
            .filter(|pack| pack.gas_equilibrium.is_some())
        {
            ui.label(
                RichText::new("5 · Interactive 2D gas / condensed equilibrium (NASA CEA)")
                    .strong()
                    .size(16.0),
            );
            let mut run_clicked = false;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("T (K):");
                    ui.add(
                        TextEdit::singleline(&mut self.gas_temperature_text).desired_width(64.0),
                    );
                    let mut temperature_slider = self
                        .gas_temperature_text
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(1000.0)
                        .clamp(200.0, 6000.0);
                    if ui
                        .add(
                            egui::Slider::new(&mut temperature_slider, 200.0..=6000.0)
                                .text("T slider"),
                        )
                        .changed()
                    {
                        self.gas_temperature_text = format!("{temperature_slider:.0}");
                        run_clicked = true;
                    }
                    ui.separator();
                    ui.label("P (Pa):");
                    ui.add(TextEdit::singleline(&mut self.gas_pressure_text).desired_width(84.0));
                    let mut pressure_slider = self
                        .gas_pressure_text
                        .trim()
                        .parse::<f32>()
                        .unwrap_or(100_000.0)
                        .clamp(100.0, 10_000_000.0);
                    if ui
                        .add(
                            egui::Slider::new(&mut pressure_slider, 100.0..=10_000_000.0)
                                .logarithmic(true)
                                .text("P slider"),
                        )
                        .changed()
                    {
                        self.gas_pressure_text = format!("{pressure_slider:.0}");
                        run_clicked = true;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Totals (mol, Element=mol):");
                    ui.add(
                        TextEdit::singleline(&mut self.gas_elements_text).desired_width(180.0),
                    );
                    if ui.button("Run gas equilibrium").clicked() {
                        run_clicked = true;
                    }
                });
                wrapped_small(
                    ui,
                    "Drag up/down inside the 2D chamber to change temperature; sliders recompute the equilibrium live. Particle colours follow computed species amounts.",
                );
                if let Some(result) = &self.gas_result {
                    match result {
                        Ok(message) => wrapped_colored(ui, Color32::from_rgb(40, 120, 70), message),
                        Err(error) => wrapped_colored(ui, Color32::from_rgb(220, 80, 80), error),
                    }
                }
            });
            if run_clicked {
                self.run_gas(&pack);
            }
            if let Some(solution) = self.gas_solution.clone() {
                let mut gas_entries: Vec<&sim_core::gas_equilibrium::GasSpeciesResult> = solution
                    .gas_species
                    .iter()
                    .filter(|species| species.amount_mol > 1.0e-12)
                    .collect();
                gas_entries.sort_by(|left, right| {
                    right
                        .amount_mol
                        .partial_cmp(&left.amount_mol)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let gas_species: Vec<ChamberSpecies> = gas_entries
                    .iter()
                    .enumerate()
                    .map(|(index, species)| ChamberSpecies {
                        label: species.id.clone(),
                        amount_mol: species.amount_mol,
                        color: chamber_species_color(index),
                    })
                    .collect();
                let condensed_phases: Vec<ChamberSpecies> = solution
                    .condensed_phases
                    .iter()
                    .filter(|phase| phase.present && phase.amount_mol > 1.0e-12)
                    .enumerate()
                    .map(|(index, phase)| ChamberSpecies {
                        label: phase.id.clone(),
                        amount_mol: phase.amount_mol,
                        color: chamber_species_color(index + 4),
                    })
                    .collect();
                let total_gas_mol: f64 = solution
                    .gas_species
                    .iter()
                    .map(|species| species.amount_mol)
                    .sum();
                let hover = format!(
                    "Calculated gas equilibrium [{}]: {} gas species, max balance residual {:.2e}, charge balance {:.2e} mol. {}",
                    solution.accuracy.as_str(),
                    solution.gas_species.len(),
                    solution.max_balance_residual,
                    solution.charge_balance_mol,
                    solution.standard_state_note
                );
                let scene = GasChamberScene {
                    temperature_k: solution.temperature_k,
                    pressure_pa: solution.pressure_pa,
                    gas_species,
                    condensed_phases,
                    total_gas_mol,
                    hover_text: Some(hover),
                };
                let response = draw_gas_chamber(ui, &scene);
                if response.dragged() {
                    let drag_y = response.drag_delta().y;
                    if drag_y.abs() > 0.01 {
                        let current = self
                            .gas_temperature_text
                            .trim()
                            .parse::<f64>()
                            .unwrap_or(solution.temperature_k);
                        let new_temperature =
                            (current - f64::from(drag_y) * 12.0).clamp(200.0, 6000.0);
                        self.gas_temperature_text = format!("{new_temperature:.0}");
                        self.run_gas(&pack);
                        ui.ctx().request_repaint();
                    }
                }
                let top_species = gas_entries
                    .iter()
                    .take(6)
                    .map(|species| {
                        format!(
                            "{} {:.4e} mol ({:.3e} Pa)",
                            species.id, species.amount_mol, species.partial_pressure_pa
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" · ");
                wrapped_small(
                    ui,
                    &format!("Gas species (schematic particle colours in order): {top_species}"),
                );
                if !solution.condensed_phases.is_empty() {
                    let condensed_text = solution
                        .condensed_phases
                        .iter()
                        .map(|phase| {
                            format!(
                                "{} {:.4e} mol{}",
                                phase.id,
                                phase.amount_mol,
                                if phase.present { "" } else { " (absent)" }
                            )
                        })
                        .collect::<Vec<_>>()
                        .join(" · ");
                    wrapped_small(ui, &format!("Condensed phases: {condensed_text}"));
                }
                wrapped_small(
                    ui,
                    &format!(
                        "Residuals: max balance {:.2e} · charge balance {:.2e} mol · iterations {} · timing Unknown",
                        solution.max_balance_residual,
                        solution.charge_balance_mol,
                        solution.iterations
                    ),
                );
            }
            ui.add_space(6.0);
        } else if self
            .last_pack
            .as_ref()
            .is_some_and(|pack| pack.gas_equilibrium.is_none())
            && self
                .catalogs
                .get(self.selected_catalog)
                .is_some_and(|catalog| {
                    catalog.catalog.kind == sim_data::CatalogKind::GasCondensedNasa
                })
        {
            wrapped_small(
                ui,
                "Build an automatic NASA CEA model above to run the gas/condensed equilibrium.",
            );
            ui.add_space(6.0);
        }

        // 5. Molecule pipeline.
        ui.label(RichText::new("6 · Molecule pipeline").strong().size(16.0));
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Name / formula / SMILES:");
                ui.add(TextEdit::singleline(&mut self.molecule_input).desired_width(200.0));
                if ui.button("Analyze").clicked() {
                    let refs: Vec<&ThermoCatalog> = self.catalogs.iter().collect();
                    self.molecule_result = Some(analyze_molecule(&refs, &self.molecule_input));
                }
            });
            wrapped_small(ui, "Database → structure estimation (Joback, estimated) → optional native quantum → Unknown.");
            if let Some(result) = &self.molecule_result {
                ui.separator();
                wrapped_small(
                    ui,
                    &format!(
                        "Tier: {:?} · accuracy: {} · formula: {} · charge: {} · database matches: {}",
                        result.tier,
                        result.accuracy.as_str(),
                        result.formula.as_deref().unwrap_or("Unknown"),
                        result
                            .charge
                            .map(|value| value.to_string())
                            .unwrap_or_else(|| "Unknown".to_owned()),
                        result.database_matches.len()
                    ),
                );
                if let Some(estimation) = &result.estimation {
                    let groups = estimation
                        .groups
                        .iter()
                        .map(|group| format!("{}×{}", group.count, group.name))
                        .collect::<Vec<_>>()
                        .join(" + ");
                    wrapped_small(
                        ui,
                        &format!(
                            "Joback: {} · Hf={:?} J/mol · Gf={:?} J/mol · groups: {}",
                            estimation.formula,
                            estimation.formation_enthalpy_j_per_mol,
                            estimation.formation_gibbs_j_per_mol,
                            groups
                        ),
                    );
                    wrapped_small(ui, "Estimated gas/pure-component properties only; aqueous solvation, pKa, redox and kinetics remain Unknown unless separately validated.");
                }
                for item in &result.database_matches {
                    wrapped_small(
                        ui,
                        &format!(
                            "Database: {} / {} ({}) · formula {} · phase {:?} · match {}{}",
                            item.catalog_id,
                            item.species_id,
                            item.name,
                            item.formula,
                            item.phase,
                            item.match_kind,
                            item.standard_gibbs_j_per_mol
                                .map(|value| format!(" · G={value:.1} J/mol"))
                                .unwrap_or_default()
                        ),
                    );
                }
                wrapped_small(
                    ui,
                    &format!(
                        "Quantum: available={} · {} · {}",
                        result.quantum.available,
                        result.quantum.method,
                        result
                            .quantum
                            .unavailable_reason
                            .as_deref()
                            .unwrap_or(&result.quantum.note)
                    ),
                );
                for reason in &result.unknown_reasons {
                    wrapped_small(ui, &format!("Unknown/limit: {reason}"));
                }
            }
        });
        ui.add_space(6.0);

        // 6. Catalog conversion summary.
        ui.collapsing("Catalog conversion & exclusion report", |ui| {
            wrapped_small(
                ui,
                &format!(
                    "Source records inspected: {} · species: {} · reactions: {} · phases: {} · Pitzer parameters: {} · excluded: {}",
                    catalog.conversion_report.source_records,
                    catalog.conversion_report.converted_species,
                    catalog.conversion_report.converted_reactions,
                    catalog.conversion_report.converted_phases,
                    catalog.conversion_report.converted_pitzer_parameters,
                    catalog.conversion_report.excluded_records
                ),
            );
            ScrollArea::vertical()
                .id_salt("universal_exclusions")
                .max_height(220.0)
                .show(ui, |ui| {
                    for exclusion in &catalog.conversion_report.exclusions {
                        wrapped_small(
                            ui,
                            &format!(
                                "line {:?} [{}] {} — {}",
                                exclusion.source_line,
                                exclusion.record_kind,
                                exclusion.record,
                                exclusion.reason
                            ),
                        );
                    }
                });
        });
        // 6. Imported reference datasets (structure, atmospheric kinetics, reactions).
        ui.add_space(6.0);
        ui.label(
            RichText::new("6 · Imported reference datasets")
                .strong()
                .size(16.0),
        );
        egui::Frame::group(ui.style()).show(ui, |ui| {
            if let Some(catalog) = &self.cod_catalog {
                wrapped_small(
                    ui,
                    &format!(
                        "COD crystal structures: {} entries ({}) — structure references only, not thermodynamic properties.",
                        catalog.entries.len(),
                        catalog.licence
                    ),
                );
                for entry in &catalog.entries {
                    wrapped_small(
                        ui,
                        &format!(
                            "COD {} · {} · {} · space group {} · a={} c={} Å",
                            entry.cod_id,
                            entry.chemical_formula_sum.as_deref().unwrap_or("?"),
                            entry.mineral_name.as_deref().unwrap_or("?"),
                            entry.space_group.as_deref().unwrap_or("?"),
                            entry.cell.a.as_ref().map(|value| value.raw.as_str()).unwrap_or("?"),
                            entry.cell.c.as_ref().map(|value| value.raw.as_str()).unwrap_or("?")
                        ),
                    );
                }
                if let Some(Ok(resolved)) = &self.network_result {
                    for species in &resolved.network.species {
                        if species.phase != sim_core::species::SpeciesPhase::Solid {
                            continue;
                        }
                        for entry in catalog.matches_composition(&species.composition) {
                            wrapped_colored(
                                ui,
                                Color32::from_rgb(40, 120, 70),
                                &format!(
                                    "solid phase {} ({}) matched COD {} ({}, {})",
                                    species.id,
                                    species.formula.as_deref().unwrap_or("?"),
                                    entry.cod_id,
                                    entry.mineral_name.as_deref().unwrap_or("?"),
                                    entry.space_group.as_deref().unwrap_or("?")
                                ),
                            );
                        }
                    }
                }
            }
            if let Some(catalog) = &self.jpl_catalog {
                wrapped_small(
                    ui,
                    &format!(
                        "NASA/JPL Evaluation 19 (JPL Publication 19-5): {} Table 1B HOx rows — {} source rate recommendations; reference/evaluation only, not auto-inserted into aqueous kinetics.",
                        catalog.entries.len(),
                        catalog.licence
                    ),
                );
                if let Some(first) = catalog.entries.first() {
                    wrapped_small(
                        ui,
                        &format!(
                            "example: {} · T_exp {:.0}–{:.0} K · k(298) = {} {}",
                            first.reaction,
                            first.temperature_min_k,
                            first.temperature_max_k,
                            first.k_298.raw,
                            catalog.units.rate_constant
                        ),
                    );
                }
                if let Some(note) = &catalog.licence_note {
                    wrapped_small(ui, &format!("licence/notice: {note}"));
                }
            }
            if let Some(catalog) = &self.ord_catalog {
                wrapped_small(
                    ui,
                    &format!(
                        "Open Reaction Database: {} reactions · {} · {} (lookup/reference only; not validated thermodynamic/kinetic solver parameters).",
                        catalog.entries.len(),
                        catalog.name,
                        catalog.licence
                    ),
                );
                wrapped_small(ui, &format!("citation: {}", catalog.citation));
            }
        });
        wrapped_small(
            ui,
            "Offline only · no runtime network access · coverage is finite: approved catalog data plus documented estimation/quantum adapter status only.",
        );
        action
    }

    fn run_gas(&mut self, pack: &DataPack) {
        let temperature = self.gas_temperature_text.trim().parse::<f64>();
        let pressure = self.gas_pressure_text.trim().parse::<f64>();
        let (Ok(temperature), Ok(pressure)) = (temperature, pressure) else {
            self.gas_solution = None;
            self.gas_error = Some("invalid temperature or pressure".to_owned());
            self.gas_result = Some(Err("invalid temperature or pressure".to_owned()));
            return;
        };
        let mut totals: BTreeMap<String, f64> = BTreeMap::new();
        for item in self
            .gas_elements_text
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
        {
            let Some((element, amount)) = item.split_once('=') else {
                self.gas_solution = None;
                self.gas_error = Some(format!("invalid element total `{item}`"));
                self.gas_result = Some(Err(format!("invalid element total `{item}`")));
                return;
            };
            let Some(symbol) = sim_data::normalize_element_symbol(element) else {
                self.gas_solution = None;
                self.gas_error = Some(format!("unknown element `{element}`"));
                self.gas_result = Some(Err(format!("unknown element `{element}`")));
                return;
            };
            let Ok(amount) = amount.trim().parse::<f64>() else {
                self.gas_solution = None;
                self.gas_error = Some(format!("invalid amount `{amount}`"));
                self.gas_result = Some(Err(format!("invalid amount `{amount}`")));
                return;
            };
            *totals.entry(symbol.to_owned()).or_insert(0.0) += amount;
        }
        match solve_gas_pack(pack, temperature, pressure, &totals) {
            Ok(solution) => {
                self.gas_solution = Some(solution.clone());
                self.gas_error = None;
                let mut species: Vec<_> = solution
                    .gas_species
                    .iter()
                    .filter(|species| species.amount_mol > 1.0e-12)
                    .collect();
                species.sort_by(|a, b| {
                    b.amount_mol
                        .partial_cmp(&a.amount_mol)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let top = species
                    .iter()
                    .take(6)
                    .map(|species| {
                        format!(
                            "{}={:.4e} mol ({:.2e} Pa)",
                            species.id, species.amount_mol, species.partial_pressure_pa
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                let condensed = solution
                    .condensed_phases
                    .iter()
                    .filter(|phase| phase.present)
                    .map(|phase| format!("{}={:.4e} mol", phase.id, phase.amount_mol))
                    .collect::<Vec<_>>()
                    .join("; ");
                self.gas_result = Some(Ok(format!(
                    "Gas equilibrium: {} gas species ({}) | condensed: {} | max balance residual {:.2e} | charge balance {:.2e} mol | timing Unknown",
                    solution.gas_species.len(),
                    top,
                    if condensed.is_empty() {
                        "none".to_owned()
                    } else {
                        condensed
                    },
                    solution.max_balance_residual,
                    solution.charge_balance_mol
                )));
            }
            Err(error) => {
                self.gas_solution = None;
                self.gas_error = Some(error.clone());
                self.gas_result = Some(Err(format!("Gas equilibrium failed: {error}")));
            }
        }
    }
}

fn catalog_choice_label(catalog: &ThermoCatalog) -> String {
    format!(
        "{} · {} species · {} phases",
        catalog.catalog.id,
        catalog.species.len(),
        catalog.phases.len()
    )
}

fn wrapped_small(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).small()).wrap());
}

fn wrapped_colored(ui: &mut Ui, color: Color32, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

impl Default for UniversalLabState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn universal_lab_loads_embedded_catalogs_and_builds_default_auto_pack() {
        let state = UniversalLabState::new();
        assert!(
            state.catalog_errors.is_empty(),
            "{:?}",
            state.catalog_errors
        );
        assert_eq!(state.catalogs.len(), 5);
        assert_eq!(state.cod_catalog.as_ref().unwrap().entries.len(), 3);
        assert_eq!(state.jpl_catalog.as_ref().unwrap().entries.len(), 13);
        assert_eq!(state.ord_catalog.as_ref().unwrap().entries.len(), 90);
        let pack = state.default_auto_pack().unwrap();
        assert!(pack.model_selection.is_some());
        assert!(pack.equilibrium.is_some());
        assert!(pack.pack.id.starts_with("damalab-auto-"));
        assert!(pack.species.iter().any(|species| species.id == "Na+"));
        let prepared = sim_data::prepare_equilibrium_pack(&pack).unwrap();
        assert!(prepared.model.species.len() > 10);
    }

    #[test]
    fn universal_lab_auto_builds_and_renders_interactive_2d_aqueous_model() {
        let mut state = UniversalLabState::new();
        assert!(!state.auto_model_attempted);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = state.show(ui);
        });
        output.textures_delta.clear();
        assert!(state.auto_model_attempted);
        assert!(state.last_pack.is_some());
        {
            let bench = state.embedded_bench.as_ref().unwrap();
            let snapshot = bench.snapshot().unwrap();
            assert!(snapshot.solution.residuals.converged);
            assert!(snapshot.ph().is_some());
        }
        assert!(state.build_status.as_ref().unwrap().is_ok());
        let network = state.network_result.as_ref().unwrap().as_ref().unwrap();
        assert!(!network.network.reactions.is_empty());
        assert!(
            network
                .network
                .species
                .iter()
                .any(|species| species.phase == sim_core::species::SpeciesPhase::Solid)
        );
        assert!(
            network
                .network
                .species
                .iter()
                .any(|species| species.phase == sim_core::species::SpeciesPhase::Gas)
        );
        assert!(
            network
                .network
                .conservation_checks()
                .iter()
                .all(|check| check.balanced)
        );
        // The same embedded state can be driven interactively and re-rendered.
        state.embedded_bench.as_mut().unwrap().run_current();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = state.show(ui);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn universal_lab_renders_phase_gas_and_redox_network_diagnostics() {
        let descriptor = crate::packs::embedded_pack(crate::packs::M6_LAB_PACK_KEY).unwrap();
        let pack = crate::packs::load_embedded_pack(descriptor).unwrap();
        let resolved = reaction_network_from_pack(&pack).unwrap();
        assert_eq!(resolved.redox_couples.len(), 4);
        assert!(
            resolved
                .network
                .species
                .iter()
                .filter(|species| species.phase == sim_core::species::SpeciesPhase::Solid)
                .count()
                == 3
        );
        let mut state = UniversalLabState::new();
        state.auto_model_attempted = true;
        state.last_pack = Some(pack);
        state.network_result = Some(Ok(resolved));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = state.show(ui);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn universal_lab_nasa_model_renders_interactive_2d_gas_chamber() {
        let mut state = UniversalLabState::new();
        let nasa_index = state
            .catalogs
            .iter()
            .position(|catalog| catalog.catalog.kind == sim_data::CatalogKind::GasCondensedNasa)
            .unwrap();
        state.selected_catalog = nasa_index;
        state.selected_elements = ["C", "H", "O"].into_iter().map(str::to_owned).collect();
        state.auto_model_attempted = true;
        state.build_selected_model();
        assert!(state.last_pack.as_ref().unwrap().gas_equilibrium.is_some());
        assert!(state.embedded_bench.is_none());
        let solution = state.gas_solution.as_ref().unwrap();
        assert!((solution.temperature_k - 1000.0).abs() < 1.0e-9);
        assert!(solution.max_balance_residual < 1.0e-8);
        assert!(state.gas_error.is_none());

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = state.show(ui);
        });
        output.textures_delta.clear();

        // Changing temperature via the text field and re-running updates the
        // structured solution that drives the 2D chamber.
        state.gas_temperature_text = "1500".to_owned();
        let pack = state.last_pack.clone().unwrap();
        state.run_gas(&pack);
        let hot = state.gas_solution.as_ref().unwrap();
        assert!((hot.temperature_k - 1500.0).abs() < 1.0e-9);
        assert!(hot.max_balance_residual < 1.0e-8);
    }

    #[test]
    fn universal_lab_builds_nasa_gas_model_from_embedded_catalog() {
        let state = UniversalLabState::new();
        let nasa = state
            .catalogs
            .iter()
            .find(|catalog| catalog.catalog.kind == sim_data::CatalogKind::GasCondensedNasa)
            .unwrap();
        let built = build_model_from_catalog(
            nasa,
            &["C".to_owned(), "H".to_owned(), "O".to_owned()],
            &ModelBuildOptions::default(),
        )
        .unwrap();
        assert!(built.pack.gas_equilibrium.is_some());
        assert!(built.pack.model_selection.is_some());
        let mut totals = BTreeMap::new();
        totals.insert("C".to_owned(), 0.1);
        totals.insert("H".to_owned(), 0.4);
        totals.insert("O".to_owned(), 0.2);
        let solution = solve_gas_pack(&built.pack, 1000.0, 100_000.0, &totals).unwrap();
        assert!(solution.max_balance_residual < 1.0e-8);
    }
}
