//! Local comparison of already-visible English OCR lines. No image acquisition,
//! clipboard access, game interaction, or network calls in this module.
//!
//! Well choices can include base affixes (https://poe2db.tw/us/Desecrated_Modifiers).
//! data/trade/well.tsv supplements abyss.tsv with public static modifier facts,
//! © Grinding Gear Games, https://repoe-fork.github.io/poe2/mods.json, same
//! 2026-12-28 snapshot and SHA256 as abyss.rs. 1,397 distinct normal equipment
//! and regular jewel numeric affixes, grouped by display text into 420 records.
//! Prefix/suffix, non-essence-only, positive equipment or str/dex/int jewel tag.
//! No radius-only, influence-only, Genesis-only or exclusive special bases.
//! E = equipment, J = regular jewel. Each # takes the corresponding lo-hi pair
//! from one comma-separated tuple. / separates distinct tuples, - means fixed.
//! A pipe joins lines of a hybrid. Never combine endpoints across different
//! records. The visible words alone cannot establish base, item level or pool.

use super::abyss::{line, Line, Span};
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

type Rect = (i32, i32, i32, i32);
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hit {
    pub text: String,
    pub range: String,
    pub rect: Rect,
    pub ambiguous: bool,
    /// Numerical low-to-high position only. A larger number can be worse.
    pub position: Option<f32>,
}

const SPECIAL: &str = include_str!("../data/trade/abyss.tsv");
const NORMAL: &str = include_str!("../data/trade/well.tsv");

struct Rule {
    pool: &'static str,
    label: String,
    bounds: Vec<Span>,
    range: String,
}

fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '#' | '%'))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn short(s: &str, limit: usize) -> String {
    if s.chars().count() <= limit {
        return s.into();
    }
    let v: String = s.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", v.trim_end())
}

fn caption(key: &str) -> String {
    let clean = key
        .replace("#%", " ")
        .replace('#', " ")
        .replace("increased", " ")
        .replace("cooldown recovery rate", "cooldown")
        .replace("maximum", "max")
        .replace("resistance", "res")
        .replace("minions have", "minion")
        .replace("minions deal", "minion")
        .replace("energy shield", "ES")
        .replace("evasion rating", "evasion");
    let mut s = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    for prefix in [
        "gain of damage as ",
        "gain of physical damage as ",
        "to ",
        "adds to ",
    ] {
        if let Some(t) = s.strip_prefix(prefix) {
            s = t.to_owned();
            break;
        }
    }
    match s.as_str() {
        "cooldown" => return "Cooldown recovery".into(),
        "minions revive faster" => return "Minion revive".into(),
        _ => {}
    }
    if s.starts_with("extra ") {
        s = s.trim_end_matches(" damage").to_owned();
    }
    if let Some(first) = s.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    s
}

