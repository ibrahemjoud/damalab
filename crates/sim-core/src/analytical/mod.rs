//! Analytical-chemistry layer: measurement provenance, seeded imperfections,
//! calibration/validation, and virtual method models.
//!
//! This module contains no UI, filesystem, or network code. Instrument and
//! compound parameters are explicit records; missing data is represented as
//! `Unknown` rather than filled with defaults.

pub mod calibration;
pub mod chromatography;
pub mod complexometry;
pub mod diffraction;
pub mod electrochem;
pub mod gravimetry;
pub mod hplc;
pub mod mass_spec;
pub mod optical;
pub mod rng;
pub mod sample_prep;
pub mod thermal;
pub mod titration;

use std::fmt;

use crate::accuracy::AccuracyLabel;

pub use calibration::{
    CalibrationStandard, DetectionLimits, LinearCalibration, MethodValidationInput,
    MethodValidationResult, RecoveryObservation, detection_limits, fit_linear,
    matrix_effect_percent, precision_rsd_percent, recovery_percent, validate_method,
};
pub use chromatography::{
    Chromatogram, ChromatogramPeak, ChromatogramPoint, ChromatogramSettings, baseline_width_s,
    chromatographic_resolution, concentration_from_peak_area, hplc_resolution, kovats_index,
    observed_retention_time_s, plate_number_baseline, plate_number_half_height, retention_factor,
    retention_time_s, rf_from_distances, simulate_chromatogram, van_deemter_plate_height_m,
};
pub use complexometry::{
    conditional_complex_fraction, conditional_formation_constant,
    log10_conditional_formation_constant,
};
pub use diffraction::{
    AtomSite, ElementScattering, PowderReflection, ScatteringPoint, StructureFactor, UnitCell,
    bragg_two_theta_deg, d_spacing_angstrom, lorentz_polarisation_factor, powder_reflections,
    structure_factor,
};
pub use electrochem::{
    CvPoint, CvSettings, CyclicVoltammogram, FARADAY_C_PER_MOL, IseInterferent, IseSettings,
    ise_potential, nernst_potential, nernst_slope_v_per_decade, randles_sevcik_peak_current,
    reversible_peak_separation_v, simulate_cyclic_voltammogram,
};
pub use gravimetry::{GravimetricInput, GravimetricResult, calculate_gravimetric_mass};
pub use mass_spec::{
    ELECTRON_MASS_U, ElementIsotopes, Isotope, IsotopePeak, MassSpectrumResult,
    apply_ion_suppression, isotope_pattern, mass_measurement, monoisotopic_mass, peaks_resolved,
};
pub use optical::{
    AbsorbingSpecies, EmissionLine, IllustrativeColour, UvVisResult, UvVisSettings,
    calibrated_concentration, illustrative_flame_colour, uv_vis_absorbance,
};
pub use rng::{SeededRng, derive_stream_seed};
pub use sample_prep::{SpeInput, SpeResult, digestion_recovered_amount, spe_transfer};
pub use thermal::{
    TgaStep, arrhenius_rate_constant, dsc_sensible_heat_flow_w, enthalpy_from_constant_heat_flow_j,
    first_order_conversion, stoichiometric_mass_loss_fraction, tga_remaining_mass_kg,
};
pub use titration::{
    EndpointObservation, TitrationCurve, TitrationPoint, TitrationSettings,
    endpoint_volume_from_ph_curve, infer_unknown_concentration, simulate_titration,
    stoichiometric_equivalence_volume,
};

/// Error returned by analytical models and validation helpers.
#[derive(Debug, Clone, PartialEq)]
pub enum AnalyticalError {
    /// A required parameter is missing or marked unknown.
    MissingParameter(String),
    /// An input or setting is invalid.
    InvalidInput(String),
    /// An equilibrium or model solve failed.
    Solver(String),
    /// An indicator has no approved parameter record.
    UnsourcedIndicator(String),
}

