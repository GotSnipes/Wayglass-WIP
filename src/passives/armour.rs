//! Recover explicit armour application stats or unconditional contributions.
//! PoB stores the common elemental and individual type modifiers separately.
use super::{BTreeSet, Dictionary, Gear, HashMap, Node, Passive};

const KINDS: [&str; 5] = ["Elemental", "Fire", "Cold", "Lightning", "Chaos"];

// PoB itemLib.applyRange interpolates integer rolls before stat evaluation.
// An unrolled range, conditional, or a scaled roll stays unresolved.
pub(super) fn resolve_roll(text: &str, range: Option<f64>) -> Option<String> {
    let (bounds, rest) = text
        .trim_start_matches('+')
        .strip_prefix('(')?
        .split_once(')')?;
    let (min, max) = bounds.split_once('-')?;
    let (min, max) = (min.parse::<u16>().ok()?, max.parse::<u16>().ok()?);
    if max < min || max > 1000 {
        return None;
    }
    let n = (f64::from(min) + f64::from(max - min) * range?).round() as u16;
    let sign = if text.starts_with('+') { "+" } else { "" };
    Some(format!("{sign}{n}{rest}"))
}

#[derive(Default)]
struct Parts {
    from_tree: [i32; 5],
    from_gear: [i32; 5],
    unresolved: [bool; 5],
    sources: Vec<String>,
}
impl Parts {
    fn add(&mut self, line: &str, label: &str, gear: bool, scale: i32, active: bool) {
        let line = line.to_ascii_lowercase();
        let Some((prefix, which)) = line.split_once("% of armour also applies to ") else {
            return;
        };
        // Ignore effects on someone else. A player modifier subject to an
        // unknown condition is flagged, never applied as a permanent effect.
        if ["minions", "allies", "totems", "companions", "enemies"]
            .iter()
            .any(|who| prefix.contains(who))
        {
            return;
        }
        let Some((i, kind)) = KINDS
            .iter()
            .enumerate()
            .find(|(_, k)| which.starts_with(&k.to_ascii_lowercase()))
        else {
            return;
        };
        let fixed = prefix
            .strip_prefix('+')
            .unwrap_or(prefix)
            .parse::<i32>()
            .ok();
        let tail = which[kind.len()..].trim();
        let Some(n) = fixed
            .filter(|n| (0..=1000).contains(n) && matches!(tail, "damage" | "damage from hits"))
        else {
            if active && tail.contains(" and ") {
                for (j, k) in KINDS.iter().enumerate() {
                    if which.contains(&k.to_ascii_lowercase()) {
                        self.unresolved[j] = true;
                    }
                }
            } else if active {
                self.unresolved[i] = true;
            }
            return;
        };
        if !active {
            return;
        }
        // CalcSetup applies Hulking Form separately to each ordinary small
        // passive, and ModStore truncates each positive integer modifier.
        let n = n * scale / 100;
        if gear {
            self.from_gear[i] += n;
        } else {
            self.from_tree[i] += n;
        }
        if i == 0 && self.sources.len() < 4 {
            self.sources.push(format!("{label} +{n}%"));
        }
    }
}

#[derive(Default)]
pub(super) struct Armour {
    pub shared: i32,
    pub elements: [i32; 3],
    pub chaos: i32,
    pub summary: String,
    pub estimated: bool,
    pub partial: bool,
}

