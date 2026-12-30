//! Canonical reaction representation for chemical reaction networks.
//!
//! All stoichiometric terms follow one convention everywhere in this crate:
//! products are positive and reactants are negative. For a reaction network
//! with `N` species and `M` reactions, the stoichiometric matrix is
//! `S ∈ R^(N×M)` and the kinetic species balance is `dn/dt = S r`.
//!
//! Metadata fields such as mechanism/rate-law references, catalysts and
//! pressure dependence are descriptive references only in the reaction
//! foundation. Absent data stay `None`/empty/`Unspecified`; they are never
//! inferred.

use std::fmt;

/// One signed stoichiometric coefficient referencing a species index.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeciesCoefficient {
    /// Index into the associated species list.
    pub species_index: usize,
    /// Signed net coefficient: products positive, reactants negative.
    pub coefficient: f64,
}

/// Reversibility classification of a reaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reversibility {
    /// Source data do not classify the reaction.
    Unspecified,
    /// Reaction is explicitly reversible.
    Reversible,
    /// Reaction is explicitly irreversible in the forward direction.
    IrreversibleForward,
}

impl Reversibility {
    /// Stable lower-case name used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unspecified => "unspecified",
            Self::Reversible => "reversible",
            Self::IrreversibleForward => "irreversible_forward",
        }
    }
}

impl fmt::Display for Reversibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Applicable temperature and pressure bounds for a reaction.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReactionConditions {
    /// Inclusive temperature bounds in kelvin, when declared.
    pub temperature_range_k: Option<(f64, f64)>,
    /// Inclusive pressure bounds in pascal, when declared.
    pub pressure_range_pa: Option<(f64, f64)>,
}

/// Canonical reaction record for a chemical reaction network.
#[derive(Debug, Clone, PartialEq)]
pub struct Reaction {
    /// Stable reaction identifier.
    pub id: String,
    /// Optional human-readable name.
    pub name: Option<String>,
    /// Signed net stoichiometry: products positive, reactants negative.
    pub terms: Vec<SpeciesCoefficient>,
    /// Reversibility classification; `Unspecified` when the source is silent.
    pub reversibility: Reversibility,
    /// Reaction phase when all participating species share one phase.
    pub phase: Option<crate::species::SpeciesPhase>,
    /// Optional mechanism identifier.
    pub mechanism_id: Option<String>,
    /// Optional rate-law record reference.
    pub rate_law_ref: Option<String>,
    /// Optional equilibrium-constant record reference.
    pub equilibrium_constant_ref: Option<String>,
    /// Optional temperature-dependence record reference.
    pub temperature_dependence_ref: Option<String>,
    /// Optional pressure-dependence record reference.
    pub pressure_dependence_ref: Option<String>,
    /// Species indices acting as catalysts (metadata only; not consumed).
    pub catalyst_indices: Vec<usize>,
    /// Declared reaction conditions.
    pub conditions: ReactionConditions,
    /// Source/provenance reference in `sim-data`.
    pub provenance_ref: Option<String>,
}

impl Reaction {
    /// Signed coefficient for one species index, or zero when absent.
    #[must_use]
    pub fn coefficient(&self, species_index: usize) -> f64 {
        self.terms
            .iter()
            .find(|term| term.species_index == species_index)
            .map_or(0.0, |term| term.coefficient)
    }

    /// True when any reactant and any product term are present.
    #[must_use]
    pub fn has_reactants_and_products(&self) -> bool {
        let has_negative = self.terms.iter().any(|term| term.coefficient < 0.0);
        let has_positive = self.terms.iter().any(|term| term.coefficient > 0.0);
        has_negative && has_positive
    }

