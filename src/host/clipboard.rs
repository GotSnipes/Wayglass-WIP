use super::{pid, wide};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{DataExchange::*, Memory::*},
};

const UNICODE: u32 = 13; // CF_UNICODETEXT
const MAX_BYTES: usize = 512 * 1024;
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

/// Keep ownership of the open clipboard through a conditional restore.
/// A busy clipboard can be retried without retrieving any text twice.
pub(super) struct Reading {
    open: Open,
    pub text: String,
}
impl Reading {
    pub fn restore(&self, text: &str, expected: u32) -> Result<(), &'static str> {
        if unsafe { GetClipboardSequenceNumber() } != expected {
            return Err("Clipboard changed. The newer copy was retained.");
        }
        replace(&self.open, text)
    }
    pub fn into_text(self) -> String {
        self.text
    }
}
pub(super) fn read(window: HWND, game: Option<HWND>) -> Result<Reading, ReadError> {
    let open = acquire(window).map_err(|_| ReadError::Busy)?;
    let text = read_locked(&open, game)?;
    Ok(Reading { open, text })
}
fn read_locked(_lock: &Open, game: Option<HWND>) -> Result<String, ReadError> {
    use ReadError::{Busy, Rejected};
    unsafe {
        if let Some(game) = game {
            let owner = GetClipboardOwner();
            if !owner.is_null() && pid(owner) != pid(game) {
                return Err(Rejected("Clipboard belongs to another window."));
            }
        }
        if IsClipboardFormatAvailable(UNICODE) == 0 {
            if game.is_some() {
                return Err(Busy);
            }
            if CountClipboardFormats() != 0 {
                return Err(Rejected("Clipboard restoration requires plain text."));
            }
            return Ok(String::new());
        }
        if game.is_none() {
            // Don't silently turn an image, rich text, or a file transfer into
            // plain text when the user requested clipboard restoration.
            let mut format = EnumClipboardFormats(0);
            while format != 0 {
                if !matches!(format, 1 | 7 | UNICODE | 16) {
                    return Err(Rejected("Clipboard restoration requires plain text."));
                }
                format = EnumClipboardFormats(format);
            }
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
        let slice = std::slice::from_raw_parts(data, bytes / 2);
        let result = slice
            .iter()
            .position(|&x| x == 0)
            .ok_or("Invalid clipboard text.")
            .and_then(|end| {
                String::from_utf16(&slice[..end]).map_err(|_| "Invalid clipboard text.")
            });
        GlobalUnlock(handle);
        result.map_err(Rejected)
    }
}

/// Called only for a deliberate regex copy or an opted-in price check restore.
/// A subsequent user copy always wins, even if it occurs during a restore.
pub(super) fn write(window: HWND, text: &str) -> Result<(), &'static str> {
    let open = acquire(window)?;
    replace(&open, text)
}
fn replace(_lock: &Open, text: &str) -> Result<(), &'static str> {
    let data = wide(text);
    unsafe {
        if text.is_empty() {
            return if EmptyClipboard() != 0 {
                Ok(())
            } else {
                Err("Could not restore the empty clipboard.")
            };
        }
        let handle = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if handle.is_null() {
            return Err("Could not allocate clipboard storage.");
        }
        let ptr = GlobalLock(handle) as *mut u16;
        if ptr.is_null() {
            GlobalFree(handle);
            return Err("Could not prepare clipboard storage.");
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), ptr, data.len());
        GlobalUnlock(handle);
        let mut old_data = std::ptr::null_mut();
        let mut old_bytes = 0usize;
        if IsClipboardFormatAvailable(UNICODE) != 0 {
            let prev = GetClipboardData(UNICODE);
            if !prev.is_null() {
                let len = GlobalSize(prev);
                if len >= 2 && len <= MAX_BYTES {
                    let src = GlobalLock(prev) as *const u8;
                    if !src.is_null() {
                        old_data = GlobalAlloc(GMEM_MOVEABLE, len);
                        if !old_data.is_null() {
                            let dst = GlobalLock(old_data) as *mut u8;
                            if !dst.is_null() {
                                std::ptr::copy_nonoverlapping(src, dst, len);
                                GlobalUnlock(old_data);
                                old_bytes = len;
                            } else {
                                GlobalFree(old_data);
                                old_data = std::ptr::null_mut();
                            }
                        }
                        GlobalUnlock(prev);
                    }
                }
            }
        }
        if EmptyClipboard() == 0 {
            GlobalFree(handle);
            if !old_data.is_null() {
                GlobalFree(old_data);
            }
            return Err("Windows could not accept the clipboard text.");
        }
        if SetClipboardData(UNICODE, handle).is_null() {
            GlobalFree(handle);
            if !old_data.is_null() && old_bytes > 0 {
                if SetClipboardData(UNICODE, old_data).is_null() {
                    GlobalFree(old_data);
                }
            } else if !old_data.is_null() {
                GlobalFree(old_data);
            }
            return Err("Windows could not accept the clipboard text.");
        }
        if !old_data.is_null() {
            GlobalFree(old_data);
        }
        // Ownership of `handle` passed to the OS.
        Ok(())
    }
}