// Captions are display-only. Keep the same order as the range components;
// a "|" in the catalogue can also be a line break within one effect.
fn paired_caption(key: &str) -> Option<String> {
    let Some((first, second)) = key.split_once('|') else {
        // The two bounds are minimum and maximum added damage.
        return Some(match key {
            "# to # physical thorns damage" => "Physical thorns".into(),
            _ => {
                let (kind, tail) = key.split_once("# to # ")?;
                let damage = tail.strip_prefix("added attack ").unwrap_or(tail);
                let element = match damage.split_once(' ')?.0 {
                    "physical" => "Phys",
                    "lightning" => "Lightning",
                    "fire" => "Fire",
                    "cold" => "Cold",
                    _ => return None,
                };
                match kind {
                    "adds " if element == "Lightning" && tail.ends_with("to attacks") => {
                        "Lightning atk".into()
                    }
                    "adds " if tail.ends_with("to attacks") => format!("{element} attacks"),
                    "adds " => format!("{element} damage"),
                    "allies in your presence deal " if element == "Lightning" => {
                        "Ally ltng. atk".into()
                    }
                    "allies in your presence deal " => format!("Ally {element} atk"),
                    _ => return None,
                }
            }
        });
    };
    let defence = match first {
        "#% increased armour" => "Armour",
        "#% increased evasion rating" => "Eva",
        "#% increased maximum energy shield" | "#% increased energy shield" => "ES",
        "#% increased armour and energy shield" => "AR/ES",
        "#% increased armour and evasion" => "AR/EV",
        "#% increased evasion and energy shield" => "EV/ES",
        _ => "",
    };
    if !defence.is_empty() {
        let benefit = match second {
            "#% increased spell damage" if defence == "ES" => "spell damage",
            "#% increased spell damage" => "spell dmg",
            "#% increased attack damage" => "atk dmg",
            "minions deal #% increased damage" => "minion dmg",
            "#% increased thorns damage" => "thorns",
            "#% increased totem damage" => "totem dmg",
            "# to stun threshold" => "stun thr.",
            "# to maximum life" => "life",
            "# to maximum mana" => "mana",
            "# to armour" | "# to maximum energy shield" | "# to evasion rating" => {
                return Some(format!("{defence} % + flat"))
            }
            "# to armour|# to maximum energy shield" => return Some("AR/ES% + AR + ES".into()),
            "# to armour|# to evasion rating" => return Some("AR/EV% + AR + EV".into()),
            "# to evasion rating|# to maximum energy shield" => {
                return Some("EV/ES% + EV + ES".into())
            }
            _ => return None,
        };
        let defence = if defence == "Armour" && benefit.len() > 9 {
            "AR"
        } else {
            defence
        };
        return Some(format!("{defence} + {benefit}"));
    }
    let label = match second {
        "damage penetrates #% fire resistance" => "Fire + penetration",
        "damage penetrates #% lightning resistance" => "Lightning + pen",
        "damage penetrates #% cold resistance" => "Cold + penetration",
        "#% increased damage with warcries" => "Warcry buff + dmg",
        "companions deal #% increased damage" => "Comp. life + dmg",
        "break #% increased armour" => "Phys + AR break",
        "#% increased magnitude of ailments you inflict" => "Elem + ailment mag",
        "#% increased withered magnitude" => "Chaos + Withered",
        "minions have #% increased area of effect" => "Minion life + area",
        "#% increased presence area of effect" => "Aura + presence",
        "you take #% of damage from blocked hits while blocking" => "Block shift + hit",
        "additional elemental infusion of the same type" => "Extra infusion",
        "#% more spell damage" => "Minion + spell dmg",
        "#% increased cost efficiency" => "Life cost + eff.",
        "#% reduced attack speed" => "Physical damage",
        "#% increased magnitude of shock you inflict" => "Lightning + shock",
        "#% increased ignite magnitude" => "Fire + ignite",
        "#% increased freeze buildup" => "Cold + freeze",
        "#% increased skill effect duration for grenade skills" => "Grenade dmg + time",
        "#% increased attack speed while your companion is in your presence" => "Atk speed + nearby",
        "#% increased damage while your companion is in your presence" => "Comp. + own dmg",
        "companions have #% increased attack speed" => "Atk speed + comp.",
        "area is overrun by the abyssal|# additional rare monsters are spawned from abysses" => "Extra Abysses",
        "abyss pits have #% chance to spawn all monsters as at least magic" => "Cracks + pits",
        "#% increased magnitude of unholy might buffs you grant" => "Unholy Might",
        "enemies you kill have a #% chance to explode, dealing a quarter of their maximum life as chaos damage" => "Chaos + explosion",
        "#% increased pin buildup" => "Spell phys + pin",
        "enemies you curse have #% to chaos resistance" => "Chaos + cursed res",
        "#% increased spirit reservation efficiency of skills" => "Spirit + reserve",
        "#% increased duration of elemental ailments on enemies" => "Elem + ailment dur",
        "# to accuracy rating" if first == "#% increased light radius" => "Accuracy",
        "#% increased mana regeneration rate" if first == "#% increased light radius" => "Mana regen",
        "# to accuracy rating" => "Phys + accuracy",
        "# to maximum mana" if first == "#% more spell damage" => "Spell dmg + mana",
        "# to maximum mana" if first == "#% increased spirit" => "Spirit + mana",
        "# to evasion rating" if first == "# to armour" => "Armour + evasion",
        "# to maximum energy shield" if first == "# to armour" => "Armour + ES",
        "# to maximum energy shield" if first == "# to evasion rating" => "Evasion + ES",
        _ => return None,
    };
    Some(label.into())
}

fn display_caption(label: &str, ambiguous: bool) -> String {
    if !ambiguous {
        return short(label, 18);
    }
    // An uncertain reading reserves two characters for "? ". Retain both
    // effects by closing up the separator before shortening any words.
    let compact = if label.chars().count() > 16 {
        label.replace(" + ", "+")
    } else {
        label.to_owned()
    };
    format!("? {}", short(&compact, 16))
}

