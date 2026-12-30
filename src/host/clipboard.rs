use super::{pid, wide};
use windows_sys::Win32::{
    Foundation::{GetLastError, GlobalFree, SetLastError, HWND},
    System::{DataExchange::*, Memory::*},
    UI::WindowsAndMessaging::GetForegroundWindow,
};

const UNICODE: u32 = 13; // CF_UNICODETEXT
const MAX_BYTES: usize = 512 * 1024;
#[derive(Debug)]
pub(super) enum ReadError {
    Busy,
    Rejected(&'static str),
}
impl ReadError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Busy => "Clipboard is busy. Try again.",
            Self::Rejected(reason) => reason,
        }
    }
}

struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}
fn acquire(window: HWND) -> Result<Open, &'static str> {
    if window.is_null() || unsafe { OpenClipboard(window) } == 0 {
        Err("Clipboard is busy. Try again.")
    } else {
        Ok(Open)
    }
}

// Allow a missing owner HWND for compatibility with ownerless game copies.
// An existing owner whose PID cannot be resolved must never match.
fn owner_allowed(game_pid: u32, owner_pid: Option<u32>) -> bool {
    game_pid != 0 && owner_pid.is_none_or(|owner| owner == game_pid)
}

/// Only called for a fresh clipboard sequence after an item hotkey.
pub(super) fn read(window: HWND, game: HWND, expected: u32) -> Result<String, ReadError> {
    use ReadError::{Busy, Rejected};
    let _open = acquire(window).map_err(|_| Busy)?;
    unsafe {
        // Recheck under the lock before asking Windows for any text.
        if game != GetForegroundWindow() || expected != GetClipboardSequenceNumber() {
            return Err(Rejected("Item copy changed. Try again."));
        }
        let owner = GetClipboardOwner();
        if !owner_allowed(pid(game), (!owner.is_null()).then(|| pid(owner))) {
            return Err(Rejected("Clipboard belongs to another window."));
        }
        if IsClipboardFormatAvailable(UNICODE) == 0 {
            return Err(Busy);
        }
        let handle = GetClipboardData(UNICODE);
        if handle.is_null() {
            return Err(Busy);
        }
        let bytes = GlobalSize(handle);
        if !(2..=MAX_BYTES).contains(&bytes) {
            return Err(Rejected("Unsupported clipboard length."));
        }
        let data = GlobalLock(handle) as *const u16;
        if data.is_null() {
            return Err(Busy);
        }
        let result = item_text(data, bytes / 2);
        GlobalUnlock(handle);
        result
    }
}

/// The caller holds a locked CF_UNICODETEXT buffer of `capacity`
/// UTF-16 units. Check only the header before decoding, even for a null
/// clipboard owner. Never copy allocation padding after the first NUL.
unsafe fn item_text(data: *const u16, capacity: usize) -> Result<String, ReadError> {
    use ReadError::Rejected;
    let start = usize::from(capacity != 0 && *data == 0xfeff);
    let starts = |prefix: &str| {
        prefix
            .encode_utf16()
            .enumerate()
            .all(|(i, unit)| start + i < capacity && *data.add(start + i) == unit)
    };
    if !starts("Item Class: ") && !starts("Rarity: ") {
        return Err(Rejected("No item was copied. Hover an item and try again."));
    }
    let end = (start..capacity)
        .find(|&i| *data.add(i) == 0)
        .ok_or(Rejected("Invalid clipboard text."))?;
    String::from_utf16(std::slice::from_raw_parts(data, end))
        .map_err(|_| Rejected("Invalid clipboard text."))
}

/// Copy regex is a write-only operation. Prepare the complete replacement
/// before clearing the clipboard. Never request, back up or restore old data.
pub(super) fn write(window: HWND, text: &str) -> Result<(), &'static str> {
    if text.is_empty() || text.contains('\0') || text.encode_utf16().count() > 250 {
        return Err("Stash regex must be 1–250 characters.");
    }
    let data = wide(text);
    let _open = acquire(window)?;
    unsafe {
        let handle = GlobalAlloc(
            GMEM_MOVEABLE | GMEM_ZEROINIT,
            std::mem::size_of_val(data.as_slice()),
        );
        if handle.is_null() {
            return Err("Could not allocate clipboard storage.");
        }
        let ptr = GlobalLock(handle) as *mut u16;
        if ptr.is_null() {
            GlobalFree(handle);
            return Err("Could not prepare clipboard storage.");
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        // For this single lock, zero with no error means fully unlocked.
        SetLastError(0);
        if GlobalUnlock(handle) != 0 || GetLastError() != 0 {
            GlobalFree(handle);
            return Err("Could not unlock clipboard storage.");
        }
        if EmptyClipboard() == 0 {
            GlobalFree(handle);
            return Err("Windows could not clear the clipboard.");
        }
        if SetClipboardData(UNICODE, handle).is_null() {
            GlobalFree(handle);
            return Err("Clipboard cleared, but Windows could not copy the regex.");
        }
        // Only a successful SetClipboardData transfers ownership to Windows.
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_pid_lookups_are_not_ownerless_copies() {
        assert!(owner_allowed(43, Some(43)));
        assert!(owner_allowed(43, None));
        assert!(!owner_allowed(43, Some(44)));
        assert!(!owner_allowed(43, Some(0)));
        assert!(!owner_allowed(0, Some(0)));
        assert!(!owner_allowed(0, None));
    }

    #[test]
    fn item_capture_rejects_non_items_and_ignores_allocation_padding() {
        let decode = |buf: &[u16]| unsafe { item_text(buf.as_ptr(), buf.len()) };
        for header in ["Item Class: Rings", "\u{feff}Rarity: Rare"] {
            let mut data = wide(header);
            data.extend([0xd800, 0]);
            assert_eq!(decode(&data).unwrap(), header);
        }
        for text in ["", "Rarity", "an unrelated copy", "chat\nItem Class: Rings"] {
            assert!(decode(&wide(text)).is_err());
        }
        let mut data = wide("Rarity: Rare");
        data.pop();
        assert!(decode(&data).is_err());
        data.extend([0xd800, 0]);
        assert!(decode(&data).is_err());
    }
}
