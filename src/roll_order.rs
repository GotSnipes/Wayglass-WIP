//! Display hints only. Compare original rolls and scopes, never the short labels.

pub fn title(category: &str) -> &'static str {
    match category {
        "accessory.ring" => "Ring",
        "accessory.amulet" => "Amulet",
        "accessory.belt" => "Belt",
        "armour.helmet" => "Helmet",
        "armour.chest" => "Body Armour",
        "armour.gloves" => "Gloves",
        "armour.boots" => "Boots",
        "armour.shield" => "Shield",
        "armour.buckler" => "Buckler",
        "armour.focus" => "Focus",
        "armour.quiver" => "Quiver",
        "weapon.bow" => "Bow",
        "weapon.crossbow" => "Crossbow",
        "weapon.dagger" => "Dagger",
        "weapon.flail" => "Flail",
        "weapon.oneaxe" => "One-Hand Axe",
        "weapon.onemace" => "One-Hand Mace",
        "weapon.onesword" => "One-Hand Sword",
        "weapon.twoaxe" => "Two-Hand Axe",
        "weapon.twomace" => "Two-Hand Mace",
        "weapon.twosword" => "Two-Hand Sword",
        "weapon.sceptre" => "Sceptre",
        "weapon.spear" => "Spear",
        "weapon.staff" => "Staff",
        "weapon.talisman" => "Talisman",
        "weapon.trap" => "Trap Tool",
        "weapon.wand" => "Wand",
        "weapon.warstaff" => "Quarterstaff",
        "flask" => "Flask",
        "flask.charm" | "charm" => "Charm",
        "jewel" => "Jewel",
        _ => "Equipment",
    }
}

// Accept both a stripped label and the leftover % or # of a stat template.
fn key(label: &str) -> String {
    label
        .split_whitespace()
        .filter(|s| !s.chars().all(|c| matches!(c, '+' | '#' | '%' | '−' | '-')))
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}

/// Lower ranks appear first. Keep like ranks in the original tooltip order.
pub fn rank(category: &str, label: &str) -> u16 {
    let text = key(label);
    let s = text.as_str();
    let level = s.starts_with("to level of ") || s.starts_with("level of ");
    let granted = s.starts_with("grants skill")
        || s.starts_with("granted skill")
        || s.starts_with("skill · ");
    let spirit = matches!(s, "spirit" | "to spirit" | "increased spirit");
    let flat = s.starts_with("adds ") && s.contains("damage");
    let crit = s.contains("critical hit chance") || s.contains("critical damage bonus");
    let defence = matches!(
        s,
        "armour" | "evasion" | "evasion rating" | "energy shield" | "runic ward"
    );
    let life = matches!(
        s,
        "maximum life" | "to maximum life" | "increased maximum life"
    );
    let resist = s.ends_with(" resistance") || s.ends_with(" resistances");

    match category {
        "weapon.wand" | "weapon.staff" | "armour.focus" => match s {
            _ if level => return 0,
            _ if granted => return 1,
            "increased spell damage" | "more spell damage" => return 2,
            "increased cast speed" => return 3,
            "increased critical hit chance for spells"
            | "increased critical spell damage bonus" => return 4,
            "increased fire damage"
            | "increased cold damage"
            | "increased lightning damage"
            | "increased chaos damage"
            | "increased elemental damage" => return 5,
            _ if s.ends_with(" to spells") || s.ends_with(" with spells") => return 5,
            _ if spirit || s == "to maximum mana" => return 6,
            _ => {}
        },
        "weapon.sceptre" => match s {
            _ if spirit => return 0,
            "to level of all minion skills" => return 1,
            _ if granted || level => return 2,
            _ if s.starts_with("minions ") => return 3,
            _ if s.starts_with("allies in your presence ") => return 4,
            _ => {}
        },
        "armour.quiver" => match s {
            _ if level || s.contains("additional arrow") => return 0,
            _ if flat => return 1,
            "increased attack speed" | "increased projectile speed" => return 2,
            _ if crit => return 3,
            _ => {}
        },
        c if c.starts_with("weapon.") => match s {
            "physical damage" | "physical dps" => return 0,
            "elemental damage" | "elemental dps" | "fire damage" | "cold damage"
            | "lightning damage" | "chaos damage" => return 1,
            "attacks per second" | "reload time" => return 2,
            "critical hit chance" | "critical strike chance" => return 3,
            _ if level || s.contains("additional arrow") => return 4,
            "increased physical damage" | "increased attack speed" => return 5,
            _ if flat => return 6,
            _ if crit || s == "to accuracy rating" => return 7,
            _ => {}
        },
        "accessory.amulet" if level || spirit => return 0,
        "accessory.belt" if s.contains("charm slot") => return 0,
        "accessory.ring" if flat || resist || life => return 1,
        "armour.boots" if s == "increased movement speed" => return 0,
        "armour.gloves" if s == "increased attack speed" || flat || level => return 0,
        "armour.helmet" | "armour.chest" if spirit || level || defence => return 0,
        "armour.shield" | "armour.buckler" if s.contains("block") => return 0,
        "flask" | "flask.charm" | "charm" if s.contains("recover") || s.contains("duration") => {
            return 0
        }
        "jewel" if life || level || s.contains("radius") => return 0,
        _ => {}
    }
    match s {
        _ if level || granted => 10,
        _ if spirit => 11,
        _ if defence => 12,
        _ if life || s == "to maximum energy shield" => 13,
        _ if resist => 14,
        "to strength" | "to dexterity" | "to intelligence" | "to all attributes" => 15,
        "to maximum mana" | "increased mana regeneration rate" => 16,
        _ if flat || s.contains("damage") || crit => 17,
        _ if s.contains("charges") || s.contains("speed") => 18,
        _ if s.contains("armour") || s.contains("evasion") || s.contains("energy shield") => 19,
        _ => 30,
    }
}

