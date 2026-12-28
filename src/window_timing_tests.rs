//! Deterministic checks for Ctrl+D panel placement and dismissal. No HWND or input.
use super::{in_reading_margin, should_dismiss};
use std::time::Duration;
use windows_sys::Win32::Foundation::{POINT, RECT};

#[test]
fn unpinned_dismissal_starts_at_the_exact_away_deadline() {
    for (card, entered, millis) in [
        (true, false, 3_000),
        (true, true, 3_000),
        (false, true, 2_500),
    ] {
        let deadline = Duration::from_millis(millis);
        let tick = Duration::from_nanos(1);
        for away in [Duration::ZERO, deadline - tick, deadline, deadline + tick] {
            assert_eq!(
                should_dismiss(false, card, entered, away),
                away >= deadline,
                "card={card}, entered={entered}, away={away:?}"
            );
        }
    }
}

#[test]
fn untouched_price_panel_has_no_away_deadline() {
    for away in [
        Duration::from_millis(2_500),
        Duration::from_secs(12),
        Duration::from_secs(30),
        Duration::from_secs(86_400),
        Duration::MAX,
    ] {
        assert!(!should_dismiss(false, false, false, away));
    }
}

#[test]
fn one_second_of_pointer_jitter_after_entry_does_not_close_the_panel() {
    // Match the 40 ms polling cadence without sleeping or moving a real pointer.
    for ms in (0..=1_000).step_by(40) {
        assert!(!should_dismiss(
            false,
            false,
            true,
            Duration::from_millis(ms)
        ));
    }
}

#[test]
fn locked_compare_and_cards_never_expire_from_pointer_absence() {
    for card in [false, true] {
        for entered in [false, true] {
            for away in [
                Duration::ZERO,
                Duration::from_millis(2_500),
                Duration::from_secs(3),
                Duration::from_secs(12),
                Duration::from_secs(30),
                Duration::from_secs(86_400),
                Duration::MAX,
            ] {
                assert!(!should_dismiss(true, card, entered, away));
            }
        }
    }
}

#[test]
fn reading_margin_is_a_scaled_half_open_rectangle_in_screen_coordinates() {
    for (scale, margin) in [
        (0.4, 38),
        (0.5, 48),
        (0.75, 72),
        (0.8, 77),
        (1., 96),
        (1.25, 120),
        (1.5, 144),
        (1.75, 168),
        (2., 192),
        (3., 288),
        (4., 384),
    ] {
        for (x, y) in [(-2304, -1440), (-1728, 80), (-45, -41), (0, 0), (510, 320)] {
            let b = RECT {
                left: x,
                top: y,
                right: x + 488,
                bottom: y + 658,
            };
            let (left, top) = (b.left - margin, b.top - margin);
            let (right, bottom) = (b.right + margin, b.bottom + margin);
            // Include the corners to distinguish rectangular from radial padding.
            for px in [left - 1, left, b.left, b.right - 1, right - 1, right] {
                for py in [top - 1, top, b.top, b.bottom - 1, bottom - 1, bottom] {
                    assert_eq!(
                        in_reading_margin(POINT { x: px, y: py }, &b, scale),
                        (left..right).contains(&px) && (top..bottom).contains(&py),
                        "scale={scale}, origin=({x},{y}), pointer=({px},{py})"
                    );
                }
            }
        }
    }
}

#[test]
fn stationary_item_pointer_is_inside_the_margin_on_either_side_of_price_check() {
    // App::show places Price Check 12 logical pixels from the hovered item.
    // The pointer remains outside the actual client, so no enter event is needed.
    for scale in [0.4_f64, 0.8, 1., 1.25, 1.5, 1.75, 2., 4.] {
        let px = |logical: i32| (f64::from(logical) * scale).round() as i32;
        let item = POINT { x: -840, y: -230 };
        for left in [item.x + px(12), item.x - px(12) - px(488)] {
            let top = item.y - px(110);
            let b = RECT {
                left,
                top,
                right: left + px(488),
                bottom: top + px(658),
            };
            assert!(item.x < b.left || item.x >= b.right);
            assert!(in_reading_margin(item, &b, scale));
            for (distance, near) in [(40, true), (88, true), (104, false)] {
                let p = POINT {
                    x: if item.x < b.left {
                        b.left - px(distance)
                    } else {
                        b.right + px(distance)
                    },
                    y: item.y,
                };
                assert_eq!(in_reading_margin(p, &b, scale), near);
            }
        }
    }
}
