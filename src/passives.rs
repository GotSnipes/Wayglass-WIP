//! Read-only PoB2 snapshot inspector. No HTTP, account lookup, or game access.
//! See data/passives/README.md for the versioned graph and its provenance.
#[path = "passives/armour.rs"]
mod armour;
#[path = "passives/skills.rs"]
mod skills;
use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use flate2::read::ZlibDecoder;
use roxmltree::{Document, Node, ParsingOptions};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::Read,
    sync::LazyLock,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Review {
    #[serde(default)]
    pub pob: crate::pob::Snapshot,
    /// Imported total and requirement pairs in Strength, Dexterity, Intelligence order.
    #[serde(default)]
    pub attributes: [Option<(i32, i32)>; 3],
    pub title: String,
    pub summary: String,
    pub notes: Vec<String>,
    pub findings: Vec<String>,
    pub defence: Option<[i32; 10]>,
    pub allocated: usize,
    pub matched: usize,
    pub tree: String,
    #[serde(default)]
    pub gear: Vec<Gear>,
    #[serde(default)]
    pub notables: Vec<String>,
    #[serde(default)]
    pub keystones: Vec<String>,
    #[serde(default)]
    pub armour_shared: i32,
    #[serde(default)]
    pub armour_by_element: [i32; 3],
    #[serde(default)]
    pub armour_chaos: i32,
    #[serde(default)]
    pub armour_source: String,
    #[serde(default)]
    pub armour_estimated: bool,
    #[serde(default)]
    pub armour_partial: bool,
    #[serde(default)]
    pub active_nodes: Vec<(u32, String)>,
    #[serde(default)]
    pub flagged_nodes: Vec<(u32, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Gear {
    pub slot: String,
    pub name: String,
    pub base: String,
    pub lines: Vec<String>,
    pub notes: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

#[derive(Deserialize)]
struct Passive(String, Vec<String>, Vec<u32>, u8);
#[derive(Deserialize)]
struct Dictionary {
    classes: Vec<String>,
    nodes: HashMap<u32, Passive>,
    #[serde(default)]
    choices: HashMap<u32, HashMap<u32, Vec<String>>>,
}

const MAX_SOURCE: usize = 4 * 1024 * 1024;
const MAX_XML: usize = 8 * 1024 * 1024;
fn decode(input: &str) -> Result<String, String> {
    if input.len() > MAX_SOURCE {
        return Err("Build export is larger than 4 MiB.".into());
    }
    let trimmed = input.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.starts_with('<') {
        return Ok(trimmed.to_owned());
    }
    if trimmed.is_empty() || trimmed.contains("://") {
        return Err("Copy the Path of Building 2 export code first.".into());
    }
    let encoded: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    let packed = STANDARD_NO_PAD
        .decode(encoded.trim_end_matches('='))
        .map_err(|_| "Unrecognized build code. Use a complete PoB2 export.")?;
    let mut xml = String::new();
    ZlibDecoder::new(&packed[..])
        .take((MAX_XML + 1) as u64)
        .read_to_string(&mut xml)
        .map_err(|_| "The build code could not be decompressed.")?;
    if xml.len() > MAX_XML {
        return Err("Unpacked build exceeds 8 MiB.".into());
    }
    Ok(xml)
}

fn dictionary(version: &str) -> Result<Dictionary, String> {
    let bytes: &[u8] = match version {
        "0_5" => include_bytes!("../data/passives/0_5.z"),
        "1_0" => include_bytes!("../data/passives/1_0.z"),
        _ => return Err("Unsupported passive tree. Export a PoB2 build using 1.0 or 0.5.".into()),
    };
    let mut body = Vec::new();
    ZlibDecoder::new(bytes)
        .read_to_end(&mut body)
        .map_err(|_| "The passive data is unavailable.")?;
    serde_json::from_slice(&body).map_err(|_| "Invalid bundled passive data.".into())
}

fn child<'a, 'b>(n: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|node| node.has_tag_name(tag))
}
fn ids(values: &str) -> Result<BTreeSet<u32>, String> {
    let mut set = BTreeSet::new();
    for value in values.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        set.insert(value.parse().map_err(|_| "Invalid passive node number.")?);
        if set.len() > 1024 {
            return Err("Too many passive nodes in one build.".into());
        }
    }
    Ok(set)
}

// Match only known trade bases, never infer a weapon from a character name or skill.
static BASES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    include_str!("../data/trade/items.tsv")
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let base = fields.next()?;
            if fields.next()? != "ITEM" {
                return None;
            }
            let kind = match fields.next()? {
                "Warstaff" => "Quarterstaff",
                "Targe" | "Buckler" | "Tower Shield" | "Crest Shield" => "Shield",
                "One Hand Mace" | "Two Hand Mace" => "Mace",
                "One Hand Axe" | "Two Hand Axe" => "Axe",
                "One Hand Sword" | "Two Hand Sword" => "Sword",
                other => other,
            };
            Some((base, kind))
        })
        .collect()
});
const SLOTS: [&str; 19] = [
    "Weapon 1",
    "Weapon 2",
    "Helmet",
    "Body Armour",
    "Gloves",
    "Boots",
    "Amulet",
    "Belt",
    "Ring 1",
    "Ring 2",
    "Ring 3",
    "Flask 1",
    "Flask 2",
    "Charm 1",
    "Charm 2",
    "Charm 3",
    "Charm 4",
    "Charm 5",
    "Charm 6",
];

fn clean_label(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(85)
        .collect::<String>()
        .trim()
        .to_string()
}

// Item properties missing from the older display filter. Do not open up all
// colon-prefixed entries: exports also embed IDs, private notes and metadata.
fn comparison_property(text: &str) -> bool {
    let Some((key, value)) = text.split_once(':') else {
        return false;
    };
    let value = value.trim();
    if key == "Grants Skill" {
        return !value.is_empty() && !value.contains(':');
    }
    matches!(
        key,
        "Fire Damage"
            | "Cold Damage"
            | "Lightning Damage"
            | "Chaos Damage"
            | "Critical Strike Chance"
            | "Critical Damage Bonus"
            | "Accuracy"
            | "Accuracy Rating"
            | "Attack Speed"
            | "Cast Speed"
            | "Movement Speed"
            | "Reload Time"
            | "Reload Speed"
            | "Weapon Range"
            | "Chance to Block"
            | "Quality"
            | "Ward"
            | "Stun Threshold"
            | "Deflection Rating"
    ) && value.chars().any(|c| c.is_ascii_digit())
        && !value.contains(':')
}

fn original_property(key: &str) -> bool {
    matches!(
        key,
        "Armour"
            | "Runic Ward"
            | "Evasion"
            | "Spirit"
            | "Energy Shield"
            | "Evasion Rating"
            | "Physical Damage"
            | "Elemental Damage"
            | "Attacks per Second"
            | "Critical Hit Chance"
            | "Block Chance"
    )
}

fn item_property(text: &str) -> bool {
    comparison_property(text)
        || text
            .split_once(':')
            .is_some_and(|(key, _)| original_property(key))
}

fn existing_roll(lower: &str) -> bool {
    [
        "resistance",
        "strength",
        "dexterity",
        "intelligence",
        "attributes",
        " to level",
        "of armour also applies",
        "allocates ",
    ]
    .iter()
    .any(|s| lower.contains(s))
}

/// A property block alone cannot establish that the item has no affixes.
pub(crate) fn properties_only(lines: &[String]) -> bool {
    lines.iter().all(|line| {
        let s = line.trim_start_matches("(unresolved) ");
        item_property(s) || matches!(s, "Corrupted" | "Sanctified" | "Mirrored" | "Unidentified")
    })
}

fn mod_line(s: &str, selected: Option<&str>, catalyst: bool) -> Option<String> {
    parse_line(s, selected, catalyst, false)
}

