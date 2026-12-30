//! Common simulation outcome status and solver-result summary interface.

use std::fmt;

use crate::accuracy::AccuracyLabel;
use crate::equilibrium::{EquilibriumError, EquilibriumSolution};
use crate::gas_equilibrium::{GasEquilibriumError, GasEquilibriumSolution};
use crate::kinetics::{
    KINETIC_CHARGE_TOLERANCE_MOL, KINETIC_CONSERVATION_RELATIVE_TOLERANCE, KineticsError,
    KineticsSolution,
};
use crate::network::NetworkError;

/// Common high-level status for a validated simulation result or failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SimulationStatus {
    /// Completed with no warnings.
    Success,
    /// Completed with one or more explicit warnings.
    SuccessWithWarnings,
    /// Model class is not implemented/supported by the requested solver.
    UnsupportedModel,
    /// Required data or parameters are missing.
    MissingData,
    /// Input/model range or standard-state condition is outside declared validity.
    OutOfValidityRange,
    /// Iterative solver failed to converge.
    NonConvergence,
    /// Numerical failure (singular linear system, non-finite value, etc.).
    NumericalFailure,
    /// Chemical system/model/input is invalid.
    InvalidChemicalSystem,
}

impl SimulationStatus {
    /// Stable snake-case name used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::SuccessWithWarnings => "success_with_warnings",
            Self::UnsupportedModel => "unsupported_model",
            Self::MissingData => "missing_data",
            Self::OutOfValidityRange => "out_of_validity_range",
            Self::NonConvergence => "non_convergence",
            Self::NumericalFailure => "numerical_failure",
            Self::InvalidChemicalSystem => "invalid_chemical_system",
        }
    }

    /// True for `Success` and `SuccessWithWarnings`.
    #[must_use]
    pub const fn is_success(self) -> bool {
        matches!(self, Self::Success | Self::SuccessWithWarnings)
    }
}

impl fmt::Display for SimulationStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Common summary interface implemented by solver result types.
pub trait SimulationOutcome {
    /// Overall result status derived from convergence/warnings.
    fn simulation_status(&self) -> SimulationStatus;
    /// Warnings attached to the result.
    fn diagnostic_warnings(&self) -> &[String];
    /// Weakest accuracy label of the result inputs/model.
    fn accuracy_label(&self) -> AccuracyLabel;
    /// Solver method description.
    fn method_name(&self) -> &str;
}

impl SimulationOutcome for EquilibriumSolution {
    fn simulation_status(&self) -> SimulationStatus {
        if !self.residuals.converged {
            SimulationStatus::NonConvergence
        } else if self.warnings.is_empty() {
            SimulationStatus::Success
        } else {
            SimulationStatus::SuccessWithWarnings
        }
    }

    fn diagnostic_warnings(&self) -> &[String] {
        &self.warnings
    }

    fn accuracy_label(&self) -> AccuracyLabel {
        self.accuracy
    }

    fn method_name(&self) -> &str {
        self.method
    }
}

impl SimulationOutcome for KineticsSolution {
    fn simulation_status(&self) -> SimulationStatus {
        if self.max_element_relative_residual > KINETIC_CONSERVATION_RELATIVE_TOLERANCE
            || self.charge_balance_mol.abs() > KINETIC_CHARGE_TOLERANCE_MOL
        {
            SimulationStatus::NumericalFailure
        } else if self.warnings.is_empty() {
            SimulationStatus::Success
        } else {
            SimulationStatus::SuccessWithWarnings
        }
    }

    fn diagnostic_warnings(&self) -> &[String] {
        &self.warnings
    }

    fn accuracy_label(&self) -> AccuracyLabel {
        self.accuracy
    }

    fn method_name(&self) -> &str {
        self.method
    }
}

impl SimulationOutcome for GasEquilibriumSolution {
    fn simulation_status(&self) -> SimulationStatus {
        if self.warnings.is_empty() {
            SimulationStatus::Success
        } else {
            SimulationStatus::SuccessWithWarnings
        }
    }

    fn diagnostic_warnings(&self) -> &[String] {
        &self.warnings
    }

    fn accuracy_label(&self) -> AccuracyLabel {
        self.accuracy
    }

    fn method_name(&self) -> &str {
        self.method
    }
}

impl EquilibriumError {
    /// Common status classification for this failure.
    #[must_use]
    pub fn simulation_status(&self) -> SimulationStatus {
        match self {
            Self::InvalidModel(_) | Self::InvalidInput(_) => {
                SimulationStatus::InvalidChemicalSystem
            }
            Self::UnsupportedPressure(_) | Self::TemperatureOutOfRange { .. } => {
                SimulationStatus::OutOfValidityRange
            }
            Self::Activity(error) => match error {
                crate::equilibrium::ActivityError::UnsupportedTemperature { .. } => {
                    SimulationStatus::OutOfValidityRange
                }
                _ => SimulationStatus::NumericalFailure,
            },
            Self::SingularMatrix(_) | Self::Numerical(_) => SimulationStatus::NumericalFailure,
            Self::NonConvergence { .. } => SimulationStatus::NonConvergence,
        }
    }
}

impl KineticsError {
    /// Common status classification for this failure.
    #[must_use]
    pub fn simulation_status(&self) -> SimulationStatus {
        match self {
            Self::InvalidModel(_) | Self::InvalidInput(_) => {
                SimulationStatus::InvalidChemicalSystem
            }
            Self::TemperatureOutOfRange { .. } => SimulationStatus::OutOfValidityRange,
            Self::NonConvergence { .. } => SimulationStatus::NonConvergence,
            Self::Conservation(_) | Self::Numerical(_) => SimulationStatus::NumericalFailure,
        }
    }
}

impl GasEquilibriumError {
    /// Common status classification for this failure.
    #[must_use]
    pub fn simulation_status(&self) -> SimulationStatus {
        match self {
            Self::InvalidModel(_) | Self::InvalidInput(_) => {
                SimulationStatus::InvalidChemicalSystem
            }
            Self::Numerical(_) => SimulationStatus::NumericalFailure,
            Self::Thermo(_) => SimulationStatus::MissingData,
        }
    }
}

impl NetworkError {
    /// Invalid networks are invalid chemical systems.
    #[must_use]
    pub const fn simulation_status(&self) -> SimulationStatus {
        SimulationStatus::InvalidChemicalSystem
    }
}
