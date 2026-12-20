//! Declaring less with `Ui::memo`. The page has a long price list and, above
//! it, a counter that changes on every click. The list sits in a `Ui::memo`
//! keyed on what it reads (the currency and the discount), so a click on the
//! counter declares the counter and skips the list: its retained rows still
//! paint, scroll and hover, but none of them is declared again.
//!
//! The "list declared" line counts how many times the list's content ran.
//! Click "Ping" and watch it stay where it is; change the currency or the
//! discount and it moves. Turn the memo off to see every click declare all
//! of it. The inspector's Frames tab (F12 in a debug build) shows the
//! difference as declare time.
use glassmere::UiWidgets;
use glassmere::{Align, App, AppOptions, Button, Effects, Label, Length, Size, Style, Ui, run};
use std::cell::Cell;

/// How many rows the price list has: enough that declaring it shows.
const ROWS: usize = 500;
/// The least height the list keeps, however short the window: three rows or so.
const MIN_LIST: f32 = 80.0;

#[derive(Clone)]
enum Msg {
    Ping,
    NextCurrency,
    Discount(bool),
    Memoize(bool),
}

#[derive(Clone, Copy, Hash, PartialEq)]
enum Currency {
    Euro,
    Dollar,
    Yen,
}

impl Currency {
    fn next(self) -> Self {
        match self {
            Self::Euro => Self::Dollar,
            Self::Dollar => Self::Yen,
            Self::Yen => Self::Euro,
        }
    }

    /// A price in cents of euro, written in this currency.
    fn format(self, cents: u32) -> String {
        let euros = f64::from(cents) / 100.0;
        match self {
            Self::Euro => format!("€{euros:.2}"),
            Self::Dollar => format!("${:.2}", euros * 1.08),
            Self::Yen => format!("¥{:.0}", euros * 162.0),
        }
    }
}

struct PriceList {
    pings: u32,
    currency: Currency,
    discount: bool,
    memoize: bool,
    /// How many times the list's content ran; a `Cell` because the view
    /// only borrows the state.
    declared: Cell<u32>,
}

impl PriceList {
    fn new() -> Self {
        Self {
            pings: 0,
            currency: Currency::Euro,
            discount: false,
            memoize: true,
            declared: Cell::new(0),
        }
    }

    /// The price of a row in cents of euro, made up but stable.
    fn price(&self, row: usize) -> u32 {
        let base = 199 + (row as u32 * 7919) % 9_800;
        if self.discount { base * 4 / 5 } else { base }
    }

    /// The list itself. It reads only `currency` and `discount`, which is
    /// what the memo is keyed on.
    fn rows(&self, ui: &mut Ui<'_, Msg>) {
        self.declared.set(self.declared.get() + 1);
        for row in 0..ROWS {
            ui.keyed(format!("row-{row}"), |ui| {
                ui.row(
                    Style::default().width(Length::Percent(1.0)).gap(12.0),
                    |ui| {
                        ui.label(Label::new(format!("Item {:03}", row + 1)).style(Style {
                            grow: 1.0,
                            ..Style::default()
                        }));
                        ui.label(self.currency.format(self.price(row)));
                    },
                );
            });
        }
    }
}

