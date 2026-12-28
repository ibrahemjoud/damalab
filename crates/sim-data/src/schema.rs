//! Versioned data-pack schema for DamaLab.
//!
//! Every numeric value is stored as a [`Quantity`] carrying its unit,
//! uncertainty (or an explicit `not_stated`), valid temperature range, and a
//! reference to an entry in [`DataPack::sources`]. A source entry carries the
//! source title, version, and licence.
//!
//! Formulas in [`SpeciesRecord::formula`] contain element symbols and counts
//! only; ionic charge is stored separately in [`SpeciesRecord::charge`].

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::units::{Dimension, Unit};

/// Schema version understood by this crate.
pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;

/// Standard-state temperature fixed by the specification, in kelvin.
pub const REFERENCE_TEMPERATURE_K: f64 = 298.15;

/// Standard-state pressure fixed by the specification, in pascal (1 bar).
pub const REFERENCE_PRESSURE_PA: f64 = 100_000.0;

/// A complete data pack as stored in a versioned TOML or JSON file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DataPack {
    /// Schema version; must equal [`SUPPORTED_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// Pack identity, version, licence, and reference state.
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
    pub licence: String,
    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,
    /// Reference state for standard-state values in this pack.
    pub reference_state: ReferenceState,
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
    /// Optional URL for the source.
    #[serde(default)]
    pub url: Option<String>,
    /// Optional audit notes or attribution requirements.
    #[serde(default)]
    pub notes: Option<String>,
}

/// A numeric value with unit, uncertainty, validity range, and provenance.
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
    /// Optional note specific to this value.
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
    /// Base-10 logarithm of an equilibrium constant.
    Log10EquilibriumConstant,
    /// Base-10 logarithm of an acid dissociation constant.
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
    /// Optional note.
    #[serde(default)]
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
    /// Optional note.
    #[serde(default)]
    pub note: Option<String>,
}
