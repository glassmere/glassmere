//! A data-heavy dashboard: twelve thousand orders in a sortable, filterable
//! data grid, a virtualized list of events fed live by a worker thread,
//! tiles and progress bars that follow both, and a theme switch.
//!
//! The grid is a `GridModel` over rows the application generates. Click a
//! header to sort, type under a header to filter (the model filters once
//! typing pauses), or use the status buttons, which set a filter from code.
//! The totals row and the first three tiles follow whatever the filters let
//! through. The event list is a `ListModel` whose newest item is at the top;
//! a worker thread streams into it through a channel that wakes the window,
//! and the switch and the slider steer that worker. The error rate, latency
//! and event tiles and the system bars follow the stream.
//!
//! Run it with `cargo run -p glassmere-examples --example dashboard`; add
//! `--smoke` to draw three frames and exit.
#![expect(clippy::print_stdout, reason = "an example reports on standard output")]
use glassmere::UiWidgets;
use glassmere::{
    Align, App, AppOptions, Button, Color, Corners, Effects, GridColumn, GridModel, GridMsg,
    GridState, ItemId, Label, Length, ListModel, ListState, MessageSender, Progress, Size,
    SortDirection, Style, Theme, Ui, VirtualListOptions, run, text_matches,
};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

const ORDERS: u64 = 12_000;
/// The newest events kept; the oldest fall off the far end of the list.
const KEPT: usize = 5_000;
/// What a tile needs for its figure; tiles that do not fit a line wrap.
const TILE_WIDTH: f32 = 200.0;
/// The room the orders and the live column keep, side by side. A window
/// narrower than both scrolls across; one shorter than `MIN_BODY` and what is
/// above it scrolls down.
const ORDERS_WIDTH: f32 = 460.0;
const LIVE_WIDTH: f32 = 420.0;
const MIN_BODY: f32 = 460.0;
/// Two series colours the theme has no token for. Each is 3 : 1 or better
/// against the dark and the light surface, which is what a bar needs.
const BLUE: Color = Color::rgb(60, 140, 210);
const PURPLE: Color = Color::rgb(150, 120, 230);

const FIRST: [&str; 10] = [
    "Ada", "Alan", "Edsger", "Grace", "Ken", "Linus", "Margaret", "Niklaus", "Radia", "Tim",
];
const LAST: [&str; 8] = [
    "Hopper", "Kay", "Lamport", "Liskov", "Ritchie", "Turing", "Wirth", "Perlman",
];
const REGIONS: [&str; 6] = [
    "Americas",
    "Europe",
    "Africa",
    "Asia",
    "Oceania",
    "Middle East",
];
const CATEGORIES: [&str; 8] = [
    "Books", "Games", "Garden", "Grocery", "Hardware", "Music", "Office", "Toys",
];
const STATUSES: [&str; 5] = ["Paid", "Shipped", "Pending", "Refunded", "Failed"];
const MONTHS: [u32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// A small deterministic generator, so that every run shows the same orders.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % limit
    }
}

struct Order {
    id: u64,
    customer: usize,
    region: usize,
    category: usize,
    status: usize,
    cents: u64,
    /// Day of the year.
    day: u32,
}

/// `1 order`, `12,000 orders`: the noun agrees with the number.
fn orders_text(count: usize) -> String {
    format!(
        "{} order{}",
        grouped(count as u64),
        if count == 1 { "" } else { "s" }
    )
}

/// A number with a comma between the thousands.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

fn money(cents: u64) -> String {
    format!("${}.{:02}", grouped(cents / 100), cents % 100)
}

fn date(day: u32) -> String {
    let (mut month, mut left) = (0, day);
    while left >= MONTHS[month] {
        left -= MONTHS[month];
        month += 1;
    }
    format!("2026-{:02}-{:02}", month + 1, left + 1)
}

/// The orders, in the order the grid shows them: `rows` indexes `all`, and
/// is sorted and filtered by the model's own calls.
struct Orders {
    all: Vec<Order>,
    customers: Vec<String>,
    rows: Vec<u32>,
    /// Where each order stands in `rows`, so that `index_of` is constant
    /// time however many rows there are.
    position: Vec<Option<u32>>,
    columns: Vec<GridColumn>,
    sort: Option<(usize, SortDirection)>,
    filters: Vec<(usize, String)>,
    /// What the rows shown add up to, computed when the rows change.
    revenue: u64,
    revenue_of_all: u64,
}

impl Orders {
    fn new(count: u64) -> Self {
        let customers: Vec<String> = FIRST
            .iter()
            .flat_map(|first| LAST.iter().map(move |last| format!("{first} {last}")))
            .collect();
        let mut random = Lcg(2026);
        let all: Vec<Order> = (0..count)
            .map(|id| Order {
                id,
                customer: random.below(customers.len() as u64) as usize,
                region: random.below(REGIONS.len() as u64) as usize,
                category: random.below(CATEGORIES.len() as u64) as usize,
                // Most orders are paid; a few go wrong.
                status: [0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 4][random.below(11) as usize],
                cents: (5 + random.below(40) * random.below(40) / 4) * 100 + random.below(100),
                day: random.below(365) as u32,
            })
            .collect();
        let revenue_of_all = all.iter().map(|order| order.cents).sum();
        let mut orders = Self {
            rows: Vec::new(),
            position: vec![None; all.len()],
            all,
            customers,
            columns: vec![
                GridColumn::new("Order", 80.0).sortable(true),
                GridColumn::new("Customer", 190.0)
                    .sortable(true)
                    .filterable(true),
                GridColumn::new("Region", 120.0)
                    .sortable(true)
                    .filterable(true),
                GridColumn::new("Category", 120.0)
                    .sortable(true)
                    .filterable(true),
                GridColumn::new("Status", 110.0)
                    .sortable(true)
                    .filterable(true),
                GridColumn::new("Amount", 140.0).sortable(true),
                GridColumn::new("Date", 150.0).sortable(true),
            ],
            sort: None,
            filters: Vec::new(),
            revenue: 0,
            revenue_of_all,
        };
        orders.rebuild();
        orders
    }

