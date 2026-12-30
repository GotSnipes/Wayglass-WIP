//! User-initiated PoE2 exports only. The official limits at
//! https://poe.ninja/docs/api exclude third-party character and PoB requests.
//! No polling, session access, embedded browser, or clipboard modification.
use windows_sys::Win32::System::{
    DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard},
    Memory::{GlobalLock, GlobalSize, GlobalUnlock},
};

fn public_segment(s: &str) -> bool {
    if s.is_empty() || s.len() > 512 {
        return false;
    }
    let mut bytes = Vec::new();
    let mut it = s.bytes();
    while let Some(c) = it.next() {
        if c == b'%' {
            let mut digit = || (it.next()? as char).to_digit(16);
            let (Some(a), Some(b)) = (digit(), digit()) else {
                return false;
            };
            bytes.push((16 * a + b) as u8);
        } else {
            bytes.push(c);
        }
    }
    std::str::from_utf8(&bytes).is_ok_and(|s| {
        s.chars().any(char::is_alphanumeric)
            && s.chars().all(|c| {
                c.is_alphanumeric() || matches!(c, '-' | '_' | '\'' | '#' | ' ' | '(' | ')')
            })
    })
}

/// Return only canonical, public PoE2 character/profile/share URLs. Strip
/// search state, order parameters and fragments before saving or opening.
pub fn profile(text: &str) -> Option<String> {
    let raw = text.trim();
    // A literal space may introduce unrelated clipboard text. A space in
    // a URL segment must already be encoded by the browser as %20.
    if raw.len() > 4096 || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let route = raw
        .strip_prefix("https://poe.ninja/poe2/")
        .or_else(|| raw.strip_prefix("https://poe2.ninja/"))?;
    let path = route.split(['?', '#']).next()?.trim_end_matches('/');
    let parts = path.split('/').collect::<Vec<_>>();
    match parts.as_slice() {
        ["builds", _, "character", _, _] | ["profile", _, _, "character", _] | ["profile", _] => {}
        ["pob", id]
            if id.len() <= 128
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_') => {}
        _ => return None,
    }
    if !parts.iter().all(|p| public_segment(p)) {
        return None;
    }
    Some(format!("https://poe.ninja/poe2/{path}"))
}

fn accepted(text: &str) -> Result<String, String> {
    let raw = text.trim().trim_start_matches('\u{feff}').trim();
    if let Some(url) = profile(raw) {
        return Ok(url);
    }
    if raw.is_empty() || raw.len() > 4 * 1024 * 1024 || raw.contains("://") && !raw.starts_with('<')
    {
        return Err(
            "Copy the character's Path of Building code or a public poe.ninja PoE2 link.".into(),
        );
    }
    // Verify the actual compressed export or XML, not merely a base64-looking string.
    crate::passives::import(raw)
        .map(|_| raw.to_string())
        .map_err(|_| {
            "Copy the PoE2 Path of Building export or a public poe.ninja PoE2 link.".into()
        })
}

