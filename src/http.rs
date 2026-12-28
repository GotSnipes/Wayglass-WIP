//! A single, read-only destination for the public PoE2 hourly exchange digest.
//! https://www.pathofexile.com/developer/docs/reference#currency-exchange
//! Only the timestamp varies. There is no URL, item or league input here.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::Mutex,
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn network() -> String {
    format!(
        "Network error {}. Check your connection.",
        std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
    )
}
fn checked(h: *mut c_void) -> Result<Handle, String> {
    if h.is_null() {
        Err(network())
    } else {
        Ok(Handle(h))
    }
}
fn ok(n: i32) -> Result<(), String> {
    if n == 0 {
        Err(network())
    } else {
        Ok(())
    }
}
fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

const HOST: &str = "web.poecdn.com";
const AGENT: &str = concat!(
    "Wayglass/", env!("CARGO_PKG_VERSION"),
    " (+https://github.com/GotSnipes/Wayglass-WIP; contact: https://github.com/GotSnipes/Wayglass-WIP/issues)"
);
const SECOND_LIMIT: u64 = 25;
const MAX_BODY: usize = 16 * 1024 * 1024;
const RATE_LIMIT: &str = "Too many requests. Waiting for the rate limit.";
const SLOW: &str = "Network error (exchange timeout). Check your connection.";
static PAUSE: Mutex<Option<Instant>> = Mutex::new(None);

// Accept only a Unix-hour boundary for the most recently completed UTC hour.
// Check the clock again here in case a worker was delayed across an hour change.
fn path(hour: i64, now: i64) -> Result<String, String> {
    if !(1_000_000_000..=9_999_999_999).contains(&hour)
        || hour % 3600 != 0
        || hour / 3600 != now.div_euclid(3600) - 1
    {
        return Err("Latest complete exchange hour unavailable.".into());
    }
    Ok(format!("/api/currency-exchange/poe2/{hour}"))
}

fn remaining(start: Instant) -> Result<i32, String> {
    let budget = Duration::from_secs(SECOND_LIMIT).saturating_sub(start.elapsed());
    if budget.as_millis() == 0 {
        return Err(SLOW.into());
    }
    Ok(budget.as_millis() as i32)
}

fn delay(status: u32, header: &str, now: i64) -> u32 {
    let header = header.trim();
    let seconds = header
        .parse::<u32>()
        .ok()
        .or_else(|| {
            let date = chrono::DateTime::parse_from_rfc2822(header).ok()?;
            Some(
                date.timestamp()
                    .saturating_sub(now)
                    .clamp(0, u32::MAX as i64) as u32,
            )
        })
        .unwrap_or(0);
    if status == 429 {
        seconds.max(90)
    } else {
        seconds
    }
}

unsafe fn response_header(req: *mut c_void, key: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = std::mem::size_of_val(&buf) as u32;
    if WinHttpQueryHeaders(
        req,
        WINHTTP_QUERY_CUSTOM,
        wide(key).as_ptr(),
        buf.as_mut_ptr().cast(),
        &mut size,
        null_mut(),
    ) == 0
    {
        return None;
    }
    let text = String::from_utf16(buf.get(..size as usize / 2)?).ok()?;
    Some(text.trim_end_matches('\0').trim().to_string())
}

// WinHTTP reads decompressed bytes. Apply the limit to the actual output,
// independently of Content-Length and whether the server compressed it.
fn append(data: &mut Vec<u8>, chunk: &[u8]) -> Result<(), String> {
    if chunk.len() > MAX_BODY.saturating_sub(data.len()) {
        return Err("Exchange response exceeds 16 MiB.".into());
    }
    data.extend_from_slice(chunk);
    Ok(())
}

