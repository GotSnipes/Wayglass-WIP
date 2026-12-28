use super::*;

impl App {
    pub fn render(&mut self, c: &mut Canvas) {
        self.actions.clear();
        if self.page == Page::Inspect {
            self.inspect_panel(c);
            return;
        }
        if self.page == Page::Card {
            self.card(c);
            return;
        }
        let armour = matches!(
            self.page,
            Page::Gear | Page::Damage | Page::Defence | Page::Swap | Page::Plan
        );
        let workshop = matches!(self.page, Page::Value | Page::Craft);
        c.image(
            if armour {
                "armour"
            } else if workshop {
                "workshop"
            } else if self.page == Page::Abyss {
                "well-catalogue"
            } else if self.page == Page::Tree {
                "atlas-tree"
            } else if matches!(self.page, Page::Stone | Page::Regex) {
                "atlas-stone"
            } else {
                "back"
            },
            (0, 0, 488, 658),
        );
        let name = match self.page {
            Page::Stone => "WAYSTONE",

            Page::Check => "PRICE CHECK",
            Page::Swap => "GEAR SWAP",
            Page::Value => "VALUE CHECK",
            Page::Craft => "CORRUPTION",
            Page::Abyss => "ABYSS RANGES",
            Page::Plan => "GEAR PLAN",
            Page::Weapon => "WEAPON DPS",
            Page::Regex => "STASH REGEX",
            Page::Defence => "DEFENCES",
            Page::Gear => "CHARACTER",
            Page::Damage => "BUILD DAMAGE",
            Page::Tree => "PASSIVE TREE",
            Page::Setup => "WAYGLASS",
            _ => "",
        };

        if armour || workshop {
            let plaque = (164, 7, 160, 22);
            let size = (12..=16)
                .rev()
                .find(|&n| c.fits(name, plaque, n, 5))
                .unwrap_or(12);
            c.text(name, (164, 8, 160, 22), size, 0x090706, 5);
            c.text(name, plaque, size, GOLD, 5);
        } else if self.page == Page::Abyss {
            c.text(name, (137, 51, 214, 44), 20, 0x2b2113, 5);
        } else if matches!(self.page, Page::Stone | Page::Tree | Page::Regex) {
            c.text(name, (93, 39, 302, 45), 25, 0xe9d6b2, 5);
            c.image("rule", (72, 86, 344, 9));
        } else {
            c.text(name, (163, 53, 162, 25), 15, 0x271506, 5);
        }
        self.actions.push(((7, 6, 473, 96), Act::Drag));
        if self.attached
            && self.hud.rect.2 != 0
            && !self.return_to_swap
            && matches!(
                self.page,
                Page::Gear | Page::Damage | Page::Defence | Page::Tree
            )
        {
            self.btn(
                c,
                (13, 10, 79, 29),
                "‹  Marks",
                false,
                Act::Page(Page::Inspect),
            );
        } else if self.return_to_weapon
            && self.weapon.is_some()
            && matches!(self.page, Page::Gear | Page::Defence | Page::Damage)
        {
            self.btn(
                c,
                (23, 13, 101, 31),
                "‹  Weapon",
                false,
                Act::Page(Page::Weapon),
            );
        } else if self.return_to_swap
            && self.candidate.is_some()
            && matches!(self.page, Page::Gear | Page::Damage | Page::Defence)
        {
            self.btn(
                c,
                (23, 13, 101, 31),
                "‹  Result",
                false,
                Act::Page(Page::Swap),
            );
        }
        if self.page == Page::Check && self.detail.is_none() {
            let saved = self.craft.has_item();
            let eligible = self.item.as_ref().is_some_and(|item| {
                item.identified
                    && !item.is_gem()
                    && matches!(item.rarity.as_str(), "Normal" | "Magic" | "Rare" | "Unique")
                    && !matches!(item.category, "map" | "map.fragment")
                    && !matches!(
                        item.state_label(),
                        "Twice corrupted" | "Mirrored" | "Sanctified"
                    )
            });
            if saved || eligible {
                let seal = (15, 10, 36, 36);
                let action = if saved {
                    Act::Page(Page::Craft)
                } else {
                    Act::Remember
                };
                c.snapshot_seal(seal, saved, self.hot == action);
                self.actions.push((seal, action));
                if saved {
                    c.text("Saved", (53, 15, 56, 24), 13, GOLD, 5);
                    self.actions.push(((51, 10, 61, 36), action));
                }
            }
        }
        let pin = (398, 10, 36, 36);
        let close = (437, 10, 36, 36);
        c.image(
            crate::controls::seals::pin(self.locked, self.hot == Act::Pin),
            pin,
        );
        c.image(
            if self.hot == Act::Close {
                "closehover"
            } else {
                "cross"
            },
            close,
        );
        self.actions.push((pin, Act::Pin));
        self.actions.push((close, Act::Close));
        match self.page {
            Page::Stone => self.stone(c),
            Page::Regex => self.regex(c),
            Page::Check => self.check(c),
            Page::Swap => self.swap_panel(c),
            Page::Value => self.value_panel(c),
            Page::Abyss => self.abyss_panel(c),
            Page::Craft => self.craft_panel(c),
            Page::Plan => self.plan_panel(c),
            Page::Weapon => self.dps(c),
            Page::Setup => self.settings(c),
            Page::Tree | Page::Gear | Page::Damage | Page::Defence => self.character(c),
            _ => (),
        }
        if self.page != Page::Abyss {
            self.line(c, 616);
        }
        let hint = match self.hot {
            Act::Pin if self.locked => "Unpin   ·   Dismiss when the pointer leaves",
            Act::Pin => "Pin   ·   Keep this overlay open until dismissed",
            Act::Close => "Close   ·   Esc",
            Act::Remember => "Save this item before corruption   ·   Check it again with Ctrl+D",
            Act::Page(Page::Craft) => "Compare with your saved item or clear the snapshot",
            Act::Page(Page::Abyss) => "Inspect roll ranges or search the Abyss catalogue",
            Act::PlanSlot => "Test this swap in your local gear plan",
            Act::Page(Page::Damage) => {
                "Damage from the imported PoB2 build and its combat settings"
            }
            Act::Page(Page::Plan) => "Review planned swaps without changing the imported build",
            Act::Page(Page::Value) => "Calculate unit and stack prices at hourly or manual rates",
            Act::Page(Page::Swap) if self.return_to_swap => {
                "Return to the same comparison and selected slot"
            }
            Act::Page(Page::Swap) => "Compare the last checked item with your imported PoB2 gear",
            Act::PastePrices => "Copy one price per line, e.g. 5 chaos or 10/4 exalted",
            Act::Hourly if self.page == Page::Check => {
                "Check the last complete UTC hour. Keeps your rates."
            }
            Act::Hourly => "Get last hour’s GGG trades and replace both rates",
            Act::LoadPrice(_) => "Select a lot   ·   Value → Hourly rates for conversions",
            Act::Official => "Open matching listings on the official trade site",
            Act::Check(i) => self
                .item
                .as_ref()
                .and_then(|t| t.rows.get(i))
                .map_or("", |r| r.label.as_str()),

            _ => "",
        };
        if !self.note.is_empty() {
            c.text(&self.note, (23, 618, 442, 27), 12, GOLD, 1)
        } else if !hint.is_empty() {
            c.text(hint, (20, 618, 448, 27), 12, GOLD, 1);
        } else {
            let help=match self.page{
 Page::Inspect|Page::Card=>"",Page::Stone if !self.attached=>"Ctrl+D on a Waystone in game   ·   Wheel to scroll   ·   Esc to close",
 Page::Stone=>"F7   Similar listings     ·     F6   Close     ·     Wheel   Scroll modifiers",
 Page::Regex=>"Zero ignores a field. Use the arrow buttons or type a value.",
Page::Check=>"Filters apply to the trade search   ·   View matches opens trade",
 Page::Value=>"Total price ÷ item count   ·   Press Enter to apply",
 Page::Plan=>"Session only   ·   Importing a new build resets this plan",
 Page::Craft=>"Snapshots stay here until cleared or Wayglass exits",
 Page::Abyss=>"Ctrl+Alt+A   ·   Show ranges at the Well of Souls",
 Page::Swap=>"To change the item, hover another and press Ctrl+D",
 Page::Defence if self.return_to_swap=>"PoB2 defences   ·   The comparison does not change this build",
 Page::Damage=>"PoB2 snapshot   ·   Import again after changing your build",
 Page::Weapon=>"Weapon damage per second, before character and skill modifiers",
 Page::Setup=>"This product isn't affiliated with or endorsed by Grinding Gear Games in any way.",
 Page::Tree|Page::Gear|Page::Defence=>"Local PoB2 snapshot   ·   Import again after changing your build",
 };
            c.text(
                help,
                (20, 618, 448, 27),
                if self.page == Page::Setup { 11 } else { 12 },
                DUST,
                1,
            );
        }
    }
    pub(super) fn line(&self, c: &mut Canvas, y: i32) {
        c.image("rule", (19, y - 4, 450, 9))
    }
    pub(super) fn band(&self, c: &mut Canvas, y: i32, title: &str, right: &str) {
        c.image("frieze", (19, y, 450, 23));
        c.text(title, (39, y, 223, 23), 12, GOLD, 4);
        c.text(right, (263, y, 186, 23), 12, DUST, 2)
    }
    pub(super) fn btn(
        &mut self,
        c: &mut Canvas,
        b: Box4,
        label: impl AsRef<str>,
        on: bool,
        a: Act,
    ) {
        let hot = self.hot == a && a != Act::Noop;
        let subdued = matches!(
            self.page,
            Page::Gear
                | Page::Damage
                | Page::Defence
                | Page::Plan
                | Page::Swap
                | Page::Value
                | Page::Craft
        );
        let plate = !subdued && self.page != Page::Check;
        if plate {
            crate::controls::draw(c, b.0, b.1, b.2, b.3, usize::from(on), usize::from(hot));
        } else if subdued {
            c.image(if hot { "cast-hover" } else { "cast-button" }, b);
        } else {
            c.image(
                match (b.2 >= 96 && b.3 >= 28, on || hot) {
                    (true, true) => "gold",
                    (true, false) => "iron",
                    (false, true) => "select",
                    _ => "field",
                },
                b,
            );
        }
        let (x, y, w, h) = b;
        if hot && !subdued && !plate {
            c.frame((x + 1, y + 1, w - 2, h - 2), GOLD);
        }
        let pad = if (subdued || plate) && w > 60 { 8 } else { 5 };
        let label = label.as_ref();
        let area = if a == Act::Currency && c.item_icon(label, (x + 13, y + (h - 23) / 2, 23, 23)) {
            (x + 39, y, w - 49, h)
        } else {
            (x + pad, y, w - 2 * pad, h)
        };
        let desired = if w < 34 {
            18
        } else if h >= 30 && w >= 85 {
            14
        } else if w > 75 {
            13
        } else {
            12
        };
        let size = (11..=desired)
            .rev()
            .find(|&n| c.fits(label, area, n, 5))
            .unwrap_or(11);
        if subdued {
            c.text(label, (area.0, y + 1, area.2, h), size, 0x080706, 5);
        }
        // One bright lozenge at the lower rim marks a selected option even
        // when the pointer is hovering a different button on the same row.
        if on
            && h >= 28
            && (matches!(a, Act::Tender(_) | Act::SwapSlot(_)) || a == Act::Page(self.page))
        {
            let mid = x + w / 2;
            let low = y + h - 4;
            c.fill((mid - 10, low, 20, 1), 0x976932);
            c.fill((mid - 3, low - 1, 6, 3), 0x84542a);
            c.fill((mid - 2, low - 1, 4, 2), GOLD);
            c.fill((mid - 1, low - 2, 2, 3), 0xffecaf);
        }
        c.text(
            label,
            area,
            size,
            if a == Act::Close {
                RED
            } else if on || hot {
                GOLD
            } else {
                FG
            },
            5,
        );
        self.actions.push((b, a));
    }
    pub(super) fn field(&mut self, c: &mut Canvas, b: Box4, f: Field) {
        let (x, y, w, h) = b;
        let e = self.editor.as_ref().filter(|e| e.field == f);
        let hot = e.is_some() || self.hot == Act::Edit(f);
        c.image(
            match (f == Field::League, hot) {
                (true, true) => "leaguehot",
                (true, false) => "league",
                (_, true) => "focus",
                _ => "input",
            },
            b,
        );
        if e.is_some_and(|e| e.initial) {
            c.fill((x + 5, y + 3, w - 10, h - 6), 0x594223)
        }
        let val = e.map_or_else(|| self.field_value(f), |e| format!("{}│", e.text));
        c.text(
            if val.is_empty() { "—" } else { &val },
            (x + 5, y, w - 10, h),
            13,
            if hot {
                GOLD
            } else if self.page == Page::Defence {
                FG
            } else {
                VIOLET
            },
            1,
        );
        self.actions.push((b, Act::Edit(f)))
    }
    fn card(&self, c: &mut Canvas) {
        fn label(c: &mut Canvas, text: &str, area: Box4, max: i32, color: u32, style: u32) {
            let size = (9..=max)
                .rev()
                .find(|&n| c.fits(text, area, n, style))
                .unwrap_or(9);
            c.text(text, area, size, color, style);
        }
        let h = self.size().1;
        let sample = sample_stone();
        let a = if self.preview {
            &sample
        } else {
            self.last.as_ref().unwrap_or(&sample)
        };
        c.image(
            if h == 232 {
                "atlas-card-long"
            } else {
                "atlas-card-short"
            },
            (0, 0, 234, h),
        );
        let crest = (h * 113 + 500) / 1000;
        label(c, "WAYSTONE", (73, crest - 9, 88, 18), 12, GOLD, 5);

        // The lower edge of the crest varies with the optional risk row.
        let top = if h == 232 { 37 } else { 33 };
        label(
            c,
            &format!("Tier {}", a.tier),
            (13, top, 79, 25),
            17,
            GOLD,
            4,
        );
        label(
            c,
            &format!("{} total", a.total),
            (94, top, 127, 25),
            18,
            FG,
            6,
        );
        c.image("rule", (12, top + 23, 210, 6));
        let first = top + 29;
        for (i, name) in [
            "Item rarity",
            "Monster rarity",
            "Monster effectiveness",
            "Pack size",
        ]
        .iter()
        .enumerate()
        {
            let y = first + 21 * i as i32;
            label(c, name, (13, y, 151, 21), 14, FG, 0);
            let roll = format!("{}%", a.values[i]);
            let tint = if a.values[i] > 0 { 0xbad8cd } else { DUST };
            label(c, &roll, (166, y, 55, 21), 16, tint, 6);
        }
        if h == 232 {
            label(c, &a.worst, (13, 151, 145, 21), 13, AMBER, 0);
            label(
                c,
                &format!("Risk −{:.1}", a.penalty),
                (159, 151, 62, 21),
                12,
                AMBER,
                6,
            );
        }
        let band = h - 59;
        c.image("rule", (12, band, 210, 6));
        if self.rating {
            label(
                c,
                &format!("Rating   {:.1} / 10", a.rating),
                (13, band + 6, 208, 19),
                14,
                GOLD,
                5,
            );
        }
        let y = if self.rating { h - 32 } else { h - 42 };
        if self.preview {
            label(c, "Preview", (13, y, 208, 21), 13, DUST, 1);
        } else {
            for (x, key, text) in [(21, "F6", "Details"), (124, "F7", "Similar")] {
                let keycap = (x, y, 31, 20);
                c.image("atlas-key", keycap);
                label(c, key, keycap, 12, GOLD, 5);
                label(c, text, (x + 36, y, 56, 20), 13, FG, 0);
            }
        }
    }
    fn slider(&mut self, c: &mut Canvas, y: i32) {
        let check = self.page == Page::Check;
        let pct = if check { self.strict } else { self.pct };
        let min = if check { 50 } else { 0 };
        c.text("Strictness", (21, y - 39, 90, 25), 15, FG, 4);
        c.text(format!("{pct}%"), (108, y - 39, 55, 25), 15, GOLD, 4);
        c.text(
            if check {
                "Suggested minimums"
            } else if pct == 0 {
                "Modifier names only"
            } else if pct < 100 {
                "Wider search"
            } else if pct == 100 {
                "Copied values"
            } else {
                "Higher thresholds"
            },
            (168, y - 39, 195, 25),
            12,
            DUST,
            0,
        );
        self.btn(c, (370, y - 40, 99, 26), "Reset 100%", false, Act::Reset);
        let pos = 30 + (pct - min) * 428 / (125 - min);
        c.image("rail", (19, y - 12, 450, 24));
        c.fill((30, y - 3, 428, 7), DARK);
        c.frame((30, y - 3, 428, 7), LINE);
        c.fill((31, y - 1, (pos - 31).max(0), 3), 0x875727);
        c.fill((31, y - 1, (pos - 31).max(0), 1), 0xf4d783);
        for i in 0..=5 {
            let x = 30 + 428 * i / 5;
            c.fill((x, y + 5, 1, 4), LINE)
        }
        for i in -10i32..=10 {
            let w = 10 - i.abs();
            c.fill(
                (pos - w, y + i, w * 2 + 1, 1),
                if i < 0 { 0xc2a360 } else { 0x826031 },
            );
            if w >= 4 {
                c.fill((pos - w + 3, y + i, 2 * w - 5, 1), 0x382915)
            }
        }
        c.text("◆", (pos - 8, y - 8, 16, 16), 10, GOLD, 1);
        self.actions.push(((19, y - 12, 450, 26), Act::Scale));
    }
    fn waystone_slider(&mut self, c: &mut Canvas, y: i32) {
        let check = self.page == Page::Check;
        let pct = if check { self.strict } else { self.pct };
        let min = if check { 50 } else { 0 };
        c.text("Strictness", (21, y - 39, 90, 25), 15, FG, 4);
        let badge = (110, y - 38, 58, 23);
        c.text(format!("{pct}%"), badge, 16, GOLD, 5);
        c.text(
            if check {
                "Suggested minimums"
            } else if pct == 0 {
                "Modifier names only"
            } else if pct < 100 {
                "Wider search"
            } else if pct == 100 {
                "Copied values"
            } else {
                "Higher thresholds"
            },
            (177, y - 39, 189, 25),
            13,
            DUST,
            0,
        );
        self.btn(c, (370, y - 40, 99, 26), "Reset 100%", false, Act::Reset);
        let pos = 30 + (pct - min) * 428 / (125 - min);
        c.image("rail", (19, y - 12, 450, 24));
        // Draw a worn brass channel and a cut amber thumb at the display's native DPI.
        let bounds = c.rect((18, y - 12, 452, 26));
        if let Some(mut metal) = Canvas::new(
            bounds.right - bounds.left,
            bounds.bottom - bounds.top,
            c.scale,
        ) {
            const KEY: u32 = 0x010203;
            let step = 428.0 / (125 - min) as f32;
            metal.raster(|u, v| {
                let x = u + 18.0;
                let dy = v - 12.0;
                let dx = x - pos as f32;
                let seed = ((u * 3.0) as u32).wrapping_mul(2654435761)
                    ^ ((v * 3.0) as u32).wrapping_mul(2246822519);
                let grain = ((seed >> 25) as f32 - 63.5) * 0.19;
                let brass = |light: f32| {
                    let tone = (light + grain).max(0.0);
                    let channel = |n: f32| n.clamp(0.0, 255.0) as u32;
                    (channel(tone) << 16)
                        | (channel(tone * 0.79 + (tone - 205.0).max(0.0) * 0.25) << 8)
                        | channel(tone * 0.47 + (tone - 170.0).max(0.0) * 0.55)
                };
                let edge = dx.abs() + dy.abs();
                if edge <= 11.0 {
                    let lit =
                        if dy < 0.0 { 65.0 } else { -24.0 } + if dx < 0.0 { 22.0 } else { -11.0 };
                    let light = if edge > 10.0 {
                        35.0
                    } else if edge > 8.0 {
                        147.0 + lit
                    } else if edge > 6.5 {
                        78.0 - lit * 0.45
                    } else if edge > 5.6 {
                        208.0 + lit * 0.5
                    } else {
                        255.0 - 9.0 * edge + lit * 0.56
                    };
                    return brass(light);
                }
                if dx.abs() + (dy - 2.0).abs() < 12.0 {
                    return 0x100c09;
                }
                if !(29.0..=459.0).contains(&x) {
                    return KEY;
                }
                if dy.abs() <= 4.5 {
                    let light = if dy < -3.5 {
                        137.0
                    } else if dy < -2.5 {
                        34.0
                    } else if dy < 2.5 {
                        let base = if dx < 0.0 { 169.0 } else { 61.0 };
                        let glint = (1.0 - (dy + 0.8).abs() * 0.65).max(0.0);
                        base * (0.78 + glint * 0.62) + 30.0 * (1.0 - dx.abs() / 45.0).max(0.0)
                    } else if dy < 3.5 {
                        46.0
                    } else {
                        113.0
                    };
                    return brass(light);
                }
                let index = ((x - 30.0) / (5.0 * step)).round();
                if dy > 5.0 && (x - 30.0 - index * step * 5.0).abs() <= 0.58 {
                    let value = min + index as i32 * 5;
                    if dy < if value % 25 == 0 { 11.0 } else { 8.5 } {
                        return brass(if value == 100 { 242.0 } else { 142.0 });
                    }
                }
                KEY
            });
            c.blit_keyed(&metal, bounds.left, bounds.top, KEY);
        } else {
            c.image("lit", (pos - 11, y - 11, 22, 22));
        }
        self.actions.push(((19, y - 12, 450, 26), Act::Scale));
    }
    fn stone(&mut self, c: &mut Canvas) {
        let item = self.last.clone();
        let s = item.as_ref();
        if let Some(s) = s {
            c.text(format!("Tier {}", s.tier), (20, 106, 92, 32), 21, GOLD, 4);
            c.fill((115, 113, 1, 18), LINE);
            c.text(format!("{} total", s.total), (128, 106, 129, 32), 20, FG, 4);
            let level = if s.level > 0 {
                s.level.to_string()
            } else {
                "—".into()
            };
            c.text(
                format!("Item level {level}"),
                (21, 137, 93, 22),
                13,
                DUST,
                0,
            );
            c.text(
                if s.corrupt {
                    "Corrupted"
                } else {
                    "Uncorrupted"
                },
                (128, 137, 117, 22),
                13,
                if s.corrupt { RED } else { DUST },
                0,
            );
            if self.rating {
                c.text(
                    format!("Rating   {:.1} / 10", s.rating),
                    (256, 137, 210, 22),
                    14,
                    FG,
                    2,
                );
            }
        } else {
            c.text("Waystones", (21, 106, 220, 32), 20, GOLD, 4);
            c.text(
                "Hover an identified Waystone and press Ctrl+D.",
                (21, 137, 444, 22),
                13,
                DUST,
                0,
            );
        }
        let league = &self.profile.league;
        let rect = (258, 107, 208, 30);
        let size = if c.fits(league, rect, 14, 2) { 14 } else { 12 };
        c.text(league, rect, size, GOLD, 2);
        for (i, name) in [
            "Item rarity",
            "Monster rarity",
            "Effectiveness",
            "Pack size",
        ]
        .iter()
        .enumerate()
        {
            let x = 19 + 114 * i as i32;
            c.image("quarry", (x, 166, 108, 60));
            let area = (x + 7, 173, 94, 22);
            let size = (11..=15)
                .rev()
                .find(|&n| c.fits(name, area, n, 1))
                .unwrap_or(11);
            c.text(name, area, size, FG, 1);
            let area = (x + 7, 198, 94, 22);
            let Some(s) = s else {
                c.text("—", area, 16, DUST, 1);
                continue;
            };
            let v = s.values[i];
            let roll = format!("{v}%");
            if self.pct == 100 || v == 0 {
                c.text(roll, area, 17, FG, 5);
            } else {
                let limit = if self.pct == 0 {
                    "Any".into()
                } else {
                    format!("{}%", stone::limit(v, self.pct))
                };
                let left = (x + 7, 198, 39, 22);
                let right = (x + 62, 198, 39, 22);
                let size = (9..=15)
                    .rev()
                    .find(|&n| c.fits(&roll, left, n, 6) && c.fits(&limit, right, n, 4))
                    .unwrap_or(9);
                c.text(roll, left, size, FG, 6);
                c.text("→", (x + 46, 198, 16, 22), 13, DUST, 1);
                c.text(limit, right, size, 0xbad8cd, 4);
            }
        }
        self.waystone_slider(c, 280);
        let rows = s
            .map(|s| stone::rows_with_league(s, self.pct, &self.profile.league))
            .unwrap_or_default();
        c.fill((19, 302, 450, 183), DARK);
        c.frame((19, 302, 450, 183), LINE);
        c.image("frieze", (19, 302, 450, 24));
        let xs = [32, 226, 313, 402];
        let ws = [181, 76, 76, 48];
        for (i, l) in ["MODIFIER", "ROLL", "LIMIT", "RISK"].iter().enumerate() {
            c.text(
                l,
                (if i == 0 { 39 } else { xs[i] }, 303, ws[i], 23),
                13,
                GOLD,
                if i == 0 { 4 } else { 6 },
            )
        }
        for (j, r) in rows.iter().skip(self.scroll).take(6).enumerate() {
            let y = 326 + 26 * j as i32;
            c.image(if j % 2 == 0 { "row1" } else { "row0" }, (20, y, 448, 26));
            let filter = r[4] == "Filter";
            c.fill((23, y + 5, 2, 16), if filter { LINE } else { 0x342d26 });
            c.fill((21, y, 446, 1), 0x443626);
            c.fill((21, y + 25, 446, 1), 0x060403);
            for x in [219, 307, 395] {
                c.fill((x, y + 4, 1, 18), 0x090705);
                c.fill((x + 1, y + 4, 1, 18), 0x4b3e2a);
            }
            for (i, raw) in r.iter().take(4).enumerate() {
                // Non-tradeable modifiers have no numeric limit. Keep their origin visible.
                let v = match (i, raw.as_str()) {
                    (2, _) if !filter => r[4].as_str(),
                    (0, "Monster elemental res.") => "Monster elemental resists",
                    _ => raw.as_str(),
                };
                let area = (xs[i], y, ws[i], 25);
                let style = if i == 0 {
                    0
                } else if i == 2 && filter && v != "–" {
                    6
                } else {
                    2
                };
                let desired = if i == 0 { 15 } else { 14 };
                let size = (11..=desired)
                    .rev()
                    .find(|&n| c.fits(v, area, n, style))
                    .unwrap_or(11);
                let color = if v == "–" || (i == 2 && !filter) {
                    DUST
                } else {
                    [FG, VIOLET, GOLD, AMBER][i]
                };
                c.text(v, area, size, color, style);
            }
        }
        if rows.len() > 6 {
            let height = 156 * 6 / rows.len() as i32;
            let top = 326 + (156 - height) * self.scroll as i32 / (rows.len() as i32 - 6);
            c.fill((464, 326, 3, 156), DARK);
            c.fill((464, top, 3, height), GOLD);
        }
        if rows.is_empty() {
            c.text("No known modifiers", (40, 385, 408, 30), 14, DUST, 1)
        }
        self.band(c, 492, "TRADE SEARCH", "Official site");
        if s.is_some() {
            self.btn(
                c,
                (18, 519, 176, 42),
                if self.attached {
                    "Similar    F7"
                } else {
                    "Similar"
                },
                true,
                Act::Trade(0),
            );
            self.btn(c, (198, 519, 133, 42), "All mods", false, Act::Trade(1));
            self.btn(c, (335, 519, 135, 42), "Same tier", false, Act::Trade(2));
        } else {
            for (x, w, txt) in [
                (18, 176, "Similar"),
                (198, 133, "All mods"),
                (335, 135, "Same tier"),
            ] {
                crate::controls::draw(c, x, 519, w, 42, 0, 3);
                c.text(txt, (x, 519, w, 42), 14, 0xa89c85, 5);
            }
        }
        self.line(c, 568);
        self.btn(
            c,
            (18, 575, 176, 34),
            "Stash regex",
            false,
            Act::Page(Page::Regex),
        );
        c.text(
            if s.is_some() {
                "Listings show asking prices only"
            } else {
                "Check a Waystone first"
            },
            (204, 575, 262, 34),
            13,
            DUST,
            2,
        );
    }
    fn regex(&mut self, c: &mut Canvas) {
        c.image("lens", (20, 113, 26, 26));
        c.text("Stash search", (53, 111, 181, 31), 20, GOLD, 4);
        self.btn(
            c,
            (239, 111, 115, 32),
            "Waystone",
            false,
            Act::Page(Page::Stone),
        );
        self.btn(c, (357, 111, 112, 32), "Use latest", false, Act::Use);
        for (i, l) in [
            "Item rarity (%)",
            "Monster rarity (%)",
            "Effectiveness (%)",
            "Pack size (%)",
            "Exact tier",
            "Corruption",
        ]
        .iter()
        .enumerate()
        {
            let x = 20 + (i % 3) as i32 * 153;
            let y = 153 + (i / 3) as i32 * 60;
            c.image("row1", (x, y - 3, 143, 23));
            let area = (x + 4, y - 3, 135, 23);
            let size = if c.fits(l, area, 13, 5) { 13 } else { 12 };
            c.text(l, area, size, FG, 5);
            if i == 5 {
                self.btn(
                    c,
                    (x, y + 20, 143, 32),
                    ["Either", "Uncorrupted", "Corrupted"][self.corrupt as usize],
                    self.corrupt != 0,
                    Act::Corrupt,
                )
            } else {
                self.btn(c, (x, y + 20, 29, 32), "−", false, Act::Bump(i, -1));
                self.field(c, (x + 32, y + 20, 79, 32), Field::Min(i));
                self.btn(c, (x + 114, y + 20, 29, 32), "+", false, Act::Bump(i, 1))
            }
        }
        self.band(
            c,
            278,
            "EXCLUDE MODIFIERS",
            &format!("{} selected", self.avoid.len()),
        );
        for (i, label) in stone::exclusions().iter().enumerate() {
            let on = self.avoid.contains(&i);
            let action = Act::Exclude(i);
            let hot = self.hot == action;
            let x = 19 + (i % 2) as i32 * 226;
            let y = 302 + (i / 2) as i32 * 31;
            let rect = (x, y, 224, 31);
            let surface = match (on, hot, (i / 2) % 2) {
                (true, _, _) => "row3",
                (_, true, _) => "row2",
                (_, _, 0) => "row1",
                _ => "row0",
            };
            c.image(surface, rect);
            c.image(if on { "lit" } else { "unlit" }, (x + 7, y + 4, 23, 23));
            let area = (x + 37, y, 179, 30);
            let style = if on { 4 } else { 0 };
            let size = (11..=14)
                .rev()
                .find(|&n| c.fits(label, area, n, style))
                .unwrap_or(11);
            c.text(label, area, size, if on || hot { GOLD } else { FG }, style);
            if hot {
                c.frame(rect, GOLD);
            } else if on {
                c.fill((x, y + 3, 2, 25), 0xcd9f54);
            }
            self.actions.push((rect, action));
        }
        let value = self.stash();
        let ok = value.is_ok();
        let text = value.unwrap_or_else(|e| e);
        self.band(
            c,
            465,
            "STASH REGEX",
            &if ok {
                format!("{} / 250 characters", text.chars().count())
            } else {
                "Over limit".into()
            },
        );
        c.fill((19, 488, 450, 79), DARK);
        c.frame((19, 488, 450, 79), if ok { LINE } else { RED });
        c.frame((21, 490, 446, 75), 0x2b241b);
        if text.is_empty() {
            c.text(
                "Choose a filter to preview the regex.",
                (31, 490, 426, 74),
                14,
                DUST,
                1,
            );
        }
        // Keep all 250 characters visible, including at fractional display scales.
        let chars: Vec<_> = text.chars().collect();
        let width = (50..=60)
            .rev()
            .find(|&n| c.fits(&"M".repeat(n), (31, 0, 426, 15), 13, 8))
            .unwrap_or(50);
        let count = chars.len().div_ceil(width);
        let top = 490 + (75 - count as i32 * 15) / 2;
        for (i, line) in chars.chunks(width).take(5).enumerate() {
            let line = line.iter().collect::<String>();
            let area = (31, top + i as i32 * 15, 426, 15);
            let size = if c.fits(&line, area, 13, 8) { 13 } else { 12 };
            c.text(line, area, size, if ok { FG } else { RED }, 8);
        }
        self.btn(c, (18, 573, 145, 36), "Clear", false, Act::Clear);
        self.btn(
            c,
            (167, 573, 303, 36),
            "Copy regex",
            ok && !text.is_empty(),
            Act::Copy,
        );
    }
    fn trade_controls(&mut self, c: &mut Canvas, y: i32) {
        let status = match self.profile.listing.as_str() {
            "securable" => "Instant buyout",
            "available" => "Available",
            "online" => "Online",
            _ => "Any listing",
        };
        self.btn(c, (18, y, 160, 31), status, true, Act::Listing);
        let curr = if self.profile.currency.is_empty() {
            "Any currency".into()
        } else {
            match self.profile.currency.as_str() {
                "exalted" => "Exalted".into(),
                "divine" => "Divine".into(),
                "chaos" => "Chaos".into(),
                other => other.to_owned(),
            }
        };
        self.btn(c, (182, y, 135, 31), curr, false, Act::Currency);
        self.btn(
            c,
            (321, y, 149, 31),
            if self.profile.collapse {
                "Group sellers"
            } else {
                "All sellers"
            },
            self.profile.collapse,
            Act::Group,
        );
    }