fn parse_line(s: &str, selected: Option<&str>, catalyst: bool, display: bool) -> Option<String> {
    let mut text = s.trim();
    let mut range = None;
    let mut tagged_range = false;
    let mut scaled = false;
    let mut selection_unknown = false;
    let mut rune = false;
    let mut uncertain_level_tag = false;
    let mut uncertain_tag = false;
    while text.starts_with('{') {
        let (tag, rest) = text.strip_prefix('{')?.split_once('}')?;
        if tag == "disabled" {
            return None;
        }
        selection_unknown |=
            tag.starts_with("version:") || tag.starts_with("group:") || tag.starts_with("base:");
        // Only provenance tags and a verified variant leave a fixed skill
        // level trustworthy. Unknown tags may change its value or applicability.
        if let Some(variants) = tag.strip_prefix("variant:") {
            let invalid_variant = variants
                .split(',')
                .map(str::trim)
                .any(|v| !v.parse::<u32>().is_ok_and(|n| n > 0 && n.to_string() == v));
            uncertain_level_tag |= invalid_variant;
            uncertain_tag |= invalid_variant;
            match selected {
                Some(pick) if !variants.split(',').any(|v| v.trim() == pick) => return None,
                None => selection_unknown = true,
                _ => {}
            }
        } else if !matches!(
            tag,
            "prefix" | "suffix" | "crafted" | "implicit" | "enchant" | "fractured" | "rune"
        ) {
            uncertain_level_tag = true;
            uncertain_tag |= !tag.starts_with("range:");
        }
        if let Some(value) = tag.strip_prefix("range:") {
            scaled |= tagged_range;
            tagged_range = true;
            range = value
                .parse::<f64>()
                .ok()
                .filter(|x| (0.0..=1.0).contains(x));
        }
        scaled |= tag.starts_with("corruptedRange:")
            || tag.starts_with("valueScalar:")
            || tag.starts_with("displayValueScalar:");
        rune |= tag == "rune";
        text = rest.trim_start();
    }
    if text.len() > 240
        || text.contains(['<', '>', '{', '}'])
        || text.contains("://")
        || text.chars().any(char::is_control)
        || text.is_empty()
        || text.starts_with("--------")
    {
        return None;
    }
    // Keep split conditions next to the affected roll. If the condition
    // disappears, swap would treat a temporary resistance as permanent.
    let lower = text.to_ascii_lowercase();
    let condition = crate::swap::conditional(&lower);
    let extra = display && comparison_property(text);
    // Skip PoB metadata, internal IDs, item provenance, custom notes and tags.
    if let Some((key, value)) = text.split_once(':') {
        if value.contains(':') {
            return None;
        }
        if !original_property(key) && key != "Bonded" && !extra && (!condition || !value.is_empty())
        {
            return None;
        }
    }
    let resistance = lower.contains("resistance");
    let armour_mod = lower.contains("of armour also applies");
    // Mark uncertainty before dropping unselected lines or resolving ranges.
    // Only fixed, unconditional levels are safe for gear compatibility checks.
    if lower.contains(" to level")
        && (selection_unknown
            || uncertain_level_tag
            || (catalyst && !rune)
            || text.trim_start_matches(['+', '-']).starts_with('('))
    {
        return Some(format!("(unresolved) {text}"));
    }
    if selection_unknown && !resistance && !condition {
        let ambiguous_attribute = display
            && text.split_once(" to ").is_some_and(|(_, target)| {
                target == "all Attributes"
                    || target
                        .split(" and ")
                        .all(|a| matches!(a, "Strength" | "Dexterity" | "Intelligence"))
            });
        if armour_mod || ambiguous_attribute {
            return Some(format!("(unresolved) {text}"));
        }
        return None;
    }
    if !text.chars().any(|c| c.is_ascii_digit())
        && !extra
        && !resistance
        && !condition
        && !text.starts_with("Allocates ")
        && !text.starts_with("Cannot ")
        && !text.starts_with("Immune ")
        && !text.eq_ignore_ascii_case("Bow Attacks fire an additional Arrow")
        && !matches!(
            text,
            "Corrupted" | "Sanctified" | "Mirrored" | "Unidentified"
        )
    {
        return None;
    }
    // Keep uncertain damage rolls visibly marked on imported gear.
    if (scaled || tagged_range || (catalyst && !rune))
        && lower.contains("damage")
        && (lower.contains("% increased ")
            || lower.starts_with("adds ")
            || lower.starts_with("gain ")
            || lower.starts_with("attacks gain "))
    {
        return Some(format!("(unresolved) {text}"));
    }
    // The gear planner also subtracts imported attributes. A raw value with
    // an unresolved multiplier cannot safely be used as a flat bonus.
    let attribute = ["Strength", "Dexterity", "Intelligence", "all Attributes"]
        .iter()
        .any(|suffix| text.ends_with(suffix));
    if attribute && (scaled || (catalyst && !rune)) {
        // Preserve an unresolved range verbatim and skip range resolution.
        if text.trim_start_matches(['+', '-']).starts_with('(') {
            return Some(text.to_owned());
        }
        return Some(format!("(unresolved) {text}"));
    }
    if resistance {
        // PoB2 Item.lua serializes final rune values. Other modifiers can
        // depend on catalysts, item variants and additional value scalars.
        // Never expose uncertain resistance as a simple additive amount.
        let unknown = || Some(format!("(unresolved) {text}"));
        if selection_unknown || scaled || (catalyst && !rune) {
            return unknown();
        }
        if tagged_range {
            return armour::resolve_roll(text, range)
                .filter(|s| !s.contains(['(', ')']))
                .or_else(unknown);
        }
        if text.trim_start_matches(['+', '-']).starts_with('(') {
            return unknown();
        }
        return Some(text.to_owned());
    }
    if !scaled
        && !(catalyst && !rune)
        && [
            "of Armour also applies",
            "Strength",
            "Dexterity",
            "Intelligence",
            "Attributes",
            "Spirit",
            "Reservation",
        ]
        .iter()
        .any(|term| text.contains(term))
    {
        if let Some(resolved) = armour::resolve_roll(text, range) {
            return Some(resolved);
        }
    }
    // Extend the comparison view only. Stats that feed the planner or PoB
    // compatibility checks retain their existing handling above.
    if display && !existing_roll(&lower) && !condition && text.chars().any(|c| c.is_ascii_digit()) {
        let conditional = !item_property(text)
            && (lower.starts_with("bonded:")
                || [
                    " while ",
                    " when ",
                    " if ",
                    " unless ",
                    " during ",
                    " for each ",
                    " for every ",
                    " on kill",
                    " on hit",
                ]
                .iter()
                .any(|s| lower.contains(s))
                || lower
                    .split_once(" per ")
                    .is_some_and(|(_, tail)| tail != "second"));
        let uncertain =
            scaled || uncertain_tag || (catalyst && !rune && !text.contains(':')) || conditional;
        if tagged_range && !uncertain && !lower.contains("damage") {
            // The shared resolver handles one leading integer interval only.
            // Leave secondary rolls, decimals and inverse ranges unresolved.
            if let Some(resolved) =
                armour::resolve_roll(text, range).filter(|s| !s.contains(['(', ')']))
            {
                return Some(resolved);
            }
        }
        if uncertain || tagged_range || text.trim_start_matches(['+', '-']).starts_with('(') {
            return Some(format!("(unresolved) {text}"));
        }
    }
    Some(text.to_owned())
}

// A note can span multiple lines, including text indistinguishable from
// item modifiers. Bound every item reader to the same pre-note text.
fn gear_body(text: &str) -> &str {
    let invisible = |c: char| matches!(c, '\u{feff}' | '\u{200b}'..='\u{200d}' | '\u{2060}');
    let trim = |c: char| c.is_whitespace() || invisible(c);
    let mut end = 0;
    for raw in text.split_inclusive(['\r', '\n']) {
        let mut line = raw.trim_start_matches(trim);
        while let Some((_, tail)) = line.strip_prefix('{').and_then(|s| s.split_once('}')) {
            line = tail.trim_start_matches(trim);
        }
        // Match only the marker through invisible clipboard separators.
        // Retain original byte offsets and all prior item text verbatim.
        let visible = line
            .chars()
            .filter(|&c| !invisible(c))
            .map(|c| c.to_ascii_lowercase());
        if ["note:", "~price", "~b/o"]
            .iter()
            .any(|prefix| visible.clone().take(prefix.len()).eq(prefix.chars()))
        {
            break;
        }
        end += raw.len();
    }
    &text[..end]
}

// A malformed explicit choice must never hide every variant-specific roll.
// Unselected items in other sets are intentionally ignored.
fn selected_variant<'a>(
    text: &'a str,
    attribute: Option<&'a str>,
) -> Result<Option<&'a str>, &'static str> {
    const INVALID: &str = "Invalid item variant. Select it in PoB2 and export again.";
    let mut choice = attribute.map(str::trim);
    let mut declared = 0usize;
    for line in text.lines().map(str::trim) {
        if line.starts_with("Variant:") {
            declared += 1;
        }
        let Some(value) = line
            .strip_prefix("Selected Variant:")
            .or_else(|| line.strip_prefix("Selected Variant 1:"))
        else {
            continue;
        };
        let value = value.trim();
        if choice.is_some_and(|previous| value != previous) {
            return Err(INVALID);
        }
        choice = Some(value);
    }
    let Some(value) = choice else { return Ok(None) };
    let number = value.parse::<u32>().map_err(|_| INVALID)?;
    if number == 0 || number.to_string() != value || (declared > 0 && number as usize > declared) {
        return Err(INVALID);
    }
    // Some compact exports omit the list of variants, retaining tagged
    // modifier lines only. A selection must then match one of those IDs.
    if declared == 0
        && text.contains("{variant:")
        && !text.split("{variant:").skip(1).any(|v| {
            v.split_once('}')
                .is_some_and(|(ids, _)| ids.split(',').any(|id| id.trim() == value))
        })
    {
        return Err(INVALID);
    }
    Ok(Some(value))
}

fn read_gear(slot: &str, text: &str, variant: Option<&str>) -> Option<(Gear, Vec<String>)> {
    let mut raw = text.lines().map(str::trim).filter(|s| !s.is_empty());
    let first = raw.next()?;
    let rarity = first.strip_prefix("Rarity: ")?.to_ascii_uppercase();
    // A clipped rare can put "Unique ID:" or "Note:" where its base belongs.
    // Never let metadata reach the persisted profile via a header field.
    let label = |raw: &str| {
        let value = clean_label(raw);
        (!value.is_empty() && !raw.contains(':') && !raw.starts_with('~')).then_some(value)
    };
    let name = label(raw.next()?)?;
    let base = if matches!(rarity.as_str(), "UNIQUE" | "RARE" | "RELIC") {
        label(raw.next()?)?
    } else if BASES.contains_key(name.as_str()) {
        name.clone()
    } else {
        let words = format!(" {name} ");
        BASES
            .keys()
            .filter(|base| words.contains(&format!(" {base} ")))
            .max_by_key(|s| s.len())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    if name.is_empty() {
        return None;
    }
    let catalyst = raw
        .clone()
        .find_map(|s| s.strip_prefix("CatalystQuality:"))
        .map_or_else(
            || raw.clone().any(|s| s.starts_with("Catalyst:")),
            |v| v.trim().parse::<u16>() != Ok(0),
        )
        || raw.clone().any(|s| {
            s.starts_with("Quality (") && s.contains(" Modifiers):") && !s.ends_with(" +0%")
        });
    // Keep the original calculation input separate until the import checks
    // finish. A display-only roll must not become a new PoB calculation input.
    let mut properties = Vec::new();
    let mut all_lines = Vec::new();
    for s in raw {
        if let Some(line) = mod_line(s, variant, catalyst) {
            all_lines.push((s, line));
        } else if properties.len() < 23 && s.contains(':') {
            if let Some(value) = parse_line(s, variant, catalyst, true) {
                properties.push(value);
            }
        }
    }
    // Inspect both neighbours before the display cutoff can separate a
    // skill level from its condition. Keep later fixed rolls usable too.
    let conditional = |(_, s): &(&str, String)| crate::swap::conditional(&s.to_ascii_lowercase());
    let mut lines = Vec::new();
    let mut shown = Vec::new();
    for (i, (source, line)) in all_lines.iter().enumerate() {
        let level = i >= 23 && line.to_ascii_lowercase().contains(" to level of all ");
        let adjacent = (i > 0 && conditional(&all_lines[i - 1]))
            || all_lines.get(i + 1).is_some_and(conditional);
        if level && line.starts_with('+') && adjacent {
            lines.push(format!("(unresolved) {line}"));
            shown.push(format!("(unresolved) {line}"));
        } else if i < 24
            || level
            || line.contains("of Armour also applies")
            || line.starts_with("Allocates ")
        {
            lines.push(line.clone());
            let mut display =
                parse_line(source, variant, catalyst, true).unwrap_or_else(|| line.clone());
            if adjacent
                && !item_property(&display)
                && !conditional(&all_lines[i])
                && !display.starts_with("(unresolved) ")
                && display.chars().any(|c| c.is_ascii_digit())
                && !existing_roll(&display.to_ascii_lowercase())
            {
                display.insert_str(0, "(unresolved) ");
            }
            shown.push(display);
        }
    }
    // 24 lines is the existing truncation sentinel in Swap and Plan. Extra
    // headers must neither displace an affix nor create a false truncation.
    properties.truncate(23usize.saturating_sub(shown.len()));
    properties.extend(shown);
    Some((
        Gear {
            slot: slot.to_owned(),
            name,
            base,
            lines,
            notes: Vec::new(),
            conflicts: Vec::new(),
        },
        properties,
    ))
}

// Check selected item text before omitting non-numeric lines for display.
// A modifier can redirect otherwise unrelated skill scaling. No single
// missing skill tag is reliable when the export contains such an effect.
fn redirects_bonus(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.to_ascii_lowercase();
        (line.contains("also appl") || line.contains("instead appl"))
            && [
                "spell",
                "attack",
                "minion",
                "melee",
                "projectile",
                "totem",
                "cast speed",
            ]
            .iter()
            .any(|word| line.contains(word))
    })
}

