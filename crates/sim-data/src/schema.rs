//! Versioned data-pack schema for DamaLab.
//!
//! Every numeric value is stored as a [`Quantity`] carrying its unit,
//! uncertainty (or an explicit `not_stated`), valid temperature range,
//! accuracy label, and a reference to an entry in [`DataPack::sources`].
//!
//! Schema version 2 adds explicit origin separation (synthetic fixture,
//! imported data, or generated data), accuracy labels, derivation records,
//! and the provenance fields required before any third-party dataset may be
//! imported.
//!
//! Formulas in [`SpeciesRecord::formula`] contain element symbols and counts
//! only; ionic charge is stored separately in [`SpeciesRecord::charge`].

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::{SourceModelRecord, TransformationRecord};
use crate::units::{Dimension, Unit};

/// Current data-pack schema version understood by this crate.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 13;

/// Older data-pack schema versions still accepted and upgraded in memory.
pub const LEGACY_SUPPORTED_SCHEMA_VERSIONS: &[u32] = &[11, 12];

/// Standard-state temperature fixed by the specification, in kelvin.
pub const REFERENCE_TEMPERATURE_K: f64 = sim_core::units::STANDARD_TEMPERATURE_K;

/// Standard-state pressure fixed by the specification, in pascal (1 bar).
pub const REFERENCE_PRESSURE_PA: f64 = sim_core::units::STANDARD_PRESSURE_PA;

/// A complete data pack as stored in a versioned TOML or JSON file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataPack {
    /// Schema version; current is [`SUPPORTED_SCHEMA_VERSION`]; legacy v11
    /// and v12 are accepted and upgraded in memory.
    pub schema_version: u32,
    /// Pack identity, version, licence, origin, and reference state.
    pub pack: PackMetadata,
    /// Sources referenced by quantities and reactions.
    pub sources: Vec<Source>,
    /// Element records, if included in the pack.
    #[serde(default)]
    pub elements: Vec<ElementRecord>,
    /// Chemical species records.
    #[serde(default)]
    pub species: Vec<SpeciesRecord>,
    /// Balanced reactions with optional sourced properties.
    #[serde(default)]
    pub reactions: Vec<ReactionRecord>,
    /// Source-faithful model records converted from imported datasets.
    #[serde(default)]
    pub source_models: Vec<SourceModelRecord>,
    /// Conversion records linking generated packs to unmodified imported
    /// files.
    #[serde(default)]
    pub transformations: Vec<TransformationRecord>,
    /// Optional solver-ready aqueous equilibrium model (schema v5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equilibrium: Option<EquilibriumModel>,
    /// Optional solver-ready kinetics model (schema v8).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinetics: Option<KineticsModel>,
    /// Optional solver-ready ideal gas / pure condensed equilibrium model
    /// (schema v10, derived from NASA CEA or similar data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gas_equilibrium: Option<GasEquilibriumModel>,
    /// Optional provenance of an automatically generated model slice
    /// (schema v10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_selection: Option<ModelSelectionRecord>,
}

/// Where the contents of a pack or source came from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Test-only placeholder values; never production scientific data.
    SyntheticFixture,
    /// Data imported from an approved, dataset-checked upstream source.
    Imported,
    /// Data generated or calculated by DamaLab from declared inputs.
    Generated,
}

/// Accuracy label attached to a value.
///
/// Ordered from strongest (`measured`) to weakest (`unknown`). Derived values
/// must not be labelled stronger than their weakest input.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AccuracyLabel {
    /// Experimental value used directly.
    Measured,
    /// Model applied to sourced data within its valid range.
    Calculated,
    /// Predicted data, or model outside its valid range.
    Estimated,
    /// From an add-on rule.
    Scripted,
    /// Not enough data.
    Unknown,
}

impl AccuracyLabel {
    /// Convert to the shared `sim-core` label.
    #[must_use]
    pub const fn to_core(self) -> sim_core::AccuracyLabel {
        match self {
            Self::Measured => sim_core::AccuracyLabel::Measured,
            Self::Calculated => sim_core::AccuracyLabel::Calculated,
            Self::Estimated => sim_core::AccuracyLabel::Estimated,
            Self::Scripted => sim_core::AccuracyLabel::Scripted,
            Self::Unknown => sim_core::AccuracyLabel::Unknown,
        }
    }

    /// Convert from the shared `sim-core` label.
    #[must_use]
    pub const fn from_core(label: sim_core::AccuracyLabel) -> Self {
        match label {
            sim_core::AccuracyLabel::Measured => Self::Measured,
            sim_core::AccuracyLabel::Calculated => Self::Calculated,
            sim_core::AccuracyLabel::Estimated => Self::Estimated,
            sim_core::AccuracyLabel::Scripted => Self::Scripted,
            sim_core::AccuracyLabel::Unknown => Self::Unknown,
        }
    }

    /// Stable `snake_case` name used in data files and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.to_core().as_str()
    }

    /// Return the weaker (less certain) of two labels.
    #[must_use]
    pub const fn weakest(self, other: Self) -> Self {
        Self::from_core(self.to_core().weakest(other.to_core()))
    }
}

impl From<sim_core::AccuracyLabel> for AccuracyLabel {
    fn from(label: sim_core::AccuracyLabel) -> Self {
        Self::from_core(label)
    }
}