impl fmt::Display for AnalyticalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingParameter(id) => write!(f, "required parameter `{id}` is Unknown"),
            Self::InvalidInput(message) => write!(f, "invalid analytical input: {message}"),
            Self::Solver(message) => write!(f, "analytical solver failed: {message}"),
            Self::UnsourcedIndicator(id) => {
                write!(f, "indicator `{id}` has no approved parameter record")
            }
        }
    }
}

impl std::error::Error for AnalyticalError {}

/// Provenance status of one parameter record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterStatus {
    /// From an owner-approved source/record.
    Sourced,
    /// Entered by the user for their instrument/method.
    UserDefined,
    /// Estimated or extrapolated value.
    Estimated,
    /// Missing or unsupported value.
    Unknown,
}

impl ParameterStatus {
    /// Stable lower-case name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sourced => "sourced",
            Self::UserDefined => "user_defined",
            Self::Estimated => "estimated",
            Self::Unknown => "unknown",
        }
    }
}

/// One sourced or user-defined analytical parameter.
///
/// A record with `status = Unknown` or no value is treated as missing; no
/// convenient default is substituted.
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterRecord {
    /// Stable parameter identifier.
    pub id: String,
    /// Numeric value in `unit`, or `None` when unknown.
    pub value: Option<f64>,
    /// Unit string declared by the record.
    pub unit: String,
    /// Optional condition: temperature in kelvin.
    pub temperature_k: Option<f64>,
    /// Optional condition: pressure in pascal.
    pub pressure_pa: Option<f64>,
    /// Optional condition: medium/electrolyte description.
    pub medium: Option<String>,
    /// Standard uncertainty in the same unit, when stated.
    pub uncertainty: Option<f64>,
    /// Lower validity bound in the same unit, when stated.
    pub validity_min: Option<f64>,
    /// Upper validity bound in the same unit, when stated.
    pub validity_max: Option<f64>,
    /// Source identifier, when sourced.
    pub source: Option<String>,
    /// Citation/reference text, when sourced.
    pub reference: Option<String>,
    /// Provenance status.
    pub status: ParameterStatus,
    /// Accuracy label propagated from the source/model.
    pub accuracy: AccuracyLabel,
}

impl ParameterRecord {
    /// Return the numeric value or a missing-parameter error.
    pub fn require_value(&self) -> Result<f64, AnalyticalError> {
        match (self.status, self.value) {
            (ParameterStatus::Unknown, _) | (_, None) => {
                Err(AnalyticalError::MissingParameter(self.id.clone()))
            }
            (_, Some(value)) if !value.is_finite() => Err(AnalyticalError::InvalidInput(format!(
                "parameter `{}` has a non-finite value",
                self.id
            ))),
            (_, Some(value)) => Ok(value),
        }
    }
}

/// Simulated measurement result. `value` is `None` only for `Unknown`.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// Quantity name (for example `pH`, `absorbance`, `concentration`).
    pub quantity: String,
    /// Numeric value, or `None` when unknown.
    pub value: Option<f64>,
    /// Unit string.
    pub unit: String,
    /// Standard uncertainty, when propagated/available.
    pub uncertainty: Option<f64>,
    /// Result accuracy label. Simulated results never use `Measured`; helpers
    /// downgrade it if a caller attempts to attach a measured label.
    pub accuracy: AccuracyLabel,
    /// Method/model description.
    pub method: String,
    /// Assumptions made by the calculation.
    pub assumptions: Vec<String>,
    /// Warnings and validity caveats.
    pub warnings: Vec<String>,
    /// Source identifiers/references.
    pub sources: Vec<String>,
    /// True when inputs were inside declared validity/range checks.
    pub valid: bool,
}

