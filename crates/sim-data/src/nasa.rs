//! Pure parsers for NASA CEA `thermo.inp` and `trans.inp` files.
//!
//! These parsers follow the fixed-width text formats read by NASA CEA's
//! `database_compile.f90`. All numeric values are parsed from the source text
//! without unit conversion; source line numbers and column-preserved values
//! are recorded for auditability.

use crate::models::{
    ModelParseError, NasaElement, NasaSection, NasaThermoInterval, NasaTransportEntry,
    NasaTransportProperty, SourceModelRecord,
};
use crate::schema::AccuracyLabel;

/// Parse a NASA CEA `thermo.inp` text file into source-faithful records.
pub fn parse_nasa_thermo(
    bytes: &[u8],
    source_id: &str,
) -> Result<Vec<SourceModelRecord>, ModelParseError> {
    let lines = decode_lines(bytes);
    let thermo_index = lines
        .iter()
        .position(|line| line.trim().to_ascii_lowercase().starts_with("ther"))
        .ok_or_else(|| ModelParseError::new("thermo header not found"))?;
    let values_index = thermo_index + 1;
    let values_line = lines
        .get(values_index)
        .ok_or_else(|| ModelParseError::new("thermo temperature header missing"))?;
    let values_line_no = values_index + 1;
    let mut global_temperatures_k = Vec::new();
    for index in 0..4 {
        let start = index * 10;
        let text = field(values_line, start, start + 10);
        global_temperatures_k.push(parse_number(text, values_line_no, "global temperature")?);
    }
    let date = field(values_line, 40, 50).trim().to_owned();
    let mut records = vec![SourceModelRecord::NasaThermoHeader {
        source: source_id.to_owned(),
        source_line: values_line_no as u32,
        accuracy: AccuracyLabel::Unknown,
        global_temperatures_k,
        date,
    }];

    let mut section = NasaSection::Products;
    let mut index = values_index + 1;
    while index < lines.len() {
        let header = &lines[index];
        let trimmed = header.trim();
        if trimmed.is_empty() || trimmed.starts_with('!') {
            index += 1;
            continue;
        }
        let species_line_no = index + 1;
        let name = field(header, 0, 15).trim().to_owned();
        let reference_text = field(header, 15, 80).trim().to_owned();
        let upper_name = name.to_ascii_uppercase();
        if upper_name.starts_with("END") {
            if upper_name.contains("REACT") {
                break;
            }
            if upper_name.contains("PRODUCT") {
                section = NasaSection::Reactants;
                index += 1;
                continue;
            }
            return Err(ModelParseError::at(
                index + 1,
                format!("unsupported thermo section marker `{name}`"),
            ));
        }
        let line2_index = index + 1;
        let line2 = lines.get(line2_index).ok_or_else(|| {
            ModelParseError::at(index + 1, "species header missing mandatory data line")
        })?;
        let line2_no = line2_index + 1;
        let interval_count = parse_u8(field(line2, 0, 2), line2_no, "interval count")?;
        let date_entry = field(line2, 3, 9).trim().to_owned();
        let mut elements = Vec::new();
        for element_index in 0..5 {
            let start = 10 + element_index * 8;
            let symbol = field(line2, start, start + 2).trim();
            if symbol.is_empty() {
                continue;
            }
            let count = parse_number(
                field(line2, start + 2, start + 8),
                line2_no,
                "element count",
            )?;
            elements.push(NasaElement {
                element: symbol.to_owned(),
                atoms: count,
            });
        }
        let phase_code: i32 = parse_i32(field(line2, 50, 52), line2_no, "phase code")?;
        let molecular_weight_g_per_mol =
            parse_number(field(line2, 52, 65), line2_no, "molecular weight")?;
        let standard_enthalpy_j_per_mol =
            parse_number(field(line2, 65, 80), line2_no, "standard enthalpy")?;

        let mut intervals = Vec::new();
        let mut reactant_temperature_bounds_k = None;
        let mut reactant_extra_field = None;
        index += 2;
        if interval_count == 0 {
            let line = lines.get(index).ok_or_else(|| {
                ModelParseError::at(line2_no, "reactant-only record missing temperature line")
            })?;
            let line_no = index + 1;
            let low = parse_number(field(line, 0, 11), line_no, "reactant temperature low")?;
            let high = parse_number(field(line, 11, 22), line_no, "reactant temperature high")?;
            // Validate the placeholder count/exponents are as written in the
            // CEA format (zero count, zero exponents) instead of dropping
            // unexpected data.
            let term_count = parse_number(field(line, 22, 23), line_no, "reactant term count")?;
            if term_count != 0.0 {
                return Err(ModelParseError::at(
                    line_no,
                    "reactant-only record has nonzero term count",
                ));
            }
            for exponent_index in 0..8 {
                let start = 23 + exponent_index * 5;
                let value = parse_number(field(line, start, start + 5), line_no, "exponent")?;
                if value != 0.0 {
                    return Err(ModelParseError::at(
                        line_no,
                        "reactant-only record has nonzero exponent",
                    ));
                }
            }
            let extra = parse_number(field(line, 65, 80), line_no, "reactant extra field")?;
            reactant_temperature_bounds_k = Some(vec![low, high]);
            reactant_extra_field = Some(extra);
            index += 1;
        } else {
            for _ in 0..interval_count {
                let header_line = lines.get(index).ok_or_else(|| {
                    ModelParseError::at(index + 1, "missing thermodynamic interval header")
                })?;
                let header_no = index + 1;
                let first_coeff_line = lines.get(index + 1).ok_or_else(|| {
                    ModelParseError::at(header_no, "missing thermodynamic coefficient line 1")
                })?;
                let second_coeff_line = lines.get(index + 2).ok_or_else(|| {
                    ModelParseError::at(header_no, "missing thermodynamic coefficient line 2")
                })?;
                let low = parse_number(field(header_line, 0, 11), header_no, "interval low T")?;
                let high = parse_number(field(header_line, 11, 22), header_no, "interval high T")?;
                let term_count = parse_number(field(header_line, 22, 23), header_no, "term count")?;
                if !term_count.is_finite() || term_count.fract() != 0.0 || term_count <= 0.0 {
                    return Err(ModelParseError::at(
                        header_no,
                        "term count must be a positive integer",
                    ));
                }
                let mut exponents = Vec::with_capacity(8);
                for exponent_index in 0..8 {
                    let start = 23 + exponent_index * 5;
                    exponents.push(parse_number(
                        field(header_line, start, start + 5),
                        header_no,
                        "exponent",
                    )?);
                }
                let mut coefficients = Vec::with_capacity(9);
                for coeff_index in 0..5 {
                    let start = coeff_index * 16;
                    coefficients.push(parse_fortran_number(
                        field(first_coeff_line, start, start + 16),
                        header_no,
                        "thermodynamic coefficient",
                    )?);
                }
                for coeff_index in 0..2 {
                    let start = coeff_index * 16;
                    coefficients.push(parse_fortran_number(
                        field(second_coeff_line, start, start + 16),
                        header_no,
                        "thermodynamic coefficient",
                    )?);
                }
                coefficients.push(parse_fortran_number(
                    field(second_coeff_line, 48, 64),
                    header_no,
                    "thermodynamic b1 coefficient",
                )?);
                coefficients.push(parse_fortran_number(
                    field(second_coeff_line, 64, 80),
                    header_no,
                    "thermodynamic b2 coefficient",
                )?);
                let extra = parse_number(field(header_line, 65, 80), header_no, "extra field")?;
                intervals.push(NasaThermoInterval {
                    temperature_low_k: low,
                    temperature_high_k: high,
                    term_count: term_count as u8,
                    exponents,
                    coefficients,
                    source_extra_field: extra,
                    source_line: header_no as u32,
                });
                index += 3;
            }
        }
        records.push(SourceModelRecord::NasaThermoSpecies {
            source: source_id.to_owned(),
            source_line: species_line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            section,
            name,
            reference_text,
            date: date_entry,
            phase_code,
            molecular_weight_g_per_mol,
            standard_enthalpy_j_per_mol,
            elements,
            interval_count,
            intervals,
            reactant_temperature_bounds_k,
            reactant_extra_field,
        });
    }
    Ok(records)
}