fn equipment(
    root: Node<'_, '_>,
    display: &mut Vec<Vec<String>>,
) -> Result<(Vec<Gear>, u8, bool), &'static str> {
    let Some(items) = child(root, "Items") else {
        return Ok((vec![], 1, false));
    };
    const BAD_SET: &str = "Invalid active item set. Select it in PoB2 and export again.";
    const BAD_WEAPON: &str = "Invalid weapon set. Select set 1, 2 or 3 in PoB2.";
    let id = items.attribute("activeItemSet").unwrap_or("1");
    if !id
        .parse::<u32>()
        .is_ok_and(|n| n != 0 && n.to_string() == id)
    {
        return Err(BAD_SET);
    }
    // Legacy direct slots belong to default set 1, and only apply if the
    // file has no ItemSet children. Never substitute them for a missing set.
    let mut sets = items
        .children()
        .filter(|n| n.has_tag_name("ItemSet"))
        .peekable();
    let selected = if sets.peek().is_none() && id == "1" {
        items
    } else {
        let mut matches = sets.filter(|n| n.attribute("id") == Some(id));
        let set = matches.next().ok_or(BAD_SET)?;
        if matches.next().is_some() {
            return Err(BAD_SET);
        }
        set
    };
    let weapon_set = match selected
        .attribute("weaponSet")
        .or_else(|| items.attribute("weaponSet"))
    {
        Some("1") => 1,
        Some("2") => 2,
        Some("3") => 3,
        Some(_) => return Err(BAD_WEAPON),
        None => match selected
            .attribute("useSecondWeaponSet")
            .or_else(|| items.attribute("useSecondWeaponSet"))
        {
            Some("true") => 2,
            None | Some("false") => 1,
            _ => return Err(BAD_WEAPON),
        },
    };
    // Duplicate IDs or slot assignments must never silently select the last
    // exported item. Check only references used by the active weapon set.
    let mut defs = HashMap::new();
    for node in items.children().filter(|n| n.has_tag_name("Item")) {
        if let Some(id) = node.attribute("id") {
            defs.entry(id)
                .and_modify(|v| *v = None)
                .or_insert(Some(node));
        }
    }
    let mut gear = Vec::new();
    let mut equipped = BTreeSet::new();
    let mut redirected = false;
    for slot in SLOTS {
        let key = if slot.starts_with("Weapon") {
            match weapon_set {
                2 => format!("{slot} Swap"),
                3 => format!("{slot} Swap 2"),
                _ => slot.to_string(),
            }
        } else {
            slot.to_string()
        };
        let mut ids = selected
            .children()
            .filter(|n| n.has_tag_name("Slot") && n.attribute("name") == Some(key.as_str()))
            .filter_map(|n| n.attribute("itemId"));
        let Some(id) = ids.next() else {
            continue;
        };
        if ids.any(|other| other != id) {
            return Err("Conflicting equipped slot assignments. Export the active item set again.");
        }
        if id == "0" {
            continue;
        }
        if !equipped.insert(id) {
            return Err(
                "One item is assigned to multiple active slots. Export the active item set again.",
            );
        }
        let entry = defs
            .get(id)
            .ok_or("Missing equipped item. Export the active item set again.")?;
        let node = entry.ok_or("Duplicate equipped item ID. Export the active item set again.")?;
        let text = gear_body(node.text().unwrap_or_default());
        let variant = selected_variant(text, node.attribute("variant"))?;
        let (item, lines) = read_gear(slot, text, variant)
            .ok_or("Incomplete equipped item. Export the active item set again.")?;
        redirected |= redirects_bonus(text);
        gear.push(item);
        display.push(lines);
    }
    Ok((gear, weapon_set, redirected))
}

fn player_stats<'a>(build: Node<'a, '_>) -> HashMap<&'a str, i32> {
    let mut out: HashMap<&'a str, Option<f64>> = HashMap::new();
    for n in build.children().filter(|n| n.has_tag_name("PlayerStat")) {
        let Some(key) = n.attribute("stat") else {
            continue;
        };
        // Keep only inputs to defence, attribute and skill compatibility checks.
        // The separate PoB snapshot reads EHP, max hits and spare resistances.
        if !matches!(
            key,
            "Life"
                | "LifeUnreserved"
                | "EnergyShield"
                | "EnergyShieldRecoveryCap"
                | "Armour"
                | "FireResist"
                | "ColdResist"
                | "LightningResist"
                | "ChaosResist"
                | "BasePhysicalDamageReduction"
                | "BasePhysicalDamageReductionWhenHit"
                | "ArmourAppliesToElementalDamageTaken"
                | "ArmourAppliesToFireDamageTaken"
                | "ArmourAppliesToColdDamageTaken"
                | "ArmourAppliesToLightningDamageTaken"
                | "ArmourAppliesToChaosDamageTaken"
                | "Spirit"
                | "SpiritUnreserved"
                | "Str"
                | "Dex"
                | "Int"
                | "ReqStr"
                | "ReqDex"
                | "ReqInt"
        ) {
            continue;
        }
        let parsed = n
            .attribute("value")
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && v.abs() <= 100_000_000.0);
        match out.get(key) {
            None => {
                out.insert(key, parsed);
            }
            Some(existing) if *existing != parsed => {
                out.insert(key, None);
            }
            _ => {}
        }
    }
    // Missing fields may use a legacy fallback. A present but invalid or
    // conflicting field cannot justify assuming all life/ES is available.
    for (primary, fallback) in [
        ("LifeUnreserved", "Life"),
        ("EnergyShieldRecoveryCap", "EnergyShield"),
        (
            "BasePhysicalDamageReductionWhenHit",
            "BasePhysicalDamageReduction",
        ),
    ] {
        if out.get(primary) == Some(&None) {
            out.remove(fallback);
        }
    }
    out.into_iter()
        .filter_map(|(k, v)| {
            let value = v?;
            // Round requirements upward so a fractional threshold never becomes
            // an extra point of apparent surplus.
            let n = if matches!(k, "ReqStr" | "ReqDex" | "ReqInt") {
                value.ceil()
            } else {
                value.floor()
            };
            Some((k, n as i32))
        })
        .collect()
}
struct Mitigation {
    flat: Option<i32>,
    armour: armour::Armour,
    hints: BTreeMap<&'static str, BTreeSet<String>>,
}
impl Mitigation {
    fn new(stats: &HashMap<&str, i32>) -> Self {
        // PhysicalDamageReduction already includes the armour estimate at
        // PoB's chosen hit size. Never count it as additional reduction.
        Self {
            flat: stats
                .get("BasePhysicalDamageReductionWhenHit")
                .or_else(|| stats.get("BasePhysicalDamageReduction"))
                .copied()
                .filter(|v| (0..=90).contains(v)),
            armour: armour::Armour::default(),
            hints: BTreeMap::new(),
        }
    }
    fn check(&mut self, source: &str, line: &str) -> Option<&'static str> {
        let text = line.to_ascii_lowercase();
        if [
            "minion",
            "allies",
            "companion",
            "totem",
            "enemy",
            "enemies",
            "monster",
        ]
        .iter()
        .any(|word| text.contains(word))
        {
            return None;
        }
        let hint = if self.flat.is_none() && text.contains("additional physical damage reduction") {
            "Verify extra physical reduction in Defences. No total was exported."
        } else if self.armour.partial
            && text.contains("armour also applies to elemental damage")
            && (text.contains(" while ") || text.contains(" if ") || text.contains(")%"))
        {
            "Verify conditional elemental armour in Defences."
        } else if text.contains("maximum physical damage reduction is") {
            "A custom physical reduction cap can change maximum hit estimates."
        } else {
            return None;
        };
        self.hints
            .entry(hint)
            .or_default()
            .insert(source.to_owned());
        Some(hint)
    }
    fn add_notes(&self, notes: &mut Vec<String>) {
        for (hint, sources) in &self.hints {
            if let Some(first) = sources.first() {
                let count = sources.len() - 1;
                let label = if count > 0 {
                    format!("{first} + {count} more")
                } else {
                    first.clone()
                };
                notes.push(format!("{label} · {hint}"));
            }
        }
    }
}
fn defence(
    stats: &HashMap<&str, i32>,
    ci: bool,
    scope: &Mitigation,
    notes: &mut Vec<String>,
) -> Option<[i32; 10]> {
    let stat = |key: &str| stats.get(key).copied();
    let life = stat("LifeUnreserved").or_else(|| stat("Life"))?;
    if life < 1 || (ci && life != 1) {
        return None;
    }
    let es = stat("EnergyShieldRecoveryCap").or_else(|| stat("EnergyShield"))?;
    let armour = stat("Armour")?;
    let res = [
        stat("FireResist")?,
        stat("ColdResist")?,
        stat("LightningResist")?,
        if ci { 0 } else { stat("ChaosResist")? },
    ];
    if armour < 0 || es < 0 || !res.iter().all(|r| (-200..=90).contains(r)) {
        return None;
    }
    let flat = scope.flat;
    if flat.is_none() {
        notes.push("Extra physical reduction missing. Check the 0% default in Defences.".into());
    }
    Some([
        life,
        es,
        armour,
        res[0],
        res[1],
        res[2],
        res[3],
        flat.unwrap_or(0),
        scope.armour.shared,
        i32::from(ci),
    ])
}

struct Checks {
    ci: bool,
    blood: bool,
    never_crit: bool,
    oath: bool,
    hands: Vec<&'static str>,
    complete: bool,
}
impl Checks {
    fn bonus(
        &self,
        stats: &[String],
        small: bool,
        skills: &skills::Skills,
    ) -> Option<(bool, String)> {
        if small {
            if let Some(family) = skills.missing_family(stats) {
                return Some((true, format!("No enabled {family} skill. Check swaps.")));
            }
        }
        let [line] = stats else { return None };
        if let Some(reason) = self.conflict(line, skills) {
            return Some((true, reason));
        }
        self.reason(line)
            .or_else(|| self.weapon(line))
            .map(|reason| (false, reason))
    }
    fn conflict(&self, line: &str, skills: &skills::Skills) -> Option<String> {
        if let Some(reason) = skills.conflict(line) {
            return Some(reason);
        }
        if self.never_crit
            && line
                .strip_suffix("% increased Critical Hit Chance")
                .and_then(|n| n.parse::<u16>().ok())
                .is_some_and(|n| n > 0)
        {
            return Some("Resolute Technique prevents your critical hits.".into());
        }
        None
    }
    fn reason(&self, line: &str) -> Option<String> {
        let lower = line.to_ascii_lowercase();
        if lower.contains("minion")
            || lower.contains("allies")
            || lower.contains("companion")
            || lower.contains("against you")
            || lower.contains("enemy")
        {
            return None;
        }
        if self.ci
            && (lower.ends_with("to maximum life") || lower.ends_with("increased maximum life"))
        {
            return Some("Chaos Inoculation fixes life at 1. Check for life conversions.".into());
        }
        if self.ci
            && !self.oath
            && (lower.ends_with("increased life recovery rate")
                || lower.ends_with("per 5% missing unreserved life"))
        {
            return Some("Chaos Inoculation leaves no missing life to recover while alive.".into());
        }
        if self.blood
            && (lower.ends_with("maximum mana") || lower.ends_with("mana regeneration rate"))
        {
            return Some("Blood Magic removes the mana pool. Check for conversion effects.".into());
        }
        if self.never_crit
            && (lower.contains("increased critical hit chance")
                || lower.contains("increased critical damage bonus"))
        {
            return Some("Resolute Technique prevents your critical hits.".into());
        }
        None
    }
    fn weapon(&self, line: &str) -> Option<String> {
        if !self.complete || self.hands.is_empty() {
            return None;
        }
        let check = [
            ("with Maces", "Mace"),
            ("with Bows", "Bow"),
            ("with Spears", "Spear"),
            ("with Crossbows", "Crossbow"),
            ("with Daggers", "Dagger"),
            ("with Wands", "Wand"),
            ("with Quarterstaves", "Quarterstaff"),
            ("with Axes", "Axe"),
            ("with Swords", "Sword"),
            ("with Flails", "Flail"),
            ("holding a Shield", "Shield"),
            ("on Equipped Shield", "Shield"),
        ];
        let (_, required) = check
            .into_iter()
            .find(|(suffix, _)| line.ends_with(suffix))?;
        if self.hands.contains(&required) {
            return None;
        }
        Some(format!(
            "Requires {required}. Active gear shows {}. Check swaps.",
            self.hands.join(" + ")
        ))
    }
}