impl From<AccuracyLabel> for sim_core::AccuracyLabel {
    fn from(label: AccuracyLabel) -> Self {
        label.to_core()
    }
}

/// Metadata describing a data pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PackMetadata {
    /// Stable pack identifier (for example `core-aqueous`).
    pub id: String,
    /// Human-readable pack name.
    pub name: String,
    /// Pack version string.
    pub version: String,
    /// Licence of the pack contents (SPDX expression or licence name).
    ///
    /// For an imported pack this must equal the single imported source licence;
    /// imported data is never relicensed as GPL. For generated packs this
    /// describes DamaLab authorship while sources keep their own licences.
    pub licence: String,
    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,
    /// Standard-state reference conditions for values in this pack.
    pub reference_state: ReferenceState,
    /// Origin class of the pack contents.
    pub origin: Origin,
}

/// Standard-state reference conditions fixed by DamaLab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceState {
    /// Temperature in kelvin; must be 298.15 K.
    pub temperature_k: f64,
    /// Pressure in pascal; must be 100 000 Pa (1 bar).
    pub pressure_pa: f64,
}

/// A source of data. Quantities refer to sources by `id`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// Identifier referenced by quantities and reactions.
    pub id: String,
    /// Title of the source.
    pub title: String,
    /// Version, release, or edition of the source.
    pub version: String,
    /// Licence of the source, as stated by the source or the audit.
    pub licence: String,
    /// Date accessed in ISO 8601 `YYYY-MM-DD` form.
    pub accessed: String,
    /// Origin class of the source.
    pub origin: Origin,
    /// Scientific reference or citation for the source.
    ///
    /// Synthetic sources must state explicitly that they are test fixtures and
    /// not scientific data.
    pub reference: String,
    /// Required attribution or acknowledgement text.
    pub attribution: String,
    /// Exact upstream release/tag/commit/snapshot for imported sources.
    #[serde(default)]
    pub upstream_version: Option<String>,
    /// Stable dataset-check identifier linking an imported source to its
    /// import record.
    #[serde(default)]
    pub dataset_id: Option<String>,
    /// Optional URL for the source; required for imported sources.
    #[serde(default)]
    pub url: Option<String>,
    /// Optional audit notes or attribution requirements.
    #[serde(default)]
    pub notes: Option<String>,
}

/// A numeric value with unit, uncertainty, validity range, accuracy, and
/// provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Quantity {
    /// Numeric value in the given unit.
    pub value: f64,
    /// Unit symbol; parsed strictly against [`Unit`].
    pub unit: Unit,
    /// Uncertainty of the value, or an explicit `not_stated`.
    pub uncertainty: Uncertainty,
    /// Temperature range over which the value is valid.
    pub temperature_range: TemperatureRange,
    /// Identifier of the [`Source`] that supplied this value.
    pub source: String,
    /// Accuracy label for this value.
    pub accuracy: AccuracyLabel,
    /// Derivation record for generated/calculated or explicitly transformed
    /// values.
    #[serde(default)]
    pub derivation: Option<Derivation>,
    /// Optional note specific to this value.
    #[serde(default)]
    pub note: Option<String>,
}

impl Quantity {
    /// Numeric value converted to SI base units, or `None` if the source
    /// value is non-finite or the conversion overflows.
    #[must_use]
    pub fn to_si(&self) -> Option<f64> {
        if !self.value.is_finite() {
            return None;
        }
        let value = self.unit.to_si(self.value);
        value.is_finite().then_some(value)
    }
}

/// Record describing how a value was derived or transformed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Derivation {
    /// Method or model applied (non-empty).
    pub method: String,
    /// Why the derivation or transformation was performed (non-empty).
    pub reason: String,
    /// Inputs used by the derivation (non-empty).
    pub inputs: Vec<DerivationInput>,
    /// Original source value retained when a stored value was transformed,
    /// normalized, or rounded.
    #[serde(default)]
    pub original: Option<OriginalValue>,
}

/// One declared input to a derivation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DerivationInput {
    /// Declared source identifier for the input.
    pub source: String,
    /// Description of the input quantity or assumption.
    pub description: String,
    /// Accuracy label of the input.
    pub accuracy: AccuracyLabel,
}

/// Original value retained alongside a transformed or normalized value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OriginalValue {
    /// Original numeric value in its original unit.
    pub value: f64,
    /// Original unit symbol.
    pub unit: Unit,
    /// Identifier of the [`Source`] that supplied the original value.
    pub source: String,
    /// Optional note about the original value.
    #[serde(default)]
    pub note: Option<String>,
}

/// Uncertainty of a numeric value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Uncertainty {
    /// The source states no uncertainty.
    NotStated,
    /// Standard uncertainty in the same unit as the value.
    Standard {
        /// Standard uncertainty (non-negative, same unit as the value).
        value: f64,
    },
    /// Expanded uncertainty in the same unit as the value.
    Expanded {
        /// Expanded uncertainty (non-negative, same unit as the value).
        value: f64,
        /// Coverage factor `k` (positive).
        coverage_factor: f64,
    },
    /// An interval containing the value, in the same unit as the value.
    Range {
        /// Lower bound.
        min: f64,
        /// Upper bound.
        max: f64,
    },
}

