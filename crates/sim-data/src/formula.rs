//! Chemical formula parsing and element composition.
//!
//! Formulas contain element symbols, integer counts, nested brackets
//! (`()` or `[]`), and hydrate components separated by `·`, `*`, or `.`
//! (for example `CuSO4·5H2O`). Charge is not part of a formula; it is stored
//! separately on [`crate::schema::SpeciesRecord`].

use std::collections::BTreeMap;
use std::fmt;

/// All 118 element symbols in atomic-number order.
pub const ELEMENT_SYMBOLS: [&str; 118] = [
    "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S", "Cl",
    "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge", "As",
    "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd", "In",
    "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm", "Sm", "Eu", "Gd", "Tb",
    "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os", "Ir", "Pt", "Au", "Hg", "Tl",
    "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa", "U", "Np", "Pu", "Am", "Cm", "Bk",
    "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg", "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh",
    "Fl", "Mc", "Lv", "Ts", "Og",
];

/// Return the atomic number (1–118) for an element symbol.
#[must_use]
pub fn atomic_number(symbol: &str) -> Option<u8> {
    ELEMENT_SYMBOLS
        .iter()
        .position(|candidate| *candidate == symbol)
        .and_then(|index| u8::try_from(index + 1).ok())
}

/// Normalize an element symbol case-insensitively to the canonical periodic-table symbol.
#[must_use]
pub fn normalize_element_symbol(symbol: &str) -> Option<&'static str> {
    let trimmed = symbol.trim();
    ELEMENT_SYMBOLS
        .iter()
        .copied()
        .find(|candidate| candidate.eq_ignore_ascii_case(trimmed))
}

/// Return the element symbol for an atomic number (1–118).
#[must_use]
pub fn element_symbol(atomic_number: u8) -> Option<&'static str> {
    let index = usize::from(atomic_number.checked_sub(1)?);
    ELEMENT_SYMBOLS.get(index).copied()
}

/// Element counts keyed by atomic number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    counts: BTreeMap<u8, u32>,
}

impl Formula {
    /// Parse a formula, rejecting unknown elements, malformed counts, and
    /// unbalanced brackets.
    pub fn parse(input: &str) -> Result<Self, FormulaError> {
        let chars: Vec<char> = input.chars().collect();
        if chars.is_empty() {
            return Err(FormulaError::Empty);
        }

        let mut index = 0usize;
        let mut counts = BTreeMap::new();
        let mut component = 0usize;

        loop {
            let multiplier = if component == 0 {
                1
            } else {
                parse_optional_count(&chars, &mut index)?
            };

            let mut component_counts = BTreeMap::new();
            parse_sequence(&chars, &mut index, &mut component_counts, false)?;
            if component_counts.is_empty() {
                return Err(FormulaError::EmptyComponent { index });
            }
            add_scaled(&mut counts, &component_counts, multiplier, index)?;

            if index >= chars.len() {
                break;
            }
            if is_separator(chars[index]) {
                index += 1;
                component += 1;
                if index >= chars.len() {
                    return Err(FormulaError::TrailingSeparator { index });
                }
            } else {
                return Err(FormulaError::UnexpectedChar {
                    ch: chars[index],
                    index,
                });
            }
        }

        Ok(Self { counts })
    }

    /// Number of atoms of the given element (by atomic number).
    #[must_use]
    pub fn count(&self, atomic_number: u8) -> u32 {
        self.counts.get(&atomic_number).copied().unwrap_or(0)
    }

    /// Iterate over `(atomic number, count)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (u8, u32)> + '_ {
        self.counts.iter().map(|(number, count)| (*number, *count))
    }

    /// True if the formula has no atoms.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

impl fmt::Display for Formula {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (number, count) in &self.counts {
            if !first {
                // Separate ambiguous boundaries with a middle dot.
                write!(f, "·")?;
            }
            first = false;
            let symbol = element_symbol(*number).ok_or(fmt::Error)?;
            write!(f, "{symbol}{count}")?;
        }
        Ok(())
    }
}

fn is_separator(ch: char) -> bool {
    matches!(ch, '·' | '*' | '.')
}

