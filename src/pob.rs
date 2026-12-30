//! Read only the saved defence outputs of the active PoB2 configuration.
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Snapshot {
    pub ehp: Option<f64>,
    /// Physical, fire, cold, lightning, chaos. Immunity can produce infinity.
    pub max_hits: [Option<f64>; 5],
    /// Points above the configured fire, cold, lightning and chaos caps.
    /// A zero means no spare resistance, not necessarily that the cap was met.
    pub overcap: [Option<f64>; 4],
}

// Bounds on imported data, not game caps. Leave unusable values unknown.
const MAX_POOL: f64 = 1e10;
const MAX_OVER: f64 = 5_000.;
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

impl Snapshot {
    pub(crate) fn from_build(build: Node<'_, '_>) -> Self {
        let mut player: HashMap<&str, Option<f64>> = HashMap::new();
        for row in build.children().filter(|n| n.has_tag_name("PlayerStat")) {
            let Some(key) = row.attribute("stat") else {
                continue;
            };
            let value = match key {
                "TotalEHP" => number(row, MAX_POOL, false),
                _ if MAX_HIT_KEYS.contains(&key) => number(row, MAX_POOL, false),
                _ if OVER_KEYS.contains(&key) => number(row, MAX_OVER, true),
                _ => continue,
            };
            // A conflicting or invalid duplicate permanently invalidates only
            // this key, independent of tag order or subsequent duplicates.
            player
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
            ehp: stat("TotalEHP"),
            max_hits: MAX_HIT_KEYS.map(stat),
            overcap: OVER_KEYS.map(stat),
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
    fn only_direct_player_defences_are_imported() {
        let snapshot = read(
            r#"
            <PlayerStat stat="FullDPS" value="2.5e6"/>
            <PlayerStat stat="AverageHit" value="111.125"/>
            <MinionStat stat="CombinedDPS" value="240.25"/>
            <FullDPSSkill stat="Spark" value="600.5"/>
            <PlayerStat stat="TotalEHP" value="40589.75"/>
            <MinionStat stat="TotalEHP" value="999"/>
            <Other><PlayerStat stat="TotalEHP" value="123"/></Other>"#,
        );
        assert_eq!(
            snapshot,
            Snapshot {
                ehp: Some(40_589.75),
                ..Snapshot::default()
            }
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
            <PlayerStat stat="ColdMaximumHitTaken" value="17933"/>
            <PlayerStat stat="ColdMaximumHitTaken" value="17933.0"/>
            <PlayerStat stat="FireMaximumHitTaken" value="4"/>
            <PlayerStat stat="FireMaximumHitTaken" value="9"/>
            <PlayerStat stat="FireMaximumHitTaken" value="4"/>
            <PlayerStat stat="ChaosMaximumHitTaken" value="inf"/>
            <PlayerStat stat="LightningMaximumHitTaken" value="NaN"/>
            <PlayerStat stat="PhysicalMaximumHitTaken" value="0"/>
            <PlayerStat stat="TotalEHP" value="1e99"/>
            <PlayerStat stat="FireResistOverCap" value="70000"/>
            <PlayerStat stat="ColdResistOverCap" value="-4"/>
            <PlayerStat stat="ChaosResistOverCap" value="13"/>
            <PlayerStat stat="ChaosResistOverCap"/>"#,
        );
        assert_eq!(
            s,
            Snapshot {
                max_hits: [None, None, Some(17933.), None, None],
                ..Snapshot::default()
            }
        );
    }

    #[test]
    fn legacy_profile_discards_damage_on_save_and_keeps_defences() {
        let xml = r#"<PathOfBuilding2><Build className="Witch" level="84">
          <PlayerStat stat="TotalEHP" value="4500.75"/>
          <PlayerStat stat="PhysicalMaximumHitTaken" value="2000"/>
          <PlayerStat stat="ChaosResistOverCap" value="0"/>
        </Build><Tree><Spec treeVersion="1_0" nodes="36478"/></Tree></PathOfBuilding2>"#;
        let review = crate::passives::import(xml).unwrap();
        assert_eq!(review.pob.ehp, Some(4500.75));
        assert_eq!(review.pob.max_hits[0], Some(2000.));
        assert_eq!(review.pob.overcap[3], Some(0.));
        let profile = crate::Profile {
            review: Some(review),
            ..Default::default()
        };
        let clean = serde_json::to_value(&profile).unwrap();
        let mut old = clean.clone();
        let legacy = serde_json::json!({
            "full_dps": 4500.75, "combined_dps": 585.5, "total_dps": 540.,
            "average_hit": 111.125, "combined_avg": 101.25, "dot_dps": 45.5,
            "minion_dps": 240.25, "skills": [["Spark", 4300.]]
        });
        for (field, value) in legacy.as_object().unwrap() {
            assert!(clean["review"]["pob"].get(field.as_str()).is_none());
            old["review"]["pob"][field.as_str()] = value.clone();
        }
        let loaded: crate::Profile = serde_json::from_value(old).unwrap();
        assert_eq!(serde_json::to_value(loaded).unwrap(), clean);
    }

    #[test]
    fn old_review_without_snapshot_defaults_to_missing() {
        let mut saved = serde_json::to_value(crate::passives::Review::default()).unwrap();
        saved.as_object_mut().unwrap().remove("pob");
        let old: crate::passives::Review = serde_json::from_value(saved).unwrap();
        assert_eq!(old.pob, Snapshot::default());
    }
}