fn register(table: &mut HashMap<String, Vec<Rule>>, pool: &'static str, effect: &str) {
    let model = line(&effect.replace('|', " "));
    let mut bounds = Vec::new();
    let mut labels = Vec::new();
    for slot in &model.slots {
        if let Some(span) = slot.span {
            bounds.push(span);
            labels.push(span.label());
        } else if let Some(x) = slot.actual {
            bounds.push(Span {
                low: x,
                high: x,
                percent: false,
            });
        } else {
            return;
        }
    }
    // Only offer an overlay for numeric choices. Constant thresholds constrain
    // matching, but do not become a second roll.
    if bounds.is_empty() {
        return;
    }
    let range = if labels.is_empty() {
        "Fixed".into()
    } else {
        labels.join(" · ")
    };
    let rule = Rule {
        pool,
        label: if effect.contains('|') {
            paired_caption(&line(effect).key)
        } else if labels.len() > 1 {
            paired_caption(&model.key)
        } else {
            None
        }
        .unwrap_or_else(|| caption(&model.key)),
        bounds,
        range,
    };
    table.entry(compact(&model.key)).or_default().push(rule);
}

static TABLE: LazyLock<HashMap<String, Vec<Rule>>> = LazyLock::new(|| {
    let mut table = HashMap::new();
    for row in SPECIAL.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [_, pool, _, _, _, "1", effect] = fields.as_slice() else {
            continue;
        };
        if !pool.starts_with("Genesis") && *pool != "Radius jewel" {
            register(&mut table, pool, effect);
        }
    }
    for row in NORMAL.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [pool, template, tiers] = fields.as_slice() else {
            continue;
        };
        for tuple in tiers.split('/') {
            let mut effect = template.to_string();
            if tuple != "-" {
                for pair in tuple.split(',') {
                    effect = effect.replacen('#', &format!("({pair})"), 1);
                }
            }
            if !effect.contains('#') {
                register(&mut table, pool, &effect);
            }
        }
    }
    table
});

// Only make digit corrections inside a token with a genuine digit. Standalone
// letter guesses and missing decimal points, signs and percent marks are unsafe.
static TOKENS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[a-zA-Z0-9]+").unwrap());
static SIGN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(^|[\s(])([+-])\s+([0-9])").unwrap());
static DECIMAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(\d),(\d+)").unwrap());

fn normalize(s: &str) -> (String, bool) {
    let s = s
        .replace(['—', '–', '−', '‐', '‑'], "-")
        .replace('＋', "+")
        .replace('％', "%")
        .replace(['\u{200b}', '\u{feff}'], "")
        .replace("°/o", "%")
        .replace("°/0", "%")
        .replace("O/O", "%")
        .replace("o/o", "%");
    let mut swapped = false;
    let s = TOKENS.replace_all(&s, |cap: &regex::Captures<'_>| {
        let token = &cap[0];
        if !token.bytes().any(|b| b.is_ascii_digit()) {
            return token.to_owned();
        }
        if token
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'O' | b'o' | b'l' | b'I'))
        {
            let fixed = token.replace(['o', 'O'], "0").replace(['I', 'l'], "1");
            swapped |= fixed != token;
            fixed
        } else if token.bytes().filter(u8::is_ascii_alphabetic).count() >= 3 {
            // A number touching its following word is still a number.
            let mut t = token.to_owned();
            let first = t.find(|c: char| c.is_ascii_alphabetic()).unwrap();
            let last = t.rfind(|c: char| c.is_ascii_alphabetic()).unwrap();
            let inside = t[first..=last]
                .replace('0', "o")
                .replace('1', "l")
                .replace('5', "s");
            t.replace_range(first..=last, &inside);
            swapped |= t != token;
            t
        } else {
            token.to_owned()
        }
    });
    let s = DECIMAL.replace_all(&s, |cap: &regex::Captures<'_>| {
        if cap[2].len() <= 2 {
            format!("{}.{}", &cap[1], &cap[2])
        } else {
            cap[0].to_owned()
        }
    });
    (SIGN.replace_all(&s, "$1$2$3").into_owned(), swapped)
}

