//! Offline English item parser and Path of Exile 2 trade query builder.
//! No clipboard text, account data, or free-form query fragments are forwarded.
//! See data/trade/README.md for the bundled dictionaries and their provenance.
use regex::Regex;
use serde_json::{json, Value};
use std::{collections::HashMap, sync::LazyLock};

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub base: String,
    pub rarity: String,
    pub level: i32,
    pub corrupted: bool,
    pub identified: bool,
    pub rows: Vec<Row>,
    pub exact_base: bool,
    pub category: &'static str,
    pub(crate) class: &'static str,
    twice: bool,
    mirrored: bool,
    sanctified: bool,
    tier: Option<u8>,
}

impl Item {
    pub(super) fn state_label(&self) -> &'static str {
        if !self.identified {
            "Unidentified"
        } else if self.twice {
            "Twice corrupted"
        } else if self.corrupted {
            "Corrupted"
        } else if self.mirrored {
            "Mirrored"
        } else if self.sanctified {
            "Sanctified"
        } else {
            "Uncorrupted"
        }
    }
}
fn gem_class(class: &str) -> bool {
    matches!(
        class,
        "Active Skill Gem" | "MetaSkillGem" | "Support Skill Gem" | "UncutSkillGem"
    )
}

impl Item {
    pub fn is_gem(&self) -> bool {
        self.rarity == "Gem" || gem_class(self.class)
    }

    /// The original roll text is immutable while the UI edits the two bounds.
    /// Named support variants can have neither field in the copied tooltip.
    pub fn gem_exact(&self, pct: i32) -> bool {
        self.is_gem()
            && self.rows.iter().all(|row| {
                if matches!(row.target, Target::Property(_, "gem_sockets")) {
                    // The parser applies a minimum only for three or more sockets.
                    return number(&row.value).is_some_and(|original| {
                        original < 3.0
                            || (row.enabled
                                && row.effective(pct).0.is_some_and(|min| min >= original))
                    });
                }
                if !matches!(row.target, Target::Property(_, "gem_level" | "quality")) {
                    return true;
                }
                row.enabled
                    && number(row.value.trim_end_matches('%'))
                        .is_some_and(|v| row.effective(pct) == (Some(v), Some(v)))
            })
    }

    // Runes can be copied with Normal rarity. Their descriptions list effects
    // on several possible host items, none of which are rolls on the rune.
    fn supply(&self) -> bool {
        !self.is_gem()
            && (matches!(self.rarity.as_str(), "Currency" | "Stackable Currency")
                || matches!(self.class, "SoulCore" | "Currency"))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Target {
    Property(&'static str, &'static str),
    Stat(Vec<String>),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub enabled: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub manual: bool,
    pub numeric: bool,
    target: Target,
    suggested: Option<f64>,
    units: f64,
    bounds: Option<(f64, f64)>,
}

impl Row {
    // Scale from the unmodified suggestion every time. Manual edits, properties,
    // fixed options, negative or inverted rolls and upper limits are excluded.
    pub fn effective(&self, pct: i32) -> (Option<f64>, Option<f64>) {
        if self.enabled && !self.manual && self.max.is_none() && pct != 100 {
            if let Some(n) = self.suggested.filter(|n| self.min == Some(*n)) {
                let scaled = ((n * self.units).round() * pct.clamp(50, 125) as f64 / 100.0)
                    .floor()
                    .max(1.0)
                    / self.units;
                let min = self.bounds.map_or(scaled, |(lo, hi)| scaled.clamp(lo, hi));
                return (Some(min), None);
            }
        }
        (self.min, self.max)
    }

    fn property(
        group: &'static str,
        key: &'static str,
        label: &str,
        value: f64,
        enabled: bool,
    ) -> Self {
        Self {
            label: label.to_owned(),
            value: value.to_string(),
            enabled,
            min: Some(value),
            max: None,
            manual: false,
            numeric: true,
            target: Target::Property(group, key),
            suggested: None,
            units: 1.0,
            bounds: None,
        }
    }
}

#[derive(Copy, Clone, Default)]
struct Base {
    name: &'static str,
    class: &'static str,
    category: &'static str,
    tag: &'static str,
}
#[derive(Default)]
struct Bases {
    items: HashMap<&'static str, Base>,
    // None marks a name shared by multiple bases. Never guess a base
    // just because its record happened to be last in the dictionary.
    uniques: HashMap<&'static str, Option<&'static str>>,
}
static BASES: LazyLock<Bases> = LazyLock::new(|| {
    let mut data = Bases::default();
    for line in include_str!("../data/trade/items.tsv").lines() {
        let mut p = line.split('\t');
        let name = p.next().unwrap();
        let namespace = p.next().unwrap();
        let class = p.next().unwrap();
        let category = p.next().unwrap();
        let tag = p.next().unwrap();
        let canonical = p.next().filter(|s| !s.is_empty()).unwrap_or(name);
        if namespace == "UNIQUE" {
            // A unique can have distinct display and English reference names.
            // Apply the same ambiguity check to both spellings.
            for title in [name, canonical].into_iter().filter(|s| !s.is_empty()) {
                data.uniques
                    .entry(title)
                    .and_modify(|old| {
                        if *old != Some(class) {
                            *old = None;
                        }
                    })
                    .or_insert(Some(class));
            }
        } else {
            // A number of marketable map fragments share their name with
            // quest-only records. Retain the trade category for comparisons.
            if data.items.get(name).is_some_and(|old| {
                (!old.category.is_empty(), !old.tag.is_empty())
                    > (!category.is_empty(), !tag.is_empty())
            }) {
                continue;
            }
            data.items.insert(
                name,
                Base {
                    name: canonical,
                    class,
                    category,
                    tag,
                },
            );
        }
    }
    data
});

#[derive(Copy, Clone)]
struct Rule {
    kind: &'static str,
    id: &'static str,
    better: i8,
    flags: u8,
    value: &'static str,
    selector: &'static str,
}
const NEGATED: u8 = 1;
const INVERTED: u8 = 2;
const OPTION: u8 = 4;
const MERGED: u8 = 8;
const DECIMAL: u8 = 16;
static STATS: LazyLock<HashMap<&'static str, Vec<Rule>>> = LazyLock::new(|| {
    let mut map = HashMap::<_, Vec<_>>::new();
    for line in include_str!("../data/trade/stats.tsv").lines() {
        let mut p = line.split('\t');
        let pattern = p.next().unwrap();
        map.entry(pattern).or_default().push(Rule {
            kind: p.next().unwrap(),
            id: p.next().unwrap(),
            better: p.next().unwrap().parse().unwrap(),
            flags: p.next().unwrap().parse().unwrap(),
            value: p.next().unwrap(),
            selector: p.next().unwrap(),
        });
    }
    map
});

impl Rule {
    fn matches(&self, item: &Item) -> bool {
        match self.selector {
            "" => true,
            "ARMOUR" => item.category.starts_with("armour.") && item.category != "armour.quiver",
            "WEAPON" => item.category.starts_with("weapon."),
            t if t.starts_with('=') => item.name == t[1..],
            t => t == item.class || t == item.rarity || t == item.base,
        }
    }
    fn trade_id(&self) -> String {
        if self.flags & OPTION != 0 && !self.value.is_empty() {
            format!("{}|{}", self.id, self.value)
        } else {
            self.id.to_owned()
        }
    }
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"([+-]?[0-9]+(?:\.[0-9]+)?)(?:\(([+-]?[0-9]+(?:\.[0-9]+)?)(?:-([+-]?[0-9]+(?:\.[0-9]+)?))?\))?"
).unwrap()
});
static STONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bWaystone \(Tier ([0-9]{1,2})\)").unwrap());
static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[(?:[^\[\]\|]+\|)?([^\[\]\|]+)\]").unwrap());
static DISPLAY_TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?[A-Za-z][^<>\r\n]{0,128}>").unwrap());

// Keep notes out of both trade filters and model-derived properties. A folded
// condition belongs to its roll even when its combined wording is unknown.
pub(crate) fn tooltip_body(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev = "";
    let mut prefix = false;
    let mut lines = text.lines().map(str::trim).filter(|s| !s.is_empty());
    while let Some(line) = lines.next() {
        let low = line.to_ascii_lowercase();
        if low.starts_with("note:") || low.starts_with("~price") || low.starts_with("~b/o") {
            // A note must not hide a second item in a mixed clipboard.
            if lines.any(|s| s.starts_with("Item Class:") || s.starts_with("Rarity:")) {
                return String::new();
            }
            break;
        }
        let condition = crate::swap::conditional(&low);
        let lead = condition && line.ends_with([',', ':']);
        let tail = condition && !line.contains([',', ':']);
        if !prev.is_empty() {
            let bound = |s: &str| s == "--------" || s.starts_with(['{', '(']);
            let wrap = !bound(prev)
                && !bound(line)
                && (prefix
                    || (tail && !prev.contains(':') && prev.chars().any(|c| c.is_ascii_digit())));
            out.push(if wrap { ' ' } else { '\n' });
        }
        out.push_str(line);
        prefix = lead;
        prev = line;
    }
    out
}