pub(super) fn calculate(
    stats: &HashMap<&str, i32>,
    dict: &Dictionary,
    nodes: &BTreeSet<u32>,
    spec: Node<'_, '_>,
    gear: &[Gear],
    notes: &mut Vec<String>,
    version: &str,
) -> Armour {
    let mut parts = Parts::default();
    let mut allocated = nodes.clone();
    let body = gear.iter().any(|item| item.slot == "Body Armour");
    for item in gear {
        let active = !item.slot.starts_with("Flask ") && !item.slot.starts_with("Charm ");
        for line in &item.lines {
            if let Some(name) = line.strip_prefix("Allocates ").filter(|_| active) {
                // An anointed notable can also appear in the allocated list.
                let mut matches = dict.nodes.iter().filter(|(_, p)| p.3 == 2 && p.0 == name);
                if let Some((&id, _)) = matches.next() {
                    if matches.next().is_none() {
                        allocated.insert(id);
                    }
                }
            }
            parts.add(line, &item.slot, true, 100, active);
        }
    }
    for id in &allocated {
        let Some(Passive(name, lines, _, kind)) = dict.nodes.get(id) else {
            continue;
        };
        if let Some(options) = dict.choices.get(id) {
            let mut found = None;
            let mut conflict = false;
            for node in spec
                .children()
                .filter(|g| g.has_tag_name("Overrides"))
                .flat_map(|g| g.children())
                .filter(|n| {
                    n.has_tag_name("VariantOverride")
                        && n.attribute("nodeId").and_then(|s| s.parse::<u32>().ok()) == Some(*id)
                })
            {
                let Some(val) = node
                    .attribute("effectId")
                    .and_then(|s| s.parse::<u32>().ok())
                else {
                    conflict = true;
                    break;
                };
                if found.is_some_and(|prev| prev != val) {
                    conflict = true;
                    break;
                }
                found = Some(val);
            }
            let effect = (!conflict).then_some(found).flatten();
            if let Some(choice) = effect.and_then(|k| options.get(&k)) {
                for line in choice {
                    parts.add(line, name, false, 100, true);
                }
            } else {
                parts.unresolved[0] = true;
            }
            continue;
        }
        let scale = if super::ordinary_small(version, *id, *kind) && nodes.contains(&30115) {
            150
        } else {
            100
        };
        for line in lines {
            let (stat, active) = line
                .strip_prefix("Body Armour grants ")
                .map_or((line.as_str(), true), |s| (s, body));
            let label = if name.len() <= 22 {
                name.clone()
            } else {
                format!("Passive #{id}")
            };
            parts.add(stat, &label, false, scale, active);
        }
    }
    let mut result = Armour::default();
    let mut values = [0; 5];
    let mut limited = false;
    let mut exported = false;
    let mut labels = Vec::new();
    for (i, kind) in KINDS.iter().enumerate() {
        let key = format!("ArmourAppliesTo{kind}DamageTaken");
        // Match the manual/shared and chaos fields and the final per-type
        // protection limits. The shared contribution consumes room first.
        let limit = if i == 0 || i == 4 {
            1000
        } else {
            2000 - values[0]
        };
        if let Some(&raw) = stats.get(key.as_str()).filter(|n| **n >= 0) {
            let n = raw.min(limit);
            limited |= raw != n;
            // An exported component replaces just that component, even at zero.
            values[i] = n;
            exported = true;
            if i == 0 {
                labels.push(format!("Export {n}%"));
            }
            continue;
        }
        let total = parts.from_gear[i] + parts.from_tree[i];
        let capped = total.min(limit);
        limited |= total > limit;
        result.partial |= parts.unresolved[i];
        result.estimated |= capped > 0;
        values[i] = capped;
        if i == 0 {
            for (name, n) in [("Tree", parts.from_tree[0]), ("Gear", parts.from_gear[0])] {
                if n > 0 {
                    labels.push(format!("{name} {n}%"));
                }
            }
            if total > 0 {
                let suffix = if parts.sources.len() == 4 {
                    " (up to four shown)"
                } else {
                    ""
                };
                notes.push(format!(
                    "Elemental armour · {}{suffix}",
                    parts.sources.join(", ")
                ));
            }
        }
    }
    result.shared = values[0];
    result.elements = [
        values[1] + values[0],
        values[2] + values[0],
        values[3] + values[0],
    ];
    result.chaos = values[4];
    for (i, value) in values.iter().enumerate().skip(1) {
        if *value > 0 {
            labels.push(format!("{} +{value}%", KINDS[i]));
        }
    }
    if labels.is_empty() && (exported || result.partial) {
        labels.push(
            if exported {
                "Export"
            } else {
                "Check conditions"
            }
            .to_owned(),
        );
    }
    result.summary = labels.join(" · ");
    if result.summary.chars().count() >= 50 {
        result.summary = if result.estimated {
            "Tree and gear · type bonuses"
        } else {
            "Export · type bonuses"
        }
        .into();
    }
    if limited {
        result.partial = true;
        notes
            .push("Armour shares exceed local limits. Check the capped values in Defences.".into());
        result.summary = format!(
            "Capped · Elemental {}% · Chaos {}%",
            result.shared, result.chaos
        );
    } else if result.partial {
        notes.push("Some armour bonuses need a condition or a confirmed roll. Check the totals in Defences.".into());
    }
    result
}
