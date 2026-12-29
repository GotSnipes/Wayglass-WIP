//! Compare a selected skill set with explicit, narrowly scoped modifiers.
//! A missing or unrecognized active skill disables absence-based judgments.
use super::{child, HashMap, LazyLock, Node, Read, ZlibDecoder};

// Bit order is shared with data/passives/pack-skills.cjs.
const ACTIVE: u16 = 1;
const ATTACK: u16 = 2;
const SPELL: u16 = 4;
const HERALD: u16 = 8;
const COMPANION: u16 = 16;
const MINION: u16 = 32;
const META: u16 = 64;
const PERSISTENT: u16 = 128;
const MELEE: u16 = 256;
const PROJECTILE: u16 = 512;
const TOTEM: u16 = 1024;
const WARCRY: u16 = 2048;
const BANNER: u16 = 4096;
const SUPPORT: u16 = 8192;
const RESERVES: u16 = PERSISTENT | HERALD | MINION | COMPANION | META | BANNER | TOTEM;

static GEMS: LazyLock<HashMap<String, u16>> = LazyLock::new(|| {
    let mut json = Vec::new();
    let bytes: &[u8] = include_bytes!("../../data/passives/skills.z");
    if ZlibDecoder::new(bytes).read_to_end(&mut json).is_err() {
        return HashMap::new();
    }
    serde_json::from_slice(&json).unwrap_or_default()
});

#[derive(Default)]
pub(super) struct Skills {
    tags: u16,
    support_tags: u16,
    known: bool,
    spirit: Option<(i32, i32)>,
    no_spirit: bool,
}
fn enabled(n: Node<'_, '_>) -> bool {
    !matches!(n.attribute("enabled"), Some("false" | "0"))
}
impl Skills {
    pub fn inspect(
        root: Node<'_, '_>,
        weapon: u8,
        stats: &HashMap<&str, i32>,
        no_spirit: bool,
        redirected: bool,
    ) -> Self {
        let spirit = stats
            .get("Spirit")
            .zip(stats.get("SpiritUnreserved"))
            .map(|(&t, &f)| (t, f))
            .filter(|(t, f)| (1..=100_000).contains(t) && (0..=*t).contains(f));
        let mut out = Self {
            spirit,
            no_spirit,
            ..Self::default()
        };
        let Some(skills) = child(root, "Skills") else {
            return out;
        };
        let id = skills.attribute("activeSkillSet").unwrap_or("1");
        let has_sets = skills.children().any(|n| n.has_tag_name("SkillSet"));
        let set = if has_sets {
            let Some(found) = skills
                .children()
                .find(|n| n.has_tag_name("SkillSet") && n.attribute("id") == Some(id))
            else {
                return out;
            };
            found
        } else {
            skills
        };
        let key = format!("set{weapon}");
        let mut primary = false;
        for group in set
            .children()
            .filter(|n| n.has_tag_name("Skill") && enabled(*n))
        {
            if matches!(group.attribute(key.as_str()), Some("false" | "0"))
                || group.attribute("source") == Some("Default Attack")
            {
                continue;
            }
            // An unmodelled item/ascendancy-granted skill makes an absence
            // claim unsafe. An empty, ordinary group is just an unused slot.
            if group.attribute("source").is_some_and(|s| !s.is_empty())
                && !group.children().any(|n| n.has_tag_name("Gem"))
            {
                return out;
            }
            for gem in group
                .children()
                .filter(|n| n.has_tag_name("Gem") && enabled(*n))
            {
                let tags = ["skillId", "gemId", "nameSpec"]
                    .into_iter()
                    .filter_map(|attr| gem.attribute(attr))
                    .find_map(|key| {
                        GEMS.get(key.trim_start_matches("Metadata/Items/Gems/"))
                            .copied()
                    });
                let Some(tags) = tags else { return out };
                if tags & ACTIVE != 0 {
                    out.tags |= tags;
                    primary |= tags & SUPPORT == 0;
                }
                if tags & SUPPORT != 0 {
                    out.support_tags |= tags;
                }
            }
        }
        out.known = primary && !redirected;
        out
    }

