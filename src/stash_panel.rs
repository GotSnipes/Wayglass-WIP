use super::*;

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
            self.band(c, 109, "CHOOSE THE OPEN PAGE", "Ctrl+Alt+V");
            label(
                c,
                "Keep the stash visible. Close tooltips and exit upgrade mode.",
                (21, 136, 446, 24),
                14,
                DUST,
                1,
            );
            let names = [
                "Abyss",
                "Breach · 12 + 12",
                "Expedition",
                "Basic Runes",
                "Kalguuran Runes",
                "Soul Cores",
                "Idols",
                "Ancient Augments",
                "Currency",
                "Delirium",
                "Custom 1",
                "Custom 2",
            ];
            for (pos, i) in [0, 1, 2, 9, 3, 4, 5, 6, 7, 8, 10, 11]
                .into_iter()
                .enumerate()
            {
                let x = 19 + 228 * (pos % 2) as i32;
                let y = 164 + 70 * (pos / 2) as i32;
                let b = (x, y, 222, 66);
                let a = Act::Stash(Cmd::Choose(i));
                let hot = self.hot == a;
                c.image(if hot { "cast-hover" } else { "cast-tab" }, b);
                c.vault_art(i, (x + 55, y + 4, 112, 37));
                label(
                    c,
                    names[i],
                    (x + 8, y + 39, 206, 22),
                    15,
                    if hot { GOLD } else { FG },
                    5,
                );
                self.actions.push((b, a));
            }
            label(
                c,
                "Custom pages remember fixed slots you teach with Ctrl+F.",
                (20, 585, 448, 24),
                14,
                DUST,
                1,
            );
            return;
        };
        for x in [26, 360] {
            c.image("rule", (x, 65, 102, 6));
        }
        c.vault_art(idx, (132, 30, 224, 74));
        let title = match idx {
            1 => "Breach · 12 + 12",
            3 => "Basic Runes",
            4 => "Kalguuran Runes",
            7 => "Ancient Augments",
            _ => self.stash.title(),
        };
        button(self, c, (19, 105, 107, 31), "‹  Pages", false, Cmd::Tabs);
        label(c, title, (129, 104, 230, 33), 18, GOLD, 5);
        button(self, c, (362, 105, 107, 31), "Rescan", true, Cmd::Scan);
        if self.stash.align || self.stash.learn {
            let align = self.stash.align;
            let second = self.stash.corner.is_some();
            let (title, hint, intro, action, shortcut, follow, note) = if align {
                (
                    "ALIGN STASH",
                    if second {
                        "Corner 2 of 2"
                    } else {
                        "Corner 1 of 2"
                    },
                    "Use the inner square containing the slots.",
                    if second {
                        "Point to the bottom-right corner"
                    } else {
                        "Point to the top-left corner"
                    },
                    "Press Ctrl+Alt+V to mark this corner.",
                    "Leave out the tab names and search bar.",
                    if self.stash.learn_after_align || self.stash.slots.is_empty() {
                        "Use Ctrl+F once per fixed stack when prompted."
                    } else {
                        "Realign if you resize the game window."
                    }
                    .to_owned(),
                )
            } else {
                (
                    "LEARN SLOTS",
                    "Fixed positions",
                    "Keep the selected stash page open.",
                    "Point to the centre of a stack",
                    "Press Ctrl+F to save the item and position.",
                    "Repeat for each new or changed slot.",
                    format!(
                        "{} slots mapped   ·   Counts last for this session",
                        self.stash.slots.len()
                    ),
                )
            };
            self.band(c, 151, title, hint);
            label(c, intro, (27, 197, 434, 32), 16, FG, 1);
            c.image("row1", (19, 247, 450, 80));
            label(c, action, (29, 252, 430, 36), 18, GOLD, 5);
            label(c, shortcut, (29, 287, 430, 32), 15, FG, 1);
            label(c, follow, (24, 349, 440, 30), 15, FG, 1);
            let next = if !align {
                "Move off the stash and choose Done to price it."
            } else if self.stash.learn_after_align || self.stash.slots.is_empty() {
                "After both corners, mark the fixed slots."
            } else {
                "The scan starts after both corners are set."
            };
            label(c, next, (24, 387, 440, 30), 15, FG, 1);
            self.line(c, 449);
            label(c, &note, (21, 460, 446, 32), 14, DUST, 1);
            button(
                self,
                c,
                (135, 519, 218, 39),
                if align { "Cancel alignment" } else { "Done" },
                true,
                if align { Cmd::Align } else { Cmd::Learn },
            );
            return;
        }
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
        self.band(c, 145, "PAGE SUBTOTAL", period);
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
                    "Use the 12 + 12 Catalyst layout only.",
                    "For other layouts use a Custom page.",
                ]
            } else {
                [
                    "Check the selected page and keep the stash clear.",
                    "Align sets the square. Learn assigns fixed slots.",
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
        for (j, (title, cmd)) in [
            ("Align", Cmd::Align),
            ("Learn", Cmd::Learn),
            (
                if self.stash.confirm {
                    "Reset again"
                } else {
                    "Reset"
                },
                Cmd::Reset,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            button(
                self,
                c,
                (19 + j as i32 * 114, 568, 109, 36),
                title,
                cmd == Cmd::Reset && self.stash.confirm,
                cmd,
            );
        }
        self.btn(
            c,
            (361, 568, 108, 36),
            "Exchange",
            false,
            Act::Page(Page::Value),
        );
    }
}