impl Measurement {
    /// Build a known simulated result. `Measured` is downgraded to
    /// `Calculated` because this API reports simulated/model results only.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn known(
        quantity: impl Into<String>,
        value: f64,
        unit: impl Into<String>,
        uncertainty: Option<f64>,
        accuracy: AccuracyLabel,
        method: impl Into<String>,
        assumptions: Vec<String>,
        warnings: Vec<String>,
        sources: Vec<String>,
        valid: bool,
    ) -> Self {
        let accuracy = if accuracy == AccuracyLabel::Measured {
            AccuracyLabel::Calculated
        } else {
            accuracy
        };
        Self {
            quantity: quantity.into(),
            value: Some(value),
            unit: unit.into(),
            uncertainty,
            accuracy,
            method: method.into(),
            assumptions,
            warnings,
            sources,
            valid,
        }
    }

    /// Build an explicit `Unknown` result.
    pub fn unknown(
        quantity: impl Into<String>,
        unit: impl Into<String>,
        method: impl Into<String>,
        reason: impl Into<String>,
    ) -> Self {
        Self {
            quantity: quantity.into(),
            value: None,
            unit: unit.into(),
            uncertainty: None,
            accuracy: AccuracyLabel::Unknown,
            method: method.into(),
            assumptions: Vec::new(),
            warnings: vec![reason.into()],
            sources: Vec::new(),
            valid: false,
        }
    }
}

/// One protocol operation recorded in sample lineage.
#[derive(Debug, Clone, PartialEq)]
pub enum ProtocolStep {
    /// Add a neutral reagent amount.
    AddReagent {
        /// Reagent formula as written in the method input.
        formula: String,
        /// Added amount in moles.
        amount_mol: f64,
    },
    /// Deliver titrant from a burette/pipette.
    AddTitrant {
        /// Delivered volume in millilitres.
        volume_ml: f64,
        /// Titrant concentration in mol/L.
        concentration_mol_per_l: f64,
        /// Optional user-defined volume standard uncertainty in millilitres.
        volume_uncertainty_ml: Option<f64>,
    },
    /// Dilute the sample.
    Dilute {
        /// Added solvent mass in kilograms.
        added_solvent_kg: Option<f64>,
        /// Final solution volume in litres, when tracked.
        final_volume_l: Option<f64>,
    },
}

/// A tracked analytical sample with parent/lineage information.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// Stable sample identifier.
    pub id: String,
    /// Parent sample id for a dilution/transfer child.
    pub parent_id: Option<String>,
    /// Solvent water mass in kilograms.
    pub solvent_mass_kg: f64,
    /// Solution volume in litres, when known/tracked.
    pub volume_l: Option<f64>,
    /// Ordered protocol operations applied to this sample.
    pub steps: Vec<ProtocolStep>,
}

impl Sample {
    /// Create a new sample with validated positive solvent mass.
    pub fn new(
        id: impl Into<String>,
        solvent_mass_kg: f64,
        volume_l: Option<f64>,
    ) -> Result<Self, AnalyticalError> {
        if !solvent_mass_kg.is_finite() || solvent_mass_kg <= 0.0 {
            return Err(AnalyticalError::InvalidInput(
                "sample solvent mass must be finite and positive".to_owned(),
            ));
        }
        if let Some(volume) = volume_l
            && (!volume.is_finite() || volume < 0.0)
        {
            return Err(AnalyticalError::InvalidInput(
                "sample volume must be finite and non-negative".to_owned(),
            ));
        }
        Ok(Self {
            id: id.into(),
            parent_id: None,
            solvent_mass_kg,
            volume_l,
            steps: Vec::new(),
        })
    }

