//! On-demand, read-only PoE2 trade2 search + fetch client for comparable listings.
//! Never sends credentials, cookies, or automatic background requests.
//! Stops cleanly and defers to the browser on HTTP 429 or anti-bot/Cloudflare pages.
use serde_json::Value;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

const HOST: &str = "www.pathofexile.com";
const AGENT: &str = concat!(
    "Wayglass/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/GotSnipes/Wayglass-WIP; contact: https://github.com/GotSnipes/Wayglass-WIP/issues)"
);
const SECOND_LIMIT: u64 = 15;
const MAX_BODY: usize = 2 * 1024 * 1024;
const MIN_SPACING: Duration = Duration::from_secs(2);
const MAX_FETCH: usize = 10;
pub(super) const PAGE_SIZE: usize = 3;

// Additional UI pacing for accepted manual refreshes only. The independent
// search and fetch limiters still apply to every request, including the first two.
#[derive(Default)]
pub(super) struct RefreshPace {
    last: Option<Instant>,
    count: u8,
}

impl RefreshPace {
    pub(super) fn remaining(&self, now: Instant) -> u64 {
        let Some(last) = self.last else {
            return 0;
        };
        let seconds = match self.count {
            0 | 1 => 0,
            2 => 15,
            3 => 30,
            _ => 60,
        };
        let left = Duration::from_secs(seconds).saturating_sub(now.saturating_duration_since(last));
        left.as_secs() + u64::from(left.subsec_nanos() != 0)
    }

    pub(super) fn accepted(&mut self, now: Instant) {
        self.count = match self.last {
            Some(last) if now.saturating_duration_since(last) < Duration::from_secs(120) => {
                (self.count + 1).min(4)
            }
            _ => 1,
        };
        self.last = Some(now);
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

fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}
fn ok(n: i32) -> Result<(), String> {
    if n == 0 {
        Err(format!(
            "Network error {}. Check your connection.",
            std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
        ))
    } else {
        Ok(())
    }
}
fn checked(h: *mut c_void) -> Result<Handle, String> {
    if h.is_null() {
        ok(0)?;
        unreachable!()
    }
    Ok(Handle(h))
}

#[derive(Default)]
struct Limiter {
    last_call: Option<Instant>,
    paused_until: Option<Instant>,
}
static SEARCH_LIMITER: Mutex<Limiter> = Mutex::new(Limiter {
    last_call: None,
    paused_until: None,
});
static FETCH_LIMITER: Mutex<Limiter> = Mutex::new(Limiter {
    last_call: None,
    paused_until: None,
});

#[cfg(not(test))]
pub(crate) fn log_diag(line: &str) {
    use std::io::Write;
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base).join("Wayglass");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("diag.log");
    let append = std::fs::metadata(&path).is_ok_and(|m| m.len() < 64 * 1024);
    let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .open(path)
    else {
        return;
    };
    let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let _ = writeln!(f, "[{ts}] {line}");
}