/// Temperature range over which a value is valid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TemperatureRange {
    /// Valid between absolute temperatures `min_k` and `max_k`, inclusive.
    Valid {
        /// Lower bound in kelvin.
        min_k: f64,
        /// Upper bound in kelvin.
        max_k: f64,
    },
    /// Temperature dependence is not applicable; a reason must be given.
    NotApplicable {
        /// Why temperature does not apply (must not be empty).
        reason: String,
    },
}

/// Named physical property stored on a species, element, or reaction.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PropertyKind {
    /// Standard molar Gibbs energy (formation or reaction).
    StandardMolarGibbsEnergy,
    /// Standard molar enthalpy (formation or reaction).
    StandardMolarEnthalpy,
    /// Standard molar entropy.
    StandardMolarEntropy,
    /// Standard molar heat capacity.
    StandardMolarHeatCapacity,
    /// Molar mass.
    MolarMass,
    /// Standard atomic weight.
    StandardAtomicWeight,
    /// Mass density.
    Density,
    /// Base-10 logarithm of an equilibrium constant for the reaction as
    /// written left-to-right.
    Log10EquilibriumConstant,
    /// Base-10 logarithm of an acid dissociation constant (`log10 Ka`, not
    /// `pKa = -log10 Ka`).
    Log10AcidDissociationConstant,
    /// Solubility expressed as amount per mass of solvent.
    Solubility,
    /// Half-life.
    HalfLife,
    /// First-order decay constant.
    DecayConstant,
    /// Energy released per decay.
    DecayEnergy,
    /// Branching ratio (dimensionless fraction between 0 and 1).
    BranchingRatio,
}

impl PropertyKind {
    /// Snake-case name used in data files and error paths.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StandardMolarGibbsEnergy => "standard_molar_gibbs_energy",
            Self::StandardMolarEnthalpy => "standard_molar_enthalpy",
            Self::StandardMolarEntropy => "standard_molar_entropy",
            Self::StandardMolarHeatCapacity => "standard_molar_heat_capacity",
            Self::MolarMass => "molar_mass",
            Self::StandardAtomicWeight => "standard_atomic_weight",
            Self::Density => "density",
            Self::Log10EquilibriumConstant => "log10_equilibrium_constant",
            Self::Log10AcidDissociationConstant => "log10_acid_dissociation_constant",
            Self::Solubility => "solubility",
            Self::HalfLife => "half_life",
            Self::DecayConstant => "decay_constant",
            Self::DecayEnergy => "decay_energy",
            Self::BranchingRatio => "branching_ratio",
        }
    }

    /// Physical dimension required for this property.
    #[must_use]
    pub const fn expected_dimension(self) -> Dimension {
        match self {
            Self::StandardMolarGibbsEnergy | Self::StandardMolarEnthalpy => {
                Dimension::EnergyPerAmount
            }
            Self::StandardMolarEntropy | Self::StandardMolarHeatCapacity => {
                Dimension::EnergyPerAmountPerTemperature
            }
            Self::MolarMass | Self::StandardAtomicWeight => Dimension::MassPerAmount,
            Self::Density => Dimension::MassPerVolume,
            Self::Log10EquilibriumConstant
            | Self::Log10AcidDissociationConstant
            | Self::BranchingRatio => Dimension::Dimensionless,
            Self::Solubility => Dimension::AmountPerMass,
            Self::HalfLife => Dimension::Time,
            Self::DecayConstant => Dimension::Frequency,
            Self::DecayEnergy => Dimension::Energy,
        }
    }

    /// Whether this property is a standard-state thermodynamic property that
    /// must carry a valid temperature range containing 298.15 K.
    #[must_use]
    pub const fn is_standard_thermodynamic(self) -> bool {
        matches!(
            self,
            Self::StandardMolarGibbsEnergy
                | Self::StandardMolarEnthalpy
                | Self::StandardMolarEntropy
                | Self::StandardMolarHeatCapacity
                | Self::Log10EquilibriumConstant
                | Self::Log10AcidDissociationConstant
        )
    }

    /// Whether this property kind is allowed on a species record.
    #[must_use]
    pub const fn allowed_on_species(self) -> bool {
        !matches!(
            self,
            Self::Log10EquilibriumConstant | Self::StandardAtomicWeight
        )
    }

    /// Whether this property kind is allowed on a reaction record.
    #[must_use]
    pub const fn allowed_on_reaction(self) -> bool {
        matches!(
            self,
            Self::StandardMolarGibbsEnergy
                | Self::StandardMolarEnthalpy
                | Self::StandardMolarEntropy
                | Self::StandardMolarHeatCapacity
                | Self::Log10EquilibriumConstant
        )
    }
}

/// Chemical element record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ElementRecord {
    /// Atomic number (1–118).
    pub atomic_number: u8,
    /// IUPAC element symbol (for example `Na`).
    pub symbol: String,
    /// English element name.
    pub name: String,
    /// Optional standard atomic weight (dimension mass per amount).
    #[serde(default)]
    pub standard_atomic_weight: Option<Quantity>,
    /// Optional note.
    #[serde(default)]
    pub note: Option<String>,
}

/// Phase of a chemical species.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Aqueous solution species.
    Aqueous,
    /// Gas phase species.
    Gas,
    /// Pure liquid.
    Liquid,
    /// Solid (including minerals and precipitates).
    Solid,
}