impl App for PriceList {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Ping => self.pings += 1,
            Msg::NextCurrency => self.currency = self.currency.next(),
            Msg::Discount(on) => self.discount = on,
            Msg::Memoize(on) => self.memoize = on,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let page = Style {
            padding: 24.0,
            gap: 12.0,
            width: Length::Percent(1.0),
            height: Length::Percent(1.0),
            ..Style::default()
        };
        // A scroll view, so that a window too short for the controls and
        // the list together can reach all of it; the list scrolls on its own.
        ui.scroll(page, |ui| {
            ui.row(Style::default().gap(8.0).align_items(Align::Center), |ui| {
                ui.button(Button::new("Ping").on_click(Msg::Ping));
                ui.label(format!("Pinged {} time(s)", self.pings));
            });
            ui.row(Style::default().gap(16.0).wrap_items(true), |ui| {
                ui.button(Button::new("Next currency").on_click(Msg::NextCurrency));
                ui.switch("20% off", self.discount, Msg::Discount);
                ui.switch("Memo", self.memoize, Msg::Memoize);
            });
            let list = Style {
                gap: 4.0,
                // Short of the whole width, so that the scrollbar does not
                // cover the prices.
                width: Length::Percent(0.97),
                ..Style::default()
            };
            ui.scroll(
                Style {
                    grow: 1.0,
                    shrink: 1.0,
                    width: Length::Percent(1.0),
                    min_height: Length::Px(MIN_LIST),
                    ..Style::default()
                },
                |ui| {
                    if self.memoize {
                        // Everything `rows` reads, and nothing else: a ping
                        // leaves this equal, so the list is skipped.
                        ui.memo(&(self.currency, self.discount), list, |ui| self.rows(ui));
                    } else {
                        ui.column(list, |ui| self.rows(ui));
                    }
                },
            );
            // After the list, so that it has run, or been skipped, when this is
            // declared.
            ui.label(format!("List declared {} time(s)", self.declared.get()));
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(
        AppOptions {
            title: "Glassmere / Declaring less".into(),
            size: Size::new(480.0, 640.0),
            ..AppOptions::default()
        },
        PriceList::new(),
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "support/small_window.rs"]
mod small_window;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_window::{SMALL, assert_page_reachable, page_scroll};
    use glassmere::Role;
    use glassmere_testing::Harness;

    fn price_list() -> Harness<PriceList> {
        Harness::app(Size::new(480.0, 640.0), PriceList::new())
    }

    #[test]
    fn a_ping_skips_the_memoized_list() {
        let mut harness = price_list();
        assert_eq!(harness.state().declared.get(), 1);
        let ping = harness.by_label("Ping");
        let stats = harness.click(ping);
        harness.by_label("Pinged 1 time(s)");
        assert_eq!(harness.state().declared.get(), 1);
        assert!(stats.skipped > 0, "the memo was skipped");
        // The skipped rows are still there.
        harness.by_label("Item 001");
    }

    #[test]
    fn what_the_list_reads_declares_it_again() {
        let mut harness = price_list();
        harness.by_label("€1.99");
        let next = harness.by_label("Next currency");
        harness.click(next);
        assert_eq!(harness.state().declared.get(), 2);
        harness.by_label("$2.15");
        let discount = harness.by_label("20% off");
        harness.click(discount);
        assert_eq!(harness.state().declared.get(), 3);
        harness.by_label("$1.72");
    }

    #[test]
    fn the_declared_line_counts_the_declaring_it_is_shown_after() {
        let mut harness = price_list();
        harness.by_label("List declared 1 time(s)");
        let ping = harness.by_label("Ping");
        harness.click(ping);
        harness.by_label("List declared 1 time(s)");
        let next = harness.by_label("Next currency");
        harness.click(next);
        harness.by_label("List declared 2 time(s)");
    }

    #[test]
    fn the_list_scrolls_inside_the_window() {
        let harness = price_list();
        // The page is the first scroll view and the list the one in it.
        let view = harness
            .context()
            .snapshots()
            .into_iter()
            .rfind(|node| node.semantics.role == Role::ScrollView)
            .expect("the list is a scroll view");
        assert!(
            view.bounds.y + view.bounds.height <= 640.0,
            "it ends inside the window: {:?}",
            view.bounds
        );
        assert!(
            view.scroll.is_some_and(|scroll| scroll.maximum > 0.0),
            "and the rows run on below it"
        );
    }

    #[test]
    fn prices_end_at_one_right_edge() {
        let harness = price_list();
        let right = |label: &str| {
            let bounds = harness.bounds(harness.by_label(label));
            bounds.x + bounds.width
        };
        let (short, long) = (right("€1.99"), right("€81.18"));
        assert!((short - long).abs() < 0.5, "{short} and {long}");
    }

    #[test]
    fn the_ping_count_is_centred_on_the_ping_button() {
        let harness = price_list();
        let centre = |label: &str| {
            let bounds = harness.bounds(harness.by_label(label));
            bounds.y + bounds.height / 2.0
        };
        let (button, count) = (centre("Ping"), centre("Pinged 0 time(s)"));
        assert!((button - count).abs() < 0.5, "{button} and {count}");
    }

    #[test]
    fn without_the_memo_every_click_declares_the_list() {
        let mut harness = price_list();
        let memo = harness.by_label("Memo");
        harness.click(memo);
        let before = harness.state().declared.get();
        let ping = harness.by_label("Ping");
        harness.click(ping);
        assert_eq!(harness.state().declared.get(), before + 1);
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(page_scroll(&price_list()).maximum, 0.0);
    }

    #[test]
    fn a_small_window_scrolls_to_the_switches_and_keeps_some_of_the_list() {
        let mut harness = Harness::app(SMALL, PriceList::new());
        assert_page_reachable(&mut harness, SMALL);
        let list = harness.bounds(harness.by_label("Item 001"));
        assert!(list.height > 0.0, "{list:?}");
    }
}
