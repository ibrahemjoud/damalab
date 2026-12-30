//! Crystallography Open Database (COD) CIF parsing and generated catalog.
//!
//! Raw CIF files remain unmodified in `data/imported/`; this module only reads
//! selected source tags and records their raw strings plus parsed central
//! values. The catalog is a derived lookup/structure-reference layer, not a
//! thermodynamic model or a claim that a CIF structure is stable under all
//! conditions.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::formula::Formula;

/// Version of the generated COD crystal-structure catalog format.
pub const COD_CATALOG_SCHEMA_VERSION: u32 = 1;

/// A numeric source value preserved verbatim with its parsed central value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodValue {
    /// Raw CIF token exactly as read from the source file.
    pub raw: String,
    /// Parsed finite central numeric value, if the token is numeric.
    #[serde(default)]
    pub central: Option<f64>,
}

impl CodValue {
    fn from_raw(raw: String) -> Self {
        let central = parse_cif_central_number(&raw);
        Self { raw, central }
    }
}

/// Cell parameters from a COD CIF entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CodCell {
    /// `a` length in angstrom.
    pub a: Option<CodValue>,
    /// `b` length in angstrom.
    pub b: Option<CodValue>,
    /// `c` length in angstrom.
    pub c: Option<CodValue>,
    /// Alpha angle in degrees.
    pub alpha: Option<CodValue>,
    /// Beta angle in degrees.
    pub beta: Option<CodValue>,
    /// Gamma angle in degrees.
    pub gamma: Option<CodValue>,
    /// Cell volume in cubic angstrom.
    pub volume: Option<CodValue>,
}

/// One parsed COD crystal-structure record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodCrystalEntry {
    /// COD numeric identifier.
    pub cod_id: String,
    /// Raw CIF file name relative to the imported dataset root.
    pub source_file: String,
    /// SHA-256 of the raw CIF file.
    pub source_sha256: String,
    /// `_chemical_formula_sum` as written.
    #[serde(default)]
    pub chemical_formula_sum: Option<String>,
    /// Parsed element composition of `_chemical_formula_sum`.
    #[serde(default)]
    pub composition: BTreeMap<String, u32>,
    /// `_chemical_formula_structural` as written.
    #[serde(default)]
    pub chemical_formula_structural: Option<String>,
    /// `_chemical_name_mineral` or common name.
    #[serde(default)]
    pub mineral_name: Option<String>,
    /// `_chemical_name_systematic` or common name.
    #[serde(default)]
    pub chemical_name: Option<String>,
    /// Hermann-Mauguin space-group symbol.
    #[serde(default)]
    pub space_group: Option<String>,
    /// IT space-group number.
    #[serde(default)]
    pub space_group_it_number: Option<u32>,
    /// Cell parameters.
    pub cell: CodCell,
    /// Author list from the CIF loop.
    #[serde(default)]
    pub authors: Vec<String>,
    /// Publication title.
    #[serde(default)]
    pub title: Option<String>,
    /// Journal name.
    #[serde(default)]
    pub journal: Option<String>,
    /// Publication year.
    #[serde(default)]
    pub year: Option<i32>,
    /// DOI if present.
    #[serde(default)]
    pub doi: Option<String>,
    /// COD revision date from the CIF header.
    #[serde(default)]
    pub cod_date: Option<String>,
    /// COD revision number from the CIF header.
    #[serde(default)]
    pub cod_revision: Option<String>,
    /// Explicit note about what this catalog record is (structure reference).
    pub note: String,
}

/// Generated COD crystal-structure catalog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodCrystalStructureCatalog {
    /// Schema version.
    pub schema_version: u32,
    /// Dataset identifier.
    pub dataset_id: String,
    /// Source licence.
    pub licence: String,
    /// Source/attribution note.
    pub source: String,
    /// Entries sorted by COD id.
    pub entries: Vec<CodCrystalEntry>,
}

