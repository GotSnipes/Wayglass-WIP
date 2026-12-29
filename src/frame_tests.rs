//! Offscreen full-size panels. All input is synthetic and no HWND is created.
use super::*;

#[test]
#[ignore = "Offscreen frame and navigation review at five display scales"]
fn private_panel_frames() {
    let out = std::env::var_os("WAYGLASS_TEST_PREVIEWS").map(PathBuf::from);
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).unwrap();
    }
    let stones: serde_json::Value =
        serde_json::from_str(include_str!("../data/stone/fixtures.json")).unwrap();
    for page in [
        Page::Setup,
        Page::Tree,
        Page::Gear,
        Page::Defence,
        Page::Stone,
        Page::Regex,
        Page::Check,
        Page::Value,
        Page::Swap,
        Page::Abyss,
    ] {
        let mut app = App::new(true);
        app.visible = true;
        app.locked = page != Page::Check;
        app.profile.stats = [2600, 450, 12000, 75, 72, 75, 30, 0, 0, 0];
        assert!(app.profile.review.is_none());
        match page {
            Page::Stone | Page::Regex => {
                app.last = Some(stone::parse(stones[0]["text"].as_str().unwrap()).unwrap());
                app.act(Act::Use);
                app.avoid = vec![0, 8];
                app.pct = 80;
            }
            Page::Defence => app.change(Page::Gear),
            Page::Check | Page::Swap => {
                app.check_item("Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance");
                assert!(app.item.is_some());
                if page == Page::Swap {
                    app.change(Page::Check);
                } else {
                    app.preview_estimate();
                }
            }
            Page::Value => {
                app.check_item("Item Class: Socketable Items\nRarity: Currency\nGreater Body Rune\n--------\nStack Size: 5/10");
                app.change(Page::Check);
                app.act(Act::Tender(2));
                assert!(app.deal.set(false, "1"));
                assert!(app.deal.set_rate(false, "8"));
                assert!(app.deal.set_rate(true, "240"));
            }
            Page::Abyss => app.abyss_search = "cooldown".into(),
            _ => {}
        }
        let from = app.page;
        app.act(Act::Page(page));
        frames(
            &mut app,
            out.as_deref(),
            &format!("Frame-{page:?}"),
            &[100, 125, 150, 175, 200],
        );
        if page != Page::Setup {
            assert!(app.pressed((377, 28)));
            assert_eq!(app.page, from, "Back from {page:?}");
        }
    }
}

fn frames(app: &mut App, out: Option<&Path>, label: &str, scales: &[i32]) {
    let page = app.page;
    let (w, h) = app.size();
    for &dpi in scales {
        let scale = f64::from(dpi) / 100.;
        app.scale = scale;
        let px = |n: i32| (f64::from(n) * scale).round() as i32;
        let mut canvas = Canvas::new(px(w), px(h), scale).unwrap();
        app.render(&mut canvas);
        if let Some(dir) = &out {
            canvas.save(&dir.join(format!("{label}-{dpi}.png")));
        }
        let target = |point| {
            app.actions
                .iter()
                .rev()
                .find(|(bounds, _)| hit(*bounds, point))
                .map(|(_, action)| *action)
        };
        for &(bounds, action) in &app.actions {
            let (x, y, width, height) = bounds;
            let r = canvas.rect(bounds);
            assert!(
                r.left >= 0
                    && r.top >= 0
                    && r.left < r.right
                    && r.top < r.bottom
                    && r.right <= canvas.w
                    && r.bottom <= canvas.h,
                "{page:?} at {dpi}%: {action:?} outside canvas {bounds:?}"
            );
            if !matches!(action, Act::Drag | Act::Noop) {
                assert_eq!(
                    target((x + width / 2, y + height / 2)),
                    Some(action),
                    "{page:?} at {dpi}%: covered control {bounds:?}"
                );
            }
        }
        for (action, x) in [(Act::Previous, 359), (Act::Pin, 398), (Act::Close, 437)] {
            let mut bounds = app.actions.iter().filter(|(_, a)| *a == action);
            let expected =
                (action != Act::Previous || page != Page::Setup).then_some((x, 10, 36, 36));
            assert_eq!(
                bounds.next().map(|b| b.0),
                expected,
                "{page:?} {action:?} at {dpi}%"
            );
            assert!(bounds.next().is_none(), "duplicate {action:?} on {page:?}");
            if expected.is_some() {
                for (dx, y) in [(18, 28), (3, 28), (32, 28), (18, 13), (18, 42)] {
                    assert_eq!(target((x + dx, y)), Some(action), "{page:?} at {dpi}%");
                }
            }
        }
    }
}