    /// Only exact, positive modifiers whose *entire* benefit requires the
    /// same skill family. A single other line protects the whole passive.
    pub fn missing_family(&self, lines: &[String]) -> Option<&'static str> {
        if !self.known
            || self.tags & (ATTACK | SPELL) == 0
            || self.tags & (META | TOTEM | COMPANION | MINION) != 0
        {
            return None;
        }
        let family = |line: &str| {
            let text = line.to_ascii_lowercase();
            let (head, effect) = text.split_once("% increased ")?;
            let (subject, n) = head.rsplit_once(' ').unwrap_or(("", head));
            if n.parse::<u16>().ok()? == 0 {
                return None;
            }
            Some(match (subject, effect) {
                (
                    "",
                    "attack damage"
                    | "damage with attacks"
                    | "attack speed"
                    | "attack area damage"
                    | "area of effect for attacks"
                    | "critical damage bonus for attack damage"
                    | "attack cold damage"
                    | "elemental damage with attacks",
                ) => (ATTACK, "attack"),
                (
                    "",
                    "spell damage"
                    | "cast speed"
                    | "spell area damage"
                    | "critical spell damage bonus",
                )
                | ("spell skills have", "area of effect") => (SPELL, "spell"),
                ("", "melee damage" | "melee attack speed") => (MELEE, "melee"),
                ("", "projectile damage" | "projectile stun buildup") => (PROJECTILE, "projectile"),
                ("", "totem damage" | "totem life" | "totem placement speed") => (TOTEM, "totem"),
                (
                    "",
                    "warcry speed"
                    | "warcry cooldown recovery rate"
                    | "warcry duration"
                    | "damage with warcries",
                ) => (WARCRY, "warcry"),
                ("herald skills deal", "damage") => (HERALD, "Herald"),
                ("minions deal", "damage")
                | (
                    "minions have",
                    "maximum life" | "attack and cast speed" | "critical damage bonus",
                )
                | ("", "minion duration") => (MINION | COMPANION, "minion"),
                ("companions deal", "damage") | ("companions have", "maximum life") => {
                    (COMPANION, "companion")
                }
                _ => return None,
            })
        };
        let (required, label) = family(lines.first()?)?;
        if (self.tags | self.support_tags) & required != 0
            || lines
                .iter()
                .skip(1)
                .any(|s| family(s) != Some((required, label)))
        {
            return None;
        }
        Some(label)
    }

    pub fn conflict(&self, line: &str) -> Option<String> {
        let text = line.to_ascii_lowercase();
        let text = text.as_str();
        let amount = text
            .trim_start_matches('+')
            .split_once("% increased ")
            .filter(|(n, _)| n.parse::<u16>().is_ok_and(|v| v > 0))
            .map(|(_, tail)| tail);
        if self.no_spirit
            && (amount == Some("spirit reservation efficiency")
                || text.starts_with('+') && text.ends_with(" to spirit"))
        {
            return Some("Embrace the Night removes Spirit. Check for conversions.".into());
        }
        if !self.known {
            return None;
        }
        let has = |bits| self.tags & bits != 0;
        if let Some(effect) = amount {
            if effect == "spirit reservation efficiency"
                && self.spirit.is_some_and(|(total, free)| total == free)
                && !has(RESERVES)
            {
                return Some("No Spirit reserved. Check swaps before replacing efficiency.".into());
            }
            for (suffix, flag, label) in [
                ("herald skills", HERALD, "Herald"),
                ("companion skills", COMPANION, "Companion"),
                ("minion skills", MINION | COMPANION, "Minion"),
                ("meta skills", META, "Meta"),
            ] {
                if effect.strip_prefix("reservation efficiency of ") == Some(suffix) && !has(flag) {
                    return Some(format!(
                        "No {label} skill enabled. Recheck this reservation bonus."
                    ));
                }
            }
        }
        if !has(META)
            && text
                .strip_prefix("meta skills have ")
                .and_then(|s| s.strip_suffix("% increased reservation efficiency"))
                .is_some_and(|v| v.parse::<f64>().is_ok_and(|n| n > 0.))
        {
            return Some("No Meta skill enabled. Recheck this reservation bonus.".into());
        }
        // Only exact attack/spell modifiers. Avoid claiming a flat weapon
        // damage roll, minion modifier or situational line is wasted.
        let added = text.starts_with("adds ")
            && !text.contains(" while ")
            && !text.contains(" if ")
            && !text.contains("minion");
        let level = text
            .strip_prefix('+')
            .and_then(|s| s.split_once(" to level of all "))
            .filter(|(v, _)| v.parse::<u16>().is_ok_and(|n| n > 0))
            .map(|(_, s)| s);
        let attack = added && text.ends_with(" damage to attacks")
            || level == Some("attack skills")
            || matches!(amount, Some("attack damage" | "damage with attacks"));
        if attack
            && has(SPELL)
            && !has(ATTACK | MINION | COMPANION | TOTEM | META)
            && self.support_tags & ATTACK == 0
        {
            return Some("Attack-only bonus. Enabled gems use spells. Check spell rolls.".into());
        }
        let spell = added && text.ends_with(" damage to spells") || level == Some("spell skills");
        if spell
            && has(ATTACK)
            && !has(SPELL | MINION | COMPANION | TOTEM | META)
            && self.support_tags & SPELL == 0
        {
            return Some("Spell-only bonus. Enabled gems use attacks. Check attack rolls.".into());
        }
        for (suffix, tag, label) in [
            ("melee skills", MELEE, "melee"),
            ("projectile skills", PROJECTILE, "projectile"),
            ("warcry skills", WARCRY, "warcry"),
            ("minion skills", MINION | COMPANION, "minion"),
        ] {
            if level == Some(suffix)
                && !has(tag | META | TOTEM)
                && self.support_tags & tag == 0
            {
                return Some(format!(
                    "No enabled {label} skill gains these levels. Check swaps."
                ));
            }
        }
        None
    }
    pub fn caution(&self, line: &str) -> Option<String> {
        let (total, free) = self.spirit?;
        let amount = line
            .strip_prefix('+')?
            .strip_suffix(" to Spirit")?
            .parse::<u16>()
            .ok()?;
        if free > 0 && amount > 0 && i32::from(amount) <= total {
            return Some(format!(
                "{free} of {total} Spirit spare. Check scaling before changing +{amount}."
            ));
        }
        None
    }
}
