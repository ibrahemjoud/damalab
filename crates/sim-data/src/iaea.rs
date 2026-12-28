//! Pure parser for IAEA LiveChart `ground_states` CSV snapshots.
//!
//! The parser reads the exact CSV columns returned by the IAEA LiveChart
//! Data Download API (`fields=ground_states&nuclides=all`), preserves source
//! values and source line numbers, and does not normalize branching ratios.

use crate::models::{IaeaDecayMode, ModelParseError, SourceModelRecord};
use crate::schema::AccuracyLabel;

/// Parse an IAEA LiveChart `ground_states` CSV file into source-faithful
/// records.
pub fn parse_iaea_ground_states(
    bytes: &[u8],
    source_id: &str,
) -> Result<Vec<SourceModelRecord>, ModelParseError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| ModelParseError::new(format!("IAEA CSV is not UTF-8: {error}")))?;
    let mut lines = text.lines().enumerate();
    let (header_index, header_line) = lines
        .next()
        .ok_or_else(|| ModelParseError::new("IAEA CSV is empty"))?;
    if header_index != 0 || header_line.trim().is_empty() {
        return Err(ModelParseError::new("IAEA CSV header missing"));
    }
    let header: Vec<&str> = header_line.split(',').map(str::trim).collect();
    let index = |name: &str| {
        header
            .iter()
            .position(|candidate| *candidate == name)
            .ok_or_else(|| ModelParseError::new(format!("IAEA CSV missing column `{name}`")))
    };
    let z_idx = index("z")?;
    let n_idx = index("n")?;
    let symbol_idx = index("symbol")?;
    let energy_idx = index("energy")?;
    let jp_idx = index("jp")?;
    let half_life_idx = index("half_life")?;
    let operator_idx = index("operator_hl")?;
    let unc_hl_idx = index("unc_hl")?;
    let unit_idx = index("unit_hl")?;
    let half_life_sec_idx = index("half_life_sec")?;
    let unc_hls_idx = index("unc_hls")?;
    let decay1_idx = index("decay_1")?;
    let decay1_pct_idx = index("decay_1_%")?;
    let unc1_idx = index("unc_1")?;
    let decay2_idx = index("decay_2")?;
    let decay2_pct_idx = index("decay_2_%")?;
    let unc2_idx = index("unc_2")?;
    let decay3_idx = index("decay_3")?;
    let decay3_pct_idx = index("decay_3_%")?;
    let unc3_idx = index("unc_3")?;
    let qbm_idx = index("qbm")?;
    let unc_qb_idx = index("unc_qb")?;
    let qbm_n_idx = index("qbm_n")?;
    let unc_qbmn_idx = index("unc_qbmn")?;
    let qa_idx = index("qa")?;
    let unc_qa_idx = index("unc_qa")?;
    let qec_idx = index("qec")?;
    let unc_qec_idx = index("unc_qec")?;
    let cutoff_idx = index("ENSDFpublicationcut-off")?;
    let authors_idx = index("ENSDFauthors")?;
    let extraction_idx = index("Extraction_date")?;

    let mut records = Vec::new();
    for (zero_based, line) in lines {
        let line_no = zero_based + 1;
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        if fields.len() != header.len() {
            return Err(ModelParseError::at(
                line_no,
                format!(
                    "expected {} CSV fields, found {}",
                    header.len(),
                    fields.len()
                ),
            ));
        }
        let z = parse_u16(fields[z_idx], line_no, "z")?;
        let n = parse_u16(fields[n_idx], line_no, "n")?;
        let mass_number = z
            .checked_add(n)
            .ok_or_else(|| ModelParseError::at(line_no, "mass number overflow from z + n"))?;
        let symbol = fields[symbol_idx].to_owned();
        if symbol.is_empty() {
            return Err(ModelParseError::at(line_no, "symbol is empty"));
        }
        let energy_kev = optional_f64(fields[energy_idx], line_no, "energy")?;
        let spin_parity = optional_text(fields[jp_idx]);
        let half_life_text = optional_text(fields[half_life_idx]);
        let half_life_operator = optional_text(fields[operator_idx]);
        let half_life_uncertainty_text = optional_text(fields[unc_hl_idx]);
        let half_life_unit = optional_text(fields[unit_idx]);
        let half_life_seconds = optional_f64(fields[half_life_sec_idx], line_no, "half_life_sec")?;
        let half_life_seconds_uncertainty = optional_f64(fields[unc_hls_idx], line_no, "unc_hls")?;
        let stable = half_life_text.as_deref() == Some("STABLE");
        let mut decay_modes = Vec::new();
        for (mode_idx, pct_idx, unc_idx) in [
            (decay1_idx, decay1_pct_idx, unc1_idx),
            (decay2_idx, decay2_pct_idx, unc2_idx),
            (decay3_idx, decay3_pct_idx, unc3_idx),
        ] {
            let mode = fields[mode_idx].trim();
            if mode.is_empty() {
                continue;
            }
            let branch_percent = optional_f64(fields[pct_idx], line_no, "decay branch %")?;
            let uncertainty = optional_text(fields[unc_idx]);
            decay_modes.push(IaeaDecayMode {
                mode: mode.to_owned(),
                branch_percent,
                uncertainty,
            });
        }
        let ensdf_publication_cutoff = fields[cutoff_idx].to_owned();
        let ensdf_authors = fields[authors_idx].to_owned();
        let extraction_date = fields[extraction_idx].to_owned();
        if ensdf_publication_cutoff.is_empty()
            || ensdf_authors.is_empty()
            || extraction_date.is_empty()
        {
            return Err(ModelParseError::at(
                line_no,
                "ENSDF cutoff, authors, and extraction date must not be empty",
            ));
        }
        records.push(SourceModelRecord::IaeaGroundState {
            source: source_id.to_owned(),
            source_line: line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            z,
            n,
            mass_number,
            symbol,
            energy_kev,
            spin_parity,
            half_life_text,
            half_life_operator,
            half_life_uncertainty_text,
            half_life_unit,
            half_life_seconds,
            half_life_seconds_uncertainty,
            stable,
            decay_modes,
            q_beta_minus_kev: optional_f64(fields[qbm_idx], line_no, "qbm")?,
            q_beta_minus_uncertainty_kev: optional_f64(fields[unc_qb_idx], line_no, "unc_qb")?,
            q_beta_minus_neutron_kev: optional_f64(fields[qbm_n_idx], line_no, "qbm_n")?,
            q_beta_minus_neutron_uncertainty_kev: optional_f64(
                fields[unc_qbmn_idx],
                line_no,
                "unc_qbmn",
            )?,
            q_alpha_kev: optional_f64(fields[qa_idx], line_no, "qa")?,
            q_alpha_uncertainty_kev: optional_f64(fields[unc_qa_idx], line_no, "unc_qa")?,
            q_ec_kev: optional_f64(fields[qec_idx], line_no, "qec")?,
            q_ec_uncertainty_kev: optional_f64(fields[unc_qec_idx], line_no, "unc_qec")?,
            ensdf_publication_cutoff,
            ensdf_authors,
            extraction_date,
        });
    }
    Ok(records)
}

