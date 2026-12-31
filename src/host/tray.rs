use super::{wide, Event};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub(super) const NOTIFY: u32 = WM_APP + 19;
pub(super) unsafe fn install(hwnd: HWND) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: NOTIFY,
        hIcon: LoadImageW(
            GetModuleHandleW(null()),
            1usize as _,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        ) as _,
        ..Default::default()
    };
    if data.hIcon.is_null() {
        data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
    }
    let tip = wide("Wayglass · Price Check");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &data) != 0 || Shell_NotifyIconW(NIM_MODIFY, &data) != 0
}
pub(super) unsafe fn remove(hwnd: HWND) {
    let data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    Shell_NotifyIconW(NIM_DELETE, &data);
}

pub(super) unsafe fn notice(hwnd: HWND, message: &str) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO | NIIF_NOSOUND,
        ..Default::default()
    };
    for (dst, src) in data.szInfoTitle.iter_mut().zip("Wayglass".encode_utf16()) {
        *dst = src;
    }
    for (dst, src) in data.szInfo.iter_mut().zip(message.encode_utf16().take(255)) {
        *dst = src;
    }
    Shell_NotifyIconW(NIM_MODIFY, &data);
}

pub(super) unsafe fn menu(hwnd: HWND, rating: bool) -> Option<Event> {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return Some(Event::Error("Could not open the tray menu.".into()));
    }
    for (id, label) in [
        (11, "Last price check"),
        (1, "Waystone searches"),
        (2, "Stash regex"),
        (12, "Passive tree report"),
        (3, "Preview"),
        (4, "Show rating"),
        (0, ""),
        (10, "Character and defences\tCtrl+Alt+G"),
        (0, ""),
        (5, "Settings and league\tCtrl+Alt+Space"),
        (0, ""),
        (6, "Exit Wayglass"),
    ] {
        let flags = match id {
            0 => MF_SEPARATOR,
            4 if rating => MF_STRING | MF_CHECKED,
            _ => MF_STRING,
        };
        let text = match label.split_once('\t') {
            Some((name, key)) => wide(&format!("{name}\t{}", super::display_chord(key))),
            None => wide(label),
        };
        AppendMenuW(menu, flags, id, text.as_ptr());
    }
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    match id {
        11 => Some(Event::LastCheck),
        1 => Some(Event::Prices),
        2 => Some(Event::Regex),
        12 => Some(Event::PassiveReport),
        3 => Some(Event::Preview),
        4 => Some(Event::Rating),
        5 => Some(Event::Settings),
        6 => Some(Event::Exit),
        10 => Some(Event::Gear),
        _ => None,
    }
}
