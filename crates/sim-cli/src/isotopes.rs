//! Headless exact-mass/isotope-pattern reports using the approved IAEA
//! ground-state CSV bytes. No data is downloaded or embedded here.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use sim_core::analytical::{isotope_pattern, peaks_resolved};
use sim_data::{Formula, element_symbol, parse_iaea_isotope_table};

/// Format an exact-mass and isotope-envelope report for one formula.
pub fn format_isotope_report(
    iaea_csv_bytes: &[u8],
    formula_text: &str,
    charge: i32,
    resolving_power: Option<f64>,
) -> Result<String, String> {
    let formula =
        Formula::parse(formula_text).map_err(|error| format!("invalid formula: {error}"))?;
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    for (atomic_number, count) in formula.iter() {
        let symbol = element_symbol(atomic_number)
            .ok_or_else(|| format!("unknown element atomic number {atomic_number}"))?;
        *counts.entry(symbol.to_owned()).or_insert(0) += count;
    }
    let tables = parse_iaea_isotope_table(iaea_csv_bytes)?;
    let spectrum = isotope_pattern(&counts, &tables, charge).map_err(|error| error.to_string())?;
    if let Some(resolution) = resolving_power
        && (!resolution.is_finite() || resolution <= 0.0)
    {
        return Err("resolving power must be finite and positive".to_owned());
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "DamaLab isotope report (approved IAEA ground-state CSV)"
    );
    let _ = writeln!(out, "formula: {formula_text}; charge: {charge}");
    let _ = writeln!(out, "method: {}", spectrum.method);
    let _ = writeln!(
        out,
        "monoisotopic mass: {:.9} u; monoisotopic m/z: {:.9}",
        spectrum.monoisotopic_mass_u, spectrum.monoisotopic_mz
    );
    let _ = writeln!(out, "peaks: {}", spectrum.peaks.len());
    for (index, peak) in spectrum.peaks.iter().enumerate() {
        let mut line = format!(
            "  {index:>3}: m/z={:.9} mass_u={:.9} probability={:.6e} relative={:.6}",
            peak.mz, peak.exact_mass_u, peak.probability, peak.relative_probability
        );
        if let Some(resolution) = resolving_power
            && index > 0
        {
            let previous = &spectrum.peaks[index - 1];
            let resolved = peaks_resolved(previous.mz, peak.mz, resolution)
                .map_err(|error| error.to_string())?;
            let _ = write!(line, " resolved_from_previous={resolved}");
        }
        let _ = writeln!(out, "{line}");
    }
    for assumption in &spectrum.assumptions {
        let _ = writeln!(out, "assumption: {assumption}");
    }
    for warning in &spectrum.warnings {
        let _ = writeln!(out, "warning: {warning}");
    }
    Ok(out)
}
