//! Offline molecule lookup and structure-based property estimation pipeline.
//!
//! Tiers: database lookup across approved catalogs -> structure-based Joback
//! group-contribution estimation -> optional native quantum adapter ->
//! explicit `Unknown` with reasons. No runtime network access is used.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::catalog::{ThermoCatalog, parse_species_token};
use crate::formula::normalize_element_symbol;
use crate::joback_data::JOBACK_GROUPS;
use crate::schema::{AccuracyLabel, Phase};

// Local molecular constants (used only in explicitly estimated/derived
// quantities and documented in the returned record).
/// Tier that produced the returned molecule information.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MoleculeTier {
    /// Matched an approved catalog record.
    Database,
    /// Structure-based group-contribution estimation.
    Estimated,
    /// Optional quantum calculation.
    Quantum,
    /// No tier produced a result.
    Unknown,
}

/// Kind of input detected by the pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MoleculeInputKind {
    /// Elemental formula.
    Formula,
    /// Chemical name.
    Name,
    /// SMILES structure string.
    Smiles,
    /// Raw molecular graph/XYZ input not interpreted by the estimator.
    Other,
}

/// One catalog match returned by database lookup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DatabaseMatch {
    /// Catalog id.
    pub catalog_id: String,
    /// Catalog species id.
    pub species_id: String,
    /// Species name.
    pub name: String,
    /// Formula.
    pub formula: String,
    /// Charge.
    pub charge: i32,
    /// Phase in catalog.
    pub phase: Phase,
    /// How the query matched (`exact_id`, `exact_name`, `formula`).
    pub match_kind: String,
    /// Catalog source id.
    pub source: String,
    /// Optional source line.
    #[serde(default)]
    pub source_line: Option<u32>,
    /// Optional standard molar Gibbs energy from catalog data.
    #[serde(default)]
    pub standard_gibbs_j_per_mol: Option<f64>,
    /// Optional standard molar enthalpy from catalog data.
    #[serde(default)]
    pub standard_enthalpy_j_per_mol: Option<f64>,
    /// True when NASA Gibbs polynomial intervals are present.
    pub has_nasa_intervals: bool,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Optional note.
    #[serde(default)]
    pub note: Option<String>,
}

/// One group count in a Joback estimation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobackGroupCount {
    /// Joback group id.
    pub group_id: u8,
    /// Group name.
    pub name: String,
    /// Count in the molecule.
    pub count: u32,
}

/// Joback structure-based estimation result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct JobackEstimation {
    /// Normalized SMILES used as input.
    pub smiles: String,
    /// Formula derived from the parsed graph.
    pub formula: String,
    /// Charge derived from the parsed graph.
    pub charge: i32,
    /// Element counts including implicit hydrogen.
    pub composition: BTreeMap<String, u32>,
    /// Joback group counts.
    pub groups: Vec<JobackGroupCount>,
    /// Estimated ideal-gas standard enthalpy of formation at 298.15 K (J/mol).
    #[serde(default)]
    pub formation_enthalpy_j_per_mol: Option<f64>,
    /// Estimated ideal-gas standard Gibbs energy of formation at 298.15 K (J/mol).
    #[serde(default)]
    pub formation_gibbs_j_per_mol: Option<f64>,
    /// Estimated ideal-gas heat-capacity polynomial coefficients
    /// `[a,b,c,d]` in J/(mol*K) with `Cp = a + b T + c T^2 + d T^3`.
    #[serde(default)]
    pub ideal_gas_cp_coefficients: Option<Vec<f64>>,
    /// Estimated normal boiling temperature (K).
    #[serde(default)]
    pub normal_boiling_temperature_k: Option<f64>,
    /// Estimated melting temperature (K).
    #[serde(default)]
    pub melting_temperature_k: Option<f64>,
    /// Estimated critical temperature (K).
    #[serde(default)]
    pub critical_temperature_k: Option<f64>,
    /// Estimated critical pressure (Pa).
    #[serde(default)]
    pub critical_pressure_pa: Option<f64>,
    /// Estimated critical volume (m3/mol).
    #[serde(default)]
    pub critical_volume_m3_per_mol: Option<f64>,
    /// Estimated enthalpy of fusion at melting point (J/mol).
    #[serde(default)]
    pub fusion_enthalpy_j_per_mol: Option<f64>,
    /// Estimated enthalpy of vaporization at normal boiling point (J/mol).
    #[serde(default)]
    pub vaporization_enthalpy_j_per_mol: Option<f64>,
    /// Method description.
    pub method: String,
    /// Accuracy label (`estimated`).
    pub accuracy: AccuracyLabel,
    /// Applicability domain and limitations.
    pub applicability: String,
    /// Parameter source and licence.
    pub parameter_source: String,
    /// Warnings.
    pub warnings: Vec<String>,
}

/// Optional native quantum adapter result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuantumResult {
    /// Whether a quantum calculation was run.
    pub attempted: bool,
    /// Whether a result was obtained.
    pub available: bool,
    /// Tool name when executed.
    #[serde(default)]
    pub tool: Option<String>,
    /// Method label.
    pub method: String,
    /// Raw total energy in hartree when parsed, otherwise `None`.
    #[serde(default)]
    pub total_energy_hartree: Option<f64>,
    /// Raw total energy in joules when parsed.
    #[serde(default)]
    pub total_energy_j: Option<f64>,
    /// Reason when unavailable or failed.
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
    /// Scope/assumption note.
    pub note: String,
}

/// Complete tiered molecule pipeline result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MoleculeAnalysis {
    /// Original query string.
    pub input: String,
    /// Detected input kind.
    pub input_kind: MoleculeInputKind,
    /// Tier that produced the main result.
    pub tier: MoleculeTier,
    /// Normalized formula when determinable.
    #[serde(default)]
    pub formula: Option<String>,
    /// Charge when determinable.
    #[serde(default)]
    pub charge: Option<i32>,
    /// Element symbols when determinable.
    #[serde(default)]
    pub elements: Vec<String>,
    /// Database matches (exact or formula candidates).
    #[serde(default)]
    pub database_matches: Vec<DatabaseMatch>,
    /// Structure-based estimation result.
    #[serde(default)]
    pub estimation: Option<JobackEstimation>,
    /// Optional quantum adapter result.
    pub quantum: QuantumResult,
    /// Structured reasons when the overall tier is `unknown`.
    #[serde(default)]
    pub unknown_reasons: Vec<String>,
    /// Accuracy label of the main result.
    pub accuracy: AccuracyLabel,
    /// Explicit statement of scope.
    pub scope_note: String,
}