#[test]
#[ignore = "Offscreen synthetic imported build, equipment details and comparison at two scales"]
fn private_imported_frames() {
    let out = std::env::var_os("WAYGLASS_TEST_PREVIEWS").map(PathBuf::from);
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).unwrap();
    }
    let draw = |app: &mut App, label: &str| {
        frames(
            app,
            out.as_deref(),
            &format!("Imported-{label}"),
            &[100, 150],
        );
    };
    let mut app = App::new(true);
    app.visible = true;
    app.locked = true;
    app.import(
        r#"<PathOfBuilding2>
    <Build className="Ranger" level="84">
      <PlayerStat stat="Life" value="2450"/>
      <PlayerStat stat="EnergyShield" value="110"/>
      <PlayerStat stat="Armour" value="4250"/>
      <PlayerStat stat="FireResist" value="75"/>
      <PlayerStat stat="ColdResist" value="73"/>
      <PlayerStat stat="LightningResist" value="75"/>
      <PlayerStat stat="ChaosResist" value="29"/>
      <PlayerStat stat="BasePhysicalDamageReductionWhenHit" value="4"/>
      <PlayerStat stat="ArmourAppliesToElementalDamageTaken" value="25"/>
    </Build>
    <Tree><Spec treeVersion="1_0" nodes="62804,58149,36365,36478"/></Tree>
    <Items activeItemSet="1">
      <Item id="1">
Rarity: RARE
Ash Loop
Ruby Ring
+30% to Fire Resistance
+22 to maximum Life
      </Item>
      <Item id="2">
Rarity: RARE
Ice Loop
Sapphire Ring
+10% to Cold Resistance
+20% to Lightning Resistance
+17 to Dexterity
      </Item>
      <Item id="3">
Rarity: RARE
First Flight
Recurve Bow
+21 to Dexterity
      </Item>
      <Item id="4">
Rarity: RARE
Iron Ward
Iron Cuirass
+92 to maximum Life
+28% to Fire Resistance
      </Item>
      <Item id="5">
Rarity: RARE
Vortex Scarab
Jade Amulet
+32 to Spirit
+46 to maximum Life
+24% to Lightning Resistance
      </Item>
      <Item id="6">
Rarity: RARE
Wind March
Iron Greaves
20% increased Movement Speed
+13% to Chaos Resistance
      </Item>
      <ItemSet id="1">
        <Slot name="Ring 1" itemId="1"/>
        <Slot name="Ring 2" itemId="2"/>
        <Slot name="Weapon 1" itemId="3"/>
        <Slot name="Body Armour" itemId="4"/>
        <Slot name="Amulet" itemId="5"/>
        <Slot name="Boots" itemId="6"/>
      </ItemSet>
    </Items>
    </PathOfBuilding2>"#,
    )
    .unwrap();
    app.profile.updated = "22 Mar 2026, 16:30".into();
    let review = app.profile.review.as_ref().unwrap();
    assert!(!review.active_nodes.is_empty());
    let ring = review
        .gear
        .iter()
        .position(|item| item.slot == "Ring 2")
        .unwrap();
    app.change(Page::Tree);
    draw(&mut app, "Tree");
    app.change(Page::Gear);
    draw(&mut app, "Gear");
    assert!(app.actions.iter().any(|(_, a)| *a == Act::Row(ring)));
    app.act(Act::Row(ring));
    draw(&mut app, "Detail");
    app.act(Act::Page(Page::Defence));
    draw(&mut app, "Defence");
    app.act(Act::Previous);
    assert_eq!(app.detail, Some(ring));
    app.check_item("Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+25% to Cold Resistance\n+5% to Fire Resistance");
    app.change(Page::Check);
    app.act(Act::Page(Page::Swap));
    app.act(Act::SwapSlot(1));
    assert_eq!(app.swap_slot, 1);
    draw(&mut app, "Swap");
    app.act(Act::PlanSlot);
    draw(&mut app, "Plan");
    assert!(app.actions.iter().any(|(_, a)| *a == Act::RemovePlan(0)));
    assert!(app.pressed((377, 28)));
    assert_eq!(app.page, Page::Swap);
    assert_eq!(app.swap_slot, 1);
}
