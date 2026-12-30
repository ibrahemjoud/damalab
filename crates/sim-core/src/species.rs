//! Unified solver-facing chemical species representation.
//!
//! This module defines the structural identity of a species (composition,
//! charge, phase, class and optional structure reference). Sourced numerical
//! properties, uncertainties and provenance records remain in `sim-data` and
//! are referenced by id via [`Species::provenance_ref`]; `sim-core` stays free
//! of data-file and I/O dependencies.
//!
//! Composition is a map from element symbol (or explicit conservation
//! component identifier such as `C_org` when a data pack overrides formula
//! composition) to a positive atom/component count. The electron has an empty
//! composition with charge `-1`.

use std::collections::BTreeMap;
use std::fmt;

/// Physical phase of a species.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpeciesPhase {
    /// Aqueous solution species.
    Aqueous,
    /// Gas-phase species.
    Gas,
    /// Pure liquid species.
    Liquid,
    /// Solid or mineral phase.
    Solid,
    /// Surface-bound or adsorbed species.
    Surface,
}

impl SpeciesPhase {
    /// Stable lower-case name used in reports and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Aqueous => "aqueous",
            Self::Gas => "gas",
            Self::Liquid => "liquid",
            Self::Solid => "solid",
            Self::Surface => "surface",
        }
    }

    /// Short phase suffix for reaction equations and compact reports.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Aqueous => "(aq)",
            Self::Gas => "(g)",
            Self::Liquid => "(l)",
            Self::Solid => "(s)",
            Self::Surface => "(surface)",
        }
    }
}

impl fmt::Display for SpeciesPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structural/chemical class of a species.
///
/// This is descriptive metadata. It does not by itself imply a thermodynamic
/// model or chemical stability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpeciesClass {
    /// Single atom (neutral or charged).
    Atom,
    /// Neutral molecule.
    Molecule,
    /// Monatomic or simple ion.
    Ion,
    /// Multi-atom complex ion.
    ComplexIon,
    /// Radical species.
    Radical,
    /// Electron (`composition` empty, charge `-1`).
    Electron,
    /// Mineral/solid phase.
    Mineral,
    /// Surface-bound species.
    SurfaceSpecies,
}

impl SpeciesClass {
    /// Stable lower-case name used in reports and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Atom => "atom",
            Self::Molecule => "molecule",
            Self::Ion => "ion",
            Self::ComplexIon => "complex_ion",
            Self::Radical => "radical",
            Self::Electron => "electron",
            Self::Mineral => "mineral",
            Self::SurfaceSpecies => "surface_species",
        }
    }
}

impl fmt::Display for SpeciesClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Kind of molecular structure reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StructureKind {
    /// SMILES string.
    Smiles,
    /// InChI string.
    Inchi,
    /// XYZ geometry reference/path/identifier.
    XyzReference,
    /// External molecular-identifier reference.
    ExternalReference,
}

impl StructureKind {
    /// Stable lower-case name used in reports and diagnostics.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Smiles => "smiles",
            Self::Inchi => "inchi",
            Self::XyzReference => "xyz_reference",
            Self::ExternalReference => "external_reference",
        }
    }
}

/// Reference to a molecular structure representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructureRef {
    /// Representation kind.
    pub kind: StructureKind,
    /// Non-empty structure string/reference.
    pub value: String,
}

/// Unified solver-facing chemical species.
#[derive(Debug, Clone, PartialEq)]
pub struct Species {
    /// Stable species identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Formula as written by the source, without charge; `None` for electron
    /// if no formula is supplied.
    pub formula: Option<String>,
    /// Element/component counts per formula unit.
    pub composition: BTreeMap<String, u32>,
    /// Charge in units of the elementary charge.
    pub charge: i32,
    /// Physical phase.
    pub phase: SpeciesPhase,
    /// Structural class metadata.
    pub class: SpeciesClass,
    /// Optional molecular structure reference.
    pub structure: Option<StructureRef>,
    /// Molar mass in kg/mol when sourced or derived from complete sourced
    /// atomic weights; never guessed.
    pub molar_mass_kg_per_mol: Option<f64>,
    /// Reference to provenance/source metadata in `sim-data`.
    pub provenance_ref: Option<String>,
}

impl Species {
    /// True when this record is the electron bookkeeping species.
    #[must_use]
    pub fn is_electron(&self) -> bool {
        self.class == SpeciesClass::Electron
    }

