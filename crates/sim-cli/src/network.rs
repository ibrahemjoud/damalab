//! Headless reaction-network inspection and validation report.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sim_data::{DataPack, ResolvedReactionNetwork};

fn format_coefficient(value: f64) -> String {
    if (value - value.round()).abs() <= 1.0e-12 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.6}")
    }
}

fn species_label(species: &sim_core::species::Species) -> String {
    if species.phase == sim_core::species::SpeciesPhase::Aqueous {
        species.id.clone()
    } else {
        format!("{}{}", species.id, species.phase.suffix())
    }
}

fn equation_text(resolved: &ResolvedReactionNetwork, reaction_index: usize) -> String {
    let reaction = &resolved.network.reactions[reaction_index];
    let mut lhs = Vec::new();
    let mut rhs = Vec::new();
    for term in &reaction.terms {
        let species = &resolved.network.species[term.species_index];
        let coefficient = term.coefficient.abs();
        let factor = if (coefficient - 1.0).abs() <= 1.0e-12 {
            String::new()
        } else {
            format!("{} ", format_coefficient(coefficient))
        };
        if term.coefficient < 0.0 {
            lhs.push(format!("{factor}{}", species_label(species)));
        } else {
            rhs.push(format!("{factor}{}", species_label(species)));
        }
    }
    format!("{} = {}", lhs.join(" + "), rhs.join(" + "))
}

/// Format a human-readable reaction-network inspection report.
#[must_use]
pub fn format_network_report(
    pack_path: &str,
    pack: &DataPack,
    resolved: &ResolvedReactionNetwork,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "DamaLab reaction network report");
    let _ = writeln!(out, "pack: {pack_path}");
    let _ = writeln!(
        out,
        "data pack: {} | {} | v{} | schema v{} | licence {}",
        pack.pack.id, pack.pack.name, pack.pack.version, pack.schema_version, pack.pack.licence
    );
    let _ = writeln!(
        out,
        "network: {} species, {} reactions, stoichiometric matrix {}x{} (species x reactions; products positive, reactants negative)",
        resolved.network.species.len(),
        resolved.network.reactions.len(),
        resolved.network.stoichiometry.dimensions().0,
        resolved.network.stoichiometry.dimensions().1
    );
    let mut phase_counts: BTreeMap<&str, usize> = BTreeMap::new();
    for species in &resolved.network.species {
        *phase_counts.entry(species.phase.as_str()).or_insert(0) += 1;
    }
    let phase_summary = phase_counts
        .iter()
        .map(|(phase, count)| format!("{phase}={count}"))
        .collect::<Vec<_>>()
        .join(", ");
    let compatibility = resolved.solver_compatibility();
    let _ = writeln!(
        out,
        "solver compatibility: status={} | declared={} phase_dissolution={} gas_dissolution={} | equilibrium_log_k_links={} kinetic_rate_law_links={} | redox_couples={} enabled_redox_couples={} | reversible_forward_only_rate_laws={}",
        compatibility.status,
        compatibility.declared_reactions,
        compatibility.phase_dissolution_reactions,
        compatibility.gas_dissolution_reactions,
        compatibility.equilibrium_log_k_links,
        compatibility.kinetics_rate_law_links,
        compatibility.redox_couples,
        compatibility.enabled_redox_couples,
        compatibility.reversible_forward_only_rate_laws
    );
    let _ = writeln!(out, "species phases: {phase_summary}");
    let _ = writeln!(out, "species:");
    for species in &resolved.network.species {
        let formula = species.formula.as_deref().unwrap_or("?");
        let charge = match species.charge {
            0 => String::new(),
            value if value > 0 => format!("{value}+"),
            value => format!("{value}"),
        };
        let _ = writeln!(
            out,
            "  {} | {}{} | phase={} | class={}",
            species.id, formula, charge, species.phase, species.class
        );
    }
    let _ = writeln!(out, "reactions:");
    let checks = resolved.network.conservation_checks();
    for (index, reaction) in resolved.network.reactions.iter().enumerate() {
        let Some(check) = checks.get(index) else {
            continue;
        };
        let link = resolved
            .links
            .iter()
            .find(|link| link.reaction == reaction.id);
        let origin = link.map_or("unknown", |link| link.origin.as_str());
        let _ = writeln!(
            out,
            "  {}: {} | conserved={} | charge_residual={:.3e} | reversibility={} | origin={} | source={} | equilibrium_ref={} | rate_law_ref={}",
            reaction.id,
            equation_text(resolved, index),
            check.balanced,
            check.charge_residual,
            reaction.reversibility,
            origin,
            reaction.provenance_ref.as_deref().unwrap_or("none"),
            reaction
                .equilibrium_constant_ref
                .as_deref()
                .unwrap_or("none"),
            reaction.rate_law_ref.as_deref().unwrap_or("none")
        );
        if let Some(link) = link {
            let _ = writeln!(
                out,
                "    link: equilibrium_model={} kinetic_reaction={}",
                link.has_equilibrium_model,
                link.kinetic_reaction.as_deref().unwrap_or("none")
            );
        }
    }
    let _ = writeln!(out, "redox couples:");
    if resolved.redox_couples.is_empty() {
        let _ = writeln!(out, "  (none declared)");
    } else {
        for couple in &resolved.redox_couples {
            let status = if couple.enabled {
                "enabled"
            } else {
                "disabled"
            };
            let _ = writeln!(
                out,
                "  {} | {} | status={} | elements=[{}] | reactions=[{}] | source={} | accuracy={}{}",
                couple.id,
                couple.name,
                status,
                couple.elements.join(", "),
                couple.reaction_ids.join(", "),
                couple.source,
                couple.accuracy.as_str(),
                couple
                    .note
                    .as_deref()
                    .map(|note| format!(" | note={note}"))
                    .unwrap_or_default()
            );
        }
    }
    let _ = writeln!(out, "sources referenced by records:");
    for source in &resolved.source_ids {
        let _ = writeln!(out, "  - {source}");
    }
    if resolved.warnings.is_empty() {
        let _ = writeln!(out, "warnings: none");
    } else {
        let _ = writeln!(out, "warnings:");
        for warning in &resolved.warnings {
            let _ = writeln!(out, "  - {warning}");
        }
    }
    let _ = writeln!(
        out,
        "assumptions: reaction metadata absent from the pack remains Unspecified; no reversibility, catalyst or missing thermodynamic parameter is inferred"
    );
    out
}

