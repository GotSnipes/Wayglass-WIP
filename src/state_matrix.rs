//! Synthetic actions only. No clipboard, native window, file or market requests.
use super::*;

const BUILD: &str = r#"<PathOfBuilding2><Build className="Witch" level="80"/>
<Tree><Spec treeVersion="1_0" nodes="36478"/></Tree><Items activeItemSet="1">
<Item id="1">Rarity: RARE
Ash Loop
Ruby Ring
+30% to Fire Resistance</Item>
<Item id="2">Rarity: RARE
Ice Loop
Sapphire Ring
+10% to Cold Resistance</Item>
<Item id="3">Rarity: RARE
Storm Loop
Topaz Ring
+20% to Lightning Resistance</Item>
<ItemSet id="1"><Slot name="Ring 1" itemId="1"/><Slot name="Ring 2" itemId="2"/><Slot name="Ring 3" itemId="3"/></ItemSet>
</Items></PathOfBuilding2>"#;
const RING: &str = "Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance";

fn price() -> App {
    let mut a = App::new(true);
    a.import(BUILD).unwrap();
    a.check_item(RING);
    a.page = Page::Check;
    a
}

fn selected(a: &App, i: usize, resists: bool) {
    assert_eq!(a.page, Page::Swap);
    assert_eq!(a.swap_slot, i);
    assert_eq!(a.swap_resists, resists);
    let row = &a.comparisons.as_ref().unwrap()[i];
    assert_eq!(row.slot, format!("Ring {}", i + 1));
    assert_eq!(
        row.delta,
        [[-25, 25, 0, 0], [5, 15, 0, 0], [5, 25, -20, 0]][i]
    );
    assert!(a.scroll <= a.swap_note_limit());
}