/// Error returned when a formula cannot be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormulaError {
    /// Formula was empty.
    Empty,
    /// A component between separators had no atoms.
    EmptyComponent {
        /// Character index where the component ended.
        index: usize,
    },
    /// A bracket group contained no atoms.
    EmptyGroup {
        /// Character index of the opening bracket.
        index: usize,
    },
    /// A closing bracket did not match its opener.
    MismatchedGroup {
        /// Opening bracket character.
        open: char,
        /// Closing bracket character found.
        close: char,
        /// Character index of the closing bracket.
        index: usize,
    },
    /// A closing bracket appeared outside a group.
    UnexpectedClose {
        /// Closing bracket character.
        ch: char,
        /// Character index.
        index: usize,
    },
    /// A group was not closed.
    UnclosedGroup {
        /// Opening bracket character.
        open: char,
        /// Character index of the opener.
        index: usize,
    },
    /// A count was zero.
    ZeroCount {
        /// Character index where the count starts.
        index: usize,
    },
    /// A count or element total overflowed.
    Overflow {
        /// Character index where the overflow occurred.
        index: usize,
    },
    /// An element symbol was not in the periodic table.
    UnknownElement {
        /// The unknown symbol.
        symbol: String,
        /// Character index where the symbol starts.
        index: usize,
    },
    /// A character was not valid at this position.
    UnexpectedChar {
        /// The unexpected character.
        ch: char,
        /// Character index.
        index: usize,
    },
    /// A separator was not followed by another component.
    TrailingSeparator {
        /// Character index.
        index: usize,
    },
}

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "formula is empty"),
            Self::EmptyComponent { index } => {
                write!(f, "empty formula component near character {index}")
            }
            Self::EmptyGroup { index } => {
                write!(f, "empty bracket group at character {index}")
            }
            Self::MismatchedGroup { open, close, index } => {
                write!(
                    f,
                    "bracket `{open}` closed by `{close}` at character {index}"
                )
            }
            Self::UnexpectedClose { ch, index } => {
                write!(f, "unexpected closing bracket `{ch}` at character {index}")
            }
            Self::UnclosedGroup { open, index } => {
                write!(f, "unclosed bracket `{open}` opened at character {index}")
            }
            Self::ZeroCount { index } => write!(f, "count must be positive at character {index}"),
            Self::Overflow { index } => write!(f, "formula count overflow at character {index}"),
            Self::UnknownElement { symbol, index } => {
                write!(f, "unknown element `{symbol}` at character {index}")
            }
            Self::UnexpectedChar { ch, index } => {
                write!(f, "unexpected character `{ch}` at character {index}")
            }
            Self::TrailingSeparator { index } => {
                write!(f, "formula ends with a separator at character {index}")
            }
        }
    }
}

impl std::error::Error for FormulaError {}

fn is_opening(ch: char) -> bool {
    matches!(ch, '(' | '[')
}

fn is_closing(ch: char) -> bool {
    matches!(ch, ')' | ']')
}

fn parse_optional_count(chars: &[char], index: &mut usize) -> Result<u32, FormulaError> {
    let start = *index;
    let mut value: u32 = 0;
    let mut any = false;
    while let Some(ch) = chars.get(*index).copied() {
        let Some(digit) = ch.to_digit(10) else {
            break;
        };
        any = true;
        *index += 1;
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or(FormulaError::Overflow { index: start })?;
    }
    if !any {
        return Ok(1);
    }
    if value == 0 {
        return Err(FormulaError::ZeroCount { index: start });
    }
    Ok(value)
}