/// Kind of molecular structure reference stored on a species (schema v12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StructureKindRecord {
    /// SMILES string.
    Smiles,
    /// InChI string.
    Inchi,
    /// XYZ geometry reference.
    XyzReference,
    /// External molecular-identifier reference.
    ExternalReference,
}

/// Optional molecular structure reference on a species record (schema v12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpeciesStructureRecord {
    /// Structure representation kind.
    pub kind: StructureKindRecord,
    /// Non-empty structure string or reference.
    pub value: String,
    /// Optional declared source identifier for the structure reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Chemical species record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpeciesRecord {
    /// Stable species identifier.
    pub id: String,
    /// Human-readable species name.
    pub name: String,
    /// Element composition formula without charge, for example `SO4`.
    pub formula: String,
    /// Ionic charge in units of the elementary charge.
    pub charge: i32,
    /// Phase of the species.
    pub phase: Phase,
    /// Sourced properties keyed by property kind.
    #[serde(default)]
    pub properties: BTreeMap<PropertyKind, Quantity>,
    /// Optional molecular structure reference (schema v12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<SpeciesStructureRecord>,
    /// Optional note.
    #[serde(default)]
    pub note: Option<String>,
}

/// A numeric parameter in a solver-ready model.
///
/// Unlike [`Quantity`], this type permits `accuracy = unknown` so curated
/// records can honestly inherit an upstream source that does not state a
/// per-record accuracy label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumValue {
    /// Numeric value in the given unit.
    pub value: f64,
    /// Unit symbol; parsed strictly against [`Unit`].
    pub unit: Unit,
    /// Uncertainty of the value, or an explicit `not_stated`.
    pub uncertainty: Uncertainty,
    /// Valid temperature range for the value.
    pub temperature_range: TemperatureRange,
    /// Identifier of the declared source.
    pub source: String,
    /// Accuracy label; `unknown` is allowed for source-faithful curated data.
    pub accuracy: AccuracyLabel,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Solver-readable temperature model for a reaction's `log10 K`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Log10KModelRecord {
    /// Constant `log10 K` (dimensionless).
    Constant {
        /// Value of `log10 K`.
        log10_k: f64,
    },
    /// Constant-enthalpy van't Hoff extrapolation from 298.15 K.
    VanTHoff {
        /// `log10 K` at 298.15 K.
        log10_k_298: f64,
        /// Reaction enthalpy in J/mol (constant with temperature).
        delta_h_j_per_mol: f64,
    },
    /// PHREEQC analytical expression
    /// `A1 + A2*T + A3/T + A4*log10(T) + A5/T^2 + A6*T^2` with `T` in K.
    Analytical {
        /// Coefficients `A1..An` in source order (1 to 6 values).
        coefficients: Vec<f64>,
    },
    /// NASA CEA / NASA-9 piecewise polynomial standard Gibbs function for a
    /// reaction. Each interval stores the net stoichiometric combination of
    /// the nine NASA coefficients (product positive) and evaluates
    /// `log10 K = -Delta(G/RT)/ln(10)`.
    NasaPolynomial {
        /// Temperature intervals in ascending order.
        intervals: Vec<Log10KNasaInterval>,
    },
}

/// One piecewise NASA-polynomial interval for a reaction logK model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Log10KNasaInterval {
    /// Inclusive lower valid temperature in kelvin.
    pub temperature_low_k: f64,
    /// Inclusive upper valid temperature in kelvin.
    pub temperature_high_k: f64,
    /// Net reaction NASA coefficients in source order (a1..a7, b1, b2).
    pub coefficients: Vec<f64>,
}

