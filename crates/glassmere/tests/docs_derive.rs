#![cfg(feature = "derive")]
//! Pins the claims of the `glassmere-derive` documentation about numbers: the
//! crate-level example compiles, a number steps by one unless `step` says
//! otherwise, a float shows as many decimals as its step has unless
//! `decimals` says otherwise, an integer shows none and keeps its type's range,
//! and an optional number starts within its range.
use glassmere::{
    Color, Effects, Properties, PropertyChoice, PropertyGridOptions, PropertyGridState,
    PropertyMsg, Size, Ui,
};
use glassmere_testing::Harness;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Top,
}

#[allow(dead_code, reason = "compiled for the guide, and never called")]
fn edit_anchor<M: 'static>(
    ui: &mut Ui<'_, M>,
    label: &str,
    anchor: &Anchor,
    on: impl Fn(Anchor) -> M + 'static,
) {
    let _ = (ui, label, anchor, on);
}

#[derive(Properties)]
#[allow(dead_code, reason = "the fields are read through the derive only")]
struct Shadow {
    blur: f32,
}

#[derive(Properties)]
#[allow(dead_code, reason = "the fields are read through the derive only")]
struct Card {
    #[property(group = "Content")]
    title: String,
    #[property(choices("Start", "Center", "End"))]
    align: usize,
    #[property(
        group = "Layout",
        min = 80.0,
        max = 420.0,
        step = 10.0,
        suffix = " px",
        default = 260.0
    )]
    width: f64,
    #[property(name = "Corner radius", min = 0, max = 60)]
    radius: u8,
    #[property(group = "Appearance")]
    fill: Color,
    #[property(flatten)]
    shadow: Shadow,
    #[property(readonly)]
    revision: u32,
    #[property(with = edit_anchor)]
    anchor: Anchor,
    #[property(skip)]
    cache: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, PropertyChoice)]
pub enum Side {
    Top,
    #[property(name = "Bottom edge")]
    Bottom,
    TopLeft,
}

#[derive(Properties)]
struct Numbers {
    plain: f32,
    #[property(step = 0.25)]
    stepped: f32,
    #[property(decimals = 3)]
    precise: f64,
    whole: i32,
    #[property(min = 5, max = 10)]
    ranged: Option<i32>,
    #[property(min = -10.0, max = -2.0)]
    below: Option<f64>,
    side: Side,
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Grid(PropertyMsg),
    Numbers(NumbersMsg),
}

struct App {
    state: PropertyGridState,
    numbers: Numbers,
}

impl glassmere::App for App {
    type Message = Msg;
    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Grid(grid) => self.state.apply(&grid),
            Msg::Numbers(message) => self.numbers.apply(message),
        }
    }
    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.keyed("grid", |ui| {
            ui.property_grid(
                &self.state,
                PropertyGridOptions::new("Numbers"),
                Msg::Grid,
                |grid| self.numbers.properties(grid, Msg::Numbers),
            );
        });
    }
}

/// The number field of the row named `name`.
fn field(h: &Harness<App>, name: &str) -> glassmere::NodeId {
    let row = format!("row:{name}");
    h.find(&["grid", "$rows", &row, "$editor", "$value", "$field"])
}

/// The value shown by the number field of a row.
fn shown(h: &Harness<App>, name: &str) -> String {
    h.context()
        .node(field(h, name))
        .unwrap()
        .value
        .clone()
        .unwrap()
}

#[test]
fn numbers_step_by_one_integers_show_no_decimals_and_optional_numbers_start_in_range() {
    let mut h = Harness::app(
        Size::new(600.0, 800.0),
        App {
            state: PropertyGridState::default(),
            numbers: Numbers {
                plain: 1.0,
                stepped: 1.0,
                precise: 1.0,
                whole: 1,
                ranged: None,
                below: None,
                side: Side::Top,
            },
        },
    );
    let numeric = |name: &str| h.context().node(field(&h, name)).unwrap().numeric.unwrap();
    // A number steps by 1 unless `step` says otherwise.
    assert_eq!(numeric("Plain").step, 1.0);
    assert_eq!(numeric("Stepped").step, 0.25);
    // A float shows as many decimals as its step has, `decimals` sets them,
    // and an integer shows none.
    assert_eq!(shown(&h, "Plain"), "1");
    assert_eq!(shown(&h, "Stepped"), "1.00");
    assert_eq!(shown(&h, "Precise"), "1.000");
    assert_eq!(shown(&h, "Whole"), "1");
    // An integer keeps its type's range.
    let whole = numeric("Whole");
    assert_eq!(
        (whole.min, whole.max),
        (f64::from(i32::MIN), f64::from(i32::MAX))
    );
    // Setting an optional number gives zero within the range: the nearest bound.
    assert_eq!(shown(&h, "Ranged"), "5");
    assert_eq!(shown(&h, "Below"), "-2");
    for row in ["row:Ranged", "row:Below"] {
        let set = h.find(&["grid", "$rows", row, "$editor", "$set"]);
        h.click(set);
    }
    assert_eq!(h.state().numbers.ranged, Some(5));
    assert_eq!(h.state().numbers.below, Some(-2.0));
    assert_eq!(
        <Side as PropertyChoice>::NAMES,
        ["Top", "Bottom edge", "Top left"]
    );
}