fn parse_sequence(
    chars: &[char],
    index: &mut usize,
    counts: &mut BTreeMap<u8, u32>,
    inside_group: bool,
) -> Result<(), FormulaError> {
    loop {
        let Some(&ch) = chars.get(*index) else {
            return Ok(());
        };

        if is_closing(ch) {
            if inside_group {
                return Ok(());
            }
            return Err(FormulaError::UnexpectedClose { ch, index: *index });
        }
        if !inside_group && is_separator(ch) {
            return Ok(());
        }
        if is_opening(ch) {
            let open = ch;
            let open_index = *index;
            *index += 1;
            let mut inner = BTreeMap::new();
            parse_sequence(chars, index, &mut inner, true)?;
            let close = chars
                .get(*index)
                .copied()
                .ok_or(FormulaError::UnclosedGroup {
                    open,
                    index: open_index,
                })?;
            if !is_closing(close) || (open == '(' && close != ')') || (open == '[' && close != ']')
            {
                return Err(FormulaError::MismatchedGroup {
                    open,
                    close,
                    index: *index,
                });
            }
            *index += 1;
            if inner.is_empty() {
                return Err(FormulaError::EmptyGroup { index: open_index });
            }
            let multiplier = parse_optional_count(chars, index)?;
            add_scaled(counts, &inner, multiplier, open_index)?;
            continue;
        }
        if ch.is_ascii_uppercase() {
            let start = *index;
            *index += 1;
            if chars
                .get(*index)
                .is_some_and(|next| next.is_ascii_lowercase())
            {
                *index += 1;
            }
            let symbol: String = chars[start..*index].iter().collect();
            let number = atomic_number(&symbol).ok_or(FormulaError::UnknownElement {
                symbol,
                index: start,
            })?;
            let count = parse_optional_count(chars, index)?;
            let entry = counts.entry(number).or_insert(0);
            *entry = entry
                .checked_add(count)
                .ok_or(FormulaError::Overflow { index: start })?;
            continue;
        }
        return Err(FormulaError::UnexpectedChar { ch, index: *index });
    }
}

fn add_scaled(
    target: &mut BTreeMap<u8, u32>,
    source: &BTreeMap<u8, u32>,
    multiplier: u32,
    index: usize,
) -> Result<(), FormulaError> {
    for (&element, &count) in source {
        let scaled = count
            .checked_mul(multiplier)
            .ok_or(FormulaError::Overflow { index })?;
        let entry = target.entry(element).or_insert(0);
        *entry = entry
            .checked_add(scaled)
            .ok_or(FormulaError::Overflow { index })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn composition(formula: &str) -> BTreeMap<&'static str, u32> {
        let parsed = Formula::parse(formula).unwrap();
        parsed
            .iter()
            .map(|(number, count)| (element_symbol(number).unwrap(), count))
            .collect()
    }

    #[test]
    fn periodic_table_has_118_elements() {
        assert_eq!(ELEMENT_SYMBOLS.len(), 118);
        assert_eq!(atomic_number("H"), Some(1));
        assert_eq!(atomic_number("Og"), Some(118));
        assert_eq!(element_symbol(26), Some("Fe"));
        assert_eq!(atomic_number("Xx"), None);
        assert_eq!(atomic_number("NA"), None);
    }

    #[test]
    fn parses_common_formulas() {
        assert_eq!(composition("H2O"), BTreeMap::from([("H", 2), ("O", 1)]));
        assert_eq!(
            composition("CH3COOH"),
            BTreeMap::from([("C", 2), ("H", 4), ("O", 2)])
        );
        assert_eq!(
            composition("Ca(OH)2"),
            BTreeMap::from([("Ca", 1), ("O", 2), ("H", 2)])
        );
        assert_eq!(
            composition("CuSO4·5H2O"),
            BTreeMap::from([("Cu", 1), ("S", 1), ("O", 9), ("H", 10)])
        );
        assert_eq!(
            composition("K4[Fe(CN)6]"),
            BTreeMap::from([("K", 4), ("Fe", 1), ("C", 6), ("N", 6)])
        );
    }

    #[test]
    fn rejects_malformed_formulas() {
        assert!(Formula::parse("").is_err());
        assert!(Formula::parse("H0").is_err());
        assert!(Formula::parse("Xx2").is_err());
        assert!(Formula::parse("Ca(OH2").is_err());
        assert!(Formula::parse("CaOH)2").is_err());
        assert!(Formula::parse("Ca(OH]2").is_err());
        assert!(Formula::parse("CuSO4·").is_err());
        assert!(Formula::parse("2H2O").is_err());
        assert!(Formula::parse("H2 O").is_err());
        assert!(Formula::parse("()").is_err());
    }
}
