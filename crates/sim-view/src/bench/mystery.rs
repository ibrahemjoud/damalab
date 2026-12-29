//! Mystery mode: hidden solution identified using tests the engine can run.

use std::collections::BTreeSet;

use serde::Deserialize;

use super::data::GameData;
use super::session::LabSetup;

/// One possible identity offered to the player.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MysteryCandidate {
    /// Stable candidate id.
    pub id: String,
    /// Display label.
    pub label: String,
    /// Neutral formula used by tests to prepare candidate solutions.
    pub formula: String,
}

/// One hidden mystery solution.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MysteryCase {
    /// Stable case id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Brief.
    pub brief: String,
    /// Initial vessel.
    pub vessel: String,
    /// Initial liquid fill.
    pub initial_fill_ml: f64,
    /// Hidden initial reagents.
    pub initial_reagents: Vec<MysteryReagent>,
    /// Correct candidate id.
    pub answer_id: String,
    /// Available test reagent bottles.
    #[serde(default)]
    pub available_bottles: Vec<String>,
    /// Available tools.
    #[serde(default)]
    pub available_tools: Vec<String>,
    /// Author note.
    #[serde(default)]
    pub note: String,
}

/// Initial hidden reagent amount.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MysteryReagent {
    /// Formula.
    pub formula: String,
    /// Moles.
    pub moles: f64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MysteryFile {
    schema_version: u32,
    set_by: String,
    note: String,
    mystery: Vec<MysteryCase>,
    candidate: Vec<MysteryCandidate>,
}

/// Validated mystery set.
#[derive(Debug, Clone, PartialEq)]
pub struct MysterySet {
    /// Author.
    pub set_by: String,
    /// Cases.
    pub cases: Vec<MysteryCase>,
    /// Candidate list shared by cases.
    pub candidates: Vec<MysteryCandidate>,
}

impl MysterySet {
    /// Load embedded mystery data.
    pub fn load_embedded(data: &GameData) -> Result<Self, String> {
        Self::parse(include_str!("../../../../data/game/mystery.toml"), data)
    }

    /// Parse and validate mystery data.
    pub fn parse(text: &str, data: &GameData) -> Result<Self, String> {
        let file: MysteryFile =
            toml::from_str(text).map_err(|error| format!("mystery.toml: {error}"))?;
        if file.schema_version != 1 {
            return Err(format!(
                "mystery.toml: unsupported schema_version {}",
                file.schema_version
            ));
        }
        if file.set_by.trim().is_empty() || file.note.trim().is_empty() {
            return Err("mystery.toml: set_by and note must not be empty".to_owned());
        }
        let mut candidate_ids = BTreeSet::new();
        for candidate in &file.candidate {
            if candidate.id.trim().is_empty() || !candidate_ids.insert(candidate.id.clone()) {
                return Err(format!(
                    "mystery.toml: duplicate or empty candidate `{}`",
                    candidate.id
                ));
            }
            if candidate.label.trim().is_empty() || candidate.formula.trim().is_empty() {
                return Err(format!(
                    "mystery.toml: candidate `{}` needs label and formula",
                    candidate.id
                ));
            }
        }
        let mut case_ids = BTreeSet::new();
        for case in &file.mystery {
            let prefix = format!("mystery.toml `{}`", case.id);
            if case.id.trim().is_empty() || !case_ids.insert(case.id.clone()) {
                return Err(format!("{prefix}: duplicate or empty id"));
            }
            let vessel = data
                .vessel(&case.vessel)
                .ok_or_else(|| format!("{prefix}: unknown vessel `{}`", case.vessel))?;
            if !case.initial_fill_ml.is_finite()
                || case.initial_fill_ml < 0.0
                || case.initial_fill_ml > vessel.capacity_ml + 1.0e-9
            {
                return Err(format!("{prefix}: initial fill does not fit vessel"));
            }
            if case.initial_reagents.is_empty() {
                return Err(format!(
                    "{prefix}: hidden initial solution must not be empty"
                ));
            }
            for reagent in &case.initial_reagents {
                if reagent.formula.trim().is_empty()
                    || !reagent.moles.is_finite()
                    || reagent.moles <= 0.0
                {
                    return Err(format!("{prefix}: invalid hidden reagent"));
                }
            }
            if !candidate_ids.contains(&case.answer_id) {
                return Err(format!(
                    "{prefix}: answer_id `{}` is not a candidate",
                    case.answer_id
                ));
            }
            for bottle in &case.available_bottles {
                if data.bottle(bottle).is_none() {
                    return Err(format!("{prefix}: unknown bottle `{bottle}`"));
                }
            }
            for tool in &case.available_tools {
                if ![
                    "ph_probe",
                    "thermometer",
                    "burette",
                    "pipettes",
                    "solids",
                    "gas_valve",
                    "stirrer",
                    "hotplate",
                    "waste",
                ]
                .contains(&tool.as_str())
                {
                    return Err(format!("{prefix}: unknown tool `{tool}`"));
                }
            }
        }
        if file.mystery.is_empty() {
            return Err("mystery.toml: at least one mystery case is required".to_owned());
        }
        Ok(Self {
            set_by: file.set_by,
            cases: file.mystery,
            candidates: file.candidate,
        })
    }

