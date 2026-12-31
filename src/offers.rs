//! Parse only explicitly pasted English price lines. Never keep seller names,
//! item text or a copy of a clipboard selection in the result or errors.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Offer {
    /// Ask for the entire lot, in the seller's stated currency.
    pub total: f64,
    /// 0 = Exalted, 1 = Chaos, 2 = Divine. Same order as Value.
    pub currency: usize,
    pub count: u32,
}

const LIMIT: usize = 100;
const MAX_BYTES: usize = 64 * 1024;
const MAX_LINES: usize = 512;

fn currency(word: &str) -> Option<usize> {
    match word {
        "exalted" | "exa" | "ex" => Some(0),
        "chaos" | "c" => Some(1),
        "divine" | "div" => Some(2),
        _ => None,
    }
}

fn digits(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
}

// Match Value's numeric domain. No grouping, exponents, signs or implicit
// decimals. A slash means a lot of whole items, not a floating-point ratio.
fn amount(s: &str) -> Option<(f64, u32)> {
    let (price, count) = if let Some((price, quantity)) = s.split_once('/') {
        let q = quantity.trim();
        if !digits(q) || q.len() > 7 || q.starts_with('0') {
            return None;
        }
        (price.trim_end(), q.parse::<u32>().ok()?)
    } else {
        (s, 1)
    };
    if !(1..=1_000_000).contains(&count) || price.len() > 15 {
        return None;
    }
    let whole = match price.split_once('.') {
        Some((whole, fraction)) if digits(fraction) => whole,
        Some(_) => return None,
        None => price,
    };
    if !digits(whole) || (whole.len() > 1 && whole.starts_with('0')) {
        return None;
    }
    let total = price.parse::<f64>().ok()?;
    (0.00001..=100_000_000.)
        .contains(&total)
        .then_some((total, count))
}

const LABELS: [&str; 5] = [
    "exact price",
    "asking price",
    "buyout price",
    "buyout",
    "price",
];

// A browser may place a heading on its own line. Only a complete price on
// the next nonempty line can satisfy it. Never join numbers across lines.
fn labelled(line: &str) -> Option<&str> {
    if LABELS.contains(&line) {
        return Some("");
    }
    let (name, rest) = line.split_once(':')?;
    LABELS.contains(&name.trim_end()).then(|| rest.trim_start())
}

pub(super) fn fragment(line: &str) -> bool {
    // A wrapped denominator would turn a bulk ask into a false single price.
    let slash = ['/', '⁄', '∕', '／'];
    // A wrapped "for 20 items" or "×20" is as ambiguous as "/20".
    // Reject the selection instead of silently pricing one item at lot cost.
    let quantity = line
        .strip_prefix("for")
        .filter(|tail| tail.starts_with(char::is_whitespace))
        .or_else(|| line.strip_prefix(['x', '×']))
        // The noun can be the actual item name, e.g. "for 20 Orbs of Augmentation".
        .is_some_and(|tail| tail.split_whitespace().next().is_some_and(digits));
    let mut words = line.split_whitespace();
    let count_first = words.next().is_some_and(digits)
        && matches!(
            words.next(),
            Some("item" | "items" | "unit" | "units" | "x" | "×")
        )
        && words.next().is_none();
    quantity
        || count_first
        || line.strip_suffix(['x', '×']).is_some_and(digits)
        || line.starts_with(slash)
        || line.ends_with(slash)
        || matches!(line, "orb" | "orbs")
        || (line.bytes().any(|b| b.is_ascii_digit())
            && line
                .chars()
                .all(|c| c.is_ascii_digit() || c.is_whitespace() || ".,/+-−e".contains(c)))
}

