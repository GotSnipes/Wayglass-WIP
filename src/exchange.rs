//! Public hourly trades, no account, character or item data in requests.
//! https://www.pathofexile.com/developer/docs/reference#currency-exchange
//!
//! exchange.tsv holds English name<TAB>base item ID facts, © Grinding Gear Games.
//! Of 559 entries, 546 were matched against
//! the 2026-12-28 https://repoe-fork.github.io/poe2/base_items.json snapshot
//! (SHA-256 52F789882FDF7A8EC81A2E937C42C15D7AD7D14AFC74DB9D4CF5E93D709491FC).
//! The 11 later names (Vizoma, Idols, Gazes and Essences) match the English
//! BaseType and Metadata entries on https://poe2db.tw/us/Soul_Core_of_Vizoma,
//! /us/{Bat,Hawk,Panther,Stoat}_Idol and /us/{Amanamus,Kurgals,Tecrods,Ulamans}_Gaze.
//! Essence references: /us/Bloodbound_Essence and /us/Essence_of_the_Sanguar.
//! These eleven trade IDs were verified in GGG hourly digest 1798740000.
//! Two more entries use /us/Call_of_the_Shadows and /us/Lesser_Charging_Rune.
//! Currency IDs also present in the Path of Building Community's currency table
//! were cross-checked against that table. Ambiguous quest items are excluded.
//! https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2/blob/dev/src/Data/CurrencyNames.lua
//! SHA-256 3523C373D328AE103527DD9C23714BC44FDD1D331F504E0BCA45594507FC7246
use crate::{http, stone::valid_league};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, MutexGuard, TryLockError},
    time::{Duration, Instant},
};

const EX: &str = "Metadata/Items/Currency/CurrencyAddModToRare";
const CHAOS: &str = "Metadata/Items/Currency/CurrencyRerollRare";
const DIV: &str = "Metadata/Items/Currency/CurrencyModValues";
const BASES: [&str; 3] = [EX, CHAOS, DIV];
const NAMES: &str = include_str!("../data/trade/exchange.tsv");
const HOUR: i64 = 3600;
const NO_RATES: &str = "No hourly exchange rates for this league.";
const BAD_DATA: &str = "Incomplete GGG exchange data.";
const STALE: &str = "Latest complete exchange hour unavailable.";

#[derive(Debug, Clone)]
pub struct Quote {
    pub exalted: Option<f64>,
    pub chaos: Option<f64>,
    pub divine: Option<f64>,
    /// Actual hourly trades (item units, currency units) in Exalted, Chaos,
    /// Divine order. Identity and untraded pairs never produce a direct row.
    pub direct: [Option<(u64, u64)>; 3],
    /// Exalted per unit of each currency in the same hour, when convertible.
    pub basis: [Option<f64>; 3],
    /// Total units of this item exchanged in all its pairs in the hour.
    pub volume: Option<f64>,
    pub period: String,
    pub source: String,
}

#[derive(Debug, Clone)]
pub struct Rates {
    pub exalted_per_divine: f64,
    pub exalted_per_chaos: f64,
    pub period: String,
}

fn lookup(name: &str) -> Option<&'static str> {
    let name = name.trim();
    NAMES.lines().find_map(|s| {
        let (item, id) = s.split_once('\t')?;
        item.eq_ignore_ascii_case(name).then_some(id)
    })
}

pub fn supports(name: &str) -> bool {
    lookup(name).is_some()
}

/// Only fixed stash slots identify the exchange variant of these ambiguous
/// labels. Keep them out of general searches, clipboard and manual assignment.
/// https://poe2db.tw/us/Expedition_Logbook and /us/An_Audience_with_the_King
pub(super) fn stash_id(name: &str) -> Option<&'static str> {
    match name {
        "Expedition Logbook" => Some("Metadata/Items/Expedition/Expedition2Logbook"),
        "An Audience with the King" => {
            Some("Metadata/Items/MapFragments/CurrencyRitualBossFragment")
        }
        _ => lookup(name),
    }
}