    /// Candidate by id.
    #[must_use]
    pub fn candidate(&self, id: &str) -> Option<&MysteryCandidate> {
        self.candidates.iter().find(|candidate| candidate.id == id)
    }
}

impl MysteryCase {
    /// Initial setup for this mystery.
    pub fn setup(&self, data: &GameData) -> Result<LabSetup, String> {
        LabSetup::with_load(
            data,
            &self.vessel,
            self.initial_fill_ml,
            self.initial_reagents
                .iter()
                .map(|reagent| (reagent.formula.clone(), reagent.moles))
                .collect(),
            Vec::new(),
        )
    }

    /// Whether a bottle is available for tests.
    #[must_use]
    pub fn bottle_available(&self, bottle_id: &str) -> bool {
        self.available_bottles.iter().any(|id| id == bottle_id)
    }

    /// Whether a tool is available for tests.
    #[must_use]
    pub fn tool_available(&self, tool: &str) -> bool {
        self.available_tools.iter().any(|id| id == tool)
    }

    /// Compare a player's identification to the hidden answer.
    #[must_use]
    pub fn identifies(&self, candidate_id: &str) -> bool {
        self.answer_id == candidate_id
    }
}

/// Configured initial setup for a mystery bench.
pub fn mystery_setup(data: &GameData, case: &MysteryCase) -> Result<LabSetup, String> {
    case.setup(data)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::protocol::{EngineInput, ReagentAddition};
    use crate::bench::solver::SolverEngine;

    fn solve(engine: &SolverEngine, input: EngineInput) -> crate::bench::protocol::EngineScience {
        engine.solve(&input).unwrap()
    }

    #[test]
    fn mystery_data_loads_and_every_answer_is_a_candidate() {
        let data = GameData::load_embedded().unwrap();
        let set = MysterySet::load_embedded(&data).unwrap();
        assert_eq!(set.cases.len(), 5);
        assert_eq!(set.candidates.len(), 5);
        for case in &set.cases {
            assert!(set.candidate(&case.answer_id).is_some());
            assert!(case.identifies(&case.answer_id));
            assert!(!case.identifies("definitely_not_it"));
        }
    }

    #[test]
    fn engine_tests_distinguish_all_candidates_without_faking_results() {
        let data = GameData::load_embedded().unwrap();
        let set = MysterySet::load_embedded(&data).unwrap();
        let engine = SolverEngine::load_embedded().unwrap();
        let mut signatures = Vec::new();
        for candidate in &set.candidates {
            let base = EngineInput {
                water_mass_kg: 0.099_7,
                additions: vec![ReagentAddition {
                    formula: candidate.formula.clone(),
                    amount_mol: 0.001,
                }],
                temperature_k: 298.15,
                pressure_pa: 100_000.0,
                gas_volume_m3: 0.000_15,
                initial_gases: Vec::new(),
            };
            let initial = solve(&engine, base.clone());
            let ph = initial.ph.unwrap();
            let acid = ph < 4.0;
            let neutral = (6.0..=8.0).contains(&ph);
            let basic = ph > 10.0;
            // Test 1: add a small amount of AgNO3 -> AgCl precipitate only if chloride is present.
            let mut with_silver = base.clone();
            with_silver.additions.push(ReagentAddition {
                formula: "AgNO3".to_owned(),
                amount_mol: 0.0005,
            });
            let silver = solve(&engine, with_silver);
            let agcl = silver
                .phases
                .iter()
                .find(|phase| phase.id == "cerargyrite")
                .is_some_and(|phase| phase.final_amount_mol > 1.0e-8);
            // Test 2: add CaCl2 -> calcite precipitate only if carbonate is present.
            let mut with_calcium = base;
            with_calcium.additions.push(ReagentAddition {
                formula: "CaCl2".to_owned(),
                amount_mol: 0.0005,
            });
            let calcium = solve(&engine, with_calcium);
            let calcite = calcium
                .phases
                .iter()
                .find(|phase| phase.id == "calcite")
                .is_some_and(|phase| phase.final_amount_mol > 1.0e-8);
            let signature = (acid, neutral, basic, agcl, calcite);
            signatures.push((candidate.id.clone(), signature, ph));
        }
        let unique: BTreeSet<_> = signatures
            .iter()
            .map(|(_, signature, _)| *signature)
            .collect();
        assert_eq!(unique.len(), signatures.len(), "signatures: {signatures:?}");
        let acid_silver = signatures
            .iter()
            .filter(|(_, signature, _)| signature.0 && signature.3)
            .count();
        assert_eq!(acid_silver, 1);
    }
}