    /// Record a protocol step and update tracked solvent/volume where finite.
    pub fn record(&mut self, step: ProtocolStep) -> Result<(), AnalyticalError> {
        match &step {
            ProtocolStep::AddReagent {
                formula,
                amount_mol,
            } => {
                if formula.trim().is_empty() || !amount_mol.is_finite() || *amount_mol < 0.0 {
                    return Err(AnalyticalError::InvalidInput(
                        "reagent addition requires a formula and finite non-negative amount"
                            .to_owned(),
                    ));
                }
            }
            ProtocolStep::AddTitrant {
                volume_ml,
                concentration_mol_per_l,
                ..
            } => {
                if !volume_ml.is_finite()
                    || *volume_ml < 0.0
                    || !concentration_mol_per_l.is_finite()
                    || *concentration_mol_per_l < 0.0
                {
                    return Err(AnalyticalError::InvalidInput(
                        "titrant delivery requires finite non-negative volume and concentration"
                            .to_owned(),
                    ));
                }
            }
            ProtocolStep::Dilute {
                added_solvent_kg,
                final_volume_l,
            } => {
                if let Some(mass) = added_solvent_kg
                    && (!mass.is_finite() || *mass < 0.0)
                {
                    return Err(AnalyticalError::InvalidInput(
                        "dilution solvent mass must be finite and non-negative".to_owned(),
                    ));
                }
                if let Some(volume) = final_volume_l
                    && (!volume.is_finite() || *volume < 0.0)
                {
                    return Err(AnalyticalError::InvalidInput(
                        "dilution final volume must be finite and non-negative".to_owned(),
                    ));
                }
            }
        }
        if let ProtocolStep::Dilute {
            added_solvent_kg: Some(mass),
            final_volume_l,
        } = &step
        {
            self.solvent_mass_kg += mass;
            if let Some(volume) = final_volume_l {
                self.volume_l = Some(*volume);
            }
        }
        self.steps.push(step);
        Ok(())
    }

    /// Create a child sample by dilution, recording the parent link.
    pub fn dilute(
        &self,
        child_id: impl Into<String>,
        added_solvent_kg: Option<f64>,
        final_volume_l: Option<f64>,
    ) -> Result<Self, AnalyticalError> {
        let mut child = Self::new(child_id, self.solvent_mass_kg, self.volume_l)?;
        child.parent_id = Some(self.id.clone());
        child.record(ProtocolStep::Dilute {
            added_solvent_kg,
            final_volume_l,
        })?;
        Ok(child)
    }
}

/// Dilution factor `final_volume / parent_volume`, if both are available.
pub fn dilution_factor(parent_volume_l: f64, final_volume_l: f64) -> Result<f64, AnalyticalError> {
    if !parent_volume_l.is_finite()
        || parent_volume_l <= 0.0
        || !final_volume_l.is_finite()
        || final_volume_l <= 0.0
    {
        return Err(AnalyticalError::InvalidInput(
            "dilution volumes must be finite and positive".to_owned(),
        ));
    }
    Ok(final_volume_l / parent_volume_l)
}

/// Propagate independent relative uncertainties: `sqrt(sum((u_i/x_i)^2))`.
pub fn combined_relative_uncertainty(relative_terms: &[f64]) -> Result<f64, AnalyticalError> {
    let mut sum = 0.0;
    for (index, term) in relative_terms.iter().enumerate() {
        if !term.is_finite() || *term < 0.0 {
            return Err(AnalyticalError::InvalidInput(format!(
                "relative uncertainty {index} must be finite and non-negative"
            )));
        }
        sum += term * term;
    }
    Ok(sum.sqrt())
}

/// Acid–base indicator record. Values must come from an approved source or
/// user-defined record; no built-in indicators are bundled yet.
#[derive(Debug, Clone, PartialEq)]
pub struct IndicatorRecord {
    /// Indicator identifier.
    pub id: String,
    /// Acid dissociation pKa values in deprotonation order (most protonated
    /// form first), evaluated at the record conditions.
    pub pka_values: Vec<f64>,
    /// Optional lower pH of the visual transition interval.
    pub transition_low_ph: Option<f64>,
    /// Optional upper pH of the visual transition interval.
    pub transition_high_ph: Option<f64>,
    /// Source/reference description.
    pub source: String,
    /// Provenance status of this record.
    pub status: ParameterStatus,
    /// Accuracy label.
    pub accuracy: AccuracyLabel,
}

