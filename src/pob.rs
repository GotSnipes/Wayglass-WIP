//! Read only the saved calculation outputs of the active PoB2 configuration.
//! See PathOfBuildingCommunity/PathOfBuilding-PoE2, src/Modules/Build.lua
//! (buildMode:Save), BuildDisplayStats.lua and Calcs.lua (calcFullDPS).
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Snapshot {
    /// All groups PoB included in Full DPS. Never add the rows below to this.
    pub full_dps: Option<f64>,
    /// The selected skill, including its applicable damage over time.
    pub combined_dps: Option<f64>,
    /// Selected skill hit DPS only.
    pub total_dps: Option<f64>,
    pub average_hit: Option<f64>,
    /// Damage per use in average mode, not damage per second.
    pub combined_avg: Option<f64>,
    /// Selected skill TotalDotDPS, independent of FullDotDPS.
    pub dot_dps: Option<f64>,
    /// Selected minion's reported DPS. Its count may already affect Full DPS.
    pub minion_dps: Option<f64>,
    pub ehp: Option<f64>,
    /// Physical, fire, cold, lightning, chaos. Immunity can produce infinity.
    pub max_hits: [Option<f64>; 5],
    /// Points above the configured fire, cold, lightning and chaos caps.
    /// A zero means no spare resistance, not necessarily that the cap was met.
    pub overcap: [Option<f64>; 4],
    /// Largest exported FullDPSSkill contributions, with counts already applied.
    pub skills: Vec<(String, f64)>,
}

// Bounds on imported data, not game caps. Leave unusable values unknown.
const MAX_DAMAGE: f64 = 1e12;
const MAX_POOL: f64 = 1e10;
const MAX_OVER: f64 = 5_000.;
const MAX_SKILLS: usize = 12;
const MAX_HIT_KEYS: [&str; 5] = [
    "PhysicalMaximumHitTaken",
    "FireMaximumHitTaken",
    "ColdMaximumHitTaken",
    "LightningMaximumHitTaken",
    "ChaosMaximumHitTaken",
];
const OVER_KEYS: [&str; 4] = [
    "FireResistOverCap",
    "ColdResistOverCap",
    "LightningResistOverCap",
    "ChaosResistOverCap",
];

fn number(node: Node<'_, '_>, limit: f64, zero: bool) -> Option<f64> {
    let text = node.attribute("value")?;
    if text.len() > 48 {
        return None;
    }
    let n = text.trim().parse::<f64>().ok()?;
    (n.is_finite() && n <= limit && (n > 0. || zero && n == 0.)).then_some(n)
}

fn skill_label(node: Node<'_, '_>) -> Option<String> {
    // Invisible labels can otherwise occupy every top contribution slot and
    // displace real skills. Strip clipboard padding before testing emptiness.
    let padding = |c: char| c.is_whitespace() || matches!(c, '\u{200b}' | '\u{feff}' | '\u{2060}');
    let label = node.attribute("stat")?.trim_matches(padding);
    let part = node
        .attribute("skillPart")
        .unwrap_or("")
        .trim_matches(padding);
    let safe = |s: &str| {
        s.len() <= 256
            && !s.chars().any(|c| {
                c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
            })
    };
    if label.is_empty() || !safe(label) || !safe(part) {
        return None;
    }
    let name = if part.is_empty() || part == label {
        label.to_string()
    } else {
        format!("{label} · {part}")
    };
    (name.chars().count() <= 96).then_some(name)
}

