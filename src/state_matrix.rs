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
                a.act(Act::Page(Page::Plan));
                a.act(Act::RemovePlan(0));
                a.act(Act::Previous);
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
    }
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