impl IndicatorRecord {
    /// Validate the record's numeric fields.
    pub fn validate(&self) -> Result<(), AnalyticalError> {
        if self.id.trim().is_empty() || self.pka_values.is_empty() {
            return Err(AnalyticalError::InvalidInput(
                "indicator needs an id and at least one pKa".to_owned(),
            ));
        }
        if self.pka_values.iter().any(|pka| !pka.is_finite()) {
            return Err(AnalyticalError::InvalidInput(
                "indicator pKa values must be finite".to_owned(),
            ));
        }
        if let (Some(low), Some(high)) = (self.transition_low_ph, self.transition_high_ph)
            && (low > high || !low.is_finite() || !high.is_finite())
        {
            return Err(AnalyticalError::InvalidInput(
                "indicator transition range is invalid".to_owned(),
            ));
        }
        if self.status == ParameterStatus::Unknown || self.status == ParameterStatus::Estimated {
            return Err(AnalyticalError::MissingParameter(format!(
                "indicator.{}",
                self.id
            )));
        }
        Ok(())
    }
}

/// Mole fraction of one indicator protonation form.
#[derive(Debug, Clone, PartialEq)]
pub struct IndicatorFraction {
    /// Form index: 0 is the most protonated form, increasing with deprotonation.
    pub form: usize,
    /// Fraction of total indicator in this form (sums to 1).
    pub fraction: f64,
}

/// Indicator speciation result, which is explicitly `Unknown` when no
/// approved record exists.
#[derive(Debug, Clone, PartialEq)]
pub enum IndicatorState {
    /// Computed fractions from an approved/user-defined record.
    Known {
        /// Indicator id.
        indicator_id: String,
        /// pH used for speciation.
        ph: f64,
        /// Form fractions.
        fractions: Vec<IndicatorFraction>,
        /// Record provenance status.
        status: ParameterStatus,
        /// Source description.
        source: String,
        /// Accuracy label.
        accuracy: AccuracyLabel,
    },
    /// No approved record exists for the requested indicator.
    Unknown {
        /// Indicator id requested.
        indicator_id: String,
        /// Why the result is unknown.
        reason: String,
    },
}

/// Compute indicator speciation at a given pH from an approved record.
///
/// For a monoprotic indicator the base/acid ratio is
/// `10^(pH - pKa)`; for multiple pKas the sequential products give the
/// relative amounts of forms `H_nIn ... In^(n-)`, normalized to one.
pub fn indicator_speciation(
    record: &IndicatorRecord,
    ph: f64,
) -> Result<IndicatorState, AnalyticalError> {
    if !ph.is_finite() {
        return Err(AnalyticalError::InvalidInput(
            "pH must be finite".to_owned(),
        ));
    }
    record.validate()?;
    let mut weights = Vec::with_capacity(record.pka_values.len() + 1);
    let mut current = 1.0_f64;
    weights.push(current);
    for pka in &record.pka_values {
        let ratio = 10.0_f64.powf(ph - pka);
        current *= ratio;
        if !current.is_finite() {
            return Err(AnalyticalError::InvalidInput(
                "indicator speciation overflowed".to_owned(),
            ));
        }
        weights.push(current);
    }
    let sum: f64 = weights.iter().sum();
    if !sum.is_finite() || sum <= 0.0 {
        return Err(AnalyticalError::InvalidInput(
            "indicator speciation sum is invalid".to_owned(),
        ));
    }
    let fractions = weights
        .into_iter()
        .enumerate()
        .map(|(form, weight)| IndicatorFraction {
            form,
            fraction: weight / sum,
        })
        .collect();
    Ok(IndicatorState::Known {
        indicator_id: record.id.clone(),
        ph,
        fractions,
        status: record.status,
        source: record.source.clone(),
        accuracy: record.accuracy,
    })
}

/// Look up an indicator by id and compute its speciation. Missing records
/// return `IndicatorState::Unknown` instead of an error or invented values.
#[must_use]
pub fn indicator_speciation_by_id(
    records: &[IndicatorRecord],
    indicator_id: &str,
    ph: f64,
) -> IndicatorState {
    let Some(record) = records.iter().find(|record| record.id == indicator_id) else {
        return IndicatorState::Unknown {
            indicator_id: indicator_id.to_owned(),
            reason: "no approved indicator parameter record".to_owned(),
        };
    };
    match indicator_speciation(record, ph) {
        Ok(state) => state,
        Err(error) => IndicatorState::Unknown {
            indicator_id: indicator_id.to_owned(),
            reason: error.to_string(),
        },
    }
}