/// For typed searches only. Keep pasted item and feed lookups exact.
pub(super) fn resolve_name(text: &str) -> Option<&'static str> {
    let query = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    if query.is_empty() {
        return None;
    }
    let names = || {
        NAMES
            .lines()
            .filter_map(|line| line.split_once('\t').map(|(name, _)| name))
    };
    if let Some(exact) = names().find(|name| name.eq_ignore_ascii_case(&query)) {
        return Some(exact);
    }
    let singular = query
        .split_whitespace()
        .map(|word| match word {
            "orbs" | "runes" | "omens" | "catalysts" | "shards" | "splinters" | "essences"
            | "keys" | "idols" | "cores" | "alloys" => &word[..word.len() - 1],
            _ => word,
        })
        .collect::<Vec<_>>()
        .join(" ");
    if let Some(exact) = names().find(|name| name.eq_ignore_ascii_case(&singular)) {
        return Some(exact);
    }
    let mut matches = names().filter(|name| name.to_ascii_lowercase().contains(&singular));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

#[derive(Deserialize)]
struct History {
    next_change_id: i64,
    markets: Vec<Market>,
}

#[derive(Deserialize)]
struct Market {
    league: String,
    market_id: String,
    market_pair: [String; 2],
    volume_traded: HashMap<String, u64>,
}

#[derive(Default)]
struct Activity {
    total: u64,
    // (units of the item, units of the major currency) for each direct pair.
    pairs: [Option<(u64, u64)>; 3],
}

#[derive(Default)]
struct League {
    by_id: HashMap<String, Activity>,
}

impl League {
    fn pair(&self, from: usize, to: usize) -> Option<f64> {
        let (units, value) = self.by_id.get(BASES[from])?.pairs[to]?;
        Some(value as f64 / units as f64)
    }

    // Prefer the two same-hour Exalted rates, for a consistent common unit.
    // When one of those markets has no trades, use a direct pair or a single
    // hop through the remaining currency. Do not invent a missing side.
    fn convert(&self, from: usize, to: usize) -> Option<f64> {
        if from == to {
            return Some(1.0);
        }
        if from != 0 && to != 0 {
            if let (Some(a), Some(b)) = (self.pair(from, 0), self.pair(to, 0)) {
                return Some(a / b);
            }
        }
        self.pair(from, to).or_else(|| {
            let via = 3 - from - to;
            Some(self.pair(from, via)? * self.pair(via, to)?)
        })
    }

    fn rates(&self, period: &str) -> Result<Rates, String> {
        Ok(Rates {
            exalted_per_divine: self.convert(2, 0).ok_or(NO_RATES)?,
            exalted_per_chaos: self.convert(1, 0).ok_or(NO_RATES)?,
            period: period.into(),
        })
    }

    fn basis(&self) -> [Option<f64>; 3] {
        [Some(1.0), self.convert(1, 0), self.convert(2, 0)]
    }

    fn quote(&self, id: &str, period: &str) -> Result<Quote, String> {
        let item = self
            .by_id
            .get(id)
            .ok_or("No market for this item in this hour.")?;
        // Choose the most traded direct reference by item units, so a tiny
        // outlier pair does not dictate the estimate in a different unit.
        let anchor = BASES
            .iter()
            .position(|&base| base == id)
            .filter(|_| item.total > 0)
            .map(|i| (i, 1.0))
            .or_else(|| {
                item.pairs
                    .iter()
                    .copied()
                    .enumerate()
                    .filter_map(|(i, pair)| pair.map(|(n, v)| (i, n, v)))
                    .max_by_key(|&(i, n, _)| (n, std::cmp::Reverse(i)))
                    .map(|(i, units, value)| (i, value as f64 / units as f64))
            });
        let price = |to| {
            let (base, value) = anchor?;
            Some(value * self.convert(base, to)?)
        };
        Ok(Quote {
            exalted: price(0),
            chaos: price(1),
            divine: price(2),
            direct: item.pairs,
            basis: self.basis(),
            volume: Some(item.total as f64),
            period: period.into(),
            source: "GGG exchange".into(),
        })
    }
}

struct Snapshot {
    period: String,
    leagues: HashMap<String, League>,
}

