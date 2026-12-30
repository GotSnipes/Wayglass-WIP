//! Offline roll reference. The caller passes only the English clipboard text.
//! No screen, game files, accounts, or live queries are involved.
//!
//! data/trade/abyss.tsv uses published static item facts, © Grinding Gear Games.
//! Source https://repoe-fork.github.io/poe2/mods.json (2026-12-28 UTC snapshot)
//! SHA256 B543A47E497260C38B918EA5C409B4C17366CAB0D022EB7D57E278E1685E4AF7.
//! Filter: domain=desecrated. 470 entries minus two internal dummy map records
//! and two zero-value passive overrides. All 456 variable stats are retained.
//! Columns: id, scope, affix, name, mod level, positive base tag, displayed text.
//! Use visible stat values rather than internal units or the mod ID's wording.
//! A pipe separates hybrid lines. Zero-weight entries are reference only.
//! This is not a simulator of which options can appear, probabilities or tiers.
//! Cross-checks: https://poe2db.tw/us/Desecrated_Modifiers (incl. the jewel's
//! 3-6% minion area stat, missing from the RePoE display string),
//! https://poe2db.tw/us/Heart_of_the_Well and https://poe2db.tw/us/The_Genesis_Tree.
//! Distinct pools are kept separate, especially newly introduced Genesis mods.
use super::*;
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

const DATA: &str = include_str!("../data/trade/abyss.tsv");
const PAGE_ROWS: usize = 3;
const UNIQUE: [&str; 4] = [
    "Heart of the Well",
    "Undying Hate",
    "The Unborn Lich",
    "The Watcher in the Dark",
];

static NUMBERS: LazyLock<Regex> = LazyLock::new(|| {
    // 12(10-18), +15(9-15), -(8-5), -6(-8--5), decimal rolls and constants.
    Regex::new(r"([+-]?\d+(?:\.\d+)?)?([+-]?)\(\s*([+-]?\d+(?:\.\d+)?)\s*-\s*([+-]?\d+(?:\.\d+)?)\s*\)|([+-]?\d+(?:\.\d+)?)").unwrap()
});

#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    pub low: f64,
    pub high: f64,
    pub percent: bool,
}
impl Span {
    fn position(self, roll: f64) -> Option<f64> {
        if self.high <= self.low || roll < self.low || roll > self.high {
            return None;
        }
        Some((roll - self.low) / (self.high - self.low))
    }
    fn unit(self) -> &'static str {
        if self.percent {
            "%"
        } else {
            ""
        }
    }
    pub(super) fn label(self) -> String {
        let u = self.unit();
        if self.low == self.high {
            return format!("{}{u} fixed", self.low);
        }
        format!("{}–{}{u}", self.low, self.high)
    }
}

pub(super) struct Slot {
    pub actual: Option<f64>,
    pub span: Option<Span>,
}
pub(super) struct Line {
    pub key: String,
    pub slots: Vec<Slot>,
}
fn simple(s: &str) -> String {
    s.to_ascii_lowercase()
        .replace('’', "'")
        .replace(['—', '–', '−', '‐', '‑'], "-")
}
pub(super) fn line(s: &str) -> Line {
    let s = simple(s);
    let mut key = String::new();
    let mut slots = Vec::new();
    let mut start = 0;
    for captures in NUMBERS.captures_iter(&s) {
        let all = captures.get(0).unwrap();
        let number = |i| {
            captures
                .get(i)
                .and_then(|m| m.as_str().parse::<f64>().ok())
                .filter(|x| x.is_finite() && x.abs() <= 1e9)
        };
        let actual = number(1).or_else(|| number(5));
        let span = number(3).zip(number(4)).map(|(mut a, mut b)| {
            // Some clients put the minus sign only before the displayed value.
            if a >= 0.0
                && b >= 0.0
                && ((actual.is_none() && captures.get(2).is_some_and(|s| s.as_str() == "-"))
                    || actual.is_some_and(|x| x < 0.0))
            {
                a = -a;
                b = -b;
            }
            Span {
                low: a.min(b),
                high: a.max(b),
                percent: s[all.end()..].trim_start().starts_with('%'),
            }
        });
        key.push_str(&s[start..all.start()]);
        key.push('#');
        slots.push(Slot { actual, span });
        start = all.end();
    }
    key.push_str(&s[start..]);
    Line {
        key: key.split_whitespace().collect::<Vec<_>>().join(" "),
        slots,
    }
}