    /// Collect all structural validation diagnostics for this reaction.
    #[must_use]
    pub fn diagnostics(&self, species_count: usize) -> Vec<ReactionDiagnostic> {
        let mut issues = Vec::new();
        if self.id.trim().is_empty() {
            issues.push(ReactionDiagnostic::EmptyId);
        }
        if self.terms.is_empty() {
            issues.push(ReactionDiagnostic::EmptyTerms {
                reaction: self.id.clone(),
            });
        }
        let mut seen = std::collections::BTreeSet::new();
        for term in &self.terms {
            if term.species_index >= species_count {
                issues.push(ReactionDiagnostic::SpeciesIndexOutOfRange {
                    reaction: self.id.clone(),
                    species_index: term.species_index,
                    species_count,
                });
            }
            if !seen.insert(term.species_index) {
                issues.push(ReactionDiagnostic::DuplicateSpeciesTerm {
                    reaction: self.id.clone(),
                    species_index: term.species_index,
                });
            }
            if !term.coefficient.is_finite() {
                issues.push(ReactionDiagnostic::NonFiniteCoefficient {
                    reaction: self.id.clone(),
                    species_index: term.species_index,
                });
            } else if term.coefficient == 0.0 {
                issues.push(ReactionDiagnostic::ZeroCoefficient {
                    reaction: self.id.clone(),
                    species_index: term.species_index,
                });
            }
        }
        for &index in &self.catalyst_indices {
            if index >= species_count {
                issues.push(ReactionDiagnostic::CatalystIndexOutOfRange {
                    reaction: self.id.clone(),
                    species_index: index,
                    species_count,
                });
            }
        }
        for (field, range) in [
            ("temperature", self.conditions.temperature_range_k),
            ("pressure", self.conditions.pressure_range_pa),
        ] {
            if let Some((min, max)) = range
                && (!min.is_finite() || !max.is_finite() || min <= 0.0 || max < min)
            {
                issues.push(ReactionDiagnostic::InvalidConditionRange {
                    reaction: self.id.clone(),
                    field,
                    min,
                    max,
                });
            }
        }
        for (field, value) in [
            ("mechanism_id", &self.mechanism_id),
            ("rate_law_ref", &self.rate_law_ref),
            ("equilibrium_constant_ref", &self.equilibrium_constant_ref),
            (
                "temperature_dependence_ref",
                &self.temperature_dependence_ref,
            ),
            ("pressure_dependence_ref", &self.pressure_dependence_ref),
            ("provenance_ref", &self.provenance_ref),
        ] {
            if let Some(value) = value
                && value.trim().is_empty()
            {
                issues.push(ReactionDiagnostic::EmptyReference {
                    reaction: self.id.clone(),
                    field,
                });
            }
        }
        issues
    }
}

/// Structural diagnostic for a reaction or stoichiometric matrix.
#[derive(Debug, Clone, PartialEq)]
pub enum ReactionDiagnostic {
    /// Reaction id is empty.
    EmptyId,
    /// Reaction has no stoichiometric terms.
    EmptyTerms {
        /// Reaction id.
        reaction: String,
    },
    /// Term references a species index outside the species list.
    SpeciesIndexOutOfRange {
        /// Reaction id.
        reaction: String,
        /// Requested species index.
        species_index: usize,
        /// Number of declared species.
        species_count: usize,
    },
    /// Reaction repeats a species term.
    DuplicateSpeciesTerm {
        /// Reaction id.
        reaction: String,
        /// Repeated species index.
        species_index: usize,
    },
    /// Coefficient is NaN or infinite.
    NonFiniteCoefficient {
        /// Reaction id.
        reaction: String,
        /// Species index.
        species_index: usize,
    },
    /// Coefficient is exactly zero.
    ZeroCoefficient {
        /// Reaction id.
        reaction: String,
        /// Species index.
        species_index: usize,
    },
    /// Catalyst reference is out of range.
    CatalystIndexOutOfRange {
        /// Reaction id.
        reaction: String,
        /// Species index.
        species_index: usize,
        /// Number of species.
        species_count: usize,
    },
    /// Declared condition range is invalid.
    InvalidConditionRange {
        /// Reaction id.
        reaction: String,
        /// Field name (`temperature` or `pressure`).
        field: &'static str,
        /// Lower bound.
        min: f64,
        /// Upper bound.
        max: f64,
    },
    /// A metadata reference string is empty.
    EmptyReference {
        /// Reaction id.
        reaction: String,
        /// Field name.
        field: &'static str,
    },
}

impl fmt::Display for ReactionDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyId => f.write_str("reaction id must not be empty"),
            Self::EmptyTerms { reaction } => {
                write!(f, "reaction `{reaction}` has no stoichiometric terms")
            }
            Self::SpeciesIndexOutOfRange {
                reaction,
                species_index,
                species_count,
            } => write!(
                f,
                "reaction `{reaction}` references species index {species_index} outside {species_count} species"
            ),
            Self::DuplicateSpeciesTerm {
                reaction,
                species_index,
            } => write!(
                f,
                "reaction `{reaction}` repeats species index {species_index}"
            ),
            Self::NonFiniteCoefficient {
                reaction,
                species_index,
            } => write!(
                f,
                "reaction `{reaction}` has a non-finite coefficient for species index {species_index}"
            ),
            Self::ZeroCoefficient {
                reaction,
                species_index,
            } => write!(
                f,
                "reaction `{reaction}` has a zero coefficient for species index {species_index}"
            ),
            Self::CatalystIndexOutOfRange {
                reaction,
                species_index,
                species_count,
            } => write!(
                f,
                "reaction `{reaction}` references catalyst species index {species_index} outside {species_count} species"
            ),
            Self::InvalidConditionRange {
                reaction,
                field,
                min,
                max,
            } => write!(
                f,
                "reaction `{reaction}` has invalid {field} range [{min}, {max}]"
            ),
            Self::EmptyReference { reaction, field } => {
                write!(
                    f,
                    "reaction `{reaction}` {field} must not be empty when present"
                )
            }
        }
    }
}

impl std::error::Error for ReactionDiagnostic {}
