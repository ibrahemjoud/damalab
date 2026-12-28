//! Typed SI quantities used by DamaLab.
//!
//! All stored values are in SI base units unless a method name says otherwise.
//! Constructors validate that values are finite and physically sensible.

use std::fmt;

/// Reference temperature for standard-state thermodynamic data, in kelvin.
pub const STANDARD_TEMPERATURE_K: f64 = 298.15;

/// Reference pressure for standard-state thermodynamic data, in pascal (1 bar).
pub const STANDARD_PRESSURE_PA: f64 = 100_000.0;

/// Error returned when a physical quantity cannot be constructed.
#[derive(Debug, Clone, PartialEq)]
pub enum QuantityError {
    /// The supplied value was NaN or infinite.
    NonFinite { value: f64 },
    /// The supplied value was negative.
    Negative { value: f64 },
    /// The supplied value was zero or negative where a positive value is required.
    NotPositive { value: f64 },
    /// An absolute temperature in kelvin was negative.
    NegativeAbsoluteTemperature { kelvin: f64 },
    /// A lower bound was greater than an upper bound.
    InvalidRange { min: f64, max: f64 },
}

impl fmt::Display for QuantityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { value } => write!(f, "value must be finite, got {value}"),
            Self::Negative { value } => write!(f, "value must not be negative, got {value}"),
            Self::NotPositive { value } => write!(f, "value must be positive, got {value}"),
            Self::NegativeAbsoluteTemperature { kelvin } => {
                write!(
                    f,
                    "absolute temperature must not be negative, got {kelvin} K"
                )
            }
            Self::InvalidRange { min, max } => {
                write!(
                    f,
                    "invalid range: lower bound {min} exceeds upper bound {max}"
                )
            }
        }
    }
}

impl std::error::Error for QuantityError {}

fn finite(value: f64) -> Result<f64, QuantityError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(QuantityError::NonFinite { value })
    }
}

fn non_negative(value: f64) -> Result<f64, QuantityError> {
    let value = finite(value)?;
    if value < 0.0 {
        Err(QuantityError::Negative { value })
    } else {
        Ok(value)
    }
}

fn positive(value: f64) -> Result<f64, QuantityError> {
    let value = finite(value)?;
    if value <= 0.0 {
        Err(QuantityError::NotPositive { value })
    } else {
        Ok(value)
    }
}

macro_rules! quantity {
    ($(#[$meta:meta])* $name:ident, $check:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
        pub struct $name(f64);

        impl $name {
            /// Construct from a value in SI base units.
            pub fn new(value: f64) -> Result<Self, QuantityError> {
                Ok(Self($check(value)?))
            }

            /// Return the value in SI base units.
            #[must_use]
            pub fn get(self) -> f64 {
                self.0
            }
        }
    };
}

quantity!(
    /// Amount of substance in mole.
    Amount,
    non_negative
);
impl Amount {
    /// Construct from millimole.
    pub fn from_millimoles(mmol: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(mmol)? * 1.0e-3)
    }

    /// Return the amount in millimole.
    #[must_use]
    pub fn as_millimoles(self) -> f64 {
        self.0 * 1.0e3
    }
}

quantity!(
    /// Mass in kilogram.
    Mass,
    non_negative
);
impl Mass {
    /// Construct from gram.
    pub fn from_grams(grams: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(grams)? * 1.0e-3)
    }

    /// Return the mass in gram.
    #[must_use]
    pub fn as_grams(self) -> f64 {
        self.0 * 1.0e3
    }
}

quantity!(
    /// Volume in cubic metre.
    Volume,
    non_negative
);
impl Volume {
    /// Construct from litre.
    pub fn from_litres(litres: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(litres)? * 1.0e-3)
    }

    /// Return the volume in litre.
    #[must_use]
    pub fn as_litres(self) -> f64 {
        self.0 * 1.0e3
    }
}

/// Absolute temperature in kelvin.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Temperature(f64);