impl CodCrystalStructureCatalog {
    /// Validate basic catalog invariants.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != COD_CATALOG_SCHEMA_VERSION {
            return Err(format!(
                "unsupported COD catalog schema version {}; expected {}",
                self.schema_version, COD_CATALOG_SCHEMA_VERSION
            ));
        }
        if self.dataset_id.trim().is_empty() || self.licence.trim().is_empty() {
            return Err("COD catalog dataset_id and licence must not be empty".to_owned());
        }
        let mut seen = std::collections::BTreeSet::new();
        for entry in &self.entries {
            if entry.cod_id.trim().is_empty() || !seen.insert(entry.cod_id.as_str()) {
                return Err(format!("duplicate or empty COD id `{}`", entry.cod_id));
            }
            if entry.source_file.trim().is_empty()
                || !crate::digest::is_sha256_hex(&entry.source_sha256)
            {
                return Err(format!(
                    "COD entry `{}` has invalid source file/hash",
                    entry.cod_id
                ));
            }
            if entry.composition.is_empty() {
                return Err(format!(
                    "COD entry `{}` has empty parsed composition",
                    entry.cod_id
                ));
            }
        }
        Ok(())
    }

    /// Find entries whose composition matches `composition`.
    #[must_use]
    pub fn matches_composition<'a>(
        &'a self,
        composition: &BTreeMap<String, u32>,
    ) -> Vec<&'a CodCrystalEntry> {
        self.entries
            .iter()
            .filter(|entry| &entry.composition == composition)
            .collect()
    }

    /// Find entries whose formula matches `formula` by parsed composition.
    #[must_use]
    pub fn matches_formula<'a>(&'a self, formula: &str) -> Vec<&'a CodCrystalEntry> {
        let compact: String = formula.split_whitespace().collect();
        let Ok(parsed) = Formula::parse(&compact) else {
            return Vec::new();
        };
        let mut composition = BTreeMap::new();
        for (number, count) in parsed.iter() {
            if let Some(symbol) = crate::formula::element_symbol(number) {
                composition.insert(symbol.to_owned(), count);
            }
        }
        self.matches_composition(&composition)
    }
}

/// Error returned while parsing or validating a COD CIF catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodError {
    /// No `data_` block found.
    MissingDataBlock,
    /// Missing required `_cod_database_code`.
    MissingCodId,
    /// A required numeric cell tag was non-numeric.
    InvalidNumber {
        /// Tag name.
        tag: String,
        /// Raw token.
        raw: String,
    },
    /// Formula could not be parsed.
    InvalidFormula {
        /// Raw formula.
        formula: String,
        /// Parser message.
        message: String,
    },
    /// Duplicate CIF tokens/tags made parsing ambiguous.
    Parse(String),
}

impl fmt::Display for CodError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDataBlock => f.write_str("CIF has no data_ block"),
            Self::MissingCodId => f.write_str("CIF has no _cod_database_code tag"),
            Self::InvalidNumber { tag, raw } => {
                write!(f, "CIF tag `{tag}` has invalid numeric value `{raw}`")
            }
            Self::InvalidFormula { formula, message } => {
                write!(f, "CIF formula `{formula}` could not be parsed: {message}")
            }
            Self::Parse(message) => write!(f, "CIF parse error: {message}"),
        }
    }
}

impl std::error::Error for CodError {}