struct Record {
    scope: &'static str,
    side: &'static str,
    family: &'static str,
    level: &'static str,
    listed: bool,
    effect: &'static str,
    lines: Vec<Line>,
    search: String,
}
impl Record {
    fn parse(row: &'static str) -> Self {
        let [_, scope, side, family, level, tag, effect]: [&str; 7] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let lines = effect.split('|').map(line).collect();
        let group = match scope {
            "Heart of the Well" => "unique jewel diamond",
            "Undying Hate" => "unique timeless jewel",
            "The Watcher in the Dark" | "The Unborn Lich" => "unique staff",
            "Ruby, Sapphire, Emerald" => "jewel",
            "Waystone" => "map",
            _ if scope.starts_with("Genesis") => "breach",
            _ => "",
        };
        let search = simple(&format!("{scope} {side} {family} {effect} {group}"));
        Self {
            scope,
            side,
            family,
            level,
            listed: tag == "1",
            effect,
            lines,
            search,
        }
    }
    fn title(&self) -> String {
        if self.family.is_empty() {
            format!("{}  ·  {}", self.scope, self.side)
        } else {
            format!("{}  ·  {}  ·  {}", self.scope, self.side, self.family)
        }
    }
    fn ranges(&self) -> String {
        let labels = self
            .lines
            .iter()
            .flat_map(|l| &l.slots)
            .filter_map(|s| s.span.map(Span::label))
            .collect::<Vec<_>>();
        if labels.is_empty() {
            "Fixed effect".into()
        } else {
            format!("Range   {}", labels.join("   ·   "))
        }
    }
}

struct Catalog {
    records: Vec<Record>,
    index: HashMap<String, Vec<(usize, usize)>>,
}
static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut records: Vec<_> = DATA.lines().map(Record::parse).collect();
    // Group different ranges for the same wording, keeping Heart prefixes and
    // suffixes adjacent. Don't assume “high” implies a better gameplay outcome.
    records.sort_by(|a, b| {
        let group = |r: &Record| {
            if r.scope == "Heart of the Well" {
                0
            } else if r.listed {
                1
            } else {
                2
            }
        };
        (group(a), &a.lines[0].key, a.scope, a.side).cmp(&(
            group(b),
            &b.lines[0].key,
            b.scope,
            b.side,
        ))
    });
    let mut index = HashMap::new();
    for (i, record) in records.iter().enumerate() {
        for (j, l) in record.lines.iter().enumerate() {
            index
                .entry(l.key.clone())
                .or_insert_with(Vec::new)
                .push((i, j));
        }
    }
    Catalog { records, index }
});

struct Row {
    title: String,
    tag: String,
    body: String,
    detail: String,
    pos: Option<f64>,
    warning: bool,
}
impl Row {
    fn reference(r: &Record) -> Self {
        Self {
            title: r.title(),
            tag: if r.listed {
                format!("Mod level {}", r.level)
            } else {
                "Reference only".into()
            },
            body: r.effect.replace('|', "\n"),
            detail: r.ranges(),
            pos: None,
            warning: !r.listed,
        }
    }
    fn roll(title: String, tag: &str, body: &str, n: f64, span: Span) -> Self {
        let pos = span.position(n);
        let wording = if let Some(p) = pos {
            if n == span.low {
                "Minimum".into()
            } else if n == span.high {
                "Maximum".into()
            } else {
                format!("{:.1}% from low", 100.0 * p)
            }
        } else if n == span.low && n == span.high {
            "Fixed".into()
        } else {
            "Outside range".into()
        };
        let detail = format!("{n}{}   ·   {}   ·   {wording}", span.unit(), span.label());
        Self {
            title,
            tag: tag.to_string(),
            body: body.into(),
            detail,
            pos,
            warning: n < span.low || n > span.high,
        }
    }
}