/// Keep visible key terms, strip inline tags, and reserve newlines and
/// tabs for the native listing layout. Never render incoming markup.
pub(crate) fn display_text(text: &str) -> String {
    let shown = LINK.replace_all(text, "$1");
    DISPLAY_TAG
        .replace_all(&shown, "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn number(s: &str) -> Option<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && x.abs() <= 100_000_000.0)
}

fn resolve(pattern: &str, kind: &str, item: &Item) -> Option<(Rule, Vec<String>)> {
    let hits = STATS.get(pattern)?;
    let pick = |k: &str| {
        hits.iter()
            .filter(|x| x.kind == k && x.matches(item))
            .max_by_key(|x| (x.selector == item.base, !x.selector.is_empty()))
            .copied()
    };
    let original = pick(kind)?;
    // PoE2 trade2 indexes fractured and desecrated mods inside their matching
    // explicit stat filter (verified live: zero items match fractured/desecrated
    // without also matching explicit). Prefer explicit when the same stat hash
    // exists so searches don't miss regular items; keep the domain-specific ID
    // only for exclusive modifiers with no explicit counterpart.
    let (target_kind, rule) = if matches!(kind, "fractured" | "desecrated") {
        let hash = original.id.split_once('.').map(|(_, h)| h);
        hits.iter()
            .filter(|x| {
                x.kind == "explicit"
                    && x.matches(item)
                    && x.id.split_once('.').map(|(_, h)| h) == hash
            })
            .max_by_key(|x| (x.selector == item.base, !x.selector.is_empty()))
            .copied()
            .map_or((kind, original), |exp| ("explicit", exp))
    } else {
        (kind, original)
    };
    let mut ids = vec![rule.trade_id()];
    if rule.flags & MERGED != 0 || target_kind == "skill" {
        for hit in hits.iter().filter(|x| {
            x.kind == target_kind
                && x.matches(item)
                && (x.flags & MERGED != 0
                    || (target_kind == "skill" && x.selector == rule.selector))
        }) {
            let id = hit.trade_id();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    Some((rule, ids))
}

#[derive(Clone, Copy, Debug)]
struct Roll {
    n: f64,
    bounds: Option<(f64, f64)>,
}
fn average(rolls: &[Roll]) -> Option<Roll> {
    if rolls.len() != 2 && rolls.len() != 4 {
        return rolls.first().copied();
    }
    let divisor = rolls.len() as f64;
    let n = rolls.iter().map(|x| x.n).sum::<f64>() / divisor;
    let bounds = rolls.iter().all(|r| r.bounds.is_some()).then(|| {
        let (a, b) = rolls
            .iter()
            .filter_map(|x| x.bounds)
            .fold((0.0, 0.0), |(a, b), (c, d)| (a + c, b + d));
        (a / divisor, b / divisor)
    });
    Some(Roll { n, bounds })
}

// A number in the text may be part of the affix description. Match literal
// numbers first, then replace at most four variable values with placeholders.
fn match_stat(
    line: &str,
    kind: &str,
    item: &Item,
) -> Option<(Rule, Vec<String>, Option<Roll>, String)> {
    let lower = line.to_lowercase();
    let captures: Vec<_> = NUMBER.captures_iter(&lower).take(5).collect();
    let n = captures.len();
    if n > 4 {
        return None;
    }
    for changed in 0..=n {
        for mask in 0..(1usize << n) {
            if mask.count_ones() as usize != changed {
                continue;
            }
            let mut vals = Vec::new();
            let mut pattern = String::with_capacity(line.len());
            let mut sign = None;
            let mut last = 0;
            for (i, cap) in captures.iter().enumerate() {
                let m = cap.get(0)?;
                pattern.push_str(&lower[last..m.start()]);
                if mask & (1 << i) != 0 {
                    if let Some(c @ ('+' | '-')) = cap[1].chars().next() {
                        sign = Some((pattern.len(), c));
                    }
                    pattern.push('#');
                    let n = number(&cap[1])?;
                    let mut bounds = None;
                    if let Some(start) = cap.get(2) {
                        let a = number(start.as_str())?;
                        let b = cap.get(3).and_then(|s| number(s.as_str())).unwrap_or(a);
                        bounds = Some((a.min(b).min(n), a.max(b).max(n)));
                    }
                    vals.push(Roll { n, bounds });
                } else {
                    pattern.push_str(&cap[1]);
                }
                last = m.end();
            }
            pattern.push_str(&lower[last..]);
            // The dictionary has a small set of *literal* +# and -#
            // templates. Match those before interpreting an ordinary
            // signed roll. Their rule supplies any trade-side negation.
            if let (Some((at, c)), [v]) = (sign, vals.as_slice()) {
                pattern.insert(at, c);
                if let Some((rule, ids)) = resolve(&pattern, kind, item) {
                    let roll = Roll {
                        n: v.n.abs(),
                        bounds: v
                            .bounds
                            .map(|(a, b)| (a.abs().min(b.abs()), a.abs().max(b.abs()))),
                    };
                    return Some((rule, ids, Some(roll), pattern));
                }
                pattern.remove(at);
            }
            if let Some((rule, ids)) = resolve(&pattern, kind, item) {
                let roll = average(&vals).or_else(|| {
                    if rule.flags & OPTION != 0 {
                        return None;
                    }
                    number(rule.value).map(|n| Roll {
                        n,
                        bounds: Some((n, n)),
                    })
                });
                return Some((rule, ids, roll, pattern));
            }
        }
    }
    None
}

#[derive(Default)]
struct Totals {
    life: f64,
    strength: f64,
    elemental: f64,
}
impl Totals {
    fn add(&mut self, pattern: &str, n: f64) {
        match pattern {
            "# to maximum life" => self.life += n,
            "# to strength"
            | "# to all attributes"
            | "# to strength and intelligence"
            | "# to intelligence and strength"
            | "# to strength and dexterity"
            | "# to dexterity and strength" => self.strength += n,
            "#% to fire resistance" | "#% to cold resistance" | "#% to lightning resistance" => {
                self.elemental += n
            }
            "#% to fire and chaos resistances"
            | "#% to cold and chaos resistances"
            | "#% to lightning and chaos resistances" => self.elemental += n,
            "#% to all elemental resistances" | "#% to all resistances" => {
                self.elemental += 3.0 * n
            }
            "#% to fire and cold resistances"
            | "#% to cold and fire resistances"
            | "#% to fire and lightning resistances"
            | "#% to lightning and fire resistances"
            | "#% to cold and lightning resistances"
            | "#% to lightning and cold resistances" => self.elemental += 2.0 * n,
            _ => {}
        }
    }
    fn rows(self, item: &mut Item) {
        if !matches!(item.rarity.as_str(), "Rare" | "Magic")
            || item.tier.is_some()
            || !item.identified
        {
            return;
        }
        for (id, label, value) in [
            (
                "pseudo.pseudo_total_life",
                "Total maximum Life",
                self.life + 2.0 * self.strength,
            ),
            (
                "pseudo.pseudo_total_elemental_resistance",
                "Total elemental resistance",
                self.elemental,
            ),
        ] {
            if value <= 0.0 {
                continue;
            }
            let min = (value * 0.9).floor().max(1.0);
            item.rows.insert(
                0,
                Row {
                    label: label.to_string(),
                    value: value.to_string(),
                    enabled: true,
                    min: Some(min),
                    max: None,
                    numeric: true,
                    manual: false,
                    units: 1.0,
                    bounds: None,
                    suggested: Some(min),
                    target: Target::Stat(vec![id.to_string()]),
                },
            );
        }
    }
}

fn affix(text: &str, kind: &str, item: &Item, totals: &mut Totals) -> Option<Row> {
    let (rule, ids, roll, pattern) = match_stat(text, kind, item)?;
    let unique = item.rarity == "Unique";
    let initial = matches!(
        pattern.as_str(),
        "# to spirit" | "#% increased movement speed" | "#% to chaos resistance"
    ) || pattern.starts_with("# to level of all ")
        || (kind == "skill" && matches!(item.class, "Wand" | "Staff"));
    let label = if kind == "explicit" {
        text.to_owned()
    } else {
        format!("{text} ({kind})")
    };
    let mut row = Row {
        label,
        value: String::new(),
        enabled: initial && item.identified && !unique && item.tier.is_none(),
        min: None,
        max: None,
        manual: false,
        numeric: roll.is_some(),
        suggested: None,
        units: 1.0,
        bounds: None,
        target: Target::Stat(ids),
    };
    if let Some(roll) = roll {
        let inverted = rule.flags & INVERTED != 0;
        let negated = rule.flags & NEGATED != 0;
        let sign = if negated != inverted { -1.0 } else { 1.0 };
        let n = roll.n * sign;
        totals.add(&pattern, n);
        row.value = roll.n.to_string();
        let decimal = n.fract() != 0.0 || rule.flags & DECIMAL != 0;
        row.units = if !decimal || n.abs() >= 10.0 {
            1.0
        } else if n.abs() < 2.3 {
            100.0
        } else {
            10.0
        };
        let fixed = kind == "skill" || roll.bounds.is_some_and(|(a, b)| a == b);
        let max_only = n < 0.0 || ((rule.better < 0) != inverted);
        if rule.better == 0 {
            row.min = Some(n);
            row.max = Some(n);
        } else if max_only {
            row.max = Some(n);
        } else {
            let min = if item.tier.is_some()
                || fixed
                || n <= 0.0
                || inverted
                || negated
                || rule.flags & OPTION != 0
                // A one-level downgrade on an amulet or wand can change
                // the price substantially. Keep the copied tier by default.
                || pattern.starts_with("# to level of all ")
            {
                n
            } else if unique {
                if let Some((lo, hi)) = roll.bounds {
                    row.bounds = Some((lo, hi));
                    if n >= hi {
                        n
                    } else {
                        (((n - 0.1 * (hi - lo)) * row.units).floor() / row.units).max(lo)
                    }
                } else {
                    n
                }
            } else {
                let lo = roll.bounds.map_or(0.0, |(a, _)| a);
                ((n * row.units * 0.9 + 1e-8).floor().max(1.0) / row.units)
                    .max(lo)
                    .min(n)
            };
            row.min = Some(min);
            if !fixed
                && !negated
                && !inverted
                && !pattern.contains("-#")
                && min > 0.0
                && rule.flags & OPTION == 0
                && !matches!(
                    pattern.as_str(),
                    "# uses remaining"
                        | "# charm slot"
                        | "# charm slots"
                        | "has # charm slot"
                        | "has # charm slots"
                )
            {
                row.suggested = Some(min);
            }
        }
    }
    Some(row)
}

fn canonical(name: &str, magic: bool) -> Base {
    let name = name.strip_prefix("Superior ").unwrap_or(name);
    if let Some(base) = BASES.items.get(name) {
        return *base;
    }
    // Magic prefix and suffix names surround the canonical base. Longest
    // whole-word match keeps a parent base from shadowing an advanced one.
    if magic {
        let mut best = Base::default();
        for (key, base) in &BASES.items {
            // Relics have no category filter, but their base type is searchable.
            if key.len() <= best.name.len() || (base.category.is_empty() && base.class != "Relic") {
                continue;
            }
            if let Some((prefix, suffix)) = name.split_once(key) {
                if (prefix.is_empty() || prefix.ends_with(' '))
                    && (suffix.is_empty() || suffix.starts_with(" of "))
                {
                    best = *base;
                }
            }
        }
        best
    } else {
        Base::default()
    }
}

fn kind_of(header: &str) -> &'static str {
    let lower = header.to_lowercase();
    for kind in [
        "implicit",
        "fractured",
        "desecrated",
        "enchant",
        "crafted",
        "rune",
        "sanctum",
        "mutated",
        "veiled",
    ] {
        if lower.split_whitespace().any(|s| s == kind) {
            return kind;
        }
    }
    "explicit"
}

fn strip_kind<'a>(text: &'a str, fallback: &'static str) -> (&'a str, &'static str) {
    for kind in [
        "implicit",
        "fractured",
        "desecrated",
        "enchant",
        "crafted",
        "rune",
        "sanctum",
        "mutated",
        "veiled",
        "explicit",
    ] {
        if let Some((line, tail)) = text.rsplit_once(" (") {
            if tail.strip_suffix(')') == Some(kind) {
                return (line, kind);
            }
        }
    }
    (text, fallback)
}

fn gem_level_row(raw: &str) -> Result<Row, &'static str> {
    // Only the leading level is the gem's own tier. A following "(Max)"
    // or other tooltip annotation never supplies a missing number.
    let level = raw
        .split_once('(')
        .map_or(raw, |(value, _)| value)
        .trim()
        .parse::<u8>()
        .ok()
        .filter(|n| (1..=100).contains(n))
        .ok_or("Invalid gem level.")?;
    let mut row = Row::property("misc_filters", "gem_level", "Level", f64::from(level), true);
    row.max = row.min;
    Ok(row)
}

