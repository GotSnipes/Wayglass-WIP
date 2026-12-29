use super::*;
impl App {
    pub(crate) fn using_reference(&self) -> bool {
        self.weapon_candidate && self.weapon_ref.is_some()
    }
    pub(super) fn roll_panel(&mut self, c: &mut Canvas, v: &swap::Comparison) {
        forge::bar(c, (19, 224, 450, 25));
        let first = if self.using_reference() {
            "Saved"
        } else {
            "Equipped"
        };
        for (label, x, w) in [
            ("Item stat", 49, 150),
            (first, 201, 85),
            ("New item", 286, 85),
            ("Change", 371, 76),
        ] {
            c.text(
                label,
                (x, 224, w, 25),
                13,
                GOLD,
                if x == 49 { 4 } else { 5 },
            );
        }
        let n = v.rolls.len();
        let start = self.scroll.min(n.saturating_sub(7));
        let pitch = match n {
            0..=4 => 50,
            5 => 46,
            6 => 39,
            _ => 34,
        };
        let mut detail = None;
        for (i, r) in v.rolls.iter().skip(start).take(7).enumerate() {
            let y = 251 + pitch * i as i32;
            let hover = hit((19, y, 450, pitch), self.hover);
            forge::row(c, (19, y, 450, pitch - 1), i);
            if hover {
                c.fill((19, y, 3, pitch - 1), GOLD);
                detail = Some(r.full.as_str());
            }
            let area = (30, y, 166, pitch - 1);
            let single = c.fits(&r.name, area, 13, 4);
            let style = if single { 4 } else { 20 };
            let size = fitted(c, &r.name, area, if single { 14 } else { 13 }, style);
            c.text(&r.name, area, size, if hover { GOLD } else { FG }, style);
            let color = match r.delta.as_str() {
                "New" => SAGE,
                "Lost" => CLAY,
                "Check" => BRONZE,
                s if s.starts_with('+') && !s.contains('-') => SAGE,
                s if s.starts_with('-') && !s.contains('+') => CLAY,
                _ => DUST,
            };
            for (value, x, width, ink) in [
                (&r.old, 201, 85, DUST),
                (&r.new, 286, 85, FG),
                (&r.delta, 371, 96, color),
            ] {
                c.fill((x, y + 6, 1, pitch - 13), LINE);
                let area = (x + 3, y, width - 6, pitch - 1);
                let size = fitted(c, value, area, if x == 371 { 16 } else { 14 }, 5);
                c.text(value, area, size, ink, 5)
            }
        }
        if n == 0 {
            c.text("No matching numeric rolls", (30, 311, 428, 40), 18, GOLD, 5);
            c.text(
                "Check the item text or import a more complete build.",
                (29, 354, 430, 36),
                14,
                DUST,
                1,
            );
        }
        if start > 0 {
            self.btn(c, (19, 492, 74, 29), "‹ Prev", false, Act::Scroll(-7));
        }
        if start + 7 < n {
            self.btn(c, (395, 492, 74, 29), "Next ›", false, Act::Scroll(7));
        }
        if n > 7 {
            c.text(
                format!(
                    "{}–{} of {}   ·   Scroll for more",
                    start + 1,
                    (start + 7).min(n),
                    n
                ),
                (95, 492, 298, 29),
                13,
                DUST,
                1,
            );
        } else {
            self.line(c, 492);
            let msg = if v.rolls.iter().any(|s| s.delta.contains('/')) {
                "Range change   ·   minimum / maximum"
            } else {
                "Item rolls   ·   Hover a row for its full label"
            };
            c.text(msg, (24, 496, 440, 25), 13, DUST, 1);
        }
        let mut losses = vec![];
        for (i, ty) in swap::ELEMENTS.iter().enumerate() {
            if v.delta[i] < 0 && !v.partial[i] {
                losses.push(format!("{}% {ty}", v.delta[i]));
            }
        }
        let warning = if v.preview_only {
            "Different weapon type. Preview only. Check both hands in PoB2.".into()
        } else if v.notes.iter().any(|s| s.contains("unusable")) {
            "The game marks this item unusable.".into()
        } else if !losses.is_empty() {
            format!("Resistance rolls   ·   {}", losses.join("   "))
        } else if v.partial.contains(&true) {
            "Check uncertain resistances before swapping.".into()
        } else if self.using_reference() {
            "Saved weapon only   ·   Clear ref. to use equipped gear".into()
        } else if self.weapon_candidate {
            "Missing weapon stats? Set a reference from an equipped item.".into()
        } else {
            "Only reported rolls are compared. A dash means unavailable.".into()
        };
        let label = detail.unwrap_or(&warning);
        let area = (23, 523, 442, 42);
        let size = fitted(c, label, area, 13, 17);
        c.text(
            label,
            area,
            size,
            if detail.is_some() { FG } else { GOLD },
            17,
        );
    }
}
