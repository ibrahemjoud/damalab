//! Parser for CHNOSZ OBIGT aqueous organic species CSV files.

use crate::models::ModelParseError;

const EXPECTED_COLUMNS: [&str; 22] = [
    "name",
    "abbrv",
    "formula",
    "state",
    "ref1",
    "ref2",
    "date",
    "model",
    "E_units",
    "G",
    "H",
    "S",
    "Cp",
    "V",
    "a1.a",
    "a2.b",
    "a3.c",
    "a4.d",
    "c1.e",
    "c2.f",
    "omega.lambda",
    "z.T",
];

/// One source-faithful aqueous organic species row from CHNOSZ OBIGT.
#[derive(Debug, Clone, PartialEq)]
pub struct ChnoszAqueousSpecies {
    /// Species name as written (`acetic acid`, `acetate`, ...).
    pub name: String,
    /// Abbreviation as written, or `None` for `NA`.
    pub abbreviation: Option<String>,
    /// Formula with charge suffix as written (`C2H3O2-`).
    pub formula: String,
    /// State as written (`aq`).
    pub state: String,
    /// Primary literature reference key as written (for example `Sho95`).
    pub primary_reference: String,
    /// Optional secondary reference key.
    pub secondary_reference: Option<String>,
    /// Source date string as written.
    pub date: String,
    /// Source model name (`HKF`, ...).
    pub model: String,
    /// Energy unit as written (`cal`).
    pub energy_unit: String,
    /// Remaining numeric fields in source order (`G` through `z.T`),
    /// preserving `None` for the source token `NA`.
    pub numeric_fields: Vec<(String, Option<f64>)>,
    /// One-based line number in the CSV, including the header as line 1.
    pub source_line: u32,
}

impl ChnoszAqueousSpecies {
    /// Return the finite value of a numeric field by name, or `None` when
    /// absent or `NA`.
    #[must_use]
    pub fn numeric(&self, name: &str) -> Option<f64> {
        self.numeric_fields
            .iter()
            .find(|(field, _)| field == name)
            .and_then(|(_, value)| *value)
    }

    /// True when the named numeric field is present in the source row (even
    /// when its value is `NA`).
    #[must_use]
    pub fn has_numeric_field(&self, name: &str) -> bool {
        self.numeric_fields.iter().any(|(field, _)| field == name)
    }
}

fn optional_text(token: &str) -> Option<String> {
    let trimmed = token.trim();
    if trimmed.is_empty() || trimmed == "NA" {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

fn parse_csv_line(line: &str) -> Result<Vec<String>, String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;
    let mut field_started = false;
    let mut just_closed_quote = false;
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                    just_closed_quote = true;
                }
            } else {
                current.push(ch);
            }
            continue;
        }
        match ch {
            ',' => {
                fields.push(std::mem::take(&mut current));
                field_started = false;
                just_closed_quote = false;
            }
            '"' => {
                if field_started {
                    return Err("quote appears in the middle of an unquoted field".to_owned());
                }
                in_quotes = true;
                field_started = true;
                just_closed_quote = false;
            }
            other => {
                if just_closed_quote {
                    return Err("unexpected text after closing quote".to_owned());
                }
                current.push(other);
                field_started = true;
            }
        }
    }
    if in_quotes {
        return Err("unclosed quoted field".to_owned());
    }
    fields.push(current);
    Ok(fields)
}

