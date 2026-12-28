//! Unit symbols accepted in DamaLab data files, with conversion factors to SI.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Physical dimension of a quantity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    /// Dimensionless ratio or count.
    Dimensionless,
    /// Mass (kg).
    Mass,
    /// Amount of substance (mol).
    Amount,
    /// Volume (m^3).
    Volume,
    /// Temperature (K).
    Temperature,
    /// Pressure (Pa).
    Pressure,
    /// Energy (J).
    Energy,
    /// Energy per amount (J/mol).
    EnergyPerAmount,
    /// Energy per amount per temperature (J/(mol*K)).
    EnergyPerAmountPerTemperature,
    /// Energy per mass per temperature (J/(kg*K)).
    EnergyPerMassPerTemperature,
    /// Volume per amount per time (m^3/(mol*s)).
    VolumePerAmountPerTime,
    /// Amount per mass (mol/kg).
    AmountPerMass,
    /// Amount per volume (mol/m^3).
    AmountPerVolume,
    /// Mass per volume (kg/m^3).
    MassPerVolume,
    /// Mass per amount (kg/mol).
    MassPerAmount,
    /// Time (s).
    Time,
    /// Radioactivity (Bq = 1/s).
    Radioactivity,
    /// Reciprocal time (1/s).
    Frequency,
}

/// Unit symbols accepted in DamaLab data files.
///
/// Symbols are ASCII. Use `degC` for degree Celsius.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Unit {
    /// Dimensionless unity.
    #[serde(rename = "1")]
    Dimensionless,
    /// Percent (converted to a dimensionless fraction).
    #[serde(rename = "%")]
    Percent,
    /// Gram per mole.
    #[serde(rename = "g/mol")]
    GramPerMole,
    /// Kilogram per mole.
    #[serde(rename = "kg/mol")]
    KilogramPerMole,
    /// Kilogram.
    #[serde(rename = "kg")]
    Kilogram,
    /// Gram.
    #[serde(rename = "g")]
    Gram,
    /// Mole.
    #[serde(rename = "mol")]
    Mole,
    /// Millimole.
    #[serde(rename = "mmol")]
    Millimole,
    /// Cubic metre.
    #[serde(rename = "m3")]
    CubicMetre,
    /// Litre.
    #[serde(rename = "L")]
    Litre,
    /// Millilitre.
    #[serde(rename = "mL")]
    Millilitre,
    /// Joule.
    #[serde(rename = "J")]
    Joule,
    /// Kilojoule.
    #[serde(rename = "kJ")]
    Kilojoule,
    /// Electronvolt.
    #[serde(rename = "eV")]
    Electronvolt,
    /// Kiloelectronvolt.
    #[serde(rename = "keV")]
    Kiloelectronvolt,
    /// Megaelectronvolt.
    #[serde(rename = "MeV")]
    Megaelectronvolt,
    /// Joule per mole.
    #[serde(rename = "J/mol")]
    JoulePerMole,
    /// Kilojoule per mole.
    #[serde(rename = "kJ/mol")]
    KilojoulePerMole,
    /// Kilocalorie per mole (thermochemical calorie, 1 kcal = 4.184 kJ).
    #[serde(rename = "kcal/mol")]
    KilocaloriePerMole,
    /// Joule per mole kelvin.
    #[serde(rename = "J/(mol*K)")]
    JoulePerMoleKelvin,
    /// Kilojoule per mole kelvin.
    #[serde(rename = "kJ/(mol*K)")]
    KilojoulePerMoleKelvin,
    /// Joule per kilogram kelvin.
    #[serde(rename = "J/(kg*K)")]
    JoulePerKilogramKelvin,
    /// Kilojoule per kilogram kelvin.
    #[serde(rename = "kJ/(kg*K)")]
    KilojoulePerKilogramKelvin,
    /// Kelvin.
    #[serde(rename = "K")]
    Kelvin,
    /// Degree Celsius.
    #[serde(rename = "degC")]
    DegreeCelsius,
    /// Pascal.
    #[serde(rename = "Pa")]
    Pascal,
    /// Kilopascal.
    #[serde(rename = "kPa")]
    Kilopascal,
    /// Bar (100 000 Pa).
    #[serde(rename = "bar")]
    Bar,
    /// Mole per kilogram.
    #[serde(rename = "mol/kg")]
    MolPerKilogram,
    /// Mole per litre.
    #[serde(rename = "mol/L")]
    MolPerLitre,
    /// Mole per cubic metre.
    #[serde(rename = "mol/m3")]
    MolPerCubicMetre,
    /// Gram per litre.
    #[serde(rename = "g/L")]
    GramPerLitre,
    /// Kilogram per cubic metre.
    #[serde(rename = "kg/m3")]
    KilogramPerCubicMetre,
    /// Gram per cubic centimetre.
    #[serde(rename = "g/cm3")]
    GramPerCubicCentimetre,
    /// Second.
    #[serde(rename = "s")]
    Second,
    /// Minute.
    #[serde(rename = "min")]
    Minute,
    /// Hour.
    #[serde(rename = "h")]
    Hour,
    /// Day (86 400 s).
    #[serde(rename = "d")]
    Day,
    /// Julian year (365.25 days).
    #[serde(rename = "yr")]
    JulianYear,
    /// Becquerel (one nuclear decay per second).
    #[serde(rename = "Bq")]
    Becquerel,
    /// Kilobecquerel.
    #[serde(rename = "kBq")]
    Kilobecquerel,
    /// Megabecquerel.
    #[serde(rename = "MBq")]
    Megabecquerel,
    /// Reciprocal second (first-order rate constant or decay constant).
    #[serde(rename = "1/s")]
    PerSecond,
    /// Cubic metre per mole second (second-order rate constant).
    #[serde(rename = "m3/(mol*s)")]
    CubicMetrePerMoleSecond,
}