/// Parse a NASA CEA `trans.inp` text file into source-faithful records.
pub fn parse_nasa_transport(
    bytes: &[u8],
    source_id: &str,
) -> Result<Vec<SourceModelRecord>, ModelParseError> {
    let lines = decode_lines(bytes);
    let title_index = lines
        .iter()
        .position(|line| line.trim().to_ascii_lowercase().starts_with("tran"))
        .ok_or_else(|| ModelParseError::new("transport header not found"))?;
    let mut records = Vec::new();
    let mut index = title_index + 1;
    while index < lines.len() {
        let header = &lines[index];
        let trimmed = header.trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("end") || trimmed.eq_ignore_ascii_case("last") {
            break;
        }
        let header_no = index + 1;
        let name = field(header, 0, 16).trim().to_owned();
        let secondary = field(header, 16, 32).trim();
        let secondary_name = if secondary.is_empty() {
            None
        } else {
            Some(secondary.to_owned())
        };
        let first_property = field(header, 34, 35);
        let viscosity_count = parse_u8(field(header, 35, 36), header_no, "viscosity count")?;
        let second_property = field(header, 36, 37);
        let conductivity_count = parse_u8(field(header, 37, 38), header_no, "conductivity count")?;
        if first_property != "V" || second_property != "C" {
            return Err(ModelParseError::at(
                header_no,
                "transport header must declare V and C coefficient counts",
            ));
        }
        let reference = field(header, 38, header.len()).trim().to_owned();
        index += 1;
        let mut entries = Vec::new();
        let mut viscosity_seen = 0u8;
        let mut conductivity_seen = 0u8;
        for _ in 0..(viscosity_count + conductivity_count) {
            let line = lines.get(index).ok_or_else(|| {
                ModelParseError::at(
                    header_no,
                    "transport species missing expected coefficient line",
                )
            })?;
            let line_no = index + 1;
            let property = match field(line, 1, 2) {
                "V" => {
                    viscosity_seen += 1;
                    NasaTransportProperty::Viscosity
                }
                "C" => {
                    conductivity_seen += 1;
                    NasaTransportProperty::Conductivity
                }
                other => {
                    return Err(ModelParseError::at(
                        line_no,
                        format!("unknown transport property code `{other}`"),
                    ));
                }
            };
            let low = parse_number(field(line, 2, 11), line_no, "transport low T")?;
            let high = parse_number(field(line, 11, 20), line_no, "transport high T")?;
            let mut coefficients = Vec::with_capacity(4);
            for coeff_index in 0..4 {
                let start = 20 + coeff_index * 15;
                coefficients.push(parse_fortran_number(
                    field(line, start, start + 15),
                    line_no,
                    "transport coefficient",
                )?);
            }
            entries.push(NasaTransportEntry {
                property,
                temperature_low_k: low,
                temperature_high_k: high,
                coefficients,
                source_line: line_no as u32,
            });
            index += 1;
        }
        if viscosity_seen != viscosity_count || conductivity_seen != conductivity_count {
            return Err(ModelParseError::at(
                header_no,
                "transport coefficient counts do not match header",
            ));
        }
        records.push(SourceModelRecord::NasaTransportSpecies {
            source: source_id.to_owned(),
            source_line: header_no as u32,
            accuracy: AccuracyLabel::Unknown,
            name,
            secondary_name,
            reference,
            viscosity_interval_count: viscosity_count,
            conductivity_interval_count: conductivity_count,
            entries,
        });
    }
    Ok(records)
}