/// True when a pH lies within a record's declared visual transition interval.
#[must_use]
pub fn indicator_in_transition(record: &IndicatorRecord, ph: f64) -> bool {
    match (record.transition_low_ph, record.transition_high_ph) {
        (Some(low), Some(high)) => ph >= low && ph <= high,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn synthetic_indicator() -> IndicatorRecord {
        IndicatorRecord {
            id: "synthetic_test_indicator".to_owned(),
            pka_values: vec![9.0],
            transition_low_ph: Some(8.0),
            transition_high_ph: Some(10.0),
            source: "synthetic test fixture — not scientific data".to_owned(),
            status: ParameterStatus::Sourced,
            accuracy: AccuracyLabel::Calculated,
        }
    }

    #[test]
    fn sample_protocol_and_dilution_track_lineage() {
        let mut sample = Sample::new("stock", 0.1, Some(0.1)).unwrap();
        sample
            .record(ProtocolStep::AddTitrant {
                volume_ml: 5.0,
                concentration_mol_per_l: 0.1,
                volume_uncertainty_ml: Some(0.05),
            })
            .unwrap();
        assert_eq!(sample.steps.len(), 1);
        let child = sample.dilute("diluted", Some(0.1), Some(0.2)).unwrap();
        assert_eq!(child.parent_id.as_deref(), Some("stock"));
        assert!((child.solvent_mass_kg - 0.2).abs() < 1.0e-15);
        assert_eq!(child.volume_l, Some(0.2));
        assert!((dilution_factor(0.1, 0.2).unwrap() - 2.0).abs() < 1.0e-15);
        assert!(
            (combined_relative_uncertainty(&[0.01, 0.02]).unwrap() - (0.0005_f64).sqrt()).abs()
                < 1.0e-15
        );
    }

    #[test]
    fn indicator_speciation_uses_record_not_hardcoded_values() {
        let record = synthetic_indicator();
        let at_pka = indicator_speciation(&record, 9.0).unwrap();
        match at_pka {
            IndicatorState::Known { fractions, .. } => {
                assert_eq!(fractions.len(), 2);
                assert!((fractions[0].fraction - 0.5).abs() < 1.0e-12);
                assert!((fractions[1].fraction - 0.5).abs() < 1.0e-12);
            }
            IndicatorState::Unknown { .. } => panic!("synthetic record should be known"),
        }
        let high = indicator_speciation(&record, 11.0).unwrap();
        match high {
            IndicatorState::Known { fractions, .. } => {
                assert!(fractions[1].fraction > 0.99);
            }
            IndicatorState::Unknown { .. } => panic!("synthetic record should be known"),
        }
        assert!(indicator_in_transition(&record, 8.5));
        assert!(!indicator_in_transition(&record, 7.9));
    }

    #[test]
    fn missing_indicator_returns_unknown() {
        let state = indicator_speciation_by_id(&[], "phenolphthalein", 9.0);
        match state {
            IndicatorState::Unknown {
                indicator_id,
                reason,
            } => {
                assert_eq!(indicator_id, "phenolphthalein");
                assert!(reason.contains("no approved"));
            }
            IndicatorState::Known { .. } => panic!("unsourced indicator must be Unknown"),
        }
        let unknown_record = IndicatorRecord {
            status: ParameterStatus::Unknown,
            ..synthetic_indicator()
        };
        let state = indicator_speciation_by_id(&[unknown_record], "synthetic_test_indicator", 9.0);
        assert!(matches!(state, IndicatorState::Unknown { .. }));
    }

    #[test]
    fn measurement_downgrades_measured_label() {
        let measurement = Measurement::known(
            "pH",
            7.0,
            "pH",
            None,
            AccuracyLabel::Measured,
            "synthetic",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            true,
        );
        assert_eq!(measurement.accuracy, AccuracyLabel::Calculated);
        let unknown = Measurement::unknown("pH", "pH", "synthetic", "missing data");
        assert!(unknown.value.is_none());
        assert_eq!(unknown.accuracy, AccuracyLabel::Unknown);
    }
}
