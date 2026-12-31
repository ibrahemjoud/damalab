//! Curated indicator records embedded for the Virtual Lab bench.
//!
//! Records come from `data/generated/analytical-phenolphthalein-2026-12-31`
//! and retain source/conditions metadata. Colours are illustrative visual
//! renderings of the recorded transition interval, not identity evidence.

use std::sync::OnceLock;

use sim_core::analytical::{
    IndicatorRecord, IndicatorState, indicator_in_transition, indicator_speciation_by_id,
};
use sim_data::parse_indicator_pack;

const INDICATOR_PACK_JSON: &str =
    include_str!("../../../../data/generated/analytical-phenolphthalein-2026-12-31/pack.json");

static INDICATORS: OnceLock<Result<Vec<IndicatorRecord>, String>> = OnceLock::new();

fn embedded_indicator_records() -> Result<&'static [IndicatorRecord], String> {
    INDICATORS
        .get_or_init(|| parse_indicator_pack(INDICATOR_PACK_JSON).map(|pack| pack.indicators))
        .as_deref()
        .map_err(Clone::clone)
}

/// Look up an embedded indicator record.
pub fn indicator_record(id: &str) -> Option<&'static IndicatorRecord> {
    embedded_indicator_records()
        .ok()
        .and_then(|records| records.iter().find(|record| record.id == id))
}

/// Compute speciation for an embedded indicator at a pH, or `Unknown` when no
/// approved record is embedded.
pub fn embedded_indicator_state(id: &str, ph: f64) -> IndicatorState {
    match embedded_indicator_records() {
        Ok(records) => indicator_speciation_by_id(records, id, ph),
        Err(error) => IndicatorState::Unknown {
            indicator_id: id.to_owned(),
            reason: error,
        },
    }
}

/// Illustrative bench visual for phenolphthalein.
#[derive(Debug, Clone, PartialEq)]
pub struct IndicatorVisual {
    /// Human-readable state description.
    pub label: String,
    /// Illustrative RGB colour.
    pub colour: [u8; 3],
    /// Explicitly illustrative marker.
    pub illustrative: bool,
    /// pH used for the visual.
    pub ph: f64,
    /// Whether pH lies inside the declared transition interval.
    pub in_transition: bool,
    /// Source/conditions note.
    pub source: String,
}

fn blendl(colourless: [u8; 3], coloured: [u8; 3], fraction: f64) -> [u8; 3] {
    let f = fraction.clamp(0.0, 1.0);
    let channel = |a: u8, b: u8| -> u8 {
        (f64::from(a) + f * (f64::from(b) - f64::from(a)))
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(colourless[0], coloured[0]),
        channel(colourless[1], coloured[1]),
        channel(colourless[2], coloured[2]),
    ]
}

/// Render the recorded phenolphthalein transition interval as an illustrative
/// colour. Missing record or non-finite pH returns `None`.
pub fn phenolphthalein_visual(ph: f64) -> Option<IndicatorVisual> {
    if !ph.is_finite() {
        return None;
    }
    let record = indicator_record("phenolphthalein")?;
    if record.status != sim_core::analytical::ParameterStatus::Sourced {
        return None;
    }
    let low = record.transition_low_ph?;
    let high = record.transition_high_ph?;
    let colourless = [236, 240, 243];
    let pink = [221, 64, 126];
    let deep = [190, 30, 96];
    let (label, colour, in_transition) = if ph < low {
        (
            "colourless (below transition interval)".to_owned(),
            colourless,
            false,
        )
    } else if ph <= high {
        let f = ((ph - low) / (high - low)).clamp(0.0, 1.0);
        (
            format!("pink (transition interval, illustrative; pH {ph:.2})"),
            blendl(colourless, pink, f),
            true,
        )
    } else {
        (
            "pink to deep red (above transition interval; slow high-pH fading not modelled)"
                .to_owned(),
            deep,
            false,
        )
    };
    Some(IndicatorVisual {
        label,
        colour,
        illustrative: true,
        ph,
        in_transition,
        source: record.source.clone(),
    })
}

/// Short status text combining speciation and visual transition for the bench.
pub fn bench_indicator_text(id: &str, ph: f64) -> String {
    if id == "phenolphthalein"
        && let Some(visual) = phenolphthalein_visual(ph)
    {
        let state = embedded_indicator_state(id, ph);
        let speciation = match state {
            IndicatorState::Known { fractions, .. } => fractions
                .iter()
                .map(|fraction| format!("f{}={:.3}", fraction.form, fraction.fraction))
                .collect::<Vec<_>>()
                .join(" "),
            IndicatorState::Unknown { reason, .. } => format!("speciation Unknown ({reason})"),
        };
        let transition_flag =
            indicator_record(id).is_some_and(|record| indicator_in_transition(record, ph));
        return format!(
            "Indicator {id}: {} | {speciation} | transition={} [illustrative]",
            visual.label, transition_flag
        );
    }
    match embedded_indicator_state(id, ph) {
        IndicatorState::Known {
            fractions,
            source,
            accuracy,
            ..
        } => format!(
            "Indicator {id}: {} forms; source {source}; accuracy {}",
            fractions.len(),
            accuracy.as_str()
        ),
        IndicatorState::Unknown { reason, .. } => format!("Indicator {id}: Unknown ({reason})"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn embedded_phenolphthalein_has_record_and_speciation() {
        let record = indicator_record("phenolphthalein").unwrap();
        assert_eq!(record.pka_values, vec![9.05, 9.50]);
        assert_eq!(record.transition_low_ph, Some(8.2));
        assert_eq!(record.transition_high_ph, Some(10.0));
        assert!(matches!(
            embedded_indicator_state("phenolphthalein", 9.3),
            IndicatorState::Known { .. }
        ));
        assert!(matches!(
            embedded_indicator_state("unknown_indicator", 9.3),
            IndicatorState::Unknown { .. }
        ));
    }

    #[test]
    fn phenolphthalein_visual_is_illustrative_and_transition_aware() {
        let low = phenolphthalein_visual(7.0).unwrap();
        assert!(low.label.contains("colourless"));
        assert!(low.illustrative);
        assert!(!low.in_transition);
        let middle = phenolphthalein_visual(9.1).unwrap();
        assert!(middle.in_transition);
        assert_ne!(middle.colour, low.colour);
        assert!(middle.colour[1] < low.colour[1]);
        assert!(middle.colour[2] < low.colour[2]);
        let high = phenolphthalein_visual(10.5).unwrap();
        assert!(high.label.contains("deep red"));
        assert!(phenolphthalein_visual(f64::NAN).is_none());
    }
}