fn prop(text: &str, item: &Item) -> Option<Row> {
    let (label, raw) = text.split_once(": ")?;
    const EQUIP: &str = "equipment_filters";
    const MAP: &str = "map_filters";
    const MISC: &str = "misc_filters";
    const TYPE: &str = "type_filters";
    let gem = item.is_gem();
    if (gem && !matches!(label, "Quality" | "Sockets")) || (item.supply() && label != "Area Level")
    {
        return None;
    }
    let normal = item.rarity == "Normal";
    if label == "Sockets" {
        let sockets: Vec<_> = raw
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .collect();
        if gem {
            if !(1..=6).contains(&sockets.len()) || sockets.iter().any(|c| !c.is_ascii_uppercase())
            {
                return None;
            }
            return Some(Row::property(
                MISC,
                "gem_sockets",
                label,
                sockets.len() as f64,
                sockets.len() >= 3,
            ));
        }
        let n = sockets.iter().filter(|s| **s == 'S').count();
        if n == 0 || n > 6 {
            return None;
        }
        let normal_limit = if matches!(
            item.class,
            "Body Armour"
                | "Two Hand Axe"
                | "Two Hand Sword"
                | "Two Hand Mace"
                | "Crossbow"
                | "Bow"
                | "Warstaff"
                | "Staff"
                | "Talisman"
                | "TrapTool"
        ) {
            2
        } else {
            1
        };
        let selected =
            item.identified && item.rarity != "Unique" && (n > normal_limit || item.corrupted);
        return Some(Row::property(
            EQUIP,
            "rune_sockets",
            label,
            n as f64,
            selected,
        ));
    }
    let (group, key, enabled) = match label {
        "Item Level" => (TYPE, "ilvl", normal && item.level > 0),
        "Armour" => (EQUIP, "ar", false),
        "Energy Shield" => (EQUIP, "es", false),
        "Evasion Rating" | "Evasion" => (EQUIP, "ev", false),
        "Runic Ward" => (EQUIP, "ward", false),
        "Block chance" | "Block Chance" | "Chance to Block" => (EQUIP, "block", false),
        "Attacks per Second" => (EQUIP, "aps", false),
        "Critical Hit Chance" | "Critical Strike Chance" => (EQUIP, "crit", false),
        "Reload Time" => (EQUIP, "reload_time", false),
        "Spirit" => (EQUIP, "spirit", false),
        "Quality" => (TYPE, "quality", false),
        "Area Level" => (MISC, "area_level", true),
        "Revives Available" => (MAP, "map_revives", false),
        "Pack Size" | "Monster Pack Size" => (MAP, "map_packsize", false),
        "Monster Rarity" | "Rare Monsters" => (MAP, "map_rare_monsters", false),
        "Monster Effectiveness" | "Magic Monsters" => (MAP, "map_magic_monsters", false),
        "Item Rarity" => (MAP, "map_iir", false),
        "Waystone Drop Chance" => (MAP, "map_bonus", false),
        "Gold Find" | "Gold" => (MAP, "map_gold", false),
        _ => return None,
    };
    if group == MAP && item.tier.is_none() {
        return None;
    }
    // Read one complete scalar. A grouped 3 075 must not become 3, and a
    // decimal comma or a damaged group must not silently turn into 3075.
    static SCALAR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r"^([+-]?(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]{1,3}(?: [0-9]{3})+|[0-9]+)(?:\.[0-9]+)?)(?:%|s)?(?:\s*\([^()]*\))*$"
    ).unwrap()
    });
    let scalar = SCALAR.captures(raw.trim())?;
    let value = number(&scalar[1].replace([',', ' '], ""))?;
    let mut row = Row::property(group, key, label, value, enabled);
    if gem && key == "quality" {
        // Exact defaults stay editable through the existing MIN/MAX controls.
        row.enabled = true;
        row.max = row.min;
    } else if key == "quality" && item.class == "Charm" && value >= 10.0 {
        row.enabled = true;
    }
    if key == "reload_time" {
        row.max = row.min.take();
    }
    if raw.contains('%') {
        row.value.push('%');
    }
    Some(row)
}

fn comparable_properties(item: &mut Item) {
    if !item.identified || !matches!(item.rarity.as_str(), "Magic" | "Rare") || item.tier.is_some()
    {
        return;
    }
    let defences = item
        .rows
        .iter()
        .filter(|r| {
            matches!(
                r.target,
                Target::Property("equipment_filters", "ar" | "ev" | "es")
            )
        })
        .count();
    for row in &mut item.rows {
        let single_defence = defences == 1
            && matches!(
                row.target,
                Target::Property("equipment_filters", "ar" | "ev" | "es")
            );
        if single_defence || matches!(row.target, Target::Property("equipment_filters", "spirit")) {
            row.enabled = true;
            row.min = row.min.map(|n| (n * 0.9 + 1e-8).floor().max(1.0));
        }
    }
    // An unconstrained category can put unrelated bases at the top of the
    // listing. Start on the exact base if no comparable filter was inferred.
    if item.class == "Charm" || !item.rows.iter().any(|r| r.enabled) {
        item.exact_base = true;
    }
}

fn weapon_rows(item: &mut Item, text: &str) {
    let Some(w) = crate::weapon::parse(text) else {
        return;
    };
    // The trade site's combined threshold includes physical and elemental only.
    let trade_dps = w.physical + w.elemental;
    if trade_dps <= 0.0 {
        return;
    }
    let comparable = item.identified && matches!(item.rarity.as_str(), "Rare" | "Magic");
    let physical_weapon = matches!(
        item.class,
        "One Hand Axe"
            | "Two Hand Axe"
            | "One Hand Sword"
            | "Two Hand Sword"
            | "One Hand Mace"
            | "Two Hand Mace"
            | "Bow"
            | "Warstaff"
            | "Crossbow"
            | "Spear"
            | "Flail"
            | "TrapTool"
    );
    for (label, key, value, enabled) in [
        (
            "Physical DPS",
            "pdps",
            w.physical,
            physical_weapon && w.physical >= 0.67 * trade_dps,
        ),
        (
            "Elemental DPS",
            "edps",
            w.elemental,
            w.elemental >= 0.15 * trade_dps,
        ),
        (
            "Physical + elemental DPS",
            "dps",
            trade_dps,
            w.elemental > 0.0,
        ),
    ] {
        if value <= 0.0 || (key == "dps" && (w.elemental == 0.0 || w.physical == 0.0)) {
            continue;
        }
        let mut row = Row::property(
            "equipment_filters",
            key,
            label,
            value,
            enabled && comparable,
        );
        row.value = format!("{value:.2}");
        row.min = Some((value * 0.9 + 1e-8).floor().max(1.0));
        item.rows.insert(0, row);
    }
}