/// Build a JSON-safe network report.
#[must_use]
pub fn network_report_json(
    pack: &DataPack,
    resolved: &ResolvedReactionNetwork,
) -> serde_json::Value {
    let species: Vec<serde_json::Value> = resolved
        .network
        .species
        .iter()
        .map(|species| {
            serde_json::json!({
                "id": species.id,
                "name": species.name,
                "formula": species.formula,
                "composition": species.composition,
                "charge": species.charge,
                "phase": species.phase.as_str(),
                "class": species.class.as_str(),
                "has_structure": species.structure.is_some(),
                "molar_mass_kg_per_mol": species.molar_mass_kg_per_mol,
                "provenance_ref": species.provenance_ref,
            })
        })
        .collect();
    let checks = resolved.network.conservation_checks();
    let reactions: Vec<serde_json::Value> = resolved
        .network
        .reactions
        .iter()
        .enumerate()
        .map(|(index, reaction)| {
            let check = checks.get(index);
            let origin = resolved
                .links
                .iter()
                .find(|link| link.reaction == reaction.id)
                .map_or("unknown", |link| link.origin.as_str());
            serde_json::json!({
                "id": reaction.id,
                "equation": equation_text(resolved, index),
                "terms": reaction.terms.iter().map(|term| serde_json::json!({
                    "species": resolved.network.species[term.species_index].id,
                    "phase": resolved.network.species[term.species_index].phase.as_str(),
                    "coefficient": term.coefficient,
                })).collect::<Vec<_>>(),
                "reversibility": reaction.reversibility.as_str(),
                "phase": reaction.phase.map(|phase| phase.as_str()),
                "origin": origin,
                "equilibrium_constant_ref": reaction.equilibrium_constant_ref,
                "rate_law_ref": reaction.rate_law_ref,
                "provenance_ref": reaction.provenance_ref,
                "conserved": check.map(|check| check.balanced),
                "charge_residual": check.map(|check| check.charge_residual),
                "component_residuals": check.map(|check| check.component_residuals.clone()),
            })
        })
        .collect();
    let mut matrix_entries = Vec::new();
    for (reaction_index, reaction) in resolved.network.reactions.iter().enumerate() {
        for term in &reaction.terms {
            matrix_entries.push(serde_json::json!({
                "row_species_index": term.species_index,
                "column_reaction_index": reaction_index,
                "species": resolved.network.species[term.species_index].id,
                "species_phase": resolved.network.species[term.species_index].phase.as_str(),
                "reaction": reaction.id,
                "coefficient": term.coefficient,
            }));
        }
    }
    let compatibility = resolved.solver_compatibility();
    let redox_couples: Vec<serde_json::Value> = resolved
        .redox_couples
        .iter()
        .map(|couple| {
            serde_json::json!({
                "id": couple.id,
                "name": couple.name,
                "elements": couple.elements,
                "status": if couple.enabled { "enabled" } else { "disabled" },
                "reaction_ids": couple.reaction_ids,
                "source": couple.source,
                "accuracy": couple.accuracy.as_str(),
                "note": couple.note,
            })
        })
        .collect();
    serde_json::json!({
        "pack": {
            "id": pack.pack.id,
            "name": pack.pack.name,
            "version": pack.pack.version,
            "schema_version": pack.schema_version,
            "licence": pack.pack.licence,
        },
        "stoichiometric_matrix": {
            "rows_species": resolved.network.stoichiometry.dimensions().0,
            "columns_reactions": resolved.network.stoichiometry.dimensions().1,
            "sign_convention": "products positive, reactants negative",
            "species_order": resolved.network.species.iter().map(|species| species.id.as_str()).collect::<Vec<_>>(),
            "reaction_order": resolved.network.reactions.iter().map(|reaction| reaction.id.as_str()).collect::<Vec<_>>(),
            "entries": matrix_entries,
        },
        "compatibility": {
            "status": compatibility.status.as_str(),
            "declared_reactions": compatibility.declared_reactions,
            "phase_dissolution_reactions": compatibility.phase_dissolution_reactions,
            "gas_dissolution_reactions": compatibility.gas_dissolution_reactions,
            "equilibrium_log_k_links": compatibility.equilibrium_log_k_links,
            "kinetics_rate_law_links": compatibility.kinetics_rate_law_links,
            "redox_couples": compatibility.redox_couples,
            "enabled_redox_couples": compatibility.enabled_redox_couples,
            "reversible_forward_only_rate_laws": compatibility.reversible_forward_only_rate_laws,
        },
        "species": species,
        "reactions": reactions,
        "redox_couples": redox_couples,
        "referenced_sources": resolved.source_ids,
        "warnings": resolved.warnings,
    })
}