#[cfg(test)]
pub(crate) fn log_diag(_line: &str) {}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Listing {
    pub title: String,
    pub price_label: String,
    pub currency: String,
    pub amount: f64,
    pub exalted: Option<f64>,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub(super) struct LiveQuote {
    // Time of the original response. Paging and local conversions cannot refresh it.
    pub fetched: String,
    pub total_matches: usize,
    pub unit: String,
    pub low: f64,
    pub median: f64,
    pub high: f64,
    pub priced_count: usize,
    pub items: Vec<Listing>,
    pub page: usize,
    rates: [Option<f64>; 2],
}

#[derive(Default)]
pub(super) enum State {
    #[default]
    Inactive,
    Working(mpsc::Receiver<Result<LiveQuote, String>>),
    Ready(LiveQuote),
    Notice(String),
}

impl State {
    pub(super) fn page(&mut self, delta: i32) {
        if let Self::Ready(q) = self {
            let last = q.items.len().saturating_sub(1) / PAGE_SIZE;
            q.page = q.page.saturating_add_signed(delta as isize).min(last);
        }
    }

    pub(super) fn begin(
        query: Value,
        league: String,
        chaos_to_ex: Option<f64>,
        divine_to_ex: Option<f64>,
        preview: bool,
    ) -> Self {
        if league.trim().is_empty() {
            return Self::Notice("Set your league in Settings first.".into());
        }
        if preview {
            return Self::Notice("Live fetch disabled in preview mode.".into());
        }
        for limiter in [&SEARCH_LIMITER, &FETCH_LIMITER] {
            let Ok(guard) = limiter.lock() else {
                return Self::Notice("Rate limiter unavailable.".into());
            };
            let now = Instant::now();
            if let Some(until) = guard.paused_until.filter(|&u| now < u) {
                let secs = until.saturating_duration_since(now).as_secs().max(1);
                log_diag(&format!("live begin: search paused {secs}s"));
                return Self::Notice(format!("Rate limited — wait {secs}s or use View matches."));
            }
            if let Some(last) = guard.last_call {
                if now.saturating_duration_since(last) < MIN_SPACING {
                    log_diag("live begin: spacing cooldown");
                    return Self::Notice("Please wait a moment before fetching again.".into());
                }
            }
        }
        log_diag(&format!("live begin: league={league}"));
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("trade-live".into())
            .spawn(move || {
                let started = Instant::now();
                let res = fetch_live(&query, &league, chaos_to_ex, divine_to_ex);
                match &res {
                    Ok(q) => log_diag(&format!(
                        "live done: ok ms={} total={} priced={} unit={}",
                        started.elapsed().as_millis(),
                        q.total_matches,
                        q.priced_count,
                        q.unit
                    )),
                    Err(e) => log_diag(&format!(
                        "live done: err ms={} msg={e}",
                        started.elapsed().as_millis()
                    )),
                }
                let _ = tx.send(res);
            });
        if spawned.is_ok() {
            Self::Working(rx)
        } else {
            log_diag("live begin: thread spawn failed");
            Self::Notice("Could not start live lookup.".into())
        }
    }

    pub(super) fn poll(&mut self) -> bool {
        let Self::Working(rx) = self else {
            return false;
        };
        *self = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(Ok(q)) => {
                log_diag(&format!("live poll: Ready total={}", q.total_matches));
                Self::Ready(q)
            }
            Ok(Err(msg)) => {
                log_diag(&format!("live poll: Notice msg={msg}"));
                Self::Notice(msg)
            }
            Err(_) => {
                log_diag("live poll: Disconnected");
                Self::Notice("Live lookup stopped. Use View matches.".into())
            }
        };
        true
    }
}

fn parse_retry_after(status: u32, header: &str, now: i64) -> u32 {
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
        .unwrap_or(0)
        .min(3600);
    if status == 429 {
        seconds.max(60)
    } else {
        seconds
    }
}

/// Inspect GGG `X-Rate-Limit-*-State` headers (`hits:period:ban`) and return a
/// defensive cooldown (seconds) when the current window is at or near capacity.
fn parse_rate_state(rule_header: &str, state_header: &str) -> u32 {
    let mut pause = 0u32;
    // Match windows by period. Header order can differ, and an explicit
    // active ban is meaningful even when the companion rule is missing.
    for state in state_header.split(',') {
        let mut fields = state.trim().split(':').map(str::trim);
        let hits = fields.next().and_then(|n| n.parse::<u32>().ok());
        let period = fields.next().and_then(|n| n.parse::<u32>().ok());
        if let Some(ban) = fields.next().and_then(|n| n.parse::<u32>().ok()) {
            if ban > 0 {
                pause = pause.max(ban.min(3600));
                continue;
            }
        }
        let (Some(hits), Some(period)) = (hits, period) else {
            continue;
        };
        for rule in rule_header.split(',') {
            let mut r = rule.trim().split(':').map(str::trim);
            let Some(limit) = r.next().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            if limit > 0
                && hits >= limit
                && r.next().and_then(|n| n.parse::<u32>().ok()) == Some(period)
            {
                pause = pause.max(period.min(3600));
            }
        }
    }
    pause
}

