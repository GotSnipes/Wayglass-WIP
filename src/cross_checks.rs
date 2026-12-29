//! Interleave distinct top-level workflows against the same in-memory App.
use super::*;
const BOW:&str="Item Class: Bows\nRarity: Rare\nStorm Flight\nRider Bow\n--------\nPhysical Damage: 105-205\nAttacks per Second: 1.32\n--------\nItem Level: 82\n--------\n118% increased Physical Damage\n+3 to Level of all Bow Skills\n+14 to Dexterity";
const RING:&str="Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance";
const STORED: &str = r#"<PathOfBuilding2><Build className="Ranger" level="84"><PlayerStat stat="Life" value="2450"/></Build><Tree><Spec treeVersion="1_0" nodes="62804,58149,36365,36478"/></Tree>
<Items activeItemSet="1">
<Item id="1">Rarity: RARE
First Flight
Recurve Bow
91% increased Physical Damage
+2 to Level of all Bow Skills</Item>
<Item id="2">Rarity: RARE
Ice Loop
Sapphire Ring
+10% to Cold Resistance</Item>
<Item id="3">Rarity: RARE
Fire Loop
Ruby Ring
+15% to Fire Resistance</Item>
<ItemSet id="1"><Slot name="Weapon 1" itemId="1"/><Slot name="Ring 1" itemId="2"/><Slot name="Ring 2" itemId="3"/></ItemSet>
</Items></PathOfBuilding2>"#;
fn choose(a: &mut App, raw: &str) {
    a.check_item(raw);
    a.change(Page::Check);
    a.act(Act::Page(Page::Swap));
    assert!(!a.swap_resists);
}
fn current(a: &App) -> &swap::Comparison {
    &a.comparisons.as_ref().unwrap()[a.swap_slot]
}
fn reference_sequence(a: &mut App) {
    choose(a, BOW);
    a.act(Act::WeaponRef);
    assert!(a.using_reference());
    choose(
        a,
        &BOW.replace("Storm Flight", "Flame Strike")
            .replace("105-205", "131-198"),
    );
    assert_eq!(current(a).equipped, "Storm Flight");
    assert!(current(a).rolls.iter().any(|r| r.delta == "+26/-7"));
    a.act(Act::PlanSlot);
    assert_eq!(a.page, Page::Swap);
}
#[test]
fn weapon_reference_is_session_only_and_never_applies_to_other_equipment() {
    let mut a = App::new(true);
    reference_sequence(&mut a);
    a.import(STORED).unwrap();
    assert!(!a.using_reference());
    assert_eq!(current(&a).equipped, "First Flight");
    assert!(current(&a).rolls.iter().any(|r| r.delta == "+27%"));
    reference_sequence(&mut a);
    choose(&mut a, RING);
    assert!(!a.using_reference());
    a.act(Act::SwapSlot(1));
    a.act(Act::SwapMode);
    assert!(a.swap_resists);
    assert_eq!(current(&a).delta[0], -10);
    a.act(Act::PlanSlot);
    assert_eq!(a.page, Page::Plan);
    a.act(Act::Previous);
    assert_eq!(current(&a).slot, "Ring 2");
    a.act(Act::SwapMode);
    assert!(!a.swap_resists);
    choose(&mut a, BOW);
    assert!(a.using_reference());
    a.act(Act::WeaponRef);
    assert_eq!(current(&a).equipped, "First Flight");
}
#[test]
fn failed_import_preserves_reference_but_cross_family_cannot_be_planned() {
    let mut a = App::new(true);
    a.import(STORED).unwrap();
    reference_sequence(&mut a);
    assert!(a.import("not a build").is_err());
    assert!(a.using_reference());
    a.act(Act::WeaponRef);
    choose(&mut a,"Item Class: Wands\nRarity: Rare\nCold Hand\nAcrid Wand\n--------\nItem Level: 80\n--------\n+2 to Level of all Spell Skills");
    assert!(current(&a).preview_only);
    a.act(Act::PlanSlot);
    assert_eq!(a.page, Page::Swap);
    a.act(Act::Previous);
    assert_eq!(a.page, Page::Check);
}
#[test]
fn repeating_an_item_after_switching_tabs_reopens_stats() {
    let mut a = App::new(true);
    a.import(STORED).unwrap();
    choose(&mut a, RING);
    a.act(Act::SwapMode);
    a.act(Act::ReturnPrice);
    choose(&mut a, RING);
    assert!(current(&a).rolls.iter().any(|r| r.delta == "+15%"));
}
#[test]
fn property_and_affix_ranges_do_not_mix_and_unreadable_rolls_do_not_invent_losses() {
    let rows = rolls::compare(
        "weapon.bow",
        &[
            "Adds 2 to 5 Fire Damage".into(),
            "Physical Damage: 30-110".into(),
            "(unresolved) +20% to Fire Resistance".into(),
        ],
        &[
            "Adds 8(4-9) to 16(12-18) Fire Damage (rune)",
            "Physical Damage: 33-99 (augmented)",
            "+25% to Fire Resistance",
        ],
    );
    assert!(rows.iter().any(|r| r.delta == "+6/+11"));
    assert!(rows.iter().any(|r| r.delta == "+3/-11"));
    assert!(rows.iter().any(|r| r.delta == "Check"));
    assert_eq!(rows.len(), 3);
}
#[test]
fn belt_preserves_base_charm_count_separate_from_added_slots() {
    let rows = rolls::compare(
        "accessory.belt",
        &["Has 1 Charm Slot (implicit)".into(), "+1 Charm Slot".into()],
        &["Has 3 Charm Slots (implicit)"],
    );
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| r.delta == "+2"));
}