impl Unit {
    /// Canonical unit symbol used in data files.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Dimensionless => "1",
            Self::Percent => "%",
            Self::GramPerMole => "g/mol",
            Self::KilogramPerMole => "kg/mol",
            Self::Kilogram => "kg",
            Self::Gram => "g",
            Self::Mole => "mol",
            Self::Millimole => "mmol",
            Self::CubicMetre => "m3",
            Self::Litre => "L",
            Self::Millilitre => "mL",
            Self::Joule => "J",
            Self::Kilojoule => "kJ",
            Self::Electronvolt => "eV",
            Self::Kiloelectronvolt => "keV",
            Self::Megaelectronvolt => "MeV",
            Self::JoulePerMole => "J/mol",
            Self::KilojoulePerMole => "kJ/mol",
            Self::KilocaloriePerMole => "kcal/mol",
            Self::JoulePerMoleKelvin => "J/(mol*K)",
            Self::KilojoulePerMoleKelvin => "kJ/(mol*K)",
            Self::JoulePerKilogramKelvin => "J/(kg*K)",
            Self::KilojoulePerKilogramKelvin => "kJ/(kg*K)",
            Self::Kelvin => "K",
            Self::DegreeCelsius => "degC",
            Self::Pascal => "Pa",
            Self::Kilopascal => "kPa",
            Self::Bar => "bar",
            Self::MolPerKilogram => "mol/kg",
            Self::MolPerLitre => "mol/L",
            Self::MolPerCubicMetre => "mol/m3",
            Self::GramPerLitre => "g/L",
            Self::KilogramPerCubicMetre => "kg/m3",
            Self::GramPerCubicCentimetre => "g/cm3",
            Self::Second => "s",
            Self::Minute => "min",
            Self::Hour => "h",
            Self::Day => "d",
            Self::JulianYear => "yr",
            Self::Becquerel => "Bq",
            Self::Kilobecquerel => "kBq",
            Self::Megabecquerel => "MBq",
            Self::PerSecond => "1/s",
            Self::CubicMetrePerMoleSecond => "m3/(mol*s)",
        }
    }

    /// Physical dimension represented by this unit.
    #[must_use]
    pub const fn dimension(self) -> Dimension {
        match self {
            Self::Dimensionless | Self::Percent => Dimension::Dimensionless,
            Self::GramPerMole | Self::KilogramPerMole => Dimension::MassPerAmount,
            Self::Kilogram | Self::Gram => Dimension::Mass,
            Self::Mole | Self::Millimole => Dimension::Amount,
            Self::CubicMetre | Self::Litre | Self::Millilitre => Dimension::Volume,
            Self::Joule
            | Self::Kilojoule
            | Self::Electronvolt
            | Self::Kiloelectronvolt
            | Self::Megaelectronvolt => Dimension::Energy,
            Self::JoulePerMole | Self::KilojoulePerMole | Self::KilocaloriePerMole => {
                Dimension::EnergyPerAmount
            }
            Self::JoulePerMoleKelvin | Self::KilojoulePerMoleKelvin => {
                Dimension::EnergyPerAmountPerTemperature
            }
            Self::JoulePerKilogramKelvin | Self::KilojoulePerKilogramKelvin => {
                Dimension::EnergyPerMassPerTemperature
            }
            Self::Kelvin | Self::DegreeCelsius => Dimension::Temperature,
            Self::Pascal | Self::Kilopascal | Self::Bar => Dimension::Pressure,
            Self::MolPerKilogram => Dimension::AmountPerMass,
            Self::MolPerLitre | Self::MolPerCubicMetre => Dimension::AmountPerVolume,
            Self::GramPerLitre | Self::KilogramPerCubicMetre | Self::GramPerCubicCentimetre => {
                Dimension::MassPerVolume
            }
            Self::Second | Self::Minute | Self::Hour | Self::Day | Self::JulianYear => {
                Dimension::Time
            }
            Self::Becquerel | Self::Kilobecquerel | Self::Megabecquerel => Dimension::Radioactivity,
            Self::PerSecond => Dimension::Frequency,
            Self::CubicMetrePerMoleSecond => Dimension::VolumePerAmountPerTime,
        }
    }

    /// Multiplicative factor to convert a value in this unit to SI base units.
    #[must_use]
    pub const fn factor_to_si(self) -> f64 {
        match self {
            Self::Dimensionless => 1.0,
            Self::Percent => 1.0e-2,
            Self::GramPerMole => 1.0e-3,
            Self::KilogramPerMole => 1.0,
            Self::Kilogram => 1.0,
            Self::Gram => 1.0e-3,
            Self::Mole => 1.0,
            Self::Millimole => 1.0e-3,
            Self::CubicMetre => 1.0,
            Self::Litre => 1.0e-3,
            Self::Millilitre => 1.0e-6,
            Self::Joule => 1.0,
            Self::Kilojoule => 1.0e3,
            Self::Electronvolt => 1.602_176_634e-19,
            Self::Kiloelectronvolt => 1.602_176_634e-16,
            Self::Megaelectronvolt => 1.602_176_634e-13,
            Self::JoulePerMole => 1.0,
            Self::KilojoulePerMole => 1.0e3,
            Self::KilocaloriePerMole => 4_184.0,
            Self::JoulePerMoleKelvin => 1.0,
            Self::KilojoulePerMoleKelvin => 1.0e3,
            Self::JoulePerKilogramKelvin => 1.0,
            Self::KilojoulePerKilogramKelvin => 1.0e3,
            Self::Kelvin => 1.0,
            Self::DegreeCelsius => 1.0,
            Self::Pascal => 1.0,
            Self::Kilopascal => 1.0e3,
            Self::Bar => 1.0e5,
            Self::MolPerKilogram => 1.0,
            Self::MolPerLitre => 1.0e3,
            Self::MolPerCubicMetre => 1.0,
            Self::GramPerLitre => 1.0,
            Self::KilogramPerCubicMetre => 1.0,
            Self::GramPerCubicCentimetre => 1.0e3,
            Self::Second => 1.0,
            Self::Minute => 60.0,
            Self::Hour => 3_600.0,
            Self::Day => 86_400.0,
            Self::JulianYear => 31_557_600.0,
            Self::Becquerel => 1.0,
            Self::Kilobecquerel => 1.0e3,
            Self::Megabecquerel => 1.0e6,
            Self::PerSecond => 1.0,
            Self::CubicMetrePerMoleSecond => 1.0,
        }
    }

    /// Additive offset to convert an absolute temperature to kelvin.
    #[must_use]
    pub const fn offset_to_si(self) -> f64 {
        match self {
            Self::DegreeCelsius => 273.15,
            _ => 0.0,
        }
    }

    /// Convert a value in this unit to SI base units.
    #[must_use]
    pub fn to_si(self, value: f64) -> f64 {
        value.mul_add(self.factor_to_si(), self.offset_to_si())
    }

    /// Convert a value in SI base units to this unit.
    #[must_use]
    pub fn from_si(self, value: f64) -> f64 {
        (value - self.offset_to_si()) / self.factor_to_si()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_factors() {
        assert!((Unit::Bar.to_si(1.0) - 1.0e5).abs() < 1.0e-9);
        assert!((Unit::KilojoulePerMole.to_si(2.0) - 2_000.0).abs() < 1.0e-9);
        assert!((Unit::KilocaloriePerMole.to_si(-3.561) - (-3.561 * 4_184.0)).abs() < 1.0e-9);
        assert_eq!(Unit::CubicMetrePerMoleSecond.symbol(), "m3/(mol*s)");
        assert_eq!(
            Unit::CubicMetrePerMoleSecond.dimension(),
            Dimension::VolumePerAmountPerTime
        );
        assert!((Unit::CubicMetrePerMoleSecond.to_si(2.0) - 2.0).abs() < 1.0e-12);
        assert!((Unit::Litre.to_si(1.0) - 1.0e-3).abs() < 1.0e-12);
        assert!((Unit::MolPerLitre.to_si(1.0) - 1.0e3).abs() < 1.0e-9);
        assert!((Unit::JulianYear.to_si(1.0) - 31_557_600.0).abs() < 1.0e-6);
        assert!((Unit::DegreeCelsius.to_si(25.0) - 298.15).abs() < 1.0e-12);
        assert!((Unit::DegreeCelsius.from_si(298.15) - 25.0).abs() < 1.0e-12);
    }

    #[test]
    fn percent_is_dimensionless_fraction() {
        assert_eq!(Unit::Percent.dimension(), Dimension::Dimensionless);
        assert!((Unit::Percent.to_si(50.0) - 0.5).abs() < 1.0e-12);
    }
}