pub fn short(label: &str) -> String {
    let text = key(label);
    let s = text.as_str();
    if let Some(family) = s
        .strip_prefix("to level of all ")
        .or_else(|| s.strip_prefix("level of all "))
        .and_then(|v| v.strip_suffix(" skills"))
    {
        let suffix = if family.len() > 10 { "lvls" } else { "levels" };
        return format!("All {} {suffix}", words(family));
    }
    for start in [
        "skill · ",
        "grants skill: level ",
        "grants skills: level ",
        "grants skill: ",
    ] {
        if let Some(name) = s.strip_prefix(start) {
            return format!("{} Level", words(name));
        }
    }
    match s {
        "attacks per second" => return "Attacks/sec".into(),
        "minions deal increased damage" => return "Inc. Minion Damage".into(),
        "minions have increased maximum life" => return "Inc. Minion Max Life".into(),
        "minions have increased attack and cast speed" => return "Inc. Minion Atk & Cast".into(),
        "increased mana regeneration rate" => return "Inc. Mana Regen Rate".into(),
        "increased armour, evasion and energy shield" => return "Inc. Armour, Eva & ES".into(),
        "increased armour and evasion" => return "Inc. Armour & Eva".into(),
        "increased evasion and energy shield" => return "Inc. Evasion & ES".into(),
        "increased attack and cast speed" => return "Inc. Atk & Cast Speed".into(),
        "increased critical hit chance for spells" => return "Inc. Spell Crit Chance".into(),
        "increased critical hit chance for attacks" => return "Inc. Attack Crit Chance".into(),
        "increased critical spell damage bonus" => return "Inc. Spell Crit Bonus".into(),
        "increased critical damage bonus for attack damage" => {
            return "Inc. Attack Crit Bonus".into()
        }
        "increased elemental damage with attacks" => return "Inc. Elem. Attack Dmg".into(),
        "increased rarity of items found" => return "Inc. Item Rarity".into(),
        "to all elemental resistances" => return "All Elemental Res".into(),
        "to all maximum elemental resistances" => return "All Max Elem. Res".into(),
        "to all attributes" => return "All Attributes".into(),
        "to strength and dexterity" => return "+ Str & Dex".into(),
        "to strength and intelligence" => return "+ Str & Int".into(),
        "to dexterity and intelligence" => return "+ Dex & Int".into(),
        "to maximum life" => return "Max Life".into(),
        "to maximum mana" => return "Max Mana".into(),
        "to maximum energy shield" => return "Max ES".into(),
        "to maximum runic ward" => return "Max Runic Ward".into(),
        _ => {}
    }
    if let Some(rest) = s.strip_prefix("adds ") {
        let rest = rest.strip_prefix("to ").unwrap_or(rest);
        if let Some((ty, scope)) = rest.split_once(" damage") {
            return format!("Added {}", words(&format!("{ty}{scope}")));
        }
    }
    if let Some(rest) = s
        .strip_prefix("gain of damage as extra ")
        .and_then(|v| v.strip_suffix(" damage"))
    {
        return format!("Gain as Extra {}", words(rest));
    }
    if let Some(rest) = s
        .strip_prefix("gain of physical damage as extra ")
        .and_then(|v| v.strip_suffix(" damage"))
    {
        return format!("Phys as Extra {}", words(rest));
    }
    let s = s
        .strip_prefix("to ")
        .filter(|v| v.ends_with("resistance") || v.ends_with("resistances"))
        .unwrap_or(s);
    let s = s
        .replace("allies in your presence have ", "allies in presence · ")
        .replace("allies in your presence deal ", "allies in presence · ")
        .replace("minions have ", "minion ")
        .replace("minions deal ", "minion ")
        .replace("critical damage bonus", "crit bonus")
        .replace("critical hit chance", "crit chance")
        .replace("critical strike chance", "crit chance")
        .replace("energy shield", "es")
        .replace("evasion rating", "evasion")
        .replace("gain of damage as extra ", "gain as extra ")
        .replace("gain of physical damage as extra ", "phys as extra ")
        .replace(" and ", " & ");
    words(&s)
}

