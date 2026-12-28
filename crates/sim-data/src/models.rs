//! Source-faithful model records for converted imported datasets.
//!
//! These records preserve source-native values and parameter tokens from
//! approved raw datasets (USGS PHREEQC databases and NASA CEA thermo/transport
//! inputs) rather than fitting them into the scalar `Quantity` model. Each
//! record carries its declared source, source line, and accuracy label so it
//! remains traceable to the unmodified imported file.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::schema::AccuracyLabel;

/// Error returned while parsing an imported source file into model records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelParseError {
    /// One-based source line number, when available.
    pub line: Option<usize>,
    /// Human-readable description of the problem.
    pub message: String,
}

impl ModelParseError {
    pub(crate) fn at(line: usize, message: impl Into<String>) -> Self {
        Self {
            line: Some(line),
            message: message.into(),
        }
    }

    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            line: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for ModelParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for ModelParseError {}

/// Parse a finite `f64` token.
pub(crate) fn finite_f64(token: &str) -> Option<f64> {
    token.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// True when `name` (without a leading `-`) is a supported PHREEQC option.
pub(crate) fn is_known_phreeqc_option(name: &str) -> bool {
    matches!(
        name,
        "log_k"
            | "delta_h"
            | "analytic"
            | "analytical"
            | "analytical_expression"
            | "gamma"
            | "vm"
            | "viscosity"
            | "dw"
            | "mass_balance"
            | "no_check"
            | "omega"
            | "p_c"
            | "t_c"
    )
}

/// Return a problem description for a PHREEQC option, or `None` when valid.
pub(crate) fn phreeqc_option_problem(option: &PhreeqcOption) -> Option<String> {
    let name = option.name.as_str();
    let args = &option.arguments;
    let numeric = || -> Option<Vec<f64>> { args.iter().map(|token| finite_f64(token)).collect() };
    match name {
        "log_k" => {
            if args.len() != 1 || finite_f64(&args[0]).is_none() {
                return Some("log_k requires one finite numeric argument".to_owned());
            }
        }
        "delta_h" => {
            if args.is_empty() || args.len() > 2 || finite_f64(&args[0]).is_none() {
                return Some("delta_h requires a numeric value and optional unit".to_owned());
            }
            if args.len() == 2 && (args[1].trim().is_empty() || finite_f64(&args[1]).is_some()) {
                return Some("delta_h unit must be a non-numeric token".to_owned());
            }
        }
        "analytic" | "analytical" | "analytical_expression" => {
            if !(2..=6).contains(&args.len()) || numeric().is_none() {
                return Some(format!(
                    "{name} requires two to six finite numeric coefficients"
                ));
            }
        }
        "gamma" => {
            if args.len() != 2 || numeric().is_none() {
                return Some("gamma requires two finite numeric arguments".to_owned());
            }
        }
        "vm" => {
            if !(1..=10).contains(&args.len()) || finite_f64(&args[0]).is_none() {
                return Some("vm requires one to ten arguments with numeric values".to_owned());
            }
            let mut numeric_prefix = 0usize;
            for token in args {
                if finite_f64(token).is_some() {
                    numeric_prefix += 1;
                } else {
                    break;
                }
            }
            let remainder = &args[numeric_prefix..];
            if remainder.len() > 1
                || remainder
                    .first()
                    .is_some_and(|token| token.trim().is_empty() || finite_f64(token).is_some())
            {
                return Some(
                    "vm arguments must be numeric with at most one non-numeric unit suffix"
                        .to_owned(),
                );
            }
        }
        "viscosity" | "dw" => {
            if !(1..=7).contains(&args.len()) || numeric().is_none() {
                return Some(format!(
                    "{name} requires one to seven finite numeric arguments"
                ));
            }
        }
        "mass_balance" => {
            if args.len() != 1 || args[0].trim().is_empty() {
                return Some("mass_balance requires one non-empty argument".to_owned());
            }
        }
        "no_check" => {
            if !args.is_empty() {
                return Some("no_check takes no arguments".to_owned());
            }
        }
        "omega" | "p_c" => {
            if args.len() != 1 || finite_f64(&args[0]).is_none() {
                return Some(format!("{name} requires one finite numeric argument"));
            }
        }
        "t_c" => {
            if !(1..=5).contains(&args.len()) || numeric().is_none() {
                return Some("t_c requires one to five finite numeric arguments".to_owned());
            }
        }
        _ => return Some(format!("unknown PHREEQC option `{name}`")),
    }
    None
}

/// PHREEQC master-species section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhreeqcMasterSection {
    /// `SOLUTION_MASTER_SPECIES`.
    Solution,
    /// `EXCHANGE_MASTER_SPECIES`.
    Exchange,
    /// `SURFACE_MASTER_SPECIES`.
    Surface,
}

/// PHREEQC reaction-block section.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PhreeqcSpeciesSection {
    /// `SOLUTION_SPECIES`.
    Solution,
    /// `EXCHANGE_SPECIES`.
    Exchange,
    /// `SURFACE_SPECIES`.
    Surface,
}