impl Log10KModelRecord {
    /// Validate coefficient count and finiteness.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Constant { log10_k } => {
                if log10_k.is_finite() {
                    Ok(())
                } else {
                    Err("constant log10_k must be finite".to_owned())
                }
            }
            Self::VanTHoff {
                log10_k_298,
                delta_h_j_per_mol,
            } => {
                if log10_k_298.is_finite() && delta_h_j_per_mol.is_finite() {
                    Ok(())
                } else {
                    Err("van't Hoff log10_k_298 and delta_h_j_per_mol must be finite".to_owned())
                }
            }
            Self::Analytical { coefficients } => {
                if coefficients.is_empty() || coefficients.len() > 6 {
                    return Err(format!(
                        "analytical log10 K model requires 1 to 6 coefficients, got {}",
                        coefficients.len()
                    ));
                }
                if coefficients.iter().any(|value| !value.is_finite()) {
                    return Err("analytical log10 K coefficients must be finite".to_owned());
                }
                Ok(())
            }
            Self::NasaPolynomial { intervals } => {
                if intervals.is_empty() {
                    return Err(
                        "NASA polynomial log10 K model requires at least one interval".to_owned(),
                    );
                }
                let mut previous_high: Option<f64> = None;
                for (index, interval) in intervals.iter().enumerate() {
                    if !interval.temperature_low_k.is_finite()
                        || !interval.temperature_high_k.is_finite()
                        || interval.temperature_low_k <= 0.0
                        || interval.temperature_high_k < interval.temperature_low_k
                    {
                        return Err(format!(
                            "NASA polynomial interval {index} has invalid temperature bounds"
                        ));
                    }
                    if interval.coefficients.len() != 9
                        || interval.coefficients.iter().any(|value| !value.is_finite())
                    {
                        return Err(format!(
                            "NASA polynomial interval {index} requires nine finite coefficients"
                        ));
                    }
                    if let Some(high) = previous_high
                        && interval.temperature_low_k < high - 1.0e-9
                    {
                        return Err(format!(
                            "NASA polynomial intervals overlap at interval {index}"
                        ));
                    }
                    previous_high = Some(interval.temperature_high_k);
                }
                Ok(())
            }
        }
    }

    /// Evaluate `log10 K` at an absolute temperature in kelvin.
    #[must_use]
    pub fn log10_k(&self, temperature_k: f64) -> Option<f64> {
        if !temperature_k.is_finite() || temperature_k <= 0.0 {
            return None;
        }
        let value = match self {
            Self::Constant { log10_k } => *log10_k,
            Self::VanTHoff {
                log10_k_298,
                delta_h_j_per_mol,
            } => {
                log10_k_298
                    - (delta_h_j_per_mol
                        / (sim_core::equilibrium::GAS_CONSTANT_J_PER_MOL_K
                            * std::f64::consts::LN_10))
                        * (1.0 / temperature_k - 1.0 / REFERENCE_TEMPERATURE_K)
            }
            Self::Analytical { coefficients } => {
                let c = |index: usize| coefficients.get(index).copied().unwrap_or(0.0);
                c(0) + c(1) * temperature_k
                    + c(2) / temperature_k
                    + c(3) * temperature_k.log10()
                    + c(4) / (temperature_k * temperature_k)
                    + c(5) * temperature_k * temperature_k
            }
            Self::NasaPolynomial { intervals } => {
                let interval = intervals.iter().find(|interval| {
                    temperature_k >= interval.temperature_low_k - 1.0e-9
                        && temperature_k <= interval.temperature_high_k + 1.0e-9
                })?;
                let coefficients = &interval.coefficients;
                if coefficients.len() != 9 {
                    return None;
                }
                let (a1, a2, a3, a4, a5, a6, a7, b1, b2) = (
                    coefficients[0],
                    coefficients[1],
                    coefficients[2],
                    coefficients[3],
                    coefficients[4],
                    coefficients[5],
                    coefficients[6],
                    coefficients[7],
                    coefficients[8],
                );
                let t = temperature_k;
                let h_over_rt = -a1 / (t * t)
                    + a2 * t.ln() / t
                    + a3
                    + a4 * t / 2.0
                    + a5 * t * t / 3.0
                    + a6 * t * t * t / 4.0
                    + a7 * t * t * t * t / 5.0
                    + b1 / t;
                let s_over_r = -a1 / (2.0 * t * t) - a2 / t
                    + a3 * t.ln()
                    + a4 * t
                    + a5 * t * t / 2.0
                    + a6 * t * t * t / 3.0
                    + a7 * t * t * t * t / 4.0
                    + b2;
                let g_over_rt = h_over_rt - s_over_r;
                -g_over_rt / std::f64::consts::LN_10
            }
        };
        value.is_finite().then_some(value)
    }
}

/// Curated `log10 K(T)` model for one reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumLogKRecord {
    /// Reaction identifier from `DataPack::reactions`.
    pub reaction: String,
    /// Temperature model for `log10 K`.
    pub model: Log10KModelRecord,
    /// Uncertainty of the `log10 K` model, or `not_stated`.
    pub uncertainty: Uncertainty,
    /// Valid temperature range for the model.
    pub temperature_range: TemperatureRange,
    /// Declared source identifier.
    pub source: String,
    /// Accuracy label; upstream PHREEQC records are `unknown` until curated
    /// accuracy data are available.
    pub accuracy: AccuracyLabel,
    /// Optional one-based source line number in the upstream file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Optional explanatory note (source tokens, precedence decisions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Optional reaction enthalpy at 298.15 K (J/mol-energy dimension) with
    /// provenance; used for heat calculations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_enthalpy: Option<EquilibriumValue>,
}

/// Water-property formulation used for temperature-dependent Debye-Huckel
/// activity parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WaterPropertyModelRecord {
    /// IAPWS SR6-08(2011) liquid-water density at 0.1 MPa and IAPWS R8-97
    /// static dielectric constant; `A(T)` and `A_phi(T)` are derived at
    /// 0.1 MPa from these correlations.
    Iapws,
}

impl WaterPropertyModelRecord {
    /// Human-readable formulation name for reports and UI.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Iapws => {
                "IAPWS SR6-08(2011) water density + IAPWS R8-97 static dielectric constant"
            }
        }
    }
}

