//! Character damage as exported. Weapon-only tooltip arithmetic lives in weapon.rs.
use super::*;
use character::{fitted_name, forge};
use pob::Snapshot;

const VISIBLE: usize = 4;

fn value(n: f64) -> String {
    if n < 0.1 {
        "<0.1".into()
    } else if n < 100. {
        format!("{n:.1}")
    } else {
        character::number(n.round() as i64)
    }
}

fn amount(c: &mut Canvas, n: f64, area: Box4, size: i32, ink: u32) {
    let exact = value(n);
    if let Some(sz) = (12..=size).rev().find(|&sz| c.fits(&exact, area, sz, 6)) {
        c.text(exact, area, sz, ink, 6);
    } else {
        let (scale, unit) = [(1e12, "T"), (1e9, "B"), (1e6, "M"), (1e3, "K")]
            .into_iter()
            .find(|&(limit, _)| n >= limit)
            .unwrap_or((1., ""));
        let short = format!("{:.2}{unit}", n / scale);
        let sz = (10..=size)
            .rev()
            .find(|&sz| c.fits(&short, area, sz, 6))
            .unwrap_or(10);
        c.text(short, area, sz, ink, 6);
    }
}
fn metrics(p: &Snapshot) -> Vec<(&'static str, f64)> {
    [
        ("Full DPS", p.full_dps),
        ("Combined DPS", p.combined_dps),
        ("Hit DPS", p.total_dps),
        ("Damage over time / s", p.dot_dps),
        ("Average hit", p.average_hit),
        ("Damage per use", p.combined_avg),
        ("Minion DPS", p.minion_dps),
    ]
    .into_iter()
    .filter_map(|(label, n)| Some((label, n?)))
    .collect()
}

fn fit(c: &mut Canvas, text: &str, area: Box4, size: i32, ink: u32, style: u32) {
    let (label, sz) = fitted_name(c, text, area, size, style);
    c.text(label, area, sz, ink, style);
}

impl App {
    pub(super) fn damage_limit(&self) -> usize {
        self.profile
            .review
            .as_ref()
            .map_or(0, |r| r.pob.skills.len().saturating_sub(VISIBLE))
    }

