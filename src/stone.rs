//! Identified English waystones. All parsing and scoring works offline.
use regex::{Regex, RegexSet, RegexSetBuilder};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::LazyLock;

#[derive(Debug, Deserialize)]
pub(crate) struct Rule {
    pub id: String,
    name: String,
    weight: f64,
    pattern: String,
    trade: Option<String>,
    #[cfg(test)]
    example: String,
}

static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../data/stone/mods.json")).expect("built-in modifier data")
});

static RULE_SET: LazyLock<RegexSet> = LazyLock::new(|| {
    RegexSetBuilder::new(RULES.iter().map(|r| r.pattern.as_str()))
        .case_insensitive(true)
        .build()
        .expect("built-in modifier patterns")
});

pub(crate) fn matching_rules(line: &str) -> impl Iterator<Item = &'static Rule> + '_ {
    RULE_SET
        .matches(line)
        .into_iter()
        .map(|index| &RULES[index])
        .filter(move |rule| {
            // Rust regex deliberately omits look-around. Exclude penetration
            // from the generic damage affix explicitly.
            rule.id != "damage"
                || !line
                    .to_ascii_lowercase()
                    .contains("monster damage penetrat")
        })
}

fn cap(id: &str) -> Option<f64> {
    Some(match id {
        "life" | "cooldown" => 30.,
        "crit" => 300.,
        "damage" | "cold" | "lightning" | "fire" | "chaos" => 24.,
        "eleRes" | "recovery" | "poison" => 40.,
        "maxRes" => 10.,
        "pen" => 16.,
        "speed" => 15.,
        "extraES" | "bleed" => 25.,
        "armourBreak" => 45.,
        "stun" => 110.,
        "flask" => 35.,
        "accuracy" => 50.,
        "threshold" => 79.,
        "ailments" => 130.,
        _ => return None,
    })
}

macro_rules! pattern {
    ($expr:literal) => {
        LazyLock::new(|| Regex::new($expr).expect("built-in waystone expression"))
    };
}
static TIER: LazyLock<Regex> =
    pattern!(r"(?i)^(?:[\p{L}'-]+\s+){0,4}Waystone\s*\(Tier\s+([0-9]{1,2})\)");
static HEADER: LazyLock<Regex> = pattern!(
    r"(?i)^(Item Rarity|Monster Rarity|Monster Effectiveness|Pack Size)\s*:\s*\+?([0-9]{1,3})\s*%"
);
static IGNORE: LazyLock<Regex> = pattern!(
    r"(?i)^(?:-{3,}|\{|Item Class:|Rarity:|Quality:|Item Level:|Map Tier:|Waystone Tier:|Requirements:|Level:|Note:|Can be used in|Travel to |Waystones can |Shift click|Right click|Stack Size:|Requires |Mirrored$|Unmodifiable$|Unidentified$|Corrupted$)"
);
static ADVANCED: LazyLock<Regex> =
    pattern!(r"\(\s*[+-]?[0-9]+(?:\.[0-9]+)?\s*-\s*[+-]?[0-9]+(?:\.[0-9]+)?\s*\)");
static SPECIAL: LazyLock<Regex> = pattern!(
    r"(?i)^(?:\{\s*(?:Corrupted\s+)?(?:Desecrated|Fractured|Implicit|Enchant)\b)|\((?:desecrated|fractured|implicit|enchant)\)$"
);
static NUMBER: LazyLock<Regex> = pattern!(r"[0-9]{1,4}");
static PERCENT: LazyLock<Regex> = pattern!(r"([+-]?[0-9]{1,4}(?:\.[0-9]+)?)\s*%");
static CRIT_SECOND: LazyLock<Regex> = pattern!(
    r"(?i)^\s*(?:(?:increased|more)\s+)?(?:monster\s+)?crit(?:ical)?(?: hit| strike)? (?:damage bonus|multiplier)"
);
static STUN_SECOND: LazyLock<Regex> = pattern!(r"(?i)^\s*increased (?:monster )?stun threshold");