/// One Pitzer specific-ion-interaction parameter record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PitzerParameterRecord {
    /// Parameter kind (`b0`, `b1`, `b2`, `c0`, `theta`, `lambda`, `psi`, `zeta`).
    pub kind: String,
    /// Species identifiers in source order (two or three components).
    pub components: Vec<String>,
    /// Source parameter coefficients A0..A5. One coefficient means the
    /// parameter is valid at 298.15 K only; two to six coefficients use the
    /// PHREEQC temperature expression
    /// `P(T) = A0 + A1(1/T - 1/Tr) + A2 ln(T/Tr) + A3(T - Tr) + A4(T^2 - Tr^2) + A5(1/T^2 - 1/Tr^2)`
    /// with `Tr = 298.15 K`.
    pub values: Vec<f64>,
    /// Declared source identifier.
    pub source: String,
    /// Optional one-based source line number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Complete Pitzer activity-model parameter set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PitzerModelRecord {
    /// Water-property formulation used to derive `A_phi(T)`.
    pub water_properties: WaterPropertyModelRecord,
    /// Declared valid temperature range. Must be 298.15-298.15 K when any
    /// interaction parameter has a single source coefficient.
    pub temperature_range: TemperatureRange,
    /// Accuracy label of the Pitzer model parameters.
    pub accuracy: AccuracyLabel,
    /// Pitzer universal parameter `b` with provenance.
    pub b: EquilibriumValue,
    /// Ionic-strength warning threshold in mol/kg, when supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ionic_strength_warning_threshold: Option<EquilibriumValue>,
    /// Interaction parameter records.
    #[serde(default)]
    pub parameters: Vec<PitzerParameterRecord>,
    /// Optional model note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Aqueous activity-coefficient model and its sourced parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ActivityModelRecord {
    /// Davies equation, `log10 gamma = -A(T) z^2 (sqrt(I)/(1+sqrt(I)) - 0.3 I)`
    /// with `A(T)` derived from the declared water-property formulation.
    Davies {
        /// Water-property formulation for source-derived `A(T)`.
        water_properties: WaterPropertyModelRecord,
        /// Declared valid temperature range for the model.
        temperature_range: TemperatureRange,
        /// Accuracy label of the activity model parameters.
        accuracy: AccuracyLabel,
        /// Ionic strength above which the solver must warn, in mol/kg.
        ionic_strength_warning_threshold: EquilibriumValue,
        /// Optional model note.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        note: Option<String>,
    },
    /// Pitzer specific-ion-interaction model.
    Pitzer {
        /// Sourced Pitzer parameter set.
        model: PitzerModelRecord,
    },
}

/// Water-activity model used by the equilibrium solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WaterActivityModelRecord {
    /// Ideal mole-fraction water activity `a_w = x_w`.
    IdealMoleFraction,
}

/// Pure solid phase equilibrium record.
///
/// The reaction convention is `solid + lhs = rhs`: the solid formula is the
/// pure phase (unit activity) and `lhs`/`rhs` reference only aqueous species
/// in the same data pack. `lhs` may be empty (for example AgCl(s) = Ag+ + Cl-).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumPhaseRecord {
    /// Stable phase identifier used by solver inputs and reports.
    pub id: String,
    /// Human-readable phase name.
    pub name: String,
    /// Neutral solid formula (for example `AgCl`).
    pub formula: String,
    /// Aqueous reactants on the same side as the solid.
    #[serde(default)]
    pub lhs: Vec<StoichiometricTerm>,
    /// Aqueous dissolution products.
    pub rhs: Vec<StoichiometricTerm>,
    /// Temperature model for the dissolution `log10 K`.
    pub model: Log10KModelRecord,
    /// Uncertainty of the logK model, or `not_stated`.
    pub uncertainty: Uncertainty,
    /// Valid temperature range for the phase equilibrium.
    pub temperature_range: TemperatureRange,
    /// Declared source identifier.
    pub source: String,
    /// Accuracy label (may be `unknown` for source-faithful curated data).
    pub accuracy: AccuracyLabel,
    /// Optional one-based source line number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Optional dissolution reaction enthalpy at 298.15 K (J/mol-energy
    /// dimension) for `solid + lhs = rhs`, with provenance; used for heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_enthalpy: Option<EquilibriumValue>,
}

/// Pure ideal-gas phase component record.
///
/// The reaction convention is `gas + lhs = rhs`: the gas formula is a pure
/// ideal-gas component with fugacity `f = p/(1 bar)`, `lhs`/`rhs` reference
/// only aqueous species, and `K` is the gas-to-aqueous dissolution constant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumGasRecord {
    /// Stable gas-component identifier used by solver inputs and reports.
    pub id: String,
    /// Human-readable gas name.
    pub name: String,
    /// Neutral gas formula (for example `CO2`).
    pub formula: String,
    /// Aqueous reactants on the same side as the gas.
    #[serde(default)]
    pub lhs: Vec<StoichiometricTerm>,
    /// Aqueous dissolution products.
    pub rhs: Vec<StoichiometricTerm>,
    /// Temperature model for the gas dissolution `log10 K`.
    pub model: Log10KModelRecord,
    /// Uncertainty of the logK model, or `not_stated`.
    pub uncertainty: Uncertainty,
    /// Valid temperature range for the gas equilibrium.
    pub temperature_range: TemperatureRange,
    /// Declared source identifier.
    pub source: String,
    /// Accuracy label (may be `unknown` for source-faithful curated data).
    pub accuracy: AccuracyLabel,
    /// Optional one-based source line number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Optional dissolution reaction enthalpy at 298.15 K (J/mol-energy
    /// dimension) for `gas + lhs = rhs`, with provenance; used for heat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reaction_enthalpy: Option<EquilibriumValue>,
}

/// Status of a redox couple declared by the data pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RedoxCoupleStatus {
    /// Enabled for equilibrium calculation if its reactions/species are present.
    Enabled,
    /// Explicitly disabled (for example a kinetically blocked couple); its
    /// note must be shown to the user.
    Disabled,
}