// At most one OCR-confusable letter in a long phrase. Keep numbers, unit marks,
// qualifiers, and all other words intact. No approximate numeric comparisons.
fn close(a: &str, b: &str) -> bool {
    if a.len() < 12 || a.len() != b.len() {
        return false;
    }
    let mut count = 0;
    for (x, y) in a.bytes().zip(b.bytes()) {
        if x == y {
            continue;
        }
        if count != 0
            || !matches!(
                (x, y),
                (b'i', b'l')
                    | (b'l', b'i')
                    | (b'v', b'y')
                    | (b'y', b'v')
                    | (b'e', b'c')
                    | (b'c', b'e')
                    | (b'n', b'h')
                    | (b'h', b'n')
                    | (b'm', b'n')
                    | (b'n', b'm')
                    | (b't', b'f')
                    | (b'f', b't')
            )
        {
            return false;
        }
        count += 1;
    }
    count == 1
}

fn confirms(rule: &Rule, input: &Line) -> bool {
    rule.bounds.len() == input.slots.len()
        && rule.bounds.iter().zip(&input.slots).all(|(bound, slot)| {
            slot.actual
                .is_some_and(|x| bound.low <= x && x <= bound.high)
                && slot.span.is_none_or(|other| {
                    bound.low == other.low
                        && bound.high == other.high
                        && bound.percent == other.percent
                })
        })
}

fn identify(text: &str, rect: Rect, pool: Option<&str>) -> Option<Hit> {
    if !text.bytes().any(|c| c.is_ascii_digit()) || text.contains(['#', '?']) {
        return None;
    }
    let input = line(text);
    let key = compact(&input.key);
    let mut fuzzy = false;
    let rules = if let Some(rules) = TABLE.get(&key) {
        rules
    } else {
        let mut nearby = TABLE.iter().filter(|(k, _)| close(k, &key));
        let (_, rules) = nearby.next()?;
        if nearby.next().is_some() {
            return None;
        }
        fuzzy = true;
        rules
    };
    let mut matches: Vec<_> = rules
        .iter()
        .filter(|rule| pool.is_none_or(|name| name == rule.pool) && confirms(rule, &input))
        .collect();
    matches.sort_by(|a, b| {
        a.bounds[0]
            .low
            .total_cmp(&b.bounds[0].low)
            .then_with(|| a.range.cmp(&b.range))
    });
    matches.dedup_by(|a, b| a.range == b.range);
    let first = matches.first()?;
    let ambiguous = fuzzy || matches.len() > 1;
    let mut range = first.range.clone();
    for (i, r) in matches.iter().enumerate().skip(1) {
        let next = format!("{range} / {}", r.range);
        let more = usize::from(i + 1 < matches.len()) * 5;
        if next.chars().count() + more > 30 {
            range.push_str(&format!(" +{}", matches.len() - i));
            break;
        }
        range = next;
    }
    let text = display_caption(&first.label, ambiguous);
    let mut rolls = first
        .bounds
        .iter()
        .zip(&input.slots)
        .filter(|(span, _)| span.high > span.low);
    let position = rolls.next().and_then(|(span, slot)| {
        if ambiguous || rolls.next().is_some() {
            return None;
        }
        let value = slot.actual?;
        Some(((value - span.low) / (span.high - span.low)) as f32)
    });
    Some(Hit {
        position,
        text,
        range,
        rect,
        ambiguous,
    })
}

struct Row {
    corrected: bool,
    raw: String,
    key: String,
    rect: Rect,
}

fn cx((x, _, w, _): Rect) -> i32 {
    x + w / 2
}
fn cy((_, y, _, h): Rect) -> i32 {
    y + h / 2
}
fn union(a: Rect, b: Rect) -> Rect {
    let x = a.0.min(b.0);
    let y = a.1.min(b.1);
    (
        x,
        y,
        (a.0 + a.2).max(b.0 + b.2) - x,
        (a.1 + a.3).max(b.1 + b.3) - y,
    )
}

fn tooltip(key: &str) -> bool {
    [
        "itemlevel",
        "requirements",
        "itemclass",
        "requireslevel",
        "requires",
        "quality",
        "sockets",
        "attackspersecond",
        "criticalhitchance",
        "unrevealeddesec",
        "prefixmodifier",
        "suffixmodifier",
    ]
    .iter()
    .any(|prefix| key.starts_with(prefix))
}

fn blocked(row: &Row, markers: &[Rect]) -> bool {
    let r = row.rect;
    markers.iter().any(|&m| {
        let h = m.3.max(r.3);
        let dy = cy(r) - cy(m);
        (-3 * h..=30 * h).contains(&dy)
            && ((cx(r) - cx(m)).abs() < h * 4 || (r.0 - m.0).abs() < h * 2)
    })
}

