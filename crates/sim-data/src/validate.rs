//! Validation for DamaLab data packs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::formula::{Formula, element_symbol};
use crate::schema::{
    DataPack, ElementRecord, PropertyKind, Quantity, REFERENCE_PRESSURE_PA,
    REFERENCE_TEMPERATURE_K, ReactionRecord, SUPPORTED_SCHEMA_VERSION, Source, SpeciesRecord,
    StoichiometricTerm, TemperatureRange, Uncertainty,
};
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

/// Result of validating a data pack.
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
    };
    validator.validate(pack);
    validator.report
}

struct Validator {
    report: ValidationReport,
}

#[derive(Debug, Clone)]
struct SpeciesInfo {
    formula: Formula,
    charge: i32,
}

impl Validator {
    fn validate(&mut self, pack: &DataPack) {
        if pack.schema_version != SUPPORTED_SCHEMA_VERSION {
            self.report.push(
                "schema_version",
                format!(
                    "unsupported schema version {}; expected {}",
                    pack.schema_version, SUPPORTED_SCHEMA_VERSION
                ),
            );
        }
        self.validate_metadata(pack);
        let sources = self.validate_sources(&pack.sources);
        for (index, element) in pack.elements.iter().enumerate() {
            self.validate_element(index, element, &sources);
        }
        let species = self.validate_species(&pack.species, &sources);
        self.validate_reactions(&pack.reactions, &sources, &species);
    }

    fn validate_metadata(&mut self, pack: &DataPack) {
        let meta = &pack.pack;
        require_non_empty(&mut self.report, "pack.id", &meta.id);
        if !meta.id.is_empty()
            && !meta
                .id
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        {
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

    fn validate_sources(&mut self, sources: &[Source]) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        for (index, source) in sources.iter().enumerate() {
            let path = format!("sources[{index}]");
            let id = source.id.trim();
            if id.is_empty() {
                self.report
                    .push(format!("{path}.id"), "source id is required");
            } else if !ids.insert(source.id.clone()) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate source id `{}`", source.id),
                );
            }
            require_non_empty(&mut self.report, format!("{path}.title"), &source.title);
            require_non_empty(&mut self.report, format!("{path}.version"), &source.version);
            require_non_empty(&mut self.report, format!("{path}.licence"), &source.licence);
            require_non_empty(
                &mut self.report,
                format!("{path}.accessed"),
                &source.accessed,
            );
            if !source.accessed.trim().is_empty() && !is_iso_date(&source.accessed) {
                self.report.push(
                    format!("{path}.accessed"),
                    "accessed date must be in YYYY-MM-DD format",
                );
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
        }
        ids
    }