fn note_pause(limiter: &Mutex<Limiter>, seconds: u32) {
    if seconds == 0 {
        return;
    }
    if let Ok(mut guard) = limiter.lock() {
        let target = Instant::now() + Duration::from_secs(seconds.into());
        guard.paused_until = Some(guard.paused_until.map_or(target, |old| old.max(target)));
    }
}

/// Strip PoE2 inline link markup such as `[ItemRarity|Rarity of Items]` -> `Rarity of Items`
/// and `[Evasion]` -> `Evasion`.
fn clean_mod_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            out.push('[');
            out.push_str(after);
            return out;
        };
        let inner = &after[..close];
        out.push_str(inner.rsplit_once('|').map_or(inner, |(_, label)| label));
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

unsafe fn query_header(req: *mut c_void, name: &str) -> String {
    let mut buf = [0u16; 512];
    let mut size = std::mem::size_of_val(&buf) as u32;
    if WinHttpQueryHeaders(
        req,
        WINHTTP_QUERY_CUSTOM,
        wide(name).as_ptr(),
        buf.as_mut_ptr().cast(),
        &mut size,
        null_mut(),
    ) == 0
    {
        return String::new();
    }
    String::from_utf16(buf.get(..size as usize / 2).unwrap_or(&[]))
        .unwrap_or_default()
        .trim_end_matches('\0')
        .trim()
        .to_owned()
}

fn append_body(data: &mut Vec<u8>, chunk: &[u8]) -> Result<(), String> {
    if chunk.len() > MAX_BODY.saturating_sub(data.len()) {
        return Err("Trade response too large. Use View matches.".into());
    }
    data.extend_from_slice(chunk);
    Ok(())
}

fn is_html_challenge(status: u32, content_type: &str, body: &str) -> bool {
    let ct = content_type.to_ascii_lowercase();
    let trimmed = body.trim_start();
    matches!(status, 403 | 503)
        || ct.contains("text/html")
        || trimmed.starts_with('<')
        || trimmed.starts_with("<!DOCTYPE")
}

