//! Validation for DamaLab data packs and import records.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::digest::is_sha256_hex;
use crate::formula::{Formula, atomic_number, element_symbol};
use crate::import::{FileRole, IMPORT_RECORD_SCHEMA_VERSION, ImportRecord, Modifications};
use crate::models::{NasaTransportProperty, SourceModelRecord, phreeqc_option_problem};
use crate::schema::{
    AccuracyLabel, ActivityModelRecord, DataPack, ElementRecord, EquilibriumModel,
    EquilibriumValue, KineticRateLawRecord, KineticValue, LEGACY_SUPPORTED_SCHEMA_VERSIONS, Origin,
    PropertyKind, Quantity, REFERENCE_PRESSURE_PA, REFERENCE_TEMPERATURE_K, ReactionRecord,
    RedoxCoupleStatus, SUPPORTED_SCHEMA_VERSION, Source, SpeciesRecord, StoichiometricTerm,
    TemperatureRange, Uncertainty,
};
use crate::units::{Dimension, Unit};

const REFERENCE_TOLERANCE: f64 = 1.0e-9;
const BALANCE_TOLERANCE: f64 = 1.0e-8;

/// A single validation failure with the location in the data pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    /// Dotted path to the offending field or record.
    pub path: String,
    /// Human-readable description of the problem.
    pub message: String,
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.message)
    }
}

/// Result of validating a data pack or import record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationReport {
    issues: Vec<ValidationIssue>,
}

impl ValidationReport {
    /// True when no issues were found.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }

    /// All issues found, in validation order.
    #[must_use]
    pub fn issues(&self) -> &[ValidationIssue] {
        &self.issues
    }

    /// Consume the report and return its issues.
    #[must_use]
    pub fn into_issues(self) -> Vec<ValidationIssue> {
        self.issues
    }

    fn push(&mut self, path: impl Into<String>, message: impl Into<String>) {
        self.issues.push(ValidationIssue {
            path: path.into(),
            message: message.into(),
        });
    }
}

