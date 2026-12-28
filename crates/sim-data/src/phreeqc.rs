//! Pure parser for USGS PHREEQC database input files.
//!
//! The parser reads the supported database sections line by line, preserves
//! source tokens and line numbers, and rejects malformed or unsupported lines
//! instead of silently dropping data. It does not modify scientific values.

use crate::models::{
    ModelParseError, PhreeqcComponent, PhreeqcMasterSection, PhreeqcOption, PhreeqcSpeciesSection,
    SourceModelRecord, finite_f64, is_known_phreeqc_option, phreeqc_option_problem,
};
use crate::schema::AccuracyLabel;

const SECTION_KEYWORDS: &[&str] = &[
    "SOLUTION_MASTER_SPECIES",
    "SOLUTION_SPECIES",
    "PHASES",
    "GAS_BINARY_PARAMETERS",
    "EXCHANGE_MASTER_SPECIES",
    "EXCHANGE_SPECIES",
    "SURFACE_MASTER_SPECIES",
    "SURFACE_SPECIES",
    "MEAN_GAMMAS",
    "RATES",
    "PITZER",
    "END",
];

/// Parse a PHREEQC database file into source-faithful model records.
///
/// `source_id` is stored on every record; `bytes` are decoded line by line
/// with a Latin-1 fallback for non-UTF-8 comment bytes. Comments are stripped
/// from data lines; RATES script lines are retained verbatim.
pub fn parse_phreeqc(
    bytes: &[u8],
    source_id: &str,
) -> Result<Vec<SourceModelRecord>, ModelParseError> {
    let lines = decode_lines(bytes);
    let sections = split_sections(&lines)?;
    let mut records = Vec::new();
    for (keyword, content) in sections {
        match keyword.as_str() {
            "SOLUTION_MASTER_SPECIES" => parse_master(
                &content,
                source_id,
                PhreeqcMasterSection::Solution,
                &mut records,
            )?,
            "EXCHANGE_MASTER_SPECIES" => parse_master(
                &content,
                source_id,
                PhreeqcMasterSection::Exchange,
                &mut records,
            )?,
            "SURFACE_MASTER_SPECIES" => parse_master(
                &content,
                source_id,
                PhreeqcMasterSection::Surface,
                &mut records,
            )?,
            "SOLUTION_SPECIES" => parse_species(
                &content,
                source_id,
                PhreeqcSpeciesSection::Solution,
                &mut records,
            )?,
            "EXCHANGE_SPECIES" => parse_species(
                &content,
                source_id,
                PhreeqcSpeciesSection::Exchange,
                &mut records,
            )?,
            "SURFACE_SPECIES" => parse_species(
                &content,
                source_id,
                PhreeqcSpeciesSection::Surface,
                &mut records,
            )?,
            "PHASES" => parse_phases(&content, source_id, &mut records)?,
            "GAS_BINARY_PARAMETERS" => {
                parse_gas_binary(&content, source_id, &mut records)?;
            }
            "MEAN_GAMMAS" => parse_mean_gammas(&content, source_id, &mut records)?,
            "PITZER" => parse_pitzer(&content, source_id, &mut records)?,
            "RATES" => parse_rates(&content, source_id, &mut records)?,
            "END" => {}
            other => {
                return Err(ModelParseError::new(format!(
                    "unsupported PHREEQC section `{other}`"
                )));
            }
        }
    }
    Ok(records)
}

type SourceLine = (usize, String);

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

fn split_sections(lines: &[String]) -> Result<Vec<(String, Vec<SourceLine>)>, ModelParseError> {
    let mut sections: Vec<(String, Vec<SourceLine>)> = Vec::new();
    let mut current: Option<(String, Vec<SourceLine>)> = None;
    for (index, raw) in lines.iter().enumerate() {
        let line_no = index + 1;
        let trimmed = raw.trim();
        let starts_whitespace = raw.starts_with(' ') || raw.starts_with('\t');
        if !starts_whitespace && SECTION_KEYWORDS.contains(&trimmed) {
            if let Some(section) = current.take() {
                sections.push(section);
            }
            if trimmed == "END" {
                // Ignore trailing content after END.
                return Ok(sections);
            }
            current = Some((trimmed.to_owned(), Vec::new()));
            continue;
        }
        if let Some((_, content)) = current.as_mut() {
            content.push((line_no, raw.clone()));
        } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
            return Err(ModelParseError::at(
                line_no,
                "data found before first PHREEQC section keyword",
            ));
        }
    }
    if let Some(section) = current.take() {
        sections.push(section);
    }
    Ok(sections)
}