pub(super) fn get(hour: i64) -> Result<String, String> {
    let route = path(hour, chrono::Utc::now().timestamp())?;
    if PAUSE
        .lock()
        .map_err(|_| RATE_LIMIT)?
        .is_some_and(|at| Instant::now() < at)
    {
        return Err("Exchange paused by server. Check rates later.".into());
    }
    let start = Instant::now();
    // All requests are synchronous on a worker thread. The RAII handles close
    // request, connection and session on every success and error path.
    unsafe {
        let session = checked(WinHttpOpen(
            wide(AGENT).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 4500, 5000, 6000, 9000))?;
        let conn = checked(WinHttpConnect(session.0, wide(HOST).as_ptr(), 443, 0))?;
        let req = checked(WinHttpOpenRequest(
            conn.0,
            wide("GET").as_ptr(),
            wide(&route).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let opt =
            |key: u32, val: u32| ok(WinHttpSetOption(req.0, key, (&val as *const u32).cast(), 4));
        opt(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
        )?;
        opt(WINHTTP_OPTION_DECOMPRESSION, 3)?;
        let headers = wide("Accept: application/json\r\n");
        remaining(start)?;
        ok(WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            headers.len() as u32 - 1,
            null(),
            0,
            0,
            0,
        ))?;
        remaining(start)?;
        ok(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = 4;
        ok(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ))?;
        let wait = delay(
            status,
            &response_header(req.0, "Retry-After").unwrap_or_default(),
            chrono::Utc::now().timestamp(),
        );
        if wait > 0 {
            *PAUSE.lock().map_err(|_| RATE_LIMIT)? =
                Some(Instant::now() + Duration::from_secs(wait.into()));
        }
        if status != 200 {
            if status == 429 {
                return Err(RATE_LIMIT.into());
            }
            return Err(format!("Price service unavailable (HTTP {status})."));
        }
        let mut buf = [0u8; 16384];
        let mut data = Vec::new();
        let mut timeout = 9000;
        loop {
            let left = remaining(start)?;
            if left < timeout {
                timeout = left;
                opt(WINHTTP_OPTION_RECEIVE_TIMEOUT, left as u32)?;
            }
            let mut read = 0;
            ok(WinHttpReadData(
                req.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ))?;
            remaining(start)?;
            if read == 0 {
                break;
            }
            append(&mut data, &buf[..read as usize])?;
        }
        String::from_utf8(data).map_err(|_| "Unreadable exchange response.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_hour_can_be_requested() {
        let hour = 1_798_416_000i64;
        let now = hour + 3600;
        assert_eq!(HOST, "web.poecdn.com");
        assert!(AGENT.contains("https://github.com/GotSnipes/Wayglass-WIP"));
        assert_eq!(
            path(hour, now).unwrap(),
            "/api/currency-exchange/poe2/1798416000"
        );
        assert!(path(hour, now + 3599).is_ok());
        for invalid in [
            i64::MIN,
            0,
            -3600,
            hour - 3600,
            hour - 1,
            hour + 1,
            now,
            now + 3600,
            i64::MAX,
        ] {
            assert!(path(invalid, now).is_err());
        }
        assert!(path(hour, now - 1).is_err());
        assert!(path(hour, now + 3600).is_err());
    }

    #[test]
    fn respect_server_wait_even_across_an_hour_boundary() {
        assert_eq!(delay(429, "", 0), 90);
        assert_eq!(delay(429, "180", 0), 180);
        assert_eq!(delay(503, "Fri, 01 Jan 2021 00:01:00 GMT", 1609459200), 60);
        assert_eq!(delay(200, "", 0), 0);
    }

    #[test]
    fn cap_is_checked_before_appending() {
        let mut data = vec![0; MAX_BODY - 1];
        append(&mut data, &[42]).unwrap();
        assert!(append(&mut data, &[1]).is_err());
        assert_eq!(data.len(), MAX_BODY);
        assert_eq!(data.last(), Some(&42));
        assert!(remaining(Instant::now() - Duration::from_secs(SECOND_LIMIT + 1)).is_err());
    }
}