fn decode_lines(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|&byte| byte == b'\n')
        .map(|line| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            match std::str::from_utf8(line) {
                Ok(text) => text.to_owned(),
                Err(_) => line.iter().map(|&byte| char::from(byte)).collect(),
            }
        })
        .collect()
}

fn field(line: &str, start: usize, end: usize) -> &str {
    let bytes = line.as_bytes();
    if start >= bytes.len() {
        return "";
    }
    let end = end.min(bytes.len());
    if end <= start {
        return "";
    }
    std::str::from_utf8(&bytes[start..end]).unwrap_or("")
}

fn parse_number(text: &str, line: usize, what: &str) -> Result<f64, ModelParseError> {
    let trimmed = text.trim();
    trimmed
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| ModelParseError::at(line, format!("invalid {what} `{trimmed}`")))
}

fn parse_fortran_number(text: &str, line: usize, what: &str) -> Result<f64, ModelParseError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(ModelParseError::at(line, format!("missing {what}")));
    }
    let replaced = trimmed.replace(['D', 'd'], "E");
    let mut normalized = String::with_capacity(replaced.len() + 1);
    let mut chars = replaced.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == 'E' || ch == 'e' {
            normalized.push('E');
            while chars.peek() == Some(&' ') {
                chars.next();
            }
            match chars.peek().copied() {
                Some('+') | Some('-') => {
                    if let Some(sign) = chars.next() {
                        normalized.push(sign);
                    }
                }
                _ => normalized.push('+'),
            }
        } else {
            normalized.push(ch);
        }
    }
    normalized
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
        .ok_or_else(|| ModelParseError::at(line, format!("invalid {what} `{trimmed}`")))
}

fn parse_u8(text: &str, line: usize, what: &str) -> Result<u8, ModelParseError> {
    text.trim()
        .parse::<u8>()
        .map_err(|_| ModelParseError::at(line, format!("invalid {what} `{}`", text.trim())))
}

fn parse_i32(text: &str, line: usize, what: &str) -> Result<i32, ModelParseError> {
    text.trim()
        .parse::<i32>()
        .map_err(|_| ModelParseError::at(line, format!("invalid {what} `{}`", text.trim())))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_fortran_numbers_and_short_lines() {
        assert_eq!(
            parse_fortran_number(" 0.61205763E 00", 1, "x").unwrap(),
            0.61205763
        );
        assert_eq!(
            parse_fortran_number("-0.67714354E 02", 1, "x").unwrap(),
            -67.714354
        );
        assert_eq!(parse_fortran_number(" 1.0D+00", 1, "x").unwrap(), 1.0);
        assert!(parse_fortran_number("", 1, "x").is_err());
        assert!(parse_fortran_number("abc", 1, "x").is_err());
        assert_eq!(field("END", 0, 15), "END");
        assert_eq!(field("abc", 10, 20), "");
    }
}
