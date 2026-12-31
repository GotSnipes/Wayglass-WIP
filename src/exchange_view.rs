//! Hourly returns for the currency stack. The manual offer editor and
//! original price-check item keep their own quantities and identity.
use super::*;

#[derive(Default)]
pub(super) struct Board {
    pub(super) open: bool,
    pub(super) custom: CheckPrice,
    count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    Direct(u64),
    Converted,
    Held,
    Missing,
}
#[derive(Clone, Copy, Debug)]
struct Row {
    source: Source,
    each: Option<f64>,
    stack: Option<f64>,
    ex: Option<f64>,
}
fn returns(name: &str, count: u32, q: Option<&exchange::Quote>) -> [Row; 3] {
    std::array::from_fn(|i| {
        let own = ["Exalted Orb", "Chaos Orb", "Divine Orb"][i].eq_ignore_ascii_case(name.trim());
        let direct = q
            .and_then(|v| v.direct[i])
            .filter(|&(a, b)| a != 0 && b != 0);
        let converted = q.and_then(|v| [v.exalted, v.chaos, v.divine][i]);
        let (source, each) = if own {
            (Source::Held, Some(1.))
        } else if let Some((units, value)) = direct {
            (Source::Direct(units), Some(value as f64 / units as f64))
        } else if let Some(v) = converted {
            (Source::Converted, Some(v))
        } else {
            (Source::Missing, None)
        };
        let stack = each.filter(|_| count > 0).map(|v| v * count as f64);
        let ex = stack.zip(q.and_then(|v| v.basis[i])).map(|(v, k)| v * k);
        Row {
            source,
            each,
            stack,
            ex,
        }
    })
}

fn ranking(rows: &[Row; 3]) -> (Option<usize>, &'static str) {
    let mut ranked: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matches!(r.source, Source::Direct(_)))
        .map(|(i, r)| (i, r.ex))
        .collect();
    if ranked.is_empty() {
        return (None, "No direct trades in these currencies");
    }
    if ranked.len() < 2 {
        return (None, "One direct market   ·   No ranking");
    }
    if ranked.iter().any(|(_, v)| v.is_none()) {
        return (None, "Missing cross rate   ·   No ranking");
    }
    ranked.sort_by(|a, b| b.1.unwrap().total_cmp(&a.1.unwrap()));
    let (first, second) = (ranked[0].1.unwrap(), ranked[1].1.unwrap());
    // A lead of exactly 0.1% is still a tie. Allow for roundoff in the
    // pair, conversion and stack products (1000 * 1.001 rounds below 1001).
    if first - second <= second / 1000. + first * (8. * f64::EPSILON)
        || number(first) == number(second)
    {
        return (None, "Similar returns   ·   No clear leader");
    }
    (Some(ranked[0].0), "Highest direct return")
}

