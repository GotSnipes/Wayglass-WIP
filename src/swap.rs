//! Compare displayed, unconditional resistance modifiers, in percentage points.
//! Project decreases against the imported PoB2 overcap where it is available.
use crate::{
    passives::{Gear, Review},
    trade,
};
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};

pub const ELEMENTS: [&str; 4] = ["Fire", "Cold", "Lightning", "Chaos"];

#[derive(Clone, Debug)]
pub struct Comparison {
    pub slot: String,
    /// Validated category, including class-only armour and jewellery.
    pub category: &'static str,
    /// A different weapon type can change which other items remain equipped.
    pub preview_only: bool,
    pub rolls: Vec<crate::rolls::Row>,
    pub equipped: String,
    pub candidate: String,
    pub before: [i32; 4],
    pub after: [i32; 4],
    pub delta: [i32; 4],
    /// A true flag means a subtotal only. Never show that change as definitive.
    pub partial: [bool; 4],
    pub notes: Vec<String>,
    // Cap changes, scaled rolls and unusable items cannot be treated as simple
    // changes to PoB's uncapped total. Preserve the direct item comparison.
    stable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Loss {
    pub overcap: i32,
    pub effective: i32,
}

// PoB2 CalcDefence.lua exports ResistOverCap = max(0, total - cap).
// Overcap is shared by all slots. Spend it once on a net decrease. On a
// gain, a zero overcap does not distinguish being at cap from below it.
// Use the imported snapshot only, independent of manual Defences edits.
pub(super) fn losses<'a>(
    review: &Review,
    changes: impl IntoIterator<Item = &'a Comparison>,
) -> [Option<Loss>; 4] {
    let mut net = [Some(0i32); 4];
    for item in changes {
        if item.preview_only || !item.stable {
            return [None; 4];
        }
        for (i, sum) in net.iter_mut().enumerate() {
            *sum = sum
                .filter(|_| !item.partial[i])
                .and_then(|n| n.checked_add(item.delta[i]));
        }
    }
    std::array::from_fn(|i| {
        let delta = net[i].filter(|&v| v < 0)?;
        let over = review.pob.overcap[i]?;
        // PoB truncates both total and cap before computing the difference.
        if !(0.0..=10_000.0).contains(&over) || over.fract() != 0.0 {
            return None;
        }
        let overcap = over as i32;
        let mut effective = (delta.checked_neg()? - overcap).max(0);
        if i == 3
            && (review.defence.is_some_and(|v| v[9] == 1)
                || review.active_nodes.iter().any(|(id, _)| *id == 56349)
                || review.keystones.iter().any(|s| s == "Chaos Inoculation"))
        {
            return None;
        }
        if let Some(base) = review.defence {
            let resist = base[i + 3];
            if !(-200..=90).contains(&resist) {
                return None;
            }
            effective = effective.min(resist + 200);
        } else if effective > 0 {
            // Missing character totals also hide proximity to the -200% floor.
            return None;
        }
        Some(Loss { overcap, effective })
    })
}

// PoB puts the active off-hand, quiver, etc. in Weapon 2. Match the
// actual base category, not a guessed hand or an inactive weapon set.
static HANDS: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("../data/trade/items.tsv")
        .lines()
        .filter_map(|s| {
            let mut fields = s.split('\t');
            let base = fields.next()?;
            let namespace = fields.next()?;
            let category = fields.nth(1)?;
            (namespace == "ITEM" && hand(category)).then_some((base, category))
        })
        .collect()
});

fn hand(category: &str) -> bool {
    category.starts_with("weapon.")
        || matches!(
            category,
            "armour.shield" | "armour.buckler" | "armour.focus" | "armour.quiver"
        )
}

// A copied reference is held in memory only. Give it a distinct internal
// slot so the PoB import limit cannot be mistaken for a tooltip limit.
const SAVED_WEAPON: &str = "Saved weapon";

fn active_hand(g: &Gear) -> Option<&'static str> {
    match g.slot.as_str() {
        "Weapon 1" | "Weapon 2" | SAVED_WEAPON => HANDS.get(g.base.as_str()).copied(),
        _ => None,
    }
}

