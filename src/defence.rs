//! Estimated single-hit survival, independent of average evasion or block.
//!
//! Inputs are current available life, ES, armour rating, actual effective fire,
//! cold, lightning and chaos resistance percentages, **additional** physical
//! reduction, percentage of armour also applying to all elements, and CI (0/1).
//! Use the effective character-sheet resistance after its cap, not the uncapped
//! value. The sheet's estimated total physical reduction includes armour and
//! must not be included a second time.
//!
//! This model assumes one ordinary pure hit. No conversions, penetration,
//! overwhelm, damage-taken multipliers, temporary mitigation, mana/ward,
//! alternate ES rules, deflection, blocking, recovery or damage over time.
//! It uses continuous damage. Client rounding can change the last few points.
//!
//! References checked 2026-12-27, Path of Exile 2:
//! https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/Data.lua#L249-L265
//! https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L438-L446
//! https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L2496-L2504
//! https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Modules/CalcDefence.lua#L3155-L3169
//! https://poe2db.tw/us/Chaos_Damage
//! https://mobalytics.gg/poe-2/guides/damage-defence-calc-order

const PHYSICAL: usize = 0;
const CHAOS: usize = 4;

/// Shares are final percentages of total armour applying to each damage type.
/// They are independent of resistances. A documented elemental exception or
/// chaos bonus from an import can override the shared manual defaults.
#[derive(Clone, Copy)]
pub struct Protection<'a> {
    stats: &'a [i32; 10],
    pub armour: [i32; 5],
}
impl<'a> From<&'a [i32; 10]> for Protection<'a> {
    fn from(stats: &'a [i32; 10]) -> Self {
        let shared = stats[8].max(0);
        Self {
            stats,
            armour: [100, shared, shared, shared, 0],
        }
    }
}

// Rational multiplier for one incoming hit, using hundredths of an armour
// point. Armour mitigates A / (A + 10 * raw) before applying resistance.
// A proportion over 100% is valid for stacked elemental armour modifiers.
fn multiplier(model: Protection<'_>, kind: usize, raw: i64) -> (i128, i128) {
    let stats = model.stats;
    let applies = model.armour[kind].max(0);
    let armour = i128::from(stats[2].max(0)) * i128::from(applies);
    let denom = armour + 1000 * i128::from(raw);
    let flat = if kind == PHYSICAL {
        i128::from(stats[7].clamp(0, 90))
    } else {
        0
    };
    let resistance = if kind == PHYSICAL {
        0
    } else {
        i128::from(stats[kind + 2].clamp(-200, 90))
    };
    // Physical damage reduction from armour and additional reduction are
    // additive, with a 90% combined limit. Resistance is a separate multiplier.
    let unblocked = ((100 - flat) * denom - 100 * armour).max(10 * denom);
    ((100 - resistance) * unblocked, 10_000 * denom)
}

/// Combined cost in life and ES including any excess that would kill the
/// character. Chaos costs two ES per point until the shield runs out, then one
/// life per point. Type order is physical, fire, cold, lightning, chaos.
pub fn taken<'a>(input: impl Into<Protection<'a>>, kind: usize, raw: i64) -> f64 {
    let model = input.into();
    let stats = model.stats;
    if raw <= 0 || kind > CHAOS || (kind == CHAOS && stats[9] == 1) {
        return 0.;
    }
    let (num, den) = multiplier(model, kind, raw);
    let damage = (raw as f64) * (num as f64) / (den as f64);
    if kind == CHAOS {
        damage + damage.min(f64::from(stats[1].max(0)) / 2.)
    } else {
        damage
    }
}