// The packed graph excludes attribute choices, quest nodes and switches from
// kind 1. Ascendancy smalls are excluded from Hulking Form separately, as in
// PoB2 CalcSetup.lua, buildModListForNode. Only scale the original tree stat.
fn is_connector(id: u32, links: &[u32], all: &BTreeSet<u32>) -> bool {
    links
        .iter()
        .filter(|&&other| other != id && all.contains(&other))
        .count()
        > 1
}
fn ordinary_small(version: &str, id: u32, kind: u8) -> bool {
    kind == 1 && crate::registration::main_tree(version, id)
}

fn hulking_bonus(stats: &[String]) -> Option<String> {
    let [line] = stats else { return None };
    let (number, _) = line.split_once("% increased ")?;
    let base = number.split_whitespace().next_back()?.parse::<u16>().ok()?;
    Some(format!(
        "{}% with Hulking Form. ",
        u32::from(base) * 150 / 100
    ))
}

fn detour(version: &str, active: &[(u32, String)], id: u32) -> Option<String> {
    let crate::routes::Bypass::Alternative(path) = crate::routes::bypass(version, active, id)
    else {
        return None;
    };
    let cost = path.len();
    let mut via = crate::routes::name(version, *path.first()?)?.to_owned();
    for next in &path[1..] {
        let label = crate::routes::name(version, *next)?;
        if via.len() + label.len() > 30 {
            via.push('…');
            break;
        }
        via.push_str(" → ");
        via.push_str(label);
    }
    Some(format!(
        "Path only · #{id} · Check {via} (+{cost} first). Verify links."
    ))
}

pub fn import(source: &str) -> Result<Review, String> {
    let xml = decode(source)?;
    let doc = Document::parse_with_options(
        &xml,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 100_000,
        },
    )
    .map_err(|_| "Invalid or incomplete Path of Building XML.")?;
    let root = doc.root_element();
    if !root.has_tag_name("PathOfBuilding2") {
        return Err("Choose a Path of Building 2 export.".into());
    }
    if ["Build", "Tree", "Items"].iter().any(|&tag| {
        root.children()
            .filter(|n| n.has_tag_name(tag))
            .nth(1)
            .is_some()
    }) {
        return Err("Ambiguous build, tree or equipment. Export one PoB2 build again.".into());
    }
    let build = child(root, "Build").ok_or("Missing PoB2 build information.")?;
    let tree = child(root, "Tree").ok_or("This export has no passive tree.")?;
    let index = tree
        .attribute("activeSpec")
        .unwrap_or("1")
        .parse::<usize>()
        .map_err(|_| "Invalid active tree.")?;
    let spec = tree
        .children()
        .filter(|n| n.has_tag_name("Spec"))
        .nth(index.checked_sub(1).ok_or("Invalid active tree.")?)
        .ok_or("Missing active tree.")?;
    let version = spec
        .attribute("treeVersion")
        .ok_or("Export lacks a tree version.")?
        .replace('.', "_");
    let dict = dictionary(&version)?;
    let mut nodes = ids(spec
        .attribute("nodes")
        .ok_or("Missing node IDs. Use a full PoB2 export.")?)?;
    let all = nodes.clone();
    let mut comparison_lines = Vec::new();
    let (mut gear, set, redirected) = equipment(root, &mut comparison_lines)?;
    let mut swap_allocations = false;
    let mut active_swap = BTreeSet::new();
    let mut inactive_swap = BTreeSet::new();
    for group in spec.children().filter(|n| n.is_element()) {
        let Some(other) = group
            .tag_name()
            .name()
            .strip_prefix("WeaponSet")
            .and_then(|s| s.parse::<u8>().ok())
        else {
            continue;
        };
        let group_nodes = ids(group.attribute("nodes").unwrap_or(""))?;
        swap_allocations |= !group_nodes.is_empty();
        if other == set {
            active_swap.extend(group_nodes);
        } else {
            inactive_swap.extend(group_nodes);
        }
    }
    for n in &active_swap {
        nodes.insert(*n);
    }
    for n in inactive_swap.difference(&active_swap) {
        nodes.remove(n);
    }
    let all: BTreeSet<u32> = all
        .iter()
        .chain(active_swap.iter())
        .chain(inactive_swap.iter())
        .copied()
        .collect();
    let allocated = nodes.len();
    let matched = nodes
        .iter()
        .filter(|id| dict.nodes.contains_key(id))
        .count();
    if matched == 0 {
        return Err("No allocated nodes matched this tree version.".into());
    }
    let level = build
        .attribute("level")
        .and_then(|s| s.parse::<u8>().ok())
        .filter(|n| (1..=100).contains(n));
    let class = ["ascendClassName", "className"]
        .iter()
        .filter_map(|&key| build.attribute(key))
        .find(|s| dict.classes.iter().any(|c| c == s))
        .unwrap_or("PoE2 build");
    let title = level.map_or_else(|| class.to_string(), |n| format!("Level {n} · {class}"));
    let weapons: Vec<_> = gear
        .iter()
        .filter(|g| g.slot.starts_with("Weapon "))
        .collect();
    let kinds: Vec<_> = weapons
        .iter()
        .filter_map(|g| BASES.get(g.base.as_str()).copied())
        .collect();
    let complete = weapons.len() == kinds.len() && weapons.iter().any(|g| g.slot == "Weapon 1");
    let rules = Checks {
        ci: nodes.contains(&56349),
        blood: nodes.contains(&51749),
        never_crit: nodes.contains(&44017),
        oath: nodes.contains(&52),
        hands: kinds,
        complete,
    };
    let mut notes = Vec::new();
    let mut findings = Vec::new();
    let weapon = if complete {
        rules.hands.join(" + ")
    } else {
        "Gear incomplete".into()
    };
    let summary = format!(
        "Tree {} · {matched}/{allocated} nodes · {weapon}",
        version.replace('_', ".")
    );
    if !complete {
        notes.push("Weapon checks need recognized bases in the selected item set.".into());
    }
    if matched != allocated {
        notes.push("Unknown passive IDs were skipped.".into());
    }
    if nodes.len() != all.len() {
        notes.push(format!(
            "Only weapon set {set} and shared passives are active."
        ));
    }
    if rules.blood && nodes.contains(&45918) {
        findings.push("Mind Over Matter has no mana buffer with Blood Magic.".into());
    }
    if rules.blood && rules.ci {
        findings.push(
            "Blood Magic uses life for skill costs. Chaos Inoculation limits life to 1.".into(),
        );
    }
    if rules.blood && nodes.contains(&57513) {
        findings.push("Eldritch Battery converts ES to mana, which Blood Magic removes.".into());
    }
    let mut seen = BTreeSet::new();
    let exported = player_stats(build);
    let redirected = redirected
        || nodes
            .iter()
            .filter_map(|id| dict.nodes.get(id))
            .any(|p| p.1.iter().any(|line| redirects_bonus(line)));
    let skills = skills::Skills::inspect(root, set, &exported, nodes.contains(&14793), redirected);
    let mut scope = Mitigation::new(&exported);
    scope.armour = armour::calculate(&exported, &dict, &nodes, spec, &gear, &mut notes, &version);
    let mut notables = BTreeSet::new();
    let mut keystones = BTreeSet::new();
    let active_nodes: Vec<_> = nodes
        .iter()
        .filter_map(|&id| dict.nodes.get(&id).map(|p| (id, p.0.clone())))
        .collect();
    let overrides: BTreeSet<u32> = spec
        .children()
        .filter(|g| g.has_tag_name("Overrides"))
        .flat_map(|group| group.children())
        .filter_map(|n| n.attribute("nodeId")?.parse().ok())
        .collect();
    let mut small_count = 0;
    let mut path_count = 0;
    let hulking = nodes.contains(&30115);
    let mut flagged_nodes = Vec::new();
    for id in &nodes {
        let Some(Passive(name, stats, links, kind)) = dict.nodes.get(id) else {
            continue;
        };
        if !name.is_empty() {
            if *kind == 2 {
                notables.insert(name.clone());
            }
            if *kind == 3 {
                keystones.insert(name.clone());
            }
        }
        for line in stats {
            let source = if name.len() <= 26 {
                name.clone()
            } else {
                format!("Passive #{id}")
            };
            scope.check(&source, line);
        }
        if matches!(*kind, 0 | 3) || stats.is_empty() || overrides.contains(id) {
            continue;
        }
        let small = ordinary_small(&version, *id, *kind);
        if small
            && !stats.iter().all(|s| {
                [
                    " to Strength",
                    " to Dexterity",
                    " to Intelligence",
                    " to all Attributes",
                ]
                .iter()
                .any(|suffix| s.ends_with(suffix))
            })
        {
            small_count += 1;
        }
        // A terminal node alone says nothing about the value of its stats.
        let Some((unused, mut reason)) = rules.bonus(stats, small, &skills) else {
            continue;
        };
        if small && hulking {
            if let Some(amount) = hulking_bonus(stats) {
                reason.insert_str(0, &amount);
            }
        }
        // Include links to the other weapon set when protecting the route.
        // Never count a connector as an unconditionally unused point.
        if is_connector(*id, links, &all) {
            if small && unused {
                path_count += 1;
                flagged_nodes.push((*id, format!("Path only · Keep the link. {reason}")));
                if !swap_allocations && matched == allocated && overrides.is_empty() {
                    if let Some(via) = detour(&version, &active_nodes, *id) {
                        findings.push(via);
                    }
                }
            }
            continue;
        }
        let prefix = if unused { "Unused  ·  " } else { "" };
        flagged_nodes.push((*id, format!("{prefix}{reason}")));
        if seen.insert((name, reason.clone())) {
            findings.push(format!("{prefix}{name} (#{id}) · {reason}"));
        }
    }
    let titan = if hulking {
        " Hulking Form adds 50% effect."
    } else {
        ""
    };
    notes.push(format!(
        "Small passives · {small_count} checked, {path_count} path only.{titan}"
    ));
    for g in &mut gear {
        for line in &g.lines {
            if let Some(hint) = scope.check(&g.slot, line) {
                if !g.notes.iter().any(|s| s == hint) {
                    g.notes.push(hint.into());
                }
            }
            if let Some(reason) = rules.conflict(line, &skills) {
                if !g.conflicts.contains(&reason) {
                    g.conflicts.push(reason);
                }
                continue;
            }
            if let Some(reason) = rules.reason(line).or_else(|| skills.caution(line)) {
                if !g.notes.contains(&reason) {
                    g.notes.push(reason);
                }
            }
        }
    }
    findings.sort_by_key(|s| !s.starts_with("Unused  ·  "));
    crate::attributes::review(&exported, &mut gear);
    for (item, lines) in gear.iter_mut().zip(comparison_lines) {
        item.lines = lines;
    }
    scope.add_notes(&mut notes);
    let defence = defence(&exported, rules.ci, &scope, &mut notes);
    if defence.is_none() {
        notes.push("Defence stats are missing or inconsistent. Enter values manually.".into());
    }
    notes.push("Check swaps, jewels and conversions before refunding.".into());
    let attributes =
        [("Str", "ReqStr"), ("Dex", "ReqDex"), ("Int", "ReqInt")].map(|(key, required)| {
            let (&total, &floor) = (exported.get(key)?, exported.get(required)?);
            ((0..=100_000).contains(&total) && (0..=100_000).contains(&floor))
                .then_some((total, floor))
        });
    let mut report = Review {
        pob: crate::pob::Snapshot::from_build(build),
        attributes,
        title,
        summary,
        notes,
        findings,
        defence,
        allocated,
        matched,
        tree: version,
        gear,
        notables: notables.into_iter().collect(),
        keystones: keystones.into_iter().collect(),
        armour_shared: scope.armour.shared,
        armour_by_element: scope.armour.elements,
        armour_chaos: scope.armour.chaos,
        armour_source: scope.armour.summary,
        armour_estimated: scope.armour.estimated,
        armour_partial: scope.armour.partial,
        active_nodes,
        flagged_nodes,
    };
    crate::attributes::travel(spec, &exported, &mut report);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
    use flate2::{write::ZlibEncoder, Compression};
    use std::io::Write;
    const SAMPLE: &str = r#"<PathOfBuilding2>
      <Build className="Huntress" ascendClassName="Ritualist" level="81">
        <PlayerStat stat="Life" value="1"/><PlayerStat stat="EnergyShield" value="7300"/>
        <PlayerStat stat="Armour" value="3400"/><PlayerStat stat="FireResist" value="75"/>
        <PlayerStat stat="ColdResist" value="79"/><PlayerStat stat="LightningResist" value="75"/>
        <PlayerStat stat="PhysicalDamageReduction" value="35"/>
      </Build>
      <Tree activeSpec="2"><Spec treeVersion="0_5" nodes="12345"/>
        <Spec treeVersion="1_0" nodes="56349,62804,58149,36365,526,9240,27687,632">
          <WeaponSet2 nodes="632"/>
        </Spec>
      </Tree>
      <Items activeItemSet="2">
        <Item id="1">
