//! A single, read-only destination for the public PoE2 hourly exchange digest.
//! https://www.pathofexile.com/developer/docs/reference#currency-exchange
//! Only the timestamp varies. There is no URL, item or league input here.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU8, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

// The exchange has a single worker. This indicator never acquires the cache
// lock, so the UI can read it while WinHTTP is blocked.
const CONNECT: u8 = 0;
const WAIT: u8 = 1;
const DOWNLOAD: u8 = 2;
const MARKETS: u8 = 3;
static PHASE: AtomicU8 = AtomicU8::new(CONNECT);

pub(super) fn activity() -> &'static str {
    match PHASE.load(Ordering::Relaxed) {
        WAIT => "Waiting for server",
        DOWNLOAD => "Downloading",
        MARKETS => "Reading markets",
        _ => "Connecting",
    }
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn network() -> String {
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    error_message(code as u32, activity())
}
fn error_message(code: u32, stage: &str) -> String {
    if code == ERROR_WINHTTP_TIMEOUT {
        format!("Network error ({stage} timed out).")
    } else {
        format!("Network error {code} ({stage}). Check your connection.")
    }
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
const RECEIVE_MS: i32 = 9000;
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
        return Err(error_message(ERROR_WINHTTP_TIMEOUT, activity()));
    }
    Ok(budget.as_millis() as i32)
}

// WinHTTP timeouts are per operation. Clamp them to the same wall clock
// budget and never pass zero (which would mean infinite).
fn limits(left: i32) -> [i32; 4] {
    [3000, 4000, 4000, RECEIVE_MS].map(|limit| limit.min(left))
}

unsafe fn set_limits(handle: &Handle, start: Instant) -> Result<(), String> {
    let [resolve, connect, send, receive] = limits(remaining(start)?);
    ok(WinHttpSetTimeouts(
        handle.0, resolve, connect, send, receive,
    ))
}

// A synchronous call can return after its deadline, e.g. during automatic
// proxy discovery. Reject late results even when the OS reports success.
fn checked_in_time<T>(start: Instant, result: Result<T, String>) -> Result<T, String> {
    remaining(start)?;
    result
}

fn delay(status: u32, header: &str, now: i64) -> u32 {
    if status == 200 {
        return 0;
    }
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
    PHASE.store(CONNECT, Ordering::Relaxed);
    let start = Instant::now();
    let route = path(hour, chrono::Utc::now().timestamp())?;
    if PAUSE
        .lock()
        .map_err(|_| RATE_LIMIT)?
        .is_some_and(|at| Instant::now() < at)
    {
        return Err("Exchange paused by server. Check rates later.".into());
    }
    // All requests are synchronous on a worker thread. The RAII handles close
    // request, connection and session on every success and error path.
    let data = unsafe {
        remaining(start)?;
        let session = checked_in_time(
            start,
            checked(WinHttpOpen(
                wide(AGENT).as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            )),
        )?;
        set_limits(&session, start)?;
        // Allow a second address (e.g. IPv4 after IPv6), but avoid trying
        // every CDN address on an unreachable network.
        let attempts = 2u32;
        // These extra tuning hints may be unavailable on older WinHTTP
        // versions. The standard timeouts and security options are mandatory.
        let _ = WinHttpSetOption(
            session.0,
            WINHTTP_OPTION_CONNECT_RETRIES,
            (&attempts as *const u32).cast(),
            4,
        );
        remaining(start)?;
        let conn = checked_in_time(
            start,
            checked(WinHttpConnect(session.0, wide(HOST).as_ptr(), 443, 0)),
        )?;
        let req = checked_in_time(
            start,
            checked(WinHttpOpenRequest(
                conn.0,
                wide("GET").as_ptr(),
                wide(&route).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            )),
        )?;
        let opt =
            |key: u32, val: u32| ok(WinHttpSetOption(req.0, key, (&val as *const u32).cast(), 4));
        opt(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
        )?;
        opt(WINHTTP_OPTION_DECOMPRESSION, 3)?;
        let headers = wide("Accept: application/json\r\n");
        set_limits(&req, start)?;
        let mut timeout = remaining(start)?.min(RECEIVE_MS);
        let _ = opt(WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, timeout as u32);
        remaining(start)?;
        checked_in_time(
            start,
            ok(WinHttpSendRequest(
                req.0,
                headers.as_ptr(),
                headers.len() as u32 - 1,
                null(),
                0,
                0,
                0,
            )),
        )?;
        PHASE.store(WAIT, Ordering::Relaxed);
        let left = remaining(start)?;
        if left < timeout {
            timeout = left;
            opt(WINHTTP_OPTION_RECEIVE_TIMEOUT, left as u32)?;
            let _ = opt(WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, left as u32);
        }
        remaining(start)?;
        if let Err(error) = ok(WinHttpReceiveResponse(req.0, null_mut())) {
            return checked_in_time(start, Err(error));
        }
        // Inspect already-received headers even on a late response. Always
        // honour Retry-After and 429 before rejecting a late success.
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
        if status != 200 {
            let wait = delay(
                status,
                &response_header(req.0, "Retry-After").unwrap_or_default(),
                chrono::Utc::now().timestamp(),
            );
            if wait > 0 {
                *PAUSE.lock().map_err(|_| RATE_LIMIT)? =
                    Some(Instant::now() + Duration::from_secs(wait.into()));
            }
            if status == 429 {
                return Err(RATE_LIMIT.into());
            }
            return Err(format!("Price service unavailable (HTTP {status})."));
        }
        remaining(start)?;
        PHASE.store(DOWNLOAD, Ordering::Relaxed);
        let mut buf = [0u8; 16384];
        let mut data = Vec::new();
        loop {
            let left = remaining(start)?;
            if left < timeout {
                timeout = left;
                opt(WINHTTP_OPTION_RECEIVE_TIMEOUT, left as u32)?;
            }
            let mut read = 0;
            checked_in_time(
                start,
                ok(WinHttpReadData(
                    req.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut read,
                )),
            )?;
            if read == 0 {
                break;
            }
            append(&mut data, &buf[..read as usize])?;
        }
        data
    };
    remaining(start)?;
    PHASE.store(MARKETS, Ordering::Relaxed);
    checked_in_time(
        start,
        String::from_utf8(data).map_err(|_| "Unreadable exchange response.".to_owned()),
    )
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
        assert_eq!(delay(429, "7200", 0), 7200);
        assert_eq!(delay(503, "Fri, 01 Jan 2021 00:01:00 GMT", 1609459200), 60);
        assert_eq!(delay(200, "", 0), 0);
    }

    #[test]
    fn late_results_are_rejected_and_timeouts_identify_the_phase() {
        assert_eq!(limits(25_000), [3000, 4000, 4000, 9000]);
        assert_eq!(limits(3500), [3000, 3500, 3500, 3500]);
        assert_eq!(limits(1), [1; 4]);
        let start = Instant::now() - Duration::from_secs(SECOND_LIMIT);
        let error = checked_in_time(start, Ok(())).unwrap_err();
        assert!(error.starts_with("Network error "));
        assert!(error.contains("timed out"));
        for stage in [
            "Connecting",
            "Waiting for server",
            "Downloading",
            "Reading markets",
        ] {
            let message = error_message(ERROR_WINHTTP_TIMEOUT, stage);
            assert!(message.starts_with("Network error "));
            assert!(message.contains(stage));
            assert!(error_message(12007, stage).contains("12007"));
        }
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
