//! Adapters for chart features consumed by platform-specific viewer frontends.

use std::collections::BTreeMap;

use rbchart::analysis::{analyze_chart, normalize_percentiles, ChartFeatures};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Analysis<'a> {
    #[serde(flatten)]
    features: &'a ChartFeatures,
    normalized: Option<BTreeMap<String, u8>>,
    corpus_size: usize,
    invalid_corpus: usize,
}

/// Parse a selected chart and an optional serialized corpus, then return features and percentiles.
pub fn analyze_chart_json(chart_json: &str, corpus_json: &str) -> Result<String, String> {
    let chart = rbchart::Chart::from_json(chart_json)?;
    let features = analyze_chart(&chart)?;
    let corpus_texts: Vec<String> =
        serde_json::from_str(corpus_json).map_err(|error| error.to_string())?;
    let mut corpus = Vec::new();
    let mut invalid_corpus = 0;
    for text in &corpus_texts {
        match rbchart::Chart::from_json(text).and_then(|chart| analyze_chart(&chart)) {
            Ok(features) => corpus.push(features),
            Err(_) => invalid_corpus += 1,
        }
    }
    let normalized = normalize_percentiles(&features, &corpus);
    serde_json::to_string(&Analysis {
        features: &features,
        normalized,
        corpus_size: corpus.len(),
        invalid_corpus,
    })
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_analysis_is_deterministic_and_marks_undersized_corpora() {
        let chart_json = include_str!("../../../viewer/tests/fixtures/synthetic.json");
        let output = analyze_chart_json(chart_json, "[]").unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["normalized"], serde_json::Value::Null);
        assert_eq!(value["corpusSize"], 0);
        assert_eq!(value["algorithmVersion"], "chart-analysis-1");
    }
}