#[derive(Clone, Copy)]
enum Slot {
    Single(&'static str),
    Ring,
    Hand(&'static str),
}

impl Slot {
    fn matches(self, g: &Gear) -> bool {
        match self {
            Self::Single(slot) => g.slot == slot,
            Self::Ring => matches!(g.slot.as_str(), "Ring 1" | "Ring 2" | "Ring 3"),
            Self::Hand(category) => active_hand(g) == Some(category),
        }
    }
}

struct Candidate<'a> {
    slot: Slot,
    pub category: &'static str,
    name: String,
    body: Vec<&'a str>,
    unusable: bool,
}

// Price, Compare and Plan must agree about where an item ends, even with
// a multi-line stash note. Preserve line breaks for paired condition checks.
pub(crate) fn clean_tooltip(text: &str) -> String {
    text.trim()
        .trim_start_matches('\u{feff}')
        .replace('\u{200b}', "")
        .replace(['−', '–'], "-")
        .replace(['\u{a0}', '\u{202f}'], " ")
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take_while(|line| {
            let lower = line.to_ascii_lowercase();
            !lower.starts_with("note:")
                && !lower.starts_with("~price")
                && !lower.starts_with("~b/o")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
fn candidate(copied: &str) -> Result<Candidate<'_>, &'static str> {
    let invalid = "Copy one complete English equipment item.";
    let item = trade::parse(copied).map_err(|_| invalid)?;
    if !item.identified {
        return Err("Identify the item before comparing it.");
    }
    if !matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare" | "Unique") {
        return Err(invalid);
    }
    let mut lines = copied
        .trim()
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take_while(|line| {
            !starts_with_any(&line.to_ascii_lowercase(), &["note:", "~price", "~b/o"])
        })
        .peekable();
    let class = lines.peek().and_then(|s| s.strip_prefix("Item Class: "));
    if class.is_some() {
        lines.next();
    }
    lines.next(); // rarity, already validated by trade::parse
    let unusable = lines
        .peek()
        .is_some_and(|s| s.starts_with("You cannot use this item"));
    if unusable {
        lines.next();
        lines.next_if_eq(&"--------");
    }
    let body: Vec<_> = lines.skip_while(|s| *s != "--------").skip(1).collect();
    if !body.iter().any(|s| *s != "--------") {
        return Err(invalid);
    }
    // Every advanced affix heading needs its own effect, even if an earlier
    // modifier was complete. A note, property or status cannot supply it.
    for (i, header) in body.iter().enumerate() {
        if !header.starts_with('{') {
            continue;
        }
        let Some(&effect) = body.get(i + 1) else {
            return Err(invalid);
        };
        if !header.ends_with('}')
            || effect.starts_with(['{', '('])
            || matches!(
                effect,
                "--------"
                    | "Corrupted"
                    | "Twice Corrupted"
                    | "Double Corrupted"
                    | "Mirrored"
                    | "Sanctified"
                    | "Split"
            )
            || (effect.contains(':')
                && !starts_with_any(effect, &["Bonded:", "Grants Skill:"])
                && !(effect.ends_with(':') && conditional(&effect.to_ascii_lowercase())))
        {
            return Err(invalid);
        }
    }
    // A clipped tooltip can end just after the item level or an advanced
    // modifier heading. That does not establish a zero-resistance item.
    if item.rarity != "Normal"
        && !body.iter().any(|s| {
            !s.starts_with(['{', '('])
                && !s.starts_with("Requires ")
                && (!s.contains(':') || s.starts_with("Bonded:"))
                && (s.bytes().any(|c| c.is_ascii_digit())
                    || s.contains("Resistance")
                    || *s == "Bow Attacks fire an additional Arrow")
        })
    {
        return Err(invalid);
    }
    // A newly released base can still have an unambiguous equipment class.
    // Weapon compatibility always needs an exact dictionary category.
    let category = match class {
        Some("Rings") => "accessory.ring",
        Some("Amulets") => "accessory.amulet",
        Some("Belts") => "accessory.belt",
        Some("Helmets") => "armour.helmet",
        Some("Body Armours") => "armour.chest",
        Some("Gloves") => "armour.gloves",
        Some("Boots") => "armour.boots",
        _ => item.category,
    };
    if !item.category.is_empty() && category != item.category {
        return Err(invalid);
    }
    let slot = match category {
        "accessory.ring" => Slot::Ring,
        "accessory.amulet" => Slot::Single("Amulet"),
        "accessory.belt" => Slot::Single("Belt"),
        "armour.helmet" => Slot::Single("Helmet"),
        "armour.chest" => Slot::Single("Body Armour"),
        "armour.gloves" => Slot::Single("Gloves"),
        "armour.boots" => Slot::Single("Boots"),
        c if hand(c) => Slot::Hand(c),
        _ => return Err("Compare armour, jewellery or a recognized weapon."),
    };
    Ok(Candidate {
        slot,
        category,
        name: trade::display_text(&item.name),
        body,
        unusable,
    })
}

#[cfg(test)]
fn supported(copied: &str) -> bool {
    kind(copied).is_some()
}
pub fn kind(copied: &str) -> Option<&'static str> {
    if copied.len() > 128 * 1024 {
        return None;
    }
    candidate(&normalize_clip(copied)).ok().map(|c| c.category)
}
fn normalize_clip(text: &str) -> String {
    text.replace('\u{200b}', "")
        .replace(['−', '–'], "-")
        .replace(['\u{a0}', '\u{202f}'], " ")
}
pub fn weapon_reference(copied: &str) -> Option<Review> {
    let parsed = trade::parse(copied).ok()?;
    let clean = normalize_clip(copied);
    let item = candidate(&clean).ok()?;
    if !item.category.starts_with("weapon.")
        || HANDS.get(parsed.base.as_str()) != Some(&item.category)
        || item.body.len() > 100
    {
        return None;
    }
    Some(Review {
        gear: vec![Gear {
            slot: SAVED_WEAPON.into(),
            name: item.name,
            base: parsed.base,
            lines: item.body.into_iter().map(String::from).collect(),
            ..Default::default()
        }],
        ..Default::default()
    })
}

const ELEMENTAL: u8 = 0b0111;
const ALL: u8 = 0b1111;
const TYPES: [&str; 4] = ["fire", "cold", "lightning", "chaos"];

// The number outside parentheses is the actual roll. Never use an
// endpoint of an unresolved PoB range such as +(20-30)%.
static DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([+-]?[0-9]{1,3})(?:\([+-]?[0-9]+(?:-[+-]?[0-9]+)?\))?% to (.+) resistances?$")
        .unwrap()
});
static MAXIMUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bmaximum (?:all )?(?:(?:elemental|fire|cold|lightning|chaos) )?resistances?\b")
        .unwrap()
});
// These rolls use resistance to scale another stat. Require the whole
// modifier so additional effects still get the usual uncertainty checks.
static RESISTANCE_AS_INPUT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:ice crystals have [0-9]+(?:\([0-9]+-[0-9]+\))?% (?:increased|reduced) ",
        r"maximum life per 5% cold resistance you have",
        r"|convert [0-9]+(?:\([0-9]+-[0-9]+\))?% of maximum life to twice as much ",
        r"armour per 1% chaos resistance above 0%)$"
    ))
    .unwrap()
});