/// Parse CHNOSZ `inst/extdata/OBIGT/organic_aq.csv` bytes into source-faithful
/// aqueous species records.
pub fn parse_chnosz_organic_aq(input: &[u8]) -> Result<Vec<ChnoszAqueousSpecies>, ModelParseError> {
    let text = std::str::from_utf8(input)
        .map_err(|error| ModelParseError::new(format!("CSV is not valid UTF-8: {error}")))?;
    let mut lines = text.lines().enumerate();
    let Some((_, header_line)) = lines.next() else {
        return Err(ModelParseError::new("CSV is empty"));
    };
    let header_line = header_line.strip_prefix('\u{feff}').unwrap_or(header_line);
    let header = parse_csv_line(header_line.trim_end_matches('\r'))
        .map_err(|message| ModelParseError::at(1, message))?;
    if header.len() != EXPECTED_COLUMNS.len()
        || header
            .iter()
            .zip(EXPECTED_COLUMNS.iter())
            .any(|(found, expected)| found != expected)
    {
        return Err(ModelParseError::at(
            1,
            format!(
                "unexpected header; expected columns {}",
                EXPECTED_COLUMNS.join(",")
            ),
        ));
    }

    let mut records = Vec::new();
    for (line_index, raw_line) in lines {
        let line_number = line_index + 1;
        let line = raw_line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let fields =
            parse_csv_line(line).map_err(|message| ModelParseError::at(line_number, message))?;
        if fields.len() != EXPECTED_COLUMNS.len() {
            return Err(ModelParseError::at(
                line_number,
                format!(
                    "expected {} fields, found {}",
                    EXPECTED_COLUMNS.len(),
                    fields.len()
                ),
            ));
        }
        let required = |index: usize, name: &str| -> Result<String, ModelParseError> {
            let value = fields[index].trim();
            if value.is_empty() || value == "NA" {
                Err(ModelParseError::at(
                    line_number,
                    format!("required column `{name}` is empty or NA"),
                ))
            } else {
                Ok(value.to_owned())
            }
        };
        let name = required(0, "name")?;
        let abbreviation = optional_text(&fields[1]);
        let formula = required(2, "formula")?;
        let state = required(3, "state")?;
        let primary_reference = required(4, "ref1")?;
        let secondary_reference = optional_text(&fields[5]);
        let date = required(6, "date")?;
        let model = required(7, "model")?;
        let energy_unit = required(8, "E_units")?;
        let mut numeric_fields = Vec::new();
        for (offset, column) in EXPECTED_COLUMNS.iter().enumerate().skip(9) {
            let token = fields[offset].trim();
            let value = if token.is_empty() || token == "NA" {
                None
            } else {
                let number = token.parse::<f64>().map_err(|_| {
                    ModelParseError::at(
                        line_number,
                        format!("column `{column}` has non-numeric token `{token}`"),
                    )
                })?;
                if !number.is_finite() {
                    return Err(ModelParseError::at(
                        line_number,
                        format!("column `{column}` is not finite"),
                    ));
                }
                Some(number)
            };
            numeric_fields.push(((*column).to_owned(), value));
        }
        let source_line = u32::try_from(line_number)
            .map_err(|_| ModelParseError::at(line_number, "source line number exceeds u32"))?;
        records.push(ChnoszAqueousSpecies {
            name,
            abbreviation,
            formula,
            state,
            primary_reference,
            secondary_reference,
            date,
            model,
            energy_unit,
            numeric_fields,
            source_line,
        });
    }
    if records.is_empty() {
        return Err(ModelParseError::new(
            "CSV contains a header but no species records",
        ));
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn parses_quoted_names_and_na_values() {
        let csv = "\
name,abbrv,formula,state,ref1,ref2,date,model,E_units,G,H,S,Cp,V,a1.a,a2.b,a3.c,a4.d,c1.e,c2.f,omega.lambda,z.T
\"acetic acid\",CH3COOH,C2H4O2,aq,Sho95,NA,1992-03-06,HKF,cal,-94760,-116100,42.7,40.56,52.01,11.6198,5.218,2.5088,-2.9946,42.076,-1.5417,-0.15,0
acetate,CH3COO-,C2H3O2-,aq,Sho95,NA,1992-02-28,HKF,cal,-88270,-116160,20.6,6.2,40.5,7.7525,8.6996,7.5825,-3.1385,26.3,-3.86,1.3182,-1
water,NA,H2O,liq,JOH92,HGK84,2006-10-25,H2O,cal,NA,NA,NA,NA,NA,NA,NA,NA,NA,NA,NA,NA,NA
";
        let records = parse_chnosz_organic_aq(csv.as_bytes()).unwrap();
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].name, "acetic acid");
        assert_eq!(records[0].source_line, 2);
        assert_eq!(records[0].numeric("G"), Some(-94760.0));
        assert_eq!(records[0].numeric("z.T"), Some(0.0));
        assert_eq!(records[1].numeric("G"), Some(-88270.0));
        assert_eq!(records[2].numeric("G"), None);
        assert!(records[2].has_numeric_field("G"));
    }

    #[test]
    fn rejects_bad_header_rows_and_numbers() {
        assert!(parse_chnosz_organic_aq(b"").is_err());
        assert!(parse_chnosz_organic_aq(b"name,formula\n").is_err());
        let bad = "name,abbrv,formula,state,ref1,ref2,date,model,E_units,G,H,S,Cp,V,a1.a,a2.b,a3.c,a4.d,c1.e,c2.f,omega.lambda,z.T\nonly,two\n";
        assert!(parse_chnosz_organic_aq(bad.as_bytes()).is_err());
        let good_header = "name,abbrv,formula,state,ref1,ref2,date,model,E_units,G,H,S,Cp,V,a1.a,a2.b,a3.c,a4.d,c1.e,c2.f,omega.lambda,z.T\n";
        let bad_number = format!(
            "{good_header}test,NA,CH4,aq,ref,NA,date,HKF,cal,not-a-number,1,1,1,1,1,1,1,1,1,1,1,0\n"
        );
        assert!(parse_chnosz_organic_aq(bad_number.as_bytes()).is_err());
        let unclosed = format!(
            "{good_header}\"unclosed,NA,CH4,aq,ref,NA,date,HKF,cal,1,1,1,1,1,1,1,1,1,1,1,0\n"
        );
        assert!(parse_chnosz_organic_aq(unclosed.as_bytes()).is_err());
    }
}