fn read_rolls(rule: &Rule, line: &str, rolls: &mut [Option<i32>; 2]) -> Option<()> {
    if rule.trade.is_none() {
        return Some(());
    }
    let mut found = false;
    for c in PERCENT.captures_iter(line) {
        let range = c.get(0)?;
        if line[..range.start()]
            .chars()
            .next_back()
            .is_some_and(|ch| ch.is_numeric() || ch == '.')
        {
            return None;
        }
        let after = &line[range.end()..];
        let second = (rule.id == "crit" && CRIT_SECOND.is_match(after))
            || (rule.id == "threshold" && STUN_SECOND.is_match(after));
        let mut n = c[1].parse::<f64>().ok()?.round() as i32;
        if matches!(
            rule.id.as_str(),
            "recovery" | "cooldown" | "curseDef" | "flask"
        ) {
            n = -n.abs();
        }
        let slot = &mut rolls[second as usize];
        if slot.is_some_and(|old| old != n) {
            return None;
        }
        *slot = Some(n);
        found = true;
        if !matches!(rule.id.as_str(), "crit" | "threshold") && found {
            break;
        }
    }
    (found || !line.contains('%')).then_some(())
}

#[derive(Clone, Debug)]
pub(crate) struct Affix {
    pub rule: &'static Rule,
    pub special: bool,
    rolls: [Option<i32>; 2],
    cost: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Stone {
    pub tier: i32,
    pub level: i32,
    pub values: [i32; 4],
    pub total: i32,
    pub rating: f64,
    pub penalty: f64,
    pub worst: String,
    pub corrupt: bool,
    pub rare: bool,
    pub(crate) mods: Vec<Affix>,
}

const LABELS: [&str; 4] = [
    "Item Rarity",
    "Monster Rarity",
    "Monster Effectiveness",
    "Pack Size",
];
pub fn parse(text: &str) -> Option<Stone> {
    if text.len() > 24_000 || text.contains('\0') {
        return None;
    }
    let source = text.replace('\u{200b}', "").replace(['−', '–', '—'], "-");
    if !source.to_ascii_lowercase().contains("waystone") {
        return None;
    }
    let lines: Vec<String> = source
        .split(['\n', '\r'])
        .map(|s| {
            s.trim()
                .trim_start_matches('\u{feff}')
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| !s.is_empty())
        .take(241)
        .collect();
    if lines.len() > 240 || lines.iter().any(|s| s.len() > 800) {
        return None;
    }
    let mut stone = Stone::default();
    let mut start = None;
    let mut class = false;
    let mut normal = false;
    let mut rarity: Option<&str> = None;
    for (idx, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if let Some(c) = lower.strip_prefix("item class:") {
            if class || !matches!(c.trim(), "waystone" | "waystones") {
                return None;
            }
            class = true;
        }
        if lower == "unidentified"
            || lower.starts_with("unidentified (tier ")
            || lower.contains("unrevealed")
        {
            return None;
        }
        if lower.starts_with("rarity:") {
            let value = line["rarity:".len()..].trim();
            if rarity.is_some_and(|previous| !previous.eq_ignore_ascii_case(value)) {
                return None;
            }
            rarity = Some(value);
            stone.rare = value.eq_ignore_ascii_case("rare");
            normal = value.eq_ignore_ascii_case("normal");
        }
        if lower == "corrupted" {
            stone.corrupt = true;
        }
        if let Some(c) = TIER.captures(line) {
            if start.is_some() {
                return None;
            }
            start = Some(idx);
            stone.tier = c[1].parse().ok()?;
            if !(1..=16).contains(&stone.tier) {
                return None;
            }
        }
    }
    let mut seen = [false; 4];
    let mut special = false;
    for line in &lines[start? + 1..] {
        let stripped = ADVANCED.replace_all(line, "");
        let t = stripped.as_ref();
        if let Some(c) = HEADER.captures(t) {
            let slot = LABELS.iter().position(|k| k.eq_ignore_ascii_case(&c[1]))?;
            let n = c[2].parse().ok()?;
            if seen[slot] && stone.values[slot] != n {
                return None;
            }
            seen[slot] = true;
            stone.values[slot] = n;
            continue;
        }
        if let Some((_, number)) = t
            .split_once(':')
            .filter(|(k, _)| k.eq_ignore_ascii_case("Item Level"))
        {
            let level = number.trim().parse().ok()?;
            if !(1..=100).contains(&level) || (stone.level > 0 && level != stone.level) {
                return None;
            }
            stone.level = level;
        }
        if t.starts_with('{') || t.starts_with("---") {
            special = SPECIAL.is_match(t);
        }
        if IGNORE.is_match(t) {
            continue;
        }
        for rule in matching_rules(t) {
            let is_special = special || SPECIAL.is_match(t);
            let pos = stone
                .mods
                .iter()
                .position(|m| m.rule.id == rule.id && m.special == is_special)
                .unwrap_or_else(|| {
                    stone.mods.push(Affix {
                        rule,
                        special: is_special,
                        rolls: [None; 2],
                        cost: 0.,
                    });
                    stone.mods.len() - 1
                });
            let item = &mut stone.mods[pos];
            if !is_special {
                read_rolls(rule, t, &mut item.rolls)?;
            }
            let scale = if rule.id == "crit" {
                // Use the stronger normalized roll whether the two stats share a line or not.
                let chance_cap = cap(&rule.id)?;
                PERCENT
                    .captures_iter(t)
                    .filter_map(|c| {
                        let after = &t[c.get(0)?.end()..];
                        let top = if CRIT_SECOND.is_match(after) {
                            100.
                        } else {
                            chance_cap
                        };
                        Some(0.45 + 0.55 * (c[1].parse::<f64>().ok()?.abs() / top).min(1.))
                    })
                    .reduce(f64::max)
                    .unwrap_or(1.)
            } else {
                match (NUMBER.find(t), cap(&rule.id)) {
                    (Some(v), Some(top)) => {
                        0.45 + 0.55 * (v.as_str().parse::<f64>().ok()? / top).min(1.)
                    }
                    _ => 1.,
                }
            };
            item.cost = item.cost.max(0.60 * rule.weight * scale);
        }
    }
    if !seen.contains(&true) && !(normal && stone.level > 0) {
        return None;
    }
    stone.total = stone.values.iter().sum();
    let has = |id: &str| stone.mods.iter().any(|m| m.rule.id == id);
    let mut extra = 0.;
    if has("crit") && (has("damage") || has("speed") || has("projectiles")) {
        extra += 0.5;
    }
    if (has("pen") || has("maxRes") || has("weakness"))
        && (has("fire") || has("cold") || has("lightning"))
    {
        extra += 0.5;
    }
    if has("pen") && has("maxRes") {
        extra += 0.6;
    }
    if stone.values[2] >= 15 && (has("life") || has("extraES")) {
        extra += 0.3;
    }
    let reward = (stone.total as f64 / 12. + (stone.values[0] as f64 / 15.).min(2.5)).min(10.);
    stone.penalty = (stone.mods.iter().map(|m| m.cost).sum::<f64>() + extra).min(5.);
    stone.rating = ((reward - stone.penalty).clamp(0., 10.) * 10.).round_ties_even() / 10.;
    stone
        .mods
        .sort_by_key(|m| RULES.iter().position(|r| r.id == m.rule.id));
    stone.mods.sort_by(|a, b| b.cost.total_cmp(&a.cost));
    if let Some(highest) = stone.mods.first().filter(|a| a.cost > 0.) {
        stone.worst = highest.rule.name.clone();
    }
    Some(stone)
}

pub fn limit(roll: i32, pct: i32) -> i32 {
    if pct <= 0 || roll == 0 {
        return 0;
    }
    roll.signum() * (roll.abs() * pct.min(125) / 100).max(1)
}

fn roll_label(item: &Affix, pct: i32) -> String {
    if pct <= 0 {
        return "–".into();
    }
    let parts: Vec<_> = item
        .rolls
        .iter()
        .flatten()
        .map(|v| {
            let n = limit(*v, pct);
            (if item.rule.id == "maxRes" { n } else { n.abs() }).to_string()
        })
        .collect();
    if parts.is_empty() {
        "–".into()
    } else {
        format!("{}%", parts.join(" / "))
    }
}

pub fn rows_with_league(s: &Stone, pct: i32, _league: &str) -> Vec<[String; 5]> {
    s.mods
        .iter()
        .map(|item| {
            let name = match item.rule.id.as_str() {
                "recovery" => "Less life / ES recovery",
                "maxRes" => "Lower max resistances",
                "cycling" => "Periodic immunity",
                "cooldown" => "Slower cooldowns",
                "accuracy" => "More monster accuracy",
                _ => item.rule.name.as_str(),
            };
            [
                name.to_owned(),
                roll_label(item, 100),
                if item.special || item.rule.trade.is_none() {
                    "–".into()
                } else {
                    roll_label(item, pct)
                },
                format!("{:.2}", item.cost),
                if item.special {
                    "Extra"
                } else if item.rule.trade.is_some() {
                    "Filter"
                } else {
                    "Local"
                }
                .to_owned(),
            ]
        })
        .collect()
}

fn stat(id: &str, value: Option<i32>, pct: i32) -> Value {
    let n = limit(value.unwrap_or(0), pct);
    let bounds = if n > 0 {
        json!({"min":n})
    } else if n < 0 {
        json!({"max":n})
    } else {
        json!({})
    };
    json!({"id":id,"value":bounds})
}

fn query(s: &Stone, mode: i32, pct: i32) -> Value {
    let mut map = json!({"map_tier":{"min":s.tier,"max":s.tier}});
    if mode != 2 && pct > 0 {
        for (key, v) in [
            "map_iir",
            "map_rare_monsters",
            "map_magic_monsters",
            "map_packsize",
        ]
        .iter()
        .zip(s.values)
        {
            if v > 0 {
                map[*key] = json!({"min":limit(v,pct)});
            }
        }
    }
    let mut weighted: Vec<(f64, Value)> = Vec::new();
    if mode != 2 {
        for rule in RULES.iter() {
            let Some(id) = &rule.trade else { continue };
            let Some(item) = s.mods.iter().find(|m| m.rule.id == rule.id && !m.special) else {
                continue;
            };
            let [first, second] = item.rolls;
            if first.is_some() || second.is_none() {
                weighted.push((item.cost, stat(id, first, pct)));
            }
            if second.is_some() && (first.is_none() || mode == 1) {
                let id = if rule.id == "crit" {
                    "explicit.stat_57326096"
                } else {
                    "explicit.stat_4101943684"
                };
                weighted.push((item.cost, stat(id, second, pct)));
            }
        }
    }
    weighted.sort_by(|a, b| b.0.total_cmp(&a.0));
    weighted.truncate(12);
    let stats: Vec<Value> = weighted.into_iter().map(|(_, v)| v).collect();
    let group = if mode == 0 && stats.len() > 1 {
        json!({"type":"count","value":{"min":2.min(stats.len()-1)},"filters":stats})
    } else {
        json!({"type":"and","filters":stats})
    };
    let types = if s.rare {
        json!({"rarity":{"option":"rare"}})
    } else {
        json!({})
    };
    json!({"query":{"status":{"option":"securable"},"type":format!("Waystone (Tier {})",s.tier),
        "stats":[group],"filters":{"type_filters":{"filters":types},"map_filters":{"filters":map},
        "misc_filters":{"filters":{"identified":{"option":"true"},"corrupted":{"option":s.corrupt.to_string()}}}}},
        "sort":{"price":"asc"}})
}

fn encode(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub(crate) fn valid_league(league: &str) -> bool {
    !matches!(league, "" | "." | "..")
        && league.trim() == league
        && league.chars().count() <= 100
        && !league
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | '?' | '#'))
}

pub fn trade(s: &Stone, league: &str, mode: i32, pct: i32) -> String {
    if !(1..=16).contains(&s.tier)
        || !valid_league(league)
        || !(0..=2).contains(&mode)
        || !(0..=125).contains(&pct)
    {
        return String::new();
    }
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        encode(league),
        encode(&query(s, mode, pct).to_string())
    )
}