fn line_price(mut line: &str, mut tagged: bool) -> Result<Option<Offer>, ()> {
    if let Some(rest) = line.strip_prefix("note:") {
        let rest = rest.trim_start();
        if rest.starts_with('~') {
            line = rest;
        }
    }
    if let Some(rest) = line
        .strip_prefix("~price")
        .or_else(|| line.strip_prefix("~b/o"))
    {
        if !rest.starts_with(char::is_whitespace) {
            return Err(());
        }
        line = rest.trim_start();
        tagged = true;
    }

    // Text selected on the trade page can include item stats and seller
    // information. Never search for a number somewhere inside a sentence.
    if !tagged {
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or_default();
        let numeric_start = first.starts_with(|ch: char| ch.is_numeric() || ".+-−≈~".contains(ch))
            || matches!(first, "nan" | "inf" | "infinity");
        if !numeric_start {
            return Ok(None);
        }
        // Gear stats and requirements may contain "Chaos" mid-sentence.
        let next = words.next().unwrap_or_default();
        let last = words.next_back().unwrap_or(next);
        if (currency(next).is_none() && currency(last).is_none() && !matches!(last, "orb" | "orbs"))
            || line.ends_with("damage")
            || line.ends_with("resistance")
            || line.ends_with("resistances")
        {
            return Ok(None);
        }
    }

    let (left, last) = line.rsplit_once(char::is_whitespace).ok_or(())?;
    let (price, unit) = if matches!(last, "orb" | "orbs") {
        left.trim_end().rsplit_once(char::is_whitespace).ok_or(())?
    } else {
        (left, last)
    };
    let currency = currency(unit).ok_or(())?;
    let (total, count) = amount(price.trim_end()).ok_or(())?;
    Ok(Some(Offer {
        total,
        currency,
        count,
    }))
}