impl Temperature {
    /// Construct from kelvin. Absolute temperature cannot be negative.
    pub fn new_kelvin(kelvin: f64) -> Result<Self, QuantityError> {
        let kelvin = finite(kelvin)?;
        if kelvin < 0.0 {
            Err(QuantityError::NegativeAbsoluteTemperature { kelvin })
        } else {
            Ok(Self(kelvin))
        }
    }

    /// Construct from degree Celsius.
    pub fn from_celsius(celsius: f64) -> Result<Self, QuantityError> {
        Self::new_kelvin(finite(celsius)? + 273.15)
    }

    /// Return the absolute temperature in kelvin.
    #[must_use]
    pub fn as_kelvin(self) -> f64 {
        self.0
    }

    /// Return the temperature in degree Celsius.
    #[must_use]
    pub fn as_celsius(self) -> f64 {
        self.0 - 273.15
    }
}

impl Default for Temperature {
    fn default() -> Self {
        // Exact zero kelvin is a valid lower bound for the type.
        Self(0.0)
    }
}

quantity!(
    /// Pressure in pascal.
    Pressure,
    non_negative
);
impl Pressure {
    /// Construct from bar (1 bar = 100 000 Pa).
    pub fn from_bar(bar: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(bar)? * 1.0e5)
    }

    /// Return the pressure in bar.
    #[must_use]
    pub fn as_bar(self) -> f64 {
        self.0 * 1.0e-5
    }
}

quantity!(
    /// Energy in joule. May be negative (for example an enthalpy change).
    Energy,
    finite
);
impl Energy {
    /// Construct from kilojoule.
    pub fn from_kilojoules(kj: f64) -> Result<Self, QuantityError> {
        Self::new(finite(kj)? * 1.0e3)
    }

    /// Return the energy in kilojoule.
    #[must_use]
    pub fn as_kilojoules(self) -> f64 {
        self.0 * 1.0e-3
    }
}

quantity!(
    /// Elapsed time in second.
    Time,
    non_negative
);
impl Time {
    /// Construct from minute.
    pub fn from_minutes(minutes: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(minutes)? * 60.0)
    }

    /// Construct from hour.
    pub fn from_hours(hours: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(hours)? * 3_600.0)
    }

    /// Construct from day (86 400 s).
    pub fn from_days(days: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(days)? * 86_400.0)
    }

    /// Construct from Julian year (365.25 days).
    pub fn from_julian_years(years: f64) -> Result<Self, QuantityError> {
        Self::from_days(non_negative(years)? * 365.25)
    }

    /// Return the time in Julian years.
    #[must_use]
    pub fn as_julian_years(self) -> f64 {
        self.0 / (86_400.0 * 365.25)
    }
}

quantity!(
    /// Molar mass in kilogram per mole. Must be positive.
    MolarMass,
    positive
);
impl MolarMass {
    /// Construct from gram per mole.
    pub fn from_grams_per_mole(gmol: f64) -> Result<Self, QuantityError> {
        Self::new(positive(gmol)? * 1.0e-3)
    }

    /// Return the molar mass in gram per mole.
    #[must_use]
    pub fn as_grams_per_mole(self) -> f64 {
        self.0 * 1.0e3
    }
}

quantity!(
    /// Molar energy in joule per mole. May be negative.
    MolarEnergy,
    finite
);
impl MolarEnergy {
    /// Construct from kilojoule per mole.
    pub fn from_kilojoules_per_mole(kjmol: f64) -> Result<Self, QuantityError> {
        Self::new(finite(kjmol)? * 1.0e3)
    }

    /// Return the molar energy in kilojoule per mole.
    #[must_use]
    pub fn as_kilojoules_per_mole(self) -> f64 {
        self.0 * 1.0e-3
    }
}