/// One source-token option line from a PHREEQC reaction or phase block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhreeqcOption {
    /// Option name without the leading `-`, lower-case as in the source.
    pub name: String,
    /// Source argument tokens in their original order and spelling.
    pub arguments: Vec<String>,
}

/// One species/coefficient pair from a PHREEQC `MEAN_GAMMAS` entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PhreeqcComponent {
    /// Species name.
    pub species: String,
    /// Stoichiometric coefficient.
    pub coefficient: f64,
}

/// NASA CEA thermo section marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NasaSection {
    /// Species before `END PRODUCTS`.
    Products,
    /// Species after `END PRODUCTS`.
    Reactants,
}

/// One element/electron count from a NASA CEA thermo species header.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NasaElement {
    /// Element symbol as written (`E` is used by CEA for electron count).
    pub element: String,
    /// Element count as written.
    pub atoms: f64,
}

/// One NASA CEA thermodynamic temperature interval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NasaThermoInterval {
    /// Lower temperature bound in kelvin.
    pub temperature_low_k: f64,
    /// Upper temperature bound in kelvin.
    pub temperature_high_k: f64,
    /// Number of polynomial coefficients used from the template line.
    pub term_count: u8,
    /// Exponent list in source order (eight values as written).
    pub exponents: Vec<f64>,
    /// Nine template coefficients in source order (a1..a7, b1, b2 slots).
    pub coefficients: Vec<f64>,
    /// Final source `f15.3` field from the interval header line.
    ///
    /// The NASA CEA compiler reads this field but does not use it when
    /// compiling the database; it is preserved here rather than discarded.
    pub source_extra_field: f64,
    /// One-based line number of the interval header line in the source file.
    pub source_line: u32,
}

/// NASA CEA transport property kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NasaTransportProperty {
    /// Viscosity polynomial (`V`).
    Viscosity,
    /// Thermal conductivity polynomial (`C`).
    Conductivity,
}

/// One NASA CEA transport polynomial interval.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NasaTransportEntry {
    /// Property kind (`viscosity` or `conductivity`).
    pub property: NasaTransportProperty,
    /// Lower temperature bound in kelvin.
    pub temperature_low_k: f64,
    /// Upper temperature bound in kelvin.
    pub temperature_high_k: f64,
    /// Four source polynomial coefficients in order.
    pub coefficients: Vec<f64>,
    /// One-based line number of this interval in the source file.
    pub source_line: u32,
}

