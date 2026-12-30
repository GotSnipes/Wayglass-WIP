//! Private, message-only HWND. No keyboard injection, global registration,
//! clipboard APIs, tray icon, or foreground changes in the harness.
use super::*;

#[test]
fn modifier_plan_and_partial_batch_recovery() {
    for ctrl in [false, true] {
        let plan = copy_plan(ctrl);
        let mut held_ctrl = ctrl;
        let mut c_pressed = false;
        let mut taps = 0;
        for (index, &(key, up)) in plan.iter().enumerate() {
            match key {
                VK_LCONTROL => held_ctrl = !up,
                VK_C => {
                    assert!(held_ctrl);
                    if !up {
                        taps += 1;
                    }
                    c_pressed = !up;
                }
                _ => panic!("Copy must not synthesize unrelated keys or Alt"),
            }
            let cleanup = recovery_keys(&plan[..=index]);
            assert_eq!(cleanup.contains(&(VK_C, true)), c_pressed);
            assert_eq!(cleanup.contains(&(VK_LCONTROL, true)), held_ctrl && !ctrl);
            assert!(cleanup.iter().all(|&(_, up)| up));
        }
        assert_eq!(taps, 1);
        assert_eq!(held_ctrl, ctrl);
        assert!(!c_pressed);
    }
}

thread_local! {
    static EVENTS: RefCell<Vec<String>> = const {RefCell::new(Vec::new())};
}
fn record(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push(format!("{event:?}")));
}

unsafe extern "system" fn harness(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => dispatch(w, |route| {
            CAPTURE.with_borrow_mut(|state| {
                if !state.busy() {
                    state.request(hwnd as isize, 10, route, Instant::now());
                }
            });
        }),
        WM_TIMER => {
            let result = CAPTURE.with_borrow_mut(|state| {
                if state.ready(hwnd as isize, w as u32, Instant::now()) && l != 0 {
                    state.finish("Item Class: Test")
                } else {
                    None
                }
            });
            if let Some(route) = result {
                deliver(route, "Item Class: Test".into());
            }
        }
        FOCUS => dismiss_item_result(),
        WM_CLOSE => return procedure(hwnd, msg, w, l),
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    0
}

#[test]
#[ignore = "Requires Win32 message-only window access"]
fn private_win32_smoke() {
    unsafe {
        let class = wide("Wayglass.UnitTest.MessageOnly");
        let module = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(harness),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        assert_ne!(
            RegisterClassW(&wc),
            0,
            "Failed to register window class: {}",
            GetLastError()
        );
        for _ in 0..3 {
            let h = CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                module,
                null(),
            );
            assert!(
                !h.is_null(),
                "Failed to create message-only window: {}",
                GetLastError()
            );
            assert_eq!(IsWindowVisible(h), 0);
            WINDOW.store(h, Ordering::Release);
            CLOSING.store(false, Ordering::Release);
            CALLBACK.set(Some(record));
            EVENTS.with_borrow_mut(Vec::clear);
            emit(Event::Ready);
            for id in [1, 2] {
                SendMessageW(h, WM_HOTKEY, id, 0);
                SendMessageW(h, WM_TIMER, 10, 1); // old sequence
                SendMessageW(h, WM_TIMER, 11, 0); // busy
                SendMessageW(h, WM_TIMER, 11, 1); // successful read
                SendMessageW(h, WM_TIMER, 11, 1); // duplicate
            }
            SendMessageW(h, WM_HOTKEY, 1, 0);
            SendMessageW(h, FOCUS, 0, 0);
            SendMessageW(h, WM_TIMER, 11, 1);
            for id in [3, TREE_ID, GEAR_ID, WELL_ID] {
                SendMessageW(h, WM_HOTKEY, 1, 0);
                SendMessageW(h, WM_HOTKEY, id, 0);
                assert!(!CAPTURE.with_borrow(|c| c.busy()));
                SendMessageW(h, WM_TIMER, 11, 1);
            }
            SendMessageW(h, WM_HOTKEY, 2, 0);
            quit();
            quit();
            SendMessageW(h, WM_TIMER, 11, 1);
            SendMessageW(h, WM_HOTKEY, 3, 0);
            let mut msg = MSG::default();
            assert_ne!(PeekMessageW(&mut msg, h, WM_CLOSE, WM_CLOSE, PM_REMOVE), 0);
            DispatchMessageW(&msg);
            assert_ne!(
                PeekMessageW(&mut msg, null_mut(), WM_QUIT, WM_QUIT, PM_REMOVE),
                0
            );
            assert_eq!(msg.message, WM_QUIT);
            assert!(!CAPTURE.with_borrow(|c| c.busy()));
            emit(Event::Exit);
            CALLBACK.set(None);
            WINDOW.store(null_mut(), Ordering::Release);
            assert_ne!(DestroyWindow(h), 0);
            assert_eq!(IsWindow(h), 0);
            EVENTS.with_borrow(|events| {
                assert_eq!(
                    events,
                    &[
                        "Ready",
                        "Price(\"Item Class: Test\", false)",
                        "Price(\"Item Class: Test\", true)",
                        "Settings",
                        "Passives",
                        "Gear",
                        "Well",
                        "Exit",
                    ]
                )
            });
        }
        assert_ne!(UnregisterClassW(class.as_ptr(), module), 0);
        CLOSING.store(false, Ordering::Release);
    }
}
