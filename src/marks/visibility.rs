//! Hidden marker windows only. Exercise the Win32 window and its real
//! color-key setting without capturing the display or showing any overlay.
use super::*;

fn check_colors(canvas: &Canvas, key: u32, tree: bool, level: u8) {
    let (w, h) = (canvas.w, canvas.h);
    let dst = Canvas::new(w, h, 1.).unwrap();
    for background in [0x170d09u32, 0xe2ebee] {
        dst.fill((0, 0, w, h), background);
        let bg = background.swap_bytes() >> 8;
        // Composite into a private memory bitmap using the same color key
        // Windows reports for the layered badge. No desktop DC is involved.
        unsafe {
            assert_ne!(
                GdiTransparentBlt(dst.dc, 0, 0, w, h, canvas.dc, 0, 0, w, h, key),
                0
            );
        }
        let (mut transparent, mut hue) = (0, 0);
        for y in 0..h {
            for x in 0..w {
                let source = unsafe { GetPixel(canvas.dc, x, y) };
                assert_ne!(source, u32::MAX);
                let actual = unsafe { GetPixel(dst.dc, x, y) };
                assert_eq!(actual, if source == key { bg } else { source });
                let corner = (x == 0 || x == w - 1) && (y == 0 || y == h - 1);
                let center = (x - w / 2).abs() < w / 6 && (y - h / 2).abs() < h / 6;
                if corner || (tree && level != 3 && center) {
                    assert_eq!(actual, bg, "opaque backing at {x},{y} on {w}x{h}");
                }
                if source == key {
                    transparent += 1;
                    continue;
                }
                // For equipment inspect the interior, excluding the common
                // bronze rim. COLORREF stores its red component first.
                if !tree && ((x - w / 2).abs() > w / 4 || (y - h / 2).abs() > h / 4) {
                    continue;
                }
                let [r, g, b, _] = actual.to_le_bytes().map(i32::from);
                let matches = match level {
                    4 => r > 180 && g >= 158 && b < 170 && r > g && g > b,
                    3 => b > 125 && b > g && g > r,
                    2 => r > 74 && r > 2 * g && r > 2 * b,
                    1 => r > 80 && g >= 40 && g > 2 * b && g * 2 >= r && g < r,
                    _ => g > 40 && b > 28 && g * 2 > r * 3,
                };
                hue += i32::from(matches);
            }
        }
        let area = w * h;
        assert!(transparent * 100 >= area * if tree { 48 } else { 8 });
        assert!(
            hue * 100 >= area * if tree && level != 3 { 3 } else { 1 },
            "missing marker color, tree={tree} level={level} size={w} pixels={hue}"
        );
    }
}

#[test]
#[ignore = "Creates hidden tool windows and checks their memory bitmaps"]
fn private_badge_geometry_and_transparency() {
    let mut app = App::new(true);
    app.init_window();
    assert!(!app.hwnd.is_null());
    assert_eq!(unsafe { IsWindowVisible(app.hwnd) }, 0);
    for tree in [true, false] {
        for level in 0..=if tree { 4 } else { 2 } {
            for scale in [0.7, 1., 1.25, 1.5, 2., 2.5] {
                let pos = Spot {
                    x: if tree { -416 } else { 337 },
                    y: if level == 0 { -230 } else { 291 },
                    level,
                    title: String::new(),
                    lines: Vec::new(),
                };
                let badge = Badge::create(app.hwnd, &pos, tree, scale, true).unwrap();
                let hwnd = badge.handle;
                let mut r = RECT::default();
                let mut key = 0;
                let mut alpha = 0;
                let mut flags = 0;
                unsafe {
                    assert_eq!(IsWindowVisible(hwnd), 0);
                    assert_eq!(GetWindow(hwnd, GW_OWNER), app.hwnd);
                    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                    assert_eq!(style & (WS_POPUP | WS_CHILD | WS_VISIBLE), WS_POPUP);
                    assert_eq!(GetAncestor(hwnd, GA_ROOT), hwnd);
                    assert_eq!(
                        SendMessageW(hwnd, WM_MOUSEACTIVATE, app.hwnd as usize, 0),
                        MA_NOACTIVATE as isize
                    );
                    assert_eq!(IsWindowVisible(app.hwnd), 0);
                    assert_ne!(GetWindowRect(hwnd, &mut r), 0);
                    assert_ne!(
                        GetLayeredWindowAttributes(hwnd, &mut key, &mut alpha, &mut flags),
                        0
                    );
                    assert_ne!(flags & LWA_COLORKEY, 0);
                    assert_eq!(key, KEY);
                    assert!(flags & LWA_ALPHA == 0 || alpha == 255);
                    assert_ne!(InvalidateRect(hwnd, null(), 0), 0);
                    assert_eq!(SendMessageW(hwnd, WM_PAINT, 0, 0), 0);
                    assert_eq!(GetUpdateRect(hwnd, null_mut(), 0), 0);
                    assert_eq!(IsWindowVisible(hwnd), 0);
                }
                let n = (if tree { 56. } else { 32. } * scale).round() as i32;
                assert_eq!((r.right - r.left, r.bottom - r.top), (n, n));
                assert_eq!((r.left + n / 2, r.top + n / 2), (pos.x, pos.y));
                assert_eq!((badge._canvas.w, badge._canvas.h), (n, n));
                check_colors(&badge._canvas, key, tree, level);
                drop(badge);
                assert_eq!(unsafe { IsWindow(hwnd) }, 0);
            }
        }
    }
    assert_ne!(unsafe { DestroyWindow(app.hwnd) }, 0);
}

#[test]
#[ignore = "Exercises shared marker surfaces in private hidden windows"]
fn private_shared_canvas_survives_sibling_and_cache() {
    let mut app = App::new(true);
    app.init_window();
    assert!(!app.hwnd.is_null());
    assert_eq!(unsafe { IsWindowVisible(app.hwnd) }, 0);
    for tree in [true, false] {
        for level in 0..=if tree { 4 } else { 2 } {
            let mut art = Default::default();
            let mut create = |x, severity| {
                let pos = Spot {
                    x,
                    y: 116,
                    level: severity,
                    title: String::new(),
                    lines: Vec::new(),
                };
                Badge::create_cached(app.hwnd, &pos, tree, 1.25, true, &mut art).unwrap()
            };
            let first = create(176, level);
            let second = create(285, level);
            let different = create(413, (level + 1) % 3);
            assert_ne!(first.handle, second.handle);
            assert!(Rc::ptr_eq(&first._canvas, &second._canvas));
            assert!(!Rc::ptr_eq(&second._canvas, &different._canvas));
            let retained = Rc::downgrade(&second._canvas);
            let hwnd = first.handle;
            drop(art);
            drop(first);
            assert_eq!(Rc::strong_count(&second._canvas), 1);
            unsafe {
                assert_eq!(IsWindow(hwnd), 0);
                assert_ne!(IsWindow(second.handle), 0);
                assert_eq!(IsWindowVisible(second.handle), 0);
                assert_eq!(
                    GetWindowLongPtrW(second.handle, GWLP_USERDATA),
                    Rc::as_ptr(&second._canvas) as isize
                );
                assert_ne!(InvalidateRect(second.handle, null(), 0), 0);
                assert_eq!(SendMessageW(second.handle, WM_PAINT, 0, 0), 0);
            }
            check_colors(&second._canvas, KEY, tree, level);
            drop(second);
            assert!(retained.upgrade().is_none());
        }
    }
    assert_ne!(unsafe { DestroyWindow(app.hwnd) }, 0);
}
