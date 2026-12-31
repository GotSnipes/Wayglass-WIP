//! Price a visible stash in one common unit. Convert only after summing so
//! fractional stacks retain their value even when each line is rounded.
use crate::exchange;

#[derive(Clone, Debug)]
pub(super) struct Report {
    /// Stack values in Exalted, indexed exactly like the input rows.
    pub values: Vec<Option<f64>>,
    /// Subtotal of priced rows. None means nothing could be valued.
    pub total: Option<f64>,
    /// Exalted per Exalted, Chaos and Divine respectively.
    pub basis: [Option<f64>; 3],
    pub period: String,
}

/// Worker only. One shared on-demand hourly request, irrespective of slot count.
pub(super) fn price(league: &str, items: &[(String, u32)]) -> Result<Report, String> {
    if !items
        .iter()
        .any(|(name, n)| *n > 0 && exchange::stash_id(name).is_some())
    {
        return Err("No exchange items with readable counts.".into());
    }
    let batch = exchange::batch(league, items.iter().map(|(name, _)| name.as_str()))?;
    Ok(summarize(items, batch))
}

fn summarize(items: &[(String, u32)], batch: exchange::Batch) -> Report {
    let values: Vec<_> = items
        .iter()
        .enumerate()
        .map(|(i, (_, count))| {
            let unit = (*batch.unit_ex.get(i)?)?;
            let stack = unit * f64::from(*count);
            valid(stack).then_some(stack)
        })
        .collect();
    // A rare high-value slot can dwarf hundreds of small fractional values.
    let (mut sum, mut correction) = (0., 0.);
    for &value in values.iter().flatten() {
        let remainder = value - correction;
        let next = sum + remainder;
        correction = (next - sum) - remainder;
        sum = next;
    }
    Report {
        values,
        total: valid(sum).then_some(sum),
        basis: batch.basis,
        period: batch.period,
    }
}

fn valid(n: f64) -> bool {
    n.is_finite() && n > 0.
}

/// Convert one Exalted estimate, without manufacturing missing cross rates.
pub(super) fn amounts(ex: f64, basis: [Option<f64>; 3]) -> [Option<f64>; 3] {
    if !ex.is_finite() || ex < 0. {
        return [None; 3];
    }
    let converted = |i: usize| {
        let rate = basis[i].filter(|n| valid(*n))?;
        let result = ex / rate;
        (valid(result) || ex == 0.).then_some(result)
    };
    [Some(ex), converted(1), converted(2)]
}

/// Prefer the largest whole denomination. Fractions of Exalted stay in Exalted.
/// Keep the value unrounded until after choosing a unit.
pub(super) fn preferred(values: [Option<f64>; 3]) -> usize {
    [2, 1, 0]
        .into_iter()
        .find(|&i| values[i].is_some_and(|n| valid(n) && n >= 1.))
        .or_else(|| values.iter().position(|n| n.is_some_and(valid)))
        .unwrap_or(0)
}

pub(super) fn display(ex: f64, basis: [Option<f64>; 3]) -> String {
    let values = amounts(ex, basis);
    let i = preferred(values);
    let Some(value) = values[i] else {
        return "—".into();
    };
    let unit = ["ex", "chaos", "div"][i];
    if value > 0. && value < 0.0001 {
        return format!("<0.0001 {unit}");
    }
    if value >= 1e9 {
        return format!("{value:.3e} {unit}");
    }
    let digits = if value < 1. { 4 } else { 2 };
    let raw = format!("{value:.digits$}");
    let text = raw.trim_end_matches('0').trim_end_matches('.');
    format!("{text} {unit}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATES: [Option<f64>; 3] = [Some(1.), Some(25.), Some(400.)];

    fn sample(units: Vec<Option<f64>>, counts: &[u32]) -> Report {
        let items: Vec<_> = counts.iter().map(|n| ("Rune".into(), *n)).collect();
        summarize(
            &items,
            exchange::Batch {
                period: "12:00 UTC".into(),
                basis: RATES,
                unit_ex: units,
            },
        )
    }

    #[test]
    fn partial_values_keep_row_identity_and_subtotal_without_rounding() {
        let r = sample(
            vec![
                Some(1. / 3.),
                None,
                Some(1. / 3.),
                Some(1. / 3.),
                Some(1.),
                Some(400.),
            ],
            &[1, 7, 1, 1, 0, 3],
        );
        assert_eq!(
            r.values,
            [
                Some(1. / 3.),
                None,
                Some(1. / 3.),
                Some(1. / 3.),
                None,
                Some(1200.)
            ]
        );
        assert_eq!(r.total, Some(1201.));
        assert_eq!(r.period, "12:00 UTC");
        assert_eq!(r.basis, RATES);
        assert_eq!(
            amounts(r.total.unwrap(), r.basis),
            [Some(1201.), Some(48.04), Some(3.0025)]
        );
    }

    #[test]
    fn unavailable_rows_do_not_become_a_zero_total() {
        let r = sample(
            vec![
                None,
                Some(f64::NAN),
                Some(-1.),
                Some(1.),
                Some(f64::INFINITY),
            ],
            &[1, 2, 3, 0, 5],
        );
        assert_eq!(r.values, [None; 5]);
        assert_eq!(r.total, None);
        assert!(price("Trade", &[]).is_err());
        assert!(price(
            "Trade",
            &[("Unknown item".into(), 1), ("Chaos Orb".into(), 0)]
        )
        .is_err());
    }

    #[test]
    fn denomination_depends_on_value_before_rounding_and_never_invents_a_rate() {
        assert_eq!(amounts(3000., RATES), [Some(3000.), Some(120.), Some(7.5)]);
        assert_eq!(display(3000., RATES), "7.5 div");
        assert_eq!(display(400., RATES), "1 div");
        assert_eq!(display(399., RATES), "15.96 chaos");
        assert_eq!(display(25., RATES), "1 chaos");
        assert_eq!(display(24.9, RATES), "24.9 ex");
        assert_eq!(display(0.02, RATES), "0.02 ex");
        assert_eq!(display(0.00001, RATES), "<0.0001 ex");
        assert_eq!(display(3000., [None; 3]), "3000 ex");
        assert_eq!(display(3000., [None, Some(25.), None]), "120 chaos");
        assert_eq!(
            amounts(42., [None, Some(0.), Some(f64::NAN)]),
            [Some(42.), None, None]
        );
        assert_eq!(display(f64::INFINITY, RATES), "—");
        assert_eq!(preferred([None, None, Some(0.25)]), 2);
        assert_eq!(preferred([None, Some(0.01), Some(0.02)]), 1);
    }
}