impl Snapshot {
    pub(crate) fn from_build(build: Node<'_, '_>) -> Self {
        let mut skills = Vec::<(String, f64)>::new();
        let mut player: HashMap<&str, Option<f64>> = HashMap::new();
        let mut minion = HashMap::new();
        for row in build.children().filter(Node::is_element) {
            let Some(key) = row.attribute("stat") else {
                continue;
            };
            let (table, value) = if row.has_tag_name("PlayerStat") {
                let value = match key {
                    "FullDPS" | "CombinedDPS" | "TotalDPS" | "AverageHit" | "CombinedAvg"
                    | "TotalDotDPS" => number(row, MAX_DAMAGE, false),
                    "TotalEHP" => number(row, MAX_POOL, false),
                    _ if MAX_HIT_KEYS.contains(&key) => number(row, MAX_POOL, false),
                    _ if OVER_KEYS.contains(&key) => number(row, MAX_OVER, true),
                    _ => continue,
                };
                (&mut player, value)
            } else if row.has_tag_name("MinionStat") && matches!(key, "CombinedDPS" | "TotalDPS") {
                (&mut minion, number(row, MAX_DAMAGE, false))
            } else if row.has_tag_name("FullDPSSkill") {
                let Some(dps) = number(row, MAX_DAMAGE, false) else {
                    continue;
                };
                let position = skills.partition_point(|(_, n)| *n >= dps);
                if position < MAX_SKILLS {
                    if let Some(name) = skill_label(row) {
                        // Separate skill parts can share a name. Never merge,
                        // multiply or use their sum to reconstruct FullDPS.
                        skills.insert(position, (name, dps));
                        skills.truncate(MAX_SKILLS);
                    }
                }
                continue;
            } else {
                continue;
            };
            // A conflicting or invalid duplicate permanently invalidates only
            // this key, independent of tag order or subsequent duplicates.
            table
                .entry(key)
                .and_modify(|old| {
                    if *old != value {
                        *old = None;
                    }
                })
                .or_insert(value);
        }
        let stat = |key: &str| player.get(key).copied().flatten();
        Self {
            full_dps: stat("FullDPS"),
            combined_dps: stat("CombinedDPS"),
            total_dps: stat("TotalDPS"),
            average_hit: stat("AverageHit"),
            combined_avg: stat("CombinedAvg"),
            dot_dps: stat("TotalDotDPS"),
            minion_dps: minion
                .get("CombinedDPS")
                .or_else(|| minion.get("TotalDPS"))
                .copied()
                .flatten(),
            ehp: stat("TotalEHP"),
            max_hits: MAX_HIT_KEYS.map(stat),
            overcap: OVER_KEYS.map(stat),
            skills,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn read(rows: &str) -> Snapshot {
        let xml = format!("<Build>{rows}</Build>");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        Snapshot::from_build(doc.root_element())
    }

    #[test]
    fn selected_skill_full_build_and_minion_keep_their_own_units() {
        let snapshot = read(
            r#"
            <PlayerStat stat="FullDPS" value="2.5e6"/>
            <PlayerStat stat="CombinedDPS" value="585.5"/>
            <PlayerStat stat="TotalDPS" value="540"/>
            <PlayerStat stat="AverageHit" value="111.125"/>
            <PlayerStat stat="AverageDamage" value="90"/>
            <PlayerStat stat="CombinedAvg" value="101.25"/>
            <PlayerStat stat="TotalDotDPS" value="45.5"/>
            <PlayerStat stat="FullDotDPS" value="3500"/>
            <MinionStat stat="CombinedDPS" value="240.25"/>
            <MinionStat stat="TotalDPS" value="180"/>
            <PlayerStat stat="TotalEHP" value="40589.75"/>
            <MinionStat stat="TotalEHP" value="999"/>
            <FullDPSSkill stat="Best Ignite DPS" value="25" source="A"/>
            <FullDPSSkill stat="3x Ice Strike" value="600.5" skillPart="Final strike"/>
            <FullDPSSkill stat="3x Ice Strike" value="123" skillPart="First strike"/>
            <Other><PlayerStat stat="FullDPS" value="123"/>
            <FullDPSSkill stat="Ignore" value="2500000"/></Other>"#,
        );
        assert_eq!(snapshot.full_dps, Some(2_500_000.));
        assert_eq!(snapshot.combined_dps, Some(585.5));
        assert_eq!(snapshot.total_dps, Some(540.));
        assert_eq!(snapshot.average_hit, Some(111.125));
        assert_eq!(snapshot.combined_avg, Some(101.25));
        assert_eq!(snapshot.dot_dps, Some(45.5));
        assert_eq!(snapshot.minion_dps, Some(240.25));
        assert_eq!(snapshot.ehp, Some(40_589.75));
        assert_eq!(
            snapshot.skills,
            [
                ("3x Ice Strike · Final strike".to_string(), 600.5),
                ("3x Ice Strike · First strike".to_string(), 123.),
                ("Best Ignite DPS".to_string(), 25.),
            ]
        );
    }

    #[test]
    fn type_order_and_overcap_zero_are_preserved() {
        let s = read(
            r#"
            <PlayerStat stat="FireMaximumHitTaken" value="2000"/>
            <PlayerStat stat="ColdMaximumHitTaken" value="3000"/>
            <PlayerStat stat="LightningMaximumHitTaken" value="4000"/>
            <PlayerStat stat="PhysicalMaximumHitTaken" value="1000"/>
            <PlayerStat stat="ChaosMaximumHitTaken" value="5000"/>
            <PlayerStat stat="LightningResistOverCap" value="0"/>
            <PlayerStat stat="FireResistOverCap" value="17"/>
            <PlayerStat stat="ChaosResistOverCap" value="8"/>
            <PlayerStat stat="ColdResist" value="79"/>"#,
        );
        assert_eq!(s.max_hits, [1000., 2000., 3000., 4000., 5000.].map(Some));
        assert_eq!(s.overcap, [Some(17.), None, Some(0.), Some(8.)]);
    }

    #[test]
    fn bad_or_ambiguous_numbers_do_not_override_usable_fields() {
        let s = read(
            r#"
            <PlayerStat stat="AverageHit" value="2"/>
            <PlayerStat stat="AverageHit" value="2.0"/>
            <PlayerStat stat="TotalDPS" value="4"/>
            <PlayerStat stat="TotalDPS" value="9"/>
            <PlayerStat stat="TotalDPS" value="4"/>
            <PlayerStat stat="ColdMaximumHitTaken" value="17933"/>
            <PlayerStat stat="ChaosMaximumHitTaken" value="inf"/>
            <PlayerStat stat="LightningMaximumHitTaken" value="NaN"/>
            <PlayerStat stat="PhysicalMaximumHitTaken" value="0"/>
            <PlayerStat stat="TotalEHP" value="1e99"/>
            <PlayerStat stat="CombinedDPS" value="-2"/>
            <PlayerStat stat="FireResistOverCap" value="70000"/>
            <PlayerStat stat="ColdResistOverCap" value="-4"/>
            <PlayerStat stat="ChaosResistOverCap" value="13"/>
            <PlayerStat stat="ChaosResistOverCap"/>
            <MinionStat stat="TotalDPS" value="18"/>
            <FullDPSSkill stat="A" value="120"/>
            <FullDPSSkill stat="B" value="inf"/>"#,
        );
        assert_eq!(
            s,
            Snapshot {
                average_hit: Some(2.),
                minion_dps: Some(18.),
                max_hits: [None, None, Some(17933.), None, None],
                skills: vec![("A".to_string(), 120.)],
                ..Snapshot::default()
            }
        );
        let conflicting = read(
            r#"<MinionStat stat="CombinedDPS" value="12"/>
            <MinionStat stat="CombinedDPS" value="13"/><MinionStat stat="TotalDPS" value="11"/>"#,
        );
        assert_eq!(conflicting.minion_dps, None);
    }

    #[test]
    fn invisible_contributions_never_displace_real_skills() {
        let mut rows = r#"<FullDPSSkill stat="&#x200B;&#xFEFF;" value="999"/>"#.repeat(MAX_SKILLS);
        rows.push_str(
            r#"<FullDPSSkill stat="&#x200B;Spark" skillPart="Spark&#x2060;" value="70"/>"#,
        );
        assert_eq!(read(&rows).skills, [("Spark".to_string(), 70.)]);
    }

    #[test]
    fn contributions_are_bounded_and_never_fabricate_a_total() {
        let mut rows = format!(
            r#"<FullDPSSkill stat="{}" value="1000"/>
            <FullDPSSkill stat="   " value="1000"/>
            <FullDPSSkill stat="&#x202E;fake" value="1000"/>"#,
            "x".repeat(300)
        );
        for i in 1..=50 {
            rows.push_str(&format!(r#"<FullDPSSkill stat="Skill {i}" value="{i}"/>"#));
        }
        let s = read(&rows);
        assert_eq!(s.skills.len(), MAX_SKILLS);
        assert_eq!(s.skills[0], ("Skill 50".to_string(), 50.));
        assert_eq!(s.skills.last().unwrap().1, 51. - MAX_SKILLS as f64);
        assert_eq!(s.full_dps, None);
    }

    #[test]
    fn imported_snapshot_round_trips_and_old_review_defaults_to_missing() {
        let xml = r#"<PathOfBuilding2><Build className="Witch" level="84">
          <PlayerStat stat="FullDPS" value="4500.75"/>
          <PlayerStat stat="ChaosResistOverCap" value="0"/>
          <FullDPSSkill stat="Spark" value="4300"/>
        </Build><Tree><Spec treeVersion="1_0" nodes="36478"/></Tree></PathOfBuilding2>"#;
        let review = crate::passives::import(xml).unwrap();
        assert_eq!(review.pob.full_dps, Some(4500.75));
        assert_eq!(review.pob.overcap[3], Some(0.));
        let mut saved = serde_json::to_value(&review).unwrap();
        let next: crate::passives::Review = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(next.pob, review.pob);
        saved.as_object_mut().unwrap().remove("pob");
        let old: crate::passives::Review = serde_json::from_value(saved).unwrap();
        assert_eq!(old.pob, Snapshot::default());
    }
}