const AVOID: [(&str, &str); 10] = [
    ("Monster crit", "critical hit chance"),
    ("More monster life", "more monster life"),
    ("Elemental resistance", "monster elemental res"),
    ("Penetration", "penetrates"),
    ("Lower max resistance", "maximum player res"),
    ("Less recovery", "less recovery rate"),
    ("Damage pauses", "deal no damage"),
    ("Stacking slow", "less movement and skill"),
    ("Temporal Chains", "temporal chains"),
    ("Shocked ground", "shocked ground"),
];

pub fn exclusions() -> Vec<String> {
    AVOID.iter().map(|(name, _)| name.to_string()).collect()
}

fn floor(minimum: i32) -> String {
    let n = minimum.to_string();
    let end = n.trim_end_matches('0').len() - 1;
    let mut parts = Vec::new();
    for i in (0..=end).rev() {
        let digit = n.as_bytes()[i] - b'0' + u8::from(i < end);
        if digit > 9 {
            continue;
        }
        let range = if digit == 9 {
            "9".into()
        } else {
            format!("[{digit}-9]")
        };
        parts.push(format!(
            "{}{}{}",
            &n[..i],
            range,
            r"\d".repeat(n.len() - i - 1)
        ));
    }
    parts.push(format!("{}+", r"\d".repeat(n.len() + 1)));
    format!("({})", parts.join("|"))
}

