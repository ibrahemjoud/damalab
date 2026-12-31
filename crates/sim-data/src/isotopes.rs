//! Extraction of isotope masses/abundances from the already-approved IAEA
//! LiveChart ground-states CSV.
//!
//! This module performs no download or import. It parses caller-supplied bytes
//! of the approved raw snapshot and converts the source `atomic_mass` field
//! (micro-unified atomic mass units) and `abundance` field (percent) into the
//! engine's exact isotope records. Values are not rounded or silently edited;
//! the source's rounded abundance sums are handled by the explicit tolerance
//! in `sim_core::analytical::ElementIsotopes`.

use std::collections::BTreeMap;

use sim_core::analytical::{ElementIsotopes, Isotope};

use crate::formula::element_symbol;

/// Parse the approved IAEA `ground_states.csv` bytes into element isotope
/// tables for the mass-spectrometry forward model.
///
/// Only rows with both a finite `atomic_mass` and a finite `abundance` are
/// retained (stable/naturally occurring isotopes). Missing required columns
/// or malformed numeric fields return an explicit error. The source values
/// remain in micro-u/percent until converted to u/fraction; the conversion is
/// documented here because the source header does not state the units.
pub fn parse_iaea_isotope_table(bytes: &[u8]) -> Result<Vec<ElementIsotopes>, String> {
    let text =
        std::str::from_utf8(bytes).map_err(|error| format!("IAEA CSV is not UTF-8: {error}"))?;
    let mut lines = text.lines().enumerate();
    let (_, header_line) = lines.next().ok_or_else(|| "IAEA CSV is empty".to_owned())?;
    let header: Vec<&str> = header_line.split(',').map(str::trim).collect();
    let column = |name: &str| {
        header
            .iter()
            .position(|candidate| *candidate == name)
            .ok_or_else(|| format!("IAEA CSV missing column `{name}`"))
    };
    let z_idx = column("z")?;
    let n_idx = column("n")?;
    let mass_idx = column("atomic_mass")?;
    let abundance_idx = column("abundance")?;
    let mut by_element: BTreeMap<String, Vec<Isotope>> = BTreeMap::new();
    for (line_index, line) in lines {
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() != header.len() {
            return Err(format!(
                "IAEA CSV line {}: expected {} fields, found {}",
                line_index + 1,
                header.len(),
                fields.len()
            ));
        }
        let mass_text = fields[mass_idx];
        let abundance_text = fields[abundance_idx];
        if mass_text.is_empty() || abundance_text.is_empty() {
            continue;
        }
        let z: u8 = fields[z_idx].parse().map_err(|_| {
            format!(
                "IAEA CSV line {}: invalid z `{}`",
                line_index + 1,
                fields[z_idx]
            )
        })?;
        let n: u16 = fields[n_idx].parse().map_err(|_| {
            format!(
                "IAEA CSV line {}: invalid n `{}`",
                line_index + 1,
                fields[n_idx]
            )
        })?;
        let symbol = element_symbol(z).ok_or_else(|| {
            format!(
                "IAEA CSV line {}: unknown atomic number {z}",
                line_index + 1
            )
        })?;
        let atomic_mass_micro_u: f64 = mass_text.parse().map_err(|_| {
            format!(
                "IAEA CSV line {}: invalid atomic_mass `{mass_text}`",
                line_index + 1
            )
        })?;
        let abundance_percent: f64 = abundance_text.parse().map_err(|_| {
            format!(
                "IAEA CSV line {}: invalid abundance `{abundance_text}`",
                line_index + 1
            )
        })?;
        if !atomic_mass_micro_u.is_finite()
            || !abundance_percent.is_finite()
            || atomic_mass_micro_u <= 0.0
            || !(0.0..=100.0).contains(&abundance_percent)
        {
            return Err(format!(
                "IAEA CSV line {}: non-finite/out-of-range mass or abundance",
                line_index + 1
            ));
        }
        let mass_number = u32::from(z) + u32::from(n);
        by_element
            .entry(symbol.to_owned())
            .or_default()
            .push(Isotope {
                mass_number,
                exact_mass_u: atomic_mass_micro_u / 1_000_000.0,
                abundance: abundance_percent / 100.0,
            });
    }
    if by_element.is_empty() {
        return Err("IAEA CSV contains no isotope mass/abundance rows".to_owned());
    }
    let mut tables = Vec::with_capacity(by_element.len());
    for (element, mut isotopes) in by_element {
        isotopes.sort_by_key(|isotope| isotope.mass_number);
        let table = ElementIsotopes { element, isotopes };
        // Validate using the same core rule; callers receive source-preserving
        // values and an explicit error rather than a silent normalization.
        table.validate().map_err(|error| error.to_string())?;
        tables.push(table);
    }
    Ok(tables)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_synthetic_iaea_rows_with_documented_unit_conversion() {
        let csv = "z,n,symbol,atomic_mass,abundance\n1,0,H,1007825.031898,99.9855\n1,1,H,2014101.777844,0.0145\n";
        let tables = parse_iaea_isotope_table(csv.as_bytes()).unwrap();
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].element, "H");
        assert_eq!(tables[0].isotopes.len(), 2);
        assert!((tables[0].isotopes[0].exact_mass_u - 1.007_825_031_898).abs() < 1.0e-15);
        assert!((tables[0].isotopes[1].abundance - 0.000_145).abs() < 1.0e-15);
    }

    #[test]
    fn approved_iaea_csv_yields_common_element_isotopes() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/imported/iaea-livechart-ground-states-2023-10-18/ground_states.csv");
        let bytes = std::fs::read(path).unwrap();
        let tables = parse_iaea_isotope_table(&bytes).unwrap();
        assert!(
            tables
                .iter()
                .any(|t| t.element == "H" && t.isotopes.len() == 2)
        );
        assert!(
            tables
                .iter()
                .any(|t| t.element == "Cl" && t.isotopes.len() == 2)
        );
        assert!(
            tables
                .iter()
                .any(|t| t.element == "Ag" && t.isotopes.len() == 2)
        );
        assert!(
            tables
                .iter()
                .any(|t| t.element == "C" && t.isotopes.len() == 2)
        );
        assert!(tables.len() > 70);
    }

    #[test]
    fn malformed_csv_is_rejected() {
        assert!(parse_iaea_isotope_table(b"z,n,symbol\n1,0,H\n").is_err());
        assert!(parse_iaea_isotope_table(b"z,n,atomic_mass,abundance\n1,0,abc,100\n").is_err());
    }
}