/// Largest integer raw hit leaving strictly positive life in this model.
/// A hit that exactly empties life is lethal. Immunity is represented by MAX.
pub fn max_hit<'a>(input: impl Into<Protection<'a>>, kind: usize) -> i64 {
    let model = input.into();
    let stats = model.stats;
    if kind > CHAOS {
        return 0;
    }
    let ci = stats[9] == 1;
    if ci && kind == CHAOS {
        return i64::MAX;
    }
    let life = if ci { 1 } else { i64::from(stats[0].max(0)) };
    if life == 0 {
        return 0;
    }
    let es = i64::from(stats[1].max(0));
    let twice_capacity = life * 2 + if kind == CHAOS { es } else { 2 * es };
    // Even 90% armour reduction plus 90% resistance leaves 1% of the hit.
    // Under this bound, all intermediate products fit in i128, including
    // at i32::MAX stats. Integer comparisons avoid rounding a lethal tie down.
    let (mut low, mut high) = (0, (life + es) * 100);
    while high - low > 1 {
        let raw = low + (high - low) / 2;
        let (num, den) = multiplier(model, kind, raw);
        if i128::from(raw) * 2 * num < i128::from(twice_capacity) * den {
            low = raw;
        } else {
            high = raw;
        }
    }
    low
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: [i32; 10] = [1000, 0, 0, 75, 50, 0, -20, 0, 0, 0];
    #[test]
    fn imported_available_pools_drive_local_survival_without_reusing_pob_outputs() {
        let xml = r#"<PathOfBuilding2>
        <Build className="Ranger" level="70">
           <PlayerStat stat="Life" value="3000"/>
           <PlayerStat stat="LifeUnreserved" value="1000"/>
           <PlayerStat stat="EnergyShield" value="900"/>
           <PlayerStat stat="EnergyShieldRecoveryCap" value="400"/>
           <PlayerStat stat="Armour" value="0"/>
           <PlayerStat stat="FireResist" value="75"/>
           <PlayerStat stat="ColdResist" value="50"/>
           <PlayerStat stat="LightningResist" value="0"/>
           <PlayerStat stat="ChaosResist" value="0"/>
           <PlayerStat stat="PhysicalDamageReduction" value="80"/>
           <PlayerStat stat="TotalEHP" value="8000"/>
           <PlayerStat stat="PhysicalMaximumHitTaken" value="7200"/>
        </Build>
        <Tree><Spec treeVersion="1_0" nodes="36478"/></Tree>
        </PathOfBuilding2>"#;
        let r = crate::passives::import(xml).unwrap();
        let stats = r.defence.unwrap();
        assert_eq!(r.pob.max_hits[0], Some(7200.));
        assert_eq!(r.pob.ehp, Some(8000.));
        assert_eq!(max_hit(&stats, 0), 1399);
        assert_eq!(max_hit(&stats, 1), 5599);
        assert_eq!(max_hit(&stats, 4), 1199);
    }

    #[test]
    fn strict_lethal_boundary_and_resistance_limits() {
        assert_eq!(
            [0, 1, 2, 3, 4].map(|k| max_hit(&BASE, k)),
            [999, 3999, 1999, 999, 833]
        );
        let mut stats = BASE;
        stats[3] = 150;
        stats[4] = -300;
        assert_eq!(max_hit(&stats, 1), 9999);
        assert_eq!(max_hit(&stats, 2), 333);
        assert_eq!(taken(&stats, 2, 100), 300.);
    }
    #[test]
    fn armour_varies_with_hit_and_additional_reduction_is_additive() {
        let mut stats = BASE;
        stats[2] = 10_000;
        assert_eq!(taken(&stats, 0, 1000), 500.);
        assert_eq!(taken(&stats, 0, 4000), 3200.);
        assert_eq!(max_hit(&stats, 0), 1618);
        stats[7] = 20;
        assert_eq!(taken(&stats, 0, 1000), 300.);
        assert_eq!(taken(&stats, 0, 100), 10.);
        assert_eq!(taken(&stats, 1, 1000), 250.);
        assert_eq!(taken(&stats, 4, 1000), 1200.);
    }
    #[test]
    fn elemental_armour_uses_the_original_hit() {
        let mut stats = BASE;
        stats[2] = 20_000;
        stats[8] = 50;
        assert_eq!(taken(&stats, 1, 1000), 125.);
        assert_eq!(taken(&stats, 2, 1000), 250.);
        assert_eq!(taken(&stats, 3, 1000), 500.);
        stats[8] = 200;
        assert_eq!(taken(&stats, 1, 1000), 50.);
        assert_eq!(taken(&stats, 4, 1000), 1200.);
    }
    #[test]
    fn imported_armour_treats_each_type_independently() {
        let stats = [1800, 500, 10000, 75, 75, 75, 25, 0, 50, 0];
        let mut profile = Protection::from(&stats);
        assert_eq!(profile.armour, [100, 50, 50, 50, 0]);
        profile.armour = [100, 50, 125, 100, 50];
        // A 1,000 hit at 75% resistance leaves 250 / (1 + share / 100).
        for (kind, expected) in [(1, 250. / 1.5), (2, 250. / 2.25), (3, 125.)] {
            assert!((taken(profile, kind, 1_000) - expected).abs() < 1e-9);
        }
        // Chaos still spends two ES per mitigated point before spilling to life.
        assert_eq!(taken(profile, 4, 1_000), 750.);
        assert_eq!(taken(&stats, 4, 1_000), 1_000.);
        assert!(max_hit(profile, 2) > max_hit(profile, 3));
        assert!(max_hit(profile, 4) > max_hit(&stats, 4));
        for kind in 0..=4 {
            let limit = max_hit(profile, kind);
            assert!(taken(profile, kind, limit) < 2300.);
            assert!(taken(profile, kind, limit + 1) >= 2300. - 1e-9);
        }
    }
    #[test]
    fn chaos_drains_only_the_shield_at_double_rate() {
        let mut stats = BASE;
        stats[1] = 600;
        stats[6] = 0;
        assert_eq!(taken(&stats, 4, 120), 240.);
        assert_eq!(taken(&stats, 4, 300), 600.);
        assert_eq!(taken(&stats, 4, 301), 601.);
        assert_eq!(max_hit(&stats, 4), 1299);
        stats[1] = 601;
        assert_eq!(max_hit(&stats, 4), 1300);
        stats[9] = 1;
        assert_eq!(max_hit(&stats, 4), i64::MAX);
        assert_eq!(taken(&stats, 4, i64::MAX), 0.);
        assert_eq!(max_hit(&stats, 0), 601);
    }
    #[test]
    fn computed_threshold_brackets_death_across_profiles() {
        for life in [1, 1250, 5147] {
            for es in [0, 501, 3000] {
                for armour in [0, 8_000, 84_000] {
                    for flat in [0, 17, 85] {
                        for ele in [0, 50, 180] {
                            for kind in 0..=4 {
                                let stats = [life, es, armour, 75, -20, 90, 40, flat, ele, 0];
                                let limit = max_hit(&stats, kind);
                                let pool = f64::from(life + es);
                                assert!(taken(&stats, kind, limit) < pool);
                                assert!(taken(&stats, kind, limit + 1) >= pool - 1e-9);
                            }
                        }
                    }
                }
            }
        }
        for k in 0..=4 {
            assert_eq!(max_hit(&[0; 10], k), 0);
            assert!(max_hit(&[i32::MAX; 10], k) > 0);
            assert!(taken(&[i32::MAX; 10], k, i64::MAX).is_finite());
        }
    }
}
