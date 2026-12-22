//! Shared chart-feature adapters for platform frontends.
use rbchart::analysis::{analyze_chart, normalize_percentiles, ChartFeatures};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Analysis<'a> {
    #[serde(flatten)]
    features: &'a ChartFeatures,
    normalized: Option<BTreeMap<String, u8>>,
    corpus_size: usize,
    invalid_corpus: usize,
    chart_hash: String,
}

pub fn analyze_chart_json(chart_json: &str, corpus_json: &str) -> Result<String, String> {
    let chart = rbchart::Chart::from_json(chart_json)?;
    let features = analyze_chart(&chart)?;
    let texts: Vec<String> =
        serde_json::from_str(corpus_json).map_err(|error| error.to_string())?;
    let mut corpus = Vec::new();
    let mut invalid_corpus = 0;
    for text in &texts {
        match rbchart::Chart::from_json(text).and_then(|chart| analyze_chart(&chart)) {
            Ok(features) => corpus.push(features),
            Err(_) => invalid_corpus += 1,
        }
    }
    let normalized = normalize_percentiles(&features, &corpus);
    let canonical = chart.to_json().map_err(|error| error.to_string())?;
    serde_json::to_string(&Analysis {
        features: &features,
        normalized,
        corpus_size: corpus.len(),
        invalid_corpus,
        chart_hash: format!(
            "fnv1a:{:016x}",
            crate::playback::fnv1a(canonical.as_bytes())
        ),
    })
    .map_err(|error| error.to_string())
}

pub fn analyze_charts_json(input: &str) -> Result<String, String> {
    let texts: Vec<String> = serde_json::from_str(input).map_err(|error| error.to_string())?;
    let mut charts = Vec::new();
    let mut invalid = 0;
    for (index, text) in texts.into_iter().enumerate() {
        match rbchart::Chart::from_json(&text).and_then(|chart| {
            let features = analyze_chart(&chart)?;
            let canonical = chart.to_json().map_err(|error| error.to_string())?;
            Ok(serde_json::json!({ "index": index, "chartHash": format!("fnv1a:{:016x}", crate::playback::fnv1a(canonical.as_bytes())), "features": features }))
        }) {
            Ok(chart) => charts.push(chart),
            Err(_) => invalid += 1,
        }
    }
    Ok(serde_json::json!({ "charts": charts, "invalid": invalid }).to_string())
}

#[derive(serde::Deserialize)]
struct Sample {
    axes: BTreeMap<String, f64>,
    achievement: Option<u16>,
    level: Option<i32>,
    hash: Option<String>,
    #[serde(default)]
    selected: bool,
}

fn estimate(
    rows: &[Sample],
    vectors: &[Option<BTreeMap<&String, u8>>],
    target: usize,
) -> serde_json::Value {
    let mut neighbors = Vec::new();
    let mut history = Vec::new();
    let mut levels = std::collections::BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        if index == target || (row.hash.is_some() && row.hash == rows[target].hash) {
            continue;
        }
        let Some(level) = row.level.filter(|value| *value > 0) else {
            continue;
        };
        if let (Some(left), Some(right)) = (&vectors[target], &vectors[index]) {
            let distance: u32 = left
                .values()
                .zip(right.values())
                .map(|(first, second)| u32::from(first.abs_diff(*second)))
                .sum();
            neighbors.push((distance, level));
        }
        if let Some(rate) = row.achievement {
            history.push((f64::from(rate), f64::from(level)));
            levels.insert(level);
        }
    }
    neighbors.sort_unstable();
    let structure = neighbors.get(3).map(|(limit, _)| {
        let close: Vec<_> = neighbors
            .iter()
            .take_while(|(distance, _)| distance <= limit)
            .collect();
        close
            .iter()
            .map(|(_, level)| f64::from(*level))
            .sum::<f64>()
            / close.len() as f64
    });
    let count = history.len() as f64;
    let fitted = rows[target].achievement.map(f64::from).and_then(|rate| {
        if history.len() < 8
            || levels.len() < 3
            || !history.iter().any(|pair| pair.0 <= rate)
            || !history.iter().any(|pair| pair.0 >= rate)
        {
            return None;
        }
        let mean_rate = history.iter().map(|pair| pair.0).sum::<f64>() / count;
        let mean_level = history.iter().map(|pair| pair.1).sum::<f64>() / count;
        let mut covariance = 0.0;
        let mut rate_variance = 0.0;
        let mut level_variance = 0.0;
        for (sample_rate, level) in history {
            covariance += (sample_rate - mean_rate) * (level - mean_level);
            rate_variance += (sample_rate - mean_rate).powi(2);
            level_variance += (level - mean_level).powi(2);
        }
        if rate_variance <= 0.0 || covariance / (rate_variance * level_variance).sqrt() > -0.4 {
            return None;
        }
        let prediction = mean_level + covariance / rate_variance * (rate - mean_rate);
        Some(prediction.clamp(f64::from(*levels.first()?), f64::from(*levels.last()?)))
    });
    serde_json::json!({"structure":structure,"fitted":fitted,"count":count as usize})
}