pub(super) fn minimum(i: usize, txt: &str) -> Result<i32, &'static str> {
    let txt = txt.trim();
    let n = if txt.is_empty() {
        0
    } else {
        txt.parse::<u32>()
            .map_err(|_| "Enter a nonnegative whole number.")?
    };
    if i == 4 && n > 16 {
        return Err("Enter a tier from 1 to 16, or 0 to ignore.");
    }
    if n > 999 {
        return Err("Enter a percentage from 0 to 999.");
    }
    Ok(n as i32)
}

// Copy commits the visible edit before reading the filters. Mirror that edit
// without committing it here, so Escape still restores the previous preview.
pub(super) fn preview(app: &crate::App) -> Result<String, String> {
    let Some(crate::Editor {
        field: crate::Field::Min(i),
        text,
        initial: false,
    }) = &app.editor
    else {
        return app.stash();
    };
    let mut mins = app.mins;
    mins[*i] = minimum(*i, text)?;
    let [item, monster, effect, pack, tier] = mins;
    stash([item, monster, effect, pack], tier, app.corrupt, &app.avoid)
}

pub fn stash(
    minimums: [i32; 4],
    tier: i32,
    corruption: i32,
    excludes: &[usize],
) -> Result<String, String> {
    if !(0..=16).contains(&tier)
        || !(0..=2).contains(&corruption)
        || minimums.iter().any(|n| !(0..=999).contains(n))
        || excludes.iter().any(|n| *n >= AVOID.len())
    {
        return Err("Use 0–999% and tier 0–16.".into());
    }
    let mut terms = Vec::new();
    if tier != 0 {
        terms.push(format!(r#""tier {tier}\)""#));
    }
    for (key, n) in ["m rarity", "r rarity", "effectiveness", "pack size"]
        .iter()
        .zip(minimums)
    {
        if n > 0 {
            terms.push(format!(r#""{key}: \+{}%""#, floor(n)));
        }
    }
    if corruption != 0 {
        terms.push(format!(
            "\"{}corrupted\"",
            if corruption == 1 { "!" } else { "" }
        ));
    }
    let avoid: Vec<_> = AVOID
        .iter()
        .enumerate()
        .filter(|(idx, _)| excludes.contains(idx))
        .map(|(_, (_, pattern))| *pattern)
        .collect();
    if !avoid.is_empty() {
        terms.push(format!("\"!{}\"", avoid.join("|")));
    }
    let result = terms.join(" ");
    let length = result.encode_utf16().count();
    if length > 250 {
        return Err(format!("{length} / 250 characters. Remove a filter."));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE:&str="Item Class: Waystones\nRarity: Rare\nStone Road\nWaystone (Tier 15)\n--------\nItem Rarity: +30%\nMonster Rarity: +30%\nPack Size: +15%\nMonster Effectiveness: +15%\nWaystone Drop Chance: +90%\n--------\nItem Level: 79\n--------\n";
    fn stone(mods: &str) -> Stone {
        parse(&format!("{BASE}{mods}")).unwrap()
    }
    #[test]
    fn reconstructed_items_and_coverage() {
        let samples: Value =
            serde_json::from_str(include_str!("../data/stone/fixtures.json")).unwrap();
        for (i, entry) in samples.as_array().unwrap().iter().enumerate() {
            let item = parse(entry["text"].as_str().unwrap()).unwrap();
            assert_eq!(item.total, entry["total"].as_i64().unwrap() as i32);
            assert_eq!(item.rating, [6.1, 7.3, 2.1, 8.][i]);
        }
        for rule in RULES.iter() {
            let a = stone(&rule.example);
            let b = stone(&format!("{}\n{}", rule.example, rule.example));
            assert_eq!(a.mods.len(), 1, "{}", rule.id);
            assert_eq!(a.mods[0].rule.id, rule.id);
            assert_eq!(a.rating, b.rating);
            let q = query(&a, 1, 100);
            let entries = q["query"]["stats"][0]["filters"].as_array().unwrap();
            if let Some(id) = &rule.trade {
                assert_eq!(entries[0]["id"], *id);
                assert_eq!(
                    !entries[0]["value"].as_object().unwrap().is_empty(),
                    rule.example.contains('%')
                );
            } else {
                assert!(entries.is_empty());
            }
        }
    }
    #[test]
    fn crit_rolls_use_separate_caps_and_trade_stats() {
        let bonus = stone("Monsters have +60% Critical Damage Bonus");
        let expected = 0.60 * 1.2 * (0.45 + 0.55 * 0.60);
        assert!((bonus.penalty - expected).abs() < 1e-10);
        assert_eq!(bonus.mods[0].rolls, [None, Some(60)]);
        assert_eq!(
            query(&bonus, 1, 100)["query"]["stats"][0]["filters"][0]["id"],
            "explicit.stat_57326096"
        );
        for join in ["\n", " and "] {
            let pair = stone(&format!(
                "Monsters have 90% increased Critical Hit Chance{join}60% increased Monster Critical Damage Bonus"
            ));
            assert_eq!(pair.mods[0].rolls, [Some(90), Some(60)]);
            assert_eq!(pair.penalty, bonus.penalty);
        }
    }
    #[test]
    fn rejects_conflicts_and_irrelevant_or_hidden_items() {
        for bad in [
            "Unidentified",
            "Unidentified (Tier 3)",
            "22% more Monster Life\nUnidentified (Tier 3)",
            "Item Level: 80",
            "item level: 80",
            "Rarity: Normal",
            "Rarity: Magic",
            "Item Rarity: +35%",
            "٢٢% more Monster Life",
            "22% more Monster Life\n16% more Monster Life",
            "Monsters have +24% Critical Damage Bonus\nMonsters have +25% Critical Damage Bonus",
            BASE,
        ] {
            assert!(parse(&format!("{BASE}{bad}")).is_none(), "{bad}");
        }
        for bad in [
            "Gloves",
            "Item Class: Gloves\nRarity: Normal\nWaystone (Tier 15)\nItem Level: 80",
            "Waystone (Tier ١)\nPack Size: +1%",
            "Waystone (Tier 17)\nPack Size: +1%",
        ] {
            assert!(parse(bad).is_none());
        }
        assert_eq!(stone("Item Rarity: +30%").total, 90);
        assert_eq!(
            parse("Item Class: Waystones\nRarity: Normal\nWaystone (Tier 15)\nItem Level: 80")
                .unwrap()
                .total,
            0
        );
        assert_eq!(parse("Rarity: Magic\nShattering Waystone (Tier 2) of Flames\nMonster Rarity: +19%\nMonster Effectiveness: +15%").unwrap().total,34);
    }
    #[test]
    fn clipboard_markers_do_not_hide_status_or_change_rolls() {
        let item = stone("2\u{200b}2% more Monster Life\n\u{200b}Corrupted");
        assert!(item.corrupt);
        assert_eq!(item.mods[0].rolls[0], Some(22));
        assert_eq!(item.rating, stone("22% more Monster Life").rating);
        assert!(parse(&format!("{BASE}\u{200b}Unidentified")).is_none());
        assert!(parse(&format!("{BASE}\0Corrupted")).is_none());
    }
    #[test]
    fn trade_modes_cover_all_tiers_and_steps() {
        let mut a=stone("Corrupted\nPlayers are periodically Cursed with Temporal Chains\n22% more Monster Life\nMonsters have +24% Critical Damage Bonus\nMonsters have 234% increased Critical Hit Chance");
        for tier in 1..=16 {
            a.tier = tier;
            for mode in 0..=2 {
                let url = trade(&a, "Hardcore League", mode, 100);
                assert!(url.starts_with(
                    "https://www.pathofexile.com/trade2/search/poe2/Hardcore%20League?q=%7B"
                ));
                assert!(!url.contains([' ', '"', '{', '}']));
                let req = query(&a, mode, 100);
                let q = &req["query"];
                assert_eq!(req["sort"]["price"], "asc");
                assert_eq!(q["status"]["option"], "securable");
                assert_eq!(
                    q["filters"]["misc_filters"]["filters"]["identified"]["option"],
                    "true"
                );
                assert_eq!(
                    q["filters"]["misc_filters"]["filters"]["corrupted"]["option"],
                    "true"
                );
                let map = &q["filters"]["map_filters"]["filters"];
                assert_eq!(map["map_tier"], json!({"min":tier,"max":tier}));
                assert_eq!(
                    map.as_object().unwrap().len(),
                    if mode == 2 { 1 } else { 5 }
                );
                assert_eq!(q["stats"][0]["type"] == "count", mode == 0);
                assert_eq!(req.to_string().contains("57326096"), mode == 1);
            }
        }
        assert!(trade(&a, "../league", 0, 100).is_empty());
        assert!(trade(&a, "", 0, 100).is_empty());
        let b=stone("22(20-24)% more Monster Life\nPlayers have 38(40-36)% less Recovery Rate of Life and Energy Shield\n−8(−4–−8)% maximum Player Resistances");
        for pct in (0..=125).step_by(5) {
            let q = query(&b, 1, pct);
            let stats = q["query"]["stats"][0]["filters"].as_array().unwrap();
            for (id, n) in [("95249895", 22), ("4181072906", -38), ("3376488707", -8)] {
                let entry = stats
                    .iter()
                    .find(|s| s["id"].as_str().unwrap().ends_with(id))
                    .unwrap();
                if pct == 0 {
                    assert_eq!(entry["value"], json!({}));
                } else {
                    assert_eq!(
                        entry["value"][if n > 0 { "min" } else { "max" }],
                        limit(n, pct)
                    );
                }
            }
        }
        assert_eq!((limit(-38, 80), limit(22, 80), limit(-1, 5)), (-30, 17, -1));
    }
    #[test]
    fn special_affixes_are_not_explicit_filters() {
        for prefix in [
            "24% more Monster Life (desecrated)",
            "{ Desecrated Prefix Modifier }\n24% more Monster Life",
            "{ Implicit Modifier }\n24% more Monster Life",
        ] {
            let item = stone(&format!(
                "{prefix}\n{{ Prefix Modifier }}\nMonsters deal 12% of Damage as Extra Fire"
            ));
            let data = query(&item, 1, 100).to_string();
            assert!(!data.contains("95249895") && data.contains("92381065"));
            assert_eq!(item.mods.len(), 2);
            assert_eq!(rows_with_league(&item, 80, "Standard").len(), 2);
        }
    }
    #[test]
    fn pending_minimum_preview_matches_copy_input_before_and_after_commit() {
        let mut app = crate::App::new(true);
        app.mins = [29, 23, 16, 16, 15];
        app.corrupt = 1;
        let old = app.stash().unwrap();
        app.editor = Some(crate::Editor {
            field: crate::Field::Min(0),
            text: "30".into(),
            initial: false,
        });
        let shown = preview(&app).unwrap();
        assert_eq!(app.mins[0], 29);
        assert_eq!(shown, old.replacen("(29|", "(", 1));
        assert_eq!(shown.encode_utf16().count() + 3, old.encode_utf16().count());

        app.avoid = vec![0, 1, 3, 6];
        assert!(app.stash().is_err());
        let at_limit = preview(&app).unwrap();
        assert_eq!(at_limit.encode_utf16().count(), 250);
        assert!(app.commit());
        assert_eq!(app.stash().unwrap(), at_limit);
        assert_eq!(preview(&app).unwrap(), at_limit);

        app.editor = Some(crate::Editor {
            field: crate::Field::Min(0),
            text: "30.5".into(),
            initial: false,
        });
        assert!(preview(&app).is_err());
        assert!(!app.commit());
        assert_eq!(preview(&app).unwrap(), at_limit);
    }
    #[test]
    fn over_limit_drafts_never_copy_a_different_filter() {
        for (i, max) in [(0, 999), (1, 999), (2, 999), (3, 999), (4, 16)] {
            assert_eq!(minimum(i, &max.to_string()), Ok(max));
            assert_eq!(minimum(i, ""), Ok(0));
            let mut app = crate::App::new(true);
            app.mins[i] = 10;
            let original = app.stash().unwrap();
            app.editor = Some(crate::Editor {
                field: crate::Field::Min(i),
                text: (max + 1).to_string(),
                initial: false,
            });
            assert!(preview(&app).is_err());
            assert!(!app.commit());
            assert_eq!(app.mins[i], 10);
            assert_eq!(app.stash().unwrap(), original);
        }
    }
    #[test]
    fn stash_boundary_and_all_integer_thresholds() {
        assert_eq!(exclusions().len(), 10);
        assert_eq!(
            stash([30, 23, 16, 16], 15, 1, &[0, 1, 3, 6]).unwrap().len(),
            250
        );
        assert!(stash([30, 23, 16, 16], 15, 1, &[0, 3, 4, 6])
            .unwrap_err()
            .contains("251 / 250"));
        assert_eq!(stash([0; 4], 0, 1, &[]).unwrap(), "\"!corrupted\"");
        assert_eq!(stash([0; 4], 0, 2, &[]).unwrap(), "\"corrupted\"");
        let numbers: Vec<_> = (0..=1000).map(|n| n.to_string()).collect();
        for min in 1..=999 {
            let re = Regex::new(&format!("(?-u)^{}$", floor(min))).unwrap();
            for (n, text) in numbers.iter().enumerate() {
                assert_eq!(re.is_match(text), n >= min as usize, "{min} vs {n}");
            }
        }
    }
}