#[test]
fn comparison_loops_preserve_slots_filters_and_live_pages() {
    let mut a = price();
    let imported = serde_json::to_vec(&a.profile.review).unwrap();
    let offers: Vec<_> = (1..=10)
        .map(|amount| serde_json::json!({"listing":{"price":{"amount":amount,"currency":"exalted"}}}))
        .collect();
    let result = serde_json::json!({"result": offers});
    for case in 0..48 {
        let slot = case % 3;
        let resists = case / 3 % 2 == 1;
        let route = case / 6 % 4;
        a.strict = if case % 2 == 0 { 85 } else { 105 };
        a.act(Act::Check(0));
        let query = a.search_query().unwrap();
        a.live = listings::State::Ready(listings::summarize(10, &result, None, None).unwrap());
        let page = case % 4;
        a.act(Act::LivePage(page as i32));
        a.act(Act::Page(Page::Swap));
        a.act(Act::SwapSlot(slot));
        a.act(Act::SwapSlot(usize::MAX));
        if a.swap_resists != resists {
            a.act(Act::SwapMode);
        }
        selected(&a, slot, resists);
        match route {
            0 => {
                a.act(Act::PlanSlot);
                assert_eq!(a.page, Page::Plan);
                assert!(a.note.is_empty(), "{}", a.note);
                a.act(Act::Page(Page::Gear));
                if !resists && slot > 0 {
                    // Ring 2 moves to index zero and Ring 3 to index one.
                    // Keep the selected slot by name across both Back actions.
                    let changed = BUILD.replace(r#"<Slot name="Ring 1" itemId="1"/>"#, "");
                    a.import(&changed).unwrap();
                    assert_eq!(a.page, Page::Gear);
                    let expected = if slot == 1 { "Ring 2" } else { "Ring 3" };
                    assert_eq!(a.comparisons.as_ref().unwrap()[a.swap_slot].slot, expected);
                    a.act(Act::Previous);
                    assert_eq!(a.page, Page::Plan);
                    a.act(Act::Previous);
                    assert_eq!(a.page, Page::Swap);
                    assert_eq!(a.swap_slot, slot - 1);
                    assert_eq!(a.comparisons.as_ref().unwrap()[a.swap_slot].slot, expected);
                    a.import(BUILD).unwrap();
                } else {
                    a.act(Act::Page(Page::Plan));
                    a.act(Act::RemovePlan(0));
                    a.act(Act::Previous);
                }
            }
            1 => {
                a.act(Act::Page(Page::Defence));
                let ci = a.profile.stats[9];
                a.act(Act::CI);
                a.act(Act::Page(Page::Gear));
                a.act(Act::Row(0));
                a.act(Act::Previous);
                assert!(a.page == Page::Gear && a.detail.is_none());
                a.act(Act::Previous);
                assert!(a.page == Page::Defence && a.return_to_swap);
                assert_eq!(a.profile.stats[9], ci ^ 1);
                a.act(Act::CI);
                a.act(Act::Previous);
            }
            2 => {
                a.act(Act::Page(Page::Defence));
                a.act(Act::Page(Page::Gear));
                a.act(Act::Page(Page::Swap));
            }
            _ => {
                a.act(Act::PlanSlot);
                a.act(Act::ClearPlan);
                a.act(Act::Previous);
            }
        }
        selected(&a, slot, resists);
        assert_eq!(a.history.len(), 1);
        a.act(if case < 24 {
            Act::Previous
        } else {
            Act::ReturnPrice
        });
        assert!(a.page == Page::Check && a.history.is_empty());
        assert_eq!(a.search_query().unwrap(), query);
        assert!(matches!(&a.live, listings::State::Ready(q) if q.page == page));
        assert_eq!(serde_json::to_vec(&a.profile.review).unwrap(), imported);
    }
}

#[test]
fn reimport_from_defences_tracks_slot_identity_and_drops_stale_details() {
    for i in 0..3 {
        let mut a = price();
        a.act(Act::Page(Page::Swap));
        a.act(Act::SwapSlot(i));
        a.act(Act::SwapMode);
        a.act(Act::Page(Page::Gear));
        a.act(Act::Row(2));
        a.act(Act::Page(Page::Defence));
        let changed = BUILD.replace(r#"<Slot name="Ring 1" itemId="1"/>"#, "");
        a.import(&changed).unwrap();
        a.act(Act::Previous);
        assert!(a.page == Page::Gear && a.detail.is_none());
        a.act(Act::Previous);
        assert_eq!(a.page, Page::Swap);
        let selected = &a.comparisons.as_ref().unwrap()[a.swap_slot];
        assert_eq!(selected.slot, if i == 2 { "Ring 3" } else { "Ring 2" });
        assert!(!a.swap_resists && a.scroll == 0);
        assert_eq!(a.note.contains("previous slot"), i == 0);
        if i == 0 {
            a.act(Act::SwapMode);
            assert!(a.note.contains("previous slot"));
            a.act(Act::SwapSlot(0));
            a.act(Act::Page(Page::Gear));
            a.act(Act::Previous);
            assert!(!a.note.contains("previous slot"));
        }
    }
}

#[test]
fn reference_weapon_does_not_claim_an_equipped_hand() {
    let offhand = BUILD
        .replace("Ruby Ring", "Acrid Wand")
        .replace("Ring 1", "Weapon 2");
    let wand = "Item Class: Wands\nRarity: Rare\nDoom Bite\nWithered Wand\n--------\nItem Level: 82\n--------\n25% increased Spell Damage";
    let mut a = App::new(true);
    a.import(&offhand).unwrap();
    a.check_item(wand);
    a.page = Page::Check;
    a.act(Act::Page(Page::Swap));
    let check_hand = |a: &App, hand: &str| {
        assert_eq!(a.comparisons.as_ref().unwrap()[a.swap_slot].slot, hand);
        assert!(a.missing_swap_slot.is_none());
        assert!(!a.note.contains("previous slot"));
    };
    check_hand(&a, "Weapon 2");
    a.act(Act::WeaponRef);
    assert!(a.using_reference());
    check_hand(&a, "Weapon 1");
    a.act(Act::WeaponRef);
    check_hand(&a, "Weapon 2");
    a.act(Act::WeaponRef);
    a.act(Act::ReturnPrice);
    a.check_item(&wand.replace("Doom Bite", "Cold Hand"));
    a.act(Act::Page(Page::Swap));
    assert!(a.using_reference());
    check_hand(&a, "Weapon 1");
    a.import(&offhand).unwrap();
    assert!(!a.using_reference());
    check_hand(&a, "Weapon 2");

    let dual = offhand
        .replace("Sapphire Ring", "Acrid Wand")
        .replace("Ring 2", "Weapon 1");
    a.import(&dual).unwrap();
    let off_index = a
        .comparisons
        .as_ref()
        .unwrap()
        .iter()
        .position(|row| row.slot == "Weapon 2")
        .unwrap();
    assert_eq!(a.comparisons.as_ref().unwrap().len(), 2);
    a.act(Act::SwapSlot(off_index));
    a.act(Act::WeaponRef);
    assert!(a.using_reference());
    a.act(Act::WeaponRef);
    check_hand(&a, "Weapon 2");

    // Previewing a saved reference is not acceptance of an automatic fallback.
    a.import(&offhand.replace("Weapon 2", "Weapon 1")).unwrap();
    assert!(a.note.contains("previous slot"));
    a.act(Act::WeaponRef);
    check_hand(&a, "Weapon 1");
    a.act(Act::WeaponRef);
    assert!(a.note.contains("previous slot"));
    a.import(&dual).unwrap();
    check_hand(&a, "Weapon 2");

    // Switching between real builds must still report a missing hand.
    a.import(&offhand.replace("Weapon 2", "Weapon 1")).unwrap();
    assert!(a.note.contains("previous slot"));
    a.import(&offhand).unwrap();
    check_hand(&a, "Weapon 2");
}

#[test]
fn reimport_without_rings_keeps_the_slot_only_for_the_same_candidate() {
    let no_rings = BUILD
        .replace(r#"itemId="1""#, r#"itemId="0""#)
        .replace(r#"itemId="2""#, r#"itemId="0""#)
        .replace(r#"itemId="3""#, r#"itemId="0""#);
    for change_item in [false, true] {
        let mut a = price();
        a.act(Act::Page(Page::Swap));
        a.act(Act::SwapSlot(1));
        a.import(&no_rings).unwrap();
        assert!(a.comparisons.is_err());
        assert!(!a.note.contains("previous slot"));
        a.act(Act::Page(Page::Gear));
        a.act(Act::Previous);
        assert_eq!(a.page, Page::Swap);
        assert!(!a.note.contains("previous slot"));
        if change_item {
            a.act(Act::ReturnPrice);
            a.check_item(&RING.replace("Winter Coil", "New Loop"));
            a.act(Act::Page(Page::Swap));
        }
        a.import(BUILD).unwrap();
        selected(&a, if change_item { 0 } else { 1 }, false);
        assert!(!a.note.contains("previous slot"));
    }
}

#[test]
fn missing_slot_warning_follows_only_the_original_item() {
    let mut a = price();
    a.act(Act::Page(Page::Swap));
    a.act(Act::SwapSlot(1));
    let changed = BUILD.replace(r#"<Slot name="Ring 2" itemId="2"/>"#, "");
    a.import(&changed).unwrap();
    assert!(a.note.contains("previous slot"));
    a.import(BUILD).unwrap();
    selected(&a, 1, false);
    assert!(!a.note.contains("previous slot"));
    a.import(&changed).unwrap();
    assert!(a.note.contains("previous slot"));
    a.act(Act::ReturnPrice);
    a.check_item(&RING.replace("Winter Coil", "New Loop"));
    a.act(Act::Page(Page::Swap));
    assert!(a.comparisons.is_ok());
    assert!(!a.note.contains("previous slot"));
}

#[test]
fn corruption_snapshot_survives_tabs_and_only_matches_once() {
    let mut a = price();
    a.act(Act::Remember);
    assert!(a.craft.has_item());
    for page in [Page::Swap, Page::Value, Page::Craft] {
        a.act(Act::Page(page));
        a.act(Act::ReturnPrice);
        assert!(a.page == Page::Check && a.history.is_empty() && a.craft.has_item());
    }
    let changed = format!("{}\n--------\nCorrupted", RING.replace("+25%", "+30%"));
    for raw in [
        changed.replace("Winter Coil", "Other Coil"),
        changed.replace("82", "83"),
    ] {
        a.check_item(&raw);
        assert!(!a.craft.after_corruption(a.item.as_ref(), &raw));
    }
    a.check_item(&changed);
    assert!(a.craft.after_corruption(a.item.as_ref(), &changed));
    assert!(!a.craft.after_corruption(a.item.as_ref(), &changed));
    a.act(Act::Page(Page::Craft));
    a.act(Act::ClearCraft);
    assert!(a.page == Page::Check && a.history.is_empty() && !a.craft.has_item());
    assert_eq!(a.inspect_text, changed);
}