impl fmt::Display for ValidationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.issues.is_empty() {
            return writeln!(f, "valid");
        }
        for (index, issue) in self.issues.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            write!(f, "{issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationReport {}

/// Validate a complete data pack.
#[must_use]
pub fn validate_pack(pack: &DataPack) -> ValidationReport {
    let mut validator = Validator {
        report: ValidationReport::default(),
        pack_origin: pack.pack.origin,
    };
    validator.validate(pack);
    validator.report
}

/// Validate a completed dataset-check/import record.
#[must_use]
pub fn validate_import_record(record: &ImportRecord) -> ValidationReport {
    let mut report = ValidationReport::default();
    if record.schema_version != IMPORT_RECORD_SCHEMA_VERSION {
        report.push(
            "schema_version",
            format!(
                "unsupported import-record schema version {}; expected {}",
                record.schema_version, IMPORT_RECORD_SCHEMA_VERSION
            ),
        );
    }
    require_non_empty(&mut report, "dataset_id", &record.dataset_id);
    if !record.dataset_id.trim().is_empty() && !is_valid_id(&record.dataset_id) {
        report.push(
            "dataset_id",
            "dataset id may contain only ASCII letters, digits, '-', '_', and '.'",
        );
    }
    require_non_empty(&mut report, "maintainer", &record.maintainer);
    require_non_empty(&mut report, "upstream_location", &record.upstream_location);
    require_non_empty(&mut report, "upstream_version", &record.upstream_version);
    require_non_empty(&mut report, "licence", &record.licence);
    require_non_empty(&mut report, "attribution", &record.attribution);
    validate_accessed(&mut report, "accessed", &record.accessed);

    if record.references.is_empty() {
        report.push(
            "references",
            "at least one scientific reference is required",
        );
    }
    for (index, reference) in record.references.iter().enumerate() {
        let path = format!("references[{index}]");
        require_non_empty(&mut report, format!("{path}.citation"), &reference.citation);
        if let Some(doi) = &reference.doi {
            require_non_empty(&mut report, format!("{path}.doi"), doi);
        }
        if let Some(url) = &reference.url {
            require_non_empty(&mut report, format!("{path}.url"), url);
        }
    }

    if record.files.is_empty() {
        report.push("files", "at least one imported file is required");
    }
    let mut seen_paths = BTreeSet::new();
    let mut has_data = false;
    let mut has_licence_or_notice = false;
    for (index, file) in record.files.iter().enumerate() {
        let path = format!("files[{index}]");
        if !is_valid_relative_path(&file.path) {
            report.push(
                format!("{path}.path"),
                "file path must be a non-empty relative forward-slash path without '.', '..', absolute prefixes, or unsafe characters",
            );
        }
        if !seen_paths.insert(file.path.as_str()) {
            report.push(
                format!("{path}.path"),
                format!("duplicate file path `{}`", file.path),
            );
        }
        if !is_sha256_hex(&file.sha256) {
            report.push(
                format!("{path}.sha256"),
                "SHA-256 must be 64 lowercase hexadecimal characters",
            );
        }
        match file.role {
            FileRole::Data => has_data = true,
            FileRole::Licence | FileRole::Notice => has_licence_or_notice = true,
            FileRole::Reference | FileRole::Other => {}
        }
    }
    if !has_data {
        report.push("files", "at least one file with role `data` is required");
    }
    if !has_licence_or_notice {
        report.push(
            "files",
            "at least one file with role `licence` or `notice` is required",
        );
    }

    match &record.modifications {
        Modifications::None => {}
        Modifications::Documented { records } => {
            if records.is_empty() {
                report.push(
                    "modifications.records",
                    "documented modifications require at least one record",
                );
            }
            for (index, modification) in records.iter().enumerate() {
                let path = format!("modifications.records[{index}]");
                require_non_empty(&mut report, format!("{path}.target"), &modification.target);
                require_non_empty(&mut report, format!("{path}.method"), &modification.method);
                require_non_empty(&mut report, format!("{path}.reason"), &modification.reason);
                require_non_empty(
                    &mut report,
                    format!("{path}.original"),
                    &modification.original,
                );
                require_non_empty(
                    &mut report,
                    format!("{path}.derived"),
                    &modification.derived,
                );
                if let Some(tool_version) = &modification.tool_version {
                    require_non_empty(&mut report, format!("{path}.tool_version"), tool_version);
                }
            }
        }
    }

    require_non_empty(
        &mut report,
        "check.completed_by",
        &record.check.completed_by,
    );
    if record.check.completed_date.trim().is_empty() {
        report.push("check.completed_date", "must not be empty");
    } else if !is_iso_date(&record.check.completed_date) {
        report.push(
            "check.completed_date",
            "completed date must be a valid YYYY-MM-DD calendar date",
        );
    }
    if record.check.owner_approved {
        match &record.check.owner_approval_date {
            Some(date) if !date.trim().is_empty() => {
                if !is_iso_date(date) {
                    report.push(
                        "check.owner_approval_date",
                        "owner approval date must be a valid YYYY-MM-DD calendar date",
                    );
                }
            }
            _ => report.push(
                "check.owner_approval_date",
                "owner approval date is required when owner_approved is true",
            ),
        }
        match &record.check.owner_approval_reference {
            Some(reference) if !reference.trim().is_empty() => {}
            _ => report.push(
                "check.owner_approval_reference",
                "owner approval reference is required when owner_approved is true",
            ),
        }
    } else {
        if record.check.owner_approval_date.is_some() {
            report.push(
                "check.owner_approval_date",
                "must be absent when owner_approved is false",
            );
        }
        if record.check.owner_approval_reference.is_some() {
            report.push(
                "check.owner_approval_reference",
                "must be absent when owner_approved is false",
            );
        }
    }
    if let Some(notes) = &record.check.notes {
        require_non_empty(&mut report, "check.notes", notes);
    }
    report
}

struct Validator {
    report: ValidationReport,
    pack_origin: Origin,
}

#[derive(Debug, Clone)]
struct SpeciesInfo {
    formula: Formula,
    charge: i32,
    phase: crate::schema::Phase,
}

impl Validator {
    fn validate(&mut self, pack: &DataPack) {
        if pack.schema_version != SUPPORTED_SCHEMA_VERSION
            && !LEGACY_SUPPORTED_SCHEMA_VERSIONS.contains(&pack.schema_version)
        {
            self.report.push(
                "schema_version",
                format!(
                    "unsupported schema version {}; expected {} (legacy schema v11/v12 is accepted and upgraded in memory); schema v1-v10 packs are not accepted",
                    pack.schema_version, SUPPORTED_SCHEMA_VERSION
                ),
            );
        }
        self.validate_metadata(pack);
        let sources = self.validate_sources(&pack.sources);
        self.validate_pack_origin(pack);
        let mut seen_elements = BTreeSet::new();
        for (index, element) in pack.elements.iter().enumerate() {
            if !seen_elements.insert(element.atomic_number) {
                self.report.push(
                    format!("elements[{index}].atomic_number"),
                    format!(
                        "duplicate element record for atomic number {}",
                        element.atomic_number
                    ),
                );
            }
            self.validate_element(index, element, &sources);
        }
        let species = self.validate_species(&pack.species, &sources);
        self.validate_reactions(&pack.reactions, &sources, &species);
        self.validate_equilibrium(pack, &sources, &species);
        self.validate_kinetics(pack, &sources, &species);
        self.validate_gas_equilibrium(pack, &sources);
        self.validate_model_selection(pack);
        self.validate_source_models(pack, &sources);
    }

    fn validate_gas_equilibrium(&mut self, pack: &DataPack, sources: &BTreeMap<String, Source>) {
        let Some(gas_model) = &pack.gas_equilibrium else {
            return;
        };
        if pack.pack.origin == Origin::Imported {
            self.report.push(
                "gas_equilibrium",
                "imported packs cannot contain a solver-ready gas equilibrium model",
            );
        }
        require_non_empty(&mut self.report, "gas_equilibrium.id", &gas_model.id);
        if !gas_model.id.trim().is_empty() && !is_valid_id(&gas_model.id) {
            self.report.push(
                "gas_equilibrium.id",
                "gas equilibrium id may contain only ASCII letters, digits, '-', '_', and '.'",
            );
        }
        require_non_empty(&mut self.report, "gas_equilibrium.name", &gas_model.name);
        require_non_empty(
            &mut self.report,
            "gas_equilibrium.standard_state_note",
            &gas_model.standard_state_note,
        );
        if gas_model.species.is_empty() {
            self.report.push(
                "gas_equilibrium.species",
                "gas equilibrium model requires at least one species",
            );
        }
        let mut ids = BTreeSet::new();
        for (index, record) in gas_model.species.iter().enumerate() {
            let path = format!("gas_equilibrium.species[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &record.id);
            if !record.id.trim().is_empty() && !ids.insert(record.id.as_str()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate gas model species id `{}`", record.id),
                );
            }
            require_non_empty(&mut self.report, format!("{path}.name"), &record.name);
            require_non_empty(&mut self.report, format!("{path}.formula"), &record.formula);
            if record.phase == crate::schema::Phase::Aqueous {
                self.report.push(
                    format!("{path}.phase"),
                    "gas equilibrium species must have gas, liquid or solid phase",
                );
            }
            let is_electron = record.formula == "e" && record.charge == -1;
            if record.composition.is_empty() && !is_electron {
                self.report.push(
                    format!("{path}.composition"),
                    "species composition must not be empty unless it is the electron",
                );
            }
            for (element, count) in &record.composition {
                if element.trim().is_empty() {
                    self.report.push(
                        format!("{path}.composition"),
                        "element symbol must not be empty",
                    );
                }
                if *count == 0 {
                    self.report.push(
                        format!("{path}.composition.{element}"),
                        "element count must be positive",
                    );
                }
            }
            if !is_electron {
                match Formula::parse(&record.formula) {
                    Ok(formula) => {
                        let mut expected = BTreeMap::new();
                        for (number, count) in formula.iter() {
                            if let Some(symbol) = element_symbol(number) {
                                expected.insert(symbol.to_owned(), count);
                            }
                        }
                        if expected != record.composition {
                            self.report.push(
                                format!("{path}.composition"),
                                "composition does not match formula",
                            );
                        }
                    }
                    Err(error) => self.report.push(
                        format!("{path}.formula"),
                        format!("invalid formula: {error}"),
                    ),
                }
            }
            if record.intervals.is_empty() {
                self.report.push(
                    format!("{path}.intervals"),
                    "NASA gas/condensed species requires thermodynamic intervals",
                );
            }
            let mut previous_high: Option<f64> = None;
            for (interval_index, interval) in record.intervals.iter().enumerate() {
                let interval_path = format!("{path}.intervals[{interval_index}]");
                if !interval.temperature_low_k.is_finite()
                    || !interval.temperature_high_k.is_finite()
                    || interval.temperature_low_k <= 0.0
                    || interval.temperature_high_k < interval.temperature_low_k
                {
                    self.report.push(
                        format!("{interval_path}.temperature_range"),
                        "invalid or reversed temperature interval",
                    );
                }
                if let Some(high) = previous_high
                    && interval.temperature_low_k < high - 1.0e-9
                {
                    self.report.push(
                        format!("{interval_path}.temperature_low_k"),
                        "overlapping temperature intervals",
                    );
                }
                previous_high = Some(interval.temperature_high_k);
                if interval.coefficients.len() != 9
                    || interval.coefficients.iter().any(|value| !value.is_finite())
                {
                    self.report.push(
                        format!("{interval_path}.coefficients"),
                        "NASA interval requires nine finite coefficients",
                    );
                }
            }
            self.check_source(format!("{path}.source"), &record.source, sources);
            if let Some(line) = record.source_line
                && line == 0
            {
                self.report.push(
                    format!("{path}.source_line"),
                    "source_line must be positive",
                );
            }
            if let Some(note) = &record.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
        }
        if let Some(note) = &gas_model.note
            && note.trim().is_empty()
        {
            self.report.push(
                "gas_equilibrium.note",
                "note must not be empty when present",
            );
        }
    }

    fn validate_model_selection(&mut self, pack: &DataPack) {
        let Some(selection) = &pack.model_selection else {
            return;
        };
        if pack.pack.origin == Origin::Imported {
            self.report.push(
                "model_selection",
                "imported packs cannot contain automatic model-selection metadata",
            );
        }
        require_non_empty(
            &mut self.report,
            "model_selection.catalog_id",
            &selection.catalog_id,
        );
        require_non_empty(
            &mut self.report,
            "model_selection.catalog_version",
            &selection.catalog_version,
        );
        if selection.selected_elements.is_empty() {
            self.report.push(
                "model_selection.selected_elements",
                "at least one selected element is required",
            );
        }
        for (index, element) in selection.selected_elements.iter().enumerate() {
            if crate::formula::normalize_element_symbol(element).is_none() {
                self.report.push(
                    format!("model_selection.selected_elements[{index}]"),
                    format!("unknown element symbol `{element}`"),
                );
            }
        }
        if !matches!(selection.mode.as_str(), "aqueous" | "gas_condensed") {
            self.report.push(
                "model_selection.mode",
                "mode must be `aqueous` or `gas_condensed`",
            );
        }
        require_non_empty(
            &mut self.report,
            "model_selection.redox_policy",
            &selection.redox_policy,
        );
        require_non_empty(
            &mut self.report,
            "model_selection.activity_model",
            &selection.activity_model,
        );
        if let Some(note) = &selection.note
            && note.trim().is_empty()
        {
            self.report.push(
                "model_selection.note",
                "note must not be empty when present",
            );
        }
    }

    fn validate_kinetics(
        &mut self,
        pack: &DataPack,
        sources: &BTreeMap<String, Source>,
        species: &BTreeMap<String, SpeciesInfo>,
    ) {
        let Some(kinetics) = &pack.kinetics else {
            return;
        };
        if pack.pack.origin == Origin::Imported {
            self.report.push(
                "kinetics",
                "imported packs cannot contain a curated kinetics model; use a generated or synthetic-fixture pack",
            );
        }
        require_non_empty(&mut self.report, "kinetics.id", &kinetics.id);
        if !kinetics.id.trim().is_empty() && !is_valid_id(&kinetics.id) {
            self.report.push(
                "kinetics.id",
                "kinetics id may contain only ASCII letters, digits, '-', '_', and '.'",
            );
        }
        require_non_empty(&mut self.report, "kinetics.name", &kinetics.name);
        if let Some(note) = &kinetics.note
            && note.trim().is_empty()
        {
            self.report
                .push("kinetics.note", "note must not be empty when present");
        }
        if kinetics.species.is_empty() {
            self.report.push(
                "kinetics.species",
                "kinetics model requires at least one species",
            );
        }
        let mut kinetic_species = BTreeSet::new();
        for (index, id) in kinetics.species.iter().enumerate() {
            let path = format!("kinetics.species[{index}]");
            if id.trim().is_empty() {
                self.report.push(path, "species id must not be empty");
                continue;
            }
            if !kinetic_species.insert(id.as_str()) {
                self.report
                    .push(path, format!("duplicate kinetics species `{id}`"));
                continue;
            }
            match species.get(id) {
                Some(info) if info.phase == crate::schema::Phase::Aqueous => {}
                Some(_) => self.report.push(
                    path,
                    format!("kinetics species `{id}` must have phase aqueous"),
                ),
                None => self
                    .report
                    .push(path, format!("unknown kinetics species `{id}`")),
            }
        }
        let reactions_by_id: BTreeMap<&str, &ReactionRecord> = pack
            .reactions
            .iter()
            .map(|reaction| (reaction.id.as_str(), reaction))
            .collect();
        if kinetics.reactions.is_empty() {
            self.report.push(
                "kinetics.reactions",
                "kinetics model requires at least one kinetic reaction",
            );
        }
        let mut kinetic_reaction_ids = BTreeSet::new();
        let mut referenced_reactions = BTreeSet::new();
        for (index, reaction) in kinetics.reactions.iter().enumerate() {
            let path = format!("kinetics.reactions[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &reaction.id);
            if !reaction.id.trim().is_empty() && !kinetic_reaction_ids.insert(reaction.id.as_str())
            {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate kinetic reaction id `{}`", reaction.id),
                );
            }
            require_non_empty(
                &mut self.report,
                format!("{path}.reaction"),
                &reaction.reaction,
            );
            if !reaction.reaction.trim().is_empty() {
                match reactions_by_id.get(reaction.reaction.as_str()) {
                    Some(record) => {
                        if !referenced_reactions.insert(record.id.as_str()) {
                            self.report.push(
                                format!("{path}.reaction"),
                                format!("duplicate kinetic rate law for reaction `{}`", record.id),
                            );
                        }
                        for term in record.lhs.iter().chain(record.rhs.iter()) {
                            if !kinetic_species.contains(term.species.as_str()) {
                                self.report.push(
                                    format!("{path}.reaction"),
                                    format!(
                                        "kinetics.species must include reaction species `{}`",
                                        term.species
                                    ),
                                );
                            }
                        }
                    }
                    None => self.report.push(
                        format!("{path}.reaction"),
                        format!("unknown reaction `{}`", reaction.reaction),
                    ),
                }
            }
            self.check_source(format!("{path}.source"), &reaction.source, sources);
            if let Some(note) = &reaction.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
            match &reaction.rate_law {
                KineticRateLawRecord::MassAction {
                    orders,
                    pre_exponential,
                    activation_energy,
                } => {
                    if orders.is_empty() {
                        self.report.push(
                            format!("{path}.rate_law.orders"),
                            "mass-action rate law requires at least one order term",
                        );
                    }
                    let mut order_species = BTreeSet::new();
                    let mut total_order = 0.0_f64;
                    for (order_index, term) in orders.iter().enumerate() {
                        let order_path = format!("{path}.rate_law.orders[{order_index}]");
                        require_non_empty(
                            &mut self.report,
                            format!("{order_path}.species"),
                            &term.species,
                        );
                        if !term.species.trim().is_empty() {
                            if !kinetic_species.contains(term.species.as_str()) {
                                self.report.push(
                                    format!("{order_path}.species"),
                                    format!(
                                        "order species `{}` is not in kinetics.species",
                                        term.species
                                    ),
                                );
                            }
                            if !order_species.insert(term.species.as_str()) {
                                self.report.push(
                                    format!("{order_path}.species"),
                                    format!("duplicate order species `{}`", term.species),
                                );
                            }
                        }
                        if !term.order.is_finite()
                            || !((term.order - 1.0).abs() <= 1.0e-9
                                || (term.order - 2.0).abs() <= 1.0e-9)
                        {
                            self.report.push(
                                format!("{order_path}.order"),
                                "M5 mass-action orders must be integer 1 or 2",
                            );
                        } else {
                            total_order += term.order;
                        }
                    }
                    let expected_unit = if (total_order - 1.0).abs() <= 1.0e-9 {
                        Some(Unit::PerSecond)
                    } else if (total_order - 2.0).abs() <= 1.0e-9 {
                        Some(Unit::CubicMetrePerMoleSecond)
                    } else {
                        None
                    };
                    if orders.iter().all(|term| term.order.is_finite()) && expected_unit.is_none() {
                        self.report.push(
                            format!("{path}.rate_law.orders"),
                            "M5 mass-action total order must be 1 or 2",
                        );
                    }
                    let pre_path = format!("{path}.rate_law.pre_exponential");
                    if let Some(expected) = expected_unit
                        && pre_exponential.unit != expected
                    {
                        self.report.push(
                            format!("{pre_path}.unit"),
                            format!(
                                "total order {total_order} requires pre-exponential unit `{}`, got `{}`",
                                expected.symbol(),
                                pre_exponential.unit.symbol()
                            ),
                        );
                    }
                    let pre_si = self.validate_kinetic_value(&pre_path, pre_exponential, sources);
                    if let Some(value) = pre_si
                        && value <= 0.0
                    {
                        self.report.push(
                            format!("{pre_path}.value"),
                            "pre-exponential factor must be positive",
                        );
                    }
                    self.require_reference_temperature(
                        &format!("{pre_path}.temperature_range"),
                        &pre_exponential.temperature_range,
                    );
                    let activation_path = format!("{path}.rate_law.activation_energy");
                    if activation_energy.unit.dimension() != Dimension::EnergyPerAmount {
                        self.report.push(
                            format!("{activation_path}.unit"),
                            format!(
                                "activation energy must have energy-per-amount dimension, got `{}`",
                                activation_energy.unit.symbol()
                            ),
                        );
                    }
                    let activation_si =
                        self.validate_kinetic_value(&activation_path, activation_energy, sources);
                    if let Some(value) = activation_si
                        && value < 0.0
                    {
                        self.report.push(
                            format!("{activation_path}.value"),
                            "activation energy must be non-negative",
                        );
                    }
                    self.require_reference_temperature(
                        &format!("{activation_path}.temperature_range"),
                        &activation_energy.temperature_range,
                    );
                }
                KineticRateLawRecord::GeneralMassAction {
                    orders,
                    pre_exponential,
                    activation_energy,
                    temperature_exponent,
                } => {
                    if orders.is_empty() {
                        self.report.push(
                            format!("{path}.rate_law.orders"),
                            "general mass-action rate law requires at least one order term",
                        );
                    }
                    let mut order_species = BTreeSet::new();
                    let mut total_order = 0.0_f64;
                    let mut all_orders_valid = true;
                    for (order_index, term) in orders.iter().enumerate() {
                        let order_path = format!("{path}.rate_law.orders[{order_index}]");
                        require_non_empty(
                            &mut self.report,
                            format!("{order_path}.species"),
                            &term.species,
                        );
                        if !term.species.trim().is_empty() {
                            if !kinetic_species.contains(term.species.as_str()) {
                                self.report.push(
                                    format!("{order_path}.species"),
                                    format!(
                                        "order species `{}` is not in kinetics.species",
                                        term.species
                                    ),
                                );
                            }
                            if !order_species.insert(term.species.as_str()) {
                                self.report.push(
                                    format!("{order_path}.species"),
                                    format!("duplicate order species `{}`", term.species),
                                );
                            }
                        }
                        if !term.order.is_finite() || term.order <= 0.0 {
                            self.report.push(
                                format!("{order_path}.order"),
                                "general mass-action orders must be finite and positive",
                            );
                            all_orders_valid = false;
                        } else {
                            total_order += term.order;
                        }
                    }
                    let expected_unit = if (total_order - 1.0).abs() <= 1.0e-9 {
                        Some(Unit::PerSecond)
                    } else if (total_order - 2.0).abs() <= 1.0e-9 {
                        Some(Unit::CubicMetrePerMoleSecond)
                    } else {
                        None
                    };
                    if all_orders_valid && expected_unit.is_none() {
                        self.report.push(
                            format!("{path}.rate_law.orders"),
                            format!(
                                "schema v13 GeneralMassAction requires total order 1 or 2 consistent with available rate-constant units, got {total_order}"
                            ),
                        );
                    }
                    let pre_path = format!("{path}.rate_law.pre_exponential");
                    if let Some(expected) = expected_unit
                        && pre_exponential.unit != expected
                    {
                        self.report.push(
                            format!("{pre_path}.unit"),
                            format!(
                                "total order {total_order} requires pre-exponential unit `{}`, got `{}`",
                                expected.symbol(),
                                pre_exponential.unit.symbol()
                            ),
                        );
                    }
                    let pre_si = self.validate_kinetic_value(&pre_path, pre_exponential, sources);
                    if let Some(value) = pre_si
                        && value <= 0.0
                    {
                        self.report.push(
                            format!("{pre_path}.value"),
                            "pre-exponential factor must be positive",
                        );
                    }
                    self.require_reference_temperature(
                        &format!("{pre_path}.temperature_range"),
                        &pre_exponential.temperature_range,
                    );
                    let activation_path = format!("{path}.rate_law.activation_energy");
                    if activation_energy.unit.dimension() != Dimension::EnergyPerAmount {
                        self.report.push(
                            format!("{activation_path}.unit"),
                            format!(
                                "activation energy must have energy-per-amount dimension, got `{}`",
                                activation_energy.unit.symbol()
                            ),
                        );
                    }
                    let activation_si =
                        self.validate_kinetic_value(&activation_path, activation_energy, sources);
                    if let Some(value) = activation_si
                        && value < 0.0
                    {
                        self.report.push(
                            format!("{activation_path}.value"),
                            "activation energy must be non-negative",
                        );
                    }
                    self.require_reference_temperature(
                        &format!("{activation_path}.temperature_range"),
                        &activation_energy.temperature_range,
                    );
                    let exponent_path = format!("{path}.rate_law.temperature_exponent");
                    if temperature_exponent.unit != Unit::Dimensionless {
                        self.report.push(
                            format!("{exponent_path}.unit"),
                            format!(
                                "temperature exponent must use dimensionless unit `1`, got `{}`",
                                temperature_exponent.unit.symbol()
                            ),
                        );
                    }
                    let _ =
                        self.validate_kinetic_value(&exponent_path, temperature_exponent, sources);
                    self.require_reference_temperature(
                        &format!("{exponent_path}.temperature_range"),
                        &temperature_exponent.temperature_range,
                    );
                }
            }
        }
    }

    fn validate_kinetic_value(
        &mut self,
        path: &str,
        value: &KineticValue,
        sources: &BTreeMap<String, Source>,
    ) -> Option<f64> {
        if !value.value.is_finite() {
            self.report.push(
                format!("{path}.value"),
                format!("value must be finite, got {}", value.value),
            );
        }
        let si_value = if value.value.is_finite() {
            let converted = value.unit.to_si(value.value);
            if converted.is_finite() {
                Some(converted)
            } else {
                self.report.push(
                    format!("{path}.value"),
                    "value overflows after conversion to SI",
                );
                None
            }
        } else {
            None
        };
        self.validate_uncertainty(
            format!("{path}.uncertainty"),
            &value.uncertainty,
            value.value,
        );
        self.validate_temperature_range(
            format!("{path}.temperature_range"),
            &value.temperature_range,
        );
        self.check_source(format!("{path}.source"), &value.source, sources);
        if let Some(note) = &value.note
            && note.trim().is_empty()
        {
            self.report.push(
                format!("{path}.note"),
                "note must not be empty when present",
            );
        }
        si_value
    }

    fn validate_equilibrium(
        &mut self,
        pack: &DataPack,
        sources: &BTreeMap<String, Source>,
        species: &BTreeMap<String, SpeciesInfo>,
    ) {
        let Some(equilibrium) = &pack.equilibrium else {
            return;
        };
        if pack.pack.origin == Origin::Imported {
            self.report.push(
                "equilibrium",
                "imported packs cannot contain a curated equilibrium model; use a generated pack",
            );
        }
        if pack.reactions.is_empty() {
            self.report.push(
                "equilibrium",
                "equilibrium models require at least one reaction record",
            );
        }
        self.validate_equilibrium_model(equilibrium, pack, sources, species);
    }

    fn validate_equilibrium_model(
        &mut self,
        equilibrium: &EquilibriumModel,
        pack: &DataPack,
        sources: &BTreeMap<String, Source>,
        species: &BTreeMap<String, SpeciesInfo>,
    ) {
        require_non_empty(&mut self.report, "equilibrium.id", &equilibrium.id);
        if !equilibrium.id.trim().is_empty() && !is_valid_id(&equilibrium.id) {
            self.report.push(
                "equilibrium.id",
                "equilibrium id may contain only ASCII letters, digits, '-', '_', and '.'",
            );
        }
        require_non_empty(&mut self.report, "equilibrium.name", &equilibrium.name);
        require_non_empty(
            &mut self.report,
            "equilibrium.standard_state_note",
            &equilibrium.standard_state_note,
        );
        if let Some(note) = &equilibrium.note
            && note.trim().is_empty()
        {
            self.report
                .push("equilibrium.note", "note must not be empty when present");
        }

        let species_records: BTreeMap<&str, &SpeciesRecord> = pack
            .species
            .iter()
            .map(|record| (record.id.as_str(), record))
            .collect();
        let Some(solvent) = species_records.get(equilibrium.solvent_species.as_str()) else {
            self.report.push(
                "equilibrium.solvent_species",
                format!("unknown solvent species `{}`", equilibrium.solvent_species),
            );
            return;
        };
        if solvent.phase != crate::schema::Phase::Aqueous {
            self.report.push(
                "equilibrium.solvent_species",
                "solvent species must have phase aqueous",
            );
        }
        if solvent.charge != 0 {
            self.report.push(
                "equilibrium.solvent_species",
                "solvent species must be electrically neutral",
            );
        }

        if let Some(si) = self.validate_equilibrium_value(
            "equilibrium.solvent_molar_mass",
            &equilibrium.solvent_molar_mass,
            Dimension::MassPerAmount,
            sources,
        ) && si <= 0.0
        {
            self.report.push(
                "equilibrium.solvent_molar_mass.value",
                "solvent molar mass must be positive",
            );
        }

        if equilibrium.basis_species.is_empty() {
            self.report.push(
                "equilibrium.basis_species",
                "at least one basis species is required",
            );
        }
        let mut basis_seen = BTreeSet::new();
        let mut has_solvent_basis = false;
        for (index, id) in equilibrium.basis_species.iter().enumerate() {
            let path = format!("equilibrium.basis_species[{index}]");
            if id.trim().is_empty() {
                self.report.push(path, "basis species id must not be empty");
                continue;
            }
            if !basis_seen.insert(id.as_str()) {
                self.report
                    .push(path, format!("duplicate basis species `{id}`"));
                continue;
            }
            if id == &equilibrium.solvent_species {
                has_solvent_basis = true;
            }
            match species.get(id) {
                Some(info) if info.phase == crate::schema::Phase::Aqueous => {}
                Some(_) => self.report.push(
                    path,
                    format!("basis species `{id}` must have phase aqueous"),
                ),
                None => self
                    .report
                    .push(path, format!("unknown basis species `{id}`")),
            }
        }
        if !has_solvent_basis && !equilibrium.solvent_species.trim().is_empty() {
            self.report.push(
                "equilibrium.basis_species",
                "basis species must include the solvent species",
            );
        }

        for (index, record) in pack.species.iter().enumerate() {
            if record.phase != crate::schema::Phase::Aqueous {
                self.report.push(
                    format!("species[{index}].phase"),
                    "equilibrium aqueous species records must have phase aqueous; declare solids in equilibrium.phases",
                );
            }
        }
        if equilibrium.basis_species.len() + pack.reactions.len() != pack.species.len() {
            self.report.push(
                "equilibrium.basis_species",
                format!(
                    "basis species ({}) + reactions ({}) must equal species ({})",
                    equilibrium.basis_species.len(),
                    pack.reactions.len(),
                    pack.species.len()
                ),
            );
        }

        let reaction_ids: BTreeSet<&str> = pack
            .reactions
            .iter()
            .map(|reaction| reaction.id.as_str())
            .collect();
        for (index, reaction) in pack.reactions.iter().enumerate() {
            for term in reaction.lhs.iter().chain(reaction.rhs.iter()) {
                if let Some(info) = species.get(&term.species)
                    && info.phase != crate::schema::Phase::Aqueous
                {
                    self.report.push(
                        format!("reactions[{index}]"),
                        format!(
                            "equilibrium reactions must involve aqueous species only; `{}` is not aqueous",
                            term.species
                        ),
                    );
                }
            }
        }

        let mut seen_log_k = BTreeSet::new();
        for (index, record) in equilibrium.log_k_models.iter().enumerate() {
            let path = format!("equilibrium.log_k_models[{index}]");
            require_non_empty(
                &mut self.report,
                format!("{path}.reaction"),
                &record.reaction,
            );
            if !record.reaction.trim().is_empty() {
                if !reaction_ids.contains(record.reaction.as_str()) {
                    self.report.push(
                        format!("{path}.reaction"),
                        format!("unknown reaction `{}`", record.reaction),
                    );
                }
                if !seen_log_k.insert(record.reaction.as_str()) {
                    self.report.push(
                        format!("{path}.reaction"),
                        format!("duplicate logK model for reaction `{}`", record.reaction),
                    );
                }
            }
            if let Err(message) = record.model.validate() {
                self.report.push(format!("{path}.model"), message);
            }
            let reference_value = record.model.log10_k(REFERENCE_TEMPERATURE_K).unwrap_or(0.0);
            self.validate_uncertainty(
                format!("{path}.uncertainty"),
                &record.uncertainty,
                reference_value,
            );
            self.validate_temperature_range(
                format!("{path}.temperature_range"),
                &record.temperature_range,
            );
            self.require_reference_temperature(
                &format!("{path}.temperature_range"),
                &record.temperature_range,
            );
            self.check_source(format!("{path}.source"), &record.source, sources);
            if let Some(line) = record.source_line
                && line == 0
            {
                self.report.push(
                    format!("{path}.source_line"),
                    "source_line must be positive",
                );
            }
            if let Some(note) = &record.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
            self.validate_reaction_enthalpy(
                &format!("{path}.reaction_enthalpy"),
                record.reaction_enthalpy.as_ref(),
                sources,
            );
        }
        for reaction in &pack.reactions {
            if !seen_log_k.contains(reaction.id.as_str()) || equilibrium.log_k_models.is_empty() {
                self.report.push(
                    "equilibrium.log_k_models",
                    format!("missing logK model for reaction `{}`", reaction.id),
                );
            }
        }

        match &equilibrium.activity_model {
            ActivityModelRecord::Davies {
                temperature_range,
                accuracy: _,
                ionic_strength_warning_threshold,
                note,
                ..
            } => {
                let range_path = "equilibrium.activity_model.temperature_range";
                match temperature_range {
                    TemperatureRange::Valid { min_k, max_k } => {
                        if !min_k.is_finite()
                            || !max_k.is_finite()
                            || *min_k <= 0.0
                            || *max_k < *min_k
                        {
                            self.report
                                .push(range_path, "activity model temperature range is invalid");
                        } else if *min_k < sim_core::water::IAPWS_LIQUID_T_MIN_K - 1.0e-9
                            || *max_k > sim_core::water::IAPWS_LIQUID_T_MAX_K + 1.0e-9
                        {
                            self.report.push(
                                range_path,
                                "Davies activity temperature range must lie within the IAPWS liquid-water range 253.15-383.15 K",
                            );
                        } else if *min_k > REFERENCE_TEMPERATURE_K + 1.0e-9
                            || *max_k < REFERENCE_TEMPERATURE_K - 1.0e-9
                        {
                            self.report.push(
                                range_path,
                                "Davies activity temperature range must contain the 298.15 K reference",
                            );
                        }
                    }
                    TemperatureRange::NotApplicable { .. } => self.report.push(
                        range_path,
                        "Davies activity model requires an explicit valid temperature range",
                    ),
                }
                let threshold_path = "equilibrium.activity_model.ionic_strength_warning_threshold";
                if let Some(value) = self.validate_equilibrium_value(
                    threshold_path,
                    ionic_strength_warning_threshold,
                    Dimension::AmountPerMass,
                    sources,
                ) && value <= 0.0
                {
                    self.report.push(
                        format!("{threshold_path}.value"),
                        "warning threshold must be positive",
                    );
                }
                if ionic_strength_warning_threshold.unit != Unit::MolPerKilogram {
                    self.report.push(
                        format!("{threshold_path}.unit"),
                        "warning threshold must use unit `mol/kg`",
                    );
                }
                if let Some(note) = note
                    && note.trim().is_empty()
                {
                    self.report.push(
                        "equilibrium.activity_model.note",
                        "note must not be empty when present",
                    );
                }
            }
            ActivityModelRecord::Pitzer { model } => {
                let base = "equilibrium.activity_model.model";
                let range_path = format!("{base}.temperature_range");
                match model.temperature_range {
                    TemperatureRange::Valid { min_k, max_k } => {
                        if !min_k.is_finite() || !max_k.is_finite() || min_k <= 0.0 || max_k < min_k
                        {
                            self.report
                                .push(&range_path, "activity model temperature range is invalid");
                        } else if min_k < sim_core::water::IAPWS_LIQUID_T_MIN_K - 1.0e-9
                            || max_k > sim_core::water::IAPWS_LIQUID_T_MAX_K + 1.0e-9
                        {
                            self.report.push(
                                &range_path,
                                "Pitzer activity temperature range must lie within the IAPWS liquid-water range 253.15-383.15 K",
                            );
                        } else if min_k > REFERENCE_TEMPERATURE_K + 1.0e-9
                            || max_k < REFERENCE_TEMPERATURE_K - 1.0e-9
                        {
                            self.report.push(
                                &range_path,
                                "Pitzer activity temperature range must contain the 298.15 K reference",
                            );
                        }
                    }
                    TemperatureRange::NotApplicable { .. } => self.report.push(
                        &range_path,
                        "Pitzer activity model requires an explicit valid temperature range",
                    ),
                }
                let b_path = format!("{base}.b");
                if let Some(value) = self.validate_equilibrium_value(
                    &b_path,
                    &model.b,
                    Dimension::Dimensionless,
                    sources,
                ) && value <= 0.0
                {
                    self.report
                        .push(format!("{b_path}.value"), "Pitzer b must be positive");
                }
                if model.b.unit != Unit::Dimensionless {
                    self.report
                        .push(format!("{b_path}.unit"), "Pitzer b must use unit `1`");
                }
                self.require_reference_temperature(
                    &format!("{b_path}.temperature_range"),
                    &model.b.temperature_range,
                );
                if let Some(threshold) = &model.ionic_strength_warning_threshold {
                    let path = format!("{base}.ionic_strength_warning_threshold");
                    if let Some(value) = self.validate_equilibrium_value(
                        &path,
                        threshold,
                        Dimension::AmountPerMass,
                        sources,
                    ) && value <= 0.0
                    {
                        self.report.push(
                            format!("{path}.value"),
                            "warning threshold must be positive",
                        );
                    }
                    if threshold.unit != Unit::MolPerKilogram {
                        self.report.push(
                            format!("{path}.unit"),
                            "warning threshold must use unit `mol/kg`",
                        );
                    }
                    self.require_reference_temperature(
                        &format!("{path}.temperature_range"),
                        &threshold.temperature_range,
                    );
                }
                let known_kinds = ["b0", "b1", "b2", "c0", "theta", "lambda", "psi", "zeta"];
                let mut has_single_value_parameter = false;
                for (index, parameter) in model.parameters.iter().enumerate() {
                    let path = format!("{base}.parameters[{index}]");
                    if !known_kinds.contains(&parameter.kind.as_str()) {
                        self.report.push(
                            format!("{path}.kind"),
                            format!("unsupported Pitzer parameter kind `{}`", parameter.kind),
                        );
                    }
                    let expected_components = if matches!(parameter.kind.as_str(), "psi" | "zeta") {
                        3
                    } else {
                        2
                    };
                    if parameter.components.len() != expected_components {
                        self.report.push(
                            format!("{path}.components"),
                            format!(
                                "Pitzer {} requires {expected_components} components",
                                parameter.kind
                            ),
                        );
                    }
                    for component in &parameter.components {
                        if !species.contains_key(component.as_str()) {
                            self.report.push(
                                format!("{path}.components"),
                                format!("unknown species `{component}` in Pitzer parameter"),
                            );
                        }
                    }
                    if parameter.values.is_empty() || parameter.values.len() > 6 {
                        self.report.push(
                            format!("{path}.values"),
                            "Pitzer parameter requires one to six coefficient values",
                        );
                    }
                    if parameter.values.len() == 1 {
                        has_single_value_parameter = true;
                    }
                    if parameter.values.iter().any(|value| !value.is_finite()) {
                        self.report.push(
                            format!("{path}.values"),
                            "Pitzer coefficients must be finite",
                        );
                    }
                    self.check_source(format!("{path}.source"), &parameter.source, sources);
                    if parameter.accuracy != AccuracyLabel::Unknown
                        && !sources.contains_key(&parameter.source)
                    {
                        self.report.push(
                            format!("{path}.source"),
                            "Pitzer parameter source is missing",
                        );
                    }
                }
                if has_single_value_parameter
                    && let TemperatureRange::Valid { min_k, max_k } = model.temperature_range
                    && ((min_k - REFERENCE_TEMPERATURE_K).abs() > 1.0e-9
                        || (max_k - REFERENCE_TEMPERATURE_K).abs() > 1.0e-9)
                {
                    self.report.push(
                        range_path,
                        "single-value Pitzer parameter records are valid at 298.15 K only; temperature_range must be [298.15, 298.15] K",
                    );
                }
                if let Some(note) = &model.note
                    && note.trim().is_empty()
                {
                    self.report.push(
                        format!("{base}.note"),
                        "note must not be empty when present",
                    );
                }
            }
        }

        let mut phase_ids = BTreeSet::new();
        for (index, phase) in equilibrium.phases.iter().enumerate() {
            let path = format!("equilibrium.phases[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &phase.id);
            if !phase.id.trim().is_empty() && !phase_ids.insert(phase.id.as_str()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate phase id `{}`", phase.id),
                );
            }
            require_non_empty(&mut self.report, format!("{path}.name"), &phase.name);
            require_non_empty(&mut self.report, format!("{path}.formula"), &phase.formula);
            if phase.rhs.is_empty() {
                self.report.push(
                    format!("{path}.rhs"),
                    "phase reaction requires at least one aqueous product term",
                );
            }
            for term in phase.lhs.iter().chain(phase.rhs.iter()) {
                if let Some(info) = species.get(&term.species)
                    && info.phase != crate::schema::Phase::Aqueous
                {
                    self.report.push(
                        format!("{path}.reaction"),
                        format!(
                            "phase reactions must involve aqueous species only; `{}` is not aqueous",
                            term.species
                        ),
                    );
                }
            }
            let mut left_atoms = BTreeMap::new();
            let mut right_atoms = BTreeMap::new();
            let mut left_charge = 0.0;
            let mut right_charge = 0.0;
            let formula = Formula::parse(&phase.formula);
            let formula_ok = match &formula {
                Ok(parsed) => {
                    for (number, count) in parsed.iter() {
                        let entry = left_atoms.entry(number).or_insert(0.0);
                        *entry += f64::from(count);
                    }
                    true
                }
                Err(error) => {
                    self.report.push(
                        format!("{path}.formula"),
                        format!("invalid solid formula `{}`: {error}", phase.formula),
                    );
                    false
                }
            };
            let lhs_ok = self.collect_side(
                &format!("{path}.lhs"),
                &phase.lhs,
                species,
                &mut left_atoms,
                &mut left_charge,
            );
            let rhs_ok = self.collect_side(
                &format!("{path}.rhs"),
                &phase.rhs,
                species,
                &mut right_atoms,
                &mut right_charge,
            );
            if formula_ok && lhs_ok && rhs_ok {
                let elements: BTreeSet<u8> = left_atoms
                    .keys()
                    .chain(right_atoms.keys())
                    .copied()
                    .collect();
                for number in elements {
                    let left = left_atoms.get(&number).copied().unwrap_or(0.0);
                    let right = right_atoms.get(&number).copied().unwrap_or(0.0);
                    if (left - right).abs() > BALANCE_TOLERANCE {
                        let symbol = element_symbol(number).unwrap_or("?");
                        self.report.push(
                            format!("{path}.balance"),
                            format!(
                                "unbalanced phase reaction for element {symbol}: solid+lhs {left}, rhs {right}"
                            ),
                        );
                    }
                }
                if (left_charge - right_charge).abs() > BALANCE_TOLERANCE {
                    self.report.push(
                        format!("{path}.balance"),
                        format!(
                            "unbalanced phase reaction charge: solid+lhs {left_charge}, rhs {right_charge}"
                        ),
                    );
                }
            }
            if let Err(message) = phase.model.validate() {
                self.report.push(format!("{path}.model"), message);
            }
            let reference_value = phase.model.log10_k(REFERENCE_TEMPERATURE_K).unwrap_or(0.0);
            self.validate_uncertainty(
                format!("{path}.uncertainty"),
                &phase.uncertainty,
                reference_value,
            );
            self.validate_temperature_range(
                format!("{path}.temperature_range"),
                &phase.temperature_range,
            );
            self.require_reference_temperature(
                &format!("{path}.temperature_range"),
                &phase.temperature_range,
            );
            self.check_source(format!("{path}.source"), &phase.source, sources);
            if let Some(line) = phase.source_line
                && line == 0
            {
                self.report.push(
                    format!("{path}.source_line"),
                    "source_line must be positive",
                );
            }
            if let Some(note) = &phase.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
            self.validate_reaction_enthalpy(
                &format!("{path}.reaction_enthalpy"),
                phase.reaction_enthalpy.as_ref(),
                sources,
            );
        }

        let mut gas_ids = BTreeSet::new();
        for (index, gas) in equilibrium.gases.iter().enumerate() {
            let path = format!("equilibrium.gases[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &gas.id);
            if !gas.id.trim().is_empty() && !gas_ids.insert(gas.id.as_str()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate gas id `{}`", gas.id),
                );
            }
            require_non_empty(&mut self.report, format!("{path}.name"), &gas.name);
            require_non_empty(&mut self.report, format!("{path}.formula"), &gas.formula);
            if gas.rhs.is_empty() {
                self.report.push(
                    format!("{path}.rhs"),
                    "gas reaction requires at least one aqueous product term",
                );
            }
            for term in gas.lhs.iter().chain(gas.rhs.iter()) {
                if let Some(info) = species.get(&term.species)
                    && info.phase != crate::schema::Phase::Aqueous
                {
                    self.report.push(
                        format!("{path}.reaction"),
                        format!(
                            "gas reactions must involve aqueous species only; `{}` is not aqueous",
                            term.species
                        ),
                    );
                }
            }
            let mut left_atoms = BTreeMap::new();
            let mut right_atoms = BTreeMap::new();
            let mut left_charge = 0.0;
            let mut right_charge = 0.0;
            let formula = Formula::parse(&gas.formula);
            let formula_ok = match &formula {
                Ok(parsed) => {
                    for (number, count) in parsed.iter() {
                        let entry = left_atoms.entry(number).or_insert(0.0);
                        *entry += f64::from(count);
                    }
                    true
                }
                Err(error) => {
                    self.report.push(
                        format!("{path}.formula"),
                        format!("invalid gas formula `{}`: {error}", gas.formula),
                    );
                    false
                }
            };
            let lhs_ok = self.collect_side(
                &format!("{path}.lhs"),
                &gas.lhs,
                species,
                &mut left_atoms,
                &mut left_charge,
            );
            let rhs_ok = self.collect_side(
                &format!("{path}.rhs"),
                &gas.rhs,
                species,
                &mut right_atoms,
                &mut right_charge,
            );
            if formula_ok && lhs_ok && rhs_ok {
                let elements: BTreeSet<u8> = left_atoms
                    .keys()
                    .chain(right_atoms.keys())
                    .copied()
                    .collect();
                for number in elements {
                    let left = left_atoms.get(&number).copied().unwrap_or(0.0);
                    let right = right_atoms.get(&number).copied().unwrap_or(0.0);
                    if (left - right).abs() > BALANCE_TOLERANCE {
                        let symbol = element_symbol(number).unwrap_or("?");
                        self.report.push(
                            format!("{path}.balance"),
                            format!(
                                "unbalanced gas reaction for element {symbol}: gas+lhs {left}, rhs {right}"
                            ),
                        );
                    }
                }
                if (left_charge - right_charge).abs() > BALANCE_TOLERANCE {
                    self.report.push(
                        format!("{path}.balance"),
                        format!(
                            "unbalanced gas reaction charge: gas+lhs {left_charge}, rhs {right_charge}"
                        ),
                    );
                }
            }
            if let Err(message) = gas.model.validate() {
                self.report.push(format!("{path}.model"), message);
            }
            let reference_value = gas.model.log10_k(REFERENCE_TEMPERATURE_K).unwrap_or(0.0);
            self.validate_uncertainty(
                format!("{path}.uncertainty"),
                &gas.uncertainty,
                reference_value,
            );
            self.validate_temperature_range(
                format!("{path}.temperature_range"),
                &gas.temperature_range,
            );
            self.require_reference_temperature(
                &format!("{path}.temperature_range"),
                &gas.temperature_range,
            );
            self.check_source(format!("{path}.source"), &gas.source, sources);
            if let Some(line) = gas.source_line
                && line == 0
            {
                self.report.push(
                    format!("{path}.source_line"),
                    "source_line must be positive",
                );
            }
            if let Some(note) = &gas.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
            self.validate_reaction_enthalpy(
                &format!("{path}.reaction_enthalpy"),
                gas.reaction_enthalpy.as_ref(),
                sources,
            );
        }

        let reaction_ids: BTreeSet<&str> = pack
            .reactions
            .iter()
            .map(|reaction| reaction.id.as_str())
            .collect();
        let mut redox_ids = BTreeSet::new();
        for (index, couple) in equilibrium.redox_couples.iter().enumerate() {
            let path = format!("equilibrium.redox_couples[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &couple.id);
            if !couple.id.trim().is_empty() && !redox_ids.insert(couple.id.as_str()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate redox couple id `{}`", couple.id),
                );
            }
            require_non_empty(&mut self.report, format!("{path}.name"), &couple.name);
            if couple.elements.is_empty() {
                self.report.push(
                    format!("{path}.elements"),
                    "redox couple requires at least one element symbol",
                );
            }
            let mut seen_elements = BTreeSet::new();
            for (element_index, element) in couple.elements.iter().enumerate() {
                let element_path = format!("{path}.elements[{element_index}]");
                if atomic_number(element).is_none() {
                    self.report
                        .push(element_path, format!("unknown element symbol `{element}`"));
                } else if !seen_elements.insert(element.as_str()) {
                    self.report.push(
                        element_path,
                        format!("duplicate element symbol `{element}`"),
                    );
                }
            }
            self.check_source(format!("{path}.source"), &couple.source, sources);
            match couple.status {
                RedoxCoupleStatus::Enabled => {
                    if couple.reaction_ids.is_empty() {
                        self.report.push(
                            format!("{path}.reaction_ids"),
                            "enabled redox couple must reference at least one reaction",
                        );
                    }
                    let mut seen_reactions = BTreeSet::new();
                    for (reaction_index, reaction_id) in couple.reaction_ids.iter().enumerate() {
                        let reaction_path = format!("{path}.reaction_ids[{reaction_index}]");
                        if !reaction_ids.contains(reaction_id.as_str()) {
                            self.report
                                .push(reaction_path, format!("unknown reaction `{reaction_id}`"));
                        } else if !seen_reactions.insert(reaction_id.as_str()) {
                            self.report
                                .push(reaction_path, format!("duplicate reaction `{reaction_id}`"));
                        }
                    }
                }
                RedoxCoupleStatus::Disabled => {
                    if !couple.reaction_ids.is_empty() {
                        self.report.push(
                            format!("{path}.reaction_ids"),
                            "disabled redox couple must not reference active reactions",
                        );
                    }
                    let has_note = couple
                        .note
                        .as_deref()
                        .is_some_and(|note| !note.trim().is_empty());
                    if !has_note {
                        self.report.push(
                            format!("{path}.note"),
                            "disabled redox couple requires a visible explanatory note",
                        );
                    }
                }
            }
            if let Some(note) = &couple.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
        }

        if let Some(capacity) = &equilibrium.solvent_heat_capacity {
            let path = "equilibrium.solvent_heat_capacity";
            if let Some(value) = self.validate_equilibrium_value(
                path,
                capacity,
                Dimension::EnergyPerAmountPerTemperature,
                sources,
            ) && value <= 0.0
            {
                self.report.push(
                    format!("{path}.value"),
                    "solvent molar heat capacity must be positive",
                );
            }
            self.require_reference_temperature(
                &format!("{path}.temperature_range"),
                &capacity.temperature_range,
            );
        }
        for (species_id, components) in &equilibrium.species_components {
            let path = format!("equilibrium.species_components.{species_id}");
            match species.get(species_id.as_str()) {
                Some(info) if info.phase == crate::schema::Phase::Aqueous => {}
                Some(_) => self.report.push(
                    path.clone(),
                    format!("species `{species_id}` must have phase aqueous"),
                ),
                None => self
                    .report
                    .push(path.clone(), format!("unknown species `{species_id}`")),
            }
            if components.is_empty() {
                self.report
                    .push(path.clone(), "component override map must not be empty");
            }
            for (component, count) in components {
                if component.trim().is_empty() {
                    self.report.push(
                        format!("{path}.{component}"),
                        "component name must not be empty",
                    );
                }
                if *count == 0 {
                    self.report.push(
                        format!("{path}.{component}"),
                        "component count must be positive",
                    );
                }
            }
        }
    }

    fn validate_reaction_enthalpy(
        &mut self,
        path: &str,
        value: Option<&EquilibriumValue>,
        sources: &BTreeMap<String, Source>,
    ) {
        if let Some(enthalpy) = value {
            let _ = self.validate_equilibrium_value(
                path,
                enthalpy,
                Dimension::EnergyPerAmount,
                sources,
            );
            self.require_reference_temperature(
                &format!("{path}.temperature_range"),
                &enthalpy.temperature_range,
            );
        }
    }

    fn validate_equilibrium_value(
        &mut self,
        path: &str,
        value: &EquilibriumValue,
        expected_dimension: Dimension,
        sources: &BTreeMap<String, Source>,
    ) -> Option<f64> {
        if !value.value.is_finite() {
            self.report.push(
                format!("{path}.value"),
                format!("value must be finite, got {}", value.value),
            );
        }
        let mut si_value = None;
        if value.unit.dimension() != expected_dimension {
            self.report.push(
                format!("{path}.unit"),
                format!(
                    "unit `{}` has dimension {:?}, expected {expected_dimension:?}",
                    value.unit.symbol(),
                    value.unit.dimension()
                ),
            );
        } else if value.value.is_finite() {
            let converted = value.unit.to_si(value.value);
            if converted.is_finite() {
                si_value = Some(converted);
            } else {
                self.report.push(
                    format!("{path}.value"),
                    "value overflows after conversion to SI",
                );
            }
        }
        self.validate_uncertainty(
            format!("{path}.uncertainty"),
            &value.uncertainty,
            value.value,
        );
        self.validate_temperature_range(
            format!("{path}.temperature_range"),
            &value.temperature_range,
        );
        self.check_source(format!("{path}.source"), &value.source, sources);
        if let Some(note) = &value.note
            && note.trim().is_empty()
        {
            self.report.push(
                format!("{path}.note"),
                "note must not be empty when present",
            );
        }
        si_value
    }

    fn validate_source_models(&mut self, pack: &DataPack, sources: &BTreeMap<String, Source>) {
        if pack.source_models.is_empty() && pack.transformations.is_empty() {
            return;
        }
        if pack.pack.origin != Origin::Generated {
            self.report.push(
                "source_models",
                "source model records and transformations require a generated pack origin",
            );
        }
        if !pack.source_models.is_empty() && pack.transformations.is_empty() {
            self.report.push(
                "transformations",
                "source model records require at least one transformation record",
            );
        }
        let mut transformed_sources = BTreeSet::new();
        for (index, transformation) in pack.transformations.iter().enumerate() {
            let path = format!("transformations[{index}]");
            self.check_source(format!("{path}.source"), &transformation.source, sources);
            if let Some(source) = sources.get(&transformation.source) {
                if source.origin != Origin::Imported {
                    self.report.push(
                        format!("{path}.source"),
                        "model transformations must reference an imported source",
                    );
                }
                transformed_sources.insert(transformation.source.clone());
            }
            if !is_valid_relative_path(&transformation.input_file) {
                self.report.push(
                    format!("{path}.input_file"),
                    "input_file must be a plain relative forward-slash path without traversal components",
                );
            }
            if !is_sha256_hex(&transformation.input_sha256) {
                self.report.push(
                    format!("{path}.input_sha256"),
                    "input_sha256 must be 64 lowercase hexadecimal characters",
                );
            }
            require_non_empty(
                &mut self.report,
                format!("{path}.method"),
                &transformation.method,
            );
            require_non_empty(
                &mut self.report,
                format!("{path}.reason"),
                &transformation.reason,
            );
            if !transformation.original_retained {
                self.report.push(
                    format!("{path}.original_retained"),
                    "the unmodified original input must be retained",
                );
            }
        }

        for (index, record) in pack.source_models.iter().enumerate() {
            let path = format!("source_models[{index}]");
            let (source, source_line) = match record {
                SourceModelRecord::PhreeqcMasterSpecies {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::PhreeqcSpecies {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::PhreeqcPhase {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::PhreeqcGasBinaryParameter {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::PhreeqcPitzerParameter {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::PhreeqcMeanGamma {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::PhreeqcRateProgram {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::NasaThermoHeader {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::NasaThermoSpecies {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::NasaTransportSpecies {
                    source,
                    source_line,
                    ..
                }
                | SourceModelRecord::IaeaGroundState {
                    source,
                    source_line,
                    ..
                } => (source, source_line),
            };
            self.check_source(format!("{path}.source"), source, sources);
            if *source_line == 0 {
                self.report.push(
                    format!("{path}.source_line"),
                    "source_line must be positive",
                );
            }
            if !transformed_sources.contains(source) {
                self.report.push(
                    format!("{path}.source"),
                    "model record source has no matching transformation record",
                );
            }
            self.validate_model_record(&path, record);
        }
    }

    fn validate_phreeqc_reaction_options(
        &mut self,
        path: &str,
        reaction: &str,
        options: &[crate::models::PhreeqcOption],
    ) {
        if !reaction.contains('=') || reaction.trim().is_empty() {
            self.report.push(
                format!("{path}.reaction"),
                "reaction must be a non-empty equation containing `=`",
            );
        }
        for (option_index, option) in options.iter().enumerate() {
            let option_path = format!("{path}.options[{option_index}]");
            if let Some(problem) = phreeqc_option_problem(option) {
                self.report.push(option_path, problem);
            }
        }
    }

    fn validate_model_record(&mut self, path: &str, record: &SourceModelRecord) {
        match record {
            SourceModelRecord::PhreeqcMasterSpecies {
                section,
                element,
                species,
                alkalinity,
                gfw_formula,
                gfw,
                ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.element"), element);
                require_non_empty(&mut self.report, format!("{path}.species"), species);
                if matches!(section, crate::models::PhreeqcMasterSection::Solution) {
                    if alkalinity.is_none() {
                        self.report.push(
                            format!("{path}.alkalinity"),
                            "solution master species requires alkalinity",
                        );
                    }
                    match gfw_formula {
                        Some(formula) => {
                            require_non_empty(
                                &mut self.report,
                                format!("{path}.gfw_formula"),
                                formula,
                            );
                        }
                        None => self.report.push(
                            format!("{path}.gfw_formula"),
                            "solution master species requires gfw_formula",
                        ),
                    }
                } else if alkalinity.is_some() || gfw_formula.is_some() || gfw.is_some() {
                    self.report.push(
                        format!("{path}.alkalinity"),
                        "exchange/surface master species must not carry solution-only fields",
                    );
                }
                if let Some(value) = alkalinity
                    && !value.is_finite()
                {
                    self.report
                        .push(format!("{path}.alkalinity"), "alkalinity must be finite");
                }
                if let Some(value) = gfw
                    && (!value.is_finite() || *value < 0.0)
                {
                    self.report
                        .push(format!("{path}.gfw"), "gfw must be finite and non-negative");
                }
            }
            SourceModelRecord::PhreeqcSpecies {
                reaction, options, ..
            } => {
                self.validate_phreeqc_reaction_options(path, reaction, options);
            }
            SourceModelRecord::PhreeqcPhase {
                name,
                reaction,
                options,
                ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.name"), name);
                self.validate_phreeqc_reaction_options(path, reaction, options);
            }
            SourceModelRecord::PhreeqcGasBinaryParameter {
                gas_a,
                gas_b,
                value,
                ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.gas_a"), gas_a);
                require_non_empty(&mut self.report, format!("{path}.gas_b"), gas_b);
                if !value.is_finite() {
                    self.report
                        .push(format!("{path}.value"), "value must be finite");
                }
            }
            SourceModelRecord::PhreeqcPitzerParameter {
                parameter,
                components,
                values,
                ..
            } => {
                let expected_components = if matches!(parameter.as_str(), "-PSI" | "-ZETA") {
                    3
                } else {
                    2
                };
                if !matches!(
                    parameter.as_str(),
                    "-B0" | "-B1" | "-B2" | "-C0" | "-LAMBDA" | "-THETA" | "-PSI" | "-ZETA"
                ) {
                    self.report.push(
                        format!("{path}.parameter"),
                        format!("unsupported Pitzer parameter `{parameter}`"),
                    );
                }
                if components.len() != expected_components {
                    self.report.push(
                        format!("{path}.components"),
                        format!(
                            "Pitzer parameter {parameter} requires {expected_components} components"
                        ),
                    );
                }
                if components
                    .iter()
                    .any(|component| component.trim().is_empty())
                {
                    self.report.push(
                        format!("{path}.components"),
                        "Pitzer component names must not be empty",
                    );
                }
                if values.is_empty() || values.len() > 6 {
                    self.report.push(
                        format!("{path}.values"),
                        "Pitzer parameter requires one to six values",
                    );
                }
                if values.iter().any(|value| !value.is_finite()) {
                    self.report.push(
                        format!("{path}.values"),
                        "Pitzer parameter values must be finite",
                    );
                }
            }
            SourceModelRecord::PhreeqcMeanGamma {
                name, components, ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.name"), name);
                if components.is_empty() {
                    self.report
                        .push(format!("{path}.components"), "components are required");
                }
                for (component_index, component) in components.iter().enumerate() {
                    let component_path = format!("{path}.components[{component_index}]");
                    require_non_empty(
                        &mut self.report,
                        format!("{component_path}.species"),
                        &component.species,
                    );
                    if !component.coefficient.is_finite() || component.coefficient <= 0.0 {
                        self.report.push(
                            format!("{component_path}.coefficient"),
                            "coefficient must be finite and positive",
                        );
                    }
                }
            }
            SourceModelRecord::PhreeqcRateProgram {
                name, script_lines, ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.name"), name);
                if script_lines.is_empty() {
                    self.report.push(
                        format!("{path}.script_lines"),
                        "rate program must contain script lines",
                    );
                }
            }
            SourceModelRecord::NasaThermoHeader {
                global_temperatures_k,
                date,
                ..
            } => {
                if global_temperatures_k.len() != 4 {
                    self.report.push(
                        format!("{path}.global_temperatures_k"),
                        "NASA thermo header requires four temperature breakpoints",
                    );
                } else if global_temperatures_k.iter().any(|value| !value.is_finite())
                    || global_temperatures_k
                        .windows(2)
                        .any(|pair| pair[0] >= pair[1])
                {
                    self.report.push(
                        format!("{path}.global_temperatures_k"),
                        "temperature breakpoints must be finite and strictly increasing",
                    );
                }
                require_non_empty(&mut self.report, format!("{path}.date"), date);
            }
            SourceModelRecord::NasaThermoSpecies {
                name,
                reference_text,
                date,
                molecular_weight_g_per_mol,
                standard_enthalpy_j_per_mol,
                elements,
                interval_count,
                intervals,
                reactant_temperature_bounds_k,
                reactant_extra_field,
                ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.name"), name);
                if reference_text.trim().is_empty() {
                    self.report.push(
                        format!("{path}.reference_text"),
                        "reference_text must not be empty",
                    );
                }
                require_non_empty(&mut self.report, format!("{path}.date"), date);
                if !molecular_weight_g_per_mol.is_finite() || *molecular_weight_g_per_mol <= 0.0 {
                    self.report.push(
                        format!("{path}.molecular_weight_g_per_mol"),
                        "molecular weight must be finite and positive",
                    );
                }
                if !standard_enthalpy_j_per_mol.is_finite() {
                    self.report.push(
                        format!("{path}.standard_enthalpy_j_per_mol"),
                        "standard enthalpy must be finite",
                    );
                }
                for (element_index, element) in elements.iter().enumerate() {
                    let element_path = format!("{path}.elements[{element_index}]");
                    require_non_empty(
                        &mut self.report,
                        format!("{element_path}.element"),
                        &element.element,
                    );
                    if !element.atoms.is_finite() {
                        self.report.push(
                            format!("{element_path}.atoms"),
                            "element count must be finite",
                        );
                    }
                }
                if *interval_count == 0 {
                    if !intervals.is_empty() {
                        self.report.push(
                            format!("{path}.intervals"),
                            "reactant-only species must not have thermodynamic intervals",
                        );
                    }
                    match reactant_temperature_bounds_k {
                        Some(bounds)
                            if bounds.len() == 2 && bounds.iter().all(|v| v.is_finite()) => {}
                        _ => self.report.push(
                            format!("{path}.reactant_temperature_bounds_k"),
                            "reactant-only species requires two finite temperature bounds",
                        ),
                    }
                    match reactant_extra_field {
                        Some(value) if value.is_finite() => {}
                        _ => self.report.push(
                            format!("{path}.reactant_extra_field"),
                            "reactant-only species requires a finite extra field",
                        ),
                    }
                } else if intervals.len() != usize::from(*interval_count) {
                    self.report.push(
                        format!("{path}.intervals"),
                        "interval count does not match declared interval_count",
                    );
                }
                for (interval_index, interval) in intervals.iter().enumerate() {
                    let interval_path = format!("{path}.intervals[{interval_index}]");
                    if !interval.temperature_low_k.is_finite()
                        || !interval.temperature_high_k.is_finite()
                        || interval.temperature_low_k < 0.0
                        || interval.temperature_high_k < 0.0
                    {
                        self.report.push(
                            format!("{interval_path}.temperature_low_k"),
                            "temperature bounds must be finite and non-negative",
                        );
                    }
                    if !(1..=7).contains(&interval.term_count) {
                        self.report.push(
                            format!("{interval_path}.term_count"),
                            "term_count must be between 1 and 7",
                        );
                    }
                    if interval.exponents.len() != 8
                        || interval.exponents.iter().any(|value| !value.is_finite())
                    {
                        self.report.push(
                            format!("{interval_path}.exponents"),
                            "exponents must contain eight finite values",
                        );
                    }
                    if interval.coefficients.len() != 9
                        || interval.coefficients.iter().any(|value| !value.is_finite())
                    {
                        self.report.push(
                            format!("{interval_path}.coefficients"),
                            "coefficients must contain nine finite values",
                        );
                    }
                    if !interval.source_extra_field.is_finite() {
                        self.report.push(
                            format!("{interval_path}.source_extra_field"),
                            "source extra field must be finite",
                        );
                    }
                    if interval.source_line == 0 {
                        self.report.push(
                            format!("{interval_path}.source_line"),
                            "source_line must be positive",
                        );
                    }
                }
            }
            SourceModelRecord::NasaTransportSpecies {
                name,
                reference,
                viscosity_interval_count,
                conductivity_interval_count,
                entries,
                ..
            } => {
                require_non_empty(&mut self.report, format!("{path}.name"), name);
                require_non_empty(&mut self.report, format!("{path}.reference"), reference);
                let mut viscosity = 0u8;
                let mut conductivity = 0u8;
                for (entry_index, entry) in entries.iter().enumerate() {
                    let entry_path = format!("{path}.entries[{entry_index}]");
                    match entry.property {
                        NasaTransportProperty::Viscosity => viscosity += 1,
                        NasaTransportProperty::Conductivity => conductivity += 1,
                    }
                    if !entry.temperature_low_k.is_finite()
                        || !entry.temperature_high_k.is_finite()
                        || entry.temperature_low_k < 0.0
                        || entry.temperature_high_k < 0.0
                    {
                        self.report.push(
                            format!("{entry_path}.temperature_low_k"),
                            "temperature bounds must be finite and non-negative",
                        );
                    }
                    if entry.coefficients.len() != 4
                        || entry.coefficients.iter().any(|value| !value.is_finite())
                    {
                        self.report.push(
                            format!("{entry_path}.coefficients"),
                            "transport coefficients must contain four finite values",
                        );
                    }
                    if entry.source_line == 0 {
                        self.report.push(
                            format!("{entry_path}.source_line"),
                            "source_line must be positive",
                        );
                    }
                }
                if viscosity != *viscosity_interval_count
                    || conductivity != *conductivity_interval_count
                {
                    self.report.push(
                        format!("{path}.entries"),
                        "transport interval counts do not match header counts",
                    );
                }
            }
            SourceModelRecord::IaeaGroundState {
                z,
                n,
                mass_number,
                symbol,
                energy_kev,
                spin_parity,
                half_life_text,
                half_life_operator,
                half_life_uncertainty_text,
                half_life_unit,
                half_life_seconds,
                half_life_seconds_uncertainty,
                stable,
                decay_modes,
                q_beta_minus_kev,
                q_beta_minus_uncertainty_kev,
                q_beta_minus_neutron_kev,
                q_beta_minus_neutron_uncertainty_kev,
                q_alpha_kev,
                q_alpha_uncertainty_kev,
                q_ec_kev,
                q_ec_uncertainty_kev,
                ensdf_publication_cutoff,
                ensdf_authors,
                extraction_date,
                ..
            } => {
                if u32::from(*z) + u32::from(*n) != u32::from(*mass_number) {
                    self.report.push(
                        format!("{path}.mass_number"),
                        "mass_number must equal z + n",
                    );
                }
                require_non_empty(&mut self.report, format!("{path}.symbol"), symbol);
                if let Some(value) = energy_kev
                    && !value.is_finite()
                {
                    self.report
                        .push(format!("{path}.energy_kev"), "energy must be finite");
                }
                for (field, value) in [
                    ("spin_parity", spin_parity),
                    ("half_life_text", half_life_text),
                    ("half_life_operator", half_life_operator),
                    ("half_life_uncertainty_text", half_life_uncertainty_text),
                    ("half_life_unit", half_life_unit),
                ] {
                    if let Some(value) = value
                        && value.trim().is_empty()
                    {
                        self.report
                            .push(format!("{path}.{field}"), "must not be empty when present");
                    }
                }
                if let Some(value) = half_life_seconds
                    && (!value.is_finite() || *value <= 0.0)
                {
                    self.report.push(
                        format!("{path}.half_life_seconds"),
                        "half-life in seconds must be finite and positive",
                    );
                }
                if let Some(value) = half_life_seconds_uncertainty
                    && (!value.is_finite() || *value < 0.0)
                {
                    self.report.push(
                        format!("{path}.half_life_seconds_uncertainty"),
                        "half-life uncertainty must be finite and non-negative",
                    );
                }
                let text_stable = half_life_text.as_deref() == Some("STABLE");
                if *stable != text_stable {
                    self.report.push(
                        format!("{path}.stable"),
                        "stable flag must match half_life_text == STABLE",
                    );
                }
                if *stable && half_life_seconds.is_some() {
                    self.report.push(
                        format!("{path}.half_life_seconds"),
                        "stable nuclide must not carry a half-life in seconds",
                    );
                }
                for (mode_index, mode) in decay_modes.iter().enumerate() {
                    let mode_path = format!("{path}.decay_modes[{mode_index}]");
                    require_non_empty(&mut self.report, format!("{mode_path}.mode"), &mode.mode);
                    if let Some(percent) = mode.branch_percent
                        && (!percent.is_finite() || !(0.0..=100.0).contains(&percent))
                    {
                        self.report.push(
                            format!("{mode_path}.branch_percent"),
                            "branch percent must be finite and between 0 and 100",
                        );
                    }
                    if let Some(uncertainty) = &mode.uncertainty
                        && uncertainty.trim().is_empty()
                    {
                        self.report.push(
                            format!("{mode_path}.uncertainty"),
                            "uncertainty must not be empty when present",
                        );
                    }
                }
                for (field, value) in [
                    ("q_beta_minus_kev", q_beta_minus_kev),
                    ("q_beta_minus_neutron_kev", q_beta_minus_neutron_kev),
                    ("q_alpha_kev", q_alpha_kev),
                    ("q_ec_kev", q_ec_kev),
                ] {
                    if let Some(value) = value
                        && !value.is_finite()
                    {
                        self.report
                            .push(format!("{path}.{field}"), "Q value must be finite");
                    }
                }
                for (field, value) in [
                    ("q_beta_minus_uncertainty_kev", q_beta_minus_uncertainty_kev),
                    (
                        "q_beta_minus_neutron_uncertainty_kev",
                        q_beta_minus_neutron_uncertainty_kev,
                    ),
                    ("q_alpha_uncertainty_kev", q_alpha_uncertainty_kev),
                    ("q_ec_uncertainty_kev", q_ec_uncertainty_kev),
                ] {
                    if let Some(value) = value
                        && (!value.is_finite() || *value < 0.0)
                    {
                        self.report.push(
                            format!("{path}.{field}"),
                            "Q uncertainty must be finite and non-negative",
                        );
                    }
                }
                require_non_empty(
                    &mut self.report,
                    format!("{path}.ensdf_publication_cutoff"),
                    ensdf_publication_cutoff,
                );
                require_non_empty(
                    &mut self.report,
                    format!("{path}.ensdf_authors"),
                    ensdf_authors,
                );
                validate_accessed(
                    &mut self.report,
                    format!("{path}.extraction_date"),
                    extraction_date,
                );
            }
        }
    }

    fn validate_metadata(&mut self, pack: &DataPack) {
        let meta = &pack.pack;
        require_non_empty(&mut self.report, "pack.id", &meta.id);
        if !meta.id.trim().is_empty() && !is_valid_id(&meta.id) {
            self.report.push(
                "pack.id",
                "pack id may contain only ASCII letters, digits, '-', '_', and '.'",
            );
        }
        require_non_empty(&mut self.report, "pack.name", &meta.name);
        require_non_empty(&mut self.report, "pack.version", &meta.version);
        require_non_empty(&mut self.report, "pack.licence", &meta.licence);
        if let Some(description) = &meta.description
            && description.trim().is_empty()
        {
            self.report.push(
                "pack.description",
                "description must not be empty when present",
            );
        }

        let reference = &meta.reference_state;
        if !reference.temperature_k.is_finite()
            || (reference.temperature_k - REFERENCE_TEMPERATURE_K).abs() > REFERENCE_TOLERANCE
        {
            self.report.push(
                "pack.reference_state.temperature_k",
                format!(
                    "reference state must be {REFERENCE_TEMPERATURE_K} K, got {}",
                    reference.temperature_k
                ),
            );
        }
        if !reference.pressure_pa.is_finite()
            || (reference.pressure_pa - REFERENCE_PRESSURE_PA).abs() > REFERENCE_TOLERANCE
        {
            self.report.push(
                "pack.reference_state.pressure_pa",
                format!(
                    "reference state must be {REFERENCE_PRESSURE_PA} Pa (1 bar), got {}",
                    reference.pressure_pa
                ),
            );
        }
    }

    fn validate_sources(&mut self, sources: &[Source]) -> BTreeMap<String, Source> {
        let mut by_id = BTreeMap::new();
        for (index, source) in sources.iter().enumerate() {
            let path = format!("sources[{index}]");
            if source.id.trim().is_empty() {
                self.report
                    .push(format!("{path}.id"), "source id is required");
            } else if !is_valid_id(&source.id) {
                self.report.push(
                    format!("{path}.id"),
                    "source id may contain only ASCII letters, digits, '-', '_', and '.'",
                );
            } else if by_id.contains_key(&source.id) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate source id `{}`", source.id),
                );
            } else {
                by_id.insert(source.id.clone(), source.clone());
            }
            require_non_empty(&mut self.report, format!("{path}.title"), &source.title);
            require_non_empty(&mut self.report, format!("{path}.version"), &source.version);
            require_non_empty(&mut self.report, format!("{path}.licence"), &source.licence);
            require_non_empty(
                &mut self.report,
                format!("{path}.reference"),
                &source.reference,
            );
            require_non_empty(
                &mut self.report,
                format!("{path}.attribution"),
                &source.attribution,
            );
            validate_accessed(
                &mut self.report,
                format!("{path}.accessed"),
                &source.accessed,
            );

            if let Some(upstream_version) = &source.upstream_version {
                require_non_empty(
                    &mut self.report,
                    format!("{path}.upstream_version"),
                    upstream_version,
                );
            }
            if let Some(dataset_id) = &source.dataset_id {
                require_non_empty(&mut self.report, format!("{path}.dataset_id"), dataset_id);
                if !dataset_id.trim().is_empty() && !is_valid_id(dataset_id) {
                    self.report.push(
                        format!("{path}.dataset_id"),
                        "dataset id may contain only ASCII letters, digits, '-', '_', and '.'",
                    );
                }
            }
            if let Some(url) = &source.url {
                require_non_empty(&mut self.report, format!("{path}.url"), url);
            }
            if let Some(notes) = &source.notes
                && notes.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.notes"),
                    "notes must not be empty when present",
                );
            }

            match source.origin {
                Origin::Imported => {
                    if source.upstream_version.is_none() {
                        self.report.push(
                            format!("{path}.upstream_version"),
                            "imported sources require an exact upstream version",
                        );
                    }
                    if source.dataset_id.is_none() {
                        self.report.push(
                            format!("{path}.dataset_id"),
                            "imported sources require a dataset id",
                        );
                    }
                    if source.url.is_none() {
                        self.report
                            .push(format!("{path}.url"), "imported sources require a URL");
                    }
                }
                Origin::SyntheticFixture | Origin::Generated => {
                    if source.dataset_id.is_some() {
                        self.report.push(
                            format!("{path}.dataset_id"),
                            "dataset_id is only allowed on imported sources",
                        );
                    }
                }
            }
        }
        by_id
    }

    fn validate_pack_origin(&mut self, pack: &DataPack) {
        match pack.pack.origin {
            Origin::SyntheticFixture => {
                for (index, source) in pack.sources.iter().enumerate() {
                    if source.origin != Origin::SyntheticFixture {
                        self.report.push(
                            format!("sources[{index}].origin"),
                            "synthetic-fixture packs may contain only synthetic-fixture sources",
                        );
                    }
                }
            }
            Origin::Imported => {
                if pack.sources.len() != 1 {
                    self.report.push(
                        "pack.sources",
                        "imported packs must contain exactly one imported source; use separate packs for separate datasets",
                    );
                }
                if let Some(source) = pack.sources.first() {
                    if source.origin != Origin::Imported {
                        self.report.push(
                            "sources[0].origin",
                            "imported packs require an imported source",
                        );
                    }
                    if source.origin == Origin::Imported
                        && pack.pack.licence.trim() != source.licence.trim()
                    {
                        self.report.push(
                            "pack.licence",
                            "imported pack licence must match its imported source licence; imported data must not be relicensed",
                        );
                    }
                }
            }
            Origin::Generated => {
                for (index, source) in pack.sources.iter().enumerate() {
                    if source.origin == Origin::SyntheticFixture {
                        self.report.push(
                            format!("sources[{index}].origin"),
                            "generated packs may reference only imported or generated sources",
                        );
                    }
                }
            }
        }
    }

    fn validate_element(
        &mut self,
        index: usize,
        element: &ElementRecord,
        sources: &BTreeMap<String, Source>,
    ) {
        let path = format!("elements[{index}]");
        if !(1..=118).contains(&element.atomic_number) {
            self.report.push(
                format!("{path}.atomic_number"),
                format!("atomic number must be 1–118, got {}", element.atomic_number),
            );
        } else if let Some(expected) = element_symbol(element.atomic_number)
            && element.symbol != expected
        {
            self.report.push(
                format!("{path}.symbol"),
                format!(
                    "symbol `{}` does not match atomic number {} (expected `{expected}`)",
                    element.symbol, element.atomic_number
                ),
            );
        }
        require_non_empty(&mut self.report, format!("{path}.name"), &element.name);
        if let Some(weight) = &element.standard_atomic_weight {
            self.validate_quantity(
                format!("{path}.standard_atomic_weight"),
                Some(PropertyKind::StandardAtomicWeight),
                weight,
                sources,
            );
        }
        if let Some(note) = &element.note
            && note.trim().is_empty()
        {
            self.report.push(
                format!("{path}.note"),
                "note must not be empty when present",
            );
        }
    }

    fn validate_species(
        &mut self,
        species: &[SpeciesRecord],
        sources: &BTreeMap<String, Source>,
    ) -> BTreeMap<String, SpeciesInfo> {
        let mut seen_ids = BTreeSet::new();
        let mut by_id = BTreeMap::new();
        for (index, record) in species.iter().enumerate() {
            let path = format!("species[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &record.id);
            require_non_empty(&mut self.report, format!("{path}.name"), &record.name);
            if !record.id.trim().is_empty() && !seen_ids.insert(record.id.clone()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate species id `{}`", record.id),
                );
            }
            match Formula::parse(&record.formula) {
                Ok(formula) => {
                    if !record.id.trim().is_empty() && !by_id.contains_key(&record.id) {
                        by_id.insert(
                            record.id.clone(),
                            SpeciesInfo {
                                formula,
                                charge: record.charge,
                                phase: record.phase,
                            },
                        );
                    }
                }
                Err(error) => self.report.push(
                    format!("{path}.formula"),
                    format!("invalid formula `{}`: {error}", record.formula),
                ),
            }
            for (kind, quantity) in &record.properties {
                let property_path = format!("{path}.properties.{}", kind.as_str());
                if !kind.allowed_on_species() {
                    self.report.push(
                        property_path.clone(),
                        format!(
                            "property `{}` is not allowed on species records",
                            kind.as_str()
                        ),
                    );
                }
                self.validate_quantity(property_path, Some(*kind), quantity, sources);
            }
            if let Some(structure) = &record.structure {
                let structure_path = format!("{path}.structure");
                if structure.value.trim().is_empty() {
                    self.report.push(
                        format!("{structure_path}.value"),
                        "structure value must not be empty",
                    );
                }
                if let Some(source) = &structure.source {
                    self.check_source(format!("{structure_path}.source"), source, sources);
                }
                if let Some(note) = &structure.note
                    && note.trim().is_empty()
                {
                    self.report.push(
                        format!("{structure_path}.note"),
                        "note must not be empty when present",
                    );
                }
            }
            if let Some(note) = &record.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
        }
        by_id
    }

    fn validate_reactions(
        &mut self,
        reactions: &[ReactionRecord],
        sources: &BTreeMap<String, Source>,
        species: &BTreeMap<String, SpeciesInfo>,
    ) {
        let mut seen = BTreeSet::new();
        for (index, reaction) in reactions.iter().enumerate() {
            let path = format!("reactions[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &reaction.id);
            if !reaction.id.trim().is_empty() && !seen.insert(reaction.id.clone()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate reaction id `{}`", reaction.id),
                );
            }
            if reaction.lhs.is_empty() {
                self.report.push(
                    format!("{path}.lhs"),
                    "reaction must have at least one left-hand term",
                );
            }
            if reaction.rhs.is_empty() {
                self.report.push(
                    format!("{path}.rhs"),
                    "reaction must have at least one right-hand term",
                );
            }
            self.check_source(format!("{path}.source"), &reaction.source, sources);

            let mut lhs_atoms = BTreeMap::new();
            let mut rhs_atoms = BTreeMap::new();
            let mut lhs_charge = 0.0;
            let mut rhs_charge = 0.0;
            let mut lhs_valid = true;
            let mut rhs_valid = true;
            lhs_valid &= self.collect_side(
                &format!("{path}.lhs"),
                &reaction.lhs,
                species,
                &mut lhs_atoms,
                &mut lhs_charge,
            );
            rhs_valid &= self.collect_side(
                &format!("{path}.rhs"),
                &reaction.rhs,
                species,
                &mut rhs_atoms,
                &mut rhs_charge,
            );

            if lhs_valid && rhs_valid {
                let elements: BTreeSet<u8> =
                    lhs_atoms.keys().chain(rhs_atoms.keys()).copied().collect();
                for number in elements {
                    let left = lhs_atoms.get(&number).copied().unwrap_or(0.0);
                    let right = rhs_atoms.get(&number).copied().unwrap_or(0.0);
                    if (left - right).abs() > BALANCE_TOLERANCE {
                        let symbol = element_symbol(number).unwrap_or("?");
                        self.report.push(
                            format!("{path}.balance"),
                            format!("unbalanced element {symbol}: left {left}, right {right}"),
                        );
                    }
                }
                if (lhs_charge - rhs_charge).abs() > BALANCE_TOLERANCE {
                    self.report.push(
                        format!("{path}.balance"),
                        format!("unbalanced charge: left {lhs_charge}, right {rhs_charge}"),
                    );
                }
            }

            for (kind, quantity) in &reaction.properties {
                let property_path = format!("{path}.properties.{}", kind.as_str());
                if !kind.allowed_on_reaction() {
                    self.report.push(
                        property_path.clone(),
                        format!(
                            "property `{}` is not allowed on reaction records",
                            kind.as_str()
                        ),
                    );
                }
                self.validate_quantity(property_path, Some(*kind), quantity, sources);
            }
            if let Some(metadata) = &reaction.metadata {
                let metadata_path = format!("{path}.metadata");
                if let Some(mechanism_id) = &metadata.mechanism_id {
                    require_non_empty(
                        &mut self.report,
                        format!("{metadata_path}.mechanism_id"),
                        mechanism_id,
                    );
                }
                let mut seen_catalysts = BTreeSet::new();
                for (catalyst_index, catalyst) in metadata.catalysts.iter().enumerate() {
                    let catalyst_path = format!("{metadata_path}.catalysts[{catalyst_index}]");
                    require_non_empty(&mut self.report, catalyst_path.clone(), catalyst);
                    if catalyst.trim().is_empty() {
                        continue;
                    }
                    if !species.contains_key(catalyst) {
                        self.report.push(
                            catalyst_path.clone(),
                            format!("unknown catalyst species `{catalyst}`"),
                        );
                    }
                    if !seen_catalysts.insert(catalyst.as_str()) {
                        self.report.push(
                            catalyst_path,
                            format!("duplicate catalyst species `{catalyst}`"),
                        );
                    }
                }
                if let Some(conditions) = &metadata.conditions {
                    let conditions_path = format!("{metadata_path}.conditions");
                    for (field, min, max, positive) in [
                        (
                            "temperature",
                            conditions.temperature_min_k,
                            conditions.temperature_max_k,
                            true,
                        ),
                        (
                            "pressure",
                            conditions.pressure_min_pa,
                            conditions.pressure_max_pa,
                            true,
                        ),
                    ] {
                        match (min, max) {
                            (None, None) => {}
                            (Some(min), Some(max)) => {
                                if !min.is_finite()
                                    || !max.is_finite()
                                    || max < min
                                    || (positive && min <= 0.0)
                                {
                                    self.report.push(
                                        format!("{conditions_path}.{field}"),
                                        format!("invalid {field} bounds: min={min}, max={max}"),
                                    );
                                }
                            }
                            _ => self.report.push(
                                format!("{conditions_path}.{field}"),
                                format!("{field} min and max bounds must be provided together"),
                            ),
                        }
                    }
                }
                if let Some(reference) = &metadata.pressure_dependence_ref {
                    require_non_empty(
                        &mut self.report,
                        format!("{metadata_path}.pressure_dependence_ref"),
                        reference,
                    );
                }
                if let Some(note) = &metadata.note
                    && note.trim().is_empty()
                {
                    self.report.push(
                        format!("{metadata_path}.note"),
                        "note must not be empty when present",
                    );
                }
            }
            if let Some(note) = &reaction.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{path}.note"),
                    "note must not be empty when present",
                );
            }
        }
    }

    fn collect_side(
        &mut self,
        path: &str,
        terms: &[StoichiometricTerm],
        species: &BTreeMap<String, SpeciesInfo>,
        atoms: &mut BTreeMap<u8, f64>,
        charge: &mut f64,
    ) -> bool {
        let mut valid = true;
        let mut seen_species = BTreeSet::new();
        for (index, term) in terms.iter().enumerate() {
            let term_path = format!("{path}[{index}]");
            if !term.coefficient.is_finite() || term.coefficient <= 0.0 {
                self.report.push(
                    format!("{term_path}.coefficient"),
                    format!(
                        "stoichiometric coefficient must be finite and positive, got {}",
                        term.coefficient
                    ),
                );
                valid = false;
                continue;
            }
            if !seen_species.insert(term.species.clone()) {
                self.report.push(
                    format!("{term_path}.species"),
                    format!("duplicate species `{}` on reaction side", term.species),
                );
                valid = false;
                continue;
            }
            let Some(info) = species.get(&term.species) else {
                self.report.push(
                    format!("{term_path}.species"),
                    format!("unknown species `{}`", term.species),
                );
                valid = false;
                continue;
            };
            for (number, count) in info.formula.iter() {
                let contribution = f64::from(count) * term.coefficient;
                if !contribution.is_finite() {
                    self.report.push(
                        format!("{term_path}.coefficient"),
                        "reaction balance contribution is not finite",
                    );
                    valid = false;
                    continue;
                }
                let entry = atoms.entry(number).or_insert(0.0);
                let next = *entry + contribution;
                if !next.is_finite() {
                    self.report.push(
                        format!("{term_path}.coefficient"),
                        "reaction balance total is not finite",
                    );
                    valid = false;
                } else {
                    *entry = next;
                }
            }
            let charge_contribution = f64::from(info.charge) * term.coefficient;
            let next_charge = *charge + charge_contribution;
            if !charge_contribution.is_finite() || !next_charge.is_finite() {
                self.report.push(
                    format!("{term_path}.coefficient"),
                    "reaction charge total is not finite",
                );
                valid = false;
            } else {
                *charge = next_charge;
            }
        }
        valid
    }

    fn validate_quantity(
        &mut self,
        path: impl Into<String>,
        kind: Option<PropertyKind>,
        quantity: &Quantity,
        sources: &BTreeMap<String, Source>,
    ) {
        let path = path.into();
        self.check_source(format!("{path}.source"), &quantity.source, sources);
        if !quantity.value.is_finite() {
            self.report.push(
                format!("{path}.value"),
                format!("value must be finite, got {}", quantity.value),
            );
        }

        match self.pack_origin {
            Origin::SyntheticFixture => {
                if quantity.accuracy == AccuracyLabel::Measured {
                    self.report.push(
                        format!("{path}.accuracy"),
                        "synthetic-fixture values must not be labelled measured",
                    );
                }
            }
            Origin::Imported | Origin::Generated => {
                if quantity.accuracy == AccuracyLabel::Unknown {
                    self.report.push(
                        format!("{path}.accuracy"),
                        "numeric values in production packs must not have unknown accuracy; omit the value or supply a label",
                    );
                }
            }
        }

        if let Some(kind) = kind {
            let unit_ok = self.check_unit_for_kind(&path, kind, quantity.unit);
            if unit_ok && quantity.value.is_finite() {
                let si_value = quantity.unit.to_si(quantity.value);
                if !si_value.is_finite() {
                    self.report.push(
                        format!("{path}.value"),
                        "value overflows after conversion to SI",
                    );
                } else {
                    self.validate_value_for_kind(&path, kind, si_value);
                }
            }
            if kind.is_standard_thermodynamic() {
                self.require_reference_temperature(&path, &quantity.temperature_range);
            }
        }
        self.validate_uncertainty(
            format!("{path}.uncertainty"),
            &quantity.uncertainty,
            quantity.value,
        );
        self.validate_temperature_range(
            format!("{path}.temperature_range"),
            &quantity.temperature_range,
        );
        self.validate_derivation_rules(&path, quantity, kind, sources);
        if let Some(note) = &quantity.note
            && note.trim().is_empty()
        {
            self.report.push(
                format!("{path}.note"),
                "note must not be empty when present",
            );
        }
    }

    fn check_unit_for_kind(&mut self, path: &str, kind: PropertyKind, unit: Unit) -> bool {
        let expected = kind.expected_dimension();
        let actual = unit.dimension();
        if actual != expected {
            self.report.push(
                format!("{path}.unit"),
                format!(
                    "unit `{}` has dimension {actual:?}, but property {kind:?} requires {expected:?}",
                    unit.symbol()
                ),
            );
            return false;
        }
        if matches!(
            kind,
            PropertyKind::Log10EquilibriumConstant | PropertyKind::Log10AcidDissociationConstant
        ) && unit != Unit::Dimensionless
        {
            self.report.push(
                format!("{path}.unit"),
                format!(
                    "unit `{}` is not valid for {kind:?}; use `1`",
                    unit.symbol()
                ),
            );
            return false;
        }
        true
    }

    fn validate_value_for_kind(&mut self, path: &str, kind: PropertyKind, si_value: f64) {
        if !si_value.is_finite() {
            return; // Reported by the caller.
        }
        let problem = match kind {
            PropertyKind::MolarMass
            | PropertyKind::StandardAtomicWeight
            | PropertyKind::Density
            | PropertyKind::StandardMolarHeatCapacity
            | PropertyKind::HalfLife
            | PropertyKind::DecayConstant
                if si_value <= 0.0 =>
            {
                Some("value must be positive")
            }
            PropertyKind::Solubility | PropertyKind::DecayEnergy if si_value < 0.0 => {
                Some("value must not be negative")
            }
            PropertyKind::BranchingRatio if !(0.0..=1.0).contains(&si_value) => {
                Some("branching ratio converted to a fraction must be between 0 and 1")
            }
            _ => None,
        };
        if let Some(message) = problem {
            self.report.push(format!("{path}.value"), message);
        }
    }

    fn validate_derivation_rules(
        &mut self,
        path: &str,
        quantity: &Quantity,
        kind: Option<PropertyKind>,
        sources: &BTreeMap<String, Source>,
    ) {
        match self.pack_origin {
            Origin::Imported => {
                if quantity.derivation.is_some() {
                    self.report.push(
                        format!("{path}.derivation"),
                        "imported packs may contain only as-imported values; put derived values in a generated pack",
                    );
                }
                return;
            }
            Origin::Generated => {
                if quantity.derivation.is_none() {
                    self.report.push(
                        format!("{path}.derivation"),
                        "generated pack quantities require a derivation record",
                    );
                }
            }
            Origin::SyntheticFixture => {}
        }

        let Some(derivation) = &quantity.derivation else {
            return;
        };
        let dpath = format!("{path}.derivation");
        require_non_empty(
            &mut self.report,
            format!("{dpath}.method"),
            &derivation.method,
        );
        require_non_empty(
            &mut self.report,
            format!("{dpath}.reason"),
            &derivation.reason,
        );
        if derivation.inputs.is_empty() {
            self.report.push(
                format!("{dpath}.inputs"),
                "derivation requires at least one input",
            );
        }
        let mut weakest = sim_core::AccuracyLabel::Measured;
        let mut has_inputs = false;
        for (index, input) in derivation.inputs.iter().enumerate() {
            let ipath = format!("{dpath}.inputs[{index}]");
            self.check_source(format!("{ipath}.source"), &input.source, sources);
            require_non_empty(
                &mut self.report,
                format!("{ipath}.description"),
                &input.description,
            );
            if self.pack_origin == Origin::SyntheticFixture
                && input.accuracy == AccuracyLabel::Measured
            {
                self.report.push(
                    format!("{ipath}.accuracy"),
                    "synthetic-fixture inputs must not be labelled measured",
                );
            }
            weakest = weakest.weakest(input.accuracy.to_core());
            has_inputs = true;
        }
        if has_inputs {
            let derived = quantity.accuracy.to_core();
            if derived < weakest {
                self.report.push(
                    dpath.clone(),
                    format!(
                        "derived accuracy `{derived}` is stronger than weakest input `{weakest}`"
                    ),
                );
            }
        }
        if let Some(original) = &derivation.original {
            let opath = format!("{dpath}.original");
            if !original.value.is_finite() {
                self.report.push(
                    format!("{opath}.value"),
                    format!("original value must be finite, got {}", original.value),
                );
            }
            self.check_source(format!("{opath}.source"), &original.source, sources);
            if let Some(kind) = kind {
                let _ = self.check_unit_for_kind(&opath, kind, original.unit);
            }
            if let Some(note) = &original.note
                && note.trim().is_empty()
            {
                self.report.push(
                    format!("{opath}.note"),
                    "note must not be empty when present",
                );
            }
        } else if let Some(source) = sources.get(&quantity.source)
            && source.origin == Origin::Imported
        {
            self.report.push(
                format!("{dpath}.original"),
                "derivations of imported source values must retain the original value",
            );
        }
    }

    fn require_reference_temperature(&mut self, path: &str, range: &TemperatureRange) {
        match range {
            TemperatureRange::Valid { min_k, max_k } => {
                if min_k.is_finite()
                    && max_k.is_finite()
                    && (*min_k > REFERENCE_TEMPERATURE_K + REFERENCE_TOLERANCE
                        || *max_k < REFERENCE_TEMPERATURE_K - REFERENCE_TOLERANCE)
                {
                    self.report.push(
                        format!("{path}.temperature_range"),
                        format!(
                            "standard-state property must be valid at {REFERENCE_TEMPERATURE_K} K"
                        ),
                    );
                }
            }
            TemperatureRange::NotApplicable { .. } => {
                self.report.push(
                    format!("{path}.temperature_range"),
                    "standard-state thermodynamic property must declare a valid temperature range",
                );
            }
        }
    }

    fn validate_uncertainty(&mut self, path: String, uncertainty: &Uncertainty, value: f64) {
        match uncertainty {
            Uncertainty::NotStated => {}
            Uncertainty::Standard {
                value: uncertainty_value,
            } => {
                if !uncertainty_value.is_finite() || *uncertainty_value < 0.0 {
                    self.report.push(
                        path,
                        format!(
                            "standard uncertainty must be finite and non-negative, got {uncertainty_value}"
                        ),
                    );
                }
            }
            Uncertainty::Expanded {
                value: uncertainty_value,
                coverage_factor,
            } => {
                if !uncertainty_value.is_finite() || *uncertainty_value < 0.0 {
                    self.report.push(
                        path.clone(),
                        format!(
                            "expanded uncertainty must be finite and non-negative, got {uncertainty_value}"
                        ),
                    );
                }
                if !coverage_factor.is_finite() || *coverage_factor <= 0.0 {
                    self.report.push(
                        format!("{path}.coverage_factor"),
                        format!(
                            "coverage factor must be finite and positive, got {coverage_factor}"
                        ),
                    );
                }
            }
            Uncertainty::Range { min, max } => {
                if !min.is_finite() || !max.is_finite() || min > max {
                    self.report.push(
                        path,
                        format!(
                            "uncertainty range must be finite with min <= max, got [{min}, {max}]"
                        ),
                    );
                } else if value.is_finite() && (value < *min || value > *max) {
                    self.report.push(
                        path,
                        format!("uncertainty range [{min}, {max}] must contain the value {value}"),
                    );
                }
            }
        }
    }

    fn validate_temperature_range(&mut self, path: String, range: &TemperatureRange) {
        match range {
            TemperatureRange::Valid { min_k, max_k } => {
                if !min_k.is_finite() || !max_k.is_finite() {
                    self.report.push(
                        path,
                        format!("temperature bounds must be finite, got [{min_k}, {max_k}]"),
                    );
                } else if *min_k < 0.0 {
                    self.report.push(
                        path,
                        format!("temperature bounds must be non-negative kelvin, got {min_k}"),
                    );
                } else if min_k > max_k {
                    self.report.push(
                        path,
                        format!("temperature range min_k {min_k} exceeds max_k {max_k}"),
                    );
                }
            }
            TemperatureRange::NotApplicable { reason } => {
                if reason.trim().is_empty() {
                    self.report.push(
                        path,
                        "not_applicable temperature range requires a non-empty reason",
                    );
                }
            }
        }
    }

    fn check_source(
        &mut self,
        path: impl Into<String>,
        source: &str,
        sources: &BTreeMap<String, Source>,
    ) {
        if source.trim().is_empty() {
            self.report
                .push(path, "missing provenance: source reference is empty");
        } else if !sources.contains_key(source) {
            self.report.push(
                path,
                format!("missing provenance: source `{source}` is not declared in sources"),
            );
        }
    }
}

fn require_non_empty(report: &mut ValidationReport, path: impl Into<String>, value: &str) {
    if value.trim().is_empty() {
        report.push(path, "must not be empty");
    }
}

fn validate_accessed(report: &mut ValidationReport, path: impl Into<String>, value: &str) {
    let path = path.into();
    if value.trim().is_empty() {
        report.push(path, "must not be empty");
    } else if !is_iso_date(value) {
        report.push(path, "date must be a valid YYYY-MM-DD calendar date");
    }
}

fn is_valid_id(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

fn is_valid_relative_path(value: &str) -> bool {
    !value.is_empty()
        && value.split('/').all(|component| {
            !component.is_empty()
                && component != "."
                && component != ".."
                && component
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        })
}

fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = [0, 1, 2, 3, 5, 6, 8, 9];
    if !digits.iter().all(|&index| bytes[index].is_ascii_digit()) {
        return false;
    }
    let year = u32::from(bytes[0] - b'0') * 1000
        + u32::from(bytes[1] - b'0') * 100
        + u32::from(bytes[2] - b'0') * 10
        + u32::from(bytes[3] - b'0');
    let month = (bytes[5] - b'0') * 10 + (bytes[6] - b'0');
    let day = (bytes[8] - b'0') * 10 + (bytes[9] - b'0');
    if year == 0 || !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day <= days_in_month
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::schema::{
        Derivation, DerivationInput, OriginalValue, PackMetadata, Phase, ReferenceState,
        SpeciesRecord,
    };
    use crate::units::Unit;

    fn source() -> Source {
        Source {
            id: "test-source".to_owned(),
            title: "Synthetic unit-test fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            accessed: "2026-12-28".to_owned(),
            origin: Origin::SyntheticFixture,
            reference: "Synthetic unit-test fixture (not scientific data)".to_owned(),
            attribution: "None required (synthetic test fixture)".to_owned(),
            upstream_version: None,
            dataset_id: None,
            url: None,
            notes: None,
        }
    }

    fn imported_source() -> Source {
        Source {
            id: "imported-source".to_owned(),
            title: "Synthetic import-schema fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            accessed: "2026-12-28".to_owned(),
            origin: Origin::Imported,
            reference: "Synthetic import-schema fixture (not scientific data)".to_owned(),
            attribution: "Synthetic test attribution".to_owned(),
            upstream_version: Some("test-commit-0".to_owned()),
            dataset_id: Some("test-dataset-001".to_owned()),
            url: Some("https://example.invalid/test".to_owned()),
            notes: None,
        }
    }

    fn generated_source() -> Source {
        Source {
            id: "generated-source".to_owned(),
            title: "Synthetic generated-schema fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "GPL-3.0-or-later".to_owned(),
            accessed: "2026-12-28".to_owned(),
            origin: Origin::Generated,
            reference: "Synthetic generated-schema fixture (not scientific data)".to_owned(),
            attribution: "DamaLab synthetic test".to_owned(),
            upstream_version: None,
            dataset_id: None,
            url: None,
            notes: None,
        }
    }

    fn quantity(value: f64, unit: Unit) -> Quantity {
        Quantity {
            value,
            unit,
            uncertainty: Uncertainty::NotStated,
            temperature_range: TemperatureRange::Valid {
                min_k: 273.15,
                max_k: 373.15,
            },
            source: "test-source".to_owned(),
            accuracy: AccuracyLabel::Unknown,
            derivation: None,
            note: None,
        }
    }

    fn minimal_pack() -> DataPack {
        DataPack {
            schema_version: SUPPORTED_SCHEMA_VERSION,
            pack: PackMetadata {
                id: "test-pack".to_owned(),
                name: "Synthetic test pack".to_owned(),
                version: "0".to_owned(),
                licence: "CC0-1.0".to_owned(),
                description: None,
                reference_state: ReferenceState {
                    temperature_k: REFERENCE_TEMPERATURE_K,
                    pressure_pa: REFERENCE_PRESSURE_PA,
                },
                origin: Origin::SyntheticFixture,
            },
            sources: vec![source()],
            elements: Vec::new(),
            species: Vec::new(),
            reactions: Vec::new(),
            source_models: Vec::new(),
            transformations: Vec::new(),
            equilibrium: None,
            kinetics: None,
            gas_equilibrium: None,
            model_selection: None,
        }
    }

    fn species(id: &str, formula: &str, charge: i32) -> SpeciesRecord {
        SpeciesRecord {
            id: id.to_owned(),
            name: id.to_owned(),
            formula: formula.to_owned(),
            charge,
            phase: Phase::Aqueous,
            properties: BTreeMap::new(),
            note: None,
            structure: None,
        }
    }

    fn has_issue(report: &ValidationReport, path_part: &str, message_part: &str) -> bool {
        report
            .issues()
            .iter()
            .any(|issue| issue.path.contains(path_part) && issue.message.contains(message_part))
    }

    #[test]
    fn minimal_metadata_pack_is_valid() {
        let report = validate_pack(&minimal_pack());
        assert!(report.is_ok(), "{report}");
    }

    #[test]
    fn v1_pack_is_rejected() {
        let mut pack = minimal_pack();
        pack.schema_version = 1;
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "schema_version", "expected 13"));
    }

    #[test]
    fn missing_provenance_is_rejected() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: "missing".to_owned(),
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(has_issue(&report, "source", "missing provenance"));
    }

    #[test]
    fn empty_source_reference_is_rejected() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: String::new(),
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(has_issue(&report, "source", "provenance"));
    }

    #[test]
    fn bad_unit_dimension_is_rejected() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            quantity(-1.0, Unit::Kelvin),
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(has_issue(&report, "unit", "dimension"));
    }

    #[test]
    fn unknown_unit_fails_deserialization() {
        let text = r#"
schema_version = 11

[pack]
id = "test"
name = "Synthetic test"
version = "0"
licence = "CC0-1.0"
origin = "synthetic_fixture"
[pack.reference_state]
temperature_k = 298.15
pressure_pa = 100000.0

[[sources]]
id = "test-source"
title = "Synthetic fixture"
version = "0"
licence = "CC0-1.0"
accessed = "2026-12-28"
origin = "synthetic_fixture"
reference = "Synthetic fixture (not scientific data)"
attribution = "None required (synthetic fixture)"

[[species]]
id = "h_plus"
name = "synthetic"
formula = "H"
charge = 1
phase = "aqueous"
[species.properties.standard_molar_gibbs_energy]
value = 0.0
unit = "furlongs"
uncertainty = { kind = "not_stated" }
temperature_range = { kind = "valid", min_k = 273.15, max_k = 373.15 }
source = "test-source"
accuracy = "unknown"
"#;
        let result: Result<DataPack, _> = toml::from_str(text);
        assert!(result.is_err());
    }

    #[test]
    fn unbalanced_element_reaction_is_rejected() {
        let mut pack = minimal_pack();
        pack.species.push(species("h_plus", "H", 1));
        pack.species.push(species("water", "H2O", 0));
        pack.reactions.push(ReactionRecord {
            id: "bad".to_owned(),
            name: None,
            lhs: vec![StoichiometricTerm {
                species: "h_plus".to_owned(),
                coefficient: 1.0,
            }],
            rhs: vec![StoichiometricTerm {
                species: "water".to_owned(),
                coefficient: 1.0,
            }],
            source: "test-source".to_owned(),
            properties: BTreeMap::new(),
            note: None,
            metadata: None,
        });
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(has_issue(&report, "balance", "unbalanced element"));
        assert!(has_issue(&report, "balance", "unbalanced charge"));
    }

    #[test]
    fn balanced_reaction_is_valid() {
        let mut pack = minimal_pack();
        pack.species.push(species("h_plus", "H", 1));
        pack.species.push(species("oh_minus", "OH", -1));
        pack.species.push(species("water", "H2O", 0));
        pack.reactions.push(ReactionRecord {
            id: "water-formation".to_owned(),
            name: None,
            lhs: vec![
                StoichiometricTerm {
                    species: "h_plus".to_owned(),
                    coefficient: 1.0,
                },
                StoichiometricTerm {
                    species: "oh_minus".to_owned(),
                    coefficient: 1.0,
                },
            ],
            rhs: vec![StoichiometricTerm {
                species: "water".to_owned(),
                coefficient: 1.0,
            }],
            source: "test-source".to_owned(),
            properties: BTreeMap::new(),
            note: None,
            metadata: None,
        });
        let report = validate_pack(&pack);
        assert!(report.is_ok(), "{report}");
    }

    #[test]
    fn standard_state_must_include_298k() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                temperature_range: TemperatureRange::Valid {
                    min_k: 350.0,
                    max_k: 400.0,
                },
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(has_issue(&report, "temperature_range", "298.15 K"));
    }

    #[test]
    fn standard_log_constants_require_reference_temperature() {
        let mut pack = minimal_pack();
        let mut record = species("acid", "H", 0);
        record.properties.insert(
            PropertyKind::Log10AcidDissociationConstant,
            Quantity {
                temperature_range: TemperatureRange::NotApplicable {
                    reason: "synthetic".to_owned(),
                },
                value: 0.0,
                unit: Unit::Dimensionless,
                ..quantity(0.0, Unit::Dimensionless)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "log10_acid_dissociation_constant.temperature_range",
            "valid temperature range"
        ));
    }

    #[test]
    fn rejects_wrong_reference_state_and_bad_metadata() {
        let mut pack = minimal_pack();
        pack.pack.reference_state.temperature_k = 300.0;
        pack.pack.reference_state.pressure_pa = 101_325.0;
        pack.pack.licence = String::new();
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "reference_state.temperature_k",
            "298.15"
        ));
        assert!(has_issue(&report, "reference_state.pressure_pa", "100000"));
        assert!(has_issue(&report, "pack.licence", "must not be empty"));
    }

    #[test]
    fn checks_uncertainty_and_temperature_range() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarHeatCapacity,
            Quantity {
                value: -1.0,
                unit: Unit::JoulePerMoleKelvin,
                uncertainty: Uncertainty::Expanded {
                    value: -1.0,
                    coverage_factor: 0.0,
                },
                temperature_range: TemperatureRange::Valid {
                    min_k: 400.0,
                    max_k: 300.0,
                },
                source: "test-source".to_owned(),
                accuracy: AccuracyLabel::Unknown,
                derivation: None,
                note: None,
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "value", "positive"));
        assert!(has_issue(&report, "uncertainty", "expanded uncertainty"));
        assert!(has_issue(
            &report,
            "uncertainty.coverage_factor",
            "coverage factor"
        ));
        assert!(has_issue(&report, "temperature_range", "min_k 400"));
    }

    #[test]
    fn uncertainty_range_must_contain_value() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                value: 5.0,
                unit: Unit::KilojoulePerMole,
                uncertainty: Uncertainty::Range { min: 0.0, max: 1.0 },
                ..quantity(5.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "uncertainty", "must contain the value"));
    }

    #[test]
    fn validates_element_symbols_and_dates() {
        let mut pack = minimal_pack();
        pack.sources[0].accessed = "28/12/2026".to_owned();
        pack.elements.push(ElementRecord {
            atomic_number: 11,
            symbol: "K".to_owned(),
            name: "Sodium".to_owned(),
            standard_atomic_weight: None,
            note: None,
        });
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "sources[0].accessed", "date"));
        assert!(has_issue(&report, "elements[0].symbol", "does not match"));
    }

    #[test]
    fn calendar_date_validation_handles_leap_years() {
        assert!(is_iso_date("2024-02-29"));
        assert!(is_iso_date("2000-02-29"));
        assert!(is_iso_date("2026-12-28"));
        assert!(!is_iso_date("2026-02-29"));
        assert!(!is_iso_date("1900-02-29"));
        assert!(!is_iso_date("2026-02-31"));
        assert!(!is_iso_date("2026-04-31"));
        assert!(!is_iso_date("2026-13-01"));
        assert!(!is_iso_date("2026-00-10"));
        assert!(!is_iso_date("2026-01-00"));
        assert!(!is_iso_date("2026-1-01"));
        assert!(!is_iso_date("0000-01-01"));
    }

    #[test]
    fn duplicate_element_records_are_rejected() {
        let mut pack = minimal_pack();
        for _ in 0..2 {
            pack.elements.push(ElementRecord {
                atomic_number: 1,
                symbol: "H".to_owned(),
                name: "Hydrogen".to_owned(),
                standard_atomic_weight: None,
                note: None,
            });
        }
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "elements[1].atomic_number", "duplicate"));
    }

    #[test]
    fn rejects_duplicate_ids_and_unknown_reaction_species() {
        let mut pack = minimal_pack();
        pack.species.push(species("dup", "H", 1));
        pack.species.push(species("dup", "H2", 0));
        pack.species.push(species("water", "H2O", 0));
        pack.reactions.push(ReactionRecord {
            id: "r".to_owned(),
            name: None,
            lhs: vec![StoichiometricTerm {
                species: "missing".to_owned(),
                coefficient: 1.0,
            }],
            rhs: vec![StoichiometricTerm {
                species: "water".to_owned(),
                coefficient: 1.0,
            }],
            source: "test-source".to_owned(),
            properties: BTreeMap::new(),
            note: None,
            metadata: None,
        });
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "species[1].id", "duplicate species id"));
        assert!(has_issue(
            &report,
            "reactions[0].lhs[0].species",
            "unknown species"
        ));
    }

    #[test]
    fn duplicate_species_id_with_invalid_first_formula_is_rejected() {
        let mut pack = minimal_pack();
        pack.species.push(species("dup", "Xx", 0));
        pack.species.push(species("dup", "H2O", 0));
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "species[0].formula", "invalid formula"));
        assert!(has_issue(&report, "species[1].id", "duplicate species id"));
    }

    #[test]
    fn synthetic_fixture_rejects_measured_accuracy() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                accuracy: AccuracyLabel::Measured,
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "accuracy",
            "must not be labelled measured"
        ));
    }

    #[test]
    fn imported_pack_requires_single_matching_source_and_provenance() {
        let mut pack = minimal_pack();
        pack.pack.origin = Origin::Imported;
        pack.pack.licence = "CC0-1.0".to_owned();
        let mut src = imported_source();
        src.upstream_version = None;
        src.dataset_id = None;
        src.url = None;
        pack.sources = vec![src];
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "upstream_version",
            "exact upstream version"
        ));
        assert!(has_issue(&report, "dataset_id", "dataset id"));
        assert!(has_issue(&report, "url", "URL"));

        let mut valid = minimal_pack();
        valid.pack.origin = Origin::Imported;
        valid.pack.licence = "CC0-1.0".to_owned();
        valid.sources = vec![imported_source()];
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: "imported-source".to_owned(),
                accuracy: AccuracyLabel::Measured,
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        valid.species.push(record);
        let report = validate_pack(&valid);
        assert!(report.is_ok(), "{report}");
    }

    #[test]
    fn imported_pack_rejects_relicensing_and_derivations() {
        let mut pack = minimal_pack();
        pack.pack.origin = Origin::Imported;
        pack.pack.licence = "GPL-3.0-or-later".to_owned();
        pack.sources = vec![imported_source()];
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: "imported-source".to_owned(),
                accuracy: AccuracyLabel::Calculated,
                derivation: Some(Derivation {
                    method: "synthetic".to_owned(),
                    reason: "synthetic".to_owned(),
                    inputs: vec![DerivationInput {
                        source: "imported-source".to_owned(),
                        description: "synthetic".to_owned(),
                        accuracy: AccuracyLabel::Calculated,
                    }],
                    original: None,
                }),
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "pack.licence", "must match"));
        assert!(has_issue(&report, "derivation", "as-imported values"));
    }

    #[test]
    fn generated_pack_requires_derivation_and_weakest_accuracy() {
        let mut pack = minimal_pack();
        pack.pack.origin = Origin::Generated;
        pack.pack.licence = "GPL-3.0-or-later".to_owned();
        pack.sources = vec![generated_source()];
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: "generated-source".to_owned(),
                accuracy: AccuracyLabel::Unknown,
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "accuracy",
            "must not have unknown accuracy"
        ));
        assert!(has_issue(&report, "derivation", "require a derivation"));
    }

    #[test]
    fn derived_accuracy_cannot_be_stronger_than_inputs() {
        let mut pack = minimal_pack();
        pack.pack.origin = Origin::Generated;
        pack.pack.licence = "GPL-3.0-or-later".to_owned();
        pack.sources = vec![generated_source()];
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: "generated-source".to_owned(),
                accuracy: AccuracyLabel::Measured,
                derivation: Some(Derivation {
                    method: "synthetic method".to_owned(),
                    reason: "synthetic test".to_owned(),
                    inputs: vec![DerivationInput {
                        source: "generated-source".to_owned(),
                        description: "synthetic input".to_owned(),
                        accuracy: AccuracyLabel::Estimated,
                    }],
                    original: None,
                }),
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "derivation",
            "stronger than weakest input"
        ));

        let mut weaker = minimal_pack();
        weaker.pack.origin = Origin::Generated;
        weaker.pack.licence = "GPL-3.0-or-later".to_owned();
        weaker.sources = vec![generated_source()];
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarGibbsEnergy,
            Quantity {
                source: "generated-source".to_owned(),
                accuracy: AccuracyLabel::Scripted,
                derivation: Some(Derivation {
                    method: "synthetic method".to_owned(),
                    reason: "synthetic test".to_owned(),
                    inputs: vec![DerivationInput {
                        source: "generated-source".to_owned(),
                        description: "synthetic input".to_owned(),
                        accuracy: AccuracyLabel::Estimated,
                    }],
                    original: None,
                }),
                ..quantity(0.0, Unit::KilojoulePerMole)
            },
        );
        weaker.species.push(record);
        let report = validate_pack(&weaker);
        assert!(report.is_ok(), "{report}");
    }

    #[test]
    fn derivation_of_imported_source_requires_original_value() {
        let build = |original: Option<OriginalValue>| {
            let mut pack = minimal_pack();
            pack.pack.origin = Origin::Generated;
            pack.pack.licence = "GPL-3.0-or-later".to_owned();
            pack.sources = vec![imported_source(), generated_source()];
            let mut record = species("h_plus", "H", 1);
            record.properties.insert(
                PropertyKind::StandardMolarGibbsEnergy,
                Quantity {
                    value: 0.0,
                    unit: Unit::KilojoulePerMole,
                    uncertainty: Uncertainty::NotStated,
                    temperature_range: TemperatureRange::Valid {
                        min_k: 273.15,
                        max_k: 373.15,
                    },
                    source: "imported-source".to_owned(),
                    accuracy: AccuracyLabel::Calculated,
                    derivation: Some(Derivation {
                        method: "unit conversion".to_owned(),
                        reason: "synthetic test".to_owned(),
                        inputs: vec![DerivationInput {
                            source: "imported-source".to_owned(),
                            description: "synthetic input".to_owned(),
                            accuracy: AccuracyLabel::Calculated,
                        }],
                        original,
                    }),
                    note: None,
                },
            );
            pack.species.push(record);
            pack
        };
        let missing = validate_pack(&build(None));
        assert!(has_issue(
            &missing,
            "derivation.original",
            "retain the original value"
        ));
        let present = validate_pack(&build(Some(OriginalValue {
            value: 0.0,
            unit: Unit::JoulePerMole,
            source: "imported-source".to_owned(),
            note: None,
        })));
        assert!(present.is_ok(), "{present}");
    }

    #[test]
    fn branching_ratio_percent_and_log_units_are_checked() {
        let mut pack = minimal_pack();
        let mut record = species("branch", "H", 0);
        record.properties.insert(
            PropertyKind::BranchingRatio,
            Quantity {
                value: 50.0,
                unit: Unit::Percent,
                temperature_range: TemperatureRange::NotApplicable {
                    reason: "synthetic".to_owned(),
                },
                ..quantity(50.0, Unit::Percent)
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(report.is_ok(), "{report}");

        let mut too_large = minimal_pack();
        let mut record = species("branch", "H", 0);
        record.properties.insert(
            PropertyKind::BranchingRatio,
            Quantity {
                value: 101.0,
                unit: Unit::Percent,
                temperature_range: TemperatureRange::NotApplicable {
                    reason: "synthetic".to_owned(),
                },
                ..quantity(101.0, Unit::Percent)
            },
        );
        too_large.species.push(record);
        let report = validate_pack(&too_large);
        assert!(has_issue(&report, "value", "between 0 and 1"));

        let mut bad_log_unit = minimal_pack();
        let mut record = species("acid", "H", 0);
        record.properties.insert(
            PropertyKind::Log10AcidDissociationConstant,
            Quantity {
                value: 0.5,
                unit: Unit::Percent,
                ..quantity(0.5, Unit::Percent)
            },
        );
        bad_log_unit.species.push(record);
        let report = validate_pack(&bad_log_unit);
        assert!(has_issue(&report, "unit", "use `1`"));
    }

    #[test]
    fn property_kinds_are_restricted_by_record_type() {
        let mut pack = minimal_pack();
        let mut acid = species("acid", "H", 0);
        acid.properties.insert(
            PropertyKind::Log10EquilibriumConstant,
            Quantity {
                value: 0.0,
                unit: Unit::Dimensionless,
                ..quantity(0.0, Unit::Dimensionless)
            },
        );
        pack.species.push(acid);
        pack.species.push(species("water", "H2O", 0));
        pack.reactions.push(ReactionRecord {
            id: "r".to_owned(),
            name: None,
            lhs: vec![StoichiometricTerm {
                species: "acid".to_owned(),
                coefficient: 1.0,
            }],
            rhs: vec![StoichiometricTerm {
                species: "water".to_owned(),
                coefficient: 1.0,
            }],
            source: "test-source".to_owned(),
            properties: BTreeMap::from([(
                PropertyKind::MolarMass,
                quantity(18.0, Unit::GramPerMole),
            )]),
            note: None,
            metadata: None,
        });
        let report = validate_pack(&pack);
        assert!(has_issue(
            &report,
            "properties.log10_equilibrium_constant",
            "not allowed on species"
        ));
        assert!(has_issue(
            &report,
            "properties.molar_mass",
            "not allowed on reaction"
        ));
    }

    #[test]
    fn reaction_balance_overflow_and_duplicate_terms_are_rejected() {
        let mut pack = minimal_pack();
        pack.species.push(species("hydrogen", "H2", 0));
        pack.species.push(species("water", "H2O", 0));
        pack.reactions.push(ReactionRecord {
            id: "overflow".to_owned(),
            name: None,
            lhs: vec![StoichiometricTerm {
                species: "hydrogen".to_owned(),
                coefficient: f64::MAX,
            }],
            rhs: vec![StoichiometricTerm {
                species: "water".to_owned(),
                coefficient: 1.0,
            }],
            source: "test-source".to_owned(),
            properties: BTreeMap::new(),
            note: None,
            metadata: None,
        });
        pack.species.push(species("h2", "H2", 0));
        pack.reactions.push(ReactionRecord {
            id: "duplicate".to_owned(),
            name: None,
            lhs: vec![
                StoichiometricTerm {
                    species: "h2".to_owned(),
                    coefficient: 1.0,
                },
                StoichiometricTerm {
                    species: "h2".to_owned(),
                    coefficient: 1.0,
                },
            ],
            rhs: vec![StoichiometricTerm {
                species: "h2".to_owned(),
                coefficient: 2.0,
            }],
            source: "test-source".to_owned(),
            properties: BTreeMap::new(),
            note: None,
            metadata: None,
        });
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "reactions[0]", "not finite"));
        assert!(has_issue(&report, "reactions[1].lhs", "duplicate species"));
    }

    #[test]
    fn model_records_require_generated_pack_and_transformation() {
        let model = SourceModelRecord::PhreeqcMasterSpecies {
            source: "imported-source".to_owned(),
            source_line: 9,
            accuracy: AccuracyLabel::Unknown,
            section: crate::models::PhreeqcMasterSection::Solution,
            element: "H".to_owned(),
            species: "H+".to_owned(),
            alkalinity: Some(-1.0),
            gfw_formula: Some("H".to_owned()),
            gfw: Some(1.008),
        };
        let mut pack = minimal_pack();
        pack.source_models.push(model.clone());
        let report = validate_pack(&pack);
        assert!(has_issue(&report, "source_models", "generated pack origin"));
        assert!(has_issue(
            &report,
            "transformations",
            "at least one transformation"
        ));

        pack.pack.origin = Origin::Generated;
        pack.pack.licence = "GPL-3.0-or-later".to_owned();
        pack.sources = vec![imported_source()];
        pack.transformations
            .push(crate::models::TransformationRecord {
                source: "imported-source".to_owned(),
                input_file: "phreeqc.dat".to_owned(),
                input_sha256: "a".repeat(64),
                method: "synthetic parser test".to_owned(),
                reason: "synthetic validation test".to_owned(),
                original_retained: true,
            });
        let report = validate_pack(&pack);
        assert!(report.is_ok(), "{report}");

        let mut bad = pack.clone();
        bad.transformations[0].input_file = "../outside.dat".to_owned();
        bad.transformations[0].input_sha256 = "XYZ".to_owned();
        bad.transformations[0].original_retained = false;
        let report = validate_pack(&bad);
        assert!(has_issue(
            &report,
            "transformations[0].input_file",
            "relative"
        ));
        assert!(has_issue(
            &report,
            "transformations[0].input_sha256",
            "64 lowercase"
        ));
        assert!(has_issue(
            &report,
            "transformations[0].original_retained",
            "retained"
        ));
    }
}
