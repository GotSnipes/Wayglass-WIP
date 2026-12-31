use super::*;

// Names follow the stash selector. The second line identifies the contents
// even when the optional local item artwork is unavailable.
fn category(i: usize) -> (&'static str, &'static str, &'static str) {
    match TABS[i] {
        "Abyss" => ("Abyss", "Bones and omens", "abyss.png"),
        "Catalysts" => ("Breach", "Catalysts and splinters", "breach.png"),
        "Expedition" => ("Expedition", "Verisium and alloys", "expedition.png"),
        "Runes" => ("Basic Runes", "Lesser to Greater", "runes.png"),
        "Kalguuran" => ("Kalguuran Runes", "Warding and Ancient", "kalguuran.png"),
        "Soul Cores" => ("Soul Cores", "Vaal socketables", "cores.png"),
        "Idols" => ("Idols", "Animal idols", "idols.png"),
        "Ancient" => ("Ancient Augments", "Gazes and theses", "ancient.png"),
        "Currency" => ("Currency", "Crafting orbs", "currency.png"),
        "Delirium" => ("Delirium", "Liquid emotions", "delirium.png"),
        "Essences" => ("Essences", "Lesser to Perfect", "essences.png"),
        "Ritual" => ("Ritual", "Omens and offerings", "ritual.png"),
        _ => unreachable!(),
    }
}