/// Redox-couple metadata record.
///
/// Enabled redox couples are implemented by the pack's aqueous species and
/// balanced reactions referenced in `reaction_ids`. Disabled couples document
/// pathways intentionally not enabled and require a visible explanatory note.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumRedoxCoupleRecord {
    /// Stable couple identifier.
    pub id: String,
    /// Human-readable couple name.
    pub name: String,
    /// Element symbols involved in the couple.
    pub elements: Vec<String>,
    /// Enabled/disabled status.
    pub status: RedoxCoupleStatus,
    /// Reaction identifiers in `DataPack::reactions` implementing an enabled
    /// couple (empty for disabled couples).
    #[serde(default)]
    pub reaction_ids: Vec<String>,
    /// Declared source/policy identifier.
    pub source: String,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Explanatory note; mandatory and shown visibly when disabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Model-generation provenance for an automatically assembled model slice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModelSelectionRecord {
    /// Source catalog identifier.
    pub catalog_id: String,
    /// Source catalog version.
    pub catalog_version: String,
    /// Selected element symbols.
    pub selected_elements: Vec<String>,
    /// Model mode (`aqueous` or `gas_condensed`).
    pub mode: String,
    /// Redox policy description.
    pub redox_policy: String,
    /// Activity-model description.
    pub activity_model: String,
    /// Number of catalog records excluded with documented reasons.
    #[serde(default)]
    pub omitted_records: usize,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One temperature interval for a NASA-style standard Gibbs polynomial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GasThermoIntervalRecord {
    /// Inclusive lower temperature bound in kelvin.
    pub temperature_low_k: f64,
    /// Inclusive upper temperature bound in kelvin.
    pub temperature_high_k: f64,
    /// Nine NASA coefficients (a1..a7, b1, b2).
    pub coefficients: Vec<f64>,
}

/// One ideal-gas or pure-condensed species in a gas equilibrium model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GasCondensedSpeciesRecord {
    /// Stable species identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Elemental formula without charge.
    pub formula: String,
    /// Charge in elementary-charge units.
    pub charge: i32,
    /// Species phase (`gas`, `liquid` or `solid`).
    pub phase: Phase,
    /// Element counts per formula unit.
    pub composition: BTreeMap<String, u32>,
    /// NASA-style standard Gibbs polynomial intervals.
    pub intervals: Vec<GasThermoIntervalRecord>,
    /// Declared source identifier.
    pub source: String,
    /// Optional one-based source line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_line: Option<u32>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Solver-ready ideal-gas and pure-condensed equilibrium model (schema v10+).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GasEquilibriumModel {
    /// Stable model identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Gas and pure-condensed species.
    pub species: Vec<GasCondensedSpeciesRecord>,
    /// Standard-state note.
    pub standard_state_note: String,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Solver-ready aqueous equilibrium block (schema v7 and later packs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquilibriumModel {
    /// Stable model identifier.
    pub id: String,
    /// Human-readable model name.
    pub name: String,
    /// Solvent species identifier (must be an aqueous species in `species`).
    pub solvent_species: String,
    /// Solvent molar mass with provenance.
    pub solvent_molar_mass: EquilibriumValue,
    /// Independent basis species identifiers (standard-potential gauge).
    pub basis_species: Vec<String>,
    /// Activity-coefficient model.
    pub activity_model: ActivityModelRecord,
    /// Water-activity model.
    pub water_activity_model: WaterActivityModelRecord,
    /// One `log10 K(T)` model per reaction in `DataPack::reactions`.
    pub log_k_models: Vec<EquilibriumLogKRecord>,
    /// Pure solid phases allowed to appear/disappear at equilibrium.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phases: Vec<EquilibriumPhaseRecord>,
    /// Pure ideal-gas components allowed in a fixed-volume gas phase.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gases: Vec<EquilibriumGasRecord>,
    /// Redox-couple metadata (enabled couples and disabled slow couples).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub redox_couples: Vec<EquilibriumRedoxCoupleRecord>,
    /// Optional molar heat capacity of the solvent at 298.15 K with
    /// provenance; used for heat-loss/adiabatic temperature estimates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solvent_heat_capacity: Option<EquilibriumValue>,
    /// Optional component-count overrides keyed by aqueous species id.
    ///
    /// An override replaces the formula-derived element composition for
    /// conservation/balance bookkeeping. It is used when distinct oxidation-
    /// state pools (for example organic carbon versus inorganic carbon) must
    /// be conserved separately because the corresponding redox couple is
    /// disabled. Component names are conservation-component identifiers, not
    /// new chemical elements.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub species_components: BTreeMap<String, BTreeMap<String, u32>>,
    /// Standard-state and convention note shown in reports.
    pub standard_state_note: String,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One sourced numeric parameter in a solver-ready kinetics model.
///
/// Mirrors [`EquilibriumValue`] but permits `accuracy = unknown` so curated
/// rate records can honestly retain upstream sources without per-record
/// accuracy labels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KineticValue {
    /// Numeric value in the given unit.
    pub value: f64,
    /// Unit symbol; parsed strictly against [`Unit`].
    pub unit: Unit,
    /// Uncertainty of the value, or an explicit `not_stated`.
    pub uncertainty: Uncertainty,
    /// Valid temperature range for the value.
    pub temperature_range: TemperatureRange,
    /// Identifier of the declared source.
    pub source: String,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One explicit reaction-order term in a kinetic rate law.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KineticOrderTerm {
    /// Species identifier from the kinetics model species list.
    pub species: String,
    /// Positive reaction order. `MassAction` keeps the original integer-order
    /// 1 or 2 rule with total order 1 or 2; `GeneralMassAction` accepts finite
    /// positive orders whose total order matches the available rate-constant
    /// unit dimension (total order 1 or 2 in schema v13).
    pub order: f64,
}

/// Rate law for one kinetic reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum KineticRateLawRecord {
    /// Mass-action extent rate per volume:
    /// `r = k(T) * product_i (c_i)^order_i`, with `c_i` in mol/m3 and
    /// `k(T) = A * exp(-Ea / (R T))` in `1/s` (first order) or
    /// `m3/(mol*s)` (second order).
    MassAction {
        /// Explicit reaction-order terms.
        orders: Vec<KineticOrderTerm>,
        /// Arrhenius pre-exponential factor `A`.
        pre_exponential: KineticValue,
        /// Arrhenius activation energy `Ea` (energy per amount).
        activation_energy: KineticValue,
    },
    /// General-order empirical mass-action law with modified Arrhenius
    /// temperature dependence:
    /// `r = k(T) * product_i (c_i)^order_i` and
    /// `k(T) = A * T^b * exp(-Ea / (R T))`, with every order, `A`, `b` and
    /// `Ea` carrying full provenance in `KineticValue` records.
    ///
    /// Schema v13 requires finite positive orders with total order 1 or 2 so
    /// the pre-exponential unit is unambiguous (`1/s` or `m3/(mol*s)`).
    /// Fractional total orders remain a core-API extension until a general
    /// rate-constant unit representation is defined.
    GeneralMassAction {
        /// Explicit reaction-order terms.
        orders: Vec<KineticOrderTerm>,
        /// Modified Arrhenius pre-exponential factor `A`.
        pre_exponential: KineticValue,
        /// Modified Arrhenius activation energy `Ea` (energy per amount).
        activation_energy: KineticValue,
        /// Modified Arrhenius temperature exponent `b` (dimensionless).
        temperature_exponent: KineticValue,
    },
}

/// One kinetic reaction referencing a balanced reaction in the data pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KineticReactionRecord {
    /// Stable kinetic-reaction identifier.
    pub id: String,
    /// Identifier of the balanced reaction in `DataPack::reactions` that
    /// supplies stoichiometry and element/charge balance.
    pub reaction: String,
    /// Rate law for the forward reaction direction.
    pub rate_law: KineticRateLawRecord,
    /// Declared source identifier for the kinetic reaction/rate-law selection.
    pub source: String,
    /// Accuracy label for the kinetic reaction record.
    pub accuracy: AccuracyLabel,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Solver-ready kinetics model for a constant-volume, isothermal batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KineticsModel {
    /// Stable kinetics-model identifier.
    pub id: String,
    /// Human-readable model name.
    pub name: String,
    /// Species identifiers participating in this kinetic model (must be
    /// aqueous species records in the pack).
    pub species: Vec<String>,
    /// Kinetic reactions in this model.
    pub reactions: Vec<KineticReactionRecord>,
    /// Optional explanatory note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One side term of a reaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StoichiometricTerm {
    /// Species identifier.
    pub species: String,
    /// Stoichiometric coefficient (positive, may be fractional).
    pub coefficient: f64,
}

/// Reaction reversibility class in optional reaction metadata (schema v12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReactionReversibilityRecord {
    /// Source does not classify reversibility.
    Unspecified,
    /// Explicitly reversible reaction.
    Reversible,
    /// Explicitly irreversible in the forward direction.
    IrreversibleForward,
}

/// Optional temperature/pressure conditions for a reaction (schema v12).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReactionConditionsRecord {
    /// Lower inclusive temperature bound in kelvin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_min_k: Option<f64>,
    /// Upper inclusive temperature bound in kelvin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_max_k: Option<f64>,
    /// Lower inclusive pressure bound in pascal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_min_pa: Option<f64>,
    /// Upper inclusive pressure bound in pascal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_max_pa: Option<f64>,
}