fn strip_comment(line: &str) -> &str {
    match line.find('#') {
        Some(index) => line[..index].trim(),
        None => line.trim(),
    }
}

fn parse_master(
    lines: &[SourceLine],
    source_id: &str,
    section: PhreeqcMasterSection,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    for (line_no, raw) in lines {
        let cleaned = strip_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = cleaned.split_whitespace().collect();
        if section == PhreeqcMasterSection::Solution {
            if !(4..=5).contains(&tokens.len()) {
                return Err(ModelParseError::at(
                    *line_no,
                    "solution master species line requires 4 or 5 fields",
                ));
            }
            let alkalinity = finite_f64(tokens[2]).ok_or_else(|| {
                ModelParseError::at(*line_no, "invalid alkalinity value in master species")
            })?;
            let gfw = if tokens.len() == 5 {
                Some(finite_f64(tokens[4]).ok_or_else(|| {
                    ModelParseError::at(*line_no, "invalid gfw value in master species")
                })?)
            } else {
                None
            };
            records.push(SourceModelRecord::PhreeqcMasterSpecies {
                source: source_id.to_owned(),
                source_line: *line_no as u32,
                accuracy: AccuracyLabel::Unknown,
                section,
                element: tokens[0].to_owned(),
                species: tokens[1].to_owned(),
                alkalinity: Some(alkalinity),
                gfw_formula: Some(tokens[3].to_owned()),
                gfw,
            });
        } else {
            if tokens.len() != 2 {
                return Err(ModelParseError::at(
                    *line_no,
                    "exchange/surface master species line requires 2 fields",
                ));
            }
            records.push(SourceModelRecord::PhreeqcMasterSpecies {
                source: source_id.to_owned(),
                source_line: *line_no as u32,
                accuracy: AccuracyLabel::Unknown,
                section,
                element: tokens[0].to_owned(),
                species: tokens[1].to_owned(),
                alkalinity: None,
                gfw_formula: None,
                gfw: None,
            });
        }
    }
    Ok(())
}

fn is_option_line(cleaned: &str) -> bool {
    let Some(first) = cleaned.split_whitespace().next() else {
        return false;
    };
    if first.starts_with('-') {
        return true;
    }
    let normalized = first.to_ascii_lowercase();
    is_known_phreeqc_option(&normalized)
}

fn parse_option_line(cleaned: &str, line_no: usize) -> Result<Vec<PhreeqcOption>, ModelParseError> {
    let mut options = Vec::new();
    for segment in cleaned.split(';') {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        let mut parts = segment.split_whitespace();
        let Some(first) = parts.next() else {
            continue;
        };
        let name = first
            .strip_prefix('-')
            .unwrap_or(first)
            .to_ascii_lowercase();
        let option = PhreeqcOption {
            name,
            arguments: parts.map(str::to_owned).collect(),
        };
        if let Some(problem) = phreeqc_option_problem(&option) {
            return Err(ModelParseError::at(line_no, problem));
        }
        options.push(option);
    }
    Ok(options)
}

fn parse_species(
    lines: &[SourceLine],
    source_id: &str,
    section: PhreeqcSpeciesSection,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    let mut current: Option<(u32, String, Vec<PhreeqcOption>)> = None;
    for (line_no, raw) in lines {
        let cleaned = strip_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        if is_option_line(cleaned) {
            let Some((_, _, options)) = current.as_mut() else {
                return Err(ModelParseError::at(
                    *line_no,
                    "option line before any reaction",
                ));
            };
            options.extend(parse_option_line(cleaned, *line_no)?);
        } else if cleaned.contains('=') {
            if let Some((line, reaction, options)) = current.take() {
                records.push(SourceModelRecord::PhreeqcSpecies {
                    source: source_id.to_owned(),
                    source_line: line,
                    accuracy: AccuracyLabel::Unknown,
                    section,
                    reaction,
                    options,
                });
            }
            current = Some((*line_no as u32, cleaned.to_owned(), Vec::new()));
        } else {
            return Err(ModelParseError::at(
                *line_no,
                format!("unexpected line in species section: `{cleaned}`"),
            ));
        }
    }
    if let Some((line, reaction, options)) = current {
        records.push(SourceModelRecord::PhreeqcSpecies {
            source: source_id.to_owned(),
            source_line: line,
            accuracy: AccuracyLabel::Unknown,
            section,
            reaction,
            options,
        });
    }
    Ok(())
}