// A fragment beside its number, or the next line of a tightly wrapped choice.
// Coordinates are all in the same visible client space. No per-DPI constants.
fn follows(prev: Rect, next: Rect, total: Rect) -> bool {
    let h = prev.3.max(next.3);
    if h > prev.3.min(next.3) * 3 {
        return false;
    }
    let dy = cy(next) - cy(prev);
    if dy.abs() <= h / 2 {
        return (-h / 3..=h * 2).contains(&(next.0 - prev.0 - prev.2));
    }
    let gap = next.1 - prev.1 - prev.3;
    dy > 0
        && (-h / 3..=h).contains(&gap)
        && ((cx(next) - cx(total)).abs() <= h * 3 || (next.0 - total.0).abs() <= h * 2)
}

fn scope(rows: &[Row], r: Rect) -> Option<&'static str> {
    rows.iter()
        .rev()
        .filter(|row| {
            row.rect.1 < r.1
                && r.1 - row.rect.1 <= 36 * r.3
                && (cx(row.rect) - cx(r)).abs() <= 5 * r.3
        })
        .find_map(|row| match row.key.as_str() {
            "heartofthewell" => Some("Heart of the Well"),
            "theunbornlich" => Some("The Unborn Lich"),
            "thewatcherinthedark" => Some("The Watcher in the Dark"),
            "undyinghate" => Some("Undying Hate"),
            _ => None,
        })
}

