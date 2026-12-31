//! Parsers for the approved XrayDB Waasmaier–Kirfel elastic scattering-factor
//! data source. No network or filesystem access occurs here; callers pass the
//! raw bytes of the approved file.

use sim_core::analytical::{ElementScattering, ScatteringPoint};

use crate::formula::element_symbol;

/// One Waasmaier–Kirfel scattering-factor parameter row.
#[derive(Debug, Clone, PartialEq)]
pub struct WaasmaierKirfelEntry {
    /// Atomic number.
    pub atomic_number: u8,
    /// Element symbol from the tabulated label (for example `C` or `Fe3+`).
    pub species_label: String,
    /// True when the row is the neutral-atom entry.
    pub neutral: bool,
    /// Five Gaussian coefficients `a_i`.
    pub a: [f64; 5],
    /// Constant offset `c`.
    pub c: f64,
    /// Five Gaussian exponents `b_i` (with `s = sin(theta)/lambda` in A^-1).
    pub b: [f64; 5],
}

impl WaasmaierKirfelEntry {
    /// Evaluate `f0(s) = c + sum_i a_i exp(-b_i s^2)` for `s` in A^-1.
    pub fn evaluate(&self, s_per_angstrom: f64) -> Result<f64, String> {
        if !s_per_angstrom.is_finite() || s_per_angstrom < 0.0 || s_per_angstrom > 6.0 {
            return Err(format!(
                "s = {s_per_angstrom} is outside the source-declared range 0..=6 A^-1"
            ));
        }
        let s2 = s_per_angstrom * s_per_angstrom;
        let mut value = self.c;
        for i in 0..5 {
            value += self.a[i] * (-self.b[i] * s2).exp();
        }
        Ok(value)
    }

    /// Convert a neutral-atom entry into the engine's tabulated
    /// `ElementScattering` form on a uniform `s` grid.
    pub fn to_element_scattering(
        &self,
        s_max_per_angstrom: f64,
        intervals: usize,
    ) -> Result<ElementScattering, String> {
        if !self.neutral {
            return Err(format!(
                "species `{}` is not a neutral-atom entry",
                self.species_label
            ));
        }
        if !s_max_per_angstrom.is_finite()
            || s_max_per_angstrom <= 0.0
            || s_max_per_angstrom > 6.0
            || intervals == 0
        {
            return Err("grid requires 0 < s_max <= 6 A^-1 and positive intervals".to_owned());
        }
        let mut points = Vec::with_capacity(intervals + 1);
        for index in 0..=intervals {
            let s = s_max_per_angstrom * index as f64 / intervals as f64;
            points.push(ScatteringPoint {
                s_per_angstrom: s,
                f_electrons: self.evaluate(s)?,
            });
        }
        Ok(ElementScattering {
            element: self.species_label.clone(),
            points,
        })
    }
}

/// Parse the approved XrayDB `waasmaeir_kirfel.dat` text.
pub fn parse_xraydb_waasmaier_kirfel(bytes: &[u8]) -> Result<Vec<WaasmaierKirfelEntry>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| format!("XrayDB scattering file is not UTF-8: {error}"))?;
    let mut entries = Vec::new();
    let mut current: Option<(u8, String)> = None;
    for (line_index, raw_line) in text.lines().enumerate() {
        let line_no = line_index + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#S") {
            let mut parts = rest.split_whitespace();
            let z_text = parts
                .next()
                .ok_or_else(|| format!("line {line_no}: #S entry missing atomic number"))?;
            let label = parts
                .next()
                .ok_or_else(|| format!("line {line_no}: #S entry missing species label"))?;
            let atomic_number: u8 = z_text
                .parse()
                .map_err(|_| format!("line {line_no}: invalid atomic number `{z_text}`"))?;
            if element_symbol(atomic_number).is_none() {
                return Err(format!(
                    "line {line_no}: unknown atomic number {atomic_number}"
                ));
            }
            current = Some((atomic_number, label.to_owned()));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        let (atomic_number, species_label) = current
            .clone()
            .ok_or_else(|| format!("line {line_no}: scattering data appeared before a #S entry"))?;
        let values: Vec<f64> = line
            .split_whitespace()
            .map(|token| {
                token
                    .parse::<f64>()
                    .map_err(|_| format!("line {line_no}: invalid numeric token `{token}`"))
            })
            .collect::<Result<_, _>>()?;
        if values.len() != 11 {
            return Err(format!(
                "line {line_no}: expected 11 scattering coefficients, found {}",
                values.len()
            ));
        }
        if values.iter().any(|value| !value.is_finite()) {
            return Err(format!("line {line_no}: non-finite scattering coefficient"));
        }
        let neutral_symbol = element_symbol(atomic_number).unwrap_or("");
        let neutral = species_label == neutral_symbol;
        entries.push(WaasmaierKirfelEntry {
            atomic_number,
            species_label,
            neutral,
            a: [values[0], values[1], values[2], values[3], values[4]],
            c: values[5],
            b: [values[6], values[7], values[8], values[9], values[10]],
        });
        current = None;
    }
    if entries.is_empty() {
        return Err("XrayDB scattering file contains no entries".to_owned());
    }
    Ok(entries)
}

/// Extract neutral-atom scattering tables for all elements in the file.
pub fn neutral_scattering_tables(
    entries: &[WaasmaierKirfelEntry],
    s_max_per_angstrom: f64,
    intervals: usize,
) -> Result<Vec<ElementScattering>, String> {
    entries
        .iter()
        .filter(|entry| entry.neutral)
        .map(|entry| entry.to_element_scattering(s_max_per_angstrom, intervals))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn approved_file() -> Vec<u8> {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/imported/xraydb-2026-12-31/waasmaeir_kirfel.dat");
        std::fs::read(path).unwrap()
    }

    #[test]
    fn parses_approved_xraydb_file_and_evaluates_neutral_atoms() {
        let entries = parse_xraydb_waasmaier_kirfel(&approved_file()).unwrap();
        assert!(entries.len() > 200);
        let carbon = entries
            .iter()
            .find(|entry| entry.neutral && entry.species_label == "C")
            .unwrap();
        let f0_zero = carbon.evaluate(0.0).unwrap();
        assert!((f0_zero - 6.0).abs() < 0.2, "C f0(0)={f0_zero}");
        let tables = neutral_scattering_tables(&entries, 1.0, 100).unwrap();
        assert!(tables.iter().any(|table| table.element == "Ag"));
        assert!(tables.iter().any(|table| table.element == "Cl"));
        let carbon_table = tables.iter().find(|table| table.element == "C").unwrap();
        assert_eq!(carbon_table.points.len(), 101);
        assert!((carbon_table.points[0].f_electrons - f0_zero).abs() < 1.0e-12);
        assert!(carbon.evaluate(6.1).is_err());
    }

    #[test]
    fn malformed_scattering_file_is_rejected() {
        assert!(parse_xraydb_waasmaier_kirfel(b"#S 6 C\n1 2 3\n").is_err());
        assert!(parse_xraydb_waasmaier_kirfel(b"1 2 3 4 5 6 7 8 9 10 11\n").is_err());
    }
}
