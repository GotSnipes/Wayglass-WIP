//! Synthetic PoB2 imports and copied item text only. No window or clipboard.
use super::*;

#[test]
#[ignore = "Offscreen item comparison review at 100% and 150%"]
fn private_item_comparisons() {
    let out = std::env::var_os("WAYGLASS_TEST_PREVIEWS").map(std::path::PathBuf::from);
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).unwrap();
    }

    // Separate imports keep the two weapons in the active main hand and
    // exercise the real item-set selection path for each accessory.
    for (label, slot, class, equipped, candidate) in [
        ("Bow", "Weapon 1", "Bows",
         "First Flight\nRecurve Bow\nPhysical Damage: 82-158\nCritical Hit Chance: 5.50%\nAttacks per Second: 1.40\n91% increased Physical Damage\n12% increased Attack Speed\n+2 to Level of all Bow Skills\n+21 to Dexterity",
         "Storm Flight\nRider Bow\n--------\nPhysical Damage: 105-205\nElemental Damage: 8-24 (fire)\nCritical Hit Chance: 6.20%\nAttacks per Second: 1.32\n--------\nItem Level: 82\n--------\n118% increased Physical Damage\nAdds 8 to 24 Fire Damage\n10% increased Attack Speed\n+3 to Level of all Bow Skills\n+14 to Dexterity"),
        ("Wand", "Weapon 1", "Wands",
         "Ash Whisper\nAcrid Wand\n68% increased Spell Damage\n14% increased Cast Speed\n+2 to Level of all Spell Skills\nAdds 4 to 10 Fire Damage to Spells\n+45 to maximum Mana",
         "Winter Call\nWithered Wand\n--------\nItem Level: 82\n--------\n94% increased Spell Damage\n11% increased Cast Speed\n+3 to Level of all Spell Skills\nAdds 12 to 24 Cold Damage to Spells\n32% increased Critical Hit Chance for Spells\n+62 to maximum Mana"),
        ("Belt", "Belt", "Belts",
         "Stone Cord\nRawhide Belt\nHas 1 Charm Slot\n+74 to maximum Life\n+25 to Strength\n+24% to Fire Resistance",
         "Oak Bind\nRawhide Belt\n--------\nItem Level: 82\n--------\nHas 3 Charm Slots (implicit)\n+118 to maximum Life\n+19 to Strength\n+16% to Fire Resistance\n+17% to Chaos Resistance"),
        ("Amulet", "Amulet", "Amulets",
         "Vortex Scarab\nJade Amulet\n+1 to Level of all Spell Skills\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance",
         "Ember Heart\nJade Amulet\n--------\nItem Level: 82\n--------\n+2 to Level of all Spell Skills\n+44 to Spirit\n12% increased Cast Speed\n+23 to Intelligence\n+17% to Lightning Resistance"),
        ("Ring", "Ring 1", "Rings",
         "Ice Loop\nSapphire Ring\n+10% to Cold Resistance\n+20% to Lightning Resistance\n+17 to Dexterity",
         "Winter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance\nAdds 5 to 14 Cold Damage to Attacks\n+41 to maximum Life"),
        ("Gloves", "Gloves", "Gloves",
         "Bone Grasp\nAdorned Gloves\nArmour: 122\n10% increased Attack Speed\nAdds 3 to 8 Physical Damage to Attacks\n+18% to Cold Resistance",
         "Iron Grip\nAdorned Gloves\n--------\nArmour: 185\n--------\nItem Level: 82\n--------\n16% increased Attack Speed\nAdds 9 to 17 Physical Damage to Attacks\n+2 to Level of all Melee Skills\n+23% to Cold Resistance"),
        ("Boots", "Boots", "Boots",
         "Wind March\nIron Greaves\nArmour: 162\n20% increased Movement Speed\n+13% to Chaos Resistance\n+69 to maximum Life",
         "Dusk Trail\nIron Greaves\n--------\nArmour: 210\n--------\nItem Level: 82\n--------\n30% increased Movement Speed\n+19% to Chaos Resistance\n+54 to maximum Life"),
        ("BodyArmour", "Body Armour", "Body Armours",
         "Iron Ward\nIron Cuirass\nArmour: 782\n+92 to maximum Life\n+28% to Fire Resistance\n+18% to Lightning Resistance",
         "Dawn Mantle\nIron Cuirass\n--------\nArmour: 1064\n--------\nItem Level: 82\n--------\n+126 to maximum Life\n+20% to Fire Resistance\n+30% to Cold Resistance\n+26 to Strength"),
    ] {
        let mut app = App::new(true);
        app.visible = true;
        app.locked = true;
        let xml = format!(r#"<PathOfBuilding2>
<Build className="Ranger" level="84"><PlayerStat stat="Life" value="2450"/></Build>
<Tree><Spec treeVersion="1_0" nodes="62804,58149,36365,36478"/></Tree>
<Items activeItemSet="1"><Item id="1">
Rarity: RARE
{equipped}
</Item><ItemSet id="1"><Slot name="{slot}" itemId="1"/></ItemSet></Items>
</PathOfBuilding2>"#);
        app.import(&xml).unwrap();
        app.profile.updated = "22 Mar 2026, 16:30".into();
        let copied = format!("Item Class: {class}\nRarity: Rare\n{candidate}");
        app.check_item(&copied);
        app.change(Page::Check);
        app.act(Act::Page(Page::Swap));
        assert_eq!(app.page, Page::Swap, "{label}");
        let row = &app.comparisons.as_ref().expect(label)[app.swap_slot];
        assert_eq!(row.slot, slot, "{label}");
        assert!(!row.preview_only, "{label}: unexpected cross-type preview");
        assert_eq!(row.equipped, equipped.lines().next().unwrap(), "{label}");
        let expected=match label{
            "Bow"=>("82–158","105–205","+23/+47"),
            "Wand"=>("68%","94%","+26%"),
            "Belt"=>("1","3","+2"),
            "Ring"=>("20%","—","Lost"),
            "Amulet"=>("1","2","+1"),
            "Gloves"=>("3–8","9–17","+6/+9"),
            "Boots"=>("20%","30%","+10%"),
            "BodyArmour"=>("782","1064","+282"),
            _=>unreachable!()
        };
        assert!(row.rolls.iter().any(|r|(r.old.as_str(),r.new.as_str(),r.delta.as_str())==expected),"{label} {:?}",row.rolls);
        if label == "Bow" {
            let gear = &app.profile.review.as_ref().unwrap().gear[0];
            for line in equipped.lines().skip(2).take(3) {
                assert!(gear.lines.iter().any(|v| v == line), "missing imported {line}");
            }
        }
        for dpi in [100, 125, 150, 175, 200] {
            let scale = f64::from(dpi) / 100.;
            app.scale = scale;
            let (w,h) = app.size();
            let px = |n: i32| (f64::from(n)*scale).round() as i32;
            let mut canvas = Canvas::new(px(w), px(h), scale).unwrap();
            app.render(&mut canvas);
            for action in [Act::Previous,Act::SwapMode,Act::PlanSlot,Act::ReturnPrice,Act::Import]{
                let &(r,_) = app.actions.iter().find(|(_,a)| *a==action).unwrap();
                let center=(r.0+r.2/2,r.1+r.3/2);
                assert_eq!(app.actions.iter().rev().find(|(b,_)|hit(*b,center)).unwrap().1, action);
            }
            if let Some(dir) = &out {
                canvas.save(&dir.join(format!("Compare{label}-{dpi}.png")));
            }
        }
    }
}
