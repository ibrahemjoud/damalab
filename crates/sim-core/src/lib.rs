//! Core scientific types and solvers for DamaLab.
//!
//! `sim-core` has no graphics, file, or network dependencies, and builds for
//! native targets and WebAssembly.

#![forbid(unsafe_code)]

pub mod accuracy;
pub mod analytical;
pub mod decay;
pub mod equilibrium;
pub mod gas_equilibrium;
pub mod kinetics;
pub mod network;
pub mod oxidation;
pub mod reaction;
pub mod species;
pub mod status;
pub mod stoichiometry;
pub mod units;
pub mod water;

pub use accuracy::AccuracyLabel;
pub mod pitzer;