type PhaseDraft = (u32, String, Option<String>, Vec<PhreeqcOption>);

fn finish_phase(
    source_id: &str,
    draft: PhaseDraft,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    let (line, name, reaction, options) = draft;
    let reaction = reaction.ok_or_else(|| {
        ModelParseError::at(
            usize::try_from(line).unwrap_or(0),
            "phase missing reaction line",
        )
    })?;
    records.push(SourceModelRecord::PhreeqcPhase {
        source: source_id.to_owned(),
        source_line: line,
        accuracy: AccuracyLabel::Unknown,
        name,
        reaction,
        options,
    });
    Ok(())
}

fn parse_phases(
    lines: &[SourceLine],
    source_id: &str,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    let mut current: Option<PhaseDraft> = None;
    for (line_no, raw) in lines {
        let cleaned = strip_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        if is_option_line(cleaned) {
            let Some((_, _, reaction, options)) = current.as_mut() else {
                return Err(ModelParseError::at(
                    *line_no,
                    "option line before any phase",
                ));
            };
            if reaction.is_none() {
                return Err(ModelParseError::at(
                    *line_no,
                    "phase option line before reaction line",
                ));
            }
            options.extend(parse_option_line(cleaned, *line_no)?);
        } else if cleaned.contains('=') {
            let Some((_, _, reaction, _)) = current.as_mut() else {
                return Err(ModelParseError::at(
                    *line_no,
                    "phase reaction line before phase name",
                ));
            };
            if reaction.is_some() {
                return Err(ModelParseError::at(
                    *line_no,
                    "duplicate reaction line for phase",
                ));
            }
            *reaction = Some(cleaned.to_owned());
        } else {
            if let Some(draft) = current.take() {
                finish_phase(source_id, draft, records)?;
            }
            current = Some((*line_no as u32, cleaned.to_owned(), None, Vec::new()));
        }
    }
    if let Some(draft) = current {
        finish_phase(source_id, draft, records)?;
    }
    Ok(())
}

fn parse_gas_binary(
    lines: &[SourceLine],
    source_id: &str,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    for (line_no, raw) in lines {
        let cleaned = strip_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = cleaned.split_whitespace().collect();
        if tokens.len() != 3 {
            return Err(ModelParseError::at(
                *line_no,
                "gas binary parameter line requires 3 fields",
            ));
        }
        let value = finite_f64(tokens[2])
            .ok_or_else(|| ModelParseError::at(*line_no, "invalid gas binary parameter value"))?;
        records.push(SourceModelRecord::PhreeqcGasBinaryParameter {
            source: source_id.to_owned(),
            source_line: *line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            gas_a: tokens[0].to_owned(),
            gas_b: tokens[1].to_owned(),
            value,
        });
    }
    Ok(())
}

fn parse_mean_gammas(
    lines: &[SourceLine],
    source_id: &str,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    for (line_no, raw) in lines {
        let cleaned = strip_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = cleaned.split_whitespace().collect();
        if tokens.len() < 3 || tokens.len().is_multiple_of(2) {
            return Err(ModelParseError::at(
                *line_no,
                "mean gamma line requires a name followed by species/coefficient pairs",
            ));
        }
        let mut components = Vec::new();
        for pair in tokens[1..].as_chunks::<2>().0 {
            let coefficient = finite_f64(pair[1])
                .ok_or_else(|| ModelParseError::at(*line_no, "invalid mean gamma coefficient"))?;
            components.push(PhreeqcComponent {
                species: pair[0].to_owned(),
                coefficient,
            });
        }
        records.push(SourceModelRecord::PhreeqcMeanGamma {
            source: source_id.to_owned(),
            source_line: *line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            name: tokens[0].to_owned(),
            components,
        });
    }
    Ok(())
}