pub fn parse(raw: &str) -> Result<Vec<Offer>, String> {
    if raw.len() > MAX_BYTES || raw.contains('\0') {
        return Err("Copy a smaller plain-text price list (up to 64 KiB).".into());
    }
    let invalid = |n: usize| format!("Check price on line {n}. Use 2 divine or 10/4 exalted.");
    let mut offers = Vec::new();
    let mut pending = None;
    for (index, line) in raw.lines().enumerate() {
        if index >= MAX_LINES {
            return Err("Copy a shorter selection (up to 512 lines).".into());
        }
        let line = line.trim().trim_matches(['\u{feff}', '\u{200b}']).trim();
        if line.is_empty() {
            continue;
        }
        let line = line.to_ascii_lowercase();
        let value = labelled(&line);
        if let (Some(header), Some(_)) = (pending, value) {
            return Err(invalid(header));
        }
        if value == Some("") {
            pending = Some(index + 1);
            continue;
        }
        let text = value.unwrap_or(&line);
        if fragment(text) {
            return Err(invalid(index + 1));
        }
        let tagged = pending.take().is_some() || value.is_some();
        let Some(offer) = line_price(text, tagged).map_err(|_| invalid(index + 1))? else {
            continue;
        };
        if offers.len() == LIMIT {
            return Err("Paste up to 100 prices at a time.".into());
        }
        offers.push(offer);
    }
    if let Some(header) = pending {
        return Err(invalid(header));
    }
    if offers.is_empty() {
        return Err("Copy a price line such as 1 Divine Orb or 4 chaos.".into());
    }
    Ok(offers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_currencies_and_lots_in_source_order() {
        let rows = parse("1 Divine Orb\r\n~b/o 4 chaos\n~price 10/4 exalted").unwrap();
        assert_eq!(
            rows,
            vec![
                Offer {
                    total: 1.0,
                    count: 1,
                    currency: 2
                },
                Offer {
                    total: 4.0,
                    count: 1,
                    currency: 1
                },
                Offer {
                    total: 10.0,
                    count: 4,
                    currency: 0
                },
            ]
        );
    }

    #[test]
    fn selection_keeps_only_prices_and_preserves_duplicate_asks() {
        let text = "Example Seller\nRare Boots\n+20% to Chaos Resistance (implicit)\nLevel: 82\n\
                    Exact Price:\r\n0.5\u{a0}DIVINE ORBS\n5 minutes ago\n0.5 div\n\
                    Another Seller\n~B/O 2.5 / 5 CHAOS Orb\nMessage";
        let rows = parse(text).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], rows[1]);
        assert_eq!(
            rows[2],
            Offer {
                total: 2.5,
                currency: 1,
                count: 5
            }
        );
        assert!(!format!("{rows:?}").contains("Seller"));
    }

    #[test]
    fn accepts_aliases_and_explicit_english_labels() {
        let prices =
            parse("\u{feff}1 EX\nPrice: 2 exa\n3 c\nBuyout price: 4 div\nNote: ~price 10/2 chaos")
                .unwrap();
        assert_eq!(
            prices.iter().map(|p| p.currency).collect::<Vec<_>>(),
            [0, 0, 1, 2, 1]
        );
        assert_eq!(prices[4].count, 2);
    }

    #[test]
    fn no_silent_guess_on_ambiguous_or_invalid_price_lines() {
        for s in [
            "NaN",
            "inf",
            "0",
            "-2",
            "+1",
            "01",
            "1e4",
            "1,5",
            "1,000",
            "1 000",
            ".5",
            "1.",
            "1.2.3",
            "1/0",
            "1/2.5",
            "1/4/2",
            "2//3",
            "1 / -2",
            "1/1000001",
            "100000001",
            "0.000001",
            "1:2",
            "2 x",
            "1 Divine Orb or 4",
        ] {
            assert!(parse(&format!("1 ex\n{s} chaos")).is_err(), "{s}");
        }
        for s in [
            "Price: NaN ex",
            "~price 1",
            "~b/o 1 greater exalted",
            "3 div + 1 ex",
            "4 chaos each",
            "2 ex / 100",
            "5 Divine Orbs for 4",
            "~price1 ex",
        ] {
            assert!(parse(&format!("1 ex\n{s}")).is_err(), "{s}");
        }
    }

    #[test]
    fn split_lot_never_becomes_a_single_item_ask() {
        // The tooltip's Note reader also checks each continuation directly.
        assert!(fragment("for 20 orbs of augmentation"));
        for text in [
            "10 chaos\n1 divine\n/ 20",
            "1 ex\n1 Divine Orb\r\n/20",
            "1 ex\n10/\n4 exalted",
            "1 ex\n1 divine\n\n/\n20",
            "1 ex\n1 divine\n∕ 20",
            "1 ex\n1 divine\n\u{200b}/20",
            "1 ex\n1 divine\nOrb",
            "1 ex\n1 divine\nfor 20 items",
            "1 divine\nfor 20 Orbs of Augmentation",
            "1 divine\nx20 Orbs of Augmentation",
            "1 divine\n× 20 Orbs of Augmentation",
            "Note: ~price 1 divine\nfor 20 Orbs of Augmentation",
            "1 ex\n1 divine\nfor 20",
            "1 ex\n1 divine\n×20",
            "1 ex\n1 divine\nx 20",
            "1 ex\n1 divine\nfor\u{a0}20 items",
            "1 ex\n1 divine\n20 items",
            "1 ex\n1 divine\n20 ×",
            "1 ex\n1 divine\n20x",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        let rows = parse("10 chaos\n1/20 divine").unwrap();
        assert_eq!(rows[1].count, 20);
    }

    #[test]
    fn split_price_and_orphan_labels_invalidate_the_whole_selection() {
        for text in [
            "1 divine\nExact Price:\n10\nChaos Orb",
            "1 divine\n10\nChaos Orb",
            "10/4\nExalted Orb\n1 divine",
            "1 divine\n1.5\nchaos",
            "1 divine\nPrice:",
            "1 divine\nBuyout price:\n\n",
            "1 divine\nExact Price:\nSeller\n10 chaos",
            "1 divine\nPrice:\nBuyout: 3 ex",
            "1 divine\nAsking Price:\nChaos Orb",
            "1 divine\nBuyout\nPrice:\n4 ex",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        let rows = parse("1 divine\nExact Price:\r\n\n10 Chaos Orb").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].total, 10.0);
    }

    #[test]
    fn rejects_non_prices_without_echoing_selection() {
        for s in [
            "",
            "12",
            "Divine Orb",
            "Rarity: Rare\nItem Level: 80",
            "1 Regal Orb",
            "1 Greater Exalted Orb",
            "Adds 5 to 10 Chaos Damage",
            "20 Chaos Damage",
            "message seller for 2 divine",
            "Example_Seller 4 Chaos Orb",
            "1 ex\0test",
            "Price: Example_Seller - 1 ex",
        ] {
            let error = parse(s).unwrap_err();
            assert!(!error.contains("Example_Seller"));
        }
    }

    #[test]
    fn limits_are_explicit_and_do_not_truncate() {
        assert_eq!(parse(&"1 ex\n".repeat(100)).unwrap().len(), 100);
        assert!(parse(&"1 ex\n".repeat(101)).is_err());
        assert!(parse(&format!("{}1 ex", "\n".repeat(512))).is_err());
        assert!(parse(&format!("{}\n1 ex", "x".repeat(MAX_BYTES))).is_err());
        assert!(parse("100000000/1000000 ex").is_ok());
    }
}