fn request_json(
    limiter: &Mutex<Limiter>,
    method: &str,
    route: &str,
    body: Option<&str>,
) -> Result<Value, String> {
    {
        let mut guard = limiter
            .lock()
            .map_err(|_| "Rate limiter unavailable.".to_owned())?;
        let now = Instant::now();
        if let Some(until) = guard.paused_until.filter(|&u| now < u) {
            let secs = until.saturating_duration_since(now).as_secs().max(1);
            return Err(format!("Rate limited — wait {secs}s or use View matches."));
        }
        if guard
            .last_call
            .is_some_and(|last| now.saturating_duration_since(last) < MIN_SPACING)
        {
            return Err("Please wait a moment before fetching again.".into());
        }
        guard.last_call = Some(now);
    }
    let start = Instant::now();
    let remaining = || -> Result<i32, String> {
        let budget = Duration::from_secs(SECOND_LIMIT).saturating_sub(start.elapsed());
        if budget.as_millis() == 0 {
            return Err("Trade lookup timed out. Use View matches.".into());
        }
        Ok(budget.as_millis() as i32)
    };
    unsafe {
        let session = checked(WinHttpOpen(
            wide(AGENT).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 4000, 4500, 5000, 8000))?;
        let conn = checked(WinHttpConnect(session.0, wide(HOST).as_ptr(), 443, 0))?;
        let req = checked(WinHttpOpenRequest(
            conn.0,
            wide(method).as_ptr(),
            wide(route).as_ptr(),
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
        let headers = if body.is_some() {
            wide("Accept: application/json\r\nContent-Type: application/json\r\n")
        } else {
            wide("Accept: application/json\r\n")
        };
        let payload = body.map(str::as_bytes).unwrap_or(&[]);
        remaining()?;
        ok(WinHttpSendRequest(
            req.0,
            headers.as_ptr(),
            headers.len() as u32 - 1,
            if payload.is_empty() {
                null()
            } else {
                payload.as_ptr().cast()
            },
            payload.len() as u32,
            payload.len() as u32,
            0,
        ))?;
        remaining()?;
        ok(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        let mut size = 4u32;
        ok(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ))?;
        let retry = parse_retry_after(
            status,
            &query_header(req.0, "Retry-After"),
            chrono::Utc::now().timestamp(),
        );
        let rl_ip = query_header(req.0, "X-Rate-Limit-Ip");
        let rl_ip_state = query_header(req.0, "X-Rate-Limit-Ip-State");
        let ip_pause = parse_rate_state(&rl_ip, &rl_ip_state);
        let client_pause = parse_rate_state(
            &query_header(req.0, "X-Rate-Limit-Client"),
            &query_header(req.0, "X-Rate-Limit-Client-State"),
        );
        note_pause(limiter, retry.max(ip_pause).max(client_pause));
        log_diag(&format!(
            "live http: {method} status={status} ms={} rl={rl_ip} state={rl_ip_state}",
            start.elapsed().as_millis()
        ));
        let content_type = query_header(req.0, "Content-Type");
        let mut buf = [0u8; 16384];
        let mut data = Vec::new();
        loop {
            let left = remaining()?;
            opt(WINHTTP_OPTION_RECEIVE_TIMEOUT, left as u32)?;
            let mut read = 0u32;
            ok(WinHttpReadData(
                req.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ))?;
            if read == 0 {
                break;
            }
            append_body(&mut data, &buf[..read as usize])?;
        }
        let text = String::from_utf8(data).unwrap_or_default();
        if status == 429 {
            return Err("Rate limited by trade site — use View matches.".into());
        }
        if is_html_challenge(status, &content_type, &text) {
            return Err("Blocked by trade site check — use View matches.".into());
        }
        if status != 200 {
            return Err(format!(
                "Trade API unavailable (HTTP {status}). Use View matches."
            ));
        }
        serde_json::from_str(&text)
            .map_err(|_| "Unreadable trade response. Use View matches.".into())
    }
}

fn convert_to_exalted(
    amount: f64,
    currency: &str,
    chaos_to_ex: Option<f64>,
    divine_to_ex: Option<f64>,
) -> Option<f64> {
    if !(amount.is_finite() && amount > 0.) {
        return None;
    }
    match currency.trim().to_ascii_lowercase().as_str() {
        "exalted" | "exa" => Some(amount),
        "chaos" => chaos_to_ex
            .filter(|v| v.is_finite() && *v > 0.)
            .map(|r| amount * r),
        "divine" | "div" => divine_to_ex
            .filter(|v| v.is_finite() && *v > 0.)
            .map(|r| amount * r),
        _ => None,
    }
    .filter(|v| v.is_finite() && *v > 0.)
}

fn short_currency(currency: &str) -> String {
    match currency.trim().to_ascii_lowercase().as_str() {
        "exalted" => "ex".into(),
        "chaos" => "c".into(),
        "divine" => "div".into(),
        other => other.to_owned(),
    }
}

fn format_num(v: f64) -> String {
    let exact = v.to_string();
    if exact.len() <= 10 {
        exact
    } else {
        format!("≈{v:.3e}")
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let idx = p * (sorted.len() - 1) as f64;
    let lo = idx.floor() as usize;
    let hi = idx.ceil() as usize;
    let frac = idx - lo as f64;
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

pub(super) fn summarize(
    total_matches: usize,
    fetch_json: &Value,
    chaos_to_ex: Option<f64>,
    divine_to_ex: Option<f64>,
) -> Result<LiveQuote, String> {
    let entries = fetch_json
        .get("result")
        .and_then(Value::as_array)
        .ok_or("No comparable listings returned.")?;
    let mut items = Vec::new();
    for entry in entries.iter().take(MAX_FETCH) {
        let Some(price) = entry.pointer("/listing/price") else {
            continue;
        };
        let Some(amount) = price.get("amount").and_then(Value::as_f64) else {
            continue;
        };
        let Some(currency) = price.get("currency").and_then(Value::as_str) else {
            continue;
        };
        if !(amount.is_finite() && amount > 0.) {
            continue;
        }
        let key = currency.trim().to_ascii_lowercase();
        let currency = match key.as_str() {
            "exa" | "ex" => "exalted",
            "div" => "divine",
            "c" => "chaos",
            "" => continue,
            other => other,
        };
        let exalted = convert_to_exalted(amount, currency, chaos_to_ex, divine_to_ex);
        let name = entry
            .pointer("/item/name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let type_line = entry
            .pointer("/item/typeLine")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let title = if !name.is_empty() {
            name.to_owned()
        } else if !type_line.is_empty() {
            type_line.to_owned()
        } else {
            "Listing".into()
        };
        let ilvl = entry
            .pointer("/item/ilvl")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let first_mod = entry
            .pointer("/item/explicitMods/0")
            .and_then(|v| {
                v.as_str()
                    .or_else(|| v.get("description").and_then(Value::as_str))
            })
            .unwrap_or("");
        let detail = if !first_mod.is_empty() {
            clean_mod_text(first_mod)
        } else if ilvl > 0 {
            format!("iLvl {ilvl}")
        } else {
            String::new()
        };
        items.push(Listing {
            title,
            price_label: format!("{} {}", format_num(amount), short_currency(currency)),
            currency: currency.to_ascii_lowercase(),
            amount,
            exalted,
            detail,
        });
    }
    if items.is_empty() {
        return Err("No priced listings found for these filters.".into());
    }
    let (unit, low, median, high, priced_count) = statistics(&items);
    Ok(LiveQuote {
        fetched: chrono::Local::now().format("%H:%M").to_string(),
        total_matches,
        unit,
        low,
        median,
        high,
        priced_count,
        items,
        page: 0,
        rates: [chaos_to_ex, divine_to_ex],
    })
}

impl LiveQuote {
    // Reprice the same asks locally when manual or hourly rates change or expire.
    pub(super) fn reprice(&mut self, rates: [Option<f64>; 2]) {
        if self.rates == rates {
            return;
        }
        self.rates = rates;
        for row in &mut self.items {
            row.exalted = convert_to_exalted(row.amount, &row.currency, rates[0], rates[1]);
        }
        (
            self.unit,
            self.low,
            self.median,
            self.high,
            self.priced_count,
        ) = statistics(&self.items);
    }
}

fn statistics(items: &[Listing]) -> (String, f64, f64, f64, usize) {
    // Use Exalted when every listing converts cleanly; otherwise fall back to
    // the most common listing currency so we never mix incompatible units.
    let all_ex = items.iter().all(|l| l.exalted.is_some());
    let (unit, mut values): (String, Vec<f64>) = if all_ex {
        (
            "Exalted".into(),
            items.iter().filter_map(|l| l.exalted).collect(),
        )
    } else {
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for l in items {
            *counts.entry(&l.currency).or_insert(0) += 1;
        }
        let dominant = counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)))
            .map(|(k, _)| k.to_owned())
            .unwrap_or_default();
        let vals = items
            .iter()
            .filter(|l| l.currency == dominant)
            .map(|l| l.amount)
            .collect();
        let label = match dominant.as_str() {
            "exalted" => "Exalted".into(),
            "chaos" => "Chaos".into(),
            "divine" => "Divine".into(),
            other => other.to_owned(),
        };
        (label, vals)
    };
    values.sort_by(f64::total_cmp);
    let low = percentile(&values, 0.25);
    let median = percentile(&values, 0.50);
    let high = percentile(&values, 0.75);
    let priced_count = values.len();
    (unit, low, median, high, priced_count)
}

// The total may be absent. Count unique IDs before limiting this manual fetch.
fn search_batch(search: &Value) -> Result<(usize, Vec<&str>), String> {
    let mut seen = std::collections::HashSet::new();
    let mut ids = Vec::with_capacity(MAX_FETCH);
    for id in search
        .get("result")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && seen.insert(id)
            && ids.len() < MAX_FETCH
        {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err("No live matches — lower % or uncheck mods.".into());
    }
    let total = search
        .get("total")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or_default();
    Ok((total.max(seen.len()), ids))
}

// A sold listing can be missing. Keep the search order across local pages,
// never using a foreign or repeated listing to fill a gap or skew the median.
fn match_batch(ids: &[&str], fetched: &mut Value) -> Result<(), String> {
    let rows = fetched
        .get_mut("result")
        .and_then(Value::as_array_mut)
        .ok_or("No comparable listings returned.")?;
    let mut ordered = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(row) = rows
            .iter_mut()
            .find(|row| row.get("id").and_then(Value::as_str) == Some(*id))
        {
            ordered.push(row.take());
        }
    }
    if ordered.is_empty() {
        return Err("Listings changed. Refresh to check again.".into());
    }
    *rows = ordered;
    Ok(())
}

fn fetch_live(
    query: &Value,
    league: &str,
    chaos_to_ex: Option<f64>,
    divine_to_ex: Option<f64>,
) -> Result<LiveQuote, String> {
    let search_route = format!("/api/trade2/search/poe2/{}", crate::trade::encode(league));
    let payload = query.to_string();
    let search = request_json(&SEARCH_LIMITER, "POST", &search_route, Some(&payload))?;
    let query_id = search
        .get("id")
        .and_then(Value::as_str)
        .ok_or("Trade search returned no query ID.")?;
    let (total_matches, ids) = search_batch(&search)?;
    let fetch_route = format!(
        "/api/trade2/fetch/{}?query={}",
        ids.join(","),
        crate::trade::encode(query_id)
    );
    let mut fetched = request_json(&FETCH_LIMITER, "GET", &fetch_route, None)?;
    match_batch(&ids, &mut fetched)?;
    summarize(total_matches, &fetched, chaos_to_ex, divine_to_ex)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn manual_refresh_allows_two_then_counts_down_with_a_sixty_second_cap() {
        let mut pace = RefreshPace::default();
        let mut now = Instant::now();
        assert_eq!(pace.remaining(now), 0);
        pace.accepted(now);
        assert_eq!(pace.remaining(now), 0);
        now += MIN_SPACING;
        for wait in [15, 30, 60, 60, 60] {
            pace.accepted(now);
            assert_eq!(pace.remaining(now), wait);
            assert_eq!(pace.remaining(now + Duration::from_millis(999)), wait);
            now += Duration::from_secs(wait);
            assert_eq!(pace.remaining(now - Duration::from_nanos(1)), 1);
            assert_eq!(pace.remaining(now), 0);
        }
    }

    #[test]
    fn manual_refresh_resets_after_two_minutes_since_last_acceptance() {
        let mut pace = RefreshPace::default();
        let mut now = Instant::now();
        pace.accepted(now);
        now += MIN_SPACING;
        pace.accepted(now);
        now += Duration::from_millis(119_999);
        pace.accepted(now);
        assert_eq!(pace.remaining(now), 30);
        // Reading the countdown must not restart the inactivity clock.
        assert_eq!(pace.remaining(now + Duration::from_secs(29)), 1);
        now += Duration::from_secs(120);
        pace.accepted(now);
        assert_eq!(pace.remaining(now), 0);
        now += MIN_SPACING;
        pace.accepted(now);
        assert_eq!(pace.remaining(now), 15);
    }

    #[test]
    fn rate_limit_and_retry_headers_are_bounded_and_ignore_ok() {
        assert_eq!(parse_retry_after(200, "120", 0), 0);
        assert_eq!(parse_retry_after(429, "", 0), 60);
        assert_eq!(parse_retry_after(429, "999999", 0), 3600);
        assert_eq!(parse_rate_state("5:10:60", "5:10:0"), 10);
        assert_eq!(parse_rate_state("5:10:60", "3:10:0"), 0);
        assert_eq!(parse_rate_state("5:10:60", "5:10:9999"), 3600);
    }

    #[test]
    fn respect_long_and_reordered_windows_and_independent_bans() {
        let rules = "5:10:60,100:300:600";
        assert_eq!(parse_rate_state(rules, "100:300:0,1:10:0"), 300);
        assert_eq!(parse_rate_state(rules, "9:300:0,1:10:0"), 0);
        assert_eq!(parse_rate_state(rules, "1:10:0, 100:300:0"), 300);
        assert_eq!(parse_rate_state("", "2:30:180"), 180);
        assert_eq!(parse_rate_state(rules, "5:10:0,2:300:240"), 240);
    }

    #[test]
    fn detects_html_and_cloudflare_challenge_responses() {
        assert!(is_html_challenge(403, "application/json", "{}"));
        assert!(is_html_challenge(
            503,
            "text/html",
            "<html>Just a moment</html>"
        ));
        assert!(is_html_challenge(200, "text/html; charset=utf-8", "ok"));
        assert!(is_html_challenge(
            200,
            "application/json",
            "<!DOCTYPE html>"
        ));
        assert!(!is_html_challenge(
            200,
            "application/json",
            r#"{"result":[]}"#
        ));
    }

    #[test]
    fn summarizes_mixed_currency_listings_with_rates_and_fallback() {
        let fetched = json!({
            "result": [
                {"item": {"name": "A", "ilvl": 82, "explicitMods": ["+90 to maximum Life"]}, "listing": {"price": {"amount": 10, "currency": "exalted"}}},
                {"item": {"name": "B", "ilvl": 82}, "listing": {"price": {"amount": 2, "currency": "chaos"}}},
                {"item": {"name": "C", "ilvl": 83}, "listing": {"price": {"amount": 30, "currency": "exalted"}}},
                {"item": {"name": "D", "ilvl": 84}, "listing": {"price": {"amount": 1, "currency": "divine"}}}
            ]
        });
        // With rates: 10, 20, 30, 100 ex -> median = 25, Q1 = 17.5, Q3 = 47.5
        let q = summarize(42, &fetched, Some(10.), Some(100.)).unwrap();
        assert_eq!(q.total_matches, 42);
        assert_eq!(q.unit, "Exalted");
        assert_eq!(q.priced_count, 4);
        assert!((q.median - 25.).abs() < 1e-9);
        assert!((q.low - 17.5).abs() < 1e-9);
        assert!((q.high - 47.5).abs() < 1e-9);
        assert_eq!(q.items.len(), 4);

        // Without rates: falls back to dominant currency (exalted: 10, 30 -> median = 20)
        let q = summarize(42, &fetched, None, None).unwrap();
        assert_eq!(q.unit, "Exalted");
        assert_eq!(q.priced_count, 2);
        assert!((q.median - 20.).abs() < 1e-9);
    }

    #[test]
    fn summarizes_poe2_object_explicit_mods_and_string_mods() {
        let fetched = json!({
            "result": [
                {
                    "item": {
                        "name": "",
                        "typeLine": "Aqua Ruby Ring of the Hydra",
                        "ilvl": 79,
                        "explicitMods": [
                            {"description": "+73 to maximum Mana", "domain": "explicit"}
                        ]
                    },
                    "listing": {"price": {"amount": 1, "currency": "exalted"}}
                }
            ]
        });
        let q = summarize(10000, &fetched, None, None).unwrap();
        assert_eq!(q.items[0].title, "Aqua Ruby Ring of the Hydra");
        assert_eq!(q.items[0].detail, "+73 to maximum Mana");
        assert_eq!(q.items[0].price_label, "1 ex");
    }

    #[test]
    fn refresh_excludes_old_and_duplicate_rows_and_preserves_search_order() {
        let ids: Vec<_> = (0..26).map(|i| format!("new-{i}")).collect();
        let mut search = json!({"result": ids});
        search["result"]
            .as_array_mut()
            .unwrap()
            .insert(0, json!("new-0"));
        let (total, batch) = search_batch(&search).unwrap();
        assert_eq!((total, batch.len(), batch[9]), (26, 10, "new-9"));
        let row = |id: &str, price: u32| json!({"id": id, "listing": {"price": {"currency": "exalted", "amount": price}}});
        let mut fetched = json!({"result": [
            row("old", 555), row("new-9", 9), row("new-9", 555),
            row("new-0", 1), row("new-10", 555), null, row("new-7", 7), row("new-3", 3)
        ]});
        match_batch(&batch, &mut fetched).unwrap();
        let q = summarize(total, &fetched, None, None).unwrap();
        assert_eq!((q.page, q.items.len(), q.median), (0, 4, 5.));
        assert_eq!(q.items[PAGE_SIZE].amount, 9.);
        assert!(match_batch(&batch, &mut json!({"result":[row("old", 9)]})).is_err());
        assert!(search_batch(&json!({"result":["", null, "old,bad"]})).is_err());
    }

    #[test]
    fn paging_keeps_all_asks_and_repricing_never_mixes_units() {
        let rows: Vec<_> = (0..11).map(|i| json!({"listing":{"price":{"amount":if i==0 {0.001} else {1.0},"currency":if i==0 {" div "} else {"exalted"}}}})).collect();
        let mut state = State::Ready(summarize(99, &json!({"result": rows}), None, None).unwrap());
        state.page(99);
        let State::Ready(q) = &mut state else {
            unreachable!()
        };
        assert_eq!((q.page, q.items.len(), q.priced_count), (3, 10, 9));
        assert_eq!(q.items[0].price_label, "0.001 div");
        q.reprice([None, Some(200.)]);
        assert_eq!(q.priced_count, 10);
        q.reprice([None, None]);
        assert_eq!(q.priced_count, 9);
        state.page(-99);
        assert!(matches!(state,State::Ready(q) if q.page==0));
    }

    #[test]
    fn summarize_rejects_empty_or_unpriced_results() {
        assert!(summarize(0, &json!({"result": []}), None, None).is_err());
        assert!(summarize(1, &json!({"result": [{"item": {"name": "X"}}]}), None, None).is_err());
    }

    #[test]
    fn cleans_poe2_inline_markup_and_isolates_search_fetch_limiters() {
        assert_eq!(
            clean_mod_text("14% increased [ItemRarity|Rarity of Items] found"),
            "14% increased Rarity of Items found"
        );
        assert_eq!(
            clean_mod_text("Adds 7 to 11 [Fire] damage to [Attack|Attacks]"),
            "Adds 7 to 11 Fire damage to Attacks"
        );
        assert_eq!(clean_mod_text("Unclosed [Tag"), "Unclosed [Tag");
        let search = Mutex::new(Limiter::default());
        let fetch = Mutex::new(Limiter::default());
        note_pause(&search, 10);
        assert!(search.lock().unwrap().paused_until.is_some());
        assert!(fetch.lock().unwrap().paused_until.is_none());
    }
}
