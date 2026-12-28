//! Local, dated rare-equipment estimates. All inputs are copied tooltips
//! and numerical data bundled at build time. No client or account access.
mod category;
mod features;
mod neighbors;

use flate2::read::DeflateDecoder;
use serde::Deserialize;
use std::io::Read;
use std::sync::{mpsc, Mutex};

pub(super) const LEAGUE: &str = "Conquerors of Wraeclast";
const PACK: &[u8] = include_bytes!("../data/estimates.bin");
const LIMIT: usize = 18 * 1024 * 1024;

fn take<'a>(src: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (head, tail) = src.split_at_checked(len)?;
    *src = tail;
    Some(head)
}
fn length(src: &mut &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(take(src, 4)?.try_into().ok()?) as usize)
}

struct Tables {
    data: Vec<u8>,
    meta: usize,
    costs: usize,
}
impl Tables {
    fn load(name: &str) -> Option<Self> {
        let mut bytes = PACK.strip_prefix(b"WGP1")?;
        while !bytes.is_empty() {
            let n = *take(&mut bytes, 1)?.first()? as usize;
            let label = take(&mut bytes, n)?;
            let meta = length(&mut bytes)?;
            let matrix = length(&mut bytes)?;
            let prices = length(&mut bytes)?;
            let packed = length(&mut bytes)?;
            let part = take(&mut bytes, packed)?;
            if label != name.as_bytes() {
                continue;
            }
            let costs = meta.checked_add(matrix)?;
            let total = costs.checked_add(prices)?;
            if total > LIMIT || meta > 131072 {
                return None;
            }
            let mut data = Vec::with_capacity(total);
            DeflateDecoder::new(part)
                .take(total as u64 + 1)
                .read_to_end(&mut data)
                .ok()?;
            return (data.len() == total).then_some(Self { data, meta, costs });
        }
        None
    }
}

#[derive(Deserialize)]
struct Meta {
    knn: Knn,
}
#[derive(Deserialize)]
struct Knn {
    features: Vec<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Quote {
    pub low: f64,
    pub median: f64,
    pub high: f64,
    pub count: usize,
}

fn evaluate(text: &str) -> Option<Quote> {
    let name = category::segment(text)?;
    let tables = Tables::load(&name)?;
    let meta = &tables.data[..tables.meta];
    let fields = serde_json::from_slice::<Meta>(meta).ok()?.knn.features;
    let mut values = features::modifiers(text, &fields);
    if values.len() != fields.len() {
        return None;
    }
    category::derived(text, &fields, &mut values);
    let inputs = values
        .iter()
        .flatten()
        .filter(|&&v| v.is_finite() && v != 0.)
        .count();
    if inputs < 2 {
        return None;
    }
    let (low, median, high, count) = neighbors::predict(
        meta,
        &tables.data[tables.meta..tables.costs],
        &tables.data[tables.costs..],
        &values,
    )?;
    if !(low > 0. && low <= median && median <= high && high.is_finite() && count >= 5) {
        return None;
    }
    Some(Quote {
        low,
        median,
        high,
        count,
    })
}

#[derive(Default)]
pub(super) enum State {
    #[default]
    Inactive,
    OtherLeague,
    NoMatch,
    Working(mpsc::Receiver<Option<Quote>>),
    Ready(Quote),
}

impl State {
    pub fn begin(text: &str, league: &str, preview: bool) -> Self {
        if !league.trim().eq_ignore_ascii_case(LEAGUE) {
            return Self::OtherLeague;
        }
        if text.is_empty() || text.len() > 48 * 1024 {
            return Self::NoMatch;
        }
        if preview {
            return evaluate(text).map_or(Self::NoMatch, Self::Ready);
        }
        let (tx, rx) = mpsc::channel();
        let item = text.to_owned();
        // Separate receiver per check. A late price cannot cross an item or league change.
        if std::thread::Builder::new()
            .name("rare-estimate".into())
            .spawn(move || {
                // Keep peak memory bounded even if the player rapidly changes items.
                static LOAD: Mutex<()> = Mutex::new(());
                let Ok(_guard) = LOAD.lock() else { return };
                let _ = tx.send(evaluate(&item));
            })
            .is_ok()
        {
            Self::Working(rx)
        } else {
            Self::NoMatch
        }
    }
    pub fn poll(&mut self) -> bool {
        let Self::Working(rx) = self else {
            return false;
        };
        *self = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(Some(q)) => Self::Ready(q),
            _ => Self::NoMatch,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const RING:&str="Item Class: Rings\nRarity: Rare\nEmber Knot\nRuby Ring\n--------\nItem Level: 82\n--------\n+23% to Fire Resistance (implicit)\n--------\n+118 to maximum Life\n+36% to Cold Resistance\n+28% to Lightning Resistance\n+23 to Dexterity";
    const CHEST:&str="Item Class: Body Armours\nRarity: Rare\nCorpse Cloak\nParagon Cuirass\n--------\nQuality: +20% (augmented)\nArmour: 1440 (augmented)\n--------\nItem Level: 82\n--------\n+144 to maximum Life\n+36% to Cold Resistance\n+35% to Fire Resistance\n+27 to Strength";
    #[test]
    fn locally_priced_items_and_league_isolation() {
        for sample in [RING, CHEST] {
            let q = evaluate(sample).expect("sufficient recognized gear modifiers");
            eprintln!("Local example {q:?}");
            assert_eq!(q.count, 10);
            assert!(q.median > 0. && q.high >= q.low);
            assert!(matches!(
                State::begin(sample, "Standard", true),
                State::OtherLeague
            ));
        }
        assert!(evaluate("Rarity: Rare\nSomething").is_none());
        assert!(Tables::load("unknown").is_none());
    }
    #[test]
    fn old_estimate_cannot_become_a_price_for_a_new_item() {
        let (tx, rx) = mpsc::channel();
        let mut state = State::Working(rx);
        assert!(!state.poll());
        state = State::Inactive;
        assert!(tx.send(None).is_err());
        assert!(!state.poll());
    }
    #[test]
    fn embedded_pack_is_complete_and_league_specific() {
        let mut bytes = PACK.strip_prefix(b"WGP1").unwrap();
        let mut rows = 0;
        let mut segments = 0;
        while !bytes.is_empty() {
            let n = take(&mut bytes, 1).unwrap()[0] as usize;
            let name = std::str::from_utf8(take(&mut bytes, n).unwrap()).unwrap();
            let meta = length(&mut bytes).unwrap();
            let matrix = length(&mut bytes).unwrap();
            let prices = length(&mut bytes).unwrap();
            let packed = length(&mut bytes).unwrap();
            let src = take(&mut bytes, packed).unwrap();
            let mut header = vec![0; meta];
            DeflateDecoder::new(src).read_exact(&mut header).unwrap();
            let json: serde_json::Value = serde_json::from_slice(&header).unwrap();
            let knn = &json["knn"];
            assert_eq!(
                knn["training_conversion_snapshot"]["conversions"]["league"],
                LEAGUE
            );
            let ctx = &knn["training_conversion_snapshot"]["context"];
            let category = ctx["category"].as_str().unwrap();
            let part = ctx["segment"].as_str().unwrap();
            assert!(
                part == name || format!("{category}_{part}") == name,
                "{name}"
            );
            assert_eq!(prices / 4, knn["rows"].as_u64().unwrap() as usize);
            assert_eq!(matrix, prices * knn["features"].as_array().unwrap().len());
            segments += 1;
            rows += prices / 4;
        }
        assert_eq!((segments, rows), (65, 805260));
    }
}