/// Call only from the explicit import or save-link action. Unicode text is
/// copied while locked. Parsing takes place after releasing the clipboard.
pub fn clipboard() -> Result<String, String> {
    accepted(&read_text(
        8 * 1024 * 1024 + 2,
        "Copy a Path of Building export or public poe.ninja PoE2 link first.",
    )?)
}
pub fn prices() -> Result<String, String> {
    read_text(2 * 65536 + 2, "Copy prices first (for example, 5 chaos).")
}
fn read_text(max: usize, missing: &str) -> Result<String, String> {
    const TEXT: u32 = 13;

    let raw = unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err("Clipboard is busy. Try again.".into());
        }
        let data = if IsClipboardFormatAvailable(TEXT) != 0 {
            GetClipboardData(TEXT)
        } else {
            std::ptr::null_mut()
        };
        let bytes = if data.is_null() { 0 } else { GlobalSize(data) };
        let text = if (2..=max).contains(&bytes) {
            let ptr = GlobalLock(data) as *const u16;
            if ptr.is_null() {
                None
            } else {
                let buf = std::slice::from_raw_parts(ptr, bytes / 2);
                let s = buf
                    .iter()
                    .position(|v| *v == 0)
                    .and_then(|end| String::from_utf16(&buf[..end]).ok());
                GlobalUnlock(data);
                s
            }
        } else {
            None
        };
        CloseClipboard();
        text.ok_or(missing)?
    };
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_valid_pob2_xml_and_compressed_code() {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
        use flate2::{write::ZlibEncoder, Compression};
        use std::io::Write;
        let xml = r#"<PathOfBuilding2><Build className="Huntress" level="81"/><Tree><Spec treeVersion="1_0" nodes="56349,62804,58149"/></Tree></PathOfBuilding2>"#;
        let mut data = ZlibEncoder::new(Vec::new(), Compression::default());
        data.write_all(xml.as_bytes()).unwrap();
        let code = URL_SAFE_NO_PAD.encode(data.finish().unwrap());
        assert_eq!(accepted(&format!(" \u{feff}{xml}\r\n")).unwrap(), xml);
        assert_eq!(accepted(&format!("{code}\n")).unwrap(), code);
        assert!(accepted(&code[..code.len() / 2]).is_err());
    }
    #[test]
    fn public_routes() {
        for path in [
            "builds/standard/character/Test-1234/Deadeye",
            "profile/Test-1234/standard/character/%D0%A2%D0%B5%D1%81%D1%82",
            "profile/Test-1234",
            "pob/abcde",
        ] {
            let expected = format!("https://poe.ninja/poe2/{path}");
            for prefix in ["https://poe.ninja/poe2/", "https://poe2.ninja/"] {
                let input = format!("{prefix}{path}/?i=4&sort=dps#support");
                assert_eq!(profile(&input).as_ref(), Some(&expected));
                assert_eq!(accepted(&input).unwrap(), expected);
            }
        }
    }
    #[test]
    fn public_links_never_absorb_surrounding_prose() {
        for input in [
            "https://poe.ninja/poe2/profile/Test-1234 private note",
            "https://poe2.ninja/builds/standard/character/Test-1234/Deadeye more words",
            "https://poe.ninja/poe2/profile/Test\u{a0}private",
            "https://poe.ninja/poe2/profile/Test?i=1 private",
        ] {
            assert!(profile(input).is_none());
            assert!(accepted(input).is_err());
        }
        let path = "profile/Test%20Name%231234/standard/character/Dead%20Eye";
        let input = format!(" \thttps://poe2.ninja/{path}?i=2#skills\r\n");
        assert_eq!(
            accepted(&input).unwrap(),
            format!("https://poe.ninja/poe2/{path}")
        );
    }
    #[test]
    fn rejects_unrelated_and_private_links() {
        for bad in [
            "",
            "some text",
            "http://poe.ninja/poe2/pob/abc",
            "https://poe.ninja.evil/poe2/pob/abc",
            "https://poe.ninja@localhost/poe2/pob/abc",
            "https://poe.ninja/poe1/pob/abc",
            "https://poe.ninja/poe2/profile/..",
            "https://poe.ninja/poe2/profile/%2e%2e",
            "https://poe.ninja/poe2/profile/user%2fother",
            "https://poe.ninja/poe2/profile/user%00",
            "https://poe.ninja/poe2/profile/user%5cother",
            "https://poe.ninja/poe2/profile/user%",
            "https://poe.ninja/poe2/account/settings",
            "https://poe.ninja/poe2/pob/",
            "https://poe.ninja/poe2/pob/x?y\nz",
            "<PathOfBuilding/>",
            "eNnot_a_real_code",
        ] {
            assert!(profile(bad).is_none(), "{bad}");
            assert!(accepted(bad).is_err(), "{bad}");
        }
    }
}
