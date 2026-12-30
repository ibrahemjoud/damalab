//! Validated reaction network combining species, reactions and stoichiometry.

use std::collections::BTreeSet;
use std::fmt;

use crate::reaction::{Reaction, ReactionDiagnostic};
use crate::species::{Species, SpeciesError};
use crate::stoichiometry::{
    CONSERVATION_TOLERANCE, ConservationCheck, StoichiometricMatrix, check_reaction_conservation,
};

/// Diagnostic emitted while assembling or validating a reaction network.
#[derive(Debug, Clone, PartialEq)]
pub enum NetworkDiagnostic {
    /// Network has no species.
    EmptySpecies,
    /// One species record is structurally invalid.
    Species {
        /// Species index.
        index: usize,
        /// Underlying validation error.
        issue: SpeciesError,
    },
    /// Two species share an id.
    DuplicateSpeciesId {
        /// Duplicated id.
        id: String,
    },
    /// One reaction fails structural validation.
    Reaction {
        /// Reaction index.
        index: usize,
        /// Underlying validation error.
        issue: ReactionDiagnostic,
    },
    /// Two reactions share an id.
    DuplicateReactionId {
        /// Duplicated id.
        id: String,
    },
    /// Reaction does not conserve elements/components and charge.
    UnbalancedReaction {
        /// Reaction id.
        reaction: String,
        /// Conservation diagnostics.
        check: ConservationCheck,
    },
}

impl fmt::Display for NetworkDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySpecies => f.write_str("reaction network requires at least one species"),
            Self::Species { index, issue } => {
                write!(f, "species[{index}]: {issue}")
            }
            Self::DuplicateSpeciesId { id } => {
                write!(f, "duplicate species id `{id}`")
            }
            Self::Reaction { index, issue } => {
                write!(f, "reaction[{index}]: {issue}")
            }
            Self::DuplicateReactionId { id } => {
                write!(f, "duplicate reaction id `{id}`")
            }
            Self::UnbalancedReaction { reaction, check } => {
                write!(f, "reaction `{reaction}` is not balanced:")?;
                let mut details = Vec::new();
                for (component, residual) in &check.component_residuals {
                    if residual.abs() > check.tolerance {
                        details.push(format!("{component} residual {residual:.9}"));
                    }
                }
                if check.charge_residual.abs() > check.tolerance {
                    details.push(format!("charge residual {:.9}", check.charge_residual));
                }
                if details.is_empty() {
                    write!(f, " tolerance {}", check.tolerance)
                } else {
                    write!(f, " {}", details.join(", "))
                }
            }
        }
    }
}

impl std::error::Error for NetworkDiagnostic {}

/// Error returned when a reaction network is structurally invalid.
#[derive(Debug, Clone, PartialEq)]
pub struct NetworkError {
    /// All diagnostics collected from validation.
    pub diagnostics: Vec<NetworkDiagnostic>,
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid chemical reaction network:")?;
        for diagnostic in &self.diagnostics {
            write!(f, "\n  - {diagnostic}")?;
        }
        Ok(())
    }
}

impl std::error::Error for NetworkError {}

/// Validated species/reaction network with its stoichiometric matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct ReactionNetwork {
    /// Species in deterministic index order.
    pub species: Vec<Species>,
    /// Reactions in deterministic index order.
    pub reactions: Vec<Reaction>,
    /// Stoichiometric matrix `S ∈ R^(N×M)` with products positive.
    pub stoichiometry: StoichiometricMatrix,
}

impl ReactionNetwork {
    /// Validate and assemble a reaction network.
    pub fn new(species: Vec<Species>, reactions: Vec<Reaction>) -> Result<Self, NetworkError> {
        let mut diagnostics = Vec::new();
        if species.is_empty() {
            diagnostics.push(NetworkDiagnostic::EmptySpecies);
        }
        let mut species_ids = BTreeSet::new();
        for (index, item) in species.iter().enumerate() {
            if let Err(issue) = item.validate() {
                diagnostics.push(NetworkDiagnostic::Species { index, issue });
            }
            if !item.id.trim().is_empty() && !species_ids.insert(item.id.as_str()) {
                diagnostics.push(NetworkDiagnostic::DuplicateSpeciesId {
                    id: item.id.clone(),
                });
            }
        }
        let mut reaction_ids = BTreeSet::new();
        for (index, reaction) in reactions.iter().enumerate() {
            for issue in reaction.diagnostics(species.len()) {
                diagnostics.push(NetworkDiagnostic::Reaction { index, issue });
            }
            if !reaction.id.trim().is_empty() && !reaction_ids.insert(reaction.id.as_str()) {
                diagnostics.push(NetworkDiagnostic::DuplicateReactionId {
                    id: reaction.id.clone(),
                });
            }
        }
        if !diagnostics.is_empty() {
            return Err(NetworkError { diagnostics });
        }
        let stoichiometry = StoichiometricMatrix::from_reactions(species.len(), &reactions)
            .map_err(|issues| NetworkError {
                diagnostics: issues
                    .into_iter()
                    .enumerate()
                    .map(|(index, issue)| NetworkDiagnostic::Reaction { index, issue })
                    .collect(),
            })?;
        for reaction in &reactions {
            match check_reaction_conservation(&species, reaction, CONSERVATION_TOLERANCE) {
                Ok(check) if check.balanced => {}
                Ok(check) => diagnostics.push(NetworkDiagnostic::UnbalancedReaction {
                    reaction: reaction.id.clone(),
                    check,
                }),
                Err(issue) => diagnostics.push(NetworkDiagnostic::Reaction { index: 0, issue }),
            }
        }
        if !diagnostics.is_empty() {
            return Err(NetworkError { diagnostics });
        }
        Ok(Self {
            species,
            reactions,
            stoichiometry,
        })
    }

    /// Look up a species index by id.
    #[must_use]
    pub fn species_index(&self, id: &str) -> Option<usize> {
        self.species.iter().position(|item| item.id == id)
    }

    /// Look up a reaction index by id.
    #[must_use]
    pub fn reaction_index(&self, id: &str) -> Option<usize> {
        self.reactions.iter().position(|item| item.id == id)
    }

    /// Recompute element/component and charge conservation for every reaction.
    #[must_use]
    pub fn conservation_checks(&self) -> Vec<ConservationCheck> {
        self.reactions
            .iter()
            .filter_map(|reaction| {
                check_reaction_conservation(&self.species, reaction, CONSERVATION_TOLERANCE).ok()
            })
            .collect()
    }
}