    fn check(&mut self, c: &mut Canvas) {
        let Some(item) = self.item.as_ref() else {
            self.band(c, 120, "ITEM CHECK", "Ctrl+D");
            c.text(
                if self.status.is_empty() {
                    "Hover an item and press Ctrl+D."
                } else {
                    &self.status
                },
                (36, 176, 416, 76),
                15,
                FG,
                17,
            );
            self.btn(
                c,
                (140, 282, 208, 36),
                "Settings",
                false,
                Act::Page(Page::Setup),
            );
            if self.candidate.is_some() {
                self.btn(
                    c,
                    (140, 328, 208, 36),
                    "Compare",
                    true,
                    Act::Page(Page::Swap),
                );
            }
            return;
        };
        let color = match item.rarity.as_str() {
            "Unique" => 0xf19e5b,
            "Rare" => 0xf5df8a,
            "Magic" => VIOLET,
            _ => FG,
        };
        let name = if item.name.is_empty() {
            &item.base
        } else {
            &item.name
        };
        let title = if c.item_icon(name, (21, 107, 28, 28)) {
            (55, 106, 239, 30)
        } else {
            (21, 106, 273, 30)
        };
        let size = (15..=21)
            .rev()
            .find(|s| c.fits(name, title, *s, 4))
            .unwrap_or(14);
        c.text(name, title, size, color, 4);
        let tag = item.state_label();
        let lv = if item.level > 0 {
            format!("   ·   Item level {}", item.level)
        } else {
            String::new()
        };
        let meta = if name == &item.base {
            format!("{}{}   ·   {}", item.rarity, lv, tag)
        } else {
            format!("{}{}   ·   {}", item.base, lv, tag)
        };
        let meta_box = (22, 135, 318, 23);
        let meta = if c.fits(&meta, meta_box, 12, 0) {
            meta
        } else {
            let mut base = if name == &item.base {
                item.rarity.clone()
            } else {
                item.base.clone()
            };
            let suffix = if item.level > 0 {
                format!(" · iLvl {} · {tag}", item.level)
            } else {
                format!(" · {tag}")
            };
            if !c.fits(&format!("{base}{suffix}"), meta_box, 11, 0) {
                while !base.is_empty() && !c.fits(&format!("{base}…{suffix}"), meta_box, 11, 0) {
                    base.pop();
                }
                base = format!("{}…", base.trim_end());
            }
            format!("{base}{suffix}")
        };
        let size = (11..=13)
            .rev()
            .find(|size| c.fits(&meta, meta_box, *size, 0))
            .unwrap_or(11);
        c.text(
            meta,
            meta_box,
            size,
            if item.corrupted || !item.identified {
                AMBER
            } else {
                DUST
            },
            0,
        );
        let area = (299, 106, 169, 30);
        let league = &self.profile.league;
        if c.fits(league, area, 12, 2) {
            c.text(league, area, 12, GOLD, 2);
        } else {
            // Shorten only the displayed mode. The exact league is used for trade.
            let short = league.strip_prefix("Hardcore ").map(|s| format!("HC {s}"));
            let label = short.as_ref().unwrap_or(league);
            let size = if c.fits(label, area, 12, 2) { 12 } else { 11 };
            c.text(label, area, size, GOLD, 2);
        }
        let base = if item.exact_base || item.category.is_empty() || item.rarity == "Unique" {
            "Exact base"
        } else {
            "Same category"
        };
        self.btn(
            c,
            (344, 134, 126, 25),
            base,
            base == "Exact base",
            if item.rarity == "Unique" || item.category.is_empty() {
                Act::Noop
            } else {
                Act::Exact
            },
        );
        self.trade_controls(c, 163);
        let item = self.item.as_ref().unwrap();
        let rows = item.rows.len();
        c.image("frieze", (19, 196, 450, 26));
        c.text("AFFIX FILTERS", (40, 196, 119, 26), 13, GOLD, 4);
        c.text(
            format!(
                "{} of {} active",
                item.rows.iter().filter(|s| s.enabled).count(),
                rows
            ),
            (160, 196, 101, 26),
            12,
            DUST,
            2,
        );
        for (text, x) in [("ROLL", 270), ("MIN", 334), ("MAX", 397)] {
            c.text(text, (x, 196, 61, 26), 12, GOLD, 5);
        }
        let labels: Vec<_> = item
            .rows
            .iter()
            .skip(self.scroll)
            .take(5)
            .map(|r| (r.enabled, r.label.clone(), r.value.clone(), r.numeric))
            .collect();
        for (j, (on, label, value, numeric)) in labels.into_iter().enumerate() {
            let i = self.scroll + j;
            let y = 222 + 25 * j as i32;
            let b = (20, y, 312, 25);
            c.image(
                if self.hot == Act::Check(i) {
                    "row3"
                } else if on {
                    "row2"
                } else if j % 2 == 0 {
                    "row1"
                } else {
                    "row0"
                },
                (19, y, 450, 25),
            );
            c.image(if on { "lit" } else { "unlit" }, (24, y + 1, 23, 23));
            let label_box = if label
                .split_whitespace()
                .any(|w| w.eq_ignore_ascii_case("Gold"))
                && c.fits(&label, (76, y, 192, 25), 12, 4)
                && c.item_icon("Gold", (51, y + 1, 23, 23))
            {
                (76, y, 192, 25)
            } else {
                (51, y, 217, 25)
            };
            let style = if on { 4 } else { 0 };
            let size = if c.fits(&label, label_box, 13, style) {
                13
            } else {
                12
            };
            c.text(label, label_box, size, if on { FG } else { DUST }, style);
            c.fill((271, y + 4, 1, 17), if on { LINE } else { 0x473a2b });
            let roll = (273, y, 55, 25);
            let size = if c.fits(&value, roll, 14, 5) { 14 } else { 12 };
            c.text(value, roll, size, if on { GOLD } else { DUST }, 5);
            self.actions.push((b, Act::Check(i)));
            if numeric {
                self.field(c, (334, y + 2, 61, 21), Field::Roll(i, false));
                self.field(c, (397, y + 2, 61, 21), Field::Roll(i, true));
            }
        }
        if rows == 0 {
            c.image("lens", (228, 237, 32, 32));
            c.text(
                "Using the item’s base and trade properties.",
                (35, 273, 418, 46),
                13,
                DUST,
                1,
            )
        }
        if rows > 5 {
            c.fill(
                (
                    465,
                    224 + 96 * self.scroll as i32 / (rows - 5) as i32,
                    3,
                    24,
                ),
                GOLD,
            )
        }
        self.slider(c, 390);
        self.price_panel(c, base);
        self.btn(c, (18, 573, 100, 35), "Defaults", false, Act::ResetFilters);
        let compare = self.candidate.is_some();
        let both = compare && self.weapon.is_some();
        if self.weapon.is_some() {
            self.btn(
                c,
                (121, 573, if both { 53 } else { 86 }, 35),
                "DPS",
                false,
                Act::Page(Page::Weapon),
            )
        }
        if compare {
            self.btn(
                c,
                (if both { 177 } else { 121 }, 573, 89, 35),
                "Compare",
                false,
                Act::Page(Page::Swap),
            );
        }
        let left = if both {
            269
        } else if compare || self.weapon.is_some() {
            215
        } else {
            121
        };
        self.btn(
            c,
            (left, 573, 470 - left, 35),
            "View matches",
            true,
            Act::Official,
        );
    }
    fn dps(&mut self, c: &mut Canvas) {
        // A narrow polished inlay in the existing bronze rail. Draw at the
        // destination resolution to keep the highlights fine at every DPI.
        fn inlay(c: &mut Canvas, mid: i32, share: f64, hue: u32) {
            c.image("rail", (135, mid - 10, 163, 20));
            let b = c.rect((141, mid - 4, 151, 9));
            let (width, height) = (b.right - b.left, b.bottom - b.top);
            if width <= 0 || height <= 0 || b.right > c.w || b.bottom > c.h {
                return;
            }
            let Some(mut layer) = Canvas::new(width, height, c.scale) else {
                return;
            };
            let minimum = if share > 0. { 1. } else { 0. };
            let end = (width as f64 * share).round().max(minimum) as f32;
            let scale = c.scale as f32;
            let channels = [
                (hue >> 16) as f32,
                ((hue >> 8) & 255) as f32,
                (hue & 255) as f32,
            ];
            layer.raster(|u, v| {
                let x = u * scale;
                let y = v * scale / height as f32;
                let fleck = ((u * 2.7 + v * 7.2).sin() * 31.7).fract();
                let edge = (y - 0.48).abs() * 2.;
                let polish = (1. - (y - 0.30).abs() * 6.).max(0.);
                let tone = if x >= end {
                    // Recessed channel with a worn bottom lip and quarter marks.
                    let notch = ((u + 0.45) % 37.75 < 0.9) && y > 0.5;
                    let n = 10. + y * 9. + fleck * 3. + if notch { 37. } else { 0. };
                    [n * 1.19, n, n * 0.87]
                } else if end > 4. * scale && x > end - 1.5 * scale {
                    let rim = 0.92 - 0.56 * edge + 0.25 * polish;
                    [254. * rim, 211. * rim, 139. * rim]
                } else {
                    let grain = 0.045 * fleck + 0.047 * (u * 0.28 + v * 0.6).sin();
                    let light = 0.85 - edge * 0.53 + grain + polish * 0.35;
                    channels.map(|ch| ch * light + polish * 41.)
                };
                let [r, g, b] = tone.map(|v| v.clamp(0., 255.) as u32);
                (r << 16) | (g << 8) | b
            });
            c.blit_keyed(&layer, b.left, b.top, 0x010203);
        }
        // Keep long magic names and unusually large rolls inside the panel.
        fn fit(c: &mut Canvas, s: &str, area: Box4, max: i32, color: u32, style: u32) {
            let size = (12..=max)
                .rev()
                .find(|&size| c.fits(s, area, size, style))
                .unwrap_or(11);
            c.text(s, area, size, color, style);
        }
        let Some(w) = &self.weapon else {
            c.image("rule", (52, 149, 384, 9));
            c.text("Check an attack weapon", (23, 179, 442, 38), 23, FG, 5);
            c.text(
                "Hover a weapon in Path of Exile 2 and press",
                (23, 218, 442, 28),
                15,
                DUST,
                1,
            );
            for (i, key) in ["Ctrl", "Alt", "W"].into_iter().enumerate() {
                let x = 112 + 98 * i as i32;
                let keycap = (x, 261, 68, 44);
                c.image("quarry", keycap);
                c.text(key, keycap, 19, GOLD, 5);
                if i < 2 {
                    c.text("+", (x + 68, 261, 30, 44), 17, DUST, 1);
                }
            }
            self.band(c, 340, "WEAPON TOOLTIP", "English item text");
            for (i, (label, detail)) in [
                ("Damage", "Physical, elemental or chaos ranges"),
                ("Speed", "Attacks per second"),
                ("Weapon DPS", "Average hit × attacks per second"),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 364 + i as i32 * 44;
                c.image(["row1", "row0", "row2"][i], (19, y, 450, 44));
                c.text(label, (36, y, 116, 44), 15, GOLD, 4);
                fit(c, detail, (154, y, 298, 44), 14, FG, 2);
            }
            self.line(c, 520);
            let hint = if self.item.is_some() {
                "Couldn’t read both damage and attack speed.\nTry a weapon with both values on its tooltip."
            } else {
                "No character import required.\nWayglass reads the values printed on the weapon."
            };
            fit(c, hint, (34, 543, 420, 57), 14, DUST, 17);
            return;
        };

        fit(c, &w.name, (27, 105, 434, 37), 23, GOLD, 5);
        c.image("rule", (19, 139, 450, 9));
        for (x, width, label, value, total) in [
            (18, 126, "Average hit", format!("{:.1}", w.average), false),
            (166, 126, "Attacks / sec", format!("{:.2}", w.aps), false),
            (314, 156, "TOTAL DPS", format!("{:.1}", w.total), true),
        ] {
            let (y, h) = if total { (148, 84) } else { (155, 70) };
            c.image("quarry", (x, y, width, h));
            let ink = if total { 0xffdf95 } else { FG };
            let split = h * 52 / 100;
            fit(
                c,
                label,
                (x + 12, y + 6, width - 24, split - 6),
                14,
                if total { GOLD } else { DUST },
                5,
            );
            fit(
                c,
                &value,
                (x + 8, y + split - 1, width - 16, h - split - 4),
                if total { 28 } else { 22 },
                ink,
                5,
            );
        }
        c.text("×", (144, 163, 22, 55), 20, GOLD, 5);
        c.text("=", (292, 163, 22, 55), 19, GOLD, 5);

        c.image("frieze", (19, 235, 450, 26));
        c.text("DAMAGE TYPE", (39, 235, 203, 26), 12, GOLD, 4);
        c.text("SHARE", (298, 235, 66, 26), 12, GOLD, 6);
        c.text("DPS", (370, 235, 79, 26), 12, GOLD, 6);
        let typed = [
            ("Physical", w.physical, FG),
            ("Fire", w.fire, 0xbf8366),
            ("Cold", w.cold, 0x91aaba),
            ("Lightning", w.lightning, 0xd6b976),
            ("Chaos", w.chaos, 0xa095ac),
        ];
        // When even one range lacks a tag, draw a single elemental row.
        // The proportions still represent the entire weapon in either mode.
        let grouped = [typed[0], ("Elemental", w.elemental, GOLD), typed[4]];
        let rows: &[(&str, f64, u32)] = if w.split_known { &typed } else { &grouped };
        let height = 190 / rows.len() as i32;
        for (i, &(label, amount, hue)) in rows.iter().enumerate() {
            let y = 262 + i as i32 * height;
            let mid = y + height / 2;
            let color = if amount > 0.0 { hue } else { DUST };
            c.image(
                if i % 2 == 0 { "row1" } else { "row0" },
                (19, y, 450, height),
            );
            let icon = match label {
                "Physical" => "atlas-physical",
                "Fire" => "atlas-fire",
                "Cold" => "atlas-cold",
                "Lightning" => "atlas-lightning",
                "Chaos" => "atlas-chaos",
                _ => "atlas-elemental",
            };
            c.image(icon, (24, mid - 14, 28, 28));
            fit(c, label, (58, y, 76, height), 14, color, 4);
            let share = (amount / w.total).clamp(0.0, 1.0);
            inlay(c, mid, share, color);
            let percent = if share > 0.0 && share < 0.001 {
                "<0.1%".into()
            } else {
                format!("{:.1}%", 100.0 * share)
            };
            fit(c, &percent, (298, y, 66, height), 14, DUST, 2);
            fit(
                c,
                &format!("{amount:.1}"),
                (370, y, 79, height),
                17,
                color,
                6,
            );
        }

        c.image("rule", (19, 452, 450, 8));
        c.image("row2", (19, 461, 450, 49));
        c.fill((243, 466, 1, 38), LINE);
        let crit = if w.crit > 0.0 {
            format!("{:.2}%", w.crit)
        } else {
            "—".into()
        };
        let elements = if w.split_known {
            ("Elemental DPS", format!("{:.1}", w.elemental))
        } else {
            ("Elemental types", "Combined".into())
        };
        for (i, (label, value)) in [elements, ("Critical chance", crit)]
            .into_iter()
            .enumerate()
        {
            let x = 20 + i as i32 * 225;
            c.text(label, (x, 462, 223, 21), 13, FG, 1);
            fit(c, &value, (x, 480, 223, 28), 19, GOLD, 5);
        }
        let detail = if w.split_known {
            "Damage ranges include the weapon’s local bonuses."
        } else {
            "The tooltip leaves some elemental ranges unlabelled."
        };
        fit(c, detail, (24, 517, 440, 22), 14, FG, 1);
        fit(
            c,
            "Excludes critical strikes, reload time and skill modifiers.",
            (24, 539, 440, 22),
            13,
            DUST,
            1,
        );
        let has_build = self.profile.review.is_some();
        if has_build {
            self.btn(
                c,
                (if self.item.is_some() { 250 } else { 145 }, 573, 198, 35),
                "Build damage",
                false,
                Act::Page(Page::Damage),
            );
        }
        if self.item.is_some() {
            self.btn(
                c,
                (if has_build { 40 } else { 145 }, 573, 198, 35),
                "Trade filters",
                true,
                Act::Page(Page::Check),
            );
        }
    }
    fn settings(&mut self, c: &mut Canvas) {
        self.band(c, 112, "TRADE SETTINGS", "Local profile");
        c.text("League", (28, 141, 81, 32), 15, GOLD, 4);
        self.field(c, (109, 141, 360, 32), Field::League);
        self.trade_controls(c, 179);
        let editing = self
            .editor
            .as_ref()
            .is_some_and(|e| e.field == Field::League);
        let hint = if editing {
            "Enter to save the league   ·   Esc to cancel"
        } else {
            match self.hot {
                Act::Edit(Field::League) => "Type the exact league name, then press Enter.",
                Act::Listing => "Click to cycle through listing types.",
                Act::Currency => "Any currency   ·   Exalted   ·   Chaos   ·   Divine",
                Act::Group if self.profile.collapse => "Click to show all offers from each seller.",
                Act::Group => "Click to group listings by seller.",
                _ => "Click to change trade filters   ·   Enter saves the league",
            }
        };
        c.text(
            hint,
            (23, 212, 442, 26),
            13,
            if editing { GOLD } else { DUST },
            1,
        );

        self.band(c, 242, "WAYGLASS SHORTCUTS", "Esc closes the panel");
        // Use the registered tree shortcut, including its fallback. Keep
        // keycaps decorative so they never intercept clicks or keyboard input.
        let key_width = |key: &str| match key {
            "Ctrl" => 36,
            "Alt" => 31,
            "Space" => 49,
            _ => 29,
        };
        for (i, (chord, action)) in [
            ("Ctrl+D", "Price check or Waystone rating"),
            ("Ctrl+Alt+D", "Pinned price check"),
            ("Ctrl+Alt+W", "Weapon DPS"),
            ("Ctrl+Alt+G", "Equipment and defences"),
            ("Ctrl+Alt+A", "Well of Souls roll ranges"),
            (host::tree_shortcut(), "Passive tree and route distance"),
            ("Ctrl+Alt+Space", "Open these settings"),
            ("F6", "Pin or close Waystone details"),
            ("F7", "Find similar Waystones"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 270 + i as i32 * 26;
            c.image(if i % 2 == 0 { "row1" } else { "row0" }, (19, y, 450, 26));
            c.fill((292, y + 4, 1, 18), LINE);
            let chord = host::display_chord(chord);
            if chord == "Unavailable" {
                c.text(action, (34, y, 250, 26), 14, FG, 0);
                c.text(chord, (299, y, 157, 26), 13, AMBER, 6);
                continue;
            }
            let width = chord.split('+').map(|k| key_width(k) + 12).sum::<i32>() - 12;
            let mut x = 456 - width;
            let parts = chord.split('+').count();
            for (j, key) in chord.split('+').enumerate() {
                if j > 0 {
                    c.text("+", (x, y, 12, 26), 12, DUST, 1);
                    x += 12;
                }
                let w = key_width(key);
                let primary = j + 1 == parts;
                c.image(
                    if primary {
                        "atlas-key-active"
                    } else {
                        "atlas-key"
                    },
                    (x, y + 1, w, 24),
                );
                c.text(key, (x, y, w, 24), 13, if primary { GOLD } else { FG }, 5);
                x += w;
            }
            c.text(action, (34, y, 250, 26), 14, FG, 0);
        }

        self.line(c, 509);
        for (i, (title, page)) in [
            ("Waystone", Page::Stone),
            ("Stash regex", Page::Regex),
            ("Character", Page::Gear),
            ("Abyss", Page::Abyss),
        ]
        .into_iter()
        .enumerate()
        {
            self.btn(
                c,
                (18 + 114 * i as i32, 519, 110, 36),
                title,
                false,
                Act::Page(page),
            );
        }

        let (title, prompt) = if self.profile.review.is_some() {
            ("Update your build", "Copy a fresh PoB2 export code first.")
        } else if !self.profile.link.is_empty() {
            (
                "Profile link saved",
                "Copy the PoB2 code to load your build.",
            )
        } else {
            ("Import your build", "Copy a code from PoB2 or poe.ninja.")
        };
        c.image("row1", (19, 562, 450, 46));
        c.text(title, (31, 564, 268, 21), 14, GOLD, 4);
        c.text(prompt, (31, 585, 268, 20), 12, FG, 0);
        self.btn(c, (309, 567, 155, 36), "Import PoB2", true, Act::Import);
    }
}
fn sample_stone() -> stone::Stone {
    use std::sync::LazyLock;
    static S: LazyLock<stone::Stone> = LazyLock::new(|| {
        let fixtures: serde_json::Value =
            serde_json::from_str(include_str!("../data/stone/fixtures.json")).unwrap();
        stone::parse(fixtures[0]["text"].as_str().unwrap()).unwrap()
    });
    S.clone()
}
const BOW:&str="Item Class: Bows\nRarity: Rare\nOblivion Strike\nRider Bow\n--------\nPhysical Damage: 36-61\nElemental Damage: 27-36 (fire), 9-13 (cold), 5-82 (lightning)\nCritical Hit Chance: 5.00%\nAttacks per Second: 1.20\n--------\nItem Level: 80\n--------\nAdds 5(1-5) to 82(62-89) Lightning Damage";
const RARE:&str="Item Class: Amulets\nRarity: Rare\nVortex Scarab\nJade Amulet\n--------\nItem Level: 82\n--------\n+32 to Spirit\n+46 to maximum Life\n+24% to Lightning Resistance";

pub fn render(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    let mut app = App::new(true);
    app.last = Some(sample_stone());

    app.weapon = weapon::parse(BOW);
    app.item = trade::parse(RARE).ok();
    app.set_candidate(RARE);
    app.act(Act::Use);
    app.avoid = vec![0, 8];
    app.pct = 80;
    app.profile.stats = [2600, 450, 12000, 75, 72, 75, 30, 0, 0, 0];

    app.change(Page::Gear);
    app.locked = true;
    let mut empty = Canvas::new(488, 658, 1.).unwrap();
    app.render(&mut empty);
    empty.save(&path.join("Import.png"));
    if let Ok(code) = std::fs::read_to_string(path.join("test.xml")) {
        if app.import(&code).is_ok() && app.profile.review.is_some() {
            // Keep documentation fixtures deterministic between builds.
            app.profile.updated = "22 Mar 2026, 16:30".into();
        }
    }
    for page in [
        Page::Card,
        Page::Stone,
        Page::Regex,
        Page::Weapon,
        Page::Check,
        Page::Gear,
        Page::Damage,
        Page::Defence,
        Page::Tree,
        Page::Setup,
    ] {
        app.change(page);
        if page == Page::Gear && app.profile.review.is_none() {
            app.note = "Copy a build code, then choose Import PoB2.".into();
        }
        if page == Page::Check {
            app.weapon = None;
            app.preview_estimate();
        }
        let (w, h) = app.size();
        let mut c = Canvas::new(w, h, 1.).unwrap();
        app.render(&mut c);
        c.save(&path.join(format!("{page:?}.png")));
    }
    app.check_item("Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+22% to Cold Resistance (implicit)\n--------\n+18% to Fire Resistance\n+11% to Chaos Resistance");
    app.act(Act::Page(Page::Swap));
    let mut swap = Canvas::new(488, 658, 1.).unwrap();
    app.render(&mut swap);
    swap.save(&path.join("Swap.png"));
    app.act(Act::PlanSlot);
    let first_item = app.inspect_text.clone();
    app.check_item("Item Class: Rings\nRarity: Rare\nEmber Knot\nRuby Ring\n--------\nItem Level: 82\n--------\n+25% to Fire Resistance (implicit)\n--------\n+16% to Lightning Resistance\n+14 to Dexterity");
    app.act(Act::Page(Page::Swap));
    app.act(Act::SwapSlot(1));
    app.act(Act::PlanSlot);
    app.render(&mut swap);
    swap.save(&path.join("Plan.png"));
    app.set_candidate(&first_item);
    let _ = app.craft.remember(&app.inspect_text);
    app.set_candidate("Item Class: Rings\nRarity: Rare\nWinter Coil\nSapphire Ring\n--------\nItem Level: 82\n--------\n+15% to all Elemental Resistances (implicit)\n--------\n+27% to Fire Resistance\n+28 to maximum Life\n--------\nCorrupted");
    app.change(Page::Craft);
    app.render(&mut swap);
    swap.save(&path.join("Corruption.png"));
    app.set_candidate("");
    app.abyss_search = "cooldown".into();
    app.change(Page::Abyss);
    app.render(&mut swap);
    swap.save(&path.join("Abyss.png"));
    app.value_preview(path);
    let mut mixed = App::new(true);
    mixed.item = trade::parse(RARE).ok();
    mixed.set_candidate(RARE);
    mixed.change(Page::Check);
    mixed.deal.set_rate(false, "8");
    mixed.deal.set_rate(true, "240");
    mixed.replace_prices(offers::parse("1 divine\n14 exalted\n2 chaos\n18 exalted"));
    mixed.render(&mut swap);
    swap.save(&path.join("Offers.png"));
    well::preview(path);
    app.preview_marks(path);
}