    pub(super) fn damage_panel(&mut self, c: &mut Canvas) {
        let fallback = Snapshot::default();
        let p = self.profile.review.as_ref().map_or(&fallback, |r| &r.pob);
        let rows = metrics(p);
        if rows.is_empty() && p.skills.is_empty() {
            forge::band(c, 153, "BUILD DAMAGE", "Path of Building 2");
            forge::plate(c, (20, 185, 448, 119), 1);
            c.text("No damage values saved", (34, 202, 420, 32), 20, GOLD, 5);
            c.text(
                "Import a fresh PoB2 export with calculated stats.",
                (33, 244, 422, 32),
                15,
                FG,
                1,
            );
            for (i, (label, help)) in [
                (
                    "Select your main skill in PoB2",
                    "Check the enemy and combat settings before exporting.",
                ),
                (
                    "Include skills in Full DPS",
                    "Choose which skills should contribute to the total.",
                ),
                (
                    "Copy the build code",
                    "Select Import PoB2 below to refresh all character tabs.",
                ),
            ]
            .iter()
            .enumerate()
            {
                let y = 317 + i as i32 * 75;
                forge::row(c, (20, y, 448, 73), i);
                fit(c, label, (36, y + 8, 416, 25), 16, GOLD, 4);
                fit(c, help, (36, y + 34, 416, 25), 14, FG, 0);
            }
            return;
        }
        forge::band(c, 149, "POB2 CALCULATIONS", "Imported build");
        forge::plate(c, (20, 178, 448, 76), 2);
        let tail = if let Some(&(name, n)) = rows.first() {
            let scope = match name {
                "Full DPS" => "Skills included in Full DPS",
                "Minion DPS" => "Selected minion",
                _ => "Selected skill",
            };
            fit(c, name, (37, 187, 195, 28), 18, GOLD, 4);
            fit(c, scope, (37, 214, 196, 24), 13, DUST, 0);
            amount(c, n, (235, 188, 211, 53), 28, FG);
            &rows[1..]
        } else {
            c.text("Individual skills only", (36, 186, 416, 30), 19, GOLD, 5);
            c.text(
                "This export has no combined total.",
                (36, 215, 416, 24),
                14,
                FG,
                1,
            );
            &rows[..]
        };
        for (i, (label, n)) in tail.iter().enumerate() {
            let x = 20 + (i % 2) as i32 * 225;
            let y = 258 + (i / 2) as i32 * 32;
            forge::row(c, (x, y, 223, 31), i / 2 + i % 2);
            fit(c, label, (x + 10, y, 125, 31), 13, DUST, 0);
            amount(c, *n, (x + 137, y, 76, 31), 14, FG);
        }
        let top = 261 + tail.len().div_ceil(2) as i32 * 32;
        let offset = self.scroll.min(self.damage_limit());
        let count = p.skills.len();
        let info = if count == 0 {
            "PoB2 settings".to_string()
        } else if count > VISIBLE {
            format!("{}–{} of {count}   ·   DPS", offset + 1, offset + VISIBLE)
        } else {
            "DPS".to_owned()
        };
        if count == 0 {
            forge::band(c, top + 6, "SKILL BREAKDOWN", &info);
            forge::plate(c, (20, top + 37, 448, 107), 0);
            fit(
                c,
                "No Full DPS breakdown in this export",
                (32, top + 46, 424, 27),
                15,
                FG,
                5,
            );
            fit(
                c,
                "For a breakdown, choose skills to include in Full DPS",
                (31, top + 77, 426, 22),
                13,
                DUST,
                1,
            );
            fit(
                c,
                "in Path of Building 2, then import the new code.",
                (31, top + 98, 426, 22),
                13,
                DUST,
                1,
            );
        } else {
            forge::band(
                c,
                top,
                if count >= 12 {
                    "TOP CONTRIBUTIONS"
                } else {
                    "FULL DPS BREAKDOWN"
                },
                &info,
            );
            let bottom = if count > VISIBLE { 512 } else { 497 };
            let height = ((bottom - top - 27) / VISIBLE as i32).min(40);
            for (i, (name, n)) in p.skills.iter().skip(offset).take(VISIBLE).enumerate() {
                let y = top + 27 + (i as i32) * height;
                forge::row(c, (20, y, 448, height - 1), i);
                fit(c, name, (33, y, 292, height - 1), 15, FG, 0);
                amount(c, *n, (330, y, 124, height - 1), 15, GOLD);
            }
        }
        if count > VISIBLE {
            self.btn(c, (21, 519, 42, 32), "‹", false, Act::Scroll(-1));
            self.btn(c, (425, 519, 42, 32), "›", false, Act::Scroll(1));
            fit(
                c,
                "Gear plans do not change imported DPS.",
                (68, 517, 352, 35),
                13,
                DUST,
                1,
            );
        } else {
            self.line(c, 503);
            fit(
                c,
                "Damage uses the combat settings saved in PoB2.",
                (23, 510, 442, 24),
                14,
                FG,
                1,
            );
            fit(
                c,
                "Planned swaps and hovered weapons do not change it.",
                (23, 534, 442, 23),
                13,
                DUST,
                1,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn totals_stay_separate_and_units_survive_sparse_exports() {
        let mut p = Snapshot {
            minion_dps: Some(123.),
            combined_avg: Some(38.5),
            ..Default::default()
        };
        assert_eq!(
            metrics(&p),
            vec![("Damage per use", 38.5), ("Minion DPS", 123.)]
        );
        p.combined_dps = Some(1200.);
        p.full_dps = Some(5000.);
        p.skills.push(("Cast".into(), 3999.));
        assert_eq!(metrics(&p)[0], ("Full DPS", 5000.));
        assert_eq!(value(1234567.8), "1,234,568");
        assert_eq!(value(0.017), "<0.1");
    }
    #[test]
    fn build_damage_returns_to_the_same_weapon_only() {
        let mut a = App::new(true);
        a.profile.review = Some(passives::Review::default());
        a.check_item("Item Class: Bows\nRarity: Rare\nBright Arc\nShortbow\n--------\nPhysical Damage: 22-40\nAttacks per Second: 1.20\n--------\nItem Level: 45");
        a.change(Page::Weapon);
        let mut c = Canvas::new(488, 658, 1.).unwrap();
        a.render(&mut c);
        assert!(a
            .actions
            .iter()
            .any(|(_, act)| *act == Act::Page(Page::Damage)));
        a.act(Act::Page(Page::Damage));
        assert!(a.locked);
        for page in [Page::Damage, Page::Defence, Page::Gear] {
            a.act(Act::Page(page));
            a.render(&mut c);
            assert!(a
                .actions
                .iter()
                .any(|(_, act)| *act == Act::Page(Page::Weapon)));
        }
        a.act(Act::Page(Page::Weapon));
        assert_eq!(a.page, Page::Weapon);
        a.act(Act::Page(Page::Damage));
        a.set_candidate("");
        a.render(&mut c);
        assert!(!a
            .actions
            .iter()
            .any(|(_, act)| *act == Act::Page(Page::Weapon)));
    }

    #[test]
    fn damage_actions_long_skills_and_empty_reports_at_multiple_scales() {
        let mut app = App::new(true);
        app.change(Page::Damage);
        let mut r = passives::Review {
            title: "Level 100 · Blood Mage".into(),
            ..Default::default()
        };
        let multi = Snapshot {
            full_dps: Some(1e12),
            combined_dps: Some(1e12),
            total_dps: Some(84_567.),
            average_hit: Some(90_000.),
            combined_avg: Some(1e10),
            dot_dps: Some(40_000.),
            minion_dps: Some(123.),
            skills: (1..=12)
                .map(|i| (format!("{i} · {} end", "Very long skill ".repeat(5)), 1e12))
                .collect(),
            ..Default::default()
        };
        let mut four = multi.clone();
        four.skills.truncate(4);
        app.profile.updated = "22 Mar 2026, 16:30".into();
        for (name, p) in [
            (
                "Sparse",
                Snapshot {
                    combined_dps: Some(158_420.),
                    total_dps: Some(150_000.),
                    dot_dps: Some(8420.),
                    ..Default::default()
                },
            ),
            ("Full", multi),
            ("Four", four),
            ("Empty", Snapshot::default()),
        ] {
            r.pob = p;
            app.profile.review = Some(r.clone());
            app.act(Act::Scroll(1000));
            assert_eq!(app.scroll, if name == "Full" { 8 } else { 0 });
            for scale in [80, 100, 125, 150, 200] {
                let f = scale as f64 / 100.;
                let mut c = Canvas::new((488. * f) as i32, (658. * f) as i32, f).unwrap();
                app.render(&mut c);
                for target in [
                    Act::Page(Page::Gear),
                    Act::Page(Page::Damage),
                    Act::Page(Page::Plan),
                    Act::Page(Page::Defence),
                    Act::Open,
                    Act::Import,
                ] {
                    assert_eq!(app.actions.iter().filter(|(_, a)| *a == target).count(), 1);
                }
                if let Some(dir) = std::env::var_os("WAYGLASS_TEST_PREVIEWS") {
                    c.save(&PathBuf::from(dir).join(format!("Damage-{name}-{scale}.png")));
                }
            }
        }
    }
}