fn label(c: &mut Canvas, t: &str, b: Box4, n: i32, col: u32, style: u32) {
    let size = (11..=n)
        .rev()
        .find(|&k| c.fits(t, b, k, style))
        .unwrap_or(11);
    c.text(t, b, size, col, style);
}
fn button(app: &mut App, c: &mut Canvas, b: Box4, t: &str, on: bool, cmd: Cmd) {
    app.btn(c, b, t, on, Act::Stash(cmd))
}
impl App {
    pub(crate) fn stash_panel(&mut self, c: &mut Canvas) {
        let Some(idx) = self.stash.tab else {
            self.band(c, 109, "STASH PAGES", "Ctrl+Alt+V");
            label(
                c,
                "Select the page you have open in PoE2.",
                (21, 136, 446, 24),
                14,
                DUST,
                1,
            );

            for (pos, i) in [0, 1, 2, 9, 10, 11, 3, 4, 5, 6, 7, 8]
                .into_iter()
                .enumerate()
            {
                let x = 19 + 228 * (pos % 2) as i32;
                let y = 167 + 69 * (pos / 2) as i32;
                let b = (x, y, 222, 64);
                let a = Act::Stash(Cmd::Choose(i));
                let hot = self.hot == a;
                c.image(if hot { "cast-hover" } else { "cast-tab" }, b);
                let (title, subtitle, file) = category(i);
                let icon = c.local_icon("Stash", file, (x + 10, y + 8, 48, 48));
                let (left, width, style) = if icon {
                    (x + 65, 147, 4)
                } else {
                    (x + 10, 202, 5)
                };
                label(
                    c,
                    title,
                    (left, y + 9, width, 23),
                    16,
                    if hot { GOLD } else { FG },
                    style,
                );
                label(
                    c,
                    subtitle,
                    (left, y + 32, width, 21),
                    13,
                    if hot { FG } else { DUST },
                    style,
                );
                self.actions.push((b, a));
            }
            label(
                c,
                "Clear search filters, close tooltips and exit upgrade mode.",
                (20, 585, 448, 24),
                14,
                DUST,
                1,
            );
            return;
        };
        let (title, subtitle, file) = category(idx);
        let icon = c.local_icon("Stash", file, (210, 33, 68, 68));
        if icon {
            for x in [49, 301] {
                c.image("rule", (x, 65, 138, 6));
            }
        } else {
            label(c, title, (94, 41, 300, 44), 23, GOLD, 5);
            self.line(c, 93);
        }
        let setup = self.stash.in_setup();
        button(
            self,
            c,
            (19, 105, 107, 31),
            if setup { "‹  Back" } else { "‹  Pages" },
            false,
            if setup { Cmd::Back } else { Cmd::Tabs },
        );
        label(
            c,
            if icon { title } else { subtitle },
            (129, 104, 230, 33),
            if icon { 18 } else { 14 },
            if icon { GOLD } else { FG },
            5,
        );
        if let Some(picker) = self.stash.picker.as_ref() {
            let selected = picker.selection().is_some();
            picker.draw(c);
            self.band(c, 148, "SET SCAN AREA", "Local preview");
            label(
                c,
                "Drag a square around the stash grid in the picture below.",
                (19, 174, 450, 26),
                15,
                FG,
                1,
            );
            label(
                c,
                if selected {
                    "Check the outline. Drag again to change it."
                } else {
                    "Include all item slots. Leave out the tabs and search bar."
                },
                (19, 520, 450, 32),
                14,
                if selected { GOLD } else { FG },
                1,
            );
            button(
                self,
                c,
                (19, 572, 222, 36),
                "Refresh picture",
                false,
                Cmd::PickArea,
            );
            if selected {
                button(
                    self,
                    c,
                    (247, 572, 222, 36),
                    "Save and rescan",
                    true,
                    Cmd::SaveArea,
                );
            } else {
                c.image("cast-tab", (247, 572, 222, 36));
                label(c, "Select the grid first", (247, 572, 222, 36), 14, DUST, 1);
            }
            return;
        }
        if self.stash.learn {
            self.band(c, 151, "ASSIGN ITEMS", "Fixed slots only");
            label(
                c,
                "Use this if an item is missing or has the wrong name.",
                (21, 189, 446, 30),
                15,
                FG,
                1,
            );
            for (i, (step, description)) in [
                (
                    "1. Hover the item in PoE2",
                    "Point at the middle of the stack in your stash.",
                ),
                (
                    "2. Press Ctrl+F once",
                    "Wayglass remembers which item belongs in that slot.",
                ),
                (
                    "3. Repeat for other slots",
                    "Choose Done when the items match your stash.",
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = 239 + i as i32 * 85;
                c.image("row1", (19, y, 450, 77));
                label(c, step, (28, y + 7, 432, 30), 17, GOLD, 5);
                label(c, description, (28, y + 37, 432, 29), 14, FG, 1);
            }
            label(
                c,
                &format!(
                    "{} slots assigned   ·   Ctrl+F replaces copied text",
                    self.stash.slots.len()
                ),
                (19, 502, 450, 32),
                14,
                DUST,
                1,
            );
            button(self, c, (314, 572, 155, 36), "Done", true, Cmd::Done);
            return;
        }
        if self.stash.setup {
            self.band(c, 151, "FIX LAYOUT", "This page only");
            label(
                c,
                "Most pages only need Rescan. Use these options if it misses.",
                (21, 187, 446, 32),
                15,
                FG,
                1,
            );
            let configured = self.stash.grid.is_some();
            for (i, (name, desc, action)) in [
                (
                    "Set scan area",
                    "Draw a box on a picture of your stash to show where the slots are.",
                    Cmd::PickArea,
                ),
                (
                    "Assign items",
                    if configured {
                        "Use Ctrl+F on an item to add a slot or correct its name."
                    } else {
                        "Set the scan area first so Wayglass can locate each item."
                    },
                    Cmd::Assign,
                ),
                (
                    if self.stash.confirm {
                        "Confirm reset"
                    } else {
                        "Reset this page"
                    },
                    "Forget this page’s saved area and item positions.",
                    Cmd::Reset,
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = 233 + i as i32 * 101;
                let b = (111, y, 266, 38);
                if *action == Cmd::Assign && !configured {
                    c.image("cast-tab", b);
                    label(c, name, b, 15, DUST, 5);
                } else {
                    button(
                        self,
                        c,
                        b,
                        name,
                        *action == Cmd::Reset && self.stash.confirm,
                        *action,
                    );
                }
                label(c, desc, (20, y + 42, 448, 30), 14, FG, 1);
                self.line(c, y + 84);
            }
            button(
                self,
                c,
                (19, 572, 176, 36),
                "‹  Back to results",
                false,
                Cmd::Back,
            );
            return;
        }
        button(self, c, (362, 105, 107, 31), "Rescan", true, Cmd::Scan);
        let busy = self.stash.busy();
        let editing = self.editor.is_some();
        let report = self
            .stash
            .report
            .as_ref()
            .filter(|_| !editing && self.stash.stamp == hour());
        let ready = report.is_some();
        let priced = report.map_or(0, |r| r.values.iter().flatten().count());
        let counts = self
            .stash
            .slots
            .iter()
            .filter(|s| s.count.is_some())
            .count();
        let shown = self.stash.ordered();
        let from = self.scroll.min(shown.len().saturating_sub(ROWS));
        let basis = report.map_or([None; 3], |r| r.basis);
        let amounts = report
            .and_then(|r| r.total)
            .map_or([None; 3], |t| stash_market::amounts(t, basis));
        let best = stash_market::preferred(amounts);
        let period = report.map_or_else(|| self.profile.league.as_str(), |r| r.period.as_str());
        self.band(
            c,
            145,
            if self.stash.stale || self.stash.capture.is_some() || self.stash.scan.is_some() {
                "LAST SUBTOTAL"
            } else {
                "PAGE SUBTOTAL"
            },
            period,
        );
        c.image("row0", (19, 171, 450, 64));
        for (j, currency) in ["Exalted", "Chaos", "Divine"].iter().enumerate() {
            let x = 20 + 150 * j as i32;
            if j > 0 {
                c.fill((x, 180, 1, 46), LINE);
            }
            let emph = j == best && amounts[j].is_some();
            label(
                c,
                currency,
                (x + 5, 173, 139, 22),
                13,
                if emph { GOLD } else { DUST },
                5,
            );
            let v = amounts[j].map(value::number).unwrap_or_else(|| "—".into());
            label(
                c,
                &v,
                (x + 6, 193, 138, 36),
                if emph { 23 } else { 19 },
                if emph { GOLD } else { FG },
                5,
            );
        }
        let review = self.stash.slots.iter().filter(|s| s.suspect).count();
        let status = if editing {
            "Press Enter to update the subtotal.".into()
        } else if self.stash.capture.is_some() || self.stash.scan.is_some() {
            "Reading visible stack counts…".into()
        } else if self.stash.pricing.is_some() {
            format!("Pricing {counts} stacks   ·   Hourly exchange")
        } else if !self.stash.info.is_empty() {
            self.stash.info.clone()
        } else if ready {
            let mut summary = format!("{priced} priced");
            if counts > priced {
                summary.push_str(&format!("   ·   {} unpriced", counts - priced));
            }
            if review > 0 {
                summary.push_str(&format!("   ·   {review} to check"));
            }
            if counts == priced && review == 0 {
                summary = format!(
                    "{priced} priced   ·   {} slots mapped",
                    self.stash.slots.len()
                );
            }
            summary
        } else if counts > 0 {
            "Select Rates to price these stacks.".into()
        } else {
            "Rescan the visible page or enter counts in All slots.".into()
        };
        label(
            c,
            &status,
            (22, 237, 444, 29),
            14,
            if !editing && !busy && (priced < counts || review > 0 || !self.stash.info.is_empty()) {
                AMBER
            } else {
                FG
            },
            1,
        );
        c.image("frieze", (19, 269, 450, 23));
        for (t, b, sty) in [
            ("ITEM", (45, 269, 205, 23), 4),
            ("QTY", (260, 269, 74, 23), 5),
            ("STACK VALUE", (336, 269, 108, 23), 6),
        ] {
            c.text(t, b, 12, GOLD, sty)
        }
        for (j, &key) in shown.iter().skip(from).take(ROWS).enumerate() {
            let y = 295 + 36 * j as i32;
            let s = &self.stash.slots[key];
            let amount = if ready { self.stash.ex(key) } else { None };
            c.image(if j % 2 == 0 { "row1" } else { "row0" }, (19, y, 450, 35));
            label(
                c,
                &s.name,
                (29, y, 223, 35),
                14,
                if s.edited { GOLD } else { FG },
                0,
            );
            let price = amount
                .map(|v| stash_market::display(v, basis))
                .unwrap_or_else(|| {
                    if s.suspect {
                        "Check qty"
                    } else if s.count.is_some() && ready {
                        "No rate"
                    } else {
                        "—"
                    }
                    .into()
                });
            label(
                c,
                &price,
                (339, y, 118, 35),
                15,
                if s.suspect {
                    AMBER
                } else if amount.is_some() {
                    FG
                } else {
                    DUST
                },
                6,
            );
            if !busy || self.stash.pricing.is_some() {
                self.field(c, (260, y + 3, 74, 29), Field::Stack(key));
            } else {
                label(c, &self.stash.count_field(key), (260, y, 74, 35), 14, FG, 1);
            }
        }
        if shown.is_empty() && !busy {
            let lines = if idx == 1 {
                [
                    "Open Catalysts in your Breach tab.",
                    "Wombgifts cannot be valued by stack count.",
                ]
            } else {
                [
                    "Make sure this page matches the open tab in PoE2.",
                    "Move tooltips off the stacks, then click Rescan.",
                ]
            };
            for (i, t) in lines.iter().enumerate() {
                label(c, t, (25, 355 + 32 * i as i32, 438, 30), 15, FG, 1);
            }
        }
        self.line(c, 515);
        button(
            self,
            c,
            (20, 524, 111, 31),
            if self.stash.all {
                "Stacks"
            } else {
                "All slots"
            },
            self.stash.all,
            Cmd::All,
        );
        let pos = if shown.is_empty() {
            String::new()
        } else {
            format!(
                "Rows {}–{} / {}",
                from + 1,
                (from + ROWS).min(shown.len()),
                shown.len()
            )
        };
        label(c, &pos, (134, 524, 119, 31), 13, FG, 1);
        for (x, caption, delta, active) in [
            (256, "‹", -6, from > 0),
            (306, "›", 6, from + ROWS < shown.len()),
        ] {
            let b = (x, 524, 44, 31);
            if active {
                self.btn(c, b, "", false, Act::Scroll(delta));
            } else {
                c.image("row0", b);
            }
            c.text(caption, b, 20, if active { GOLD } else { LINE }, 5);
        }
        button(self, c, (356, 524, 112, 31), "Rates", false, Cmd::Reprice);
        button(self, c, (19, 572, 143, 36), "Fix layout", false, Cmd::Setup);
        button(
            self,
            c,
            (167, 572, 142, 36),
            "Paste image",
            false,
            Cmd::Paste,
        );
        self.btn(
            c,
            (314, 572, 155, 36),
            "Exchange",
            false,
            Act::Page(Page::Value),
        );
    }
}