fn tokenize_cif(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut multiline: Option<String> = None;
    for line in text.lines() {
        if let Some(buffer) = &mut multiline {
            if line.starts_with(';') {
                tokens.push(std::mem::take(buffer));
                multiline = None;
            } else {
                buffer.push('\n');
                buffer.push_str(line);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(';') {
            multiline = Some(rest.to_owned());
            continue;
        }
        let chars: Vec<char> = line.chars().collect();
        let mut index = 0usize;
        while index < chars.len() {
            while index < chars.len() && chars[index].is_whitespace() {
                index += 1;
            }
            if index >= chars.len() || chars[index] == '#' {
                break;
            }
            if chars[index] == '\'' || chars[index] == '"' {
                let quote = chars[index];
                index += 1;
                let start = index;
                while index < chars.len() {
                    if chars[index] == quote
                        && (index + 1 >= chars.len() || chars[index + 1].is_whitespace())
                    {
                        break;
                    }
                    index += 1;
                }
                let value: String = chars[start..index.min(chars.len())].iter().collect();
                tokens.push(value);
                if index < chars.len() {
                    index += 1;
                }
            } else {
                let start = index;
                while index < chars.len() && !chars[index].is_whitespace() {
                    if chars[index] == '#' && index > start {
                        break;
                    }
                    index += 1;
                }
                let value: String = chars[start..index].iter().collect();
                if !value.is_empty() {
                    tokens.push(value);
                }
                if index < chars.len() && chars[index] == '#' {
                    break;
                }
            }
        }
    }
    if let Some(buffer) = multiline {
        tokens.push(buffer);
    }
    tokens
}

fn parse_cif_tags(text: &str) -> Result<BTreeMap<String, Vec<String>>, CodError> {
    let tokens = tokenize_cif(text);
    let mut tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut index = 0usize;
    let mut saw_data = false;
    while index < tokens.len() {
        let token = tokens[index].as_str();
        if token.starts_with("data_") {
            saw_data = true;
            index += 1;
            continue;
        }
        if token.eq_ignore_ascii_case("loop_") {
            index += 1;
            let mut loop_tags = Vec::new();
            while index < tokens.len() && tokens[index].starts_with('_') {
                loop_tags.push(tokens[index].clone());
                index += 1;
            }
            if loop_tags.is_empty() {
                continue;
            }
            let value_start = index;
            while index < tokens.len()
                && !tokens[index].starts_with('_')
                && !tokens[index].eq_ignore_ascii_case("loop_")
                && !tokens[index].starts_with("data_")
            {
                index += 1;
            }
            let values = &tokens[value_start..index];
            if !values.len().is_multiple_of(loop_tags.len()) {
                return Err(CodError::Parse(format!(
                    "loop with {} tags has {} values",
                    loop_tags.len(),
                    values.len()
                )));
            }
            for (offset, tag) in loop_tags.iter().enumerate() {
                let mut entries = Vec::new();
                for chunk in values.chunks(loop_tags.len()) {
                    entries.push(chunk[offset].clone());
                }
                tags.insert(tag.clone(), entries);
            }
            continue;
        }
        if token.starts_with('_') {
            let tag = token.to_owned();
            index += 1;
            if index < tokens.len() {
                let value = tokens[index].clone();
                index += 1;
                tags.insert(tag, vec![value]);
            }
            continue;
        }
        index += 1;
    }
    if !saw_data {
        return Err(CodError::MissingDataBlock);
    }
    Ok(tags)
}

fn first_tag(tags: &BTreeMap<String, Vec<String>>, name: &str) -> Option<String> {
    tags.get(name)
        .and_then(|values| values.first())
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && value != "." && value != "?")
}

fn parse_cif_central_number(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    let without_uncertainty = match trimmed.find('(') {
        Some(index) if trimmed.ends_with(')') => &trimmed[..index],
        _ => trimmed,
    };
    without_uncertainty
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite())
}

fn cod_value(
    tags: &BTreeMap<String, Vec<String>>,
    name: &str,
) -> Result<Option<CodValue>, CodError> {
    let Some(raw) = first_tag(tags, name) else {
        return Ok(None);
    };
    let value = CodValue::from_raw(raw.clone());
    if value.central.is_none() {
        return Err(CodError::InvalidNumber {
            tag: name.to_owned(),
            raw,
        });
    }
    Ok(Some(value))
}

