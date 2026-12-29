//! Parse tooltip properties for weapon pricing and official trade filters only.
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Debug)]
pub struct Weapon {
    pub physical: f64,
    pub fire: f64,
    pub cold: f64,
    pub lightning: f64,
    pub chaos: f64,
    pub elemental: f64,
    pub aps: f64,
    pub crit: f64,
    /// False if one or more elemental ranges had no explicit damage-type tag.
    pub split_known: bool,
}

static RANGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?ix)^\s*([0-9]{1,3}(?:[,\x20][0-9]{3})+|[0-9]+(?:\.[0-9]+)?)\s*(?:-|to)\s*([0-9]{1,3}(?:[,\x20][0-9]{3})+|[0-9]+(?:\.[0-9]+)?)\s*(?:\((fire|cold|lightning|chaos|physical)\))?\s*(,|$)"
).unwrap()
});

fn amount(s: &str) -> Option<f64> {
    s.replace([',', ' '], "")
        .parse::<f64>()
        .ok()
        .filter(|v| (0.0..=100_000_000.0).contains(v))
}
fn scalar(s: &str) -> Option<f64> {
    let raw = s.trim().trim_end_matches('%');
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    amount(raw)
}

#[derive(Default, Debug, Clone, Copy, PartialEq)]
struct Range(f64, f64);
impl Range {
    fn average(self) -> f64 {
        (self.0 + self.1) / 2.0
    }
}
fn assign<T: PartialEq>(slot: &mut Option<T>, value: T) -> Option<()> {
    if let Some(old) = slot {
        if *old != value {
            return None;
        }
    } else {
        *slot = Some(value);
    }
    Some(())
}
fn element(label: &str) -> Option<usize> {
    match label {
        "fire" => Some(0),
        "cold" => Some(1),
        "lightning" => Some(2),
        _ => None,
    }
}
fn ranges(mut raw: &str) -> Option<Vec<(Range, &str)>> {
    let mut values = Vec::new();
    loop {
        let caps = RANGE.captures(raw)?;
        let range = Range(amount(&caps[1])?, amount(&caps[2])?);
        if range.0 > range.1 || values.len() >= 3 {
            return None;
        }
        values.push((range, caps.get(3).map_or("", |m| m.as_str())));
        raw = &raw[caps.get(0)?.end()..];
        if &caps[4] != "," {
            break;
        }
        if raw.trim().is_empty() {
            return None;
        }
    }
    Some(values)
}