pub(super) fn match_lines(lines: &[(String, i32, i32, i32, i32)]) -> Vec<Hit> {
    let mut rows: Vec<_> = lines
        .iter()
        .take(512)
        .filter_map(|(s, x, y, w, h)| {
            if s.len() > 512
                || s.trim().is_empty()
                || !(0..=100_000).contains(x)
                || !(0..=100_000).contains(y)
                || !(1..=100_000).contains(w)
                || !(1..=1000).contains(h)
            {
                return None;
            }
            let (raw, swapped) = normalize(s);
            Some(Row {
                corrected: swapped
                    || s.bytes().filter(u8::is_ascii_digit).count()
                        != raw.bytes().filter(u8::is_ascii_digit).count(),
                key: compact(&raw),
                raw,
                rect: (*x, *y, *w, *h),
            })
        })
        .collect();
    let heading = rows
        .iter()
        .find(|r| matches!(r.key.as_str(), "thewellofsouls" | "wellofsouls"))
        .map(|r| r.rect);
    let markers: Vec<Rect> = rows
        .iter()
        .filter(|r| tooltip(&r.key))
        .map(|r| r.rect)
        .collect();
    rows.retain(|r| {
        if blocked(r, &markers) || tooltip(&r.key) {
            return false;
        }
        heading.is_none_or(|head| {
            let height = head.3.max(r.rect.3);
            r.rect.1 > head.1
                && r.rect.1 - head.1 <= height * 70
                && (cx(r.rect) - cx(head)).abs() <= (height * 7).max(head.2 / 2)
        })
    });
    rows.sort_by_key(|r| (cy(r.rect), r.rect.0));
    // OCR engines can return the right half of a line first if its letter
    // ascenders sit one pixel higher. Order each baseline left to right.
    let mut start = 0;
    while start < rows.len() {
        let anchor = rows[start].rect;
        let mut end = start + 1;
        while end < rows.len() && cy(rows[end].rect) - cy(anchor) <= anchor.3 / 2 {
            end += 1;
        }
        rows[start..end].sort_by_key(|r| r.rect.0);
        start = end;
    }
    // A sign may occupy its own OCR box. Compact keys discard punctuation,
    // so bind the sign to the number before matching either fragment alone.
    // Never guess whether two separate digit runs form a larger roll.
    for i in 1..rows.len() {
        let (left, right) = rows.split_at_mut(i);
        let prev = &mut left[i - 1];
        let next = &mut right[0];
        let h = prev.rect.3.max(next.rect.3);
        if (cy(prev.rect) - cy(next.rect)).abs() > h / 2
            || !follows(prev.rect, next.rect, prev.rect)
            || !next.raw.trim_start().starts_with(|c: char| c.is_ascii_digit())
        {
            continue;
        }
        let token = prev.raw.split_whitespace().next_back().unwrap_or("");
        if matches!(token, "-" | "+") {
            let sign = token.as_bytes()[0] as char;
            prev.raw.truncate(prev.raw.trim_end().len() - 1);
            next.raw = format!("{sign}{}", next.raw.trim_start());
        } else if !token.is_empty()
            && token.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b',' | b'?'))
        {
            next.raw.insert(0, '?');
        }
    }
    let mut used = vec![false; rows.len()];
    let mut hits = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if used[i] {
            continue;
        }
        let pool = scope(&rows, row.rect);
        let mut total = row.rect;
        let mut last = row.rect;
        let mut group = vec![i];
        let mut raw = row.raw.clone();
        let mut best = identify(&raw, total, pool).map(|hit| (hit, 1));
        let mut rejected = 0;
        for (j, next) in rows.iter().enumerate().skip(i + 1) {
            if group.len() == 7 || raw.len() > 640 || next.rect.1 > last.1 + 4 * last.3 {
                break;
            }
            if used[j] || !follows(last, next.rect, total) {
                continue;
            }
            group.push(j);
            raw.push(' ');
            raw.push_str(&next.raw);
            last = next.rect;
            total = union(total, last);
            // A complete two-stat option takes precedence over an otherwise
            // valid single-stat match of its first line.
            if let Some(hit) = identify(&raw, total, pool) {
                best = Some((hit, group.len()));
            } else if TABLE.contains_key(&compact(&line(&raw).key))
                || (best.as_ref().is_some_and(|(_, n)| *n + 1 == group.len())
                    && matches!(
                        next.raw
                            .split_whitespace()
                            .next()
                            .unwrap_or_default()
                            .to_ascii_lowercase()
                            .as_str(),
                        "for"
                            | "while"
                            | "with"
                            | "when"
                            | "if"
                            | "against"
                            | "during"
                            | "on"
                            | "in"
                            | "per"
                            | "to"
                            | "from"
                            | "after"
                            | "at"
                            | "by"
                            | "of"
                    ))
            {
                // The qualifier is part of this option. Never fall back to a
                // generic substring when the complete option fails its bounds.
                rejected = group.len();
                best = None;
            }
        }
        if best.is_none() {
            for &j in &group[..rejected] {
                used[j] = true;
            }
        }
        if let Some((mut hit, n)) = best {
            // A letter read as a digit, or vice versa, is visibly marked as
            // uncertain even if the corrected number fits only one range.
            if !hit.ambiguous && group[..n].iter().any(|&j| rows[j].corrected) {
                hit.text = display_caption(&hit.text, true);
                hit.ambiguous = true;
                hit.position = None;
            }
            for &j in &group[..n] {
                used[j] = true;
            }
            if !hits.iter().any(|old: &Hit| {
                old.range == hit.range
                    && (cx(old.rect) - cx(hit.rect)).abs() < hit.rect.3 / 2
                    && (cy(old.rect) - cy(hit.rect)).abs() < hit.rect.3 / 2
            }) {
                hits.push(hit);
            }
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(s: &str, x: i32, y: i32, w: i32) -> (String, i32, i32, i32, i32) {
        (s.into(), x, y, w, 20)
    }
    fn one(text: &str) -> Hit {
        let hits = match_lines(&[row(text, 120, 300, 320)]);
        assert_eq!(hits.len(), 1, "{text}");
        hits.into_iter().next().unwrap()
    }

    #[test]
    fn overlap_is_separate_and_scope_is_visible_only() {
        let text = "12% increased Cooldown Recovery Rate";
        let both = one(text);
        assert_eq!(both.range, "8–12% / 10–18%");
        assert!(both.ambiguous && both.text.starts_with('?'));
        let one_pool = match_lines(&[
            row("Heart of the Well", 160, 110, 240),
            row(text, 120, 300, 320),
        ]);
        assert_eq!(one_pool[0].range, "10–18%");
        assert!(!one_pool[0].ambiguous);
        assert_eq!(one("2% increased Cooldown Recovery Rate").range, "2–3%");
        assert_eq!(
            one("3% increased Cooldown Recovery Rate").range,
            "2–3% / 3–5%"
        );
        assert_eq!(
            one("25% increased Warcry Cooldown Recovery Rate").range,
            "17–25% / 25–31%"
        );
    }

    #[test]
    fn wrapped_and_split_ocr_words_and_numbers() {
        let hits = match_lines(&[
            row("Recovery Rate", 190, 326, 170),
            row("Minions have l5 % increased Coold0wn", 95, 300, 360),
            row("+ 4O％", 140, 402, 54),
            row("to Fire Resistance", 198, 400, 200),
        ]);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].range, "12–20%");
        assert_eq!(hits[0].rect, (95, 300, 360, 46));
        assert_eq!(hits[1].range, "36–40%");
        assert_eq!(hits[1].rect, (140, 400, 258, 22));
        assert_eq!(one("16% increased CooIdown Recovery Rate").range, "10–18%");
    }

    #[test]
    fn detached_signs_and_digit_fragments_cannot_create_positive_rolls() {
        let check = |prefix: &str| match_lines(&[
            row(prefix, 100, 200, 16),
            row("17% increased Cooldown Recovery Rate", 119, 200, 330),
        ]);
        for prefix in ["−", "-", "1", "?", "."] {
            assert!(check(prefix).is_empty(), "{prefix}");
        }
        assert_eq!(check("+")[0].position, Some(0.875));
        assert_eq!(match_lines(&[
            row("124% increased Chaos Damage Enemies you Curse have", 20, 200, 400),
            row("−", 424, 200, 12),
            row("6% to Chaos Resistance", 439, 200, 190),
        ])[0].range, "100–160% · -8–-5%");
    }

    #[test]
    fn preserve_each_component_and_hybrid_context() {
        let hits = match_lines(&[
            row("8% increased Armour", 154, 200, 252),
            row("5% increased Spell Damage", 134, 225, 292),
            row("Adds 1 to 4 Fire Damage", 120, 312, 320),
            row("25% reduced Attribute Requirements", 120, 377, 320),
        ]);
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].range, "5–10% · 4–8%");
        assert_eq!(hits[0].rect, (134, 200, 292, 45));
        assert_eq!(hits[1].range, "1–2 · 3–5");
        assert_eq!(hits[2].range, "Fixed");
        assert_eq!(
            one("124% increased Chaos Damage Enemies you Curse have −6% to Chaos Resistance").range,
            "100–160% · -8–-5%"
        );
        assert_eq!(one("Regenerate 1,25% of maximum Life per Second if you've used a Life Flask in the past 10 seconds").range,"1–1.5%");
    }

    #[test]
    fn reject_unconfirmed_numbers_and_unrelated_rows() {
        for s in [
            "19% increased Cooldown Recovery Rate",
            "1?% increased Cooldown Recovery Rate",
            "12 increased Cooldown Recovery Rate",
            "I% increased Cooldown Recovery Rate",
            "16% increased Minion Cooldown Recovery",
            "12% increased Cooldown Recovery Rate for Attack Spells",
            "Gain 4% of Damage as Extra Chaos Damage",
            "Regenerate 1.25% of maximum Life per Second if you've used a Life Flask in the past 9 seconds",
            "124% increased Chaos Damage Enemies you Curse have 6% to Chaos Resistance",
            "Adds 1 to 120 Fire Damage",
            "Healing: 30 life",
        ] {
            assert!(match_lines(&[row(s,20,100,300)]).is_empty(),"{s}");
        }
        assert!(match_lines(&[
            row("16% increased Cooldown", 20, 100, 300),
            row("Recovery Rate", 60, 200, 220),
            row("+36% to Fire Resistance", i32::MAX, 123, 100),
        ])
        .is_empty());
    }

    #[test]
    fn skip_ordinary_tooltip_and_far_side_column() {
        let hits = match_lines(&[
            row("THE WELL OF SOULS", 440, 50, 280),
            row("Item Level: 83", 800, 100, 140),
            row("+38% to Fire Resistance", 740, 180, 260),
            row("2% increased Cooldown Recovery Rate", 380, 330, 400),
            row("+78 to maximum Life", 30, 431, 250),
        ]);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].range, "2–3%");
        let tooltip_only = match_lines(&[
            row("Requires Level 80", 210, 110, 190),
            row("+38% to Fire Resistance", 165, 200, 280),
        ]);
        assert!(tooltip_only.is_empty());
    }

    #[test]
    fn invalid_qualified_lines_cannot_turn_into_generic_rolls() {
        for (a, b) in [
            ("Minions have", "10% increased Cooldown Recovery Rate"),
            ("12% increased Cooldown Recovery Rate", "for throwing Traps"),
            (
                "17% increased Cooldown Recovery Rate",
                "while holding a Shield",
            ),
        ] {
            let hits = match_lines(&[
                row(a, 100, 200, 320),
                row(b, 100, 224, 320),
                row("+40% to Fire Resistance", 100, 312, 320),
            ]);
            assert_eq!(hits.len(), 1, "{a} {b}");
            assert_eq!(hits[0].range, "36–40%");
        }
        let valid = match_lines(&[
            row("9% increased Cooldown Recovery Rate", 100, 200, 320),
            row("for throwing Traps", 100, 224, 320),
        ]);
        assert_eq!(valid[0].range, "6–10%");
    }

    #[test]
    fn numeric_substitutions_are_never_silent() {
        let clean = one("17% increased Cooldown Recovery Rate");
        assert!(!clean.ambiguous);
        assert_eq!(clean.text, "Cooldown recovery");
        assert_eq!(clean.position, Some(0.875));
        let uncertain = one("I7% increased Cooldown Recovery Rate");
        assert!(uncertain.ambiguous && uncertain.text.starts_with('?'));
        assert_eq!(uncertain.range, clean.range);
        assert!(uncertain.position.is_none());
        assert!(one("12% increased Cooldown Recovery Rate")
            .position
            .is_none());
        assert!(one("25% reduced Attribute Requirements").position.is_none());
        assert!(one("Adds 1 to 4 Fire Damage").position.is_none());
        assert_eq!(one("+36% to Fire Resistance").position, Some(0.0));
        assert_eq!(one("+40% to Fire Resistance").position, Some(1.0));
        assert_eq!(one("Minions Revive 8% faster").text, "Minion revive");
        assert_eq!(
            one("Gain 10% of Damage as Extra Chaos Damage").text,
            "Extra chaos"
        );
    }

    #[test]
    fn positive_weight_well_ranges_recognize_synthetic_endpoints() {
        let range = Regex::new(r"\((\d+(?:\.\d+)?)-(\d+(?:\.\d+)?)\)").unwrap();
        let mut tested = 0;
        for record in SPECIAL.lines() {
            let fields: Vec<_> = record.split('\t').collect();
            let [_, pool, _, _, _, "1", effect] = fields.as_slice() else {
                continue;
            };
            if pool.starts_with("Genesis") || *pool == "Radius jewel" || !range.is_match(effect) {
                continue;
            }
            for replacement in ["$1", "$2"] {
                let visible = range.replace_all(effect, replacement).replace('|', " ");
                let found = match_lines(&[row(&visible, 120, 300, 390)]);
                assert_eq!(found.len(), 1, "{visible}");
            }
            tested += 1;
        }
        assert_eq!(tested, 359);
    }

    #[test]
    fn supplemental_rows_round_trip() {
        let normal = TABLE
            .values()
            .flatten()
            .filter(|rule| matches!(rule.pool, "E" | "J"))
            .count();
        assert_eq!(normal, 1397);
        for rule in TABLE.values().flatten() {
            assert!(rule.range.chars().count() <= 30, "{}", rule.range);
            assert!(!rule.label.is_empty());
        }
    }

    #[test]
    fn hybrid_titles_follow_the_displayed_ranges() {
        for (effect, title, expected) in [
            (
                "8% increased maximum Energy Shield 7% increased Spell Damage",
                "ES + spell damage",
                "5–10% · 4–8%",
            ),
            (
                "6% increased Cold Damage Damage Penetrates 5% Cold Resistance",
                "Cold + penetration",
                "4–8% · 4–7%",
            ),
            (
                "Minions have 7% increased maximum Life Minions have 4% increased Area of Effect",
                "Minion life + area",
                "4–8% · 3–6%",
            ),
            ("Adds 1 to 4 Fire Damage", "Fire damage", "1–2 · 3–5"),
            (
                "124% increased Chaos Damage Enemies you Curse have −6% to Chaos Resistance",
                "Chaos + cursed res",
                "100–160% · -8–-5%",
            ),
        ] {
            let hit = one(effect);
            assert_eq!(
                (hit.text.as_str(), hit.range.as_str()),
                (title, expected),
                "{effect}"
            );
            assert_eq!(hit.position, None);
        }
    }

    #[test]
    fn every_multi_roll_caption_fits_even_when_marked_as_uncertain() {
        let mut triples = 0;
        for rule in TABLE
            .values()
            .flatten()
            .filter(|rule| rule.range.contains('·'))
        {
            for marked in [false, true] {
                let label = display_caption(&rule.label, marked);
                assert!(
                    label.chars().count() <= 18 && !label.contains('…'),
                    "{} / {label}",
                    rule.range
                );
            }
            if rule.range.matches('·').count() == 2 {
                triples += 1;
                assert_eq!(rule.label.matches('+').count(), 2, "{}", rule.label);
            }
        }
        assert!(triples > 0);
    }
}