fn canonical(s: &str) -> String {
    simple(s)
        .split_whitespace()
        .map(|v| match v {
            "cdr" => "cooldown",
            "jewels" => "jewel",
            "rings" => "ring",
            "amulets" => "amulet",
            "helms" | "helmet" | "helmets" => "helm",
            "maces" => "mace",
            "swords" => "sword",
            "minions" => "minion",
            "traps" => "trap",
            "bows" => "bow",
            "staves" => "staff",
            "armor" => "armour",
            "belts" => "belt",
            "wands" => "wand",
            "shields" => "shield",
            _ => v,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// Unusable equipment can have a warning and its own divider before the
// actual name. Do not search the body for names or base types.
fn item_header(text: &str) -> impl Iterator<Item = &str> + Clone {
    let mut warning = false;
    text.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(9)
        .filter(move |s| {
            if s.trim_end_matches('.') == "You cannot use this item. Its stats will be ignored" {
                warning = true;
                return false;
            }
            !(std::mem::take(&mut warning) && *s == "--------")
        })
        .take_while(|s| *s != "--------")
}

// Only use a named unique to narrow a pool when the item itself is known.
// Ordinary base tag restrictions, catalysts, quality and special crafts can
// change an apparent match. Plain lines always remain explicitly provisional.
fn item_scope(text: &str) -> Option<&'static str> {
    let mut header = item_header(text);
    UNIQUE
        .iter()
        .copied()
        .find(|&name| header.clone().any(|s| s.eq_ignore_ascii_case(name)))
        .or_else(|| {
            if header.any(|s| s.eq_ignore_ascii_case("Rarity: Unique")) {
                Some("Unknown unique")
            } else {
                None
            }
        })
}

// A pasted effect without its header can still be ambiguous. A known
// equipment class excludes unrelated references, but does not prove a
// particular base tag or change the literal bounds from an advanced copy.
fn item_families(text: &str) -> Option<&'static [&'static str]> {
    let mut header = item_header(text);
    let kind = header.find_map(|s| {
        s.split_once(':')
            .filter(|(k, _)| k.eq_ignore_ascii_case("Item Class"))
            .map(|(_, v)| v.trim())
    })?;
    Some(match kind.to_ascii_lowercase().as_str() {
        "rings" => &["Ring"],
        "amulets" => &["Amulet"],
        "belts" => &["Belt"],
        "helmets" => &["Helm", "Helmet", "Armour"],
        "body armours" | "body armors" => &["Body armour", "Armour"],
        "gloves" => &["Gloves", "Armour"],
        "boots" => &["Boots", "Armour"],
        "shields" | "targes" | "bucklers" => &["Shield", "Armour"],
        "foci" | "focuses" => &["Focus", "Armour"],
        "quivers" => &["Quiver"],
        "wands" => &["Wand", "Weapon"],
        "staves" | "staffs" => &["Staff", "Weapon"],
        "quarterstaves" => &["Quarterstaff", "Weapon"],
        "bows" => &["Bow", "Weapon"],
        "crossbows" => &["Crossbow", "Weapon"],
        "spears" => &["Spear", "Weapon"],
        "daggers" => &["Dagger", "Weapon"],
        "talismans" => &["Talisman", "Weapon"],
        "one hand maces" | "one handed maces" => &["1H mace", "Mace", "Weapon"],
        "two hand maces" | "two handed maces" => &["2H mace", "Mace", "Weapon"],
        "one hand swords" | "one handed swords" => &["1H sword", "Weapon"],
        "two hand swords" | "two handed swords" => &["2H sword", "Weapon"],
        "traps" | "trap tools" => &["Trap", "Weapon"],
        "waystones" => &["Waystone"],
        "jewels" if header.any(|s| matches!(s, "Ruby" | "Sapphire" | "Emerald")) => {
            &["Ruby", "Sapphire", "Emerald"]
        }
        _ => return None,
    })
}

fn family_matches(scope: &str, families: &[&str]) -> bool {
    scope.split(", ").any(|part| {
        let family = part.strip_suffix(" (base limits)").unwrap_or(part);
        let family = family.split_once(" base ").map_or(family, |(_, kind)| kind);
        families.iter().any(|f| f.eq_ignore_ascii_case(family))
    })
}

fn compatible(actual: &Line, candidate: &Line) -> bool {
    actual.slots.len() == candidate.slots.len()
        && actual.slots.iter().zip(&candidate.slots).all(|(v, t)| {
            let Some(n) = v.actual else { return false };
            if let Some(range) = t.span {
                n >= range.low && n <= range.high
            } else {
                t.actual == Some(n)
            }
        })
}

fn visible_mods(text: &str) -> Vec<(String, bool)> {
    let mut lines = Vec::new();
    let mut marked = false;
    let mut skip = false;
    let mut props = false;
    if text.len() > 65536 {
        return lines;
    }
    for raw in text.lines().take(256) {
        let s = raw.trim();
        if s == "--------" {
            marked = false;
            skip = false;
            props = false;
            continue;
        }
        if s.is_empty() || s.len() > 384 {
            continue;
        }
        let lo = simple(s);
        if lo.starts_with("note:") || lo.starts_with("~price ") || lo.starts_with("~b/o ") {
            break;
        }
        if s.starts_with('{') {
            marked = [
                "desecrated",
                "abyssal",
                "kurgal",
                "ulaman",
                "amanamu",
                "lightless",
                "of the abyss",
            ]
            .iter()
            .any(|word| lo.contains(word));
            skip = ["implicit", "enchant", "rune modifier", "flask modifier"]
                .iter()
                .any(|word| lo.contains(word));
            continue;
        }
        if lo.starts_with("requirements:") {
            props = true;
        }
        if skip
            || props
            || lo.starts_with("item class:")
            || lo.starts_with("item level:")
            || lo.starts_with("rarity:")
            || lo.contains("(implicit)")
            || lo.contains("(enchant)")
            || lo.contains("(rune)")
            || lo.contains("unrevealed")
            || lo.starts_with("quality:")
        {
            continue;
        }
        let tagged = marked || lo.ends_with("(desecrated)");
        let raw = if lo.ends_with("(desecrated)") {
            s[..s.len() - "(desecrated)".len()].trim()
        } else {
            s
        };
        let visible = trade::display_text(raw);
        if !visible.is_empty() {
            lines.push((visible, tagged));
        }
    }
    if lines.iter().any(|(_, tagged)| *tagged) {
        lines.retain(|(_, tagged)| *tagged);
    }
    lines
}

fn copied(text: &str) -> Vec<Row> {
    if text.len() > 65536 {
        return Vec::new();
    }
    let clean = text.replace(['\u{feff}', '\u{200b}'], "");
    let text = clean.as_str();
    let scope = item_scope(text);
    let families = item_families(text);
    let mut rows = Vec::new();
    let mut related = Vec::new();
    let mut seen = HashSet::new();
    for (s, marked) in visible_mods(text) {
        let parsed = line(&s);
        let matches = CATALOG
            .index
            .get(&parsed.key)
            .into_iter()
            .flatten()
            .map(|&(i, j)| (i, j, &CATALOG.records[i]))
            .filter(|(_, _, r)| match scope {
                Some(name) => name == r.scope,
                None => families.is_none_or(|group| family_matches(r.scope, group)),
            })
            .collect::<Vec<_>>();
        let exact = parsed
            .slots
            .iter()
            .filter_map(|s| s.actual.zip(s.span))
            .collect::<Vec<_>>();
        if !exact.is_empty() {
            // Observed bounds beat the dictionary, including for scaled stats.
            for (i, &(value, span)) in exact.iter().enumerate() {
                let suffix = if exact.len() > 1 {
                    format!("  ·  {} of {}", i + 1, exact.len())
                } else {
                    String::new()
                };
                let kind = if marked {
                    "Desecrated"
                } else {
                    "Copied modifier"
                };
                rows.push(Row::roll(
                    format!("{kind}{suffix}"),
                    "Tooltip range",
                    &s,
                    value,
                    span,
                ));
            }
        } else {
            // Match all constants as well as the effect words. Do not turn e.g.
            // “in the past 10 seconds” into a second roll.
            let candidates = matches
                .iter()
                .filter(|(_, j, r)| r.listed && compatible(&parsed, &r.lines[*j]))
                .collect::<Vec<_>>();
            for (_, j, r) in &candidates {
                let l = &r.lines[*j];
                let pairs: Vec<_> = parsed
                    .slots
                    .iter()
                    .zip(&l.slots)
                    .filter_map(|(stat, t)| stat.actual.zip(t.span))
                    .collect();
                for (idx, &(n, span)) in pairs.iter().enumerate() {
                    let tag = if candidates.len() > 1 {
                        "Ambiguous"
                    } else {
                        "Possible"
                    };
                    let title = if pairs.len() > 1 {
                        format!("{}  ·  {} of {}", r.title(), idx + 1, pairs.len())
                    } else {
                        r.title()
                    };
                    rows.push(Row::roll(title, tag, &s, n, span));
                }
            }
        }
        // Retain the alternate bands even when only one contains this number.
        for (i, _, _) in matches {
            if seen.insert(i) {
                related.push(i);
            }
        }
        if rows.len() >= 96 {
            break;
        }
    }
    rows.extend(
        related
            .into_iter()
            .map(|i| Row::reference(&CATALOG.records[i])),
    );
    rows
}

fn results(text: &str, q: &str, scroll: usize) -> (usize, usize, Vec<Row>, bool) {
    let query = canonical(q);
    if query.is_empty() && !text.trim().is_empty() {
        let rows = copied(text);
        if !rows.is_empty() {
            let n = rows.len();
            let offset = scroll.min(n.saturating_sub(PAGE_ROWS));
            return (
                n,
                offset,
                rows.into_iter().skip(offset).take(PAGE_ROWS).collect(),
                true,
            );
        }
    }
    let raw_words = simple(q);
    let raw_words: Vec<_> = raw_words.split_whitespace().collect();
    let words = query.split_whitespace().collect::<Vec<_>>();
    let found = CATALOG
        .records
        .iter()
        .filter(|r| {
            words
                .iter()
                .zip(raw_words.iter())
                .all(|(w, raw)| r.search.contains(*w) || r.search.contains(*raw))
        })
        .collect::<Vec<_>>();
    let n = found.len();
    let offset = scroll.min(n.saturating_sub(PAGE_ROWS));
    (
        n,
        offset,
        found
            .into_iter()
            .skip(offset)
            .take(PAGE_ROWS)
            .map(Row::reference)
            .collect(),
        false,
    )
}

fn fit(c: &mut Canvas, s: &str, b: Box4, size: i32, ink: u32, style: u32) {
    let px = (10..=size)
        .rev()
        .find(|&n| c.fits(s, b, n, style))
        .unwrap_or(10);
    c.text(s, b, px, ink, style);
}

const BONE: u32 = 0xe4dfcc;
const LICHEN: u32 = 0xc9c8a4;
pub(super) fn recess(c: &Canvas, (x, y, w, h): Box4, lit: bool) {
    c.fill((x, y, w, h), 0x070705);
    c.image("well-face", (x + 2, y + 2, w - 4, h - 4));
    c.frame(
        (x + 1, y + 1, w - 2, h - 2),
        if lit { 0x716541 } else { 0x2b2821 },
    );
    c.fill(
        (x + 3, y + 2, w - 6, 1),
        if lit { 0x8a8255 } else { 0x413d33 },
    );
    c.fill((x + 2, y + h - 2, w - 4, 1), 0x0c0b09);
}
fn row_value(row: &Row) -> &str {
    let detail = row.detail.strip_prefix("Range   ").unwrap_or(&row.detail);
    if row.pos.is_none() {
        return detail;
    }
    let value = detail
        .rsplit_once('·')
        .map_or(detail, |(part, _)| part.trim());
    if (row.tag == "Tooltip range" || row.title.contains(" of "))
        && NUMBERS
            .captures_iter(&row.body)
            .filter(|m| m.get(1).is_some() && m.get(3).is_some())
            .nth(1)
            .is_some()
    {
        // A multi-component line is repeated. Identify exactly which number
        // is scored on this row, next to its own bounds.
        value
    } else {
        value
            .split_once('·')
            .map_or(value, |(_, range)| range.trim())
    }
}

fn draw_row(c: &mut Canvas, row: &Row, i: usize) {
    let y = 202 + 104 * i as i32;
    recess(c, (23, y, 442, 104), row.pos.is_some() && !row.warning);
    let ink = if row.warning { AMBER } else { 0xdcd5b7 };
    let is_reference = row.detail.starts_with("Range   ");
    let detail = row.detail.strip_prefix("Range   ").unwrap_or(&row.detail);
    // The right column owns the interval. Keep all numbers in the original
    // effect for hybrids, where their order and placement are significant.
    let single = is_reference && !detail.contains('·') && !row.body.contains('\n');
    let value = row_value(row);
    let mut text = row.body.clone();
    if single {
        if let Some(span) = NUMBERS.captures(&text).filter(|m| m.get(3).is_some()) {
            let range = span.get(0).unwrap();
            if range.start() == 0 && !range.as_str().starts_with('-') {
                let tail = text[range.end()..].trim_start_matches(['%', ' ']);
                let stat = tail
                    .strip_prefix("to ")
                    .or_else(|| tail.strip_prefix("of "))
                    .unwrap_or(tail);
                if let Some(first) = stat.chars().next() {
                    text = format!(
                        "{}{}",
                        first.to_ascii_uppercase(),
                        &stat[first.len_utf8()..]
                    );
                }
            }
        }
    }
    let narrow =
        c.fits(value, (315, y, 141, 34), 17, 6) && c.fits(&text, (37, y + 30, 262, 43), 12, 16);
    if narrow
        && row.pos.is_some()
        && NUMBERS
            .captures_iter(&text)
            .filter(|m| m.get(3).is_some())
            .count()
            == 1
    {
        text = NUMBERS.replace_all(&text, "$1$5").into_owned();
    }
    let width = if narrow { 274 } else { 428 };
    let tight = !narrow && !c.fits(&text, (37, y + 30, 416, 43), 10, 16);
    let name = if tight {
        (37, y + 4, 412, 21)
    } else {
        (37, y + 8, 412, 23)
    };
    fit(c, &row.title, name, 14, 0xc0ad85, 0);
    let area = if tight {
        (37, y + 25, width - 12, 50)
    } else {
        (37, y + 30, width - 12, 43)
    };
    if !text.contains('\n') && c.fits(&text, area, 16, 0) {
        c.text(&text, area, 16, BONE, 0);
    } else {
        fit(c, &text, area, 14, BONE, 16);
    }
    if narrow {
        c.fill((317, y + 31, 1, 41), 0x0a0a08);
        c.fill((318, y + 31, 1, 41), 0x413f34);
        fit(c, value, (324, y + 29, 125, 44), 22, ink, 6);
    } else {
        fit(
            c,
            if row.pos.is_some() { detail } else { value },
            (155, y + 72, 300, 23),
            13,
            ink,
            6,
        );
    }
    fit(
        c,
        &row.tag,
        (37, y + 72, 118, 23),
        12,
        if row.warning { AMBER } else { 0xa59b85 },
        0,
    );
    if row.pos.is_some() && narrow {
        let label = detail.split('·').next_back().unwrap_or("").trim();
        fit(c, label, (250, y + 72, 198, 23), 13, LICHEN, 2);
    }
}

impl App {
    fn abyss_return_label(&self) -> &'static str {
        // ReturnPrice restores a parked check before looking at the last stone.
        if self.saved_check.is_some() || (self.item.is_some() && !self.inspect_text.is_empty()) {
            "‹  Price check"
        } else if self.last.is_some() {
            "‹  Waystone"
        } else {
            "‹  Settings"
        }
    }

    fn abyss_filter(&self) -> &str {
        self.editor
            .as_ref()
            .filter(|e| e.field == Field::Abyss)
            .map_or(&self.abyss_search, |e| &e.text)
    }
    pub fn abyss_limit(&self) -> usize {
        results(&self.inspect_text, self.abyss_filter(), 0)
            .0
            .saturating_sub(PAGE_ROWS)
    }
    pub fn abyss_panel(&mut self, c: &mut Canvas) {
        let (total, offset, shown, from_item) =
            results(&self.inspect_text, self.abyss_filter(), self.scroll);
        let filter_blank = self.abyss_filter().trim().is_empty();
        let has_item = !self.inspect_text.trim().is_empty();
        let field = (23, 136, 361, 36);
        let edit = self.editor.as_ref().filter(|e| e.field == Field::Abyss);
        let active = edit.is_some() || self.hot == Act::Edit(Field::Abyss);
        c.image(if active { "focus" } else { "input" }, field);
        c.image("lens", (32, 143, 21, 21));
        if edit.is_some_and(|e| e.initial) {
            c.fill((61, 142, 311, 25), 0x3f4526);
        }
        let query = edit.map_or_else(
            || self.abyss_search.clone(),
            |e| {
                let full = format!("{}│", e.text);
                let area = (63, 136, 310, 36);
                if c.fits(&full, area, 15, 0) {
                    return full;
                }
                // Keep the caret and newest characters visible at native DPI.
                let starts: Vec<_> = full.char_indices().map(|(i, _)| i).collect();
                let first =
                    starts.partition_point(|&i| !c.fits(&format!("…{}", &full[i..]), area, 15, 0));
                format!("…{}", &full[starts[first.min(starts.len() - 1)]..])
            },
        );
        c.text(
            if query.is_empty() {
                "Search by item or modifier"
            } else {
                &query
            },
            (63, 136, 310, 36),
            15,
            if query.is_empty() { 0xbfb59e } else { BONE },
            0,
        );
        self.actions.push((field, Act::Edit(Field::Abyss)));
        let range = if total == 0 {
            "No matches".into()
        } else {
            format!("{}–{} of {total}", offset + 1, offset + shown.len())
        };
        c.text(
            if from_item {
                "COPIED ROLLS"
            } else {
                "MODIFIER RANGES"
            },
            (30, 175, 295, 26),
            13,
            0xbfb08f,
            4,
        );
        c.text(range, (331, 175, 125, 26), 13, DUST, 2);
        if total == 0 {
            c.image("lens", (231, 263, 26, 26));
            c.text("No matching modifier", (30, 301, 428, 38), 19, BONE, 5);
            c.text(
                "Try fewer words or clear your search.",
                (30, 343, 428, 27),
                14,
                DUST,
                1,
            );
        }
        for (i, row) in shown.iter().enumerate() {
            draw_row(c, row, i)
        }

        let tip = if shown.iter().any(|r| r.tag == "Reference only") {
            "Reference only   ·   No base weight"
        } else if from_item {
            "A higher roll can increase a penalty."
        } else if has_item && filter_blank {
            "No matching roll   ·   Showing all ranges"
        } else {
            "Search by item, affix or modifier."
        };
        fit(c, tip, (31, 532, 318, 25), 13, DUST, 0);
        c.text("RePoE 2", (350, 532, 105, 25), 12, 0xa49980, 2);
        for (b, title, act, enabled) in [
            ((388, 136, 78, 36), "Clear", Act::ClearAbyss, !filter_blank),
            (
                (22, 572, 135, 36),
                self.abyss_return_label(),
                Act::ReturnPrice,
                true,
            ),
            (
                (287, 572, 80, 36),
                "↑  Up",
                Act::Scroll(-(PAGE_ROWS as i32)),
                offset > 0,
            ),
            (
                (371, 572, 95, 36),
                "Down  ↓",
                Act::Scroll(PAGE_ROWS as i32),
                offset + shown.len() < total,
            ),
        ] {
            if enabled {
                self.btn(c, b, title, false, act);
            } else {
                crate::controls::draw(c, b.0, b.1, b.2, b.3, 0, 3);
                c.text(title, b, 14, 0x998d7c, 5);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEART: &str =
        "Item Class: Jewels\nRarity: Unique\nHeart of the Well\nDiamond\n--------\n";

    #[test]
    fn abyss_return_label_tracks_parked_prices_and_waystones() {
        let mut app = App::new(true);
        let check = |app: &mut App, label, page| {
            app.change(Page::Abyss);
            assert_eq!(app.abyss_return_label(), label);
            app.act(Act::ReturnPrice);
            assert_eq!(app.page, page);
        };
        check(&mut app, "‹  Settings", Page::Setup);
        app.last = Some(stone::Stone::default());
        app.set_candidate("Rarity: Normal\nWaystone (Tier 1)");
        check(&mut app, "‹  Waystone", Page::Stone);
        app.check_item("Rarity: Normal\nGold Ring");
        check(&mut app, "‹  Price check", Page::Check);
        app.check_item("unrecognized copy");
        assert!(app.item.is_none() && app.inspect_text.is_empty());
        check(&mut app, "‹  Price check", Page::Check);
        assert_eq!(app.item.as_ref().unwrap().base, "Gold Ring");
    }

    #[test]
    fn complete_public_stat_coverage() {
        let entries = &CATALOG.records;
        assert_eq!(entries.len(), 466);
        assert_eq!(
            entries
                .iter()
                .filter(|r| r.scope == "Heart of the Well")
                .count(),
            73
        );
        assert_eq!(entries.iter().filter(|r| !r.listed).count(), 22);
        assert_eq!(
            entries
                .iter()
                .filter(|r| r.scope.starts_with("Genesis"))
                .count(),
            36
        );
        let mut count = 0;
        for r in entries {
            for stat in &r.lines {
                for bound in stat.slots.iter().filter_map(|n| n.span) {
                    assert_eq!(bound.position(bound.low), Some(0.0), "{}", r.effect);
                    assert_eq!(bound.position(bound.high), Some(1.0), "{}", r.effect);
                    assert_eq!(bound.position(bound.high + 1.0), None);
                    count += 1;
                }
            }
        }
        assert_eq!(count, 456);
    }

    #[test]
    fn distinct_bands_and_separate_pools() {
        let (n, _, v, _) = results("", "Heart CDR", 0);
        assert_eq!(n, 2);
        assert!(v[0].title.contains("Prefix") && v[0].detail.contains("10–18%"));
        assert!(v[1].title.contains("Suffix") && v[1].detail.contains("2–3%"));
        let (_, _, v, _) = results("", "ring kurgal cooldown", 0);
        assert!(v.iter().any(|r| r.detail.contains("8–12%")));
        let (_, _, v, _) = results("", "genesis minions cooldown", 0);
        assert!(v.iter().any(|r| r.detail.contains("21–29%")));
        assert_eq!(results("", "uncatalogued789", 0).0, 0);
        assert_eq!(results("", "", usize::MAX).1, 463);
    }

    #[test]
    fn tooltip_bounds_and_copied_scope_take_priority() {
        let text = format!("{HEART}14(10–18)% increased Cooldown Recovery Rate (desecrated)");
        let (n, _, v, from_item) = results(&text, "", 0);
        assert!(from_item);
        assert_eq!(n, 3);
        assert_eq!(v[0].pos, Some(0.5));
        assert_eq!(v[0].tag, "Tooltip range");
        assert!(v[1..].iter().all(|r| r.title.contains("Heart")));
        let plain = copied(&format!(
            "{HEART}2% increased Cooldown Recovery Rate (desecrated)"
        ));
        assert_eq!(plain[0].tag, "Possible");
        assert_eq!(plain[0].pos, Some(0.0));
        let unknown = copied("10% increased Cooldown Recovery Rate (desecrated)");
        assert_eq!(unknown[0].tag, "Ambiguous");
        assert_eq!(unknown[1].tag, "Ambiguous");
        let scaled = copied("21(10-18)% increased Cooldown Recovery Rate (desecrated)");
        assert!(scaled[0].warning && scaled[0].pos.is_none());
    }

    #[test]
    fn unusable_item_warning_does_not_hide_the_unique_pool() {
        let warning = "You cannot use this item. Its stats will be ignored.\n--------\n";
        let header = HEART.replace("Heart of the Well", &format!("{warning}Heart of the Well"));
        let rows = copied(&format!(
            "{header}11% increased Cooldown Recovery Rate (desecrated)"
        ));
        assert_eq!(rows[0].tag, "Possible");
        assert_eq!(rows[0].pos, Some(0.125));
        assert!(rows.iter().all(|row| row.title.contains("Heart")));
        let other = header.replace("Heart of the Well", "Other Jewel");
        assert_eq!(
            item_scope(&format!("{other}Heart of the Well")),
            Some("Unknown unique")
        );
    }

    #[test]
    fn header_filters_related_families_but_preserves_copied_bounds() {
        let ring = "Item Class: Rings\nRarity: Rare\nAsh Whisper\nRuby Ring\n--------\n";
        let raw = "11% increased Cooldown Recovery Rate (desecrated)";
        let rows = copied(&format!("{ring}{raw}"));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tag, "Possible");
        assert_eq!(rows[0].pos, Some(0.75));
        assert!(rows.iter().all(|r| r.title.contains("Kurgal")));
        assert_eq!(copied(raw)[0].tag, "Ambiguous");
        let wand="Item Class: Wands\nRarity: Rare\nStone Charm\nAttuned Wand\n--------\nMinions deal 62(55-64)% increased Damage (desecrated)";
        let rows = copied(wand);
        assert_eq!(rows[0].tag, "Tooltip range");
        assert!(rows.len() > 1 && rows[1..].iter().all(|r| r.title.starts_with("Wand")));
        assert!(family_matches("Str base helm", &["Helm"]));
        assert!(family_matches("Helm, shield (base limits)", &["Shield"]));
        assert!(!family_matches("Genesis ring", &["Ring"]));
        assert!(!family_matches("Crossbow", &["Bow"]));
    }

    #[test]
    fn copied_components_keep_their_order_and_explicit_values() {
        let rows = copied(
            "Item Class: Gloves\nRarity: Rare\n--------\nAdds 5(2-8) to 19(15-19) Fire Damage",
        );
        assert!(rows[0].title.ends_with("1 of 2") && rows[0].detail.starts_with("5   ·   2–8"));
        assert!(rows[1].title.ends_with("2 of 2") && rows[1].detail.starts_with("19   ·   15–19"));
        assert_eq!(row_value(&rows[0]), "5   ·   2–8");
        assert_eq!(row_value(&rows[1]), "19   ·   15–19");
        assert_eq!(rows[0].pos, Some(0.5));
        assert_eq!(rows[1].pos, Some(1.0));
    }

    #[test]
    fn multiple_lines_components_and_fixed_condition_numbers() {
        let text="Item Class: Gloves\nRarity: Rare\nExample\n--------\n{ Implicit Modifier }\n+6(4-8) to maximum Life\n--------\n{ Desecrated Prefix Modifier }\nAdds 5(2-8) to 19(15-19) Fire Damage\n+3(1-5)% to Fire Resistance";
        let v = copied(text);
        assert_eq!(v[0].pos, Some(0.5));
        assert_eq!(v[1].pos, Some(1.0));
        assert_eq!(v[2].pos, Some(0.5));
        let (_, _, v, _) = results("", "jewel minion area life", 0);
        assert!(v
            .iter()
            .any(|r| r.detail.contains("4–8%") && r.detail.contains("3–6%")));
        let (_, _, v, _) = results("", "heart extra fire", 0);
        assert!(v.iter().any(|r| r.detail.contains("9–15%")));
        let v = copied("Gain 10% of Damage as Extra Chaos Damage (desecrated)");
        assert!(v
            .iter()
            .any(|r| r.pos == Some(0.5) && r.title.contains("Heart")));
        let v=copied("Regenerate 1.25% of maximum Life per Second if you've used a Life Flask in the past 10 seconds (desecrated)");
        assert_eq!(v[0].pos, Some(0.5));
        let wrong=copied("Regenerate 1.25% of maximum Life per Second if you've used a Life Flask in the past 25 seconds (desecrated)");
        assert!(wrong.iter().all(|r| r.pos.is_none()));
    }

    #[test]
    fn negative_reversed_fractional_and_unknown_inputs() {
        let v = copied("Enemies you Curse have −7(−8–−5)% to Chaos Resistance (desecrated)");
        assert!((v[0].pos.unwrap() - 1.0 / 3.0).abs() < 1e-8);
        assert_eq!(
            copied("25(30-20)% reduced Poison Duration on you")[0].pos,
            Some(0.5)
        );
        let v = copied("+(0.1-0.2) metres to Dodge Roll distance");
        assert!(v.iter().all(|r| r.pos.is_none()));
        assert!(copied("Unrevealed Desecrated Modifier").is_empty());
        assert!(copied("Item Level: 82\nRequirements:\nLevel: 63\nInt: 152").is_empty());
        assert!(copied(&"x".repeat(65537)).is_empty());
    }
}

#[cfg(test)]
mod clipboard_boundaries {
    use super::*;
    #[test]
    fn ignore_price_notes_and_preserve_marked_lines() {
        let raw = "12(10-18)% increased Cooldown Recovery Rate (desecrated)\n--------\nNote: buy 9(5-10) (desecrated)";
        assert_eq!(
            copied(raw)
                .iter()
                .filter(|r| r.tag == "Tooltip range")
                .count(),
            1
        );
        assert!(copied("Note: 12(10-18)% increased Cooldown Recovery Rate").is_empty());
    }
    #[test]
    fn invisible_delimiters_cannot_split_rolls() {
        let rows = copied("1\u{200b}7(10-18)% increased Cooldown Recovery Rate (desecrated)");
        assert_eq!(rows[0].pos, Some(0.875));
    }
    #[test]
    fn case_variants_keep_named_unique_pool() {
        let rows=copied("Rarity: Unique\nHeart of the Well\nDiamond\n--------\n2% increased Cooldown Recovery Rate (Desecrated)");
        assert!(rows
            .iter()
            .any(|r| r.pos == Some(0.0) && r.title.contains("Heart")));
    }
    #[test]
    fn unobtainable_rolls_are_never_interpolated() {
        for roll in 0..=21 {
            let rows=copied(&format!("Rarity: Unique\nHeart of the Well\nDiamond\n--------\n{roll}% increased Cooldown Recovery Rate (desecrated)"));
            let hits = rows.iter().filter(|r| r.pos.is_some()).count();
            assert_eq!(hits, usize::from(matches!(roll,2..=3|10..=18)), "{roll}");
        }
    }
}
