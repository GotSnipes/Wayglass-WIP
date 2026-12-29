//! Paired display rolls. Never use a trade minimum, inferred base, or skill output.
use crate::{roll_order, swap, trade};
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub old: String,
    pub new: String,
    pub delta: String,
    pub full: String,
}
#[derive(Clone, Debug)]
struct Entry {
    label: String,
    values: [Option<(f64, Option<f64>)>; 2],
    percent: bool,
    property: bool,
    check: bool,
    uncertain: [bool; 2],
}
static FLAT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([+-]?[0-9]+(?:\.[0-9]+)?)(%?) (.+)$").unwrap());
static DAMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^Adds ([0-9]+) to ([0-9]+) (.+)$").unwrap());
static GAIN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(Gain|Attacks Gain|Minions deal|Minions have|Allies in your Presence have|Minions gain|Grants Skill: Level) ([+-]?[0-9]+)(%?) (.+)$").unwrap()
});
static ROLL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"([0-9])\([+-]?[0-9]+(?:\.[0-9]+)?(?:-[+-]?[0-9]+(?:\.[0-9]+)?)?\)").unwrap()
});
static PROPERTY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([0-9]+(?:\.[0-9]+)?)(?:-([0-9]+))?(%?)(?: \((?:cold|fire|lightning)\))?$")
        .unwrap()
});
static ARROWS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^Bow Attacks fire (an|[0-9]{1,3}) additional arrows?$").unwrap()
});
static GROUPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{1,3}(?:(?:,[0-9]{3})+|(?: [0-9]{3})+)(?:\.[0-9]+)?$").unwrap()
});
static NUMBER_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[0-9]+(?:[., ]+[0-9]+)+").unwrap());
static UNKNOWN_RANGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\([+-]?[0-9]+(?:\.[0-9]+)?-[+-]?[0-9]+(?:\.[0-9]+)?\)").unwrap());
fn num(raw: &str) -> Option<f64> {
    raw.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && v.abs() <= 1e8)
}
fn fmt(n: f64) -> String {
    format!("{n:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn signed(n: f64) -> String {
    if n > 0.00049 {
        format!("+{}", fmt(n))
    } else if n.abs() < 0.0005 {
        "0".into()
    } else {
        fmt(n)
    }
}
type Pair = (f64, Option<f64>);
fn parse(s: &str) -> Option<(String, Pair, bool, bool)> {
    if let Some(c) = ARROWS.captures(s) {
        let n = if c[1].eq_ignore_ascii_case("an") {
            1.
        } else {
            num(&c[1])?
        };
        return Some((
            "Bow Attacks fire additional Arrows".into(),
            (n, None),
            false,
            false,
        ));
    }
    if let Some(count) = s.strip_prefix("Has ").and_then(|t| {
        t.strip_suffix(" Charm Slots")
            .or_else(|| t.strip_suffix(" Charm Slot"))
    }) {
        return Some(("Charm Slots".into(), (num(count)?, None), false, false));
    }
    if let Some(c) = DAMAGE.captures(s) {
        if c[3].starts_with(|ch: char| ch.is_ascii_digit()) {
            return None;
        }
        let lo = num(&c[1])?;
        let hi = num(&c[2])?;
        return (hi >= lo).then(|| (format!("Adds {}", &c[3]), (lo, Some(hi)), false, false));
    }
    if let Some(c) = GAIN.captures(s) {
        if c[4].starts_with(|ch: char| ch.is_ascii_digit()) {
            return None;
        }
        let label = if &c[1] == "Grants Skill: Level" {
            format!("Skill · {}", &c[4])
        } else {
            format!("{} {}", &c[1], &c[4])
        };
        return Some((label, (num(&c[2])?, None), !c[3].is_empty(), false));
    }
    if let Some(c) = FLAT.captures(s) {
        if matches!(&c[3], "Charm Slot" | "Charm Slots") {
            return Some((
                "Extra Charm Slots".into(),
                (num(&c[1])?, None),
                false,
                false,
            ));
        }
        if c[3].starts_with(|ch: char| ch == '(' || ch.is_ascii_digit())
            || c[3].starts_with("to Level ") && !s.starts_with('+')
        {
            return None;
        }
        return Some((
            c[3].to_string(),
            (num(&c[1])?, None),
            !c[2].is_empty(),
            false,
        ));
    }
    let (name, raw) = s.split_once(": ")?;
    let label = match name {
        "Critical Strike Chance" => "Critical Hit Chance",
        "Evasion" => "Evasion Rating",
        "Physical Damage"
        | "Elemental Damage"
        | "Fire Damage"
        | "Lightning Damage"
        | "Cold Damage"
        | "Chaos Damage"
        | "Critical Hit Chance"
        | "Attacks per Second"
        | "Armour"
        | "Energy Shield"
        | "Evasion Rating"
        | "Spirit"
        | "Runic Ward"
        | "Accuracy"
        | "Accuracy Rating"
        | "Attack Speed"
        | "Cast Speed"
        | "Movement Speed"
        | "Critical Damage Bonus"
        | "Reload Speed"
        | "Weapon Range"
        | "Ward"
        | "Stun Threshold"
        | "Deflection Rating"
        | "Block Chance"
        | "Quality"
        | "Reload Time"
        | "Chance to Block" => name,
        _ => return None,
    };
    let raw = raw.strip_prefix('+').unwrap_or(raw);
    if label == "Elemental Damage" {
        let mut lo = 0.;
        let mut hi = 0.;
        for part in raw.split(", ") {
            let c = PROPERTY.captures(part)?;
            let (l, h) = (num(&c[1])?, num(c.get(2)?.as_str())?);
            if h < l {
                return None;
            }
            lo += l;
            hi += h;
        }
        return Some((label.into(), (lo, Some(hi)), false, true));
    }
    let c = PROPERTY.captures(raw)?;
    let lo = num(&c[1])?;
    let hi = c.get(2).and_then(|v| num(v.as_str()));
    if hi.is_some_and(|h| h < lo) {
        return None;
    }
    Some((
        label.into(),
        (lo, hi),
        label == "Quality" || !c[3].is_empty(),
        true,
    ))
}
fn clean(raw: &str) -> String {
    let s = trade::display_text(raw)
        .replace(['−', '–', '—'], "-")
        .replace('\u{200b}', "");
    let mut s = s.trim();
    while let Some((body, tag)) = s.rsplit_once(" (") {
        if !matches!(
            tag.to_ascii_lowercase().as_str(),
            "implicit)"
                | "explicit)"
                | "rune)"
                | "augmented)"
                | "enchant)"
                | "crafted)"
                | "desecrated)"
                | "fractured)"
                | "mutated)"
                | "soul core)"
        ) {
            break;
        }
        s = body;
    }
    let s = ROLL.replace_all(s, "$1");
    NUMBER_TOKEN
        .replace_all(&s, |m: &regex::Captures<'_>| {
            if GROUPED.is_match(&m[0]) {
                m[0].replace([',', ' '], "")
            } else {
                m[0].to_string()
            }
        })
        .into_owned()
}
fn split_condition(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    swap::conditional(&l) || l.ends_with(" if") || l.ends_with(" while") || l.ends_with(" when")
}
pub fn compare(category: &str, old: &[String], new: &[&str]) -> Vec<Row> {
    let mut map: BTreeMap<(String, bool, bool), Entry> = BTreeMap::new();
    let mut incomplete =
        old.len() >= 24 || new.len() > 100 || old.iter().any(|v| v.starts_with("Unidentified"));
    for (i, lines) in [
        old.iter().map(String::as_str).collect::<Vec<_>>(),
        new.to_vec(),
    ]
    .iter()
    .enumerate()
    {
        for (idx, raw) in lines.iter().take(100).enumerate() {
            if raw.starts_with("Note:") || raw.starts_with("~price") || raw.starts_with("~b/o") {
                break;
            }
            if raw.len() > 300 || raw.starts_with('{') {
                continue;
            }
            let s = clean(raw);
            let line = s.strip_prefix("(unresolved) ").unwrap_or(&s);
            // A range without a recorded roll supplies only the identity of
            // the modifier. Never add a placeholder or a range endpoint.
            let identity = UNKNOWN_RANGE.replace_all(line, "0");
            let unrolled = identity != line;
            let Some((label, val, pct, prop)) = parse(&identity) else {
                if line != s || line.contains('(') && line.contains('-') {
                    incomplete = true
                }
                continue;
            };
            let unclear = unrolled
                || s != line
                || line.contains("unscalable value")
                || lines.get(idx + 1).is_some_and(|s| split_condition(s))
                || idx > 0 && split_condition(lines[idx - 1]);
            let entry = map
                .entry((label.to_ascii_lowercase(), pct, prop))
                .or_insert_with(|| Entry {
                    label,
                    values: [None; 2],
                    percent: pct,
                    property: prop,
                    check: false,
                    uncertain: [false; 2],
                });
            if unclear {
                entry.check = true;
                entry.uncertain[i] = true;
                entry.values[i] = None;
                continue;
            }
            if entry.uncertain[i] {
                continue;
            }
            if let Some((lo, hi)) = entry.values[i] {
                if prop
                    || hi.is_some() != val.1.is_some()
                    || !(entry.label.starts_with("to ")
                        || entry.label.starts_with("increased ")
                        || entry.label == "Bow Attacks fire additional Arrows"
                        || entry.label.starts_with("Adds "))
                {
                    entry.check = true;
                    entry.uncertain[i] = true;
                    entry.values[i] = None;
                    continue;
                }
                entry.values[i] = Some((lo + val.0, hi.zip(val.1).map(|(a, b)| a + b)));
            } else {
                entry.values[i] = Some(val)
            }
        }
    }
    let mut entries = map.into_values().collect::<Vec<_>>();
    entries.sort_by_key(|r| {
        let matched = r.values.iter().all(Option::is_some);
        let priority = roll_order::rank(category, &r.label);
        (r.check, priority, !matched)
    });
    entries
        .into_iter()
        .map(|r| {
            let unit = if r.percent { "%" } else { "" };
            let show = |v: Option<Pair>| match v {
                None => "—".into(),
                Some((lo, Some(hi))) => format!("{}–{}", fmt(lo), fmt(hi)),
                Some((n, None)) => format!("{}{unit}", fmt(n)),
            };
            let [a, b] = r.values;
            let delta = if r.check {
                "Check".into()
            } else {
                match (a, b) {
                    (Some((l, Some(h))), Some((x, Some(y)))) => {
                        format!("{}/{}", signed(x - l), signed(y - h))
                    }
                    (Some((n, None)), Some((m, None))) => format!("{}{unit}", signed(m - n)),
                    (None, _) | (_, None) if r.property => "—".into(),
                    (None, _) | (_, None)
                        if incomplete || crate::passives::properties_only(old) =>
                    {
                        "Check".into()
                    }
                    (None, Some(_)) => "New".into(),
                    (Some(_), None) => "Lost".into(),
                    _ => "Check".into(),
                }
            };
            let full = if r.property {
                format!("{} · Item property", r.label)
            } else {
                format!(
                    "{}{} · Modifier",
                    if r.percent { "% " } else { "" },
                    r.label
                )
            };
            Row {
                name: roll_order::short(&r.label),
                old: show(a),
                new: show(b),
                delta,
                full,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_roll_never_leaves_a_partial_delta() {
        let fixed = "+20 to maximum Life";
        let unknown = "(unresolved) +(10-20) to maximum Life";
        for old in [[fixed, unknown], [unknown, fixed]] {
            let r = compare(
                "accessory.ring",
                &old.map(String::from),
                &["+35 to maximum Life"],
            );
            assert_eq!(r.len(), 1);
            assert_eq!((&*r[0].old, &*r[0].new, &*r[0].delta), ("—", "35", "Check"));
        }
    }

    #[test]
    fn singular_arrow_survives_import_and_pairs_with_plural() {
        let xml = r#"<PathOfBuilding2><Build className="Ranger" level="84"/>
        <Tree><Spec treeVersion="1_0" nodes="36478"/></Tree>
        <Items><Item id="1">Rarity: RARE
First Flight
Recurve Bow
Bow Attacks fire an additional Arrow</Item>
        <Slot name="Weapon 1" itemId="1"/></Items></PathOfBuilding2>"#;
        let review = crate::passives::import(xml).unwrap();
        let r = compare(
            "weapon.bow",
            &review.gear[0].lines,
            &["Bow Attacks fire 3 additional Arrows"],
        );
        assert_eq!(r.len(), 1);
        assert_eq!((&*r[0].old, &*r[0].new, &*r[0].delta), ("1", "3", "+2"));
    }

    #[test]
    fn grouped_numbers_require_complete_thousands() {
        for input in ["1,064", "1 064", "1\u{202f}064"] {
            let r = compare(
                "armour.chest",
                &["Armour: 864".into()],
                &[&format!("Armour: {input} (augmented)")],
            );
            assert_eq!(r[0].delta, "+200");
        }
        for malformed in [
            "3 14 to maximum Life",
            "3 00 100 to Armour",
            "Armour: 3,01",
            "Adds 1 to 3 45 Fire Damage",
        ] {
            assert!(parse(&clean(malformed)).is_none(), "{malformed}");
        }
    }
}