fn words(s: &str) -> String {
    let mut out = String::new();
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        let part = match word {
            "increased" => "Inc.",
            "reduced" => "Red.",
            "maximum" => "Max",
            "minimum" => "Min",
            "resistance" | "resistances" => "Res",
            "critical" => "Crit",
            "physical" => "Phys",
            "lightning" if s.len() > 24 => "Ltng.",
            "elemental" => "Elem.",
            "damage" if s.len() > 19 => "Dmg",
            "es" => "ES",
            "dps" => "DPS",
            "to" if out.is_empty() => "+",
            "to" | "of" | "with" | "per" | "on" | "in" | "for" | "as" | "while" | "when" | "if" => {
                word
            }
            _ => {
                let mut chars = word.chars();
                if let Some(c) = chars.next() {
                    out.extend(c.to_uppercase());
                    out.push_str(chars.as_str());
                }
                continue;
            }
        };
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_equipment_category_has_a_name() {
        for line in include_str!("../data/trade/items.tsv").lines() {
            let Some(c) = line.split('\t').nth(3) else {
                continue;
            };
            if !c.is_empty() && !c.starts_with("map") {
                assert_ne!(title(c), "Equipment", "{c}");
            }
        }
        assert_eq!(title("weapon.warstaff"), "Quarterstaff");
        assert_eq!(title("armour.chest"), "Body Armour");
        assert_eq!(title(""), "Equipment");
    }

    #[test]
    fn compare_roles_before_generic_stats() {
        for (category, first, later) in [
            (
                "weapon.wand",
                "to Level of all Fire Spell Skills",
                "Physical Damage",
            ),
            ("weapon.staff", "increased Cast Speed", "to maximum Mana"),
            ("weapon.warstaff", "Physical Damage", "increased Cast Speed"),
            ("weapon.sceptre", "Spirit", "increased Spell Damage"),
            (
                "armour.quiver",
                "Adds Fire Damage to Attacks",
                "to maximum Life",
            ),
            (
                "armour.boots",
                "increased Movement Speed",
                "to Fire Resistance",
            ),
            ("armour.shield", "Block Chance", "to Dexterity"),
            ("accessory.belt", "Charm Slots", "to maximum Life"),
        ] {
            assert!(rank(category, first) < rank(category, later), "{category}");
        }
    }

    #[test]
    fn labels_keep_the_mechanic_and_recipient() {
        assert_eq!(short("to maximum Life"), "Max Life");
        assert_eq!(short("#% increased Physical Damage"), "Inc. Phys Dmg");
        assert_eq!(short("Adds Fire Damage"), "Added Fire");
        assert_eq!(short("Skill · Chaos Bolt"), "Chaos Bolt Level");
        assert_eq!(
            short("Adds # to # Fire Damage to Attacks"),
            "Added Fire to Attacks"
        );
        assert_eq!(
            short("to Level of all Fire Spell Skills"),
            "All Fire Spell levels"
        );
        for (a, b) in [
            ("Critical Hit Chance", "increased Critical Hit Chance"),
            ("to maximum Life", "increased maximum Life"),
            ("to maximum Fire Resistance", "to Fire Resistance"),
            (
                "to Level of all Fire Skills",
                "to Level of all Fire Spell Skills",
            ),
            ("increased Damage", "Minions deal increased Damage"),
            (
                "increased Cast Speed",
                "Allies in your Presence have increased Cast Speed",
            ),
            (
                "Gain of Damage as Extra Cold Damage",
                "Gain of Physical Damage as Extra Cold Damage",
            ),
            (
                "increased Cast Speed",
                "increased Cast Speed while on Full Mana",
            ),
            ("Adds Cold Damage", "Adds Cold Damage to Spells"),
        ] {
            assert_ne!(short(a), short(b));
        }
    }
}