fn push_row(item: &mut Item, row: Row) -> Result<(), String> {
    if let Some(existing) = item.rows.iter_mut().find(|old| old.target == row.target) {
        // Some exports contain both generations of Waystone properties.
        // One trade key can hold a single constraint. Prefer the current
        // property over its legacy counterpart, regardless of line order.
        match (existing.label.as_str(), row.label.as_str()) {
            ("Rare Monsters", "Monster Rarity") | ("Magic Monsters", "Monster Effectiveness") => {
                *existing = row;
                return Ok(());
            }
            ("Monster Rarity", "Rare Monsters") | ("Monster Effectiveness", "Magic Monsters") => {
                return Ok(());
            }
            _ => {}
        }
        if existing.value != row.value {
            if matches!(row.target, Target::Property(..)) {
                return Err(format!("Conflicting values for {}.", row.label));
            }
            // Repeated affixes with different magnitudes should not silently
            // turn into several contradictory mandatory trade clauses.
            existing.enabled = false;
            existing.label.push_str(" (repeated)");
        }
    } else {
        item.rows.push(row);
    }
    Ok(())
}

// Both the display title and the base can reach a trade query verbatim.
// A clipped tooltip can put an ID, property or modifier in either position.
// Allow exact dictionary exceptions such as Zarokh's Reliquary Key: Temporalis.
fn item_heading(name: &str) -> bool {
    let plain = name.strip_prefix("Superior ").unwrap_or(name);
    if BASES.items.contains_key(plain) || BASES.uniques.contains_key(name) {
        return true;
    }
    !matches!(
        name,
        "Unidentified"
            | "Corrupted"
            | "Twice Corrupted"
            | "Double Corrupted"
            | "Sanctified"
            | "Mirrored"
            | "Split"
    ) && !name.starts_with("Unidentified (Tier ")
        && name.chars().any(char::is_alphabetic)
        && name.chars().all(|c| {
            c.is_alphanumeric()
                || matches!(
                    c,
                    ' ' | '\'' | '’' | '-' | '—' | ',' | '.' | '(' | ')' | '&'
                )
        })
}

pub fn parse(text: &str) -> Result<Item, String> {
    if text.len() > 128 * 1024 || text.contains('\0') {
        return Err("Item text is too large or invalid.".into());
    }
    let clean = text
        .trim()
        .trim_start_matches('\u{feff}')
        .replace('\u{200b}', "")
        .replace(['−', '–'], "-")
        .replace(['\u{a0}', '\u{202f}'], " ");
    let clean = tooltip_body(&clean);
    let lines: Vec<_> = clean.lines().collect();
    if lines.len() < 2 || lines.len() > 512 || lines.iter().any(|s| s.len() > 2048) {
        return Err("Expected one copied Path of Exile 2 item.".into());
    }
    let start = usize::from(lines[0].starts_with("Item Class: "));
    let rarity = lines[start].strip_prefix("Rarity: ").unwrap_or("");
    if !matches!(
        rarity,
        "Normal"
            | "Magic"
            | "Rare"
            | "Unique"
            | "Currency"
            | "Gem"
            | "Divination Card"
            | "Stackable Currency"
    ) {
        return Err("Copy an English item from Path of Exile 2.".into());
    }
    if lines[start + 1..]
        .iter()
        .any(|s| s.starts_with("Item Class: ") || s.starts_with("Rarity: "))
    {
        return Err("Copy one item at a time.".into());
    }
    // The game can place the usability warning in a separate section
    // between rarity and the item's actual name.
    let mut heading = start + 1;
    if lines.get(heading).is_some_and(|s| {
        s.trim_end_matches('.') == "You cannot use this item. Its stats will be ignored"
    }) {
        heading += 1;
        if lines.get(heading) == Some(&"--------") {
            heading += 1;
        }
    }
    let end = lines[heading..]
        .iter()
        .position(|s| *s == "--------")
        .map(|index| index + heading)
        .unwrap_or(lines.len());
    if end <= heading {
        return Err("Missing item name.".into());
    }
    let title = lines[heading];
    let names = &lines[heading..end];
    // Compact gem copies can have Level: and Quality: before the first rule.
    // Validate only the fields used as names, leaving those rows to the gem parser.
    let paired = names.len() > 1 && matches!(rarity, "Unique" | "Rare");
    if title.len() > 200
        || names.len() > 4
        || names.iter().any(|n| n.len() > 240)
        || !item_heading(title)
        || (paired && !item_heading(names[1]))
    {
        return Err("Unrecognized item heading.".into());
    }
    let identified = !lines
        .iter()
        .any(|s| *s == "Unidentified" || s.starts_with("Unidentified (Tier "));
    let unique = rarity == "Unique";
    let mut base_name = if paired {
        names[1]
    } else if unique && identified {
        BASES
            .uniques
            .get(title)
            .copied()
            .flatten()
            .ok_or("Missing the unique item's base type.")?
    } else {
        title
    };
    // The trade site accepts a gem type and a separate level constraint.
    // Exchange dictionaries can also identify a tier by a title suffix.
    // Keep named support variants such as "Bleed III" fully intact.
    let mut gem_level = None;
    if let Some((stem, suffix)) = base_name.rsplit_once(" (Level ") {
        if rarity == "Gem" || gem_class(canonical(stem, false).class) {
            gem_level = Some(gem_level_row(
                suffix.strip_suffix(')').ok_or("Invalid gem level.")?,
            )?);
            base_name = stem;
        }
    }
    let tier = if let Some(cap) = STONE.captures(base_name) {
        let n = cap[1]
            .parse::<u8>()
            .ok()
            .filter(|n| (1..=16).contains(n))
            .ok_or("Invalid Waystone tier.")?;
        base_name = cap.get(0).unwrap().as_str();
        Some(n)
    } else {
        None
    };
    let info = canonical(base_name, rarity == "Magic");
    let base = if !info.name.is_empty() {
        info.name
    } else {
        base_name
    };
    let level = lines
        .iter()
        .find_map(|s| s.strip_prefix("Item Level: "))
        .map(|s| {
            s.parse::<i32>()
                .ok()
                .filter(|x| (1..=100).contains(x))
                .ok_or("Invalid item level.")
        })
        .transpose()?
        .unwrap_or(0);
    let twice = lines.contains(&"Twice Corrupted") || lines.contains(&"Double Corrupted");
    let mut item = Item {
        name: title.to_owned(),
        base: base.to_owned(),
        rarity: rarity.into(),
        level,
        corrupted: twice || lines.contains(&"Corrupted"),
        twice,
        identified,
        rows: vec![],
        exact_base: !identified || !matches!(rarity, "Magic" | "Rare") || info.category.is_empty(),
        class: match (info.class, lines[0]) {
            ("", "Item Class: Runes" | "Item Class: Soul Cores" | "Item Class: Socketable") => {
                "SoulCore"
            }
            ("", "Item Class: Stackable Currency") => "Currency",
            ("", "Item Class: Skill Gems" | "Item Class: Spirit Gems") => "Active Skill Gem",
            ("", "Item Class: Support Gems") => "Support Skill Gem",
            ("", "Item Class: Uncut Skill Gems" | "Item Class: Uncut Gems") => "UncutSkillGem",
            _ => info.class,
        },
        category: info.category,
        mirrored: lines.contains(&"Mirrored"),
        sanctified: lines.contains(&"Sanctified"),
        tier,
    };
    if let Some(row) = gem_level {
        item.rows.push(row);
    }
    let mut section = "explicit";
    let mut requirements = false;
    let mut totals = Totals::default();
    let mut i = if item.is_gem() { heading + 1 } else { end };
    while i < lines.len() {
        let raw = lines[i];
        i += 1;
        if raw == "--------" {
            section = "explicit";
            requirements = false;
            continue;
        }
        if raw == "Requirements:" || raw == "Requires:" {
            requirements = true;
            continue;
        }
        if requirements {
            continue;
        }
        if raw.starts_with('{') && raw.ends_with('}') {
            section = kind_of(raw);
            continue;
        }
        if raw.starts_with('(') || raw.starts_with("Note: ") || raw.starts_with("Requires: ") {
            continue;
        }
        if item.is_gem() {
            if let Some(value) = raw
                .strip_prefix("Level:")
                .or_else(|| raw.strip_prefix("Gem Level:"))
            {
                push_row(&mut item, gem_level_row(value)?)?;
                continue;
            }
        }
        if let Some(row) = prop(raw, &item) {
            push_row(&mut item, row)?;
            continue;
        }
        if item.is_gem() && (raw.starts_with("Quality:") || raw.starts_with("Sockets:")) {
            return Err("Invalid gem quality or sockets.".into());
        }
        if item.is_gem()
            || item.supply()
            || !matches!(rarity, "Normal" | "Magic" | "Rare" | "Unique")
        {
            continue;
        }
        let mut joined_raw = raw.to_owned();
        for joins in 0..3 {
            let trimmed = joined_raw
                .strip_suffix(" — Unscalable Value")
                .unwrap_or(&joined_raw);
            let (text_part, eff_kind) = strip_kind(
                trimmed,
                if trimmed.starts_with("Grants Skill: Level ") {
                    "skill"
                } else {
                    section
                },
            );
            // The tooltip presents relic rolls as ordinary affixes. Trade
            // indexes them in the Sanctum domain, including shared stat IDs.
            let eff_kind = if item.class == "Relic" && eff_kind == "explicit" {
                "sanctum"
            } else {
                eff_kind
            };
            if !identified && eff_kind != "implicit" {
                break;
            }
            let normalized = LINK
                .replace_all(text_part, "$1")
                .replace("()", "")
                .replace("(...)", "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if let Some(row) = affix(&normalized, eff_kind, &item, &mut totals) {
                push_row(&mut item, row)?;
                i += joins;
                break;
            }
            if i + joins >= lines.len() {
                break;
            }
            let extra = lines[i + joins];
            if extra == "--------" || extra.starts_with('{') || extra.starts_with('(') {
                break;
            }
            joined_raw.push(' ');
            joined_raw.push_str(extra);
        }
        if item.rows.len() > 100 {
            return Err("Too many item filters.".into());
        }
    }
    if item.class == "UncutSkillGem"
        && !item
            .rows
            .iter()
            .any(|r| matches!(r.target, Target::Property(_, "gem_level")))
    {
        return Err("Copy the uncut gem with its level to compare the same tier.".into());
    }
    if item.is_gem() || item.supply() {
        item.exact_base = true;
        return Ok(item);
    }
    totals.rows(&mut item);
    weapon_rows(&mut item, &clean);
    comparable_properties(&mut item);
    // Keep item level and other opt-in properties behind useful selected stats.
    item.rows
        .sort_by_key(|r| (!r.enabled, matches!(r.target, Target::Property(..))));
    Ok(item)
}