quantity!(
    /// Molar entropy in joule per mole kelvin. May be negative for ions by convention.
    MolarEntropy,
    finite
);
impl MolarEntropy {
    /// Construct from joule per mole kelvin.
    pub fn from_joules_per_mole_kelvin(value: f64) -> Result<Self, QuantityError> {
        Self::new(finite(value)?)
    }
}

quantity!(
    /// Molar heat capacity in joule per mole kelvin.
    MolarHeatCapacity,
    non_negative
);
impl MolarHeatCapacity {
    /// Construct from kilojoule per mole kelvin.
    pub fn from_kilojoules_per_mole_kelvin(kjmol_k: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(kjmol_k)? * 1.0e3)
    }
}

quantity!(
    /// Molality in mole per kilogram of solvent.
    Molality,
    non_negative
);
impl Molality {
    /// Construct from mole per kilogram.
    pub fn from_mol_per_kg(value: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(value)?)
    }
}

quantity!(
    /// Molar concentration in mole per cubic metre.
    MolarConcentration,
    non_negative
);
impl MolarConcentration {
    /// Construct from mole per litre.
    pub fn from_mol_per_litre(value: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(value)? * 1.0e3)
    }

    /// Return the concentration in mole per litre.
    #[must_use]
    pub fn as_mol_per_litre(self) -> f64 {
        self.0 * 1.0e-3
    }
}

quantity!(
    /// Mass density in kilogram per cubic metre.
    MassDensity,
    non_negative
);
impl MassDensity {
    /// Construct from kilogram per cubic metre.
    pub fn from_kg_per_cubic_metre(value: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(value)?)
    }
}

quantity!(
    /// Radioactivity in becquerel (decays per second).
    Radioactivity,
    non_negative
);
impl Radioactivity {
    /// Construct from kilobecquerel.
    pub fn from_kilobecquerel(kbq: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(kbq)? * 1.0e3)
    }

    /// Construct from megabecquerel.
    pub fn from_megabecquerel(mbq: f64) -> Result<Self, QuantityError> {
        Self::new(non_negative(mbq)? * 1.0e6)
    }
}

quantity!(
    /// First-order rate constant in reciprocal second.
    FirstOrderRateConstant,
    non_negative
);

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn temperature_conversions() {
        let t = Temperature::from_celsius(25.0).unwrap();
        assert!((t.as_kelvin() - STANDARD_TEMPERATURE_K).abs() < 1.0e-12);
        assert!((t.as_celsius() - 25.0).abs() < 1.0e-12);
        assert!(Temperature::new_kelvin(-0.1).is_err());
        assert!(Temperature::from_celsius(-300.0).is_err());
    }

    #[test]
    fn pressure_and_energy_conversions() {
        let p = Pressure::from_bar(1.0).unwrap();
        assert!((p.get() - STANDARD_PRESSURE_PA).abs() < 1.0e-9);
        assert!((p.as_bar() - 1.0).abs() < 1.0e-12);

        let e = Energy::from_kilojoules(-2.5).unwrap();
        assert!((e.get() + 2_500.0).abs() < 1.0e-9);
        assert!((e.as_kilojoules() + 2.5).abs() < 1.0e-12);
    }

    #[test]
    fn rejects_invalid_quantities() {
        assert!(Amount::new(-1.0).is_err());
        assert!(Mass::new(f64::NAN).is_err());
        assert!(Volume::from_litres(f64::INFINITY).is_err());
        assert!(MolarMass::from_grams_per_mole(0.0).is_err());
        assert!(Molality::new(-0.1).is_err());
    }

    #[test]
    fn concentration_and_time_conversions() {
        let c = MolarConcentration::from_mol_per_litre(0.5).unwrap();
        assert!((c.get() - 500.0).abs() < 1.0e-9);
        assert!((c.as_mol_per_litre() - 0.5).abs() < 1.0e-12);

        let t = Time::from_julian_years(1.0).unwrap();
        assert!((t.get() - 31_557_600.0).abs() < 1.0e-6);
        assert!((t.as_julian_years() - 1.0).abs() < 1.0e-12);
    }
}