impl Snapshot {
    fn parse(hour: i64, text: &str) -> Result<Self, String> {
        let data: History = serde_json::from_str(text).map_err(|_| BAD_DATA)?;
        // An unchanged cursor means the hour is not published. It must not be
        // treated as a zero-volume market or cause a retry before the boundary.
        if data.next_change_id != hour + HOUR {
            return Err(STALE.into());
        }
        let period = DateTime::<Utc>::from_timestamp(hour, 0)
            .ok_or(STALE)?
            .format("%d %b %H:00 UTC")
            .to_string();
        let mut leagues = HashMap::<String, League>::new();
        let mut seen = HashSet::new();
        let mut invalid = HashSet::new();
        for row in data.markets {
            let [a, b] = &row.market_pair;
            let v = &row.volume_traded;
            // Invalid or repeated pairs invalidate that league's volume only.
            let pair = if a < b { (a, b) } else { (b, a) };
            if a == b
                || a.is_empty()
                || b.is_empty()
                || row.market_id != format!("{a}|{b}")
                || !seen.insert((row.league.clone(), pair.0.clone(), pair.1.clone()))
                || v.len() != 2
                || !v.contains_key(a)
                || !v.contains_key(b)
                || (v[a] == 0) != (v[b] == 0)
            {
                invalid.insert(row.league);
                continue;
            }
            let league = leagues.entry(row.league.clone()).or_default();
            for (item, currency) in [(a, b), (b, a)] {
                let activity = league.by_id.entry(item.clone()).or_default();
                if let Some(total) = activity
                    .total
                    .checked_add(v[item])
                    .filter(|&n| n <= 1 << 53)
                {
                    activity.total = total;
                } else {
                    invalid.insert(row.league.clone());
                    break;
                }
                if v[item] != 0 {
                    if let Some(i) = BASES.iter().position(|&id| id == currency) {
                        activity.pairs[i] = Some((v[item], v[currency]));
                    }
                }
            }
        }
        for league in invalid {
            leagues.remove(&league);
        }
        Ok(Self { period, leagues })
    }

    fn league(&self, league: &str) -> Result<&League, String> {
        self.leagues.get(league).ok_or_else(|| NO_RATES.into())
    }
}

fn last_hour(now: i64) -> i64 {
    now.div_euclid(HOUR) * HOUR - HOUR
}

type Cached = Result<Arc<Snapshot>, String>;

struct Entry {
    hour: i64,
    result: Cached,
    retry_after: Option<Instant>,
}

impl Entry {
    fn new(hour: i64, result: Cached, now: Instant) -> Self {
        // Only a transport failure or a temporary HTTP status may be retried.
        // A successful cursor response (including stream end), 429 or malformed
        // data must stay cached until the next UTC hour.
        let transient = result.as_ref().err().is_some_and(|why| {
            why.starts_with("Network error ")
                || why.starts_with("Exchange paused by server.")
                || matches!(
                    why.as_str(),
                    "Price service unavailable (HTTP 408)."
                        | "Price service unavailable (HTTP 500)."
                        | "Price service unavailable (HTTP 502)."
                        | "Price service unavailable (HTTP 503)."
                        | "Price service unavailable (HTTP 504)."
                )
        });
        Self {
            hour,
            result,
            retry_after: transient.then(|| now + Duration::from_secs(60)),
        }
    }

    fn can_retry(&self, now: Instant) -> bool {
        self.retry_after.is_some_and(|at| now >= at)
    }
}

static CACHE: Mutex<Option<Entry>> = Mutex::new(None);
const CACHE_WAIT: Duration = Duration::from_secs(25);
const BUSY: &str = "Network error (hourly request busy).";

// Workers only. A stalled HTTP request must not strand other workers.
fn wait_for_cache(
    cache: &Mutex<Option<Entry>>,
    timeout: Duration,
) -> Result<MutexGuard<'_, Option<Entry>>, String> {
    let start = Instant::now();
    loop {
        match cache.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::Poisoned(_)) => return Err(BAD_DATA.into()),
            Err(TryLockError::WouldBlock) => {
                let remaining = timeout.saturating_sub(start.elapsed());
                if remaining.is_zero() {
                    return Err(BUSY.into());
                }
                std::thread::sleep(remaining.min(Duration::from_millis(25)));
            }
        }
    }
}