    fn order(&self, row: usize) -> &Order {
        &self.all[self.rows[row] as usize]
    }

    fn text(&self, order: &Order, column: usize) -> String {
        match column {
            0 => format!("#{}", order.id),
            1 => self.customers[order.customer].clone(),
            2 => REGIONS[order.region].into(),
            3 => CATEGORIES[order.category].into(),
            4 => STATUSES[order.status].into(),
            5 => money(order.cents),
            _ => date(order.day),
        }
    }

    /// Lists the orders that pass the filters, in the order of the sort.
    fn rebuild(&mut self) {
        let passes = |order: &Order| {
            self.filters
                .iter()
                .all(|(column, text)| text_matches(&self.text(order, *column), text))
        };
        self.rows = self
            .all
            .iter()
            .filter(|order| passes(order))
            .map(|order| order.id as u32)
            .collect();
        if let Some((column, direction)) = self.sort {
            self.sort_rows(column, direction);
        }
        self.index();
    }

    fn sort_rows(&mut self, column: usize, direction: SortDirection) {
        let all = &self.all;
        let customers = &self.customers;
        self.rows.sort_by(|a, b| {
            let (a, b) = (&all[*a as usize], &all[*b as usize]);
            let order = match column {
                1 => customers[a.customer].cmp(&customers[b.customer]),
                2 => REGIONS[a.region].cmp(REGIONS[b.region]),
                3 => CATEGORIES[a.category].cmp(CATEGORIES[b.category]),
                4 => STATUSES[a.status].cmp(STATUSES[b.status]),
                5 => a.cents.cmp(&b.cents),
                6 => a.day.cmp(&b.day),
                _ => std::cmp::Ordering::Equal,
            };
            order.then(a.id.cmp(&b.id))
        });
        if direction == SortDirection::Descending {
            self.rows.reverse();
        }
    }

    fn index(&mut self) {
        self.position.fill(None);
        for (at, order) in self.rows.iter().enumerate() {
            self.position[*order as usize] = Some(at as u32);
        }
        self.revenue = self
            .rows
            .iter()
            .map(|order| self.all[*order as usize].cents)
            .sum();
    }
}

impl ListModel for Orders {
    fn len(&self) -> usize {
        self.rows.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(u64::from(self.rows[index]))
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        self.position.get(id.0 as usize)?.map(|at| at as usize)
    }
    fn label(&self, index: usize) -> String {
        format!("Order #{}", self.order(index).id)
    }
    // An order never changes, so a row that shows one is not declared again
    // while it stays on screen: one number serves them all.
    fn row_revision(&self, _index: usize) -> Option<u64> {
        Some(0)
    }
}

impl GridModel for Orders {
    fn columns(&self) -> &[GridColumn] {
        &self.columns
    }
    fn cell(&self, row: usize, column: usize) -> String {
        self.text(self.order(row), column)
    }
    fn sort(&mut self, column: usize, direction: SortDirection) -> bool {
        self.sort = Some((column, direction));
        self.sort_rows(column, direction);
        self.index();
        true
    }
    fn filter(&mut self, filters: &[(usize, &str)]) -> bool {
        self.filters = filters
            .iter()
            .map(|(column, text)| (*column, (*text).to_owned()))
            .collect();
        self.rebuild();
        true
    }
    /// A totals row over the orders the filters let through.
    fn footer(&self) -> Vec<Vec<String>> {
        let count = self.rows.len();
        vec![vec![
            "Total".into(),
            orders_text(count),
            String::new(),
            String::new(),
            String::new(),
            money(self.revenue),
            format!("avg {}", money(self.revenue / count.max(1) as u64)),
        ]]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Info,
    Warn,
    Error,
}

/// One line of the live feed.
#[derive(Clone, Debug)]
struct Event {
    seq: u64,
    /// Milliseconds since the worker started.
    at_ms: u64,
    level: Level,
    source: &'static str,
    text: &'static str,
    latency_ms: u32,
    /// What an order event brought in; nothing for the others.
    cents: u64,
}

impl Event {
    fn time(&self) -> String {
        format!(
            "{:02}:{:02}.{:03}",
            self.at_ms / 60_000,
            self.at_ms / 1000 % 60,
            self.at_ms % 1000
        )
    }

    fn describe(&self) -> String {
        format!("{}: {} ({} ms)", self.source, self.text, self.latency_ms)
    }
}

/// How the system is doing, as the worker reports it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sample {
    /// When it was taken, on the clock the events carry.
    at_ms: u64,
    cpu: f64,
    memory: f64,
    queue: f64,
}

/// What the worker sends.
#[derive(Clone, Debug)]
enum Feed {
    Event(Event),
    Sample(Sample),
}

/// The newest `KEPT` events, newest first as the list shows them. Items are
/// stored oldest first with consecutive sequence numbers, which is also what
/// keeps `index_of` a lookup and not a scan.
#[derive(Default)]
struct Events {
    items: VecDeque<Event>,
}

impl Events {
    fn push(&mut self, event: Event) {
        self.items.push_back(event);
        if self.items.len() > KEPT {
            self.items.pop_front();
        }
    }

    fn get(&self, index: usize) -> &Event {
        &self.items[self.items.len() - 1 - index]
    }
}

impl ListModel for Events {
    fn len(&self) -> usize {
        self.items.len()
    }
    fn item_id(&self, index: usize) -> ItemId {
        ItemId(self.get(index).seq)
    }
    fn index_of(&self, id: ItemId) -> Option<usize> {
        let at = self
            .items
            .binary_search_by_key(&id.0, |event| event.seq)
            .ok()?;
        Some(self.items.len() - 1 - at)
    }
    fn label(&self, index: usize) -> String {
        let event = self.get(index);
        format!("{} {}", event.time(), event.describe())
    }
}