/// Parse one COD CIF file into a catalog entry.
pub fn parse_cod_cif(
    source_file: &str,
    source_sha256: &str,
    text: &str,
) -> Result<CodCrystalEntry, CodError> {
    let tags = parse_cif_tags(text)?;
    let cod_id = first_tag(&tags, "_cod_database_code").ok_or(CodError::MissingCodId)?;
    let chemical_formula_sum = first_tag(&tags, "_chemical_formula_sum");
    let composition = if let Some(formula) = &chemical_formula_sum {
        let compact: String = formula.split_whitespace().collect();
        let parsed = Formula::parse(&compact).map_err(|error| CodError::InvalidFormula {
            formula: formula.clone(),
            message: error.to_string(),
        })?;
        let mut counts = BTreeMap::new();
        for (number, count) in parsed.iter() {
            let symbol = crate::formula::element_symbol(number)
                .ok_or_else(|| CodError::Parse(format!("invalid atomic number {number}")))?;
            counts.insert(symbol.to_owned(), count);
        }
        counts
    } else {
        BTreeMap::new()
    };
    let space_group_it_number = first_tag(&tags, "_space_group_IT_number")
        .or_else(|| first_tag(&tags, "_symmetry_Int_Tables_number"))
        .and_then(|value| value.parse::<u32>().ok());
    let authors = tags
        .get("_publ_author_name")
        .map(|values| {
            values
                .iter()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let title = first_tag(&tags, "_publ_section_title");
    let cod_date = text
        .lines()
        .find_map(|line| line.strip_prefix("#$Date:"))
        .map(|value| value.trim().trim_end_matches('$').trim().to_owned());
    let cod_revision = text
        .lines()
        .find_map(|line| line.strip_prefix("#$Revision:"))
        .map(|value| value.trim().trim_end_matches('$').trim().to_owned());
    Ok(CodCrystalEntry {
        cod_id,
        source_file: source_file.to_owned(),
        source_sha256: source_sha256.to_owned(),
        chemical_formula_sum,
        composition,
        chemical_formula_structural: first_tag(&tags, "_chemical_formula_structural"),
        mineral_name: first_tag(&tags, "_chemical_name_mineral"),
        chemical_name: first_tag(&tags, "_chemical_name_systematic")
            .or_else(|| first_tag(&tags, "_chemical_name_common")),
        space_group: first_tag(&tags, "_symmetry_space_group_name_H-M")
            .or_else(|| first_tag(&tags, "_space_group_name_H-M_alt")),
        space_group_it_number,
        cell: CodCell {
            a: cod_value(&tags, "_cell_length_a")?,
            b: cod_value(&tags, "_cell_length_b")?,
            c: cod_value(&tags, "_cell_length_c")?,
            alpha: cod_value(&tags, "_cell_angle_alpha")?,
            beta: cod_value(&tags, "_cell_angle_beta")?,
            gamma: cod_value(&tags, "_cell_angle_gamma")?,
            volume: cod_value(&tags, "_cell_volume")?,
        },
        authors,
        title,
        journal: first_tag(&tags, "_journal_name_full"),
        year: first_tag(&tags, "_journal_year").and_then(|value| value.parse::<i32>().ok()),
        doi: first_tag(&tags, "_journal_paper_doi"),
        cod_date,
        cod_revision,
        note: "Crystal-structure reference parsed from the unmodified COD CIF; coordinates/symmetry operations remain in the raw CIF and are not converted into thermodynamic properties.".to_owned(),
    })
}

/// Build a deterministic COD catalog from parsed entries.
pub fn build_cod_catalog(
    dataset_id: &str,
    licence: &str,
    source: &str,
    mut entries: Vec<CodCrystalEntry>,
) -> Result<CodCrystalStructureCatalog, String> {
    entries.sort_by(|left, right| left.cod_id.cmp(&right.cod_id));
    let catalog = CodCrystalStructureCatalog {
        schema_version: COD_CATALOG_SCHEMA_VERSION,
        dataset_id: dataset_id.to_owned(),
        licence: licence.to_owned(),
        source: source.to_owned(),
        entries,
    };
    catalog.validate()?;
    Ok(catalog)
}