fn numeric(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() <= i64::MAX as f64 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

pub fn query(item: &Item, listing: &str, currency: &str, collapse: bool, pct: i32) -> Value {
    let listing = match listing {
        "any" | "securable" | "available" | "online" => listing,
        _ => "securable",
    };
    let mut result = json!({
        "query":{"status":{"option":listing},"stats":[{"type":"and","filters":[]}],"filters":{}},
        "sort":{"price":"asc"}
    });
    let q = &mut result["query"];
    let mut filters = json!({});
    let mut groups = vec![];
    let mut required = vec![];
    let unique = item.rarity == "Unique";
    if unique && item.identified {
        q["name"] = json!(item.name);
    } else if unique {
        filters["type_filters"]["filters"]["rarity"]["option"] = json!("unique");
    }
    if item.exact_base || item.category.is_empty() || unique {
        q["type"] = json!(item.base);
    } else {
        filters["type_filters"]["filters"]["category"]["option"] = json!(item.category);
    }
    let equipment = !item.is_gem() && !item.supply();
    if equipment && matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare") {
        let rarity = if item.rarity == "Normal" {
            "normal"
        } else if item.rarity == "Magic" && item.exact_base {
            "magic"
        } else {
            "nonunique"
        };
        filters["type_filters"]["filters"]["rarity"]["option"] = json!(rarity);
    }
    if let Some(tier) = item.tier {
        filters["map_filters"]["filters"]["map_tier"] = json!({"min":tier,"max":tier});
    }
    if !item.identified {
        filters["misc_filters"]["filters"]["identified"]["option"] = json!("false");
    }
    if (equipment && matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare" | "Unique"))
        || (item.is_gem() && item.class != "UncutSkillGem")
    {
        let misc = &mut filters["misc_filters"]["filters"];
        misc["corrupted"]["option"] = json!(item.corrupted.to_string());
        if item.corrupted && item.tier.is_none() {
            misc["twice_corrupted"]["option"] = json!(item.twice.to_string());
        }
        if item.mirrored || (!unique && equipment) {
            misc["mirrored"]["option"] = json!(item.mirrored.to_string());
        }
        if item.sanctified || (!unique && equipment) {
            misc["sanctified"]["option"] = json!(item.sanctified.to_string());
        }
    }
    if !currency.is_empty() && currency != "any" {
        filters["trade_filters"]["filters"]["price"]["option"] = json!(currency);
    }
    if collapse {
        filters["trade_filters"]["filters"]["collapse"]["option"] = json!("true");
    }
    for row in item.rows.iter().filter(|r| r.enabled) {
        let mut value = json!({});
        let (min, max) = row.effective(pct);
        if let Some(n) = min.filter(|x| x.is_finite()) {
            value["min"] = numeric(n);
        }
        if let Some(n) = max.filter(|x| x.is_finite()) {
            value["max"] = numeric(n);
        }
        match &row.target {
            Target::Property(group, key) => {
                if value != json!({}) {
                    filters[*group]["filters"][*key] = value;
                }
            }
            Target::Stat(ids) => {
                let entries = ids.iter().map(|id| json!({"id":id,"value":value}));
                if ids.len() == 1 {
                    required.extend(entries);
                } else {
                    groups.push(json!({"type":"count","value":{"min":1},"filters":entries.collect::<Vec<_>>()}));
                }
            }
        }
    }
    groups.insert(0, json!({"type":"and","filters":required}));
    q["filters"] = filters;
    q["stats"] = Value::Array(groups);
    result
}

pub(crate) fn encode(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut s = String::with_capacity(text.len());
    for c in text.bytes() {
        if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'.' | b'_' | b'~') {
            s.push(c as char);
        } else {
            s.push('%');
            s.push(HEX[(c >> 4) as usize] as char);
            s.push(HEX[(c & 15) as usize] as char);
        }
    }
    s
}
pub fn url(query: &Value, league: &str) -> String {
    format!(
        "https://www.pathofexile.com/trade2/search/poe2/{}?q={}",
        encode(league),
        encode(&query.to_string())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const RARE:&str="Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n{ Implicit Modifier }\n+12(10-15) to Dexterity\n--------\n{ Prefix Modifier \"Lady\" (Tier: 1) }\n+32(30-33) to Spirit\n{ Prefix Modifier \"Incanter's\" (Tier: 1) }\n+1 to Level of all Melee Skills\n{ Suffix Modifier \"of the Volcano\" (Tier: 3) }\n+32(30-35)% to Fire Resistance";
    const UNIQUE:&str="Item Class: Belts\nRarity: Unique\nHeadhunter\nHeavy Belt\n--------\nItem Level: 82\n--------\n{ Unique Modifier — Life }\n+41(40-60) to maximum Life";
    const UNID:&str="Item Class: Belts\nRarity: Unique\nHeavy Belt\n--------\nItem Level: 82\n--------\nUnidentified";
    fn request(item: &Item) -> Value {
        query(item, "securable", "", true, 100)
    }
    fn enabled(input: &str) -> Item {
        let mut item = parse(input).unwrap();
        for row in &mut item.rows {
            row.enabled = true;
        }
        item
    }
    fn find<'a>(q: &'a Value, id: &str) -> &'a Value {
        &q["query"]["stats"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["filters"].as_array().unwrap())
            .find(|f| f["id"] == id)
            .unwrap_or_else(|| panic!("Missing {id} in {q}"))["value"]
    }
    #[test]
    fn data_coverage() {
        assert_eq!(
            include_str!("../data/trade/items.tsv").lines().count(),
            4535
        );
        assert_eq!(STATS.values().map(Vec::len).sum::<usize>(), 11895);
        assert_eq!(BASES.items["Jade Amulet"].category, "accessory.amulet");
        assert_eq!(BASES.uniques["Headhunter"], Some("Heavy Belt"));
        assert_eq!(
            BASES.items["Greater Exalted Orb"].tag,
            "greater-exalted-orb"
        );
    }
    #[test]
    fn query_matrix() {
        for (text, mode) in [(RARE, 0), (UNIQUE, 1), (UNID, 2)] {
            for status in ["securable", "available", "online", "any"] {
                for currency in ["", "exalted_divine"] {
                    for collapse in [false, true] {
                        for corrupt in [false, true] {
                            let raw = format!(
                                "{text}{}",
                                if corrupt { "\n--------\nCorrupted" } else { "" }
                            );
                            let item = parse(&raw).unwrap();
                            let q = query(&item, status, currency, collapse, 100);
                            let fields = &q["query"]["filters"];
                            assert_eq!(q["query"]["status"]["option"], status);
                            assert_eq!(q["sort"]["price"], "asc");
                            assert_eq!(
                                fields["misc_filters"]["filters"]["corrupted"]["option"],
                                corrupt.to_string()
                            );
                            if !currency.is_empty() {
                                assert_eq!(
                                    fields["trade_filters"]["filters"]["price"]["option"],
                                    currency
                                );
                            } else {
                                assert!(fields["trade_filters"]["filters"]["price"].is_null());
                            }
                            assert_eq!(
                                fields["trade_filters"]["filters"]["collapse"]["option"] == "true",
                                collapse
                            );
                            if mode == 0 {
                                assert_eq!(
                                    fields["type_filters"]["filters"]["category"]["option"],
                                    "accessory.amulet"
                                );
                                assert_eq!(
                                    fields["type_filters"]["filters"]["rarity"]["option"],
                                    "nonunique"
                                );
                                assert!(
                                    q["query"]["name"].is_null() && q["query"]["type"].is_null()
                                );
                                assert_eq!(find(&q, "explicit.stat_3981240776")["min"], 30);
                                assert_eq!(find(&q, "explicit.stat_9187492")["min"], 1);
                            } else {
                                assert_eq!(q["query"]["type"], "Heavy Belt");
                                assert!(q["query"]["stats"][0]["filters"]
                                    .as_array()
                                    .unwrap()
                                    .is_empty());
                                if mode == 1 {
                                    assert_eq!(q["query"]["name"], "Headhunter");
                                } else {
                                    assert!(q["query"]["name"].is_null());
                                    assert_eq!(
                                        fields["misc_filters"]["filters"]["identified"]["option"],
                                        "false"
                                    );
                                    assert_eq!(
                                        fields["type_filters"]["filters"]["rarity"]["option"],
                                        "unique"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn metadata_is_never_an_item_name_or_trade_type() {
        for invalid in [
            "Unique ID: private-1234",
            "Item Level: 82",
            "Account: Example",
            "https://example.invalid/path",
            "private@example.invalid",
            "{ Prefix Modifier }",
            "~private",
            "Unidentified (Tier 3)",
            "+30% to Fire Resistance",
            "Hidden\ttext",
        ] {
            for input in [
                format!("Rarity: Normal\n{invalid}"),
                format!("Rarity: Unique\n{invalid}\nHeavy Belt\n--------\nItem Level: 82"),
                format!("Rarity: Unique\nHeadhunter\n{invalid}"),
                format!("Rarity: Rare\nVortex Scarab\n{invalid}"),
            ] {
                let err = parse(&input).unwrap_err();
                assert!(!err.contains(invalid), "{input}");
            }
        }
    }

    #[test]
    fn dictionary_punctuation_and_compact_gem_headers_stay_usable() {
        for name in BASES.items.keys().chain(BASES.uniques.keys()) {
            assert!(item_heading(name), "{name}");
        }
        for name in [
            "Zarokh's Reliquary Key: Against the Darkness",
            "Zarokh's Reliquary Key: Temporalis",
        ] {
            let item = parse(&format!("Rarity: Normal\n{name}")).unwrap();
            assert_eq!(request(&item)["query"]["type"], name);
        }
        let item = parse("Rarity: Gem\nArc\nLevel: 19\nQuality: +8%").unwrap();
        assert_eq!(item.base, "Arc");
        assert_eq!(item.rows.len(), 2);
        let item = parse("Rarity: Rare\nOisín's Mark\nNew Type of Boots").unwrap();
        assert_eq!(item.base, "New Type of Boots");
    }
    #[test]
    fn jade_exact_implicit_and_no_private_text() {
        let input = format!("{RARE}\n--------\nNote: ~b/o 7 divine");
        let mut item = enabled(&input);
        item.exact_base = true;
        let q = request(&item);
        assert_eq!(q["query"]["type"], "Jade Amulet");
        assert_eq!(
            q["query"]["filters"]["type_filters"]["filters"]["ilvl"]["min"],
            82
        );
        assert_eq!(find(&q, "implicit.stat_3261801346")["min"], 10);
        assert_eq!(find(&q, "explicit.stat_3372524247")["min"], 30);
        assert!(!q.to_string().contains("Vortex") && !q.to_string().contains("~b/o"));
    }
    #[test]
    fn slider_protects_manual_and_disabled_rows() {
        let mut item = parse(RARE).unwrap();
        let row = item
            .rows
            .iter_mut()
            .find(|r| r.label.contains("Spirit"))
            .unwrap();
        for n in (50..=125).step_by(5) {
            assert_eq!(row.effective(n), (Some((30 * n / 100) as f64), None));
            assert_eq!(row.min, Some(30.0));
        }
        row.enabled = false;
        assert_eq!(row.effective(50), (Some(30.0), None));
        row.enabled = true;
        row.min = Some(17.0);
        assert_eq!(row.effective(125), (Some(17.0), None));
        row.min = Some(30.0);
        row.manual = true;
        assert_eq!(row.effective(125), (Some(30.0), None));
        row.manual = false;
        row.max = Some(33.0);
        assert_eq!(row.effective(50), (Some(30.0), Some(33.0)));
        row.enabled = false;
        assert!(!request(&item)
            .to_string()
            .contains("explicit.stat_3981240776"));
        let unique = enabled(UNIQUE);
        let life = unique
            .rows
            .iter()
            .find(|r| r.label.contains("Life"))
            .unwrap();
        assert_eq!(life.effective(50).0, Some(40.0));
        assert_eq!(life.effective(125).0, Some(50.0));
    }
    #[test]
    fn waystone_map_properties_and_bounds() {
        let fixtures: Value =
            serde_json::from_str(include_str!("../data/stone/fixtures.json")).unwrap();
        for record in fixtures.as_array().unwrap() {
            let item = enabled(record["text"].as_str().unwrap());
            let req = request(&item);
            let tier = item.tier.unwrap();
            assert_eq!(
                req["query"]["filters"]["map_filters"]["filters"]["map_tier"],
                json!({"min":tier,"max":tier})
            );
        }
        let mut item = enabled(&[fixtures[0]["text"].as_str().unwrap(), "\nGold: +50%"].concat());
        for row in &mut item.rows {
            if let Target::Property("map_filters", _) = row.target {
                row.max = Some(100.0);
            }
        }
        let req = request(&item);
        let range = &req["query"]["filters"]["map_filters"]["filters"];
        for (key, min) in [
            ("map_revives", 0),
            ("map_packsize", 16),
            ("map_bonus", 95),
            ("map_iir", 30),
            ("map_rare_monsters", 23),
            ("map_magic_monsters", 16),
            ("map_gold", 50),
        ] {
            assert_eq!(range[key], json!({"min":min,"max":100}));
        }
        assert_eq!(find(&req, "explicit.stat_95249895")["min"], 22);
        assert_eq!(find(&req, "explicit.stat_2753083623")["min"], 234);
        let input = fixtures[1]["text"].as_str().unwrap();
        let mut item = enabled(input);
        let req = query(&item, "securable", "", false, 50);
        assert_eq!(find(&req, "explicit.stat_4181072906")["max"], -39);
        item.rows
            .iter_mut()
            .find(|r| r.label == "Item Rarity")
            .unwrap()
            .min = None;
        assert!(request(&item)["query"]["filters"]["map_filters"]["filters"]["map_iir"].is_null());
    }
    #[test]
    fn old_and_current_map_lines_and_gem_requirements() {
        for lines in [
            "Magic Monsters: +30%\nRare Monsters: +71%\nMonster Rarity: +32%\nMonster Effectiveness: +45%",
            "Monster Rarity: +32%\nMonster Effectiveness: +45%\nRare Monsters: +71%\nMagic Monsters: +30%",
        ] {
            let raw = format!("Item Class: Waystones\nRarity: Rare\nBlasted Control\nWaystone (Tier 16)\n--------\n{lines}");
            let q = request(&enabled(&raw));
            let range = &q["query"]["filters"]["map_filters"]["filters"];
            assert_eq!(range["map_rare_monsters"]["min"], 32);
            assert_eq!(range["map_magic_monsters"]["min"], 45);
        }
        let gem = parse("Item Class: Skill Gems\nRarity: Gem\nArc\n--------\nLevel: 19\n--------\nRequirements:\nLevel: 72\nInt: 120").unwrap();
        assert_eq!(
            request(&gem)["query"]["filters"]["misc_filters"]["filters"]["gem_level"]["min"],
            19
        );
    }
    #[test]
    fn options_and_signed_limits() {
        let item=enabled("Item Class: Waystones\nRarity: Rare\nDark Reach\nWaystone (Tier 15)\n--------\n−8(−4–−8)% maximum Player Resistances\nPlayers have 38(40-36)% less Recovery Rate of Life and Energy Shield\nPlayers are periodically Cursed with Temporal Chains\n22% more Monster Life (desecrated)");
        let req = query(&item, "securable", "", true, 125);
        assert_eq!(find(&req, "explicit.stat_3376488707")["max"], -8);
        assert_eq!(find(&req, "explicit.stat_4181072906")["max"], -38);
        assert_eq!(find(&req, "explicit.stat_1629357380"), &json!({}));
        assert_eq!(find(&req, "explicit.stat_95249895")["min"], 27);
        assert!(!req.to_string().contains("desecrated.stat_95249895"));
        assert!(item.rows.iter().any(|r| r.label.ends_with("(desecrated)")));
        let item=enabled("Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nAllocates Void (enchant)\n--------\n+2 to Level of all Arc Skills\n14(15-10)% reduced Charm Charges used (implicit)\n+16 to Dexterity (fractured)");
        let req = query(&item, "securable", "", false, 125);
        assert_eq!(find(&req, "enchant.stat_2954116742|3492"), &json!({}));
        assert_eq!(find(&req, "explicit.stat_448592698|98")["min"], 2);
        assert_eq!(find(&req, "implicit.stat_1570770415")["min"], 14);
        assert_eq!(find(&req, "explicit.stat_3261801346")["min"], 17);
        assert!(!req.to_string().contains("fractured.stat_3261801346"));
        assert!(item.rows.iter().any(|r| r.label.ends_with("(fractured)")));
    }
    #[test]
    fn stable_extra_data() {
        let magic=parse("Item Class: Amulets\nRarity: Magic\nFine Jade Amulet of Flames\n--------\n+22 to maximum Life\n+11 to Strength\n+20% to all Elemental Resistances").unwrap();
        assert_eq!(magic.base, "Jade Amulet");
        let req = request(&magic);
        assert_eq!(find(&req, "pseudo.pseudo_total_life")["min"], 39);
        assert_eq!(
            find(&req, "pseudo.pseudo_total_elemental_resistance")["min"],
            54
        );
        let item=parse("Item Class: Stackable Currency\nRarity: Currency\nGreater Exalted Orb\n--------\nStack Size: 4/20").unwrap();
        assert_eq!(BASES.items[item.base.as_str()].tag, "greater-exalted-orb");
        assert_eq!(request(&item)["query"]["type"], "Greater Exalted Orb");
        let item =
            parse("Item Class: Skill Gems\nRarity: Gem\nArc\n--------\nLevel: 19\nQuality: +20%")
                .unwrap();
        let req = request(&item);
        assert_eq!(
            req["query"]["filters"]["misc_filters"]["filters"]["gem_level"]["min"],
            19
        );
    }
    #[test]
    fn dictionary_aliases_and_signed_placeholders() {
        for (title, base) in [("Brynabas", "Wide Belt"), ("The Immortan", "Raider Plate")] {
            let raw = format!("Rarity: Unique\n{title}\n--------\nItem Level: 82");
            let q = request(&parse(&raw).unwrap());
            assert_eq!(q["query"]["name"], title);
            assert_eq!(q["query"]["type"], base);
        }
        for title in ["Splinter of Lorrata", "Splinter of Loratta"] {
            assert!(parse(&format!("Rarity: Unique\n{title}")).is_err());
        }
        let ambiguous = "Rarity: Unique\nAb Aeterno\n--------\nItem Level: 82";
        assert!(parse(ambiguous).is_err());
        for base in ["Grand Cuisses", "Runemastered Grand Cuisses"] {
            let full = format!("Rarity: Unique\nAb Aeterno\n{base}");
            assert_eq!(request(&parse(&full).unwrap())["query"]["type"], base);
        }
        let fragment = parse("Rarity: Normal\nAn Audience with the King").unwrap();
        assert_eq!(fragment.category, "map.fragment");
        let tablet = enabled("Rarity: Rare\nGrim Watch\nOverseer Tablet\n--------\nMap contains 3 additional Essences");
        assert_eq!(
            find(&request(&tablet), "explicit.stat_2162684861")["min"],
            2
        );
        let signed = enabled("Rarity: Unique\nTest Belt\nHeavy Belt\n--------\nGrenade Skills have +2 Cooldown Uses\n-5% to all Elemental Resistances per Socket filled");
        assert_eq!(
            find(&request(&signed), "explicit.stat_2250681686")["min"],
            2
        );
        assert_eq!(
            find(&request(&signed), "explicit.stat_2593651571")["max"],
            -5
        );
        let caster = enabled(
            "Rarity: Unique\nByrnabas\nWide Belt\n--------\nGrants Skill: Level 18 Storm Caster",
        );
        let q = request(&caster);
        assert_eq!(q["query"]["stats"][1]["type"], "count");
        assert_eq!(q["query"]["stats"][1]["value"]["min"], 1);
        for id in [
            "skill.byrnabas_tornado_cold",
            "skill.byrnabas_tornado_lightning",
        ] {
            assert_eq!(find(&q, id)["min"], 18);
        }
    }
    #[test]
    fn magic_relics_use_the_exact_base_and_sanctum_stats() {
        for base in ["Amphora Relic", "Seal Relic", "Tapestry Relic"] {
            let raw = format!(
                "Item Class: Relics\nRarity: Magic\nStalwart {base} of Honour\n--------\n20% increased maximum Honour\n{{ Suffix Modifier }}\nMonsters have 10% increased Attack, Cast and Movement Speed"
            );
            let q = request(&enabled(&raw));
            assert_eq!(q["query"]["type"], base);
            assert_eq!(find(&q, "sanctum.stat_3970123360")["min"], 18);
            assert_eq!(find(&q, "sanctum.stat_3909654181")["min"], 9);
            assert!(!q.to_string().contains("explicit.stat_3909654181"));
        }
    }
    #[test]
    fn rune_and_currency_tiers_stay_exact_without_equipment_stats() {
        for (class, rarity, name) in [
            ("Runes", "Normal", "Lesser Iron Rune"),
            ("Runes", "Normal", "Iron Rune"),
            ("Socketable", "Currency", "Greater Iron Rune"),
            ("Runes", "Normal", "Perfect Iron Rune"),
            ("Soul Cores", "Normal", "Soul Core of Azcapa"),
            ("Stackable Currency", "Currency", "Exalted Orb"),
            ("Stackable Currency", "Currency", "Greater Exalted Orb"),
            ("Stackable Currency", "Currency", "Perfect Exalted Orb"),
        ] {
            let raw = format!("Item Class: {class}\nRarity: {rarity}\n{name}\n--------\nStack Size: 3/20\nItem Level: 75\n--------\n+20% to Fire Resistance\n+12 to maximum Life");
            let item = parse(&raw).unwrap();
            assert_eq!(item.base, name);
            assert!(item.rows.is_empty());
            assert!(!item.is_gem());
            let req = query(&item, "online", "", false, 50);
            assert_eq!(req["query"]["type"], name);
            assert_eq!(req["query"]["filters"], json!({}));
            assert_eq!(req["query"]["stats"][0]["filters"], json!([]));
        }
    }
    #[test]
    fn uncut_gems_use_plain_type_and_exact_level() {
        for (name, level) in [
            ("Uncut Skill Gem", 19),
            ("Uncut Spirit Gem", 12),
            ("Uncut Support Gem", 4),
        ] {
            for raw in [
                format!("Item Class: Uncut Skill Gems\nRarity: Currency\n{name}\n--------\nLevel: {level}"),
                format!("Rarity: Normal\n{name} (Level {level})"),
                format!("Rarity: Gem\n{name} (Level {level})\n--------\nGem Level: {level}\n--------\nRequirements:\nLevel: 70"),
            ] {
                let item = parse(&raw).unwrap();
                assert!(item.is_gem());
                assert_eq!(item.base, name);
                assert_eq!(item.rows.len(), 1);
                let req = query(&item, "online", "", false, 50);
                assert_eq!(req["query"]["type"], name);
                assert_eq!(req["query"]["filters"], json!({
                    "misc_filters":{"filters":{"gem_level":{"min":level,"max":level}}}
                }));
            }
        }
        for invalid in [
            "Rarity: Normal\nUncut Skill Gem",
            "Rarity: Gem\nUncut Spirit Gem (Level 0)",
            "Rarity: Currency\nUncut Skill Gem\n--------\nLevel: 0",
            "Rarity: Normal\nUncut Skill Gem (Level 18)\n--------\nLevel: 19",
            "Rarity: Gem\nUncut Support Gem\n--------\nRequirements:\nLevel: 21",
        ] {
            assert!(parse(invalid).is_err(), "{invalid}");
        }
    }
    #[test]
    fn invalid_explicit_gem_levels_never_broaden_the_search() {
        for shown in ["0", "101", "-1", "0.5", "unknown", "", "(Max)", "0 (Max)"] {
            let raw = format!("Rarity: Gem\nArc\n--------\nLevel: {shown}");
            assert_eq!(parse(&raw).unwrap_err(), "Invalid gem level.");
        }
        let raw = "Rarity: Gem\nArc\n--------\nLevel: 20\nQuality: +20%\nSockets: W W";
        let original = parse(raw).unwrap();
        assert!(original.gem_exact(50));
        assert!(parse("Rarity: Gem\nBleed III").unwrap().gem_exact(100));
        assert!(!parse("Rarity: Currency\nChaos Orb").unwrap().gem_exact(100));
        for label in ["Level", "Quality"] {
            let mut edited = original.clone();
            let i = edited.rows.iter().position(|r| r.label == label).unwrap();
            edited.rows[i].enabled = false;
            assert!(!edited.gem_exact(100));
            edited.rows[i].enabled = true;
            edited.rows[i].manual = true;
            edited.rows[i].min = Some(17.);
            assert!(!edited.gem_exact(125));
            edited.rows[i].max = Some(17.);
            assert!(!edited.gem_exact(125));
            edited.rows[i].min = Some(20.);
            edited.rows[i].max = Some(20.);
            assert!(edited.gem_exact(125));
        }
    }

    #[test]
    fn gem_comparison_preserves_the_original_socket_minimum() {
        for count in 2..=5 {
            let sockets = vec!["W"; count].join(" ");
            let raw =
                format!("Rarity: Gem\nArc\n--------\nLevel: 19\nQuality: +20%\nSockets: {sockets}");
            let mut item = parse(&raw).unwrap();
            let i = item.rows.iter().position(|r| r.label == "Sockets").unwrap();
            assert_eq!(item.rows[i].enabled, count >= 3);
            assert!(item.gem_exact(50));
            item.rows[i].enabled = false;
            assert_eq!(item.gem_exact(100), count < 3);
            item.rows[i].enabled = true;
            item.rows[i].manual = true;
            for min in [None, Some(count as f64 - 1.0)] {
                item.rows[i].min = min;
                assert_eq!(item.gem_exact(125), count < 3);
            }
            item.rows[i].min = Some(count as f64);
            assert!(item.gem_exact(100));
            item.rows[i].min = Some(count as f64 + 1.0);
            assert!(item.gem_exact(100));
        }
    }

    #[test]
    fn exact_cut_gem_properties_are_editable_and_ignore_required_level() {
        let raw = "Item Class: Skill Gems\nRarity: Gem\nSuperior Arc\n--------\nSpell, Lightning\nLevel: 19 (Max)\nQuality: +8% (augmented)\n--------\nRequirements:\nLevel: 72\nInt: 120\n--------\nSockets: W W W W\nCorrupted";
        let mut item = parse(raw).unwrap();
        assert_eq!(item.base, "Arc");
        assert!(item.is_gem());
        let req = query(&item, "securable", "", true, 125);
        assert_eq!(req["query"]["type"], "Arc");
        let filters = &req["query"]["filters"];
        let misc = &filters["misc_filters"]["filters"];
        assert_eq!(misc["corrupted"]["option"], "true");
        assert_eq!(misc["gem_level"], json!({"min":19,"max":19}));
        assert_eq!(misc["gem_sockets"], json!({"min":4}));
        assert_eq!(
            filters["type_filters"]["filters"]["quality"],
            json!({"min":8,"max":8})
        );
        for row in &mut item.rows {
            if row.label == "Level" {
                row.manual = true;
                row.min = Some(17.0);
                row.max = None;
            }
            if row.label == "Quality" {
                row.enabled = false;
            }
        }
        let req = query(&item, "securable", "", false, 50);
        let filters = &req["query"]["filters"];
        assert_eq!(
            filters["misc_filters"]["filters"]["gem_level"],
            json!({"min":17})
        );
        assert!(filters["type_filters"].is_null());
    }
    #[test]
    fn distinct_support_gem_variants_remain_distinct() {
        for name in ["Bleed II", "Bleed III", "Lifetap", "Cast on Critical"] {
            let item = parse(&format!(
                "Rarity: Gem\n{name}\n--------\nRequirements:\nLevel: 42"
            ))
            .unwrap();
            assert!(item.is_gem());
            assert_eq!(item.base, name);
            assert_eq!(request(&item)["query"]["type"], name);
            assert!(item.rows.is_empty());
        }
    }
    #[test]
    fn skill_gem_sockets_and_unusable_item_header() {
        let input = "Item Class: Skill Gems\nRarity: Gem\nArc\n--------\nLevel: 19\nQuality: +20%\n--------\nSockets: W W W W";
        let req = request(&parse(input).unwrap());
        let filters = &req["query"]["filters"];
        assert_eq!(filters["misc_filters"]["filters"]["gem_sockets"]["min"], 4);
        assert!(filters["equipment_filters"].is_null());
        assert_eq!(filters["type_filters"]["filters"]["quality"]["min"], 20);
        let bow = "Item Class: Bows\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 40-60\nAttacks per Second: 1.20";
        let item = parse(bow).unwrap();
        assert_eq!(item.base, "Rider Bow");
        assert_eq!(crate::weapon::parse(bow).unwrap().physical, 60.);
        assert_eq!(
            request(&item)["query"]["filters"]["equipment_filters"]["filters"]["pdps"]["min"],
            54
        );
    }
    #[test]
    fn grouped_properties_and_aliases_use_the_entire_displayed_number() {
        for sep in [",", " ", "\u{00a0}", "\u{202f}"] {
            let raw = format!(
                "Rarity: Rare\nAsh Carapace\nIron Cuirass\n--------\nArmour: 3{sep}075 (augmented)"
            );
            let req = request(&parse(&raw).unwrap());
            assert_eq!(
                req["query"]["filters"]["equipment_filters"]["filters"]["ar"]["min"],
                2767
            );
        }
        for invalid in ["1,5", "3 07", "1.2.3", "unknown (30)"] {
            let raw =
                format!("Rarity: Rare\nAsh Carapace\nIron Cuirass\n--------\nArmour: {invalid}");
            assert!(parse(&raw).unwrap().rows.is_empty(), "{invalid}");
        }
        let req = request(&enabled("Rarity: Rare\nGale Bane\nRider Bow\n--------\nCritical Strike Chance: 5.50%\nAttacks per Second: 1.2"));
        assert_eq!(
            req["query"]["filters"]["equipment_filters"]["filters"]["crit"]["min"],
            5.5
        );
    }

    #[test]
    fn conditional_and_chaos_pairs_only_count_permanent_elemental_totals() {
        for element in ["Fire", "Cold", "Lightning"] {
            let raw = format!("Rarity: Rare\nAsh Band\nGold Ring\n--------\n+14% to {element} and Chaos Resistances\n+20% to Fire Resistance\nwhile on Low Life\n--------\nWhile on Low Life,\n+30% to Cold Resistance");
            let req = request(&enabled(&raw));
            assert_eq!(
                find(&req, "pseudo.pseudo_total_elemental_resistance")["min"],
                12
            );
            assert_eq!(find(&req, "explicit.stat_38301299")["min"], 18);
            assert!(!req.to_string().contains("explicit.stat_3372524247"));
        }
    }

    #[test]
    fn invalid_explicit_gem_quality_or_sockets_never_disappear() {
        for value in [
            "Quality: unknown",
            "Quality: +1,5%",
            "Sockets: W W ?",
            "Sockets:",
        ] {
            let raw = format!("Rarity: Gem\nArc\n--------\nLevel: 19\n{value}");
            assert!(parse(&raw).is_err(), "{value}");
        }
    }

    #[test]
    fn typed_rare_thresholds_and_skill_levels() {
        let raw = "Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance";
        let rare = parse(raw).unwrap();
        let q = request(&rare);
        assert_eq!(find(&q, "explicit.stat_3981240776")["min"], 28);
        assert_eq!(find(&q, "pseudo.pseudo_total_life")["min"], 41);
        assert_eq!(
            find(&q, "pseudo.pseudo_total_elemental_resistance")["min"],
            21
        );
        assert_eq!(
            q["query"]["stats"][0]["filters"].as_array().unwrap().len(),
            3
        );
        assert_eq!(
            q["query"]["filters"]["type_filters"]["filters"]["category"]["option"],
            "accessory.amulet"
        );
        let extra = parse(&format!("{raw}\n+3 to Level of all Spell Skills")).unwrap();
        assert_eq!(find(&request(&extra), "explicit.stat_124131830")["min"], 3);
    }
    #[test]
    fn pure_defences_sockets_granted_skill_and_exact_fallback() {
        let raw = "Item Class: Body Armours\nRarity: Rare\nAsh Carapace\nIron Cuirass\n--------\nArmour: 3,075 (augmented)\nSockets: S S S\n--------\nItem Level: 78";
        let armour = request(&parse(raw).unwrap());
        let equipment = &armour["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(equipment["ar"]["min"], 2767);
        assert_eq!(equipment["rune_sockets"]["min"], 3);
        let wand = parse("Item Class: Wands\nRarity: Rare\nDoom Bite\nWithered Wand\n--------\nItem Level: 82\n--------\nGrants Skill: Level 20 Chaos Bolt").unwrap();
        assert_eq!(find(&request(&wand), "skill.chaosbolt")["min"], 20);
        let bare = parse("Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82").unwrap();
        assert_eq!(request(&bare)["query"]["type"], "Jade Amulet");
    }
    #[test]
    fn weapon_property_filters_use_displayed_damage_once() {
        let raw="Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nQuality: +20%\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nChaos Damage: 20-40\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\nAdds 5(1-5) to 82(62-89) Lightning Damage";
        let item = parse(raw).unwrap();
        let req = request(&item);
        let equipment = &req["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(equipment["dps"]["min"], 145);
        assert_eq!(equipment["edps"]["min"], 92);
        assert!(equipment["pdps"].is_null());
        let mut all = enabled(raw);
        all.rows
            .iter_mut()
            .find(|r| r.label == "Physical DPS")
            .unwrap()
            .max = Some(86.0);
        let req = query(&all, "securable", "", true, 50);
        let equipment = &req["query"]["filters"]["equipment_filters"]["filters"];
        assert_eq!(equipment["pdps"], json!({"min":52,"max":86}));
        assert_eq!(equipment["aps"]["min"], 1.2);
        assert_eq!(equipment["crit"]["min"], 5);
        assert!(equipment["cdps"].is_null());
        let unique = parse(&raw.replace("Rarity: Rare", "Rarity: Unique")).unwrap();
        assert!(request(&unique)["query"]["filters"]["equipment_filters"].is_null());
    }
    #[test]
    fn url_and_invalid_input() {
        let u = url(
            &json!({"name":"A & B + 25% # 币 / ?"}),
            "Conquerors of Wraeclast",
        );
        assert_eq!(u,"https://www.pathofexile.com/trade2/search/poe2/Conquerors%20of%20Wraeclast?q=%7B%22name%22%3A%22A%20%26%20B%20%2B%2025%25%20%23%20%E5%B8%81%20%2F%20%3F%22%7D");
        for bad in [
            "",
            "plain text",
            "Item Class: Rings\nRarity: Rare\n--------",
            "Rarity: Rare\nName\n--------\nItem Level: ٢٢",
            "Rarity: Normal\nWaystone (Tier 17)",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&format!("{RARE}\n{RARE}")).is_err());
        assert!(parse(&format!("{RARE}\nNote: ~price 3 chaos\n{UNIQUE}")).is_err());
        assert!(parse(&"x".repeat(131073)).is_err());
    }
}
