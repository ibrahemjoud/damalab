//! Loader/validator for small curated analytical parameter packs.
//!
//! These packs hold single cited indicator records. They are distinct from
//! equilibrium data packs and do not contain reaction outcomes.

use serde::Deserialize;
use sim_core::AccuracyLabel;
use sim_core::analytical::{IndicatorRecord, ParameterStatus};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndicatorPackFile {
    schema_version: u32,
    pack_id: String,
    name: String,
    origin: String,
    note: String,
    sources: Vec<SourceRecord>,
    indicators: Vec<IndicatorFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceRecord {
    id: String,
    title: String,
    version: String,
    reference: String,
    licence: String,
    accessed: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct IndicatorFile {
    id: String,
    name: String,
    pka_values: Vec<f64>,
    #[serde(default)]
    transition_low_ph: Option<f64>,
    #[serde(default)]
    transition_high_ph: Option<f64>,
    #[serde(default)]
    lambda_max_nm: Option<f64>,
    #[serde(default)]
    temperature_k: Option<f64>,
    #[serde(default)]
    medium: Option<String>,
    #[serde(default)]
    uncertainty: Option<String>,
    source: String,
    #[serde(default)]
    transition_source: Option<String>,
    status: String,
    accuracy: String,
    #[serde(default)]
    notes: Option<String>,
}

/// Validated source metadata retained for UI/report provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndicatorSourceInfo {
    /// Source identifier.
    pub id: String,
    /// Human title.
    pub title: String,
    /// Source version/citation detail.
    pub version: String,
    /// Citation/reference.
    pub reference: String,
    /// Licence/terms note.
    pub licence: String,
    /// Access date.
    pub accessed: String,
}

/// Validated analytical indicator pack.
#[derive(Debug, Clone, PartialEq)]
pub struct IndicatorPack {
    /// Pack id.
    pub pack_id: String,
    /// Human name.
    pub name: String,
    /// Origin marker (`generated`, etc.).
    pub origin: String,
    /// Sources referenced by the records.
    pub sources: Vec<IndicatorSourceInfo>,
    /// Core indicator records ready for `sim_core::analytical`.
    pub indicators: Vec<IndicatorRecord>,
}

fn parse_status(text: &str) -> Result<ParameterStatus, String> {
    match text {
        "sourced" => Ok(ParameterStatus::Sourced),
        "user_defined" => Ok(ParameterStatus::UserDefined),
        _ => Err(format!(
            "indicator status `{text}` must be `sourced` or `user_defined`"
        )),
    }
}

fn parse_accuracy(text: &str) -> Result<AccuracyLabel, String> {
    match text {
        "calculated" => Ok(AccuracyLabel::Calculated),
        "estimated" => Ok(AccuracyLabel::Estimated),
        "unknown" => Ok(AccuracyLabel::Unknown),
        _ => Err(format!(
            "indicator accuracy `{text}` must be calculated, estimated, or unknown"
        )),
    }
}

/// Parse and validate a curated indicator pack from JSON text.
pub fn parse_indicator_pack(text: &str) -> Result<IndicatorPack, String> {
    let file: IndicatorPackFile = serde_json::from_str(text)
        .map_err(|error| format!("indicator pack parse error: {error}"))?;
    if file.schema_version != 1 {
        return Err(format!(
            "indicator pack schema version {} is unsupported; expected 1",
            file.schema_version
        ));
    }
    if file.pack_id.trim().is_empty()
        || file.name.trim().is_empty()
        || file.origin.trim().is_empty()
        || file.note.trim().is_empty()
    {
        return Err("indicator pack metadata must not be empty".to_owned());
    }
    if file.sources.is_empty() || file.indicators.is_empty() {
        return Err("indicator pack requires sources and indicators".to_owned());
    }
    let mut sources = Vec::with_capacity(file.sources.len());
    let mut source_ids = std::collections::BTreeSet::new();
    for source in file.sources {
        if source.id.trim().is_empty()
            || source.title.trim().is_empty()
            || source.version.trim().is_empty()
            || source.reference.trim().is_empty()
            || source.licence.trim().is_empty()
            || source.accessed.trim().is_empty()
        {
            return Err(format!(
                "source `{}` has empty required metadata",
                source.id
            ));
        }
        if !source_ids.insert(source.id.clone()) {
            return Err(format!("duplicate source id `{}`", source.id));
        }
        sources.push(IndicatorSourceInfo {
            id: source.id,
            title: source.title,
            version: source.version,
            reference: source.reference,
            licence: source.licence,
            accessed: source.accessed,
        });
    }
    let mut indicators = Vec::with_capacity(file.indicators.len());
    let mut indicator_ids = std::collections::BTreeSet::new();
    for indicator in file.indicators {
        if !indicator_ids.insert(indicator.id.clone()) {
            return Err(format!("duplicate indicator id `{}`", indicator.id));
        }
        if !source_ids.contains(&indicator.source) {
            return Err(format!(
                "indicator `{}` references unknown source `{}`",
                indicator.id, indicator.source
            ));
        }
        if let Some(transition_source) = &indicator.transition_source
            && !source_ids.contains(transition_source)
        {
            return Err(format!(
                "indicator `{}` references unknown transition source `{transition_source}`",
                indicator.id
            ));
        }
        if let Some(lambda_max) = indicator.lambda_max_nm
            && (!lambda_max.is_finite() || lambda_max <= 0.0)
        {
            return Err(format!(
                "indicator `{}` has invalid lambda_max_nm",
                indicator.id
            ));
        }
        if let Some(temperature) = indicator.temperature_k
            && (!temperature.is_finite() || temperature <= 0.0)
        {
            return Err(format!(
                "indicator `{}` has invalid temperature_k",
                indicator.id
            ));
        }
        if indicator.uncertainty.as_deref() == Some("not stated in source") {
            // Explicit uncertainty string is accepted; missing uncertainty is
            // not converted to a number.
        }
        if indicator
            .medium
            .as_deref()
            .is_some_and(|medium| medium.trim().is_empty())
        {
            return Err(format!("indicator `{}` has an empty medium", indicator.id));
        }
        if indicator
            .notes
            .as_deref()
            .is_some_and(|notes| notes.trim().is_empty())
        {
            return Err(format!("indicator `{}` has empty notes", indicator.id));
        }
        let record = IndicatorRecord {
            id: indicator.id.clone(),
            pka_values: indicator.pka_values,
            transition_low_ph: indicator.transition_low_ph,
            transition_high_ph: indicator.transition_high_ph,
            source: format!("{} ({})", indicator.source, indicator.name),
            status: parse_status(&indicator.status)?,
            accuracy: parse_accuracy(&indicator.accuracy)?,
        };
        record
            .validate()
            .map_err(|error| format!("indicator `{}`: {error}", indicator.id))?;
        indicators.push(record);
    }
    Ok(IndicatorPack {
        pack_id: file.pack_id,
        name: file.name,
        origin: file.origin,
        sources,
        indicators,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use sim_core::analytical::{IndicatorState, indicator_speciation_by_id};

    #[test]
    fn parses_approved_phenolphthalein_pack_and_speciates() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../data/generated/analytical-phenolphthalein-2026-12-31/pack.json");
        let text = std::fs::read_to_string(path).unwrap();
        let pack = parse_indicator_pack(&text).unwrap();
        assert_eq!(pack.indicators.len(), 1);
        assert_eq!(pack.indicators[0].id, "phenolphthalein");
        assert_eq!(pack.indicators[0].pka_values, vec![9.05, 9.50]);
        assert_eq!(pack.indicators[0].transition_low_ph, Some(8.2));
        assert_eq!(pack.indicators[0].transition_high_ph, Some(10.0));
        let state = indicator_speciation_by_id(&pack.indicators, "phenolphthalein", 9.275);
        match state {
            IndicatorState::Known {
                fractions, source, ..
            } => {
                assert_eq!(fractions.len(), 3);
                assert!(fractions.iter().all(|f| f.fraction.is_finite()));
                assert!(source.contains("tamura-1996"));
            }
            IndicatorState::Unknown { .. } => panic!("approved record should be known"),
        }
    }

    #[test]
    fn missing_source_reference_is_rejected() {
        let text = r#"{
          "schema_version":1,"pack_id":"x","name":"x","origin":"generated","note":"x",
          "sources":[],"indicators":[]
        }"#;
        assert!(parse_indicator_pack(text).is_err());
    }
}
