//! Dismiss stale tree markers on wheel input. Register only while the
//! game tree overlay is visible. This is a Windows raw mouse notification,
//! with no hook, no keyboard registration, no input suppression or replay.
//! https://learn.microsoft.com/windows/win32/inputdev/wm-input
use std::{cell::Cell, mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM},
    UI::{
        Input::{
            GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE,
            RAWINPUTHEADER, RAWMOUSE, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
        },
        WindowsAndMessaging::{RI_MOUSE_HWHEEL, RI_MOUSE_WHEEL},
    },
};

// The application uses one UI thread. Remember only the registration
// target. Raw packets and their contents never persist beyond WM_INPUT.
thread_local! {static TARGET: Cell<HWND> = const { Cell::new(null_mut()) };}

fn device(hwnd: HWND, enabled: bool) -> RAWINPUTDEVICE {
    RAWINPUTDEVICE {
        usUsagePage: 1, // Generic desktop
        usUsage: 2,     // Mouse
        dwFlags: if enabled {
            RIDEV_INPUTSINK
        } else {
            RIDEV_REMOVE
        },
        hwndTarget: if enabled { hwnd } else { null_mut() },
    }
}

/// Call with false on hide, page changes away from the tree and shutdown.
pub fn watch(hwnd: HWND, enabled: bool) -> bool {
    if enabled && hwnd.is_null() {
        return false;
    }
    let next = device(hwnd, enabled);
    if TARGET.get() == next.hwndTarget {
        return true;
    }
    // Stop processing immediately when disabled, even if Windows has
    // already torn down the target and unregistering returns an error.
    TARGET.set(null_mut());
    if unsafe { RegisterRawInputDevices(&next, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        return false;
    }
    TARGET.set(next.hwndTarget);
    true
}

fn is_wheel(packet: &RAWINPUT, bytes: u32) -> bool {
    let minimum = (size_of::<RAWINPUTHEADER>() + size_of::<RAWMOUSE>()) as u32;
    if packet.header.dwType != RIM_TYPEMOUSE
        || bytes < minimum
        || bytes > size_of::<RAWINPUT>() as u32
        || packet.header.dwSize < minimum
        || packet.header.dwSize > bytes
    {
        return false;
    }
    // Inspect only the wheel flags. Never store distances, buttons,
    // coordinates, device identifiers, or other input state.
    let flags = unsafe { packet.data.mouse.Anonymous.Anonymous.usButtonFlags };
    u32::from(flags) & (RI_MOUSE_WHEEL | RI_MOUSE_HWHEEL) != 0
}

/// Pass WM_INPUT's lParam on the same UI thread. The window procedure
/// remains responsible for calling DefWindowProcW for cleanup.
pub fn wheel(l: LPARAM) -> bool {
    if l == 0 || TARGET.get().is_null() || !crate::host::game_active() {
        return false;
    }
    let mut packet = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let bytes = unsafe {
        GetRawInputData(
            l as HRAWINPUT,
            RID_INPUT,
            (&mut packet as *mut RAWINPUT).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    is_wheel(&packet, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::RIM_TYPEKEYBOARD;

    #[test]
    fn only_the_mouse_collection_is_requested() {
        // Inspect requests in memory. Tests never register for live input.
        let h = std::ptr::dangling_mut();
        let start = device(h, true);
        assert_eq!(
            (start.usUsagePage, start.usUsage, start.dwFlags),
            (1, 2, RIDEV_INPUTSINK)
        );
        assert_eq!(h, start.hwndTarget);
        let stop = device(h, false);
        assert_eq!(stop.dwFlags, RIDEV_REMOVE);
        assert!(stop.hwndTarget.is_null());
    }

    #[test]
    fn ignores_nonwheel_and_malformed_packets() {
        let size = size_of::<RAWINPUT>() as u32;
        let mut packet = RAWINPUT::default();
        packet.header.dwType = RIM_TYPEMOUSE;
        packet.header.dwSize = size;
        for flags in [
            0u32,
            1,
            4,
            8,
            RI_MOUSE_WHEEL,
            RI_MOUSE_HWHEEL,
            RI_MOUSE_WHEEL | 4,
        ] {
            packet.data.mouse.Anonymous.Anonymous.usButtonFlags = flags as u16;
            assert_eq!(is_wheel(&packet, size), flags >= RI_MOUSE_WHEEL);
        }
        assert!(!is_wheel(&packet, 0));
        assert!(!is_wheel(&packet, u32::MAX));
        packet.header.dwType = RIM_TYPEKEYBOARD;
        assert!(!is_wheel(&packet, size));
    }
}