    /// Validate structural consistency of this species record.
    pub fn validate(&self) -> Result<(), SpeciesError> {
        if self.id.trim().is_empty() {
            return Err(SpeciesError::EmptyId);
        }
        if self.name.trim().is_empty() {
            return Err(SpeciesError::EmptyName {
                species: self.id.clone(),
            });
        }
        if let Some(formula) = &self.formula
            && formula.trim().is_empty()
        {
            return Err(SpeciesError::EmptyFormula {
                species: self.id.clone(),
            });
        }
        for (component, count) in &self.composition {
            if component.trim().is_empty() {
                return Err(SpeciesError::EmptyComponent {
                    species: self.id.clone(),
                });
            }
            if *count == 0 {
                return Err(SpeciesError::ZeroComponentCount {
                    species: self.id.clone(),
                    component: component.clone(),
                });
            }
        }
        if self.class == SpeciesClass::Electron {
            if self.charge != -1 {
                return Err(SpeciesError::InvalidElectronCharge {
                    species: self.id.clone(),
                    charge: self.charge,
                });
            }
            if !self.composition.is_empty() {
                return Err(SpeciesError::ElectronComposition {
                    species: self.id.clone(),
                });
            }
        } else if self.composition.is_empty() {
            return Err(SpeciesError::EmptyComposition {
                species: self.id.clone(),
            });
        }
        if let Some(structure) = &self.structure
            && structure.value.trim().is_empty()
        {
            return Err(SpeciesError::EmptyStructure {
                species: self.id.clone(),
                kind: structure.kind.as_str().to_owned(),
            });
        }
        if let Some(molar_mass) = self.molar_mass_kg_per_mol
            && (!molar_mass.is_finite() || molar_mass <= 0.0)
        {
            return Err(SpeciesError::InvalidMolarMass {
                species: self.id.clone(),
                value: molar_mass,
            });
        }
        Ok(())
    }
}

/// Error returned when a [`Species`] record is structurally invalid.
#[derive(Debug, Clone, PartialEq)]
pub enum SpeciesError {
    /// Species id is empty.
    EmptyId,
    /// Species name is empty.
    EmptyName {
        /// Species id.
        species: String,
    },
    /// Formula is present but empty.
    EmptyFormula {
        /// Species id.
        species: String,
    },
    /// A component key is empty.
    EmptyComponent {
        /// Species id.
        species: String,
    },
    /// A component count is zero.
    ZeroComponentCount {
        /// Species id.
        species: String,
        /// Component name.
        component: String,
    },
    /// Non-electron species has no composition.
    EmptyComposition {
        /// Species id.
        species: String,
    },
    /// Electron must have charge `-1`.
    InvalidElectronCharge {
        /// Species id.
        species: String,
        /// Supplied charge.
        charge: i32,
    },
    /// Electron must not carry element composition.
    ElectronComposition {
        /// Species id.
        species: String,
    },
    /// Structure reference has an empty value.
    EmptyStructure {
        /// Species id.
        species: String,
        /// Structure kind.
        kind: String,
    },
    /// Molar mass is non-finite or not positive.
    InvalidMolarMass {
        /// Species id.
        species: String,
        /// Supplied value.
        value: f64,
    },
}

impl fmt::Display for SpeciesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyId => f.write_str("species id must not be empty"),
            Self::EmptyName { species } => write!(f, "species `{species}` name must not be empty"),
            Self::EmptyFormula { species } => {
                write!(
                    f,
                    "species `{species}` formula must not be empty when present"
                )
            }
            Self::EmptyComponent { species } => {
                write!(f, "species `{species}` has an empty component name")
            }
            Self::ZeroComponentCount { species, component } => write!(
                f,
                "species `{species}` component `{component}` must have a positive count"
            ),
            Self::EmptyComposition { species } => write!(
                f,
                "species `{species}` must have non-empty composition unless it is the electron"
            ),
            Self::InvalidElectronCharge { species, charge } => write!(
                f,
                "electron species `{species}` must have charge -1, got {charge}"
            ),
            Self::ElectronComposition { species } => write!(
                f,
                "electron species `{species}` must not carry element composition"
            ),
            Self::EmptyStructure { species, kind } => write!(
                f,
                "species `{species}` has an empty `{kind}` structure reference"
            ),
            Self::InvalidMolarMass { species, value } => write!(
                f,
                "species `{species}` molar mass must be finite and positive, got {value}"
            ),
        }
    }
}

impl std::error::Error for SpeciesError {}
