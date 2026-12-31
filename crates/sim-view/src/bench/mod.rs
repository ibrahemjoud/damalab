//! Game-style direct-manipulation bench (M-A foundation).
//!
//! `ui::BenchScreen` is the user-facing Bench mode. All physical quantities
//! come from worker-thread equilibrium solves; `data`, `session` and
//! `protocol` are graphics-independent so a later 3D renderer can consume the
//! same state.

pub mod challenge;
pub mod data;
pub mod effects;
pub mod indicator;
pub mod mystery;
pub mod notebook;
pub mod protocol;
pub mod render;
pub mod scene;
pub mod session;
pub mod solver;
pub mod sound;
pub mod ui;
pub mod worker;

pub use render::install_scene_pipeline;
pub use ui::BenchScreen;