impl App {
    pub(crate) fn reset_exchange_board(&mut self) {
        self.market.board = Board::default();
    }
    pub(crate) fn exchange_open(&self) -> bool {
        self.market.board.open
    }
    pub(crate) fn exchange_name(&self) -> &str {
        self.market
            .board
            .custom
            .base
            .as_deref()
            .or_else(|| {
                self.item
                    .as_ref()
                    .filter(|t| eligible_item(t))
                    .map(|t| t.base.as_str())
            })
            .unwrap_or("")
    }
    fn exchange_count(&self) -> u32 {
        self.market.board.count.unwrap_or(self.item_count)
    }
    pub(crate) fn exchange_count_text(&self) -> String {
        match self.exchange_count() {
            0 => String::new(),
            v => v.to_string(),
        }
    }
    pub(crate) fn enter_exchange_count(&mut self, text: &str) -> bool {
        let mut input = Deal::default();
        let ok = input.set(true, text);
        self.market.board.count = Some(input.count);
        if !ok {
            self.note = "Enter 1 to 1,000,000 whole items.".into();
        }
        ok
    }
    pub(crate) fn enter_exchange_item(&mut self, text: &str) -> bool {
        let name = if text.is_empty() {
            None
        } else {
            let Some(name) = exchange::resolve_name(text) else {
                self.note = "Unknown or ambiguous item. Enter the full exchange name.".into();
                return false;
            };
            Some(name)
        };
        if name == Some(self.exchange_name()) {
            return true;
        }
        let original = self
            .item
            .as_ref()
            .filter(|i| eligible_item(i))
            .map(|i| i.base.as_str());
        self.market.board.custom = CheckPrice {
            base: name.filter(|n| Some(*n) != original).map(str::to_owned),
            ..Default::default()
        };
        if text.is_empty() {
            self.market.board.count = None
        }
        self.open_value_mode(true);
        true
    }
    pub(crate) fn open_initial_value(&mut self) {
        self.open_value_mode(!self.exchange_name().is_empty() && !self.deal.pasted_total);
    }
    pub(crate) fn open_value_mode(&mut self, on: bool) {
        self.market.board.open = on;
        self.locked = true;
        if on {
            let lookup = self.board_lookup();
            if lookup.period != Some(hour())
                && (self.market.board.custom.base.is_some()
                    || self.market.reference(hour()).is_none())
            {
                self.request_exchange();
            }
        } else {
            // Seed only blank manual fields from the original observed hour.
            // Never change a typed rate or mix the custom item's price with a pasted offer.
            let now = hour();
            self.market.expire(&mut self.deal, now);
            if let Some(q) = self.market.reference(now).cloned() {
                for i in 0..2 {
                    if self.deal.rates[i].is_none() && q.basis[i + 1].is_some() {
                        self.deal.rates[i] = q.basis[i + 1];
                        self.market.auto[i] = true;
                    }
                }
                self.market.hour = Some(now);
                self.market.status = if self.market.auto == [true, true] {
                    q.period.clone()
                } else {
                    "Custom / partial".into()
                };
                self.market.quote = Some(q);
            }
        }
    }
    fn board_lookup(&self) -> &CheckPrice {
        if self.market.board.custom.base.is_some() {
            &self.market.board.custom
        } else {
            &self.market.check
        }
    }
    pub(super) fn request_exchange(&mut self) {
        if self.test {
            return;
        }
        let name = self.exchange_name().to_owned();
        if name.is_empty() {
            self.note = "Enter an exchange item first.".into();
            return;
        }
        let custom = self.market.board.custom.base.is_some();
        if !custom && self.market.pending.is_some() {
            return;
        }
        let check = if custom {
            &mut self.market.board.custom
        } else {
            &mut self.market.check
        };
        check.base = Some(name);
        check.fetch(self.profile.league.clone(), true);
    }
    pub(super) fn exchange_view(&mut self, c: &mut Canvas) {
        let league = if self.test {
            "Worked example"
        } else {
            self.profile.league.as_str()
        };
        let league_box = (196, 105, 163, 26);
        let league = caption(c, league, league_box, 2);
        fitted(c, "Currency Exchange", (24, 104, 166, 29), 17, GOLD, 4);
        fitted(c, &league, league_box, 14, FG, 2);
        self.btn(
            c,
            (369, 103, 100, 30),
            "Stash",
            false,
            Act::Page(Page::Stash),
        );
        forge::plate(c, (19, 137, 450, 68), 0);
        c.text("Item to exchange", (29, 139, 297, 24), 14, DUST, 4);
        c.text("Quantity", (346, 139, 113, 24), 14, DUST, 5);
        self.workshop_field(c, (27, 163, 309, 34), Field::ExchangeItem);
        self.workshop_field(c, (345, 163, 115, 34), Field::ExchangeCount);
        let name = self.exchange_name().to_owned();
        let count = self.exchange_count();
        let custom = self.market.board.custom.base.is_some();
        let check = self.board_lookup();
        let now = hour();
        let pending = if !custom && self.market.pending.is_some() {
            Some(&self.market.timer)
        } else {
            check.pending.as_ref().map(|_| &check.timer)
        };
        let editing = self.editor.is_some();
        let quote = if editing || pending.is_some() {
            None
        } else if custom {
            check.quote.as_ref().filter(|_| check.period == Some(now))
        } else {
            self.market.reference(now)
        };
        let period = if let Some(t) = pending {
            t.label()
        } else {
            quote.map_or_else(|| "GGG hourly trades".into(), |q| q.period.clone())
        };
        ledger_head(c, 212, "STACK RETURNS", &period);
        c.text("CURRENCY", (32, 238, 116, 26), 12, DUST, 4);
        c.text("PER ITEM", (144, 238, 125, 26), 12, DUST, 6);
        c.text("EST. RETURN", (281, 238, 170, 26), 12, DUST, 6);
        // Even without a quote the held currency has an identity rate.
        // Hide its previous quantity until the edited fields are committed.
        let rows = returns(if editing { "" } else { &name }, count, quote);
        let (leader, reason) = ranking(&rows);
        for (i, r) in rows.iter().enumerate() {
            let y = 265 + i as i32 * 64;
            let best = leader == Some(i);
            let area = (19, y, 450, 61);
            if best {
                c.image("row2", area);
                c.frame(area, LINE);
            } else {
                forge::row(c, area, i);
            }
            let icon = c.item_icon(UNITS[i], (29, y + 6, 25, 25));
            let color = if best { GOLD } else { FG };
            let x = if icon { 58 } else { 33 };
            c.text(UNITS[i], (x, y + 3, 143 - x, 29), 16, color, 4);
            let kind = match r.source {
                Source::Held => "Already held",
                Source::Converted => "Converted",
                Source::Missing => "—",
                Source::Direct(_) => {
                    if best {
                        "Best direct"
                    } else {
                        "Direct"
                    }
                }
            };
            c.text(
                kind,
                (33, y + 30, 106, 24),
                13,
                if best { GREEN } else { DUST },
                4,
            );
            for x in [143, 280] {
                c.fill((x, y + 9, 1, 43), if best { LINE } else { 0x473b2b });
            }
            let fmt = |v: Option<f64>| v.map_or_else(|| "—".into(), number);
            fitted(c, &fmt(r.each), (149, y + 2, 121, 32), 16, FG, 6);
            fitted(c, &fmt(r.stack), (287, y + 1, 164, 34), 22, color, 6);
            if let Source::Direct(n) = r.source {
                fitted(
                    c,
                    &format!("{n} traded"),
                    (148, y + 32, 122, 22),
                    12,
                    DUST,
                    6,
                );
            }
            if let Some(ex) = r.ex {
                if let Some(basis) = quote.map(|q| q.basis) {
                    // Leave the direct return in its native currency. For the
                    // secondary label use a legible alternate denomination.
                    let mut values = crate::stash_market::amounts(ex, basis);
                    values[i] = None;
                    let other = crate::stash_market::preferred(values);
                    if let Some(v) = values[other] {
                        fitted(
                            c,
                            &format!(
                                "≈ {} {}",
                                number(v).trim_start_matches('≈').trim(),
                                UNITS[other]
                            ),
                            (287, y + 32, 164, 22),
                            13,
                            if best { GREEN } else { DUST },
                            6,
                        );
                    }
                }
            }
        }
        let (title, color) = if editing {
            ("Press Enter to apply".into(), FG)
        } else if name.is_empty() {
            ("Enter an item, e.g. Orb of Augmentation".into(), GOLD)
        } else if count == 0 {
            ("Enter a whole stack quantity".into(), AMBER)
        } else if let Some(t) = pending {
            (
                if t.seconds >= 10 {
                    "Slow response   ·   You can use Calculator".into()
                } else {
                    "Loading hourly exchange rates…".into()
                },
                DUST,
            )
        } else if let Some(i) = leader {
            let unit = UNITS[i];
            let each = rows[i].each.unwrap();
            let label = if each <= 0.5 {
                format!("Best rate   ·   {} items for 1 {unit}", number(1. / each))
            } else {
                format!("{reason}   ·   {unit}")
            };
            (label, GREEN)
        } else if quote.is_some() {
            (reason.into(), FG)
        } else if !check.notice.is_empty() {
            (check.notice.clone(), AMBER)
        } else {
            ("Select Hourly rates to check this item".into(), GOLD)
        };
        fitted(c, &title, (23, 458, 442, 35), 17, color, 5);
        self.line(c, 494);
        for (i, label) in ["Exalted per Chaos", "Exalted per Divine"]
            .iter()
            .enumerate()
        {
            let x = 23 + i as i32 * 224;
            c.text(label, (x, 498, 218, 25), 14, DUST, 5);
            let value = quote.and_then(|q| q.basis[i + 1]).map_or_else(
                || "—".into(),
                |v| {
                    if (100.0..1000000.0).contains(&v) {
                        let text = format!("{v:.4}");
                        if text.parse::<f64>() == Ok(v) {
                            number(v)
                        } else {
                            format!("≈ {}", text.trim_end_matches('0').trim_end_matches('.'))
                        }
                    } else {
                        number(v)
                    }
                },
            );
            fitted(c, &value, (x, 523, 218, 32), 18, FG, 5);
        }
        self.btn(
            c,
            (19, 572, 143, 36),
            "‹  Price check",
            false,
            Act::ReturnPrice,
        );
        self.btn(
            c,
            (167, 572, 142, 36),
            "Calculator",
            false,
            Act::ExchangeMode(false),
        );
        self.btn(c, (314, 572, 155, 36), "Hourly rates", true, Act::Hourly);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const INPUT:&str="Item Class: Stackable Currency\nRarity: Currency\nOrb of Transmutation\n--------\nStack Size: 20/40";
    fn sample() -> exchange::Quote {
        exchange::Quote {
            direct: [Some((20000, 1000)), Some((10000, 22)), Some((15000, 2))],
            basis: [Some(1.), Some(25.6002), Some(378.4013)],
            exalted: Some(0.05),
            chaos: Some(0.05 / 25.6002),
            divine: Some(0.05 / 378.4013),
            volume: Some(45000.),
            period: "29 Dec 19:00 UTC".into(),
            source: "Example".into(),
        }
    }
    fn app() -> App {
        let mut a = App::new(true);
        a.check_item(INPUT);
        a.page = Page::Check;
        a.act(Act::Page(Page::Value));
        assert!(a.exchange_open());
        assert_eq!(a.exchange_name(), "Orb of Transmutation");
        assert_eq!(a.exchange_count(), 20);
        a
    }

    #[test]
    fn exchange_exact_lead_threshold_is_not_a_winner() {
        let mut q = sample();
        q.direct = [Some((1, 1001)), Some((1, 40)), None];
        q.basis[1] = Some(25.);
        for count in [1, 20, 1_000_000] {
            let rows = returns("Orb of Augmentation", count, Some(&q));
            assert_eq!(ranking(&rows).0, None);
        }
        q.direct[0] = Some((1, 1002));
        let lead = returns("Orb of Augmentation", 1, Some(&q));
        assert_eq!(ranking(&lead).0, Some(0));
    }

    #[test]
    fn exchange_held_currency_matches_the_catalogue_lookup() {
        let name = "  chaos ORB ";
        assert!(exchange::supports(name));
        let held = returns(name, 17, None);
        assert_eq!(held[1].source, Source::Held);
        assert_eq!(held[1].stack, Some(17.));
        assert_eq!(ranking(&held).0, None);
    }

    #[test]
    fn exchange_stack_uses_three_actual_pairs_and_ranks_on_same_hour_basis() {
        let mut q = sample();
        let rows = returns("Orb of Augmentation", 20, Some(&q));
        assert_eq!(rows[0].stack, Some(1.));
        assert!((rows[1].stack.unwrap() - 0.044).abs() < 1e-9);
        assert!((rows[2].stack.unwrap() - 40. / 15000.).abs() < 1e-9);
        assert_eq!(ranking(&rows).0, Some(1));
        q.direct[1] = None;
        q.direct[2] = None;
        let partial = returns("Orb of Augmentation", 20, Some(&q));
        assert_eq!(partial[2].source, Source::Converted);
        assert_eq!(ranking(&partial).0, None);
        q.direct[1] = Some((1, 3));
        q.basis[1] = None;
        assert_eq!(
            ranking(&returns("Orb of Augmentation", 20, Some(&q))).0,
            None
        );
        let held = returns("Exalted Orb", 3, Some(&q));
        assert_eq!(held[0].source, Source::Held);
        assert_eq!(held[0].stack, Some(3.));
        assert_eq!(ranking(&held).0, None);
        assert!(returns("Chaos Orb", 0, None)
            .iter()
            .all(|r| r.stack.is_none()));
    }

    #[test]
    fn exchange_typed_item_preserves_checked_stack_and_offer_and_drops_old_worker() {
        let mut a = app();
        a.deal.set(false, "55");
        a.deal.set_rate(true, "120");
        assert!(a.enter_exchange_item("Orbs of Augmentation"));
        assert!(a.enter_exchange_count("77"));
        assert_eq!(a.exchange_name(), "Orb of Augmentation");
        assert_eq!(a.exchange_count(), 77);
        let (tx, rx) = std::sync::mpsc::channel();
        a.market.board.custom.pending = Some(rx);
        assert!(!a.enter_exchange_item("Orb of"));
        assert_eq!(a.exchange_name(), "Orb of Augmentation");
        assert!(a.enter_exchange_item("Divine Orb"));
        assert!(tx.send(Ok(sample())).is_err());
        assert!(!a.enter_exchange_count("1.5"));
        assert_eq!(a.exchange_count(), 0);
        assert!(a.enter_exchange_item(""));
        assert_eq!(a.exchange_count(), 20);
        assert_eq!(a.exchange_name(), "Orb of Transmutation");
        assert_eq!(a.deal.total, Some(55.));
        assert_eq!(a.deal.rates[1], Some(120.));
        a.enter_exchange_item("Orbs of Augmentation");
        a.enter_exchange_count("123");
        a.check_item(INPUT);
        assert_eq!(a.exchange_name(), "Orb of Transmutation");
        assert_eq!(a.exchange_count(), 20);
    }

    #[test]
    fn exchange_wait_bound_covers_queue_focus_changes_and_both_receivers() {
        let mut a = app();
        let now = hour();
        let (tx, rx) = std::sync::mpsc::channel();
        a.market.check.pending = Some(rx);
        a.market.check.period = Some(now);
        a.market.check.explicit = true;
        a.market.check.timer.begin(now);
        a.market.check.timer.start =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(12));
        assert!(a.update_rates());
        assert!(a.market.check.pending.is_some());
        a.market.check.timer.start =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(37));
        assert!(a.update_rates());
        assert!(a.market.check.notice.contains("Timed out"));
        assert!(tx.send(Ok(sample())).is_err());
        let (_tx, rx) = std::sync::mpsc::channel();
        a.market.pending = Some(rx);
        a.market.timer.begin(now);
        a.market.timer.start = Some(std::time::Instant::now() - std::time::Duration::from_secs(37));
        assert!(a.update_rates());
        assert!(a.market.pending.is_none());
        assert!(a.market.status.contains("Timed out"));
        let (_tx, rx) = std::sync::mpsc::channel();
        a.market.pending = Some(rx);
        a.market.timer.begin(now - 1);
        assert!(a.update_rates());
        assert!(a.market.pending.is_none());
    }

    #[test]
    fn exchange_completed_reply_on_resume_precedes_ui_timeout() {
        let mut a = app();
        let (tx, rx) = std::sync::mpsc::channel();
        a.market.check.pending = Some(rx);
        a.market.check.period = Some(hour());
        a.market.check.timer.begin(hour());
        a.market.check.timer.start =
            Some(std::time::Instant::now() - std::time::Duration::from_secs(92));
        tx.send(Ok(sample())).unwrap();
        assert!(a.update_rates());
        assert!(a.market.check.quote.is_some());
        a.open_value_mode(false);
        assert_eq!(a.deal.rates, [Some(25.6002), Some(378.4013)]);
    }

    #[test]
    fn exchange_native_layouts() {
        for pct in [100, 125, 150] {
            let mut a = app();
            let s = pct as f64 / 100.;
            a.scale = s;
            let mut c = Canvas::new((488. * s) as i32, (658. * s) as i32, s).unwrap();
            a.enter_exchange_item("Orbs of Augmentation");
            for (case, qty) in [
                ("Exchange", "20"),
                ("Thin", "1000000"),
                ("Waiting", "20"),
                ("Timeout", "20"),
            ] {
                a.enter_exchange_count(qty);
                let mut q = sample();
                // Recorded public 29 Dec 19:00 UTC pairs, no player data.
                if case == "Exchange" {
                    q.direct = [Some((56493, 10263)), Some((84295, 1034)), Some((43525, 39))];
                    q.basis = [Some(1.), Some(25.600194599269653), Some(378.4012738853503)];
                }
                if case == "Thin" {
                    q.direct = [Some((1, 2)), None, None];
                    q.divine = None;
                }
                let lookup = &mut a.market.board.custom;
                lookup.period = Some(hour());
                lookup.quote = None;
                lookup.pending = None;
                let (_tx, rx) = std::sync::mpsc::channel();
                match case {
                    "Waiting" => {
                        lookup.pending = Some(rx);
                        lookup.timer.seconds = 12;
                    }
                    "Timeout" => lookup.notice = WAIT_ERROR.into(),
                    _ => lookup.quote = Some(q),
                }
                a.render(&mut c);
                for required in [
                    Act::Edit(Field::ExchangeCount),
                    Act::Edit(Field::ExchangeItem),
                    Act::Page(Page::Stash),
                    Act::ReturnPrice,
                    Act::Hourly,
                    Act::ExchangeMode(false),
                ] {
                    assert_eq!(a.actions.iter().filter(|(_, v)| *v == required).count(), 1);
                }
                if let Some(dir) = std::env::var_os("WAYGLASS_TEST_PREVIEWS") {
                    c.save(&std::path::PathBuf::from(dir).join(format!("{case}-{pct}.png")));
                }
            }
        }
    }
}
