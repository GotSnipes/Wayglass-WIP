//! Local comparison against the StashSage mobile KNN data. Each knn.f32
//! row contains standardized, square-root-weighted features in model order.
//! Its corresponding prices.f32 entry is already denominated in Exalted.
//! We summarize the nearest sample directly, without the upstream tree model
//! or its output caps. The middle half of a sample is not a confidence interval.

use serde::Deserialize;

const K: usize = 10;

#[derive(Deserialize)]
struct Model {
    knn: Knn,
}

#[derive(Deserialize)]
struct Knn {
    features: Vec<String>,
    rows: usize,
    k: usize,
    tie_policy: String,
    mean: Vec<f64>,
    scale: Vec<f64>,
    sqrt_weights: Vec<f64>,
}

fn read(bytes: &[u8]) -> Option<f64> {
    let v = f32::from_le_bytes(bytes.try_into().ok()?);
    v.is_finite().then_some(f64::from(v))
}

/// Returns the first quartile, median, third quartile and number of neighbors.
/// The caller selects the league and segment. None denotes an absent roll,
/// which is raw zero before centering, not the learned mean of the column.
pub(super) fn predict(
    meta: &[u8],
    matrix: &[u8],
    prices: &[u8],
    values: &[Option<f64>],
) -> Option<(f64, f64, f64, usize)> {
    let model: Model = serde_json::from_slice(meta).ok()?;
    let p = model.knn;
    let width = p.features.len();
    let stride = width.checked_mul(4)?;
    if p.k != K
        || p.tie_policy != "distance-then-source-row-v1"
        || p.rows < K
        || width == 0
        || values.len() != width
        || p.mean.len() != width
        || p.scale.len() != width
        || p.sqrt_weights.len() != width
        || matrix.len() != p.rows.checked_mul(stride)?
        || prices.len() != p.rows.checked_mul(4)?
    {
        return None;
    }

    let mut query = Vec::with_capacity(width);
    let mut observed = Vec::new();
    let mut empty_distance = 0.;
    for (i, v) in values.iter().enumerate() {
        let weight = p.sqrt_weights[i];
        let scale = p.scale[i];
        let raw = v.unwrap_or(0.);
        if !raw.is_finite() || scale <= 0. || weight <= 0. {
            return None;
        }
        let transform = |x: f64| f64::from((((x - p.mean[i]) / scale) * weight) as f32);
        let target = transform(raw);
        let zero = transform(0.);
        if !target.is_finite() || !zero.is_finite() {
            return None;
        }
        query.push(target);
        if (target - zero).abs() > 1e-6 {
            observed.push((i, zero));
            empty_distance += (target - zero).powi(2);
        }
    }
    if observed.len() < 2 {
        return None;
    }

    // Keep ten entries in ascending distance order. Strict insertion leaves
    // equally distant rows in their original order. Only ten rows need to be
    // retained even for a segment with tens of thousands of examples.
    let mut nearest = [(f64::INFINITY, 0usize, 0.); K];
    for (idx, (row, price)) in matrix
        .chunks_exact(stride)
        .zip(prices.as_chunks::<4>().0.iter())
        .enumerate()
    {
        let price = read(price)?;
        if price <= 0. {
            return None;
        }
        let mut distance = 0.;
        for (cell, target) in row.as_chunks::<4>().0.iter().zip(&query) {
            let diff = read(cell)? - target;
            distance += diff * diff;
        }
        if distance < nearest[K - 1].0 {
            let mut pos = K - 1;
            while pos > 0 && distance < nearest[pos - 1].0 {
                nearest[pos] = nearest[pos - 1];
                pos -= 1;
            }
            nearest[pos] = (distance, idx, price);
        }
    }

    // Wayglass safeguard for sparse or out-of-distribution tooltips. At
    // least half the neighbors must share two nontrivial same-sign rolls and
    // improve on a blank item by 10% in the observed dimensions. Count every
    // neighbor in the resulting range, never pick rows based on their prices.
    let mut supported = 0;
    for (_, idx, _) in nearest {
        let row = &matrix[idx * stride..(idx + 1) * stride];
        let mut shared = 0;
        let mut error = 0.;
        for &(i, zero) in &observed {
            let sample = read(&row[i * 4..i * 4 + 4])?;
            let ratio = (sample - zero) / (query[i] - zero);
            shared += usize::from((0.25..=4.).contains(&ratio));
            error += (sample - query[i]).powi(2);
        }
        if shared >= 2 && error <= empty_distance * 0.9 {
            supported += 1;
        }
    }
    if supported < K / 2 {
        return None;
    }

    // Linear interpolation at 0.25, 0.5 and 0.75 of the zero-based rank span.
    let mut amounts = nearest.map(|(_, _, price)| price);
    amounts.sort_unstable_by(f64::total_cmp);
    let percentile = |q: f64| {
        let rank = (K - 1) as f64 * q;
        let i = rank as usize;
        amounts[i] + (amounts[i + 1] - amounts[i]) * rank.fract()
    };
    Some((percentile(0.25), percentile(0.5), percentile(0.75), K))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn meta(n: usize) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "xgb": {"ignored":true},
            "knn":{
                "features":["life","resistance","mana"],
                "rows":n,"k":10,"tie_policy":"distance-then-source-row-v1",
                "mean":[5,20,100],"scale":[2.5,5,40],"sqrt_weights":[0.5,0.25,2]
            }
        }))
        .unwrap()
    }

    fn bytes(cells: impl IntoIterator<Item = f32>) -> Vec<u8> {
        cells.into_iter().flat_map(f32::to_le_bytes).collect()
    }

    // Raw [10, 20, missing] becomes [1, 0, -5].
    const RAW: [Option<f64>; 3] = [Some(10.), Some(20.), None];
    const MATCH: [f32; 3] = [1., 0., -5.];

    #[test]
    fn centered_weighted_row_order_and_raw_exalted_quartiles() {
        let mut rows = vec![[1., 0., 0.], [10., 20., 0.]];
        rows.extend([MATCH; K]);
        rows.push(MATCH); // Same distance as the first ten, later in the archive.
        let matrix = bytes(rows.into_iter().flatten());
        let prices = bytes([900., 800., 8., 1., 2., 9., 5., 4., 7., 6., 3., 10., 1000.]);
        let result = predict(&meta(13), &matrix, &prices, &RAW);
        assert_eq!(result, Some((3.25, 5.5, 7.75, 10)));
        let explicit_zero = [Some(10.), Some(20.), Some(0.)];
        assert_eq!(predict(&meta(13), &matrix, &prices, &explicit_zero), result);
    }

    #[test]
    fn sparse_unrelated_and_extreme_rolls_are_not_estimates() {
        let m = meta(K);
        let prices = bytes([12.5; K]);
        let matrix = bytes([MATCH; K].into_iter().flatten());
        let sparse = [Some(10.), None, None];
        let extreme = [Some(100_000.), Some(20.), None];
        for v in [
            [None; 3],
            sparse,
            extreme,
            [Some(f64::NAN), Some(20.), None],
        ] {
            assert!(predict(&m, &matrix, &prices, &v).is_none());
        }
        // The next row has life only, with resistance at its raw zero.
        let mut weak = [[1., -1., -5.]; K];
        weak[..4].fill(MATCH);
        assert!(predict(&m, &bytes(weak.into_iter().flatten()), &prices, &RAW).is_none());
        weak[4] = MATCH;
        assert_eq!(
            predict(&m, &bytes(weak.into_iter().flatten()), &prices, &RAW),
            Some((12.5, 12.5, 12.5, 10))
        );
    }

    #[test]
    fn rejects_bad_lengths_nonfinite_data_and_invalid_metadata() {
        let m = meta(K);
        let mut prices = bytes([13.; K]);
        let mut matrix = bytes([MATCH; K].into_iter().flatten());
        assert!(predict(&m, &matrix[1..], &prices, &RAW).is_none());
        assert!(predict(&m, &matrix, &prices[4..], &RAW).is_none());
        assert!(predict(&m, &matrix, &prices, &RAW[..2]).is_none());
        assert!(predict(b"{}", &matrix, &prices, &RAW).is_none());
        let mut wrong: serde_json::Value = serde_json::from_slice(&m).unwrap();
        wrong["knn"]["scale"][1] = json!(0.);
        assert!(predict(&serde_json::to_vec(&wrong).unwrap(), &matrix, &prices, &RAW).is_none());
        matrix[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(predict(&m, &matrix, &prices, &RAW).is_none());
        matrix[0..4].copy_from_slice(&1_f32.to_le_bytes());
        prices[0..4].copy_from_slice(&0_f32.to_le_bytes());
        assert!(predict(&m, &matrix, &prices, &RAW).is_none());
    }
}