/// A source-faithful converted record with explicit provenance.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum SourceModelRecord {
    /// PHREEQC master species entry.
    PhreeqcMasterSpecies {
        /// Declared source id.
        source: String,
        /// One-based line number in the source file.
        source_line: u32,
        /// Accuracy label (source files do not state per-record accuracy;
        /// conversion uses `unknown` until curated).
        accuracy: AccuracyLabel,
        /// Section containing the entry.
        section: PhreeqcMasterSection,
        /// Master element or site name.
        element: String,
        /// Master species name.
        species: String,
        /// Alkalinity value (solution master species only).
        #[serde(default)]
        alkalinity: Option<f64>,
        /// Formula used for gram-formula weight (solution master species only).
        #[serde(default)]
        gfw_formula: Option<String>,
        /// Gram-formula weight value if supplied.
        #[serde(default)]
        gfw: Option<f64>,
    },
    /// PHREEQC solution/exchange/surface species reaction block.
    PhreeqcSpecies {
        /// Declared source id.
        source: String,
        /// One-based line number of the reaction line.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Section containing the reaction.
        section: PhreeqcSpeciesSection,
        /// Reaction text as written (left-to-right).
        reaction: String,
        /// Ordered option entries as written.
        options: Vec<PhreeqcOption>,
    },
    /// PHREEQC phase definition.
    PhreeqcPhase {
        /// Declared source id.
        source: String,
        /// One-based line number of the phase name line.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Phase name.
        name: String,
        /// Reaction text as written.
        reaction: String,
        /// Ordered option entries as written.
        options: Vec<PhreeqcOption>,
    },
    /// PHREEQC gas binary interaction parameter.
    PhreeqcGasBinaryParameter {
        /// Declared source id.
        source: String,
        /// One-based line number.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// First gas name.
        gas_a: String,
        /// Second gas name.
        gas_b: String,
        /// Interaction coefficient.
        value: f64,
    },
    /// PHREEQC Pitzer parameter row.
    PhreeqcPitzerParameter {
        /// Declared source id.
        source: String,
        /// One-based line number.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Source subkeyword (for example `-B0`).
        parameter: String,
        /// Component species tokens (two or three as required by the keyword).
        components: Vec<String>,
        /// Numeric parameter values in source order.
        values: Vec<f64>,
    },
    /// PHREEQC `MEAN_GAMMAS` entry.
    PhreeqcMeanGamma {
        /// Declared source id.
        source: String,
        /// One-based line number.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Mixture/name token.
        name: String,
        /// Species/coefficient pairs in source order.
        components: Vec<PhreeqcComponent>,
    },
    /// PHREEQC Basic RATES program.
    PhreeqcRateProgram {
        /// Declared source id.
        source: String,
        /// One-based line number of the rate name line.
        source_line: u32,
        /// Accuracy label (the program is a source record, not a scalar
        /// value).
        accuracy: AccuracyLabel,
        /// Rate program name.
        name: String,
        /// Script lines between `-start` and `-end`, preserved verbatim.
        script_lines: Vec<String>,
    },
    /// NASA CEA `thermo.inp` global header.
    NasaThermoHeader {
        /// Declared source id.
        source: String,
        /// One-based line number of the header values line.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Four global temperature breakpoints in kelvin.
        global_temperatures_k: Vec<f64>,
        /// Source reference date string as written.
        date: String,
    },
    /// NASA CEA thermodynamic species record.
    NasaThermoSpecies {
        /// Declared source id.
        source: String,
        /// One-based line number of the species name line.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Products or reactants section.
        section: NasaSection,
        /// Species name as written.
        name: String,
        /// Reference/notes text on the species name line.
        reference_text: String,
        /// Six-character reference date/phase code string as written.
        date: String,
        /// Raw CEA `ifaz` phase code from the source line.
        phase_code: i32,
        /// Molecular weight in g/mol as written.
        molecular_weight_g_per_mol: f64,
        /// Standard enthalpy in J/mol as written (CEA `hform` field).
        standard_enthalpy_j_per_mol: f64,
        /// Element/electron counts from the species header.
        elements: Vec<NasaElement>,
        /// Number of thermodynamic intervals declared by the source (`ntl`).
        interval_count: u8,
        /// Temperature intervals for `interval_count > 0`.
        intervals: Vec<NasaThermoInterval>,
        /// Temperature bounds from the single record line for reactant-only
        /// entries (`interval_count == 0`).
        #[serde(default)]
        reactant_temperature_bounds_k: Option<Vec<f64>>,
        /// Final field from the reactant-only record line.
        #[serde(default)]
        reactant_extra_field: Option<f64>,
    },
    /// NASA CEA `trans.inp` transport species record.
    NasaTransportSpecies {
        /// Declared source id.
        source: String,
        /// One-based line number of the species header line.
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Species name as written.
        name: String,
        /// Optional second species/collision-partner name from the header.
        #[serde(default)]
        secondary_name: Option<String>,
        /// Reference text after the coefficient counts.
        reference: String,
        /// Number of viscosity intervals declared in the header.
        viscosity_interval_count: u8,
        /// Number of conductivity intervals declared in the header.
        conductivity_interval_count: u8,
        /// Interval entries in source order.
        entries: Vec<NasaTransportEntry>,
    },
    /// One IAEA LiveChart `ground_states` CSV row.
    IaeaGroundState {
        /// Declared source id.
        source: String,
        /// One-based CSV line number (header is line 1).
        source_line: u32,
        /// Accuracy label.
        accuracy: AccuracyLabel,
        /// Proton number Z.
        z: u16,
        /// Neutron number N.
        n: u16,
        /// Mass number A = Z + N.
        mass_number: u16,
        /// Element/isotope symbol as written (for example `Co`, `n`).
        symbol: String,
        /// Ground-state energy field in keV, when given.
        #[serde(default)]
        energy_kev: Option<f64>,
        /// Spin/parity string as written, when given.
        #[serde(default)]
        spin_parity: Option<String>,
        /// Half-life text as written (including `STABLE` when present).
        #[serde(default)]
        half_life_text: Option<String>,
        /// Half-life operator (`LT`, `GT`, `GE`, `AP`) when present.
        #[serde(default)]
        half_life_operator: Option<String>,
        /// Half-life uncertainty text in ENSDF notation when present.
        #[serde(default)]
        half_life_uncertainty_text: Option<String>,
        /// Half-life unit string as written when present.
        #[serde(default)]
        half_life_unit: Option<String>,
        /// Half-life in seconds from the source `half_life_sec` column.
        #[serde(default)]
        half_life_seconds: Option<f64>,
        /// Half-life uncertainty in seconds from `unc_hls`.
        #[serde(default)]
        half_life_seconds_uncertainty: Option<f64>,
        /// True when the source half-life text is `STABLE`.
        stable: bool,
        /// Up to three decay-mode entries from the source columns.
        decay_modes: Vec<IaeaDecayMode>,
        /// Beta-minus Q value in keV (`qbm`).
        #[serde(default)]
        q_beta_minus_kev: Option<f64>,
        /// Beta-minus Q uncertainty in keV (`unc_qb`).
        #[serde(default)]
        q_beta_minus_uncertainty_kev: Option<f64>,
        /// Beta-delayed-neutron Q value in keV (`qbm_n`).
        #[serde(default)]
        q_beta_minus_neutron_kev: Option<f64>,
        /// Beta-delayed-neutron Q uncertainty in keV (`unc_qbmn`).
        #[serde(default)]
        q_beta_minus_neutron_uncertainty_kev: Option<f64>,
        /// Alpha Q value in keV (`qa`).
        #[serde(default)]
        q_alpha_kev: Option<f64>,
        /// Alpha Q uncertainty in keV (`unc_qa`).
        #[serde(default)]
        q_alpha_uncertainty_kev: Option<f64>,
        /// Electron-capture Q value in keV (`qec`).
        #[serde(default)]
        q_ec_kev: Option<f64>,
        /// Electron-capture Q uncertainty in keV (`unc_qec`).
        #[serde(default)]
        q_ec_uncertainty_kev: Option<f64>,
        /// ENSDF publication cut-off date as written.
        ensdf_publication_cutoff: String,
        /// ENSDF evaluator authors as written.
        ensdf_authors: String,
        /// IAEA extraction date as written (`YYYY-MM-DD`).
        extraction_date: String,
    },
}

/// One decay-mode entry from an IAEA LiveChart ground-state row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IaeaDecayMode {
    /// Decay mode string as written (for example `B-`, `A`, `EC+B+`).
    pub mode: String,
    /// Branching percentage when given.
    #[serde(default)]
    pub branch_percent: Option<f64>,
    /// Branching uncertainty text as written, when given.
    #[serde(default)]
    pub uncertainty: Option<String>,
}

/// Record of a conversion from an unmodified imported file to a generated
/// pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransformationRecord {
    /// Declared source id.
    pub source: String,
    /// Relative path of the input file inside its imported dataset directory.
    pub input_file: String,
    /// SHA-256 of the unmodified input file.
    pub input_sha256: String,
    /// Method or parser version used.
    pub method: String,
    /// Reason for the conversion.
    pub reason: String,
    /// Whether the original unmodified input file is retained in the
    /// repository.
    pub original_retained: bool,
}