pub fn profile_json(input: &str) -> Result<String, String> {
    let rows: Vec<Sample> = serde_json::from_str(input).map_err(|error| error.to_string())?;
    if rows.iter().any(|row| {
        row.axes.is_empty()
            || row
                .axes
                .values()
                .any(|value| !value.is_finite() || *value < 0.0)
            || row.axes.keys().ne(rows[0].axes.keys())
            || row.achievement.is_some_and(|rate| rate > 10000)
    }) {
        return Err("inconsistent analysis samples".to_owned());
    }
    let samples = rows.iter().filter(|row| row.achievement.is_some()).count();
    let mut normalized = vec![None; rows.len()];
    let mut player = BTreeMap::new();
    if rows.len() >= 4 {
        for axis in rows[0].axes.keys() {
            let mut sorted: Vec<_> = rows.iter().map(|row| row.axes[axis]).collect();
            sorted.sort_by(f64::total_cmp);
            let (mut total, mut weights) = (0_u64, 0_u64);
            for (row, output) in rows.iter().zip(&mut normalized) {
                let value = row.axes[axis];
                let less = sorted.partition_point(|sample| *sample < value);
                let end = sorted.partition_point(|sample| *sample <= value);
                let percentile =
                    ((less + end - 1) as f64 * 50.0 / (rows.len() - 1) as f64).round() as u8;
                output
                    .get_or_insert_with(BTreeMap::new)
                    .insert(axis, percentile);
                if let Some(rate) = row.achievement {
                    let weight = u64::from(percentile) + 1;
                    total += u64::from(rate) * weight;
                    weights += weight;
                }
            }
            if samples >= 4 {
                player.insert(axis, total as f64 / weights as f64 / 100.0);
            }
        }
    }
    let weakest = player
        .iter()
        .min_by(|left, right| left.1.total_cmp(right.1))
        .filter(|(_, rate)| player.values().any(|other| other > *rate))
        .map(|(axis, _)| *axis);
    let practice = weakest.and_then(|axis| {
        rows.iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let percentile = normalized[index].as_ref()?[axis];
                let gap = 10000 - row.achievement?;
                (gap > 0 && percentile >= 50)
                    .then_some((u32::from(gap) * u32::from(percentile), index))
            })
            .max()
            .map(|(_, index)| index)
    });
    let ratings: Vec<_> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| row.selected.then(|| estimate(&rows, &normalized, index)))
        .collect();
    Ok(serde_json::json!({ "ratings":ratings, "normalized": normalized, "samples": samples, "player": (!player.is_empty()).then_some(player), "weakAxis": weakest, "practice": practice }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_analysis_is_deterministic_and_marks_undersized_corpora() {
        let text = include_str!("../../../viewer/tests/fixtures/synthetic.json");
        let output = analyze_chart_json(text, "[]").unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert!(value["normalized"].is_null());
        assert_eq!(value["corpusSize"], 0);
        assert_eq!(value["algorithmVersion"], "chart-analysis-2");
        assert!(value["chartHash"].as_str().unwrap().starts_with("fnv1a:"));
    }

    #[test]
    fn estimate_excludes_target_and_rejects_flat_or_sparse_results() {
        let mut rows: Vec<_> = (1..=9).map(|level| serde_json::json!({"axes":{"peak":level},"selected":level==5,"level":level,"achievement":10000-100*level})).collect();
        let rating = |rows: &[serde_json::Value]| {
            let result: serde_json::Value =
                serde_json::from_str(&profile_json(&serde_json::to_string(rows).unwrap()).unwrap())
                    .unwrap();
            result["ratings"][4].clone()
        };
        rows[4]["level"] = 50.into();
        assert_eq!(rating(&rows)["structure"], 5.0);
        assert_eq!(rating(&rows)["fitted"], 5.0);
        assert!(rating(&rows[..8])["fitted"].is_null());
        for row in &mut rows {
            row["achievement"] = 10000.into();
        }
        assert!(rating(&rows)["fitted"].is_null());
    }

    #[test]
    fn profile_uses_manual_samples_only_and_has_an_axis_recommendation() {
        let rows: Vec<_> = (0..4).map(|index| serde_json::json!({ "axes": { "peak": index, "long": 1 }, "achievement": 10000 - index * 1000 })).collect();
        let value: serde_json::Value =
            serde_json::from_str(&profile_json(&serde_json::to_string(&rows).unwrap()).unwrap())
                .unwrap();
        assert_eq!(value["weakAxis"], "peak");
        assert_eq!(value["practice"], 3);
        assert_eq!(value["normalized"][2]["long"], 50);
    }
}