#[derive(Debug, Clone)]
struct Atom {
    element: String,
    aromatic: bool,
    charge: i32,
    explicit_h: Option<u32>,
}

#[derive(Debug, Clone)]
struct Bond {
    a: usize,
    b: usize,
    order: f64,
}

#[derive(Debug, Clone)]
struct MoleculeGraph {
    smiles: String,
    atoms: Vec<Atom>,
    bonds: Vec<Bond>,
    hydrogen_counts: Vec<u32>,
    ring_atoms: BTreeSet<usize>,
}

fn typical_valence(element: &str, charge: i32, aromatic: bool) -> u32 {
    if aromatic {
        return match element {
            "C" => 4,
            "N" => 3,
            "O" => 2,
            "S" => 2,
            _ => 0,
        };
    }
    match element {
        "H" => 1,
        "B" => 3,
        "C" => 4,
        "N" => match charge {
            1 => 4,
            -1 => 2,
            _ => 3,
        },
        "O" => match charge {
            1 => 3,
            -1 => 1,
            _ => 2,
        },
        "P" => 3,
        "S" => 2,
        "F" | "Cl" | "Br" | "I" => 1,
        _ => 0,
    }
}

fn parse_smiles_atom(token: &str) -> Result<Atom, String> {
    let bracket = token.starts_with('[');
    let inner = if bracket {
        token
            .strip_prefix('[')
            .and_then(|value| value.strip_suffix(']'))
            .ok_or_else(|| format!("unclosed bracket atom `{token}`"))?
    } else {
        token
    };
    if inner.is_empty() {
        return Err("empty atom token".to_owned());
    }
    let chars: Vec<char> = inner.chars().collect();
    let mut index = 0usize;
    // Skip isotope digits and chirality markers.
    while index < chars.len() && chars[index].is_ascii_digit() {
        index += 1;
    }
    while index < chars.len() && matches!(chars[index], '@' | '+' | '-' | '\\' | '/') {
        if chars[index] == '@' {
            index += 1;
            if index < chars.len() && chars[index] == '@' {
                index += 1;
            }
        } else {
            break;
        }
    }
    if index >= chars.len() {
        return Err(format!("missing element in atom `{token}`"));
    }
    let first = chars[index];
    let aromatic = first.is_ascii_lowercase();
    let mut element = first.to_ascii_uppercase().to_string();
    index += 1;
    if index < chars.len() && chars[index].is_ascii_lowercase() {
        element.push(chars[index]);
        index += 1;
    }
    let Some(canonical) = normalize_element_symbol(&element) else {
        return Err(format!("unsupported element `{element}` in atom `{token}`"));
    };
    element = canonical.to_owned();
    if aromatic && !matches!(element.as_str(), "C" | "N" | "O" | "S" | "P" | "B") {
        return Err(format!("unsupported aromatic atom `{token}`"));
    }
    let mut explicit_h: Option<u32> = None;
    let mut charge = 0i32;
    while index < chars.len() {
        let ch = chars[index];
        if ch == 'H' {
            index += 1;
            let mut digits = String::new();
            while index < chars.len() && chars[index].is_ascii_digit() {
                digits.push(chars[index]);
                index += 1;
            }
            explicit_h = Some(if digits.is_empty() {
                1
            } else {
                digits
                    .parse::<u32>()
                    .map_err(|_| format!("invalid H count in `{token}`"))?
            });
        } else if ch == '+' || ch == '-' {
            let sign = if ch == '+' { 1 } else { -1 };
            index += 1;
            let mut digits = String::new();
            while index < chars.len() && chars[index].is_ascii_digit() {
                digits.push(chars[index]);
                index += 1;
            }
            let magnitude = if digits.is_empty() {
                1
            } else {
                digits
                    .parse::<i32>()
                    .map_err(|_| format!("invalid charge in `{token}`"))?
            };
            charge += sign * magnitude;
        } else if ch == ':' {
            // Atom class/map annotation; ignore numeric suffix.
            index += 1;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
        } else if ch == '@' {
            index += 1;
            if index < chars.len() && chars[index] == '@' {
                index += 1;
            }
        } else {
            return Err(format!("unsupported bracket atom syntax in `{token}`"));
        }
    }
    if !bracket && explicit_h.is_some() {
        return Err("implicit SMILES atoms must not carry explicit H".to_owned());
    }
    Ok(Atom {
        element,
        aromatic,
        charge,
        explicit_h,
    })
}