pub fn parse(text: &str) -> Option<Weapon> {
    if text.len() > 128 * 1024 || text.contains('\0') {
        return None;
    }
    let cleaned = text
        .trim()
        .trim_start_matches('\u{feff}')
        .replace('\u{200b}', "")
        .replace(['−', '–', '—'], "-")
        .replace(['\u{a0}', '\u{202f}'], " ");
    let mut lines = cleaned
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.next()?;
    let rarity = if first.starts_with("Item Class: ") {
        lines.next()?
    } else {
        first
    };
    if !matches!(
        rarity.strip_prefix("Rarity: ")?,
        "Normal" | "Magic" | "Rare" | "Unique"
    ) {
        return None;
    }
    let mut name = lines.next()?;
    if name.trim_end_matches('.') == "You cannot use this item. Its stats will be ignored" {
        name = lines.next()?;
        if name == "--------" {
            name = lines.next()?;
        }
    }
    if name == "--------" || name.len() > 240 {
        return None;
    }
    let mut physical = None;
    let mut chaos = None;
    let mut tagged = [None; 3];
    let mut group = None;
    let mut aps = None;
    let mut crit = None;
    let mut properties = true;
    for s in lines {
        if s.starts_with("Item Class: ") || s.starts_with("Rarity: ") {
            return None;
        }
        if !properties {
            continue;
        }
        if (s == "--------" && aps.is_some())
            || s.starts_with('{')
            || s.starts_with("Requires: ")
            || s.starts_with("Item Level: ")
            || s.starts_with("Grants Skill: ")
        {
            properties = false;
            continue;
        }
        let Some((prop, raw)) = s.split_once(':') else {
            continue;
        };
        let label = prop.to_ascii_lowercase();
        let raw = raw.to_ascii_lowercase().replace("(augmented)", "");
        match label.as_str() {
            "attacks per second" => assign(&mut aps, scalar(&raw)?)?,
            "critical hit chance" | "critical strike chance" => assign(&mut crit, scalar(&raw)?)?,
            "physical damage" | "chaos damage" | "fire damage" | "cold damage"
            | "lightning damage" => {
                let entries = ranges(&raw)?;
                if entries.len() != 1 {
                    return None;
                }
                let (range, tag) = entries[0];
                let ty = label.strip_suffix(" damage")?;
                if !tag.is_empty() && tag != ty {
                    return None;
                }
                match ty {
                    "physical" => assign(&mut physical, range)?,
                    "chaos" => assign(&mut chaos, range)?,
                    _ => assign(&mut tagged[element(ty)?], range)?,
                }
            }
            "elemental damage" => {
                let entries = ranges(&raw)?
                    .into_iter()
                    .map(|(range, tag)| {
                        Some((
                            range,
                            if tag.is_empty() {
                                None
                            } else {
                                Some(element(tag)?)
                            },
                        ))
                    })
                    .collect::<Option<Vec<_>>>()?;
                assign(&mut group, entries)?;
            }
            _ => {}
        }
    }
    let aps = aps?;
    let crit = crit.unwrap_or(0.0);
    if !(0.0 < aps && aps <= 100.0 && crit <= 100.0) {
        return None;
    }
    let mut unresolved = Vec::new();
    if let Some(entries) = group {
        let mut in_group = [false; 3];
        for (range, tag) in entries {
            if let Some(idx) = tag {
                if in_group[idx] {
                    return None;
                }
                assign(&mut tagged[idx], range)?;
                in_group[idx] = true;
            } else {
                unresolved.push(range);
            }
        }
        // Separate properties can identify one untagged entry each. A tag
        // already in the group cannot also claim another element's equal roll.
        for (idx, range) in tagged.iter().enumerate() {
            if in_group[idx] {
                continue;
            }
            if let Some(value) = range {
                if let Some(pos) = unresolved.iter().position(|r| r == value) {
                    unresolved.remove(pos);
                }
            }
        }
    }
    let physical = physical.unwrap_or_default().average();
    let chaos = chaos.unwrap_or_default().average();
    let [fire, cold, lightning] = tagged.map(|r| r.unwrap_or_default().average());
    let elemental = fire + cold + lightning + unresolved.iter().map(|r| r.average()).sum::<f64>();
    let average = physical + elemental + chaos;
    if average <= 0.0 {
        return None;
    }
    Some(Weapon {
        physical: physical * aps,
        fire: fire * aps,
        cold: cold * aps,
        lightning: lightning * aps,
        chaos: chaos * aps,
        elemental: elemental * aps,
        aps,
        crit,
        split_known: unresolved.is_empty(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOW:&str="Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\nAdds 5(1-5) to 82(62-89) Lightning Damage";
    fn weapon(stats: &str) -> Option<Weapon> {
        parse(&format!("Item Class: Crossbows\r\nRarity: Rare\r\nDragon Core\r\nSiege Crossbow\r\n--------\r\n{stats}\r\n--------\r\nItem Level: 82"))
    }
    fn near(x: f64, y: f64) {
        assert!((x - y).abs() < 1e-8, "{x} != {y}");
    }
    #[test]
    fn three_elements_and_physical() {
        let d = parse(BOW).unwrap();
        assert!(d.split_known);
        near(d.physical, 58.2);
        near(d.fire, 37.8);
        near(d.cold, 13.2);
        near(d.lightning, 52.2);
        near(d.elemental, 103.2);
        near(d.aps, 1.2);
        near(d.crit, 5.0);
        near(d.chaos, 0.0);
    }
    #[test]
    fn quality_thousands_and_augmented_aps() {
        let d=weapon("Quality: +29% (augmented)\nPhysical Damage: 414-1,043 (augmented)\nCritical Hit Chance: 5.00%\nAttacks per Second: 2.07 (augmented)\nReload Time: 0.60 (augmented)\n--------\n18% increased Attack Speed\nAdds 40 to 100 Physical Damage").unwrap();
        near(d.physical, 728.5 * 2.07);
    }
    #[test]
    fn clipboard_thousands_spaces_keep_damage_ranges_intact() {
        for sep in [" ", "\u{a0}", "\u{202f}"] {
            let d = weapon(&format!(
                "Physical Damage: 1{sep}001-1{sep}043 (augmented)\nAttacks per Second: 1.5"
            ))
            .unwrap();
            near(d.physical, 1533.0);
        }
        assert!(weapon("Physical Damage: 1 01-1 043\nAttacks per Second: 1.5").is_none());
    }
    #[test]
    fn separate_elements_chaos_and_no_crit_multiplier() {
        let d=weapon("Fire Damage: 47–92 (fire)\nCold Damage: 4-16\nLightning Damage: 1-45 (lightning)\nChaos Damage: 5 to 15 (chaos)\nAttacks per Second: 1.27\nCritical Hit Chance: 8.45% (augmented)").unwrap();
        near(d.elemental, 102.5 * 1.27);
        near(d.chaos, 12.7);
    }
    #[test]
    fn unknown_elements_stay_unknown() {
        let d = weapon("Elemental Damage: 20-40, 1-99\nAttacks per Second: 2").unwrap();
        assert!(!d.split_known);
        near(d.elemental, 160.0);
        near(d.fire + d.cold + d.lightning, 0.0);
        let duplicate=weapon("Elemental Damage: 10-20 (fire), 5-25 (cold)\nFire Damage: 10-20\nAttacks per Second: 1.50").unwrap();
        near(duplicate.elemental, 45.0);
    }
    #[test]
    fn equal_elemental_ranges_are_matched_one_to_one() {
        for stats in [
            "Elemental Damage: 10-20 (fire), 10-20",
            "Elemental Damage: 10-20, 10-20 (fire)\nFire Damage: 10-20",
            "Fire Damage: 10-20\nElemental Damage: 10-20, 10-20",
        ] {
            let w = weapon(&format!("{stats}\nAttacks per Second: 1")).unwrap();
            near(w.fire, 15.);
            near(w.elemental, 30.);
            assert!(!w.split_known);
        }
        let w = weapon(
            "Elemental Damage: 10-20, 10-20 (cold)\nFire Damage: 10-20\nAttacks per Second: 1",
        )
        .unwrap();
        assert!(w.split_known);
        near(w.fire, 15.);
        near(w.cold, 15.);
        near(w.elemental, 30.);
    }
    #[test]
    fn malformed_damage_and_nonweapons() {
        for bad in [
            "Physical Damage: 1-5",
            "Physical Damage: 10-5\nAttacks per Second: 1",
            "Physical Damage: 10-15\nAttacks per Second: 0",
            "Physical Damage: 1-5\nAttacks per Second: 1.2\nAttacks per Second: 1.6",
            "Fire Damage: 1-5 (cold)\nAttacks per Second: 1",
            "Elemental Damage: 1-10 (fire), bad\nAttacks per Second: 1",
            "Elemental Damage: 1-10 (fire), 10-15 (fire)\nAttacks per Second: 1",
            "Adds 5 to 10 Fire Damage to Spells\nAttacks per Second: 1",
            "Physical Damage: 1-10\nAttacks per Second: NaN",
        ] {
            assert!(weapon(bad).is_none(), "{bad}");
        }
        assert!(parse("Rarity: Currency\nExalted Orb").is_none());
        assert!(parse(&format!("{BOW}\n{BOW}")).is_none());
    }
}