/// Only the explicit Check rates button may release a failed request early.
/// Never wait for an in-flight worker from the UI thread.
pub fn retry() {
    if let Ok(mut cache) = CACHE.try_lock() {
        if cache
            .as_ref()
            .is_some_and(|entry| entry.can_retry(Instant::now()))
        {
            *cache = None;
        }
    }
}

// One shared on-demand snapshot for every item and league. This runs only
// on worker threads. No automatic retries, background refresh or polling.
fn load(league: &str) -> Cached {
    if !valid_league(league) {
        return Err("Choose a trade league first.".into());
    }
    load_cached(
        &CACHE,
        || last_hour(Utc::now().timestamp()),
        |hour| {
            http::get(hour)
                .and_then(|body| Snapshot::parse(hour, &body))
                .map(Arc::new)
        },
    )
}

// Only workers call this. Keep the lock through the fetch so an overlapping
// Price Check and Value request share the result, including a cached 429.
// The UI's explicit retry uses try_lock and never waits on this worker.
fn load_cached(
    cache: &Mutex<Option<Entry>>,
    current: impl Fn() -> i64,
    fetch: impl FnOnce(i64) -> Cached,
) -> Cached {
    let hour = current();
    let mut cache = wait_for_cache(cache, CACHE_WAIT)?;
    if current() != hour {
        return Err(STALE.into());
    }
    if let Some(entry) = cache.as_ref().filter(|e| e.hour == hour) {
        return entry.result.clone();
    }
    let result = fetch(hour);
    if current() != hour {
        return Err(STALE.into());
    }
    *cache = Some(Entry::new(hour, result.clone(), Instant::now()));
    result
}

pub fn quote(league: &str, name: &str) -> Result<Quote, String> {
    let id = lookup(name).ok_or("Item is outside the exchange catalogue.")?;
    let snapshot = load(league)?;
    snapshot.league(league)?.quote(id, &snapshot.period)
}

/// One local look-up per slot, against the very same snapshot as Value Check.
/// No names or amounts reach the server. Preserve input order and missing rows.
pub(super) struct Batch {
    pub period: String,
    pub basis: [Option<f64>; 3],
    pub unit_ex: Vec<Option<f64>>,
}

pub(super) fn batch<'a>(
    league: &str,
    names: impl Iterator<Item = &'a str>,
) -> Result<Batch, String> {
    let snapshot = load(league)?;
    let book = snapshot.league(league)?;
    Ok(book.batch(&snapshot.period, names))
}

impl League {
    fn batch<'a>(&self, period: &str, names: impl Iterator<Item = &'a str>) -> Batch {
        let basis = self.basis();
        let unit_ex = names
            .map(|name| {
                if name.is_empty() {
                    return None;
                }
                let id = stash_id(name)?;
                if let Some(i) = BASES.iter().position(|&base| base == id) {
                    return basis[i]; // Exalted is always worth itself, even in a thin market.
                }
                self.quote(id, period).ok()?.exalted
            })
            .collect();
        Batch {
            period: period.into(),
            basis,
            unit_ex,
        }
    }
}

/// On an incomplete conversion table, recover only this hour's already
/// cached item statistics. Never initiate another request from this path.
pub(super) fn cached_item(league: &str, name: &str, request_hour: i64) -> Result<Quote, String> {
    let id = lookup(name).ok_or("Item is outside the exchange catalogue.")?;
    let cache = wait_for_cache(&CACHE, CACHE_WAIT)?;
    let entry = cache
        .as_ref()
        .filter(|e| e.hour.div_euclid(HOUR) + 1 == request_hour)
        .ok_or(STALE)?;
    let snapshot = entry.result.as_ref().map_err(Clone::clone)?;
    snapshot.league(league)?.quote(id, &snapshot.period)
}