fn optional_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn parse_u16(value: &str, line: usize, field: &str) -> Result<u16, ModelParseError> {
    value
        .trim()
        .parse::<u16>()
        .map_err(|_| ModelParseError::at(line, format!("invalid {field} `{value}`")))
}

fn optional_f64(value: &str, line: usize, field: &str) -> Result<Option<f64>, ModelParseError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
        .map(Some)
        .ok_or_else(|| ModelParseError::at(line, format!("invalid {field} `{trimmed}`")))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_synthetic_iaea_csv() {
        let header = "z,n,symbol,energy,jp,half_life,operator_hl,unc_hl,unit_hl,half_life_sec,unc_hls,decay_1,decay_1_%,unc_1,decay_2,decay_2_%,unc_2,decay_3,decay_3_%,unc_3,qbm,unc_qb,qbm_n,unc_qbmn,qa,unc_qa,qec,unc_qec,ENSDFpublicationcut-off,ENSDFauthors,Extraction_date\n";
        let row = "27,33,Co,0,5+,1925.28,,14,d,166344192,12096,B-,100,,EC,0.5,,A,0.1,,2822.8058,0.2124,,,,,,,31-Oct-2005,TEST AUTHOR,2023-10-18\n";
        let input = format!("{header}{row}");
        let records = parse_iaea_ground_states(input.as_bytes(), "iaea-test").unwrap();
        assert_eq!(records.len(), 1);
        match &records[0] {
            SourceModelRecord::IaeaGroundState {
                source,
                source_line,
                z,
                n,
                mass_number,
                symbol,
                stable,
                decay_modes,
                q_beta_minus_kev,
                extraction_date,
                ..
            } => {
                assert_eq!(source, "iaea-test");
                assert_eq!(*source_line, 2);
                assert_eq!(*z, 27);
                assert_eq!(*n, 33);
                assert_eq!(*mass_number, 60);
                assert_eq!(symbol, "Co");
                assert!(!stable);
                assert_eq!(decay_modes.len(), 3);
                assert_eq!(decay_modes[0].mode, "B-");
                assert_eq!(decay_modes[0].branch_percent, Some(100.0));
                assert_eq!(decay_modes[1].branch_percent, Some(0.5));
                assert_eq!(*q_beta_minus_kev, Some(2822.8058));
                assert_eq!(extraction_date, "2023-10-18");
            }
            _ => panic!("unexpected record kind"),
        }
    }

    #[test]
    fn rejects_wrong_column_count_and_missing_header() {
        let error = parse_iaea_ground_states(b"z,n\n1,0\n", "s").unwrap_err();
        assert!(error.to_string().contains("missing column"));
        let header = "z,n,symbol,energy,jp,half_life,operator_hl,unc_hl,unit_hl,half_life_sec,unc_hls,decay_1,decay_1_%,unc_1,decay_2,decay_2_%,unc_2,decay_3,decay_3_%,unc_3,qbm,unc_qb,qbm_n,unc_qbmn,qa,unc_qa,qec,unc_qec,ENSDFpublicationcut-off,ENSDFauthors,Extraction_date\n";
        let error =
            parse_iaea_ground_states(format!("{header}1,0,H\n").as_bytes(), "s").unwrap_err();
        assert!(error.to_string().contains("CSV fields"));
    }
}