/// What the window tells the worker; the worker reads it between batches.
struct Control {
    running: AtomicBool,
    rate: AtomicU32,
}

/// The worker: a batch of events every tenth of a second, as many as the
/// rate calls for, and a sample of the system every half second. It stops
/// when the window is gone, which it learns from a send that fails.
fn feed(out: MessageSender<Feed>, control: Arc<Control>) {
    let mut random = Lcg(7);
    let (mut seq, mut at_ms, mut owed) = (0, 0u64, 0.0f64);
    let mut sample = Sample {
        at_ms,
        cpu: 0.35,
        memory: 0.52,
        queue: 0.1,
    };
    let mut batch = 40;
    for tick in 0u64.. {
        if tick % 5 == 0 {
            let mut drift = |value: f64, limit: f64| {
                let step = (random.below(2001) as f64 - 1000.0) / 10_000.0;
                (value + step * limit).clamp(0.05, 0.98)
            };
            let busy = f64::from(control.rate.load(Ordering::Relaxed)) / 200.0;
            sample = Sample {
                at_ms,
                cpu: drift(sample.cpu, 1.0).max(busy * 0.5),
                memory: drift(sample.memory, 0.3),
                queue: drift(sample.queue, 1.0).max(busy * 0.3),
            };
            if out.send_blocking(Feed::Sample(sample)).is_err() {
                return;
            }
        }
        if control.running.load(Ordering::Relaxed) {
            owed += f64::from(control.rate.load(Ordering::Relaxed)) / 10.0;
            batch += owed as u32;
            owed -= owed.floor();
        }
        for _ in 0..std::mem::take(&mut batch) {
            seq += 1;
            let event = make_event(seq, at_ms, &mut random);
            if out.send_blocking(Feed::Event(event)).is_err() {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
        at_ms += 100;
    }
}

fn make_event(seq: u64, at_ms: u64, random: &mut Lcg) -> Event {
    const SOURCES: [&str; 5] = ["checkout", "billing", "search", "auth", "inventory"];
    const INFO: [&str; 5] = [
        "order placed",
        "payment captured",
        "cache warmed",
        "user signed in",
        "deploy finished",
    ];
    const WARN: [&str; 3] = ["slow query", "retrying webhook", "rate limit near"];
    const ERROR: [&str; 3] = ["payment declined", "inventory timed out", "webhook failed"];
    let (level, text) = match random.below(100) {
        0..=4 => (Level::Error, ERROR[random.below(3) as usize]),
        5..=19 => (Level::Warn, WARN[random.below(3) as usize]),
        _ => (Level::Info, INFO[random.below(5) as usize]),
    };
    let ordered = text == "order placed";
    Event {
        seq,
        at_ms,
        level,
        source: SOURCES[random.below(5) as usize],
        text,
        latency_ms: 20 + (random.below(14) * random.below(14)) as u32,
        cents: if ordered {
            (10 + random.below(90)) * 100 + random.below(100)
        } else {
            0
        },
    }
}

/// What the stream adds up to.
#[derive(Default)]
struct Stats {
    events: u64,
    errors: u64,
    /// A moving average, so that one slow request does not jump the tile.
    latency: f64,
    revenue: u64,
    /// When the events of the last second happened.
    recent: VecDeque<u64>,
}

impl Stats {
    fn add(&mut self, event: &Event) {
        self.events += 1;
        self.errors += u64::from(event.level == Level::Error);
        self.latency = if self.events == 1 {
            f64::from(event.latency_ms)
        } else {
            self.latency * 0.98 + f64::from(event.latency_ms) * 0.02
        };
        self.revenue += event.cents;
        self.recent.push_back(event.at_ms);
        self.forget_before(event.at_ms);
    }

    /// Drops what is a second old at `now_ms`, events arriving or not.
    fn forget_before(&mut self, now_ms: u64) {
        while self.recent.front().is_some_and(|at| at + 1000 <= now_ms) {
            self.recent.pop_front();
        }
    }

    fn error_rate(&self) -> f64 {
        self.errors as f64 / self.events.max(1) as f64
    }
}

#[derive(Clone, Debug)]
enum Msg {
    Grid(GridMsg),
    Events(GridMsg),
    Feed(Feed),
    /// Starts or stops the worker's events.
    Live(bool),
    Rate(u32),
    Dark(bool),
    /// Filters the status column from code; `None` clears it.
    Status(Option<&'static str>),
}

struct Dashboard {
    orders: Orders,
    grid: GridState,
    events: Events,
    event_list: ListState,
    stats: Stats,
    sample: Sample,
    live: bool,
    rate: u32,
    control: Arc<Control>,
    /// Whether to start the worker; tests feed the dashboard themselves.
    worker: bool,
}

impl Dashboard {
    fn new(worker: bool) -> Self {
        Self {
            orders: Orders::new(ORDERS),
            grid: GridState::default(),
            events: Events::default(),
            event_list: ListState::default(),
            stats: Stats::default(),
            sample: Sample {
                at_ms: 0,
                cpu: 0.0,
                memory: 0.0,
                queue: 0.0,
            },
            live: true,
            rate: 40,
            control: Arc::new(Control {
                running: AtomicBool::new(true),
                rate: AtomicU32::new(40),
            }),
            worker,
        }
    }

    fn tile(
        &self,
        ui: &mut Ui<'_, Msg>,
        caption: &str,
        value: String,
        detail: String,
        fraction: f64,
        color: Color,
    ) {
        let theme = ui.theme().clone();
        // One thing to a screen reader, "Error rate: 0.0%, budget 5%", not
        // four pieces to be read one by one.
        let name = format!("{caption}: {value}, {detail}");
        ui.keyed(caption, |ui| {
            ui.named_group(
                name,
                Style::default()
                    .grow(1.0)
                    .width(Length::Px(TILE_WIDTH))
                    .padding(14.0)
                    .gap(6.0)
                    .radius(10.0)
                    .background(theme.surface),
                |ui| {
                    ui.label(
                        Label::new(caption).style(
                            Style::default()
                                .font_size(13.0)
                                .foreground(theme.text_muted),
                        ),
                    );
                    ui.label(Label::new(value).style(Style::default().font_size(26.0)));
                    ui.progress(
                        Progress::new(caption).style(
                            Style::default()
                                .width(Length::Percent(1.0))
                                .height(Length::Px(6.0))
                                .radius(3.0)
                                .background(theme.control)
                                .foreground(color),
                        ),
                        Some(fraction),
                    );
                    ui.label(
                        Label::new(detail).style(
                            Style::default()
                                .font_size(12.0)
                                .foreground(theme.text_muted),
                        ),
                    );
                },
            );
        });
    }

    fn tiles(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let shown = self.orders.rows.len();
        let share = |part: f64, whole: f64| if whole > 0.0 { part / whole } else { 0.0 };
        let error_rate = self.stats.error_rate();
        let rate_now = self.stats.recent.len();
        // Tiles wrap onto another line in a narrow window.
        ui.row(
            Style::default()
                .width(Length::Percent(1.0))
                .gap(12.0)
                .wrap_items(true),
            |ui| {
                self.tile(
                    ui,
                    "Orders shown",
                    grouped(shown as u64),
                    format!("of {}", grouped(self.orders.all.len() as u64)),
                    share(shown as f64, self.orders.all.len() as f64),
                    theme.accent,
                );
                self.tile(
                    ui,
                    "Revenue shown",
                    money(self.orders.revenue),
                    format!(
                        "{:.0}% of {}",
                        100.0
                            * share(
                                self.orders.revenue as f64,
                                self.orders.revenue_of_all as f64
                            ),
                        money(self.orders.revenue_of_all)
                    ),
                    share(
                        self.orders.revenue as f64,
                        self.orders.revenue_of_all as f64,
                    ),
                    theme.accent,
                );
                self.tile(
                    ui,
                    "Events",
                    grouped(self.stats.events),
                    format!("{rate_now} in the last second"),
                    share(rate_now as f64, 200.0),
                    BLUE,
                );
                self.tile(
                    ui,
                    "Error rate",
                    format!("{:.1}%", 100.0 * error_rate),
                    String::from("budget 5%"),
                    (error_rate / 0.1).min(1.0),
                    if error_rate > 0.05 {
                        theme.danger
                    } else {
                        theme.success
                    },
                );
                self.tile(
                    ui,
                    "Latency",
                    format!("{:.0} ms", self.stats.latency),
                    String::from("target 250 ms"),
                    (self.stats.latency / 500.0).min(1.0),
                    if self.stats.latency > 250.0 {
                        theme.warning
                    } else {
                        theme.success
                    },
                );
            },
        );
    }

    fn controls(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let dark = theme.is_dark();
        ui.row(
            Style::default()
                .width(Length::Percent(1.0))
                .gap(16.0)
                .align_items(Align::Center)
                .wrap_items(true),
            |ui| {
                ui.column(Style::default().grow(1.0).gap(2.0), |ui| {
                    ui.label(Label::new("Operations").style(Style::default().font_size(26.0)));
                    ui.label(
                        Label::new("Orders by region and category, and the live event stream")
                            .style(
                                Style::default()
                                    .font_size(13.0)
                                    .foreground(theme.text_muted),
                            ),
                    );
                });
                ui.switch("Live feed", self.live, Msg::Live);
                ui.slider(
                    "Events per second",
                    f64::from(self.rate),
                    1.0..=200.0,
                    1.0,
                    |rate| Msg::Rate(rate as u32),
                );
                ui.switch("Dark theme", dark, Msg::Dark);
            },
        );
    }

    fn system(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        ui.column(
            Style::default()
                .width(Length::Percent(1.0))
                .radius(10.0)
                .background(theme.surface),
            |ui| {
                // A header with a fill of its own rounds the corners it shares
                // with the card and leaves the two below it square.
                ui.label(
                    Label::new("System").style(
                        Style::default()
                            .width(Length::Percent(1.0))
                            .padding(14.0)
                            .font_weight(700)
                            .radius_corners(Corners::top(10.0))
                            .background(theme.control),
                    ),
                );
                ui.column(
                    Style::default()
                        .width(Length::Percent(1.0))
                        .padding(14.0)
                        .gap(8.0),
                    |ui| {
                        for (name, value, color) in [
                            ("CPU", self.sample.cpu, BLUE),
                            ("Memory", self.sample.memory, PURPLE),
                            ("Queue depth", self.sample.queue, theme.warning),
                        ] {
                            ui.keyed(name, |ui| {
                                ui.row(
                                    Style::default()
                                        .width(Length::Percent(1.0))
                                        .gap(10.0)
                                        .align_items(Align::Center),
                                    |ui| {
                                        ui.label(
                                            Label::new(name)
                                                .style(Style::default().width(Length::Px(112.0))),
                                        );
                                        ui.progress(
                                            Progress::new(name).style(
                                                Style::default()
                                                    .grow(1.0)
                                                    .height(Length::Px(8.0))
                                                    .radius(4.0)
                                                    .background(theme.control)
                                                    .foreground(color),
                                            ),
                                            Some(value),
                                        );
                                        ui.label(
                                            Label::new(format!("{:.0}%", value * 100.0))
                                                .style(Style::default().width(Length::Px(40.0))),
                                        );
                                    },
                                );
                            });
                        }
                    },
                );
            },
        );
    }

    fn event_list(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let options = VirtualListOptions {
            label: "Events".into(),
            row_height: 28.0,
            ..VirtualListOptions::default()
        }
        .filling();
        ui.virtual_list_with(
            &self.events,
            &self.event_list,
            options,
            Msg::Events,
            |ui, events, index, _| {
                let event = events.get(index);
                let (mark, color) = match event.level {
                    Level::Info => ("●", theme.success),
                    Level::Warn => ("▲", theme.warning),
                    Level::Error => ("✕", theme.danger),
                };
                ui.row(
                    Style::default()
                        .width(Length::Percent(1.0))
                        .padding(6.0)
                        .gap(8.0),
                    |ui| {
                        ui.keyed("mark", |ui| {
                            ui.label(Label::new(mark).style(Style::default().foreground(color)));
                        });
                        ui.keyed("time", |ui| {
                            ui.label(
                                Label::new(event.time()).style(
                                    Style::default()
                                        .font_size(13.0)
                                        .foreground(theme.text_muted),
                                ),
                            );
                        });
                        ui.keyed("text", |ui| {
                            ui.label(
                                Label::new(event.describe())
                                    .style(Style::default().font_size(13.0)),
                            );
                        });
                    },
                );
            },
        );
    }

    fn orders(&self, ui: &mut Ui<'_, Msg>, theme: &Theme) {
        ui.keyed("orders", |ui| {
            ui.column(
                Style::default()
                    .grow(1.0)
                    .shrink(1.0)
                    .height(Length::Percent(1.0))
                    .gap(8.0),
                |ui| {
                    let toolbar = Style::default()
                        .width(Length::Percent(1.0))
                        .gap(8.0)
                        .align_items(Align::Center)
                        .wrap_items(true);
                    ui.row(toolbar, |ui| {
                        ui.label(Label::new("Orders").style(Style::default().font_weight(700)));
                        ui.label(
                            Label::new("Status:")
                                .style(Style::default().foreground(theme.text_muted)),
                        );
                        ui.button(Button::new("All statuses").on_click(Msg::Status(None)));
                        for status in ["Pending", "Refunded", "Failed"] {
                            ui.keyed(status, |ui| {
                                ui.button(
                                    Button::new(format!("{status} only"))
                                        .on_click(Msg::Status(Some(status))),
                                )
                            });
                        }
                    });
                    // The grid takes the room the page leaves.
                    ui.data_grid(
                        &self.orders,
                        &self.grid,
                        VirtualListOptions {
                            label: "Orders".into(),
                            row_height: 30.0,
                            ..VirtualListOptions::default()
                        }
                        .filling(),
                        Msg::Grid,
                    );
                },
            );
        });
    }

    fn live(&self, ui: &mut Ui<'_, Msg>, theme: &Theme) {
        ui.keyed("live", |ui| {
            ui.column(
                Style::default()
                    .width(Length::Px(LIVE_WIDTH))
                    .height(Length::Percent(1.0))
                    .gap(8.0),
                |ui| {
                    self.system(ui);
                    ui.label(
                        Label::new(format!(
                            "Events · newest first · {} kept",
                            self.events.len()
                        ))
                        .style(Style::default().font_weight(700)),
                    );
                    self.event_list(ui);
                    let selected = self
                        .event_list
                        .selected()
                        .and_then(|id| self.events.index_of(id))
                        .map(|index| self.events.get(index));
                    ui.label(
                        Label::new(match selected {
                            Some(event) => {
                                format!("#{} · {:?} · {}", event.seq, event.level, event.describe())
                            }
                            None => "Select an event for its details".into(),
                        })
                        .style(
                            Style::default()
                                .font_size(13.0)
                                .foreground(theme.text_muted),
                        ),
                    );
                },
            );
        });
    }
}

impl App for Dashboard {
    type Message = Msg;

    fn init(&mut self, effects: &mut Effects<'_, Msg>) {
        if self.worker {
            let out = effects.channel(512, Msg::Feed);
            let control = self.control.clone();
            std::thread::spawn(move || feed(out, control));
        }
    }

    fn update(&mut self, message: Msg, effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::Grid(message) => {
                self.grid.apply(&message);
                match message {
                    GridMsg::Sort(column, direction) => {
                        self.orders.sort(column, direction);
                    }
                    GridMsg::FiltersApplied => {
                        let filters: Vec<(usize, &str)> = self
                            .grid
                            .applied_filters()
                            .iter()
                            .map(|(column, text)| (*column, text.as_str()))
                            .collect();
                        self.orders.filter(&filters);
                    }
                    _ => {}
                }
            }
            Msg::Events(message) => match message {
                GridMsg::Select(id) => self.event_list.select(Some(id)),
                GridMsg::Deselect => self.event_list.select(None),
                _ => {}
            },
            Msg::Feed(Feed::Event(event)) => {
                self.stats.add(&event);
                self.events.push(event);
            }
            Msg::Feed(Feed::Sample(sample)) => {
                self.stats.forget_before(sample.at_ms);
                self.sample = sample;
            }
            Msg::Live(on) => {
                self.live = on;
                self.control.running.store(on, Ordering::Relaxed);
            }
            Msg::Rate(rate) => {
                self.rate = rate;
                self.control.rate.store(rate, Ordering::Relaxed);
            }
            Msg::Dark(dark) => effects.set_theme(if dark { Theme::dark() } else { Theme::light() }),
            Msg::Status(status) => match status {
                Some(status) => {
                    self.grid.filters.insert(4, status.into());
                }
                None => {
                    self.grid.filters.remove(&4);
                }
            },
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(20.0)
            .gap(14.0);
        // A scroll view, so that a window too small for the dashboard reaches
        // the rest of it: down for what the page has no room for, and across
        // for the two columns, which keep the width they need.
        ui.scroll(page, |ui| {
            self.controls(ui);
            self.tiles(ui);
            ui.row(
                Style::default()
                    .width(Length::Percent(1.0))
                    .min_width(Length::Px(ORDERS_WIDTH + 16.0 + LIVE_WIDTH))
                    .min_height(Length::Px(MIN_BODY))
                    .grow(1.0)
                    .shrink(1.0)
                    .gap(16.0),
                |ui| {
                    self.orders(ui, &theme);
                    self.live(ui, &theme);
                },
            );
        });
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run(
        AppOptions {
            title: "Glassmere / Dashboard".into(),
            size: Size::new(1360.0, 860.0),
            frame_limit: smoke.then_some(3),
            ..AppOptions::default()
        },
        Dashboard::new(true),
    )?;
    if smoke {
        println!("DASHBOARD_SMOKE_OK");
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/reachable/mod.rs"]
mod reachable;

#[cfg(test)]
mod tests {
    use super::*;
    use glassmere::{Action, FILTER_DELAY, MIN_NON_TEXT_CONTRAST, NodeSnapshot, Primitive, Role};
    use glassmere_testing::{Harness, assert_snapshot};

    const SNAPSHOTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/snapshots");

    fn dashboard(worker: bool) -> Harness<Dashboard> {
        dashboard_in(Size::new(1360.0, 860.0), worker)
    }

    fn dashboard_in(size: Size, worker: bool) -> Harness<Dashboard> {
        Harness::app(size, Dashboard::new(worker))
    }

    #[test]
    fn the_orders_total_agrees_its_noun_with_the_count() {
        assert_eq!(orders_text(0), "0 orders");
        assert_eq!(orders_text(1), "1 order");
        assert_eq!(orders_text(12_000), "12,000 orders");
    }

    fn event(seq: u64, level: Level) -> Event {
        Event {
            seq,
            at_ms: seq * 100,
            level,
            source: "checkout",
            text: "order placed",
            latency_ms: 100,
            cents: 2500,
        }
    }

    /// Whether the rows are in order of `key`, ascending or descending.
    fn sorted_by<K: Ord>(orders: &Orders, descending: bool, key: impl Fn(&Order) -> K) -> bool {
        orders.rows.windows(2).all(|pair| {
            let (a, b) = (
                key(&orders.all[pair[0] as usize]),
                key(&orders.all[pair[1] as usize]),
            );
            if descending { a >= b } else { a <= b }
        })
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        let harness = dashboard(false);
        let scroll = reachable::scroll(harness.context());
        assert_eq!((scroll.maximum, scroll.maximum_x), (0.0, 0.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
    }

    /// The rows of the orders grid or the live list, whichever has `label`.
    /// A grid carries the name and its rows scroll, so the rows are the
    /// scrolling node that is the named node or a child of it.
    fn list(harness: &Harness<Dashboard>, label: &str) -> NodeSnapshot {
        let context = harness.context();
        let named = context
            .snapshots()
            .into_iter()
            .find(|node| {
                node.semantics.label == label
                    && (node.scroll.is_some() || node.semantics.role == Role::Grid)
            })
            .unwrap_or_else(|| panic!("no node labelled {label:?}"));
        std::iter::once(named.id)
            .chain(named.children.iter().copied())
            .filter_map(|id| context.node(id))
            .find(|node| node.scroll.is_some())
            .unwrap_or_else(|| panic!("{label:?} has no rows that scroll"))
    }

    #[test]
    fn a_window_of_1100_by_780_shows_the_whole_page() {
        let harness = dashboard_in(Size::new(1100.0, 780.0), false);
        let scroll = reachable::scroll(harness.context());
        assert_eq!((scroll.maximum, scroll.maximum_x), (0.0, 0.0));
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        for label in ["Orders", "Events"] {
            let bounds = list(&harness, label).bounds;
            assert!(
                bounds.y + bounds.height <= 780.0,
                "{label} is at {bounds:?}"
            );
        }
    }

    #[test]
    fn a_small_window_scrolls_down_to_the_lists_and_across_to_the_live_column() {
        let mut harness = dashboard_in(Size::new(700.0, 500.0), false);
        assert_eq!(
            reachable::out_of_reach(harness.context()),
            Vec::<String>::new()
        );
        let scroll = reachable::scroll(harness.context());
        assert!(scroll.maximum > 0.0 && scroll.maximum_x > 0.0, "{scroll:?}");
        // The lists keep a height to read in, instead of giving way to the
        // window until nothing is left of them.
        for label in ["Orders", "Events"] {
            let height = list(&harness, label).bounds.height;
            assert!(height >= 200.0, "{label} is {height} tall");
        }
        reachable::scroll_to_end(&mut harness);
        let page = reachable::page(harness.context()).id;
        harness.action(page, Action::ScrollByX(100_000.0));
        harness.run();
        for label in ["Orders", "Events"] {
            let bounds = list(&harness, label).bounds;
            assert!(
                bounds.y + bounds.height <= 500.0 && bounds.x + bounds.width <= 700.0,
                "{label} is at {bounds:?}"
            );
        }
    }

    #[test]
    fn the_grid_body_takes_the_room_the_window_leaves() {
        let harness = dashboard(false);
        let tallest = harness
            .context()
            .snapshots()
            .into_iter()
            .filter(|node| node.semantics.label == "Orders")
            .map(|node| node.bounds.height)
            .fold(0.0_f32, f32::max);
        // A window 860 tall, less the heading, tiles, buttons and the grid's
        // own header and totals, still leaves most of it to the rows.
        assert!(tallest > 400.0, "the rows are {tallest} tall");
    }

    #[test]
    fn it_generates_more_than_ten_thousand_orders_with_stable_identities() {
        let orders = Orders::new(ORDERS);
        assert!(orders.len() >= 10_000);
        for at in [0, 1, 4_999, 11_999] {
            assert_eq!(orders.index_of(orders.item_id(at)), Some(at));
        }
        assert_eq!(orders.index_of(ItemId(ORDERS)), None);
        // The same orders every run.
        assert_eq!(orders.cell(0, 1), Orders::new(ORDERS).cell(0, 1));
    }

    #[test]
    fn clicking_a_header_sorts_and_clicking_again_reverses() {
        let mut harness = dashboard(false);
        let header = harness.by_label("Amount");
        harness.click(header);
        let orders = &harness.state().orders;
        assert_eq!(
            harness.state().grid.sort,
            Some((5, SortDirection::Ascending))
        );
        assert_eq!(orders.len(), ORDERS as usize);
        assert!(sorted_by(orders, false, |order| order.cents));
        let cheapest = orders.order(0).cents;

        harness.click(header);
        let orders = &harness.state().orders;
        assert!(sorted_by(orders, true, |order| order.cents));
        assert!(orders.order(0).cents > cheapest);

        let header = harness.by_label("Customer");
        harness.click(header);
        let orders = &harness.state().orders;
        assert!(sorted_by(orders, false, |order| orders.customers
            [order.customer]
            .clone()));
    }

    #[test]
    fn typing_under_a_header_filters_once_typing_pauses() {
        let mut harness = dashboard(false);
        harness.set_now(Duration::ZERO);
        let field = harness.by_label("Filter Region");
        harness.focus(field);
        harness.type_text("asia");
        harness.run();
        assert_eq!(harness.state().orders.len(), ORDERS as usize, "not yet");

        harness.advance(FILTER_DELAY + Duration::from_millis(1));
        harness.run();
        let orders = &harness.state().orders;
        assert!(orders.len() > 1_000 && orders.len() < ORDERS as usize / 2);
        assert!((0..orders.len()).all(|row| orders.cell(row, 2) == "Asia"));
        let footer = orders.footer();
        assert_eq!(
            footer[0][1],
            format!("{} orders", grouped(orders.len() as u64))
        );
        assert_eq!(footer[0][5], money(orders.revenue));
        let shown = harness.state().orders.len() as u64;
        harness.by_label(&format!(
            "Orders shown: {}, of {}",
            grouped(shown),
            grouped(ORDERS)
        ));
    }

    #[test]
    fn a_filter_keeps_the_sort_and_a_sort_keeps_the_filter() {
        let mut harness = dashboard(false);
        harness.send(Msg::Grid(GridMsg::Sort(5, SortDirection::Descending)));
        harness.send(Msg::Status(Some("Refunded")));
        harness.run();

        let orders = &harness.state().orders;
        assert!(orders.len() > 100 && orders.len() < ORDERS as usize / 4);
        assert!((0..orders.len()).all(|row| orders.cell(row, 4) == "Refunded"));
        assert!(sorted_by(orders, true, |order| order.cents));

        harness.send(Msg::Grid(GridMsg::Sort(6, SortDirection::Ascending)));
        let orders = &harness.state().orders;
        assert!((0..orders.len()).all(|row| orders.cell(row, 4) == "Refunded"));
        assert!(sorted_by(orders, false, |order| order.day));

        harness.send(Msg::Status(None));
        harness.run();
        assert_eq!(harness.state().orders.len(), ORDERS as usize);
        assert!(sorted_by(&harness.state().orders, false, |order| order.day));
    }

    #[test]
    fn the_status_buttons_filter_from_code() {
        let mut harness = dashboard(false);
        let failed = harness.by_label("Failed only");
        harness.click(failed);
        harness.run();
        let orders = &harness.state().orders;
        assert!(!orders.is_empty() && orders.len() < ORDERS as usize / 4);
        assert!((0..orders.len()).all(|row| orders.cell(row, 4) == "Failed"));

        let all = harness.by_label("All statuses");
        harness.click(all);
        harness.run();
        assert_eq!(harness.state().orders.len(), ORDERS as usize);
    }

    #[test]
    fn events_list_newest_first_and_the_oldest_fall_off() {
        // The model and the totals alone: a frame for each of thousands of
        // events would only measure the debug build.
        let (mut events, mut stats) = (Events::default(), Stats::default());
        let total = KEPT as u64 + 10;
        for seq in 1..=total {
            let level = if seq % 20 == 0 {
                Level::Error
            } else {
                Level::Info
            };
            let event = event(seq, level);
            stats.add(&event);
            events.push(event);
        }
        assert_eq!(events.len(), KEPT);
        assert_eq!(events.item_id(0), ItemId(total));
        assert_eq!(events.index_of(ItemId(total)), Some(0));
        assert_eq!(events.index_of(ItemId(10)), None, "fell off");
        assert_eq!(events.index_of(ItemId(11)), Some(KEPT - 1));
        assert_eq!(events.index_of(ItemId(total + 1)), None);
        assert!(events.label(0).ends_with("checkout: order placed (100 ms)"));
        assert_eq!(stats.events, total);
        assert_eq!(stats.errors, total / 20);
        assert_eq!(stats.recent.len(), 10, "one second of 100 ms events");
        assert_eq!(stats.revenue, 2500 * total);
    }

    #[test]
    fn the_error_tile_follows_the_stream() {
        let mut harness = dashboard(false);
        harness.by_label("Error rate: 0.0%, budget 5%");
        for seq in 1..=10 {
            let level = if seq <= 2 { Level::Error } else { Level::Info };
            harness.send(Msg::Feed(Feed::Event(event(seq, level))));
        }
        harness.by_label("Error rate: 20.0%, budget 5%");
        harness.by_label("Events: 10, 10 in the last second");
    }

    #[test]
    fn the_system_card_has_a_header_round_on_top_and_square_below() {
        let harness = dashboard(false);
        let headers: Vec<_> = (harness.context().scene().primitives.iter())
            .filter_map(|primitive| match primitive {
                Primitive::RoundedQuad { rect, corners, .. } => Some((rect.height, *corners)),
                _ => None,
            })
            .collect();
        assert_eq!(headers.len(), 1, "{headers:?}");
        assert_eq!(headers[0].1, Corners::top(10.0));
    }

    /// Whether something of the window is painted as a quad in `color`.
    fn quad_painted(harness: &Harness<Dashboard>, color: Color) -> bool {
        (harness.context().scene().primitives.iter())
            .any(|primitive| matches!(primitive, Primitive::Quad { color: c, .. } if *c == color))
    }

    /// The colour of the first text in the window that reads `text`.
    fn text_color(harness: &Harness<Dashboard>, text: &str) -> Color {
        harness
            .context()
            .scene()
            .primitives
            .iter()
            .find_map(|primitive| match primitive {
                Primitive::Text {
                    text: shown, color, ..
                }
                | Primitive::StyledText {
                    text: shown, color, ..
                } if shown == text => Some(*color),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {text:?} is painted"))
    }

    /// Nobody looked at the window under the light theme; this stands in for
    /// it: the marks and bars that tell levels apart are the theme's colours,
    /// or series colours that hold against both surfaces, and each is 3 : 1
    /// against the surface it is on.
    #[test]
    fn levels_and_bars_come_from_the_theme_and_stay_visible() {
        let mut harness = dashboard(false);
        let levels = [Level::Error, Level::Warn, Level::Info];
        for seq in 1..=10 {
            let level = if seq <= 2 {
                levels[0]
            } else {
                levels[1 + seq as usize % 2]
            };
            harness.send(Msg::Feed(Feed::Event(event(seq, level))));
        }
        harness.send(Msg::Feed(Feed::Sample(Sample {
            at_ms: 0,
            cpu: 0.5,
            memory: 0.5,
            queue: 0.5,
        })));
        for (name, theme) in [("dark", Theme::dark()), ("light", Theme::light())] {
            harness.send(Msg::Dark(name == "dark"));
            let marks = [
                ("✕", theme.danger),
                ("▲", theme.warning),
                ("●", theme.success),
            ];
            for (mark, expected) in marks {
                assert_eq!(text_color(&harness, mark), expected, "{name}: {mark}");
            }
            // The error tile is over its budget, so its bar is the danger colour.
            for color in [theme.danger, theme.warning, theme.success, BLUE, PURPLE] {
                assert!(quad_painted(&harness, color), "{name}: no bar in {color:?}");
                let ratio = color.contrast_ratio(theme.surface);
                assert!(
                    ratio >= MIN_NON_TEXT_CONTRAST,
                    "{name}: {color:?} is {ratio:.2} : 1"
                );
            }
        }
    }

    #[test]
    fn the_worker_streams_events_and_the_switch_stops_it() {
        let mut harness = dashboard(true);
        let started = std::time::Instant::now();
        while harness.state().events.is_empty() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
            harness.run();
        }
        assert!(!harness.state().events.is_empty(), "the worker sent events");
        assert!(harness.state().stats.events > 0);

        harness.send(Msg::Live(false));
        assert!(
            !harness.state().control.running.load(Ordering::Relaxed),
            "the switch tells the worker to stop"
        );
        // Whatever was in flight arrives, however late a busy machine
        // schedules the worker; then nothing more does, for three quiet
        // stretches of a quarter second in a row (the worker ticks every
        // tenth of a second).
        let (mut stopped, mut quiet) = (harness.state().events.len(), 0);
        let begin = std::time::Instant::now();
        while quiet < 3 && begin.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(250));
            harness.run();
            let now = harness.state().events.len();
            quiet = if now == stopped { quiet + 1 } else { 0 };
            stopped = now;
        }
        assert_eq!(
            quiet, 3,
            "events kept arriving after the switch stopped them"
        );

        harness.send(Msg::Live(true));
        assert!(
            harness.state().control.running.load(Ordering::Relaxed),
            "and it tells the worker to start"
        );
        let started = std::time::Instant::now();
        while harness.state().events.len() == stopped && started.elapsed() < Duration::from_secs(5)
        {
            std::thread::sleep(Duration::from_millis(20));
            harness.run();
        }
        assert!(
            harness.state().events.len() > stopped,
            "and it starts again"
        );
    }

    #[test]
    fn the_events_of_the_last_second_run_out_when_the_stream_stops() {
        let mut harness = dashboard(true);
        let started = std::time::Instant::now();
        while harness.state().events.is_empty() && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
            harness.run();
        }
        assert!(
            !harness.state().stats.recent.is_empty(),
            "the last second holds events while the feed runs"
        );
        harness.send(Msg::Live(false));
        let stopped = std::time::Instant::now();
        while !harness.state().stats.recent.is_empty() && stopped.elapsed() < Duration::from_secs(5)
        {
            std::thread::sleep(Duration::from_millis(100));
            harness.run();
        }
        assert!(
            harness
                .context()
                .snapshots()
                .iter()
                .any(|node| node.semantics.label.ends_with(", 0 in the last second"))
        );
    }

    #[test]
    fn money_and_dates_are_written_out() {
        assert_eq!(money(123_456_789), "$1,234,567.89");
        assert_eq!(money(5), "$0.05");
        assert_eq!(money(100_000), "$1,000.00");
        assert_eq!(date(0), "2026-01-01");
        assert_eq!(date(59), "2026-03-01");
        assert_eq!(date(364), "2026-12-31");
    }

    /// What a screen reader is given at startup: every control's role, label
    /// and state. A change here is a change users of assistive technology
    /// hear; accept it with `UPDATE_SNAPSHOTS=1` once it has been reviewed.
    #[test]
    fn the_window_s_accessibility_tree_is_what_was_recorded() {
        let harness = dashboard(false);
        assert_snapshot(
            SNAPSHOTS,
            "dashboard-accessibility",
            &harness.snapshot_accessibility(),
        );
    }
}
