//! Accuracy labels for DamaLab values.
//!
//! Every displayed or stored scientific value carries one of the labels
//! defined by the build specification. Derived results inherit the weakest
//! label among their inputs.

use std::fmt;

/// Accuracy label attached to a displayed or stored value.
///
/// The variants are ordered from strongest (`Measured`) to weakest
/// (`Unknown`). Use [`AccuracyLabel::weakest`] to propagate labels to derived
/// results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AccuracyLabel {
    /// Experimental value used directly.
    Measured,
    /// Model applied to sourced data within its valid range.
    Calculated,
    /// Predicted data, or model outside its valid range.
    Estimated,
    /// From an add-on rule.
    Scripted,
    /// Not enough data.
    Unknown,
}

impl AccuracyLabel {
    /// Stable `snake_case` name used in data files and reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Calculated => "calculated",
            Self::Estimated => "estimated",
            Self::Scripted => "scripted",
            Self::Unknown => "unknown",
        }
    }

    /// Return the weaker (less certain) of two labels.
    #[must_use]
    pub const fn weakest(self, other: Self) -> Self {
        if self.rank() >= other.rank() {
            self
        } else {
            other
        }
    }

    const fn rank(self) -> u8 {
        match self {
            Self::Measured => 0,
            Self::Calculated => 1,
            Self::Estimated => 2,
            Self::Scripted => 3,
            Self::Unknown => 4,
        }
    }
}

impl fmt::Display for AccuracyLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [AccuracyLabel; 5] = [
        AccuracyLabel::Measured,
        AccuracyLabel::Calculated,
        AccuracyLabel::Estimated,
        AccuracyLabel::Scripted,
        AccuracyLabel::Unknown,
    ];

    #[test]
    fn weakest_returns_the_less_certain_label() {
        for &left in &ALL {
            for &right in &ALL {
                let weakest = left.weakest(right);
                assert_eq!(weakest, left.max(right));
                assert_eq!(weakest, right.weakest(left));
            }
        }
        assert_eq!(
            AccuracyLabel::Measured.weakest(AccuracyLabel::Calculated),
            AccuracyLabel::Calculated
        );
        assert_eq!(
            AccuracyLabel::Estimated.weakest(AccuracyLabel::Scripted),
            AccuracyLabel::Scripted
        );
        assert_eq!(
            AccuracyLabel::Scripted.weakest(AccuracyLabel::Unknown),
            AccuracyLabel::Unknown
        );
    }

    #[test]
    fn names_match_data_file_spelling() {
        assert_eq!(AccuracyLabel::Measured.as_str(), "measured");
        assert_eq!(AccuracyLabel::Calculated.as_str(), "calculated");
        assert_eq!(AccuracyLabel::Estimated.as_str(), "estimated");
        assert_eq!(AccuracyLabel::Scripted.as_str(), "scripted");
        assert_eq!(AccuracyLabel::Unknown.as_str(), "unknown");
        assert_eq!(AccuracyLabel::Unknown.to_string(), "unknown");
    }
}