fn parse_smiles(smiles: &str) -> Result<MoleculeGraph, String> {
    let trimmed = smiles.trim();
    if trimmed.is_empty() {
        return Err("empty SMILES".to_owned());
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut index = 0usize;
    let mut atoms: Vec<Atom> = Vec::new();
    let mut bonds: Vec<Bond> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut current: Option<usize> = None;
    let mut pending_bond: Option<(f64, bool)> = None;
    let mut ring_open: BTreeMap<u32, (usize, Option<(f64, bool)>)> = BTreeMap::new();
    let mut fragments = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        match ch {
            '.' => {
                current = None;
                pending_bond = None;
                fragments += 1;
                index += 1;
            }
            '(' => {
                let Some(atom) = current else {
                    return Err("branch without preceding atom".to_owned());
                };
                stack.push(atom);
                index += 1;
            }
            ')' => {
                let Some(parent) = stack.pop() else {
                    return Err("unmatched `)`".to_owned());
                };
                current = Some(parent);
                pending_bond = None;
                index += 1;
            }
            '-' | '=' | '#' | ':' | '/' | '\\' => {
                let (order, aromatic) = match ch {
                    '-' | '/' | '\\' => (1.0, false),
                    '=' => (2.0, false),
                    '#' => (3.0, false),
                    ':' => (1.5, true),
                    _ => unreachable!(),
                };
                pending_bond = Some((order, aromatic));
                index += 1;
            }
            '0'..='9' | '%' => {
                let ring_number = if ch == '%' {
                    if index + 2 >= chars.len() {
                        return Err("truncated %nn ring closure".to_owned());
                    }
                    let text: String = chars[index + 1..index + 3].iter().collect();
                    let value: u32 = text
                        .parse()
                        .map_err(|_| format!("invalid ring closure `%{text}`"))?;
                    index += 3;
                    value
                } else {
                    let value = ch.to_digit(10).unwrap_or(0);
                    index += 1;
                    value
                };
                let Some(atom) = current else {
                    return Err("ring closure without preceding atom".to_owned());
                };
                if let Some((other, saved_bond)) = ring_open.remove(&ring_number) {
                    if other == atom {
                        return Err("self ring bond".to_owned());
                    }
                    let bond = pending_bond.take().or(saved_bond).unwrap_or_else(|| {
                        if atoms[atom].aromatic && atoms[other].aromatic {
                            (1.5, true)
                        } else {
                            (1.0, false)
                        }
                    });
                    bonds.push(Bond {
                        a: atom,
                        b: other,
                        order: bond.0,
                    });
                } else {
                    ring_open.insert(ring_number, (atom, pending_bond.take()));
                }
                pending_bond = None;
            }
            '[' => {
                let start = index;
                index += 1;
                while index < chars.len() && chars[index] != ']' {
                    index += 1;
                }
                if index >= chars.len() {
                    return Err("unclosed bracket atom".to_owned());
                }
                index += 1;
                let token: String = chars[start..index].iter().collect();
                let atom = parse_smiles_atom(&token)?;
                let new_index = atoms.len();
                atoms.push(atom);
                if let Some(previous) = current {
                    let bond = pending_bond.take().unwrap_or_else(|| {
                        if atoms[previous].aromatic && atoms[new_index].aromatic {
                            (1.5, true)
                        } else {
                            (1.0, false)
                        }
                    });
                    bonds.push(Bond {
                        a: previous,
                        b: new_index,
                        order: bond.0,
                    });
                }
                current = Some(new_index);
            }
            ch if ch.is_ascii_alphabetic() => {
                let start = index;
                index += 1;
                if index < chars.len()
                    && ((ch == 'C' && chars[index] == 'l') || (ch == 'B' && chars[index] == 'r'))
                {
                    index += 1;
                }
                let token: String = chars[start..index].iter().collect();
                let atom = parse_smiles_atom(&token)?;
                let new_index = atoms.len();
                atoms.push(atom);
                if let Some(previous) = current {
                    let bond = pending_bond.take().unwrap_or_else(|| {
                        if atoms[previous].aromatic && atoms[new_index].aromatic {
                            (1.5, true)
                        } else {
                            (1.0, false)
                        }
                    });
                    bonds.push(Bond {
                        a: previous,
                        b: new_index,
                        order: bond.0,
                    });
                }
                current = Some(new_index);
            }
            other => return Err(format!("unsupported SMILES character `{other}`")),
        }
    }
    if !stack.is_empty() {
        return Err("unclosed branch parenthesis".to_owned());
    }
    if !ring_open.is_empty() {
        return Err("unclosed ring closure".to_owned());
    }
    if fragments > 0 || atoms.is_empty() {
        return Err("multi-fragment or empty SMILES is not supported for estimation".to_owned());
    }
    for bond in &bonds {
        if bond.a == bond.b {
            return Err("self bond in molecule".to_owned());
        }
    }
    // Determine ring atoms via non-bridge bond detection.
    let mut ring_atoms = BTreeSet::new();
    for (edge_index, bond) in bonds.iter().enumerate() {
        let mut visited = vec![false; atoms.len()];
        let mut stack_nodes = vec![bond.a];
        visited[bond.a] = true;
        let mut reachable = false;
        while let Some(node) = stack_nodes.pop() {
            if node == bond.b {
                reachable = true;
                break;
            }
            for (other_index, other_bond) in bonds.iter().enumerate() {
                if other_index == edge_index {
                    continue;
                }
                let next = if other_bond.a == node && !visited[other_bond.b] {
                    Some(other_bond.b)
                } else if other_bond.b == node && !visited[other_bond.a] {
                    Some(other_bond.a)
                } else {
                    None
                };
                if let Some(next) = next {
                    visited[next] = true;
                    stack_nodes.push(next);
                }
            }
        }
        if reachable {
            ring_atoms.insert(bond.a);
            ring_atoms.insert(bond.b);
        }
    }
    // Compute implicit hydrogens.
    let mut hydrogen_counts = vec![0u32; atoms.len()];
    for (atom_index, atom) in atoms.iter().enumerate() {
        if let Some(explicit) = atom.explicit_h {
            hydrogen_counts[atom_index] = explicit;
            continue;
        }
        let bond_sum: f64 = bonds
            .iter()
            .filter(|bond| bond.a == atom_index || bond.b == atom_index)
            .map(|bond| bond.order)
            .sum();
        if atom.aromatic {
            let count = match atom.element.as_str() {
                "C" => (4.0 - bond_sum).max(0.0).round() as u32,
                "N" => {
                    if ring_atoms.contains(&atom_index) && bond_sum <= 3.0 {
                        0
                    } else {
                        (3.0 - bond_sum).max(0.0).round() as u32
                    }
                }
                "O" | "S" => 0,
                "B" => (3.0 - bond_sum).max(0.0).round() as u32,
                _ => 0,
            };
            hydrogen_counts[atom_index] = count;
        } else {
            let valence = f64::from(typical_valence(&atom.element, atom.charge, false));
            hydrogen_counts[atom_index] = (valence - bond_sum).max(0.0).round() as u32;
        }
    }
    Ok(MoleculeGraph {
        smiles: trimmed.to_owned(),
        atoms,
        bonds,
        hydrogen_counts,
        ring_atoms,
    })
}