fn direct(line: &str) -> Option<(i32, u8)> {
    let cap = DIRECT.captures(line)?;
    let amount = cap[1].parse().ok()?;
    let mask = match &cap[2] {
        "all elemental" | "elemental" => ELEMENTAL,
        "all" => ALL,
        types => {
            let mut mask = 0;
            for name in types.split(" and ") {
                let i = TYPES.iter().position(|s| *s == name)?;
                if mask & (1 << i) != 0 {
                    return None;
                }
                mask |= 1 << i;
            }
            mask
        }
    };
    Some((amount, mask))
}

fn affected(line: &str) -> u8 {
    let scan = |s: &str| {
        let mut mask = if s.contains("elemental") {
            ELEMENTAL
        } else {
            0
        };
        for (i, name) in TYPES.iter().enumerate() {
            if s.contains(name) {
                mask |= 1 << i;
            }
        }
        if s.contains("all resistance") || s.ends_with(" all") {
            ALL
        } else {
            mask
        }
    };
    let mut head = line;
    for marker in [" per ", " with a ", " with an ", " for each ", " against "] {
        if let Some((before, _)) = head.split_once(marker) {
            head = before;
        }
    }
    let mask = scan(head);
    if mask != 0 {
        return mask;
    }
    let fallback = scan(line);
    if fallback == 0 {
        ALL
    } else {
        fallback
    }
}

fn normalize(raw: &str) -> (String, bool) {
    let mut text = trade::display_text(raw)
        .replace(['−', '–'], "-")
        .replace('\u{200b}', "");
    let capitalized = text.trim_start().starts_with(char::is_uppercase);
    text.make_ascii_lowercase();
    let mut line = text.trim_end_matches(" — unscalable value");
    while let Some((body, tag)) = line.rsplit_once(" (") {
        if !matches!(
            tag,
            "implicit)"
                | "explicit)"
                | "enchant)"
                | "crafted)"
                | "rune)"
                | "fractured)"
                | "desecrated)"
                | "mutated)"
                | "augmented)"
                | "soul core)"
        ) {
            break;
        }
        line = body;
    }
    (line.to_owned(), capitalized)
}

fn starts_with_any(line: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|s| line.starts_with(s))
}

pub(crate) fn conditional(line: &str) -> bool {
    starts_with_any(
        line,
        &[
            "while ",
            "when ",
            "per ",
            "for each ",
            "for every ",
            "if ",
            "during ",
            "unless ",
        ],
    )
}

#[derive(Default)]
struct Totals {
    values: [i32; 4],
    unknown: u8,
    cap: bool,
    scaling: bool,
}

impl Totals {
    fn read<'a>(lines: impl Iterator<Item = &'a str>) -> Self {
        let mut result = Self::default();
        let mut lines = lines.map(normalize).peekable();
        let mut preceded_by_condition = false;
        while let Some((line, _)) = lines.next() {
            let conditional_prefix = preceded_by_condition;
            // A leading condition can wrap before its roll without punctuation.
            // Suffix conditions already consumed below never reach this branch.
            preceded_by_condition = conditional(&line);
            if line.starts_with('{') || line.starts_with("note:") || line.starts_with("requires:") {
                continue;
            }
            if line.contains("effect of socketed")
                || line.contains("modifier magnitudes")
                || line.starts_with("quality (resistance")
                || (line.contains("bonuses gained from") && line.contains("equipped"))
            {
                result.scaling = true;
                continue;
            }
            // Bonded changes activation, not the recipient. A conditional
            // minion bonus must not hide a known loss of player resistance.
            let recipient = line
                .trim_start_matches("(unresolved) ")
                .trim_start_matches("bonded:")
                .trim_start();
            if !line.contains("resistance")
                || starts_with_any(
                    recipient,
                    &[
                        "minions ",
                        "minions' ",
                        "allies ",
                        "companions ",
                        "enemies ",
                        "totems ",
                        "your hits treat ",
                    ],
                )
                || RESISTANCE_AS_INPUT.is_match(recipient)
                || line.contains("penetrat")
                || line.contains(" of enemies")
                || line.contains("enemy monster")
                || line.contains("increased by uncapped")
                || line.contains("exposure on hit")
            {
                continue;
            }
            if MAXIMUM.is_match(&line) {
                result.cap = true;
                continue;
            }
            if let Some((amount, mask)) = direct(&line) {
                // A suffix can name a different resistance as the condition.
                // Consume it here so it does not become a second modifier.
                // A comma or colon introduces the following roll instead.
                let suffix =
                    lines.next_if(|(next, _)| conditional(next) && !next.ends_with([',', ':']));
                // A capitalized condition between rolls can introduce the next
                // one as well. Keep both uncertain rather than guessing.
                preceded_by_condition |= matches!(suffix, Some((_, true)));
                if conditional_prefix || suffix.is_some() {
                    result.unknown |= mask;
                    continue;
                }
                for (i, value) in result.values.iter_mut().enumerate() {
                    if mask & (1 << i) != 0 {
                        *value += amount;
                    }
                }
            } else {
                // Unrolled ranges, bonded bonuses, charge scaling, overrides,
                // and any unrecognized wording are never counted as permanent.
                result.unknown |= affected(&line);
            }
        }
        result
    }
}

fn external_scaling(review: &Review, slot: Slot) -> bool {
    let relevant = match slot {
        Slot::Ring => "ring",
        Slot::Single("Amulet") => "amulet",
        Slot::Hand("armour.quiver") => "quiver",
        _ => return false,
    };
    review.gear.iter().flat_map(|g| &g.lines).any(|s| {
        let line = s.to_ascii_lowercase();
        line.contains("bonuses gained from") && line.contains(relevant)
    })
}