/// Optional reaction metadata (schema v12).
///
/// These fields are descriptive/provenance metadata. They are never inferred
/// from stoichiometry and do not change solver equations by themselves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReactionMetadataRecord {
    /// Explicit reversibility classification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reversibility: Option<ReactionReversibilityRecord>,
    /// Optional mechanism identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mechanism_id: Option<String>,
    /// Species identifiers acting as catalysts (metadata only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub catalysts: Vec<String>,
    /// Optional declared reaction conditions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<ReactionConditionsRecord>,
    /// Optional pressure-dependence model reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_dependence_ref: Option<String>,
    /// Optional note.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Balanced reaction record with optional sourced properties.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReactionRecord {
    /// Stable reaction identifier.
    pub id: String,
    /// Optional human-readable reaction name.
    #[serde(default)]
    pub name: Option<String>,
    /// Left-hand side terms.
    pub lhs: Vec<StoichiometricTerm>,
    /// Right-hand side terms.
    pub rhs: Vec<StoichiometricTerm>,
    /// Source identifier for the reaction definition.
    pub source: String,
    /// Sourced properties (for example `log10_equilibrium_constant`).
    #[serde(default)]
    pub properties: BTreeMap<PropertyKind, Quantity>,
    /// Optional reaction metadata (schema v12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ReactionMetadataRecord>,
    /// Optional note.
    #[serde(default)]
    pub note: Option<String>,
}
