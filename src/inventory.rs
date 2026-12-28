//! Client-relative centres for the desktop mouse-and-keyboard equipment panel.
//! Measurements use a 1080-high reference anchored to the right edge.
//! The standard layout is checked against a public GGG 1.0 Active Pause
//! frame (1280 by 720) and the Mobalytics equipment diagram. Optional third
//! ring and expanded charm positions are inferred from the surrounding slots.
//! Controller menus use a different layout. See MECHANICS.md.

type Slot = (&'static str, i32, i32);

const EQUIPMENT: [Slot; 11] = [
    ("Weapon 1", 539, 228),
    ("Weapon 2", 127, 228),
    ("Helmet", 333, 163),
    ("Body Armour", 333, 307),
    ("Amulet", 229, 241),
    ("Ring 1", 436, 307),
    ("Ring 2", 229, 307),
    ("Ring 3", 436, 241),
    ("Gloves", 463, 399),
    ("Boots", 203, 399),
    ("Belt", 333, 426),
];

pub fn slots(w: i32, h: i32) -> Vec<Slot> {
    layout(w, h, false)
}

pub fn slots_with_charms(w: i32, h: i32, four: bool) -> Vec<Slot> {
    if four {
        layout(w, h, true)
    } else {
        slots(w, h)
    }
}

fn layout(w: i32, h: i32, expanded: bool) -> Vec<Slot> {
    if w <= 0 || h <= 0 {
        return Vec::new();
    }
    let scale = h as f64 / 1080.;
    let mut layout = Vec::with_capacity(19);
    let mut put = |name: &'static str, right: i32, top: i32| {
        let x = w - (right as f64 * scale).round() as i32;
        let y = (top as f64 * scale).round() as i32;
        if x >= 0 && y >= 0 && x < w && y < h {
            layout.push((name, x, y));
        }
    };
    for (name, x, y) in EQUIPMENT {
        put(name, x, y);
    }
    put("Flask 1", 463, 515);
    put("Flask 2", 203, 515);
    let row = if expanded { 489 } else { 515 };
    put("Charm 1", 385, row);
    put("Charm 2", 333, row);
    put("Charm 3", 281, row);
    if expanded {
        put("Charm 4", 385, 541);
        put("Charm 5", 333, 541);
        put("Charm 6", 281, 541);
    }
    layout
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(slots: &[Slot], label: &str) -> (i32, i32) {
        let (_, x, y) = slots.iter().find(|v| v.0 == label).unwrap();
        (*x, *y)
    }
    #[test]
    fn desktop_inventory_reference_points() {
        // Independently read centres in the 1.0 trailer. The left weapon is
        // mostly obscured by a tooltip so its position is tested separately.
        let desktop = slots(1280, 720);
        for (name, x, y) in [
            ("Helmet", 1058, 109),
            ("Weapon 2", 1195, 152),
            ("Ring 1", 990, 205),
            ("Ring 2", 1127, 205),
            ("Body Armour", 1058, 205),
            ("Amulet", 1127, 161),
            ("Boots", 1145, 266),
            ("Gloves", 972, 266),
            ("Belt", 1058, 284),
            ("Flask 1", 971, 344),
            ("Flask 2", 1145, 344),
            ("Charm 1", 1023, 343),
            ("Charm 2", 1058, 343),
            ("Charm 3", 1093, 343),
        ] {
            let (a, b) = at(&desktop, name);
            assert!(
                (a - x).abs() <= 2 && (b - y).abs() <= 2,
                "{name} at {a},{b}"
            );
        }
        let wide = slots(1920, 1080);
        assert_eq!(at(&wide, "Weapon 1"), (1381, 228));
        assert_eq!(at(&wide, "Body Armour"), (1587, 307));
        assert_eq!(at(&wide, "Gloves"), (1457, 399));
    }
    #[test]
    fn right_anchor_scale_and_optional_slots() {
        for expanded in [false, true] {
            let baseline = slots_with_charms(1920, 1080, expanded);
            assert_eq!(baseline.len(), if expanded { 19 } else { 16 });
            for (w, h) in [
                (1024, 768),
                (1280, 720),
                (1920, 1080),
                (2560, 1080),
                (3440, 1440),
                (3840, 2160),
            ] {
                let scaled = slots_with_charms(w, h, expanded);
                assert_eq!(scaled.len(), baseline.len());
                for (i, (name, x, y)) in scaled.iter().copied().enumerate() {
                    assert!((0..w).contains(&x) && (0..h).contains(&y));
                    let (u, v) = at(&baseline, name);
                    assert!(((w - x) * 1080 - (1920 - u) * h).abs() <= 540);
                    assert!((y * 1080 - v * h).abs() <= 540);
                    for (other, rx, ry) in scaled.iter().copied().skip(i + 1) {
                        assert_ne!(name, other);
                        assert_ne!((x, y), (rx, ry));
                    }
                }
            }
        }
        assert!(slots(0, 1080).is_empty());
        assert!(slots(1920, -1).is_empty());
    }
}