impl MoleculeGraph {
    fn composition_with_hydrogen(&self) -> BTreeMap<String, u32> {
        let mut composition = BTreeMap::new();
        for (index, atom) in self.atoms.iter().enumerate() {
            *composition.entry(atom.element.clone()).or_insert(0u32) += 1;
            let hydrogens = self.hydrogen_counts[index];
            if hydrogens > 0 {
                *composition.entry("H".to_owned()).or_insert(0u32) += hydrogens;
            }
        }
        composition
    }

    fn charge(&self) -> i32 {
        self.atoms.iter().map(|atom| atom.charge).sum()
    }

    fn neighbors(&self, atom: usize) -> Vec<(usize, f64)> {
        let mut result = Vec::new();
        for bond in &self.bonds {
            if bond.a == atom {
                result.push((bond.b, bond.order));
            } else if bond.b == atom {
                result.push((bond.a, bond.order));
            }
        }
        result
    }
}

fn classify_joback_groups(graph: &MoleculeGraph) -> Result<BTreeMap<u8, u32>, String> {
    let mut counts: BTreeMap<u8, u32> = BTreeMap::new();
    let mut assigned = vec![false; graph.atoms.len()];
    let add = |counts: &mut BTreeMap<u8, u32>, id: u8| {
        *counts.entry(id).or_insert(0) += 1;
    };
    for (index, atom) in graph.atoms.iter().enumerate() {
        if assigned[index] {
            continue;
        }
        let neighbors = graph.neighbors(index);
        let h = graph.hydrogen_counts[index];
        match atom.element.as_str() {
            "F" => {
                add(&mut counts, 16);
                assigned[index] = true;
            }
            "Cl" => {
                add(&mut counts, 17);
                assigned[index] = true;
            }
            "Br" => {
                add(&mut counts, 18);
                assigned[index] = true;
            }
            "I" => {
                add(&mut counts, 19);
                assigned[index] = true;
            }
            "B" | "P" | "Si" | "Se" | "As" => {
                return Err(format!(
                    "element `{}` has no Joback group parameter",
                    atom.element
                ));
            }
            "O" => {
                if neighbors.len() == 1 && neighbors[0].1 >= 1.9 {
                    // Carbonyl oxygen handled with its carbon unless attached to
                    // an unhandled atom.
                    let carbon = neighbors[0].0;
                    if graph.atoms[carbon].element == "C" {
                        continue;
                    }
                    add(&mut counts, 29);
                    assigned[index] = true;
                    continue;
                }
                if neighbors.len() != 2 && neighbors.len() != 1 {
                    return Err("unsupported oxygen connectivity".to_owned());
                }
                if h > 0 {
                    let neighbor = neighbors[0].0;
                    if graph.atoms[neighbor].aromatic && graph.atoms[neighbor].element == "C" {
                        add(&mut counts, 21);
                    } else {
                        add(&mut counts, 20);
                    }
                } else if neighbors.len() == 2 {
                    let carbonyl = neighbors.iter().any(|(other, _)| {
                        let other_atom = &graph.atoms[*other];
                        other_atom.element == "C"
                            && graph.neighbors(*other).iter().any(|(n2, order2)| {
                                *n2 != index && *order2 >= 1.9 && graph.atoms[*n2].element == "O"
                            })
                    });
                    if carbonyl {
                        // Ester/acid oxygen is counted with carbonyl carbon.
                        continue;
                    }
                    if graph.ring_atoms.contains(&index) {
                        add(&mut counts, 23);
                    } else {
                        add(&mut counts, 22);
                    }
                } else {
                    add(&mut counts, 29);
                }
                assigned[index] = true;
            }
            "S" => {
                if h > 0 {
                    add(&mut counts, 39);
                } else if neighbors.len() == 2 {
                    if graph.ring_atoms.contains(&index) {
                        add(&mut counts, 41);
                    } else {
                        add(&mut counts, 40);
                    }
                } else {
                    return Err("unsupported sulfur connectivity for Joback".to_owned());
                }
                assigned[index] = true;
            }
            "N" => {
                let oxygen_neighbors = neighbors
                    .iter()
                    .filter(|(other, _)| graph.atoms[*other].element == "O")
                    .count();
                if oxygen_neighbors >= 2 && h == 0 {
                    add(&mut counts, 38);
                    assigned[index] = true;
                    for (other, _) in &neighbors {
                        if graph.atoms[*other].element == "O" {
                            assigned[*other] = true;
                        }
                    }
                    continue;
                }
                let triple_carbon = neighbors
                    .iter()
                    .any(|(other, order)| *order >= 2.5 && graph.atoms[*other].element == "C");
                if triple_carbon {
                    add(&mut counts, 37);
                    assigned[index] = true;
                    for (other, order) in &neighbors {
                        if *order >= 2.5 && graph.atoms[*other].element == "C" {
                            assigned[*other] = true;
                        }
                    }
                    continue;
                }
                if atom.aromatic {
                    if h > 0 {
                        add(&mut counts, 32);
                    } else {
                        add(&mut counts, 35);
                    }
                } else if h >= 2 {
                    add(&mut counts, 30);
                } else if h == 1 {
                    if neighbors.iter().any(|(_, order)| *order >= 1.9) {
                        add(&mut counts, 36);
                    } else if graph.ring_atoms.contains(&index) {
                        add(&mut counts, 32);
                    } else {
                        add(&mut counts, 31);
                    }
                } else if neighbors.iter().any(|(_, order)| *order >= 1.9) {
                    if graph.ring_atoms.contains(&index) {
                        add(&mut counts, 35);
                    } else {
                        add(&mut counts, 34);
                    }
                } else {
                    add(&mut counts, 33);
                }
                assigned[index] = true;
            }
            "C" => {
                let double_oxygen = neighbors
                    .iter()
                    .find(|(other, order)| *order >= 1.9 && graph.atoms[*other].element == "O");
                if let Some((oxygen, _)) = double_oxygen {
                    let single_oxygens: Vec<usize> = neighbors
                        .iter()
                        .filter(|(other, order)| {
                            *order < 1.9 && *order > 0.9 && graph.atoms[*other].element == "O"
                        })
                        .map(|(other, _)| *other)
                        .collect();
                    if !single_oxygens.is_empty() {
                        let has_acid_h = single_oxygens
                            .iter()
                            .any(|oxygen| graph.hydrogen_counts[*oxygen] > 0);
                        if has_acid_h {
                            add(&mut counts, 27);
                        } else {
                            add(&mut counts, 28);
                        }
                        assigned[index] = true;
                        assigned[*oxygen] = true;
                        for oxygen in single_oxygens {
                            assigned[oxygen] = true;
                        }
                        continue;
                    }
                    assigned[index] = true;
                    assigned[*oxygen] = true;
                    if atom.aromatic {
                        return Err("aromatic carbonyl carbon not supported".to_owned());
                    }
                    if h >= 1 {
                        add(&mut counts, 26);
                    } else if graph.ring_atoms.contains(&index) {
                        add(&mut counts, 25);
                    } else {
                        add(&mut counts, 24);
                    }
                    continue;
                }
                // Nitrile carbon.
                let triple_n = neighbors
                    .iter()
                    .any(|(other, order)| *order >= 2.5 && graph.atoms[*other].element == "N");
                if triple_n {
                    add(&mut counts, 37);
                    assigned[index] = true;
                    for (other, order) in &neighbors {
                        if *order >= 2.5 && graph.atoms[*other].element == "N" {
                            assigned[*other] = true;
                        }
                    }
                    continue;
                }
                if atom.aromatic {
                    add(&mut counts, if h >= 1 { 14 } else { 15 });
                    assigned[index] = true;
                    continue;
                }
                let max_order = neighbors
                    .iter()
                    .map(|(_, order)| *order)
                    .fold(0.0_f64, f64::max);
                let double_bonds = neighbors.iter().filter(|(_, order)| *order >= 1.9).count();
                if neighbors.iter().any(|(_, order)| *order >= 2.5) {
                    add(&mut counts, if h >= 1 { 9 } else { 10 });
                } else if double_bonds >= 2 && h == 0 {
                    add(&mut counts, 8);
                } else if max_order >= 1.9 {
                    if graph.ring_atoms.contains(&index) {
                        add(&mut counts, if h >= 1 { 14 } else { 15 });
                    } else if h >= 2 {
                        add(&mut counts, 5);
                    } else if h == 1 {
                        add(&mut counts, 6);
                    } else {
                        add(&mut counts, 7);
                    }
                } else if graph.ring_atoms.contains(&index) {
                    match h {
                        0 => add(&mut counts, 13),
                        1 => add(&mut counts, 12),
                        _ => add(&mut counts, 11),
                    }
                } else {
                    match h {
                        0 => add(&mut counts, 4),
                        1 => add(&mut counts, 3),
                        2 => add(&mut counts, 2),
                        _ => add(&mut counts, 1),
                    }
                }
                assigned[index] = true;
            }
            other => {
                return Err(format!(
                    "unsupported element `{other}` for Joback estimation"
                ));
            }
        }
    }
    // Any unassigned non-H atom means the fragmentation was incomplete.
    let unassigned: Vec<String> = graph
        .atoms
        .iter()
        .enumerate()
        .filter(|(index, _)| !assigned[*index])
        .map(|(_, atom)| atom.element.clone())
        .collect();
    if !unassigned.is_empty() && !unassigned.iter().all(|element| element == "O") {
        return Err(format!(
            "Joback fragmentation incomplete: unassigned atoms {unassigned:?}"
        ));
    }
    Ok(counts)
}

