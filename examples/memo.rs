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
use glassmere::{App, AppOptions, Button, Effects, Label, Length, Size, Style, Ui, run};
use std::cell::Cell;

/// How many rows the price list has: enough that declaring it shows.
const ROWS: usize = 500;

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
                ui.row(Style::default().gap(12.0), |ui| {
                    ui.label(Label::new(format!("Item {:03}", row + 1)).style(Style {
                        grow: 1.0,
                        ..Style::default()
                    }));
                    ui.label(self.currency.format(self.price(row)));
                });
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
        ui.column(page, |ui| {
            ui.row(Style::default().gap(8.0), |ui| {
                ui.button(Button::new("Ping").on_click(Msg::Ping));
                ui.label(format!("Pinged {} time(s)", self.pings));
            });
            ui.row(Style::default().gap(16.0), |ui| {
                ui.button(Button::new("Next currency").on_click(Msg::NextCurrency));
                ui.switch("20% off", self.discount, Msg::Discount);
                ui.switch("Memo", self.memoize, Msg::Memoize);
            });
            ui.label(format!("List declared {} time(s)", self.declared.get()));
            let list = Style {
                gap: 4.0,
                ..Style::default()
            };
            ui.scroll(
                Style {
                    grow: 1.0,
                    width: Length::Percent(1.0),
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
mod tests {
    use super::*;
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
    fn without_the_memo_every_click_declares_the_list() {
        let mut harness = price_list();
        let memo = harness.by_label("Memo");
        harness.click(memo);
        let before = harness.state().declared.get();
        let ping = harness.by_label("Ping");
        harness.click(ping);
        assert_eq!(harness.state().declared.get(), before + 1);
    }
}
