//! Private Win32 paint tests. Never display or activate the window. All
//! pixel checks target our own memory DC, never the desktop or game.
use super::*;
use std::ptr::null;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS,
};

fn resources() -> (u32, u32) {
    unsafe {
        GdiFlush();
        (
            GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS),
            GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS),
        )
    }
}

fn check_fonts(scale: f64) {
    let mut c = Canvas::new((240. * scale) as i32, (64. * scale) as i32, scale).unwrap();
    for (label, style) in [("Ctrl+Alt+F8", 4), ("12,345   +36%   1.20", 8)] {
        let bounds = (2, 4, 236, 48);
        c.fill((0, 0, 240, 64), 0);
        assert!(c.fits(label, bounds, 15, style));
        assert!(!c.fits(label, (2, 4, 4, 48), 15, style));
        c.text(label, bounds, 15, FG, style);
        let mut ink = 0;
        for y in (0..c.h).step_by(2) {
            for x in (0..c.w).step_by(2) {
                let pixel = unsafe { GetPixel(c.dc, x, y) };
                assert_ne!(pixel, u32::MAX);
                ink += usize::from(pixel != 0);
            }
        }
        assert!(ink > 12, "no glyphs for {label} at {scale}");
    }
}

fn check_page(hwnd: HWND, page: Page, detail: bool, scale: f64) {
    let (width, height) = STATE.with_borrow_mut(|state| {
        let app = state.as_mut().unwrap();
        app.change(page);
        app.detail = detail.then_some(0);
        app.scale = scale;
        let (w, h) = app.size();
        let px = |v: i32| (v as f64 * scale).round() as i32;
        app.paint = Canvas::new(px(w), px(h), scale);
        app.visible = true;
        (px(w), px(h))
    });
    unsafe {
        assert_ne!(
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOACTIVATE | SWP_HIDEWINDOW | SWP_NOZORDER,
            ),
            0
        );
        let mut rect = RECT::default();
        assert_ne!(GetClientRect(hwnd, &mut rect), 0);
        assert_eq!((rect.right, rect.bottom), (width, height));
    }
    STATE.with_borrow_mut(|state| {
        let app = state.as_mut().unwrap();
        app.draw();
        let c = app.paint.as_ref().unwrap();
        let mut colors = std::collections::BTreeSet::new();
        for j in 0..18 {
            for i in 0..18 {
                let rgb = unsafe { GetPixel(c.dc, (2 * i + 1) * c.w / 36, (2 * j + 1) * c.h / 36) };
                assert_ne!(rgb, u32::MAX);
                colors.insert(rgb);
            }
        }
        assert!(
            colors.len() > 20,
            "blank backing surface for {page:?} at {scale}"
        );
    });
    // Release the RefCell borrow before the synchronous callback. Windows
    // may clip a hidden window's paint region completely.
    unsafe {
        assert_eq!(IsWindowVisible(hwnd), 0);
        assert_ne!(InvalidateRect(hwnd, null(), 0), 0);
        assert_eq!(SendMessageW(hwnd, WM_PAINT, 0, 0), 0);
        assert_eq!(GetUpdateRect(hwnd, null_mut(), 0), 0);
        assert_eq!(IsWindowVisible(hwnd), 0);
    }
}

#[test]
#[ignore = "Uses a private hidden window and process GDI counts. Run serially."]
fn private_dpi_paint_and_resource_lifetime() {
    // Set up in memory. Bypass show(), which positions a real panel relative
    // to the pointer, as well as the host, hotkeys, clipboard and HTTP.
    let mut app = App::new(true);
    let stone: serde_json::Value =
        serde_json::from_str(include_str!("../data/stone/fixtures.json")).unwrap();
    app.last = stone::parse(stone[0]["text"].as_str().unwrap());
    let sword = "Item Class: One Hand Swords\nRarity: Rare\nDusk Edge\nIron Sword\n--------\nPhysical Damage: 12-34\nAttacks per Second: 1.20\n--------\nItem Level: 20";
    app.weapon = weapon::parse(sword);
    app.item = Some(trade::parse(sword).unwrap());
    assert!(app.last.is_some() && app.weapon.is_some());

    STATE.with_borrow_mut(|slot| *slot = Some(app));
    event(Event::Ready);
    let hwnd = STATE.with_borrow(|state| state.as_ref().unwrap().hwnd);
    assert!(!hwnd.is_null());
    let mut steady = None;
    for scale in [1., 0.8, 1.25, 1.5, 2., 1.] {
        check_fonts(scale);
        for p in [
            Page::Card,
            Page::Stone,
            Page::Check,
            Page::Weapon,
            Page::Gear,
            Page::Defence,
            Page::Tree,
            Page::Inspect,
            Page::Regex,
            Page::Setup,
        ] {
            check_page(hwnd, p, false, scale);
        }
        check_page(hwnd, Page::Check, true, scale);
        STATE.with_borrow_mut(|slot| slot.as_mut().unwrap().paint = None);
        let current = resources();
        let base = steady.get_or_insert(current);
        assert!(current.0 <= base.0 + 2 && current.1 <= base.1 + 2,
            "objects retained after dropping page surfaces at {scale}: {current:?}, initially {base:?}");
    }
    event(Event::Exit);
    STATE.with_borrow_mut(|slot| *slot = None);
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}