    fn validate_element(
        &mut self,
        index: usize,
        element: &ElementRecord,
        sources: &BTreeSet<String>,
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
        sources: &BTreeSet<String>,
    ) -> BTreeMap<String, SpeciesInfo> {
        let mut by_id = BTreeMap::new();
        for (index, record) in species.iter().enumerate() {
            let path = format!("species[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &record.id);
            require_non_empty(&mut self.report, format!("{path}.name"), &record.name);
            if !record.id.is_empty() && by_id.contains_key(&record.id) {
                self.report.push(
                    format!("{path}.id"),
                    format!("duplicate species id `{}`", record.id),
                );
            }
            match Formula::parse(&record.formula) {
                Ok(formula) => {
                    if record.id.is_empty() {
                        // Still validate properties below; record cannot be looked up.
                    } else if !by_id.contains_key(&record.id) {
                        by_id.insert(
                            record.id.clone(),
                            SpeciesInfo {
                                formula,
                                charge: record.charge,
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
                self.validate_quantity(
                    format!("{path}.properties.{}", kind.as_str()),
                    Some(*kind),
                    quantity,
                    sources,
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
        by_id
    }

    fn validate_reactions(
        &mut self,
        reactions: &[ReactionRecord],
        sources: &BTreeSet<String>,
        species: &BTreeMap<String, SpeciesInfo>,
    ) {
        let mut seen = BTreeSet::new();
        for (index, reaction) in reactions.iter().enumerate() {
            let path = format!("reactions[{index}]");
            require_non_empty(&mut self.report, format!("{path}.id"), &reaction.id);
            if !reaction.id.is_empty() && !seen.insert(reaction.id.clone()) {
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
                self.validate_quantity(
                    format!("{path}.properties.{}", kind.as_str()),
                    Some(*kind),
                    quantity,
                    sources,
                );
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
            let Some(info) = species.get(&term.species) else {
                self.report.push(
                    format!("{term_path}.species"),
                    format!("unknown species `{}`", term.species),
                );
                valid = false;
                continue;
            };
            for (number, count) in info.formula.iter() {
                *atoms.entry(number).or_insert(0.0) += f64::from(count) * term.coefficient;
            }
            *charge += f64::from(info.charge) * term.coefficient;
        }
        valid
    }

    fn validate_quantity(
        &mut self,
        path: impl Into<String>,
        kind: Option<PropertyKind>,
        quantity: &Quantity,
        sources: &BTreeSet<String>,
    ) {
        let path = path.into();
        self.check_source(format!("{path}.source"), &quantity.source, sources);
        if !quantity.value.is_finite() {
            self.report.push(
                format!("{path}.value"),
                format!("value must be finite, got {}", quantity.value),
            );
        }
        if let Some(kind) = kind {
            let expected = kind.expected_dimension();
            let actual = quantity.unit.dimension();
            if actual != expected {
                self.report.push(
                    format!("{path}.unit"),
                    format!(
                        "unit `{}` has dimension {actual:?}, but property {kind:?} requires {expected:?}",
                        quantity.unit.symbol()
                    ),
                );
            }
            self.validate_value_for_kind(&path, kind, quantity.value);
            if kind.is_standard_thermodynamic() {
                self.require_reference_temperature(&path, &quantity.temperature_range);
            }
        }
        self.validate_uncertainty(format!("{path}.uncertainty"), &quantity.uncertainty);
        self.validate_temperature_range(
            format!("{path}.temperature_range"),
            &quantity.temperature_range,
        );
        if let Some(note) = &quantity.note
            && note.trim().is_empty()
        {
            self.report.push(
                format!("{path}.note"),
                "note must not be empty when present",
            );
        }
    }

    fn validate_value_for_kind(&mut self, path: &str, kind: PropertyKind, value: f64) {
        if !value.is_finite() {
            return; // Reported by the caller.
        }
        let problem = match kind {
            PropertyKind::MolarMass
            | PropertyKind::StandardAtomicWeight
            | PropertyKind::Density
            | PropertyKind::StandardMolarHeatCapacity
            | PropertyKind::HalfLife
            | PropertyKind::DecayConstant
                if value <= 0.0 =>
            {
                Some("value must be positive")
            }
            PropertyKind::Solubility | PropertyKind::DecayEnergy if value < 0.0 => {
                Some("value must not be negative")
            }
            PropertyKind::BranchingRatio if !(0.0..=1.0).contains(&value) => {
                Some("branching ratio must be between 0 and 1")
            }
            _ => None,
        };
        if let Some(message) = problem {
            self.report.push(format!("{path}.value"), message);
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

    fn validate_uncertainty(&mut self, path: String, uncertainty: &Uncertainty) {
        match uncertainty {
            Uncertainty::NotStated => {}
            Uncertainty::Standard { value } => {
                if !value.is_finite() || *value < 0.0 {
                    self.report.push(
                        path,
                        format!(
                            "standard uncertainty must be finite and non-negative, got {value}"
                        ),
                    );
                }
            }
            Uncertainty::Expanded {
                value,
                coverage_factor,
            } => {
                if !value.is_finite() || *value < 0.0 {
                    self.report.push(
                        path.clone(),
                        format!(
                            "expanded uncertainty must be finite and non-negative, got {value}"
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

    fn check_source(&mut self, path: impl Into<String>, source: &str, sources: &BTreeSet<String>) {
        if source.trim().is_empty() {
            self.report
                .push(path, "missing provenance: source reference is empty");
        } else if !sources.contains(source) {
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

fn is_iso_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let digits = [0, 1, 2, 3, 5, 6, 8, 9];
    if !digits.iter().all(|&index| bytes[index].is_ascii_digit()) {
        return false;
    }
    let month = (bytes[5] - b'0') * 10 + (bytes[6] - b'0');
    let day = (bytes[8] - b'0') * 10 + (bytes[9] - b'0');
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::schema::{PackMetadata, Phase, ReferenceState, SpeciesRecord};
    use crate::units::Unit;

    fn source() -> Source {
        Source {
            id: "test-source".to_owned(),
            title: "Synthetic unit-test fixture (not scientific data)".to_owned(),
            version: "0".to_owned(),
            licence: "CC0-1.0".to_owned(),
            accessed: "2026-12-28".to_owned(),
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
            },
            sources: vec![source()],
            elements: Vec::new(),
            species: Vec::new(),
            reactions: Vec::new(),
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
        }
    }

    #[test]
    fn minimal_metadata_pack_is_valid() {
        let report = validate_pack(&minimal_pack());
        assert!(report.is_ok(), "{report}");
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
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("missing provenance"))
        );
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
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("provenance"))
        );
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
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("dimension"))
        );
    }

    #[test]
    fn unknown_unit_fails_deserialization() {
        let text = r#"
schema_version = 1

[pack]
id = "test"
name = "Synthetic test"
version = "0"
licence = "CC0-1.0"
[pack.reference_state]
temperature_k = 298.15
pressure_pa = 100000.0

[[sources]]
id = "test-source"
title = "Synthetic fixture"
version = "0"
licence = "CC0-1.0"
accessed = "2026-12-28"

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
        });
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("unbalanced element"))
        );
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("unbalanced charge"))
        );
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
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("298.15 K"))
        );
    }

    #[test]
    fn rejects_wrong_reference_state_and_bad_metadata() {
        let mut pack = minimal_pack();
        pack.pack.reference_state.temperature_k = 300.0;
        pack.pack.reference_state.pressure_pa = 101_325.0;
        pack.pack.licence = String::new();
        let report = validate_pack(&pack);
        assert!(!report.is_ok());
        assert!(report.issues().len() >= 3);
    }

    #[test]
    fn checks_uncertainty_and_temperature_range() {
        let mut pack = minimal_pack();
        let mut record = species("h_plus", "H", 1);
        record.properties.insert(
            PropertyKind::StandardMolarHeatCapacity,
            Quantity {
                value: 0.0,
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
                note: None,
            },
        );
        pack.species.push(record);
        let report = validate_pack(&pack);
        assert!(report.issues().len() >= 4, "{report}");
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
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.path == "sources[0].accessed")
        );
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.path == "elements[0].symbol")
        );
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
        });
        let report = validate_pack(&pack);
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("duplicate species id"))
        );
        assert!(
            report
                .issues()
                .iter()
                .any(|issue| issue.message.contains("unknown species"))
        );
    }
}