pub fn compare(review: &Review, copied: &str) -> Result<Vec<Comparison>, &'static str> {
    if copied.len() > 128 * 1024 {
        return Err("Item too long.");
    }
    let clean = normalize_clip(copied);
    let item = candidate(&clean)?;
    let after = Totals::read(item.body.iter().copied());
    let scaled = after.scaling || external_scaling(review, item.slot);
    let mut options = Vec::new();
    // Prefer exact categories across both hands before considering previews.
    // A different weapon type is useful for inspecting the two items, but
    // the resulting off-hand and passive requirements are not known.
    let preview_only =
        item.category.starts_with("weapon.") && !review.gear.iter().any(|g| item.slot.matches(g));
    for gear in review.gear.iter().filter(|g| {
        if preview_only {
            active_hand(g).is_some_and(|category| category.starts_with("weapon."))
        } else {
            item.slot.matches(g)
        }
    }) {
        let before = Totals::read(gear.lines.iter().map(String::as_str));
        let mut notes = Vec::new();
        if preview_only {
            notes.push("Different weapon type. Preview only. Check both hands in PoB2.".into());
        }
        let mut unknown = before.unknown | after.unknown;
        let saved_weapon = gear.slot == SAVED_WEAPON;
        // The import keeps at most 24 lines per item. At that boundary we
        // cannot prove the exported item has no extra lines.
        if crate::passives::properties_only(&gear.lines)
            || (!saved_weapon && gear.lines.len() >= 24)
            || gear.lines.iter().any(|s| s.starts_with("Unidentified"))
        {
            unknown = ALL;
            notes.push("Equipped modifiers may be incomplete.".into());
        }
        if (before.unknown | after.unknown) != 0 {
            notes.push("Conditional or unclear modifiers excluded.".into());
        }
        if item.unusable {
            notes.push("The game marks this item unusable.".into());
        }
        if before.cap || after.cap {
            notes.push("Maximum resistance changes excluded.".into());
        }
        if before.scaling || scaled {
            notes.push("Modifier scaling can change the result.".into());
        }
        options.push(Comparison {
            // Keep the original hand selection stable when the reference is cleared.
            slot: if saved_weapon {
                "Weapon 1".into()
            } else {
                gear.slot.clone()
            },
            category: item.category,
            preview_only,
            rolls: crate::rolls::compare_with_source(
                item.category,
                &gear.lines,
                &item.body,
                saved_weapon,
            ),
            equipped: trade::display_text(&gear.name),
            candidate: item.name.clone(),
            before: before.values,
            after: after.values,
            delta: std::array::from_fn(|i| after.values[i] - before.values[i]),
            partial: std::array::from_fn(|i| unknown & (1 << i) != 0),
            notes,
            stable: !(item.unusable || before.cap || after.cap || before.scaling || scaled),
        });
    }
    if options.is_empty() {
        return Err("No matching equipped item in the imported build.");
    }
    options.sort_by(|a, b| a.slot.cmp(&b.slot));
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(slot: &str, base: &str, mods: &str) -> Gear {
        Gear {
            slot: slot.into(),
            name: format!("Old {base}"),
            base: base.into(),
            lines: mods.lines().map(String::from).collect(),
            ..Gear::default()
        }
    }

    fn snapshot(gear: Vec<Gear>) -> Review {
        Review {
            gear,
            defence: Some([1900, 500, 2000, 75, 75, 75, 50, 0, 0, 0]),
            ..Review::default()
        }
    }

    fn ring(mods: &str) -> String {
        format!("Item Class: Rings\nRarity: Rare\nVortex Star\nGold Ring\n--------\nItem Level: 82\n--------\n{mods}")
    }

    #[test]
    fn imported_overcap_absorbs_losses_before_character_resistance_falls() {
        let mut r = snapshot(vec![gear("Ring 1", "Ruby Ring", "+20% to all Resistances")]);
        r.pob.overcap = [Some(27.), Some(20.), Some(6.), Some(0.)];
        let rows = compare(&r, &ring("+28 to maximum Life")).unwrap();
        let result = losses(&r, &rows);
        assert_eq!(
            result.map(|s| s.map(|v| v.effective)),
            [Some(0), Some(0), Some(14), Some(20)]
        );
        assert_eq!(result[2].unwrap().overcap, 6);
        r.defence.as_mut().unwrap()[6] = -198;
        assert_eq!(losses(&r, &rows)[3].unwrap().effective, 2);
        r.defence.as_mut().unwrap()[9] = 1;
        assert_eq!(losses(&r, &rows)[3], None);
        let gains = compare(&r, &ring("+30% to all Resistances")).unwrap();
        assert_eq!(losses(&r, &gains), [None; 4]);
    }

    #[test]
    fn incomplete_or_modified_totals_do_not_predict_effective_losses() {
        let mut r = snapshot(vec![gear("Ring 1", "Ruby Ring", "+20% to all Resistances")]);
        r.pob.overcap = [None, Some(-1.), Some(2.5), Some(f64::NAN)];
        let rows = compare(&r, &ring("+28 to maximum Life")).unwrap();
        assert_eq!(losses(&r, &rows), [None; 4]);
        r.pob.overcap = [Some(4.); 4];
        let partial = compare(&r, &ring("+5% to Cold Resistance while on Low Life")).unwrap();
        assert_eq!(losses(&r, &partial)[1], None);
        assert_eq!(losses(&r, &partial)[0].unwrap().effective, 16);
        for line in [
            "+2% to Maximum Fire Resistance",
            "20% increased effect of socketed Runes",
            "15% increased bonuses gained from equipped Rings",
            "45% increased bonuses gained from right equipped Ring",
        ] {
            let rows = compare(&r, &ring(line)).unwrap();
            assert_eq!(losses(&r, &rows), [None; 4], "{line}");
        }
        r.defence = None;
        assert_eq!(losses(&r, &rows), [None; 4]);
        r.pob.overcap = [Some(20.); 4];
        r.active_nodes.push((56349, "Chaos Inoculation".into()));
        assert_eq!(losses(&r, &rows)[3], None);
        assert_eq!(losses(&r, &rows)[0].unwrap().effective, 0);
    }

    #[test]
    fn losses_are_slot_specific_and_ignore_capped_character_stats() {
        let mut review = snapshot(vec![
            gear("Ring 3", "Gold Ring", "+35 to maximum Life"),
            gear("Ring 2", "Iron Ring", "-9% to Chaos Resistance"),
            gear("Ring 1", "Ruby Ring", "+12% to all Elemental Resistances\n+32% to Fire Resistance\n+7% to Cold and Chaos Resistances"),
            gear("Amulet", "Jade Amulet", "+75% to Cold Resistance"),
        ]);
        let copied = ring("+11% to Cold and Lightning Resistances\n+15% to Fire Resistance");
        let options = compare(&review, &copied).unwrap();
        assert_eq!(options.len(), 3);
        assert!(options
            .iter()
            .all(|s| !s.preview_only && s.category == "accessory.ring"));
        assert_eq!(options[0].slot, "Ring 1");
        assert_eq!(options[0].candidate, "Vortex Star");
        assert_eq!(options[0].equipped, "Old Ruby Ring");
        assert_eq!(options[0].before, [44, 19, 12, 7]);
        assert_eq!(options[0].after, [15, 11, 11, 0]);
        assert_eq!(options[0].delta, [-29, -8, -1, -7]);
        assert_eq!(options[1].delta, [15, 11, 11, 9]);
        assert_eq!(options[2].delta, [15, 11, 11, 0]);
        assert!(options
            .iter()
            .all(|s| s.partial == [false; 4] && s.notes.is_empty()));
        review.defence = None;
        assert_eq!(
            compare(&review, &copied).unwrap()[0].delta,
            options[0].delta
        );
    }

    #[test]
    fn count_implicit_rune_and_explicit_once_each_including_repeats() {
        let copied = ring("{ Implicit Modifier — Resistance }\n+5(4-6)% to all Elemental Resistances\n--------\n+11% to Cold Resistance (rune)\n+11% to Cold Resistance (rune)\n--------\n{ Suffix Modifier \"of the Volcano\" (Tier: 1) }\n+34(30-35)% to [FireResistance|Fire Resistance]\n−8(-10--5)% to Chaos Resistance (fractured)");
        let r = snapshot(vec![gear(
            "Ring 1",
            "Iron Ring",
            "+7% to Fire and Chaos Resistances",
        )]);
        let row = &compare(&r, &copied.replace('\n', "\r\n")).unwrap()[0];
        assert_eq!(row.after, [39, 27, 5, -8]);
        assert_eq!(row.delta, [32, 27, 5, -15]);
        assert_eq!(row.partial, [false; 4]);
    }

    #[test]
    fn positive_and_negative_rolls_cover_every_pair_order() {
        for (i, first) in ELEMENTS.iter().enumerate() {
            for (j, second) in ELEMENTS.iter().enumerate() {
                if i == j {
                    continue;
                }
                let lines = format!(
                    "-13% to {first} and {second} Resistances (implicit)\n+7% to all Resistances"
                );
                let values = Totals::read(lines.lines());
                assert_eq!(values.unknown, 0);
                assert_eq!(
                    values.values,
                    std::array::from_fn(|k| if k == i || k == j { -6 } else { 7 })
                );
            }
        }
    }

    #[test]
    fn ignore_non_player_effects_and_flag_maximum_separately() {
        let s = "Minions have +12% to all Elemental Resistances\nDamage Penetrates 8% Lightning Resistance\nEnemies in your Presence have -15% to Fire Resistance\nAllies in your Presence have +18% to all Elemental Resistances\nArmour is increased by Uncapped Fire Resistance\n+1% to all Maximum Elemental Resistances\n+2% to Maximum Chaos Resistance\n+8% to Cold Resistance";
        let a = Totals::read(s.lines());
        assert!(a.cap);
        assert_eq!(a.values, [0, 8, 0, 0]);
        assert_eq!(a.unknown, 0);
    }

    #[test]
    fn uncertain_lines_never_become_permanent_flat_amounts() {
        for (s, mask) in [
            ("+(20-30)% to Fire Resistance", 1),
            ("(unresolved) +13% to Cold Resistance", 2),
            ("+8% to Lightning Resistance while on Low Life", 4),
            ("+8% to Lightning Resistance while at maximum Energy Shield", 4),
            ("+8% to Lightning Resistance\nwhile on Low Life", 4),
            ("While on Low Life,\n+8% to Lightning Resistance", 4),
            ("Chaos Resistance is Zero", 8),
            ("Bonded: +11% to all Elemental Resistances", 7),
            ("-5% to all Elemental Resistances per Socket filled", 7),
            ("+5% to Fire and Cold Resistances per equipped item with a Lightning Resistance modifier", 3),
            ("+4% to all Resistances for each Corrupted Item Equipped", 15),
            ("+8% to Fire Resistance (while moving)", 1),
            ("+90000000% to Cold Resistance", 2),
            ("You have no Elemental Resistances", 7),
        ] {
            let read = Totals::read(s.lines());
            assert_eq!(read.values, [0; 4], "{s}");
            assert_eq!(read.unknown, mask, "{s}");
        }
    }

    #[test]
    fn uncertainty_is_per_element_and_combines_both_items() {
        let r = snapshot(vec![gear(
            "Ring 2",
            "Iron Ring",
            "(unresolved) +(8-10)% to Fire Resistance\n+15% to Lightning Resistance",
        )]);
        let copied =
            ring("+7% to all Elemental Resistances\n+9% to Chaos Resistance per Socket filled");
        let row = &compare(&r, &copied).unwrap()[0];
        assert_eq!(row.partial, [true, false, false, true]);
        assert_eq!(row.delta[1..3], [7, -8]);
        assert!(!row.notes.is_empty());
    }

    #[test]
    fn no_fabricated_empty_or_complete_equipped_slots() {
        let copied = ring("+10% to Fire Resistance");
        assert!(compare(&Review::default(), &copied).is_err());
        let mut r = snapshot(vec![gear("Ring 1", "Ruby Ring", "")]);
        for lines in [
            vec![],
            vec!["Unidentified".into()],
            vec!["+4 to maximum Life".into(); 24],
        ] {
            r.gear[0].lines = lines;
            let row = &compare(&r, &copied).unwrap()[0];
            assert_eq!(row.partial, [true; 4]);
            assert!(!row.notes.is_empty());
        }
    }

    #[test]
    fn wrapped_prefix_without_punctuation_never_becomes_a_permanent_roll() {
        let r = Totals::read(
            "While on Low Life\n+8% to Cold Resistance\n+10% to Fire Resistance".lines(),
        );
        assert_eq!(r.values, [10, 0, 0, 0]);
        assert_eq!(r.unknown, 0b0010);
        let r = Totals::read(
            "+8% to Cold Resistance\nwhile moving, attacking or casting\n+10% to Fire Resistance"
                .lines(),
        );
        assert_eq!(r.values, [10, 0, 0, 0]);
        assert_eq!(r.unknown, 0b0010);
    }

    #[test]
    fn ambiguous_capitalized_condition_marks_both_neighbors() {
        let r = Totals::read(
            "+9% to Fire Resistance\nWhile on Low Life\n+8% to Cold Resistance\n+4% to Chaos Resistance".lines(),
        );
        assert_eq!(r.values, [0, 0, 0, 4]);
        assert_eq!(r.unknown, 0b0011);
    }

    #[test]
    fn wrapped_resistance_condition_only_marks_the_affected_types() {
        let r = Totals::read("+12% to Cold and Lightning Resistances\nper equipped item with a Fire Resistance Modifier\n+9% to Fire Resistance".lines());
        assert_eq!(r.values, [9, 0, 0, 0]);
        assert_eq!(r.unknown, 0b0110);
        let r = Totals::read(
            "+9% to Fire Resistance\nWhile on Low Life,\n+8% to Cold Resistance".lines(),
        );
        assert_eq!(r.values, [9, 0, 0, 0]);
        assert_eq!(r.unknown, 0b0010);
    }

    #[test]
    fn granted_skill_alone_cannot_validate_a_clipped_wand() {
        let clipped = "Item Class: Wands\nRarity: Rare\nDoom Bite\nWithered Wand\n--------\nGrants Skill: Level 20 Chaos Bolt\n--------\nItem Level: 82";
        assert_eq!(kind(clipped), None);
        assert!(weapon_reference(clipped).is_none());
        let full = format!("{clipped}\n--------\n25% increased Spell Damage");
        assert_eq!(kind(&full), Some("weapon.wand"));
        assert!(weapon_reference(&full).is_some());
    }

    #[test]
    fn complete_saved_bows_keep_all_rolls_beyond_the_import_limit() {
        let bow = "Item Class: Bows\nRarity: Rare\nAsh Wing\nRider Bow\n--------\n\
            Quality: +20% (augmented)\nPhysical Damage: 40-60\nChaos Damage: 5 to 15 (chaos)\n\
            Critical Hit Chance: 5.00%\nAttacks per Second: 1.40\n--------\n\
            Requirements:\nLevel: 65\nDex: 120\n--------\nSockets: S S\n--------\n\
            Item Level: 82\n--------\n{ Implicit Modifier }\n+6 to Dexterity\n--------\n\
            { Prefix Modifier (Tier: 2) }\nAdds 5 to 15 Chaos Damage\n\
            { Suffix Modifier (Tier: 2) }\n+20% to Fire Resistance\n\
            { Suffix Modifier (Tier: 1) }\n+12% to Cold Resistance\n+4 to Strength";
        let other = bow.replace("+20% to Fire", "+25% to Fire");
        for (old, new, change, shown) in [
            (bow, other.as_str(), 5, "+5%"),
            (other.as_str(), bow, -5, "-5%"),
        ] {
            let mut reference = weapon_reference(old).unwrap();
            assert_eq!(reference.gear[0].lines.len(), 24);
            let row = &compare(&reference, new).unwrap()[0];
            assert_eq!(row.slot, "Weapon 1");
            assert_eq!(row.partial, [false; 4]);
            assert_eq!(row.delta[0], change);
            assert!(row
                .rolls
                .iter()
                .any(|r| r.full.contains("Fire Resistance") && r.delta == shown));

            reference.gear[0].slot = "Weapon 1".into();
            let imported = &compare(&reference, new).unwrap()[0];
            assert_eq!(imported.partial, [true; 4]);
            assert!(imported
                .rolls
                .iter()
                .any(|r| r.full.contains("Fire Resistance") && r.delta == "Check"));
        }
        let full = format!("{bow}{}", "\n--------".repeat(76));
        assert!(weapon_reference(&full).is_some());
        assert!(weapon_reference(&format!("{full}\n+10 to Strength")).is_none());
    }

    #[test]
    fn earlier_roll_does_not_complete_a_dangling_affix() {
        let r = snapshot(vec![gear("Ring 1", "Ruby Ring", "+30% to Fire Resistance")]);
        let clipped = ring("+24 to maximum Life\n{ Suffix Modifier (Tier: 1) }");
        for tail in [
            "",
            "\n--------\nCorrupted",
            "\nCorrupted",
            "\nNote: ~price 1 chaos",
            "\nArmour: 125",
            "\n{ Prefix Modifier }\n+5 to Strength",
        ] {
            assert!(compare(&r, &format!("{clipped}{tail}")).is_err());
        }
        let intact = format!("{clipped}\n+25% to Fire Resistance");
        assert_eq!(compare(&r, &intact).unwrap()[0].delta[0], -5);
    }

    #[test]
    fn clipped_rare_tooltips_do_not_claim_a_zero_roll() {
        let r = snapshot(vec![gear("Ring 1", "Ruby Ring", "+30% to Fire Resistance")]);
        for tail in [
            "",
            "\n--------\n{ Suffix Modifier (Tier: 1) }",
            "\n--------\nNote: 20 chaos",
        ] {
            let copied = format!("Item Class: Rings\nRarity: Rare\nMystic Band\nGold Ring\n--------\nItem Level: 82{tail}");
            assert!(!supported(&copied));
            assert!(compare(&r, &copied).is_err());
        }
        let intact = ring("+24 to maximum Life");
        assert_eq!(compare(&r, &intact).unwrap()[0].delta[0], -30);
    }

    #[test]
    fn bonded_minions_do_not_hide_an_equipped_fire_loss() {
        let r = snapshot(vec![gear("Ring 1", "Ruby Ring", "+30% to Fire Resistance\n(unresolved) Bonded: Companions in your Presence have +8% to Chaos Resistance")]);
        let copied = ring("Bonded: Minions have +12% to all Elemental Resistances");
        let row = &compare(&r, &copied).unwrap()[0];
        assert_eq!(row.delta, [-30, 0, 0, 0]);
        assert_eq!(row.partial, [false; 4]);
    }

    #[test]
    fn attacking_hit_rules_do_not_change_player_resistances() {
        let r = snapshot(vec![gear("Ring 1", "Ruby Ring", "+20% to Fire Resistance")]);
        for name in ["Fire", "Cold", "Lightning"] {
            let copied = ring(&format!(
                "Your Hits treat {name} Resistance as 10% higher than actual value"
            ));
            let row = &compare(&r, &copied).unwrap()[0];
            assert_eq!(row.delta, [-20, 0, 0, 0]);
            assert_eq!(row.partial, [false; 4]);
        }
    }

    #[test]
    fn crystal_life_and_armour_scaling_do_not_hide_direct_losses() {
        let r = snapshot(vec![gear(
            "Ring 1",
            "Ruby Ring",
            "+30% to Cold and Chaos Resistances\nConvert 2% of maximum Life to twice as much Armour per 1% Chaos Resistance above 0%",
        )]);
        for direction in ["increased", "reduced"] {
            let copied = ring(&format!(
                "+10% to Cold and Chaos Resistances\nIce Crystals have 10(8-12)% {direction} maximum Life per 5% Cold Resistance you have"
            ));
            let row = &compare(&r, &copied).unwrap()[0];
            assert_eq!(row.delta, [0, -20, 0, -20]);
            assert_eq!(row.partial, [false; 4]);
        }
        let unknown = Totals::read(
            [
                "Ice Crystals have 10% increased maximum Life per 5% Cold Resistance you have while moving",
                "Convert 2% of maximum Life to Chaos Resistance",
            ]
            .into_iter(),
        );
        assert_eq!(unknown.unknown, 0b1010);
    }

    #[test]
    fn unsupported_inputs_do_not_offer_compare() {
        for s in [
            "",
            "Rarity: Normal\nRuby Ring",
            "Rarity: Currency\nChaos Orb\n--------\nStack Size: 1/20",
            "Rarity: Gem\nArc\n--------\nLevel: 20",
            "Rarity: Normal\nWaystone (Tier 15)\n--------\nItem Level: 80",
            "Item Class: Rings\nRarity: Rare\nRuby Ring\n--------\nUnidentified",
            "Item Class: Rings\nRarity: Normal\nIron Cuirass\n--------\nItem Level: 50",
            "Rarity: Normal\nRuby Ring\n--------\nRarity: Magic\nGold Ring",
        ] {
            assert!(!supported(s), "{s}");
        }
    }

    #[test]
    fn equipment_class_fallback_and_explicit_usability_warning() {
        let r = snapshot(vec![gear(
            "Boots",
            "Iron Greaves",
            "+20% to Cold Resistance",
        )]);
        let copied = "Item Class: Boots\nRarity: Rare\nYou cannot use this item. Its stats will be ignored\n--------\nMark of Resistance\nNew Type of Boots\n--------\n+8% to Cold Resistance (rune)";
        let row = &compare(&r, copied).unwrap()[0];
        assert_eq!(row.slot, "Boots");
        assert_eq!(row.category, "armour.boots");
        assert!(!row.preview_only);
        assert_eq!(row.delta, [0, -12, 0, 0]);
        assert_eq!(row.partial, [false; 4]);
        assert!(row.notes.iter().any(|n| n.contains("unusable")));
    }

    #[test]
    fn offhand_checks_recognized_equipped_base() {
        let r = snapshot(vec![
            gear("Weapon 1", "Rider Bow", "+22% to Fire Resistance"),
            gear("Weapon 2", "Blunt Quiver", "+15% to Chaos Resistance"),
        ]);
        let copied =
            "Rarity: Magic\nBlunt Quiver of the Volcano\n--------\n+32% to Fire Resistance";
        let rows = compare(&r, copied).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].slot, "Weapon 2");
        assert_eq!(rows[0].category, "armour.quiver");
        assert!(!rows[0].preview_only);
        assert_eq!(rows[0].delta, [32, 0, 0, -15]);
        assert!(compare(
            &r,
            "Rarity: Normal\nAegis Buckler\n--------\nItem Level: 70"
        )
        .is_err());
    }

    #[test]
    fn exact_weapon_category_takes_priority_in_either_hand() {
        let mut r = snapshot(vec![
            gear("Weapon 1", "Acrid Wand", "+8% to Cold Resistance"),
            gear("Weapon 2", "Chronal Sceptre", "+20% to Fire Resistance"),
        ]);
        r.pob.overcap[0] = Some(5.);
        let copied =
            "Rarity: Magic\nWrath Sceptre of the Volcano\n--------\n+8% to Fire Resistance";
        let rows = compare(&r, copied).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].slot, "Weapon 2");
        assert_eq!(rows[0].category, "weapon.sceptre");
        assert!(!rows[0].preview_only);
        assert_eq!(losses(&r, &rows)[0].unwrap().effective, 7);

        r.gear[1] = gear("Weapon 2", "Dueling Wand", "+4% to Cold Resistance");
        let rows = compare(
            &r,
            "Rarity: Normal\nWithered Wand\n--------\nItem Level: 70",
        )
        .unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .all(|s| s.category == "weapon.wand" && !s.preview_only));
    }

    #[test]
    fn different_weapon_types_show_raw_rolls_without_character_projection() {
        let mut r = snapshot(vec![
            gear("Weapon 2", "Chronal Sceptre", "+9% to Chaos Resistance"),
            gear("Weapon 1", "Acrid Wand", "+20% to Fire Resistance"),
            gear("Weapon 1 Swap", "Rider Bow", "+30% to Fire Resistance"),
        ]);
        r.pob.overcap = [Some(0.); 4];
        let copied = "Item Class: Bows\nRarity: Rare\nStorm Song\nRider Bow\n--------\n+8% to Fire Resistance";
        let rows = compare(&r, copied).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].slot, "Weapon 1");
        assert_eq!(rows[1].slot, "Weapon 2");
        assert_eq!(rows[0].delta, [-12, 0, 0, 0]);
        assert_eq!(rows[1].delta, [8, 0, 0, -9]);
        for row in &rows {
            assert_eq!(row.category, "weapon.bow");
            assert!(row.preview_only);
            assert!(row.notes.iter().any(|n| n.contains("Preview only")));
            assert_eq!(losses(&r, [row]), [None; 4]);
        }
    }

    #[test]
    fn weapon_previews_never_substitute_defensive_offhands_quivers_or_unknown_bases() {
        let copied = "Rarity: Normal\nAlloy Crossbow\n--------\nItem Level: 70";
        for base in [
            "Aged Tower Shield",
            "Aureate Targe",
            "Aegis Buckler",
            "Antler Focus",
            "Blunt Quiver",
            "Unknown Weapon",
        ] {
            let mut r = snapshot(vec![gear("Weapon 2", base, "+8% to Fire Resistance")]);
            assert!(compare(&r, copied).is_err(), "{base}");
            r.gear
                .push(gear("Weapon 1", "Rider Bow", "+5% to Cold Resistance"));
            let rows = compare(&r, copied).unwrap();
            assert_eq!(rows.len(), 1, "{base}");
            assert_eq!(rows[0].slot, "Weapon 1");
            assert!(rows[0].preview_only);
            assert_eq!(rows[0].category, "weapon.crossbow");
        }
    }

    #[test]
    fn equipment_multipliers_are_not_reapplied() {
        let r = snapshot(vec![
            gear("Ring 1", "Ruby Ring", "+12% to Fire Resistance"),
            gear(
                "Belt",
                "Heavy Belt",
                "45% increased bonuses gained from left equipped Ring",
            ),
        ]);
        let row = &compare(&r, &ring("+7% to Fire Resistance")).unwrap()[0];
        assert_eq!(row.delta[0], -5);
        assert!(row.notes.iter().any(|n| n.contains("scaling")));
    }

    #[test]
    fn active_pob_item_set_and_selected_variant_survive_import() {
        let xml = r#"<PathOfBuilding2><Build className="Huntress"/>
            <Tree><Spec treeVersion="1_0" nodes="56349,62804"/></Tree>
            <Items activeItemSet="2">
            <Item id="1">
Rarity: RARE
Active
Ruby Ring
Selected Variant: 2
{range:0.5}+(10-20)% to Fire Resistance
{rune}+4% to all Elemental Resistances
{variant:1}+60% to Cold Resistance
{variant:2}+9% to Chaos Resistance
{valueScalar:1.5}+8% to Lightning Resistance
            </Item>
            <Item id="2">
Rarity: NORMAL
Gold Ring
+44% to Fire Resistance
            </Item>
            <ItemSet id="1"><Slot name="Ring 1" itemId="2"/></ItemSet>
            <ItemSet id="2"><Slot name="Ring 1" itemId="1"/></ItemSet>
            </Items></PathOfBuilding2>"#;
        let review = crate::passives::import(xml).unwrap();
        let row = &compare(&review, &ring("+7% to Cold Resistance")).unwrap()[0];
        assert_eq!(row.equipped, "Active");
        assert_eq!(row.before, [19, 4, 4, 9]);
        assert_eq!(row.delta, [-19, 3, -4, -9]);
        assert_eq!(row.partial, [false, false, true, false]);
    }
}