Rarity: RARE
Shooting Star
Akoyan Spear
Unique ID: do-not-store-101
Selected Variant: 2
{disabled}100% increased Physical Damage
{variant:1}250% increased Damage
{variant:2}{crafted}+79 to maximum Life
{prefix}10% increased Attack Speed
        </Item>
        <Item id="2">
Rarity: NORMAL
Tawhoan Tower Shield
        </Item>
        <Item id="3">
Rarity: NORMAL
Recurve Bow
        </Item>
        <ItemSet id="1"><Slot name="Weapon 1" itemId="3"/></ItemSet>
        <ItemSet id="2"><Slot name="Weapon 1" itemId="1"/><Slot name="Weapon 2" itemId="2"/></ItemSet>
      </Items>
      <Notes>private notes must not be serialized</Notes>
    </PathOfBuilding2>"#;

    #[test]
    fn multiline_item_notes_never_reach_the_saved_review_or_gear_checks() {
        let stat = "10% increased Attack Speed";
        let clean = import(SAMPLE).unwrap();
        for marker in [
            "nOtE: test",
            "  ~PrIcE 12 ex",
            "\u{feff}~B/O 1 div",
            "{crafted}Note:",
            "N\u{200b}ote: x",
            "~pri\u{feff}ce 5 chaos",
            "~b/\u{2060}o 7 div",
        ] {
            let note = format!("{stat}\n{marker}\nprivate 987\n+99% to Fire Resistance");
            let xml = SAMPLE.replace(stat, &note);
            let review = import(&xml).unwrap();
            let saved = serde_json::to_string(&review).unwrap();
            assert!(!saved.contains("private 987") && !saved.contains("+99% to Fire Resistance"));
            assert_eq!(review.gear[0].lines, clean.gear[0].lines);
            let extra = format!("{note}\nSelected Variant: 1\nCatalystQuality: 20\nSpell Damage also applies to Attacks");
            let xml = SAMPLE.replace(stat, &extra);
            let doc = Document::parse(&xml).unwrap();
            let mut shown = Vec::new();
            let (_, _, redirected) = equipment(doc.root_element(), &mut shown).unwrap();
            assert!(!redirected);
            assert_eq!(shown[0], clean.gear[0].lines);
        }
        let prior = "Éclat\u{200b} du givre\r\n+5 to Strength\r\n";
        assert_eq!(
            gear_body(&format!("{prior}N\u{200b}ote: x\nprivate 987")),
            prior
        );
    }

    #[test]
    fn imported_properties_and_granted_skills_are_retained_without_metadata() {
        let properties = [
            "Physical Damage: 10-20",
            "Fire Damage: 4-8",
            "Cold Damage: 2-3",
            "Lightning Damage: 1-5",
            "Chaos Damage: 6-9",
            "Attacks per Second: 1.24",
            "Critical Strike Chance: 5.5%",
            "Accuracy Rating: 207",
            "Attack Speed: 12%",
            "Grants Skill: Level 12 Fireball",
            "Armour: 208",
            "Evasion Rating: 203",
            "Energy Shield: 70",
            "Block Chance: 26%",
            "Quality: 20",
        ];
        let xml = SAMPLE
            .replace("{crafted}+79 to maximum Life", &properties.join("\n"))
            .replace(
                "{prefix}10% increased Attack Speed",
                "{disabled}Fire Damage: 100-120\n{variant:1}Cold Damage: 55-89\nNote: 999 private",
            );
        let review = import(&xml).unwrap();
        let lines = &review.gear[0].lines;
        assert_eq!(lines.len(), properties.len());
        for property in properties {
            assert!(lines.iter().any(|line| line == property), "{property}");
        }
        assert!(properties_only(lines));
        assert!(properties_only(&[]));
        assert!(!properties_only(&["+15 to Accuracy Rating".into()]));
    }

    #[test]
    fn imported_comparison_rolls_resolve_only_unambiguous_values() {
        let xml = SAMPLE.replace("{prefix}10% increased Attack Speed",
            "{range:0.5}(10-15)% increased Attack Speed\n{range:1}+(10-15) to Accuracy Rating\n{range:0.5}+(1.2-1.8)% to Critical Hit Chance\n{valueScalar:2}12% increased Evasion Rating\n{range:0.5}{range:1}+(10-20) to Armour\n{range:1.1}(5-10)% increased Cast Speed\nWhile on Full Life,\n10% increased Movement Speed\n+15 to Accuracy Rating while stationary\n{rune}+7 to Armour");
        let review = import(&xml).unwrap();
        assert_eq!(
            review.gear[0].lines,
            [
                "+79 to maximum Life",
                "13% increased Attack Speed",
                "+15 to Accuracy Rating",
                "(unresolved) +(1.2-1.8)% to Critical Hit Chance",
                "(unresolved) 12% increased Evasion Rating",
                "(unresolved) +(10-20) to Armour",
                "(unresolved) (5-10)% increased Cast Speed",
                "While on Full Life,",
                "(unresolved) 10% increased Movement Speed",
                "(unresolved) +15 to Accuracy Rating while stationary",
                "+7 to Armour"
            ]
        );
        assert_eq!(review.defence, import(SAMPLE).unwrap().defence);
    }

    #[test]
    fn comparison_headers_cannot_displace_a_swap_or_level_roll() {
        let filler = "10% increased Cast Speed\n".repeat(20);
        let xml = SAMPLE.replace("{prefix}10% increased Attack Speed",
            &format!("Chaos Damage: 1-3\nQuality: 20\n{filler}+12% to Cold Resistance\n+2 to Level of all Spell Skills"));
        let gear = import(&xml).unwrap().gear;
        let lines = &gear[0].lines;
        assert_eq!(lines.len(), 23);
        assert_eq!(lines[21], "+12% to Cold Resistance");
        assert_eq!(lines[22], "+2 to Level of all Spell Skills");
    }

    #[test]
    fn skill_levels_require_a_fixed_roll_and_known_selection() {
        let stat = "+2 to Level of all Melee Skills";
        for tag in [
            "{variant:2}",
            "{variant2:1}",
            "{version:1}",
            "{base:1}",
            "{group:2}",
            "{range:0.5}",
            "{range:bad}",
            "{corruptedRange:1}",
            "{valueScalar:1.2}",
            "{displayValueScalar:1}",
            "{unknown}",
        ] {
            let line = format!("{tag}{stat}");
            assert_eq!(
                mod_line(&line, None, false).unwrap(),
                format!("(unresolved) {stat}")
            );
        }
        let line = |tag: &str, catalyst| mod_line(&format!("{tag}{stat}"), Some("2"), catalyst);
        for tag in [
            "",
            "{variant:1,2}{crafted}",
            "{prefix}",
            "{suffix}",
            "{implicit}",
        ] {
            assert_eq!(line(tag, false).as_deref(), Some(stat));
        }
        for tag in [
            "{variant:1}",
            "{disabled}{variant:2}",
            "{variant:2}{disabled}",
        ] {
            assert!(line(tag, false).is_none());
        }
        for tag in [
            "{variant:2,bad}",
            "{variant:2}{range:0.5}",
            "{rune}{valueScalar:2}",
        ] {
            assert_eq!(line(tag, false).unwrap(), format!("(unresolved) {stat}"));
        }
        assert_eq!(
            line("{variant:2}", true).unwrap(),
            format!("(unresolved) {stat}")
        );
        assert_eq!(line("{rune}", true).as_deref(), Some(stat));
        let roll = "+(1-3) to Level of all Spell Skills";
        for tag in ["", "{range:0.5}"] {
            let raw = format!("{tag}{roll}");
            assert_eq!(
                mod_line(&raw, None, false).unwrap(),
                format!("(unresolved) {roll}")
            );
        }
    }

    #[test]
    fn gear_cutoff_cannot_make_a_conditional_skill_level_permanent() {
        let roll = "+3 to Level of all Bow Skills";
        let read = |count: usize, tail: &str| {
            let filler = "+1 to maximum Life\n".repeat(count);
            let xml = format!("<Item>Rarity: NORMAL\nRecurve Bow\n{filler}{tail}</Item>");
            let doc = Document::parse(&xml).unwrap();
            let (_, lines) =
                read_gear("Weapon 1", doc.root_element().text().unwrap(), None).unwrap();
            lines.iter().any(|line| line == roll)
        };
        assert!(!read(23, &format!("{roll}\nwhile on Full Life")));
        assert!(!read(25, &format!("If stationary,\n{roll}")));
        assert!(!read(25, &format!("{roll}\nwhile on Full Life")));
        assert!(read(23, roll));
        assert!(read(25, roll));
    }

    #[test]
    fn imported_catalyst_does_not_expose_a_fixed_level() {
        let xml = SAMPLE.replace(
            "{prefix}10% increased Attack Speed",
            "Catalyst: Fire\nCatalystQuality: 20\n{variant:2}{suffix}+3 to Level of all Fire Skills",
        );
        let stat = "+3 to Level of all Fire Skills";
        let review = import(&xml).unwrap();
        let lines = &review.gear[0].lines;
        assert!(lines.contains(&format!("(unresolved) {stat}")));
        assert!(!lines.iter().any(|s| s == stat));
        let zero = xml.replace("CatalystQuality: 20", "CatalystQuality: 0");
        assert!(import(&zero).unwrap().gear[0]
            .lines
            .iter()
            .any(|s| s == stat));
    }

    #[test]
    fn uncertain_damage_rolls_keep_an_unresolved_marker() {
        for stat in [
            "Gain 12% of Physical Damage as Extra Fire Damage",
            "Attacks Gain 5% of Damage as extra Chaos Damage",
        ] {
            for tag in ["{range:0.2}", "{valueScalar:1.2}", "{corruptedRange:1}", ""] {
                let raw = format!("{tag}{stat}");
                let saved = mod_line(&raw, None, tag.is_empty()).unwrap();
                assert_eq!(saved, format!("(unresolved) {stat}"));
            }
        }
        for tag in ["{range:0.2}", "{valueScalar:1.2}", "{corruptedRange:1}"] {
            let line = format!("{tag}10% increased Damage");
            assert_eq!(
                mod_line(&line, None, false).unwrap(),
                "(unresolved) 10% increased Damage"
            );
        }
        assert_eq!(
            mod_line("10% increased Damage", None, true).unwrap(),
            "(unresolved) 10% increased Damage"
        );
    }

    fn zipped(s: &str) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(s.as_bytes()).unwrap();
        encoder.finish().unwrap()
    }
    fn sample(class: &str, nodes: &str) -> String {
        format!(
            r#"<PathOfBuilding2><Build className="{class}"/><Tree><Spec treeVersion="1_0" nodes="{nodes}"/></Tree></PathOfBuilding2>"#
        )
    }
    #[test]
    fn code_xml_and_review_roundtrip() {
        let bytes = zipped(SAMPLE);
        for source in [
            SAMPLE.to_owned(),
            STANDARD.encode(&bytes),
            URL_SAFE_NO_PAD.encode(bytes),
        ] {
            let r = import(&source).unwrap();
            assert_eq!(r.title, "Level 81 · Ritualist");
            assert_eq!(r.matched, 7);
            assert_eq!(r.gear.len(), 2);
            assert_eq!(
                r.gear[0].lines,
                ["+79 to maximum Life", "10% increased Attack Speed"]
            );
            assert_eq!(r.gear[0].notes.len(), 1);
            assert_eq!(r.findings.len(), 1, "{:?}", r.findings);
            assert!(r.findings[0].contains("Mace"));
            assert_eq!(r.defence, Some([1, 7300, 3400, 75, 79, 75, 0, 0, 0, 1]));
            let stored = serde_json::to_string(&r).unwrap();
            assert!(!stored.contains("private notes") && !stored.contains("do-not-store"));
            assert_eq!(
                serde_json::from_str::<Review>(&stored).unwrap().allocated,
                7
            );
        }
    }
    #[test]
    fn selected_resistance_rolls_and_overrides_survive_import() {
        let xml = SAMPLE.replace(
            "{prefix}10% increased Attack Speed",
            r#"{variant:1}+51% to Cold Resistance
{disabled}{variant:2}+52% to Cold Resistance
{variant:1,2}{range:0.5}{suffix}+(10-15)% to Cold Resistance
{range:0}+(3-24)% to Fire and Lightning Resistances
{range:1}+(5-7)% to all Elemental Resistances
{rune}+6% to Chaos Resistance
-4% to Lightning Resistance
You have no Elemental Resistances
Chaos Resistance is Zero
Unidentified
Note: private Resistance notes
{disabled}You have no Cold Resistance"#,
        );
        let report = import(&xml).unwrap();
        assert_eq!(
            report.gear[0].lines,
            [
                "+79 to maximum Life",
                "+13% to Cold Resistance",
                "+3% to Fire and Lightning Resistances",
                "+7% to all Elemental Resistances",
                "+6% to Chaos Resistance",
                "-4% to Lightning Resistance",
                "You have no Elemental Resistances",
                "Chaos Resistance is Zero",
                "Unidentified"
            ]
        );
        assert!(report.gear[0].conflicts.is_empty());
        assert_eq!(report.gear[0].notes.len(), 1);
        // Gear rolls are individual inputs to a swap, never added back to PoB totals.
        assert_eq!(&report.defence.unwrap()[3..7], &[75, 79, 75, 0]);
    }
    #[test]
    fn split_conditions_stay_conditional_after_import_and_swap() {
        let ring = "Item Class: Rings\nRarity: Rare\nVortex Star\nGold Ring\n--------\nItem Level: 82\n--------\n+58 to maximum Life";
        for (mods, conditional) in [
            ("While on Low Life,\n+8% to Lightning Resistance", true),
            (
                "{variant:2}If on Low Life:\n+8% to Lightning Resistance",
                true,
            ),
            ("+8% to Lightning Resistance\nwhile on Low Life", true),
            (
                "{disabled}While on Low Life,\n+8% to Lightning Resistance",
                false,
            ),
            (
                "{variant:1}While on Low Life,\n+8% to Lightning Resistance",
                false,
            ),
        ] {
            let xml = SAMPLE
                .replace("Akoyan Spear", "Gold Ring")
                .replace(
                    "name=\"Weapon 1\" itemId=\"1\"",
                    "name=\"Ring 1\" itemId=\"1\"",
                )
                .replace("{prefix}10% increased Attack Speed", mods);
            let review = import(&xml).unwrap();
            let result = crate::swap::compare(&review, ring).unwrap();
            assert_eq!(result.len(), 1);
            assert_eq!(
                result[0].partial,
                [false, false, conditional, false],
                "{mods}"
            );
            assert_eq!(
                result[0].delta[2],
                if conditional { 0 } else { -8 },
                "{mods}"
            );
        }
    }
    #[test]
    fn scaled_attributes_do_not_become_flat_plan_inputs() {
        for line in [
            "{valueScalar:1.5}+20 to Strength",
            "{displayValueScalar:2}+8 to Dexterity and Intelligence",
            "{corruptedRange:1.2}+12 to all Attributes",
        ] {
            assert!(mod_line(line, None, false)
                .unwrap()
                .starts_with("(unresolved) "));
        }
        let raw = "+20 to Strength";
        assert_eq!(mod_line(raw, None, false).as_deref(), Some(raw));
        assert_eq!(
            mod_line("{rune}+20 to Strength", None, true).as_deref(),
            Some(raw)
        );
        assert_eq!(
            mod_line(raw, None, true).as_deref(),
            Some("(unresolved) +20 to Strength")
        );
    }
    #[test]
    fn unverified_resistances_never_become_plain_amounts() {
        for line in [
            "{variant:2}+15% to Fire Resistance",
            "{base:3}+15% to Fire Resistance",
            "{group:1}+15% to Fire Resistance",
            "{version:2}+15% to Fire Resistance",
            "{valueScalar:1.3}+15% to Fire Resistance",
            "{corruptedRange:1.5}{range:1}+(10-15)% to Fire Resistance",
            "{range:NaN}+(10-15)% to Fire Resistance",
            "{range:1.2}+(10-15)% to Fire Resistance",
            "{range:0.5}{range:1}+(10-15)% to Fire Resistance",
            "{range:0.7}+15% to Fire Resistance",
            "{range:0.7}+(15-10)% to Fire Resistance",
            "+(10-15)% to Fire Resistance",
        ] {
            let parsed = mod_line(line, None, false).unwrap();
            assert!(
                parsed.starts_with("(unresolved) ") && parsed.contains("Fire Resistance"),
                "{parsed}"
            );
        }
        assert!(mod_line("{version:1}+25 to Strength", None, false).is_none());
        assert!(mod_line("{group:1}{disabled}+14% to Fire Resistance", None, false).is_none());
        assert_eq!(
            mod_line("Bonded: +20% to Fire Resistance", None, false).as_deref(),
            Some("Bonded: +20% to Fire Resistance")
        );
        let xml = SAMPLE.replace("{prefix}10% increased Attack Speed", "Catalyst: Fire\nCatalystQuality: 20\n{range:0.5}+(10-20)% to Fire Resistance\n{rune}+12% to Fire Resistance");
        let gear = import(&xml).unwrap().gear;
        assert_eq!(
            gear[0].lines[1],
            "(unresolved) +(10-20)% to Fire Resistance"
        );
        assert_eq!(gear[0].lines[2], "+12% to Fire Resistance");
        let gear = import(&xml.replace("CatalystQuality: 20", "CatalystQuality: 0"))
            .unwrap()
            .gear;
        assert_eq!(gear[0].lines[1], "+15% to Fire Resistance");
    }
    #[test]
    fn version_specific_rules_and_travel_guard() {
        let old = import(&SAMPLE.replace("1_0", "0_5")).unwrap();
        assert!(old
            .findings
            .iter()
            .any(|s| s.contains("Wildwood Persistence")));
        assert!(!old
            .findings
            .iter()
            .any(|s| s.contains("Life Recovery Rate")));
        let new = import(SAMPLE).unwrap();
        assert!(!new
            .findings
            .iter()
            .any(|s| s.contains("Wildwood Persistence")));
        let path = import(
            &SAMPLE
                .replace("526,9240", "36677,9240,21225")
                .replace("Akoyan Spear", "Recurve Bow"),
        )
        .unwrap();
        assert!(!path.findings.iter().any(|s| s.contains("#9240")));
    }
    #[test]
    fn class_independent_interactions() {
        let warrior = import(&sample("Warrior", "44017,378")).unwrap();
        assert_eq!(warrior.title, "Warrior");
        assert!(warrior.findings[0].contains("Resolute Technique"));
        let witch = import(&sample("Witch", "45918,51749,57513")).unwrap();
        assert_eq!(witch.findings.len(), 2);
        let ranger = import(&sample("Ranger", "526,378,5100000")).unwrap();
        assert_eq!(ranger.matched, 2);
        assert!(ranger.findings.is_empty());
        assert!(ranger.defence.is_none());
    }
    fn small_build(nodes: &str, gem: &str) -> String {
        sample("Warrior", nodes)
            .replace(
                "className=\"Warrior\"",
                "className=\"Warrior\" ascendClassName=\"Titan\"",
            )
            .replace(
                "</PathOfBuilding2>",
                &format!(
                    r#"<Skills><Skill><Gem nameSpec="{gem}"/></Skill></Skills></PathOfBuilding2>"#
                ),
            )
    }
    #[test]
    fn titan_small_effect_depends_on_hulking_form_and_the_actual_bonus() {
        for version in ["0_5", "1_0"] {
            let xml = small_build("30115,6008,1543,511,4378,4128,472", "Leap Slam")
                .replace("1_0", version);
            let r = import(&xml).unwrap();
            assert_eq!(r.flagged_nodes.len(), 2, "{:?}", r.flagged_nodes);
            for (id, amount) in [(6008, "15%"), (1543, "4%")] {
                assert!(r.flagged_nodes.iter().any(|(i, s)| *i == id
                    && s.starts_with("Unused")
                    && s.contains(amount)
                    && s.contains("Hulking Form")));
            }
            let plain = import(&xml.replace("30115,", "")).unwrap();
            assert!(plain
                .flagged_nodes
                .iter()
                .all(|(_, s)| !s.contains("Hulking Form")));
            assert!(plain
                .notes
                .iter()
                .any(|s| s.starts_with("Small passives · ")));
            assert!(!ordinary_small(version, 27418, 1));
            assert!(!ordinary_small(version, 30115, 2));
        }
    }
    #[test]
    fn valuable_endpoints_unknown_skills_and_mixed_benefits_are_protected() {
        for (nodes, gem) in [
            ("6008,1543,511,4378,2955,4128", "Fireball"),
            ("6008,1543,9050,511,2174", "Unrecognised Skill"),
            ("2174,9050,6008,1218", "Ancestral Warrior Totem"),
            ("1543,9050,6008", "Rapid Attacks I"),
        ] {
            let r = import(&small_build(nodes, gem)).unwrap();
            assert!(r.flagged_nodes.is_empty(), "{:?}", r.flagged_nodes);
        }
        let xml = small_build("6008", "Leap Slam");
        let unknown = xml.replace("</Skills>", r#"<Skill source="Item:1"/></Skills>"#);
        let altered = xml.replace("/></Tree>",r#"><Overrides><VariantOverride nodeId="6008" effectId="12"/></Overrides></Spec></Tree>"#);
        let converted = xml.replace(
            "</PathOfBuilding2>",
            r#"<Items><Item id="1">
Rarity: UNIQUE
Crown of Eyes
Silk Hood
Increases and Reductions to Spell Damage also apply to Attacks
</Item><Slot name="Helmet" itemId="1"/></Items></PathOfBuilding2>"#,
        );
        for masked in [unknown, altered, converted] {
            assert!(import(&masked).unwrap().flagged_nodes.is_empty());
        }
    }
    #[test]
    fn unused_connector_stays_amber_and_offers_only_a_verified_detour() {
        let xml = small_build("28044,178,43088", "Fireball");
        let r = import(&xml).unwrap();
        assert!(r
            .flagged_nodes
            .iter()
            .any(|(id, s)| *id == 178 && s.starts_with("Path only · ")));
        assert!(
            r.findings
                .iter()
                .any(|s| s.contains("Herald Damage") && s.contains("+1 first")),
            "{:?}",
            r.findings
        );
        assert!(!r.findings.iter().any(|s| s.starts_with("Unused")));
        let swapped = xml.replace("/></Tree>", r#"><WeaponSet2 nodes="43088"/></Spec></Tree>"#);
        let r = import(&swapped).unwrap();
        assert!(r
            .flagged_nodes
            .iter()
            .any(|(id, s)| *id == 178 && s.starts_with("Path only · ")));
        assert!(r.findings.is_empty());
        let active = import(&xml.replace("Fireball", "Herald of Ash")).unwrap();
        assert!(active.flagged_nodes.is_empty());
    }
    #[test]
    fn useful_summary_without_conflicts_and_explicit_totals() {
        let input = SAMPLE.replace("526,9240", "62034,9240")
            .replace("{prefix}10% increased Attack Speed", "4% additional Physical Damage Reduction\n+8% of Armour also applies to Elemental Damage while Shapeshifted");
        let report = import(&input).unwrap();
        assert!(report.findings.is_empty(), "{:?}", report.findings);
        assert_eq!(report.keystones, ["Chaos Inoculation"]);
        assert!(report.notables.iter().any(|n| n == "Prism Guard"));
        assert_eq!(&report.defence.unwrap()[7..=8], &[0, 30]);
        assert!(report.armour_partial && report.armour_estimated);
        assert!(report.gear[0]
            .notes
            .iter()
            .any(|s| s.contains("physical reduction")));
        assert!(report.gear[0]
            .notes
            .iter()
            .any(|s| s.contains("elemental armour")));
        assert!(report.notes.iter().any(|s| s.contains("Prism Guard")));
        let totals = input.replace(
            "</Build>",
            r#"
             <PlayerStat stat="BasePhysicalDamageReductionWhenHit" value="7"/>
             <PlayerStat stat="ArmourAppliesToElementalDamageTaken" value="35"/>
           </Build>"#,
        );
        let report = import(&totals).unwrap();
        assert_eq!(&report.defence.unwrap()[7..=8], &[7, 35]);
        assert!(!report.armour_estimated && !report.armour_partial);
        assert!(!report
            .notes
            .iter()
            .any(|s| s.contains("No total was exported")));
    }
    #[test]
    fn single_element_bonus_and_nonplayer_reduction() {
        let mut checks = Mitigation::new(&HashMap::new());
        assert!(checks
            .check(
                "Ally",
                "Minions have 10% additional Physical Damage Reduction"
            )
            .is_none());
        assert!(checks
            .check(
                "Totem",
                "Totems have 8% additional Physical Damage Reduction"
            )
            .is_none());
        assert!(checks
            .check("Ward", "+20% of Armour also applies to Cold Damage")
            .is_none());
        assert!(checks.flat.is_none());
    }
    #[test]
    fn elemental_armour_uses_equipment_selected_quest_and_titan_scaling() {
        let input=SAMPLE.replace("526,9240","62034,6872,33939,30115,61963")
            .replace("<WeaponSet2",r#"<Overrides><VariantOverride nodeId="61963" effectId="53541"/></Overrides><WeaponSet2"#)
            .replace("{prefix}10% increased Attack Speed","{suffix}{range:1}+(32-37)% of Armour also applies to Elemental Damage\n{variant:1}+100% of Armour also applies to Lightning Damage");
        let r = import(&input).unwrap();
        assert_eq!(r.armour_shared, 67);
        assert_eq!(r.defence.unwrap()[8], 67);
        assert_eq!(r.armour_by_element, [67, 111, 67]);
        assert!(r.armour_estimated && !r.armour_partial);
        assert!(r.armour_source.contains("Gear 37%"));
        let r = import(&input.replace("53541", "28333")).unwrap();
        assert_eq!(r.armour_by_element, [82, 126, 82]);
        let r = import(&input.replace("53541", "999999")).unwrap();
        assert!(r.armour_partial);
        assert_eq!(r.armour_shared, 67);
    }
    #[test]
    fn armour_ignores_duplicates_temporary_bonuses_and_inactive_sets() {
        let input=SAMPLE.replace("526,9240","62034,6872,51850,6735")
            .replace("nodes=\"632\"","nodes=\"632,6872\"")
            .replace("{prefix}10% increased Attack Speed","{range:0.5}+(32-37)% of Armour also applies to Elemental Damage\nAllocates Prism Guard")
            .replace(r#"<ItemSet id="1">"#,r#"<ItemSet id="1"><Slot name="Ring 1" itemId="1"/>"#)
            .replace("ColdResist","ColdResistOverCap");
        let r = import(&input).unwrap();
        assert!(r.defence.is_none() && r.armour_partial);
        assert_eq!(r.armour_by_element, [65, 65, 65]);
        assert_eq!(r.armour_chaos, 20);
        assert_eq!(r.gear.len(), 2);
        let r=import(&input.replace("</Build>",r#"<PlayerStat stat="ArmourAppliesToElementalDamageTaken" value="0"/><PlayerStat stat="ArmourAppliesToFireDamageTaken" value="28"/></Build>"#)).unwrap();
        assert_eq!(r.armour_by_element, [28, 0, 0]);
        assert!(!r.armour_partial);
    }
    #[test]
    fn skill_compatibility_is_based_on_active_set_and_tags_never_class() {
        let xml = SAMPLE.replace("526,9240","178,46171")
            .replace("</Build>",r#"<PlayerStat stat="Spirit" value="100"/><PlayerStat stat="SpiritUnreserved" value="100"/></Build>"#)
            .replace("{prefix}10% increased Attack Speed", "Adds 9 to 15 Physical Damage to Attacks\n{range:1}(8-12)% increased Reservation Efficiency of Herald Skills\n{range:0.5}+(25-27) to Dexterity\n+30 to Spirit")
            .replace("</PathOfBuilding2>", r#"
            <Skills activeSkillSet="2">
              <SkillSet id="1"><Skill><Gem nameSpec="Leap Slam"/></Skill></SkillSet>
              <SkillSet id="2">
                <Skill set1="true"><Gem skillId="IceNovaPlayer"/><Gem enabled="false" nameSpec="Herald of Ash"/></Skill>
                <Skill enabled="false"><Gem nameSpec="Future Skill"/></Skill>
                <Skill set1="false" set2="true"><Gem nameSpec="Leap Slam"/></Skill>
                <Skill source="Default Attack"><Gem nameSpec="Sword Slash"/></Skill>
              </SkillSet>
            </Skills></PathOfBuilding2>"#);
        let r = import(&xml).unwrap();
        assert_eq!(r.gear[0].conflicts.len(), 2, "{:?}", r.gear[0]);
        assert!(r.gear[0].notes.iter().any(|s| s.contains("Spirit spare")));
        assert!(r.gear[0].lines.iter().any(|s| s == "+26 to Dexterity"));
        assert!(r
            .flagged_nodes
            .iter()
            .any(|(id, s)| *id == 178 && s.starts_with("Unused  ·  ")));
        assert!(r
            .flagged_nodes
            .iter()
            .any(|(id, s)| *id == 46171 && s.contains("No Spirit reserved")));
        assert!(r.active_nodes.iter().all(|(id, _)| *id != 632));
        for enabled in [
            xml.replace(
                "enabled=\"false\" nameSpec=\"Herald",
                "enabled=\"true\" nameSpec=\"Herald",
            ),
            xml.replace(
                "enabled=\"false\"><Gem nameSpec=\"Future",
                "enabled=\"true\"><Gem nameSpec=\"Future",
            ),
            xml.replace("IceNovaPlayer", "FutureUnknownSkill"),
        ] {
            let review = import(&enabled).unwrap();
            assert!(review.gear[0].conflicts.is_empty());
            assert!(!review
                .flagged_nodes
                .iter()
                .any(|(_, s)| s.starts_with("Unused")));
        }
    }
    #[test]
    fn no_reservation_assumptions_from_partial_data_or_supports() {
        let input = SAMPLE.replace("{prefix}10% increased Attack Speed",
            "Adds 5 to 10 Cold Damage to Spells\n10% increased Spirit Reservation Efficiency\nAdds 6 to 12 Fire Damage\n+2 to Level of all Melee Skills");
        assert!(import(&input).unwrap().gear[0].conflicts.is_empty());
        let input = input.replace("</PathOfBuilding2>",
            r#"<Skills><Skill><Gem nameSpec="Leap Slam"/><Gem nameSpec="Rapid Attacks I"/></Skill></Skills></PathOfBuilding2>"#);
        let report = import(&input).unwrap();
        assert_eq!(report.gear[0].conflicts.len(), 1);
        assert!(report.gear[0].conflicts[0].contains("Spell-only"));
        assert!(import(&input.replace("Leap Slam", "Rapid Attacks II"))
            .unwrap()
            .gear[0]
            .conflicts
            .is_empty());
        assert_eq!(
            mod_line(
                "{corruptedRange:1.4}{range:0.5}+(25-27) to Dexterity",
                None,
                false
            )
            .as_deref(),
            Some("+(25-27) to Dexterity")
        );
    }
    #[test]
    fn bucklers_count_as_shields_and_quest_rewards_are_not_refundable() {
        for shield in ["Aegis Buckler", "Aureate Targe"] {
            let input = SAMPLE
                .replace("Tawhoan Tower Shield", shield)
                .replace("526,9240", "14793,14354,46213,55625");
            let r = import(&input).unwrap();
            assert!(r.summary.contains("Shield"));
            assert!(!r
                .flagged_nodes
                .iter()
                .any(|(id, _)| matches!(id, 14354 | 46213 | 55625)));
        }
    }
    #[test]
    fn armour_breakdown_matches_the_protection_limits() {
        let xml = SAMPLE.replace(
            "</Build>",
            r#"
          <PlayerStat stat="ArmourAppliesToChaosDamageTaken" value="1500"/>
          <PlayerStat stat="ArmourAppliesToElementalDamageTaken" value="1250"/>
          <PlayerStat stat="ArmourAppliesToFireDamageTaken" value="1300"/>
          </Build>"#,
        );
        let report = import(&xml).unwrap();
        assert_eq!(report.armour_chaos, 1000);
        assert_eq!(report.armour_shared, 1000);
        assert_eq!(report.armour_by_element[0], 2000);
        assert!(report.armour_partial && report.armour_source.contains("Capped"));
    }

    #[test]
    fn active_references_distinguish_empty_from_broken_slots() {
        let slot = r#"<Slot name="Weapon 2" itemId="2"/>"#;
        for id in ["999", "1"] {
            let xml = SAMPLE.replace(slot, &format!(r#"<Slot name="Weapon 2" itemId="{id}"/>"#));
            assert!(import(&xml).is_err());
        }
        for empty in ["", r#"<Slot name="Weapon 2" itemId="0"/>"#] {
            assert_eq!(import(&SAMPLE.replace(slot, empty)).unwrap().gear.len(), 1);
        }
    }

    #[test]
    fn clipped_headers_do_not_persist_metadata() {
        for xml in [
            SAMPLE.replace("Akoyan Spear\n", ""),
            SAMPLE.replace("Shooting Star", "Note: private 123"),
        ] {
            assert!(import(&xml).is_err());
        }
        assert!(parse_line("Armour: 20 Note: private 123", None, false, true).is_none());
    }

    #[test]
    fn comparison_marks_ambiguous_attribute_selection() {
        for tag in ["group:1", "variant:1"] {
            let raw = format!("{{{tag}}}+20 to Dexterity");
            assert!(mod_line(&raw, None, false).is_none());
            let xml = SAMPLE
                .replace("Selected Variant: 2", "")
                .replace("{prefix}10% increased Attack Speed", &raw);
            let report = import(&xml).unwrap();
            assert!(report.gear[0]
                .lines
                .iter()
                .any(|s| s == "(unresolved) +20 to Dexterity"));
        }
        assert!(parse_line("{variant:1}+20 to Dexterity", Some("2"), false, true).is_none());
        assert!(parse_line("{disabled}+20 to Dexterity", None, false, true).is_none());
    }

    #[test]
    fn ambiguous_active_items_and_duplicate_snapshots_are_not_merged() {
        for extra in ["<Build/>", "<Tree/>", "<Items/>"] {
            let input = SAMPLE.replace("</PathOfBuilding2>", &format!("{extra}</PathOfBuilding2>"));
            assert!(import(&input).unwrap_err().contains("Ambiguous"));
        }
        let defs = SAMPLE.replace(r#"<Item id="3">"#, r#"<Item id="1">"#);
        assert!(import(&defs)
            .unwrap_err()
            .contains("Duplicate equipped item"));
        let slots = SAMPLE.replace(
            r#"<ItemSet id="2">"#,
            r#"<ItemSet id="2"><Slot name="Weapon 1" itemId="3"/>"#,
        );
        assert!(import(&slots)
            .unwrap_err()
            .contains("Conflicting equipped slot"));
        let other = slots.replace(r#"activeItemSet="2""#, r#"activeItemSet="1""#);
        assert_eq!(import(&other).unwrap().gear[0].base, "Recurve Bow");
    }

    #[test]
    fn review_stats_skip_character_damage_and_unknown_fields() {
        let doc = Document::parse(
            r#"<Build>
              <PlayerStat stat="CombinedDPS" value="1234"/>
              <PlayerStat stat="AverageHit" value="200"/>
              <PlayerStat stat="UnknownStat" value="1"/>
              <PlayerStat stat="Spirit" value="100"/>
              <PlayerStat stat="ReqStr" value="101.5"/>
              <PlayerStat stat="ArmourAppliesToLightningDamageTaken" value="20"/>
            </Build>"#,
        )
        .unwrap();
        let stats = player_stats(doc.root_element());
        assert_eq!(
            stats,
            HashMap::from([
                ("Spirit", 100),
                ("ReqStr", 102),
                ("ArmourAppliesToLightningDamageTaken", 20),
            ])
        );
    }

    #[test]
    fn conflicting_available_pools_cannot_fall_back_to_full_pools() {
        for key in ["LifeUnreserved", "EnergyShieldRecoveryCap"] {
            for values in [
                r#"value="NaN""#.to_owned(),
                format!(r#"value="1"/><PlayerStat stat="{key}" value="1.9""#),
            ] {
                let xml = SAMPLE.replace("</Build>", &format!(
                    r#"<PlayerStat stat="{key}" {values}/><PlayerStat stat="TotalEHP" value="1234"/></Build>"#
                ));
                let report = import(&xml).unwrap();
                assert!(report.defence.is_none(), "{key} {values}");
                assert_eq!(report.pob.ehp, Some(1234.));
            }
        }
        let xml = SAMPLE.replace(
            "</Build>",
            r#"
          <PlayerStat stat="BasePhysicalDamageReduction" value="40"/>
          <PlayerStat stat="BasePhysicalDamageReductionWhenHit" value="invalid"/>
          <PlayerStat stat="Dex" value="120.4"/>
          <PlayerStat stat="ReqDex" value="110.1"/></Build>"#,
        );
        let review = import(&xml).unwrap();
        assert_eq!(review.defence.unwrap()[7], 0);
        assert_eq!(review.attributes[1], Some((120, 111)));
    }

    #[test]
    fn invalid_equipment_selectors_do_not_fall_back_to_other_gear() {
        let unknown = SAMPLE
            .replace("activeItemSet=\"2\"", "activeItemSet=\"99\"")
            .replace("</Items>", "<Slot name=\"Weapon 1\" itemId=\"3\"/></Items>");
        assert!(import(&unknown).unwrap_err().contains("active item set"));
        let duplicate = SAMPLE.replace("<ItemSet id=\"1\">", "<ItemSet id=\"2\">");
        assert!(import(&duplicate).unwrap_err().contains("active item set"));
        for bad in ["4", "0", "none", ""] {
            let xml = SAMPLE.replace(
                "<ItemSet id=\"2\">",
                &format!("<ItemSet id=\"2\" weaponSet=\"{bad}\">"),
            );
            assert!(import(&xml).unwrap_err().contains("weapon set"));
        }
        for bad in ["bogus", "0", "99", ""] {
            let xml = SAMPLE.replace("Selected Variant: 2", &format!("Selected Variant: {bad}"));
            assert!(import(&xml).unwrap_err().contains("item variant"));
            let other = xml.replace("activeItemSet=\"2\"", "activeItemSet=\"1\"");
            assert_eq!(import(&other).unwrap().gear[0].base, "Recurve Bow");
        }
        // A declared plain version may legitimately have no tagged modifiers.
        let plain = SAMPLE.replace(
            "Selected Variant: 2",
            "Variant: Red\nVariant: Blue\nVariant: Plain\nSelected Variant: 3",
        );
        assert_eq!(
            import(&plain).unwrap().gear[0].lines,
            ["10% increased Attack Speed"]
        );
        let legacy = sample("Ranger", "526,378").replace(
            "</PathOfBuilding2>",
            r#"
            <Items><Item id="1">Rarity: NORMAL
Recurve Bow</Item><Slot name="Weapon 1" itemId="1"/></Items></PathOfBuilding2>"#,
        );
        assert_eq!(import(&legacy).unwrap().gear[0].base, "Recurve Bow");
        assert!(import(&legacy.replace("<Items>", "<Items activeItemSet=\"7\">")).is_err());
    }

    #[test]
    fn selected_weapons_and_omitted_resistances() {
        let swapped = SAMPLE.replace(
            r#"<ItemSet id="2">"#,
            r#"<ItemSet id="2" weaponSet="2"><Slot name="Weapon 1 Swap" itemId="3"/>"#,
        );
        let r = import(&swapped).unwrap();
        assert_eq!(r.gear.len(), 1);
        assert_eq!(r.gear[0].base, "Recurve Bow");
        assert!(r.findings.iter().any(|s| s.contains("Spear")));
        assert!(r.findings.iter().any(|s| s.contains("Shield")));
        let missing = import(&SAMPLE.replace("ColdResist", "ColdResistOverCap")).unwrap();
        assert!(missing.defence.is_none());
    }

    #[test]
    fn weapon_set_overlap_keeps_nodes_in_active_set() {
        for swap_tags in [
            r#"<WeaponSet2 nodes="632,9240"/><WeaponSet1 nodes="9240"/>"#,
            r#"<WeaponSet1 nodes="9240"/><WeaponSet2 nodes="632,9240"/>"#,
        ] {
            let xml = SAMPLE.replace(r#"<WeaponSet2 nodes="632"/>"#, swap_tags);
            let r = import(&xml).unwrap();
            assert_eq!(r.active_nodes.len(), 7);
            assert!(r.active_nodes.iter().any(|(id, _)| *id == 9240));
            assert!(r.active_nodes.iter().all(|(id, _)| *id != 632));
        }
        let xml = SAMPLE
            .replace(r#"<ItemSet id="2">"#, r#"<ItemSet id="2" weaponSet="2">"#)
            .replace(
                r#"<WeaponSet2 nodes="632"/>"#,
                r#"<WeaponSet1 nodes="9240,27687"/><WeaponSet2 nodes="632,9240"/>"#,
            );
        let r = import(&xml).unwrap();
        assert_eq!(r.active_nodes.len(), 7);
        assert!(r.active_nodes.iter().any(|(id, _)| *id == 9240));
        assert!(r.active_nodes.iter().any(|(id, _)| *id == 632));
        assert!(r.active_nodes.iter().all(|(id, _)| *id != 27687));
    }

    #[test]
    fn self_link_does_not_turn_endpoint_into_connector() {
        for version in ["0_5", "1_0"] {
            let dict = dictionary(version).unwrap();
            let links = &dict.nodes[&35653].2;
            assert!(links.contains(&35653));
            let leaf = BTreeSet::from([35653, 3717]);
            let bridge = BTreeSet::from([35653, 3717, 65468]);
            assert!(!is_connector(35653, links, &leaf));
            assert!(is_connector(35653, links, &bridge));
        }
    }
    #[test]
    fn rejects_invalid_inputs_and_unknown_trees() {
        for input in [
            "".to_string(),
            "https://example.com/".to_string(),
            "<PathOfBuilding/>".to_string(),
            SAMPLE.replace("1_0", "1_8"),
            SAMPLE.replace("activeSpec=\"2\"", "activeSpec=\"0\""),
            SAMPLE.replace("56349", "atypical"),
            "a".repeat(MAX_SOURCE + 1),
            URL_SAFE_NO_PAD.encode(zipped(&"x".repeat(MAX_XML + 12))),
            "<!DOCTYPE foo [<!ENTITY a 'bad'>]><PathOfBuilding2>&a;</PathOfBuilding2>".to_string(),
        ] {
            assert!(import(&input).is_err());
        }
    }
}