// A manual order can need both a reference price and cross rates. Pin the
// same snapshot for both, even if the hour turns while the UI is waiting.
pub fn order(
    league: &str,
    name: Option<&str>,
) -> Result<(Result<Rates, String>, Option<Result<Quote, String>>), String> {
    let snapshot = load(league)?;
    let book = snapshot.league(league)?;
    let quote = name
        .and_then(lookup)
        .map(|id| book.quote(id, &snapshot.period));
    Ok((book.rates(&snapshot.period), quote))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    const RUNE: &str = "Metadata/Items/SoulCores/RuneLifeGreater";
    const START: i64 = 1_798_416_000;

    fn row(league: &str, first: &str, a: u64, second: &str, b: u64) -> Value {
        json!({
            "league": league,
            "market_id": format!("{first}|{second}"),
            "market_pair": [first, second],
            "volume_traded": {(first): a, (second): b},
            "highest_stock": {(first): 123, (second): 456}
        })
    }
    fn sample(rows: Vec<Value>) -> Snapshot {
        let doc = json!({"next_change_id": START + HOUR, "markets":rows}).to_string();
        Snapshot::parse(START, &doc).unwrap()
    }

    #[test]
    fn batch_pins_one_league_and_preserves_missing_and_duplicate_slots() {
        let book = sample(vec![
            row("Trade", CHAOS, 2, EX, 50),
            row("Trade", DIV, 1, CHAOS, 16),
            row("Trade", RUNE, 20, DIV, 1),
            row("Trade", RUNE, 1, EX, 400),
            row("Other", RUNE, 1, EX, 99),
        ]);
        let names = [
            "Divine Orb",
            "Greater Body Rune",
            "Unknown",
            " Chaos Orb ",
            "Exalted Orb",
            "Greater Body Rune",
        ];
        let b = book
            .league("Trade")
            .unwrap()
            .batch(&book.period, names.into_iter());
        assert_eq!(b.period, book.period);
        assert_eq!(b.basis, [Some(1.), Some(25.), Some(400.)]);
        assert_eq!(
            b.unit_ex,
            [Some(400.), Some(20.), None, Some(25.), Some(1.), Some(20.)]
        );
        let other = book
            .league("Other")
            .unwrap()
            .batch(&book.period, names.into_iter());
        assert_eq!(other.basis, [Some(1.), None, None]);
        assert_eq!(
            other.unit_ex,
            [None, Some(99.), None, None, Some(1.), Some(99.)]
        );
    }

    #[test]
    fn batch_never_assumes_an_absent_or_zero_trade_is_a_sale() {
        let book = sample(vec![
            row("Trade", RUNE, 0, CHAOS, 0),
            row("Trade", DIV, 1, CHAOS, 16),
        ]);
        let b = book.league("Trade").unwrap().batch(
            &book.period,
            [
                "Exalted Orb",
                "Divine Orb",
                "Greater Body Rune",
                "Breach Splinter",
            ]
            .into_iter(),
        );
        assert_eq!(b.unit_ex, [Some(1.), None, None, None]);
    }

    #[test]
    fn busy_worker_times_out_without_mutating_the_cache() {
        let cache = Mutex::new(None);
        let held = cache.lock().unwrap();
        assert_eq!(
            wait_for_cache(&cache, Duration::ZERO).err().as_deref(),
            Some(BUSY)
        );
        drop(held);
        assert!(wait_for_cache(&cache, Duration::ZERO).unwrap().is_none());
    }

    #[test]
    fn overlapping_workers_share_one_failure_and_do_not_retry_next_hour_implicitly() {
        let cache = Mutex::new(None);
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| {
                    start.wait();
                    let result = load_cached(
                        &cache,
                        || START,
                        |_| {
                            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            Err("HTTP 429".into())
                        },
                    );
                    assert_eq!(result.err().as_deref(), Some("HTTP 429"));
                });
            }
        });
        assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
        let current = std::cell::Cell::new(START);
        let stale = load_cached(
            &cache,
            || current.replace(START + HOUR),
            |_| panic!("stale fetch"),
        );
        assert_eq!(stale.err().as_deref(), Some(STALE));
    }

    #[test]
    fn cached_item_keeps_volume_without_a_full_conversion_table() {
        let book = sample(vec![
            row("Partial", RUNE, 5, EX, 15),
            row("Partial", RUNE, 2, "other", 4),
            row("Volume only", RUNE, 4, "other", 6),
        ]);
        assert!(book.league("Partial").unwrap().rates(&book.period).is_err());
        let current = START.div_euclid(HOUR) + 1;
        let entry = Entry::new(START, Ok(Arc::new(book)), Instant::now());
        let previous = CACHE.lock().unwrap().replace(entry);
        // Capture all results and restore the previous state before asserting.
        let name = "Greater Body Rune";
        let known = cached_item("Partial", name, current);
        let volume = cached_item("Volume only", name, current);
        let old = cached_item("Partial", name, current - 1);
        let next = cached_item("Partial", name, current + 1);
        let absent = cached_item("Other", name, current);
        *CACHE.lock().unwrap() = previous;

        let known = known.unwrap();
        assert_eq!(known.volume, Some(7.));
        assert_eq!(known.exalted, Some(3.));
        assert_eq!((known.chaos, known.divine), (None, None));
        let q = volume.unwrap();
        assert_eq!(q.volume, Some(4.));
        assert_eq!((q.exalted, q.chaos, q.divine), (None, None, None));
        assert!(old.is_err() && next.is_err() && absent.is_err());
    }

    #[test]
    fn soul_core_of_vizoma_prices_from_the_highest_volume_market() {
        let id = "Metadata/Items/SoulCores/SoulCoreVision";
        let book = sample(vec![
            row("Trade", CHAOS, 2, EX, 40),
            row("Trade", id, 3, EX, 30),
            row("Trade", id, 5, CHAOS, 6),
            row("Trade", id, 0, DIV, 0),
        ]);
        let batch = book
            .league("Trade")
            .unwrap()
            .batch(&book.period, ["Soul Core of Vizoma"].into_iter());
        assert_eq!(batch.unit_ex, [Some(24.)]);
    }

    #[test]
    fn copied_idols_and_gazes_match_their_exchange_identity() {
        for (name, suffix) in [
            ("Bat Idol", "IdolBat"),
            ("Hawk Idol", "IdolHawk"),
            ("Stoat Idol", "IdolStoat"),
            ("Panther Idol", "IdolPanther"),
            ("Amanamu's Gaze", "AmanamusGaze"),
            ("Kurgal's Gaze", "KurgalsGaze"),
            ("Tecrod's Gaze", "TecrodsGaze"),
            ("Ulaman's Gaze", "UlamansGaze"),
        ] {
            let expected = format!("Metadata/Items/SoulCores/{suffix}");
            assert_eq!(lookup(name), Some(expected.as_str()));
            for rarity in ["Normal", "Currency"] {
                let text = format!(
                    "Item Class: Soul Cores\nRarity: {rarity}\n{name}\n--------\nStack Size: 1/10"
                );
                let item = crate::trade::parse(&text).unwrap();
                assert_eq!(item.base, name);
                assert_eq!(lookup(&item.base), Some(expected.as_str()));
            }
        }
    }

    #[test]
    fn only_preset_slots_resolve_ambiguous_exchange_variants() {
        let log = "Metadata/Items/Expedition/Expedition2Logbook";
        let king = "Metadata/Items/MapFragments/CurrencyRitualBossFragment";
        let book = sample(vec![
            row("Trade", log, 2, EX, 6),
            row("Trade", king, 1, EX, 7),
        ]);
        let slots = ["Expedition Logbook", "An Audience with the King"];
        for (name, id) in slots.into_iter().zip([log, king]) {
            assert_eq!(stash_id(name), Some(id));
            assert!(!NAMES.lines().any(|line| line.ends_with(id)));
            assert!(!supports(name));
            assert_eq!(resolve_name(name), None);
        }
        assert_eq!(stash_id("Quest Expedition Logbook"), None);
        let batch = book
            .league("Trade")
            .unwrap()
            .batch(&book.period, slots.into_iter());
        assert_eq!(batch.unit_ex, [Some(3.), Some(7.)]);
        assert_eq!(
            lookup("Call of the Shadows"),
            Some("Metadata/Items/Pinnacle/RitualPinnacleEffigyPiece")
        );
        assert_eq!(
            lookup("Lesser Charging Rune"),
            Some("Metadata/Items/SoulCores/RuneWard2Lesser")
        );
    }

    #[test]
    fn unique_english_ids_and_no_fuzzy_matching() {
        let mut names = HashSet::new();
        let mut ids = HashSet::new();
        for line in NAMES.lines() {
            let (name, id) = line.split_once('\t').unwrap();
            assert!(ids.insert(id) && id.starts_with("Metadata/Items/"));
            assert!(names.insert(name.to_ascii_lowercase()));
        }
        assert_eq!(ids.len(), 559);
        assert_eq!(lookup("Divine Orb"), Some(DIV));
        assert_eq!(lookup("exalted orb"), Some(EX));
        assert_eq!(lookup("Chaos Orb"), Some(CHAOS));
        assert_eq!(lookup(" Greater Body Rune "), Some(RUNE));
        assert!(supports("Omen of Whittling"));
        assert_eq!(
            lookup("Bloodbound Essence"),
            Some("Metadata/Items/Currency/CurrencyConquerorsBloodboundEssence")
        );
        assert_eq!(
            lookup("Essence of the Sanguar"),
            Some("Metadata/Items/Currency/CurrencyConquerorsSanguarEssence")
        );
        assert_ne!(lookup("Perfect Exalted Orb"), Some(EX));
        assert!(!supports("Orb of Extraction"));
        assert!(!supports("Exalted Orb (Stack Size 4)"));
        // These must fail before any HTTP request.
        assert!(quote("Trade", "Nonexistent Rune").is_err());
        assert!(order("", None).is_err());
    }

    #[test]
    fn typed_names_prefer_exact_then_require_unique_partial() {
        assert_eq!(resolve_name("  CHAOS  orbS "), Some("Chaos Orb"));
        assert_eq!(
            resolve_name("Orbs of Augmentation"),
            Some("Orb of Augmentation")
        );
        assert_eq!(resolve_name("alchem"), Some("Orb of Alchemy"));
        assert_eq!(resolve_name("orb of augmen"), None);
        assert_eq!(
            resolve_name("perfect orbs of augment"),
            Some("Perfect Orb of Augmentation")
        );
        assert_eq!(resolve_name("  "), None);
        assert_eq!(resolve_name("augment"), None);
        assert_eq!(resolve_name("unknown currency"), None);
        assert!(!supports("Chaos Orbs"));
    }

    #[test]
    fn direct_ratios_are_oriented_by_held_currency_even_with_partial_rates() {
        let book = sample(vec![
            row("Trade", EX, 40, CHAOS, 5),
            row("Trade", DIV, 3, RUNE, 77),
        ]);
        let lg = book.league("Trade").unwrap();
        let ex = lg.quote(EX, &book.period).unwrap();
        let chaos = lg.quote(CHAOS, &book.period).unwrap();
        let rune = lg.quote(RUNE, &book.period).unwrap();
        assert_eq!(ex.direct, [None, Some((40, 5)), None]);
        assert_eq!(chaos.direct, [Some((5, 40)), None, None]);
        assert_eq!(rune.direct, [None, None, Some((77, 3))]);
        assert_eq!(rune.basis, [Some(1.), Some(8.), None]);
        assert_eq!(rune.exalted, None);
        assert_eq!(ex.exalted, Some(1.));
        assert_eq!(chaos.chaos, Some(1.));
    }

    #[test]
    fn uses_largest_item_pair_and_sums_all_item_units() {
        let book = sample(vec![
            row("Trade", RUNE, 1_303, EX, 3_625),
            row("Trade", CHAOS, 284, RUNE, 812),
            row("Trade", RUNE, 23, DIV, 1),
            row("Trade", "other", 12, RUNE, 19),
            row("Trade", DIV, 50, EX, 18_000),
            row("Trade", EX, 160, CHAOS, 10),
            row("Other", RUNE, 5_000, EX, 5),
        ]);
        assert_eq!(book.period, "28 Dec 00:00 UTC");
        let lg = book.league("Trade").unwrap();
        let q = lg.quote(RUNE, &book.period).unwrap();
        let each = 3625.0 / 1303.0;
        assert_eq!(
            q.direct,
            [Some((1303, 3625)), Some((812, 284)), Some((23, 1))]
        );
        assert_eq!(q.basis, [Some(1.), Some(16.), Some(360.)]);
        assert_eq!(q.volume, Some(2157.0));
        assert_eq!(q.exalted, Some(each));
        assert!((q.divine.unwrap() - each / 360.0).abs() < 1e-12);
        assert!((q.chaos.unwrap() - each / 16.0).abs() < 1e-12);
        let rates = lg.rates(&book.period).unwrap();
        assert_eq!(rates.exalted_per_divine, 360.0);
        assert_eq!(rates.exalted_per_chaos, 16.0);
        let div = lg.quote(DIV, &book.period).unwrap();
        assert_eq!(div.divine, Some(1.0));
        assert_eq!(div.volume, Some(51.0));
        assert_eq!(div.chaos, Some(22.5));
        assert!(book.league("trade").is_err());
        assert!(book.league("Trade Hardcore").is_err());
        assert!(lg.quote("missing", &book.period).is_err());
    }

    #[test]
    fn zero_stock_is_not_sales_and_missing_rates_are_unknown() {
        let book = sample(vec![
            row("Trade", RUNE, 0, EX, 0),
            row("Trade", CHAOS, 2, DIV, 1),
            row("Other", RUNE, 11, "currency", 60),
        ]);
        let lg = book.league("Trade").unwrap();
        let rune = lg.quote(RUNE, &book.period).unwrap();
        assert_eq!(rune.direct, [None; 3]);
        assert_eq!((rune.volume, rune.exalted), (Some(0.0), None));
        let other = book
            .league("Other")
            .unwrap()
            .quote(RUNE, &book.period)
            .unwrap();
        assert_eq!((other.volume, other.divine), (Some(11.0), None));
        let chaos = lg.quote(CHAOS, &book.period).unwrap();
        assert_eq!((chaos.exalted, chaos.divine), (None, Some(0.5)));
        assert!(lg.rates(&book.period).is_err());
    }

    #[test]
    fn convert_over_single_intermediate_if_direct_pair_missing() {
        let book = sample(vec![
            row("Trade", CHAOS, 6, DIV, 1),
            row("Trade", EX, 25, CHAOS, 1),
            row("Trade", RUNE, 20, DIV, 1),
        ]);
        let league = book.league("Trade").unwrap();
        let rates = league.rates(&book.period).unwrap();
        assert_eq!(rates.exalted_per_divine, 150.0);
        assert_eq!(league.quote(RUNE, &book.period).unwrap().exalted, Some(7.5));
    }

    #[test]
    fn refuse_stale_duplicate_and_one_sided_inputs() {
        assert_eq!(last_hour(START + HOUR - 1), START - HOUR);
        assert_eq!(last_hour(START + HOUR), START);
        for next in [START - HOUR, START, START + 2 * HOUR] {
            let doc = json!({"next_change_id":next,"markets":[]}).to_string();
            assert!(Snapshot::parse(START, &doc).is_err());
        }
        let mut bad_id = row("BadId", EX, 1, CHAOS, 2);
        bad_id["market_id"] = json!("wrong");
        let book = sample(vec![
            bad_id,
            row("Double", EX, 1, RUNE, 3),
            row("Double", RUNE, 3, EX, 1),
            row("Partial", RUNE, 0, EX, 2),
            row("Invalid", CHAOS, 1, EX, u64::MAX),
            row("Correct", EX, 6, RUNE, 2),
        ]);
        assert_eq!(book.leagues.len(), 1);
        assert!(book.league("Correct").is_ok());
    }

    #[test]
    fn only_transient_failures_permit_an_explicit_retry_after_sixty_seconds() {
        let now = Instant::now();
        for why in [
            "Network error 12007. Check your connection.",
            "Exchange paused by server. Check rates later.",
            "Price service unavailable (HTTP 503).",
        ] {
            let entry = Entry::new(START, Err(why.into()), now);
            assert!(!entry.can_retry(now + Duration::from_secs(59)));
            assert!(entry.can_retry(now + Duration::from_secs(60)));
        }
        let cursor = json!({"next_change_id": START, "markets": []}).to_string();
        let end = Snapshot::parse(START, &cursor).map(Arc::new);
        assert!(end.is_err());
        for result in [
            end,
            Ok(Arc::new(sample(vec![]))),
            Err(BAD_DATA.into()),
            Err("Too many requests. Waiting for the rate limit.".into()),
            Err("Price service unavailable (HTTP 404).".into()),
        ] {
            let entry = Entry::new(START, result, now);
            assert!(!entry.can_retry(now + Duration::from_secs(3599)));
        }
    }
}