fn group_data(id: u8) -> Result<&'static crate::joback_data::JobackGroupData, String> {
    JOBACK_GROUPS
        .iter()
        .find(|group| group.id == id)
        .ok_or_else(|| format!("missing Joback group {id}"))
}

fn sum_optional(
    counts: &BTreeMap<u8, u32>,
    getter: impl Fn(&crate::joback_data::JobackGroupData) -> Option<f64>,
) -> Option<f64> {
    let mut total = 0.0;
    for (id, count) in counts {
        let value = getter(group_data(*id).ok()?)?;
        total += value * f64::from(*count);
    }
    Some(total)
}

/// Estimate properties from a SMILES structure using Joback-Reid groups.
pub fn estimate_from_smiles(smiles: &str) -> Result<JobackEstimation, String> {
    let graph = parse_smiles(smiles)?;
    let composition = graph.composition_with_hydrogen();
    let charge = graph.charge();
    let counts = classify_joback_groups(&graph)?;
    if counts.is_empty() {
        return Err("no Joback groups matched".to_owned());
    }
    let total_atoms: u32 = composition.values().sum();
    let groups: Vec<JobackGroupCount> = counts
        .iter()
        .map(|(id, count)| -> Result<JobackGroupCount, String> {
            let data = group_data(*id)?;
            Ok(JobackGroupCount {
                group_id: *id,
                name: data.name.to_owned(),
                count: *count,
            })
        })
        .collect::<Result<_, _>>()?;
    let hf_kj = sum_optional(&counts, |g| g.hform).map(|sum| 68.29 + sum);
    let gf_kj = sum_optional(&counts, |g| g.gform).map(|sum| 53.88 + sum);
    let cp_a = sum_optional(&counts, |g| g.cpa).map(|sum| sum - 37.93);
    let cp_b = sum_optional(&counts, |g| g.cpb).map(|sum| sum + 0.210);
    let cp_c = sum_optional(&counts, |g| g.cpc).map(|sum| sum - 3.91e-4);
    let cp_d = sum_optional(&counts, |g| g.cpd).map(|sum| sum + 2.06e-7);
    let cp_coeffs = match (cp_a, cp_b, cp_c, cp_d) {
        (Some(a), Some(b), Some(c), Some(d)) => Some(vec![a, b, c, d]),
        _ => None,
    };
    let tb = sum_optional(&counts, |g| g.tb).map(|sum| 198.2 + sum);
    let tm = sum_optional(&counts, |g| g.tm).map(|sum| 122.5 + sum);
    let tc = match (tb, sum_optional(&counts, |g| g.tc)) {
        (Some(tb), Some(sum)) => {
            let denominator = 0.584 + 0.965 * sum - sum * sum;
            (denominator > 0.0).then_some(tb / denominator)
        }
        _ => None,
    };
    let pc = sum_optional(&counts, |g| g.pc).and_then(|sum| {
        let base = 0.113 + 0.0032 * f64::from(total_atoms) - sum;
        (base > 0.0).then_some(1.0 / (base * base) * 1.0e5)
    });
    let vc = sum_optional(&counts, |g| g.vc).map(|sum| (17.5 + sum) * 1.0e-6);
    let hfus = sum_optional(&counts, |g| g.hfus).map(|sum| (-0.88 + sum) * 1000.0);
    let hvap = sum_optional(&counts, |g| g.hvap).map(|sum| (15.3 + sum) * 1000.0);
    let formula = {
        let parsed: BTreeMap<String, u32> = composition.clone();
        format_composition(&parsed)
    };
    let mut warnings = vec![
        "Joback-Reid group contribution gives approximate ideal-gas/pure-component properties with typical average errors of roughly 2-4 kcal/mol for formation Gibbs/enthalpy; treat as estimated, not measured.".to_owned(),
        "The estimation does not provide aqueous solvation, pKa, redox potential, activity coefficients or kinetic rates; those remain Unknown unless separate validated data exist.".to_owned(),
    ];
    if charge != 0 {
        warnings.push("Ionic/charged structures are outside the validated Joback neutral-molecule domain; result should not be used as an aqueous ion property.".to_owned());
    }
    Ok(JobackEstimation {
        smiles: graph.smiles.clone(),
        formula,
        charge,
        composition,
        groups,
        formation_enthalpy_j_per_mol: hf_kj.map(|value| value * 1000.0),
        formation_gibbs_j_per_mol: gf_kj.map(|value| value * 1000.0),
        ideal_gas_cp_coefficients: cp_coeffs,
        normal_boiling_temperature_k: tb,
        melting_temperature_k: tm,
        critical_temperature_k: tc,
        critical_pressure_pa: pc,
        critical_volume_m3_per_mol: vc,
        fusion_enthalpy_j_per_mol: hfus,
        vaporization_enthalpy_j_per_mol: hvap,
        method: "Joback-Reid group contribution (41 groups; ideal-gas formation H/G, Cp polynomial, critical/phase-change estimates)".to_owned(),
        accuracy: AccuracyLabel::Estimated,
        applicability: "Neutral covalent organic molecules containing C/H/N/O/S/F/Cl/Br/I supported by the 41 Joback groups; not validated for ions, radicals, metals, polymers, aqueous solvation or non-ambient conditions.".to_owned(),
        parameter_source: "CalebBell/thermo MIT-licensed JOBACK_GROUPS table (retrieved 2026-12-29); Joback & Reid (1987) doi:10.1080/00986448708960487.".to_owned(),
        warnings,
    })
}