fn parse_pitzer(
    lines: &[SourceLine],
    source_id: &str,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    let mut parameter: Option<String> = None;
    for (line_no, raw) in lines {
        let cleaned = strip_comment(raw);
        if cleaned.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = cleaned.split_whitespace().collect();
        if tokens[0].starts_with('-') {
            if tokens.len() != 1 {
                return Err(ModelParseError::at(
                    *line_no,
                    "Pitzer subkeyword line must contain only the subkeyword",
                ));
            }
            let name = tokens[0].to_ascii_uppercase();
            if !matches!(
                name.as_str(),
                "-B0" | "-B1" | "-B2" | "-C0" | "-LAMBDA" | "-THETA" | "-PSI" | "-ZETA"
            ) {
                return Err(ModelParseError::at(
                    *line_no,
                    format!("unknown Pitzer subkeyword `{name}`"),
                ));
            }
            parameter = Some(name);
            continue;
        }
        let Some(current) = parameter.as_deref() else {
            return Err(ModelParseError::at(
                *line_no,
                "Pitzer parameter line before subkeyword",
            ));
        };
        let Some(split) = tokens.iter().position(|token| finite_f64(token).is_some()) else {
            return Err(ModelParseError::at(
                *line_no,
                "Pitzer parameter line has no numeric values",
            ));
        };
        let components: Vec<String> = tokens[..split].iter().map(|s| (*s).to_owned()).collect();
        let values = tokens[split..]
            .iter()
            .map(|token| {
                finite_f64(token)
                    .ok_or_else(|| ModelParseError::at(*line_no, "invalid Pitzer parameter value"))
            })
            .collect::<Result<Vec<f64>, _>>()?;
        let expected_components = if matches!(current, "-PSI" | "-ZETA") {
            3
        } else {
            2
        };
        if components.len() != expected_components {
            return Err(ModelParseError::at(
                *line_no,
                format!(
                    "Pitzer parameter {current} requires {expected_components} components, found {}",
                    components.len()
                ),
            ));
        }
        if values.is_empty() || values.len() > 6 {
            return Err(ModelParseError::at(
                *line_no,
                "Pitzer parameter requires one to six numeric values",
            ));
        }
        records.push(SourceModelRecord::PhreeqcPitzerParameter {
            source: source_id.to_owned(),
            source_line: *line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            parameter: current.to_owned(),
            components,
            values,
        });
    }
    Ok(())
}

