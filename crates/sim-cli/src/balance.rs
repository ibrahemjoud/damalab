//! Explicit-input reaction balancing helper for the headless CLI.
//!
//! Species must be declared explicitly with `--species ID=FORMULA:CHARGE` so
//! the command never guesses composition or oxidation state. The core exact
//! balancer refuses underdetermined/ambiguous systems instead of choosing an
//! arbitrary balance.

use std::collections::{BTreeMap, BTreeSet};

use sim_core::species::{Species, SpeciesClass, SpeciesPhase};
use sim_core::stoichiometry::{BalanceError, balance_reaction};

/// Result of a successful explicit-species balance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceOutput {
    /// Formatted equation with integer coefficients.
    pub equation: String,
    /// Signed integer coefficients keyed by species id (products positive).
    pub terms: Vec<(String, i64)>,
}

/// CLI usage line for the balance command.
pub const BALANCE_USAGE: &str = "damalab-cli balance --species ID=FORMULA:CHARGE [--species ...] --reactants ID,... --products ID,...";

fn parse_species_spec(spec: &str) -> Result<Species, String> {
    let trimmed = spec.trim();
    let Some((id, definition)) = trimmed.split_once('=') else {
        return Err(format!(
            "invalid --species `{spec}`: expected ID=FORMULA:CHARGE"
        ));
    };
    let id = id.trim();
    if id.is_empty() || id.contains(',') || id.contains(':') {
        return Err(format!(
            "invalid species id in `{spec}`: id must be non-empty and cannot contain `,` or `:`"
        ));
    }
    let Some((formula, charge_text)) = definition.rsplit_once(':') else {
        return Err(format!(
            "invalid --species `{spec}`: expected ID=FORMULA:CHARGE"
        ));
    };
    let formula = formula.trim();
    if formula.is_empty() {
        return Err(format!("invalid --species `{spec}`: formula is empty"));
    }
    let charge = charge_text.trim().parse::<i32>().map_err(|_| {
        format!(
            "invalid charge `{}` in --species `{spec}`: expected a signed integer",
            charge_text.trim()
        )
    })?;
    if formula == "e" {
        if charge != -1 {
            return Err(format!(
                "invalid electron species `{spec}`: electron must have charge -1"
            ));
        }
        return Ok(Species {
            id: id.to_owned(),
            name: id.to_owned(),
            formula: Some("e".to_owned()),
            composition: BTreeMap::new(),
            charge: -1,
            phase: SpeciesPhase::Aqueous,
            class: SpeciesClass::Electron,
            structure: None,
            molar_mass_kg_per_mol: None,
            provenance_ref: Some("cli-balance-explicit-species-list".to_owned()),
        });
    }
    let parsed = sim_data::Formula::parse(formula)
        .map_err(|error| format!("invalid formula `{formula}` in --species `{spec}`: {error}"))?;
    let mut composition = BTreeMap::new();
    for (number, count) in parsed.iter() {
        let symbol = sim_data::element_symbol(number)
            .ok_or_else(|| format!("invalid atomic number {number} in --species `{spec}`"))?;
        composition.insert(symbol.to_owned(), count);
    }
    let class = if charge != 0 {
        SpeciesClass::Ion
    } else if composition.len() == 1
        && composition.values().next().copied() == Some(1)
        && formula.chars().all(|ch| ch.is_ascii_alphabetic())
    {
        SpeciesClass::Atom
    } else {
        SpeciesClass::Molecule
    };
    let species = Species {
        id: id.to_owned(),
        name: id.to_owned(),
        formula: Some(formula.to_owned()),
        composition,
        charge,
        phase: SpeciesPhase::Aqueous,
        class,
        structure: None,
        molar_mass_kg_per_mol: None,
        provenance_ref: Some("cli-balance-explicit-species-list".to_owned()),
    };
    species
        .validate()
        .map_err(|error| format!("invalid species `{spec}`: {error}"))?;
    Ok(species)
}

fn parse_id_list(value: &str, option: &str) -> Result<Vec<String>, String> {
    let ids: Vec<String> = value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect();
    if ids.is_empty() {
        return Err(format!("{option} requires at least one species id"));
    }
    Ok(ids)
}

fn format_equation(species: &[Species], terms: &[(usize, i64)]) -> String {
    let mut lhs = Vec::new();
    let mut rhs = Vec::new();
    for &(index, coefficient) in terms {
        let Some(record) = species.get(index) else {
            continue;
        };
        let magnitude = coefficient.unsigned_abs();
        let factor = if magnitude == 1 {
            String::new()
        } else {
            format!("{magnitude} ")
        };
        if coefficient < 0 {
            lhs.push(format!("{factor}{}", record.id));
        } else {
            rhs.push(format!("{factor}{}", record.id));
        }
    }
    format!("{} = {}", lhs.join(" + "), rhs.join(" + "))
}

/// Balance an explicitly declared species list from CLI arguments.
pub fn run_balance(args: &[&str]) -> Result<BalanceOutput, String> {
    let mut species: Vec<Species> = Vec::new();
    let mut reactants: Option<Vec<String>> = None;
    let mut products: Option<Vec<String>> = None;
    let mut index = 0usize;
    while index < args.len() {
        let option = args[index];
        let Some(value) = args.get(index + 1).copied() else {
            return Err(format!(
                "missing value for `{option}`\nusage: {BALANCE_USAGE}"
            ));
        };
        match option {
            "--species" => species.push(parse_species_spec(value)?),
            "--reactants" => {
                if reactants.is_some() {
                    return Err("--reactants may be provided only once".to_owned());
                }
                reactants = Some(parse_id_list(value, "--reactants")?);
            }
            "--products" => {
                if products.is_some() {
                    return Err("--products may be provided only once".to_owned());
                }
                products = Some(parse_id_list(value, "--products")?);
            }
            other => {
                return Err(format!(
                    "unknown balance option `{other}`\nusage: {BALANCE_USAGE}"
                ));
            }
        }
        index += 2;
    }
    if species.is_empty() {
        return Err(format!(
            "at least one --species definition is required\nusage: {BALANCE_USAGE}"
        ));
    }
    let mut seen = BTreeSet::new();
    for record in &species {
        if !seen.insert(record.id.as_str()) {
            return Err(format!("duplicate --species id `{}`", record.id));
        }
    }
    let reactants = reactants.ok_or_else(|| "--reactants is required".to_owned())?;
    let products = products.ok_or_else(|| "--products is required".to_owned())?;
    let balanced =
        balance_reaction(&species, &reactants, &products).map_err(|error| match error {
            BalanceError::AmbiguousBalance { .. } => {
                format!("ambiguous balance refused: {error}")
            }
            other => format!("balance failed: {other}"),
        })?;
    let integer_terms: Vec<(usize, i64)> = balanced
        .terms
        .iter()
        .map(|term| (term.species_index, term.coefficient))
        .collect();
    let equation = format_equation(&species, &integer_terms);
    let terms = integer_terms
        .into_iter()
        .map(|(index, coefficient)| (species[index].id.clone(), coefficient))
        .collect();
    Ok(BalanceOutput { equation, terms })
}