fn format_composition(composition: &BTreeMap<String, u32>) -> String {
    let mut items: Vec<(&str, u32)> = composition
        .iter()
        .map(|(element, count)| (element.as_str(), *count))
        .collect();
    let mut ordered = Vec::new();
    for special in ["C", "H"] {
        if let Some(position) = items.iter().position(|(element, _)| *element == special) {
            ordered.push(items.remove(position));
        }
    }
    items.sort_by(|a, b| a.0.cmp(b.0));
    ordered.extend(items);
    let mut text = String::new();
    for (element, count) in ordered {
        text.push_str(element);
        if count != 1 {
            text.push_str(&count.to_string());
        }
    }
    text
}

/// Look up a query in all supplied catalogs as an exact id/name or formula.
pub fn lookup_database(
    catalogs: &[&ThermoCatalog],
    query: &str,
) -> (Vec<DatabaseMatch>, Option<(String, i32)>) {
    let trimmed = query.trim();
    let parsed_formula = parse_species_token(trimmed).ok();
    let lower = trimmed.to_ascii_lowercase();
    let mut matches = Vec::new();
    for catalog in catalogs {
        for species in &catalog.species {
            let exact_id = species.id.eq_ignore_ascii_case(trimmed);
            let exact_name = species.name.to_ascii_lowercase() == lower;
            let formula_match =
                parsed_formula
                    .as_ref()
                    .is_some_and(|(_, composition, charge, is_electron)| {
                        !is_electron
                            && &species.composition == composition
                            && species.charge == *charge
                    });
            let match_kind = if exact_id {
                "exact_id"
            } else if exact_name {
                "exact_name"
            } else if formula_match {
                "formula"
            } else {
                continue;
            };
            matches.push(DatabaseMatch {
                catalog_id: catalog.catalog.id.clone(),
                species_id: species.id.clone(),
                name: species.name.clone(),
                formula: species.formula.clone(),
                charge: species.charge,
                phase: species.phase,
                match_kind: match_kind.to_owned(),
                source: species.source.clone(),
                source_line: species.source_line,
                standard_gibbs_j_per_mol: species.standard_gibbs_j_per_mol,
                standard_enthalpy_j_per_mol: species.standard_enthalpy_j_per_mol,
                has_nasa_intervals: !species.nasa_intervals.is_empty(),
                accuracy: species.accuracy,
                note: species.note.clone(),
            });
        }
    }
    let formula = parsed_formula
        .as_ref()
        .map(|(_, composition, charge, is_electron)| {
            if *is_electron {
                "e".to_owned()
            } else {
                let mut text = format_composition(composition);
                if *charge != 0 {
                    text.push_str(&charge.to_string());
                }
                text
            }
        });
    (
        matches,
        formula.map(|text| (text, parsed_formula.as_ref().map_or(0, |v| v.2))),
    )
}

/// Check whether a query looks like a SMILES string rather than a formula/name.
fn looks_like_smiles(input: &str) -> bool {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.strip_prefix("smiles:") {
        return !rest.trim().is_empty();
    }
    if trimmed.is_empty() {
        return false;
    }
    if trimmed
        .chars()
        .any(|ch| matches!(ch, '=' | '#' | '[' | ']' | '@' | '/' | '\\' | '.' | '~'))
    {
        return true;
    }
    // Aromatic SMILES symbols (lower-case c,n,o,s,p) at a position where a
    // formula parser would not accept a lower-case element suffix.
    let chars: Vec<char> = trimmed.chars().collect();
    for (index, ch) in chars.iter().enumerate() {
        if matches!(*ch, 'c' | 'n' | 'o' | 's' | 'p') {
            let after_upper = index > 0 && chars[index - 1].is_ascii_uppercase();
            if !after_upper {
                return true;
            }
        }
    }
    // Short organic-letter-only strings without counts are common SMILES
    // (CCO, CC, C=C); a formula parser would otherwise misread them as a
    // different elemental composition.
    let all_organic_letters = trimmed.chars().all(|ch| {
        matches!(
            ch,
            'C' | 'H' | 'N' | 'O' | 'S' | 'P' | 'F' | 'I' | 'B' | 'c' | 'n' | 'o' | 's' | 'p'
        )
    });
    if all_organic_letters && trimmed.len() >= 2 && !trimmed.chars().any(|ch| ch.is_ascii_digit()) {
        return true;
    }
    false
}