fn parse_rates(
    lines: &[SourceLine],
    source_id: &str,
    records: &mut Vec<SourceModelRecord>,
) -> Result<(), ModelParseError> {
    let mut position = 0usize;
    while position < lines.len() {
        let (line_no, raw) = &lines[position];
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            position += 1;
            continue;
        }
        if raw.starts_with(' ') || raw.starts_with('\t') || trimmed.starts_with('-') {
            return Err(ModelParseError::at(
                *line_no,
                "expected RATES program name line",
            ));
        }
        let name = trimmed.to_owned();
        position += 1;
        let mut found_start = false;
        while position < lines.len() {
            let (candidate_no, candidate) = &lines[position];
            let candidate = candidate.trim();
            if candidate.is_empty() || candidate.starts_with('#') {
                position += 1;
                continue;
            }
            if candidate == "-start" {
                position += 1;
                found_start = true;
                break;
            }
            return Err(ModelParseError::at(
                *candidate_no,
                "expected -start after RATES program name",
            ));
        }
        if !found_start {
            return Err(ModelParseError::at(
                *line_no,
                "RATES program is missing -start",
            ));
        }
        let mut script_lines = Vec::new();
        let mut found_end = false;
        while position < lines.len() {
            let (_, candidate) = &lines[position];
            if candidate.trim() == "-end" {
                position += 1;
                found_end = true;
                break;
            }
            script_lines.push(candidate.clone());
            position += 1;
        }
        if !found_end {
            return Err(ModelParseError::at(
                *line_no,
                "RATES program is missing -end",
            ));
        }
        records.push(SourceModelRecord::PhreeqcRateProgram {
            source: source_id.to_owned(),
            source_line: *line_no as u32,
            accuracy: AccuracyLabel::Unknown,
            name,
            script_lines,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const SAMPLE: &[u8] = b"# \xb0 comment\r\n\
SOLUTION_MASTER_SPECIES\n\
H H+ -1 H 1.008\n\
E e- 1 0 0\n\
EXCHANGE_MASTER_SPECIES\n\
X X-\n\
SURFACE_MASTER_SPECIES\n\
Hfo_s Hfo_sOH\n\
SOLUTION_SPECIES\n\
H2O = OH- + H+\n\
\t-log_k -14; -delta_h 13.36 kcal\n\
\t-gamma 3.5 0\n\
EXCHANGE_SPECIES\n\
X- = X-\n\
\t-log_k 0\n\
SURFACE_SPECIES\n\
Hfo_sOH = Hfo_sOH\n\
\t-log_k 0\n\
PHASES\n\
Calcite\n\
\tCaCO3 = CO3-2 + Ca+2\n\
\t-log_k -8.48\n\
\t-analytic 17.118 -0.046528 -3496\n\
GAS_BINARY_PARAMETERS\n\
H2O(g) CO2(g) 0.19\n\
MEAN_GAMMAS\n\
NaCl Na+ 1 Cl- 1\n\
PITZER\n\
-B0\n\
Na+ Cl- 0.0765\n\
-B1\n\
Na+ Cl- 0.2664 0 0 0.001\n\
RATES\n\
Quartz\n\
  -start\n\
10 moles = 1\n\
  -end\n\
END\n";

    #[test]
    fn parses_synthetic_phreeqc_database() {
        let records = parse_phreeqc(SAMPLE, "synthetic-source").unwrap();
        assert_eq!(records.len(), 13);
        let mut masters = 0;
        let mut species_count = 0;
        let mut phases = 0;
        let mut gas = 0;
        let mut mean = 0;
        let mut pitzer = 0;
        let mut rates = 0;
        for record in &records {
            match record {
                SourceModelRecord::PhreeqcMasterSpecies { source, .. } => {
                    assert_eq!(source, "synthetic-source");
                    masters += 1;
                }
                SourceModelRecord::PhreeqcSpecies { .. } => species_count += 1,
                SourceModelRecord::PhreeqcPhase { .. } => phases += 1,
                SourceModelRecord::PhreeqcGasBinaryParameter { .. } => gas += 1,
                SourceModelRecord::PhreeqcMeanGamma { .. } => mean += 1,
                SourceModelRecord::PhreeqcPitzerParameter { .. } => pitzer += 1,
                SourceModelRecord::PhreeqcRateProgram { .. } => rates += 1,
                _ => panic!("unexpected record kind"),
            }
        }
        assert_eq!(
            (masters, species_count, phases, gas, mean, pitzer, rates),
            (4, 3, 1, 1, 1, 2, 1)
        );

        let species = records
            .iter()
            .find_map(|record| match record {
                SourceModelRecord::PhreeqcSpecies {
                    reaction, options, ..
                } if reaction == "H2O = OH- + H+" => Some(options),
                _ => None,
            })
            .unwrap();
        assert_eq!(species.len(), 3);
        assert_eq!(species[0].name, "log_k");
        assert_eq!(species[0].arguments, vec!["-14"]);
        assert_eq!(species[1].name, "delta_h");
        assert_eq!(species[1].arguments, vec!["13.36", "kcal"]);
        assert_eq!(species[2].name, "gamma");

        let rate = records
            .iter()
            .find_map(|record| match record {
                SourceModelRecord::PhreeqcRateProgram {
                    name, script_lines, ..
                } => Some((name, script_lines)),
                _ => None,
            })
            .unwrap();
        assert_eq!(rate.0, "Quartz");
        assert!(rate.1.iter().any(|line| line.trim() == "10 moles = 1"));
    }

    #[test]
    fn rejects_unknown_option_and_malformed_line() {
        let bad_option = b"SOLUTION_SPECIES\nH+ = H+\n\t-log_k 0\n\t-unknown 1\nEND\n";
        let error = parse_phreeqc(bad_option, "s").unwrap_err();
        assert!(error.to_string().contains("unknown PHREEQC option"));

        let bad_line = b"SOLUTION_SPECIES\nthis is not a reaction\nEND\n";
        let error = parse_phreeqc(bad_line, "s").unwrap_err();
        assert!(error.to_string().contains("unexpected line"));
    }
}