/// Probe an external native quantum engine without network access.
fn probe_quantum_engine() -> QuantumResult {
    #[cfg(target_arch = "wasm32")]
    {
        QuantumResult {
            attempted: false,
            available: false,
            tool: None,
            method: "none".to_owned(),
            total_energy_hartree: None,
            total_energy_j: None,
            unavailable_reason: Some(
                "quantum chemistry engines are not available in the WebAssembly build; use the database/estimation tiers or import a native result"
                    .to_owned(),
            ),
            accuracy: AccuracyLabel::Unknown,
            note: "No browser/WASM quantum engine is bundled.".to_owned(),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path_var = std::env::var_os("PATH");
        let mut found = None;
        if let Some(paths) = path_var {
            for directory in std::env::split_paths(&paths) {
                let candidate = directory.join("xtb");
                if candidate.is_file() {
                    found = Some(candidate);
                    break;
                }
            }
        }
        match found {
            Some(path) => QuantumResult {
                attempted: false,
                available: true,
                tool: Some(path.display().to_string()),
                method: "GFN2-xTB (external native tool detected; explicit calculation requires an XYZ geometry and is not run automatically)".to_owned(),
                total_energy_hartree: None,
                total_energy_j: None,
                unavailable_reason: None,
                accuracy: AccuracyLabel::Estimated,
                note: "External xTB binary detected on PATH. DamaLab did not run it automatically; a quantum tier call requires explicit structure coordinates and tool validation. Quantum total energies are raw model outputs, not formation Gibbs energies unless referenced and thermal corrections are documented.".to_owned(),
            },
            None => QuantumResult {
                attempted: false,
                available: false,
                tool: None,
                method: "none".to_owned(),
                total_energy_hartree: None,
                total_energy_j: None,
                unavailable_reason: Some(
                    "no native xTB executable found on PATH; optional quantum tier unavailable (no network download attempted)"
                        .to_owned(),
                ),
                accuracy: AccuracyLabel::Unknown,
                note: "Optional native adapter; WebAssembly has no quantum calculation tier.".to_owned(),
            },
        }
    }
}

/// Run the optional native GFN2-xTB calculation on an XYZ geometry.
///
/// WebAssembly returns explicit unavailability. No network access or automatic
/// tool installation is performed. The returned raw total energy is a model
/// output, not a formation Gibbs energy or a validated standard
/// thermochemical property, because reference-state and thermal corrections
/// are not computed here.
pub fn run_native_xtb(xyz_text: &str, charge: i32) -> QuantumResult {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (xyz_text, charge);
        QuantumResult {
            attempted: false,
            available: false,
            tool: None,
            method: "none".to_owned(),
            total_energy_hartree: None,
            total_energy_j: None,
            unavailable_reason: Some(
                "quantum calculation is not available in the WebAssembly build".to_owned(),
            ),
            accuracy: AccuracyLabel::Unknown,
            note: "No browser/WASM quantum engine is bundled.".to_owned(),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let trimmed = xyz_text.trim();
        if trimmed.is_empty() {
            return quantum_unavailable("XYZ geometry text is empty");
        }
        let lines: Vec<&str> = trimmed.lines().collect();
        let Ok(declared_atoms) = lines.first().unwrap_or(&"").trim().parse::<usize>() else {
            return quantum_unavailable("XYZ first line must be an atom count");
        };
        if declared_atoms == 0 || lines.len() < declared_atoms + 2 {
            return quantum_unavailable("XYZ geometry is malformed or truncated");
        }
        let probe = probe_quantum_engine();
        if !probe.available {
            return probe;
        }
        let executable = match probe.tool.clone() {
            Some(path) => path,
            None => return quantum_unavailable("xTB executable path unavailable"),
        };
        let unique = format!(
            "damalab-quantum-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        );
        let directory = std::env::temp_dir().join(unique);
        if let Err(error) = std::fs::create_dir_all(&directory) {
            return quantum_unavailable(&format!(
                "cannot create temporary quantum directory: {error}"
            ));
        }
        let input_path = directory.join("input.xyz");
        if let Err(error) = std::fs::write(&input_path, trimmed) {
            let _ = std::fs::remove_dir_all(&directory);
            return quantum_unavailable(&format!("cannot write XYZ input: {error}"));
        }
        let output = std::process::Command::new(&executable)
            .arg("input.xyz")
            .arg("--gfn")
            .arg("2")
            .arg("--chrg")
            .arg(charge.to_string())
            .current_dir(&directory)
            .output();
        let _ = std::fs::remove_dir_all(&directory);
        let output = match output {
            Ok(output) => output,
            Err(error) => {
                return quantum_unavailable(&format!("failed to execute xTB: {error}"));
            }
        };
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            return quantum_unavailable(&format!(
                "xTB exited with status {}: {}",
                output.status,
                stderr.chars().take(240).collect::<String>()
            ));
        }
        let mut energy = None;
        for line in stdout.lines() {
            if line.contains("TOTAL ENERGY")
                && let Some(value) = line
                    .split_whitespace()
                    .find_map(|token| token.parse::<f64>().ok())
            {
                energy = Some(value);
            }
        }
        let Some(energy) = energy else {
            return quantum_unavailable("xTB output contained no parseable TOTAL ENERGY line");
        };
        QuantumResult {
            attempted: true,
            available: true,
            tool: Some(executable),
            method: "GFN2-xTB single-point total energy (external native xTB)".to_owned(),
            total_energy_hartree: Some(energy),
            total_energy_j: Some(energy * 4.359_744_722_207_1e-18),
            unavailable_reason: None,
            accuracy: AccuracyLabel::Estimated,
            note: "Raw xTB single-point total energy only; not a formation Gibbs energy, no geometry optimisation/frequency/thermal/reference-state correction was performed, and the result is not used to override catalog thermodynamics.".to_owned(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn quantum_unavailable(reason: &str) -> QuantumResult {
    QuantumResult {
        attempted: true,
        available: false,
        tool: None,
        method: "GFN2-xTB (unavailable)".to_owned(),
        total_energy_hartree: None,
        total_energy_j: None,
        unavailable_reason: Some(reason.to_owned()),
        accuracy: AccuracyLabel::Unknown,
        note: "No quantum result was produced.".to_owned(),
    }
}

/// Run the tiered molecule pipeline: database, structure estimation, quantum
/// availability, then Unknown with explicit reasons.
pub fn analyze_molecule(catalogs: &[&ThermoCatalog], input: &str) -> MoleculeAnalysis {
    analyze_molecule_with_quantum(catalogs, input, None, 0)
}

/// Run the tiered pipeline, optionally executing the native quantum adapter on
/// an explicit XYZ geometry when no database/estimation tier applies.
pub fn analyze_molecule_with_quantum(
    catalogs: &[&ThermoCatalog],
    input: &str,
    xyz_geometry: Option<&str>,
    quantum_charge: i32,
) -> MoleculeAnalysis {
    let trimmed = input.trim();
    let query_text = trimmed.strip_prefix("smiles:").unwrap_or(trimmed).trim();
    let (matches, parsed_formula) = lookup_database(catalogs, query_text);
    let exact_database_match = matches
        .iter()
        .any(|item| item.match_kind == "exact_id" || item.match_kind == "exact_name");
    let formula_database_match = !matches.is_empty();
    let explicit_smiles = trimmed.starts_with("smiles:");
    let structure_syntax = explicit_smiles
        || trimmed
            .chars()
            .any(|ch| matches!(ch, '=' | '#' | '[' | ']' | '@' | '/' | '\\' | '.' | '~'));
    let smiles_like = explicit_smiles || (!exact_database_match && looks_like_smiles(trimmed));
    let input_kind = if exact_database_match && !structure_syntax {
        MoleculeInputKind::Name
    } else if structure_syntax || smiles_like {
        MoleculeInputKind::Smiles
    } else if parsed_formula.is_some() {
        MoleculeInputKind::Formula
    } else {
        MoleculeInputKind::Name
    };
    let quantum = match xyz_geometry {
        Some(xyz) => run_native_xtb(xyz, quantum_charge),
        None => probe_quantum_engine(),
    };
    let mut unknown_reasons = Vec::new();
    let mut estimation = None;
    let mut tier = MoleculeTier::Unknown;
    let mut accuracy = AccuracyLabel::Unknown;
    let mut formula = parsed_formula.as_ref().map(|(text, _)| text.clone());
    let mut charge = parsed_formula.as_ref().map(|(_, charge)| *charge);
    let mut elements = Vec::new();
    if let Ok((_, composition, _, _)) = parse_species_token(trimmed) {
        elements = composition.keys().cloned().collect();
    }
    if (exact_database_match && !structure_syntax)
        || (input_kind == MoleculeInputKind::Formula && formula_database_match)
    {
        tier = MoleculeTier::Database;
        accuracy = matches
            .iter()
            .map(|item| item.accuracy)
            .min()
            .unwrap_or(AccuracyLabel::Unknown);
    } else if smiles_like {
        match estimate_from_smiles(query_text) {
            Ok(result) => {
                formula = Some(result.formula.clone());
                charge = Some(result.charge);
                elements = result.composition.keys().cloned().collect();
                accuracy = AccuracyLabel::Estimated;
                tier = MoleculeTier::Estimated;
                estimation = Some(result);
            }
            Err(reason) => {
                unknown_reasons.push(format!("structure-based estimation: {reason}"));
            }
        }
        if estimation.is_none() && formula_database_match {
            // Formula candidates are listed, but a SMILES structure is not
            // proven identical to a catalog record lacking structure metadata.
            unknown_reasons.push(
                "formula-only database candidates exist, but catalog records carry no structure identifiers to confirm exact molecular identity"
                    .to_owned(),
            );
        }
    } else {
        if formula_database_match {
            unknown_reasons.push(
                "only formula candidates were found; no exact name/id match to confirm identity"
                    .to_owned(),
            );
        } else {
            unknown_reasons
                .push("no approved catalog record matched this name or formula".to_owned());
        }
        if !smiles_like {
            unknown_reasons.push(
                "provide a SMILES structure to attempt structure-based estimation; formula/name alone does not determine molecular connectivity"
                    .to_owned(),
            );
        }
    }
    if estimation.is_none() && tier != MoleculeTier::Database {
        if quantum.available && quantum.attempted && quantum.total_energy_hartree.is_some() {
            tier = MoleculeTier::Quantum;
            accuracy = AccuracyLabel::Estimated;
            unknown_reasons.push(format!("quantum tier: {}", quantum.note));
        } else {
            unknown_reasons.push(if quantum.available {
                format!("quantum tier: {}", quantum.note)
            } else {
                format!(
                    "quantum tier unavailable: {}",
                    quantum
                        .unavailable_reason
                        .as_deref()
                        .unwrap_or("not available")
                )
            });
        }
        unknown_reasons.push(
            "aqueous solvation/pKa/redox/kinetic properties remain Unknown unless separate validated data are available"
                .to_owned(),
        );
    }
    MoleculeAnalysis {
        input: trimmed.to_owned(),
        input_kind,
        tier,
        formula,
        charge,
        elements,
        database_matches: matches,
        estimation,
        quantum,
        unknown_reasons,
        accuracy,
        scope_note: "Offline tiered pipeline: database lookup uses approved catalogs; structure estimation uses MIT-licensed Joback parameters and is labelled estimated; quantum engines are optional native tools (not WebAssembly) and are not run automatically; missing properties return Unknown.".to_owned(),
    }
}
