//! Motion: enter, exit and layout animations on a list of toasts, a dialog and
//! a menu, state transitions, and keyframes with static layers.
//! `--reduced-motion` turns them down.
//! Run it with `cargo run -p glassmere-examples --example animations`.
use glassmere::{
    Align, Animation, App, AppOptions, Button, Color, DialogOptions, Easing, Effect, Effects,
    Keyframe, Label, Length, MenuItem, Paint, Repeat, Size, Style, TextWrap, Theme, Transform,
    Transition, Ui, run,
};

#[derive(Clone)]
enum Msg {
    AddToast,
    RemoveFirst,
    RotateOrder,
    ToggleExpanded,
    OpenDialog,
    SetDialog(bool),
    Dismiss(u32),
    Menu(usize),
}

struct Animations {
    toasts: Vec<u32>,
    next_toast: u32,
    dialog: bool,
    expanded: bool,
}

impl App for Animations {
    type Message = Msg;

    fn update(&mut self, message: Msg, _effects: &mut Effects<'_, Msg>) {
        match message {
            Msg::AddToast => {
                self.toasts.insert(0, self.next_toast);
                self.next_toast += 1;
            }
            Msg::RemoveFirst => {
                if !self.toasts.is_empty() {
                    self.toasts.remove(0);
                }
            }
            Msg::RotateOrder => {
                if self.toasts.len() > 1 {
                    self.toasts.rotate_left(1);
                }
            }
            Msg::ToggleExpanded => self.expanded = !self.expanded,
            Msg::OpenDialog => self.dialog = true,
            Msg::SetDialog(open) => self.dialog = open,
            Msg::Dismiss(toast) => self.toasts.retain(|other| *other != toast),
            Msg::Menu(index) => {
                self.toasts = match index {
                    0 => Vec::new(),
                    _ => vec![self.next_toast],
                };
                self.next_toast += 1;
            }
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        let theme = ui.theme().clone();
        // Wrapped, so that a narrow window does not make the page scroll sideways.
        let heading = Style::default()
            .font_weight(700)
            .font_size(18.0)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let muted = Style::default()
            .font_size(13.0)
            .foreground(theme.text_muted)
            .wrap(TextWrap::Word)
            .width(Length::Percent(1.0));
        let page = Style::default()
            .width(Length::Percent(1.0))
            .height(Length::Percent(1.0))
            .padding(24.0)
            .gap(14.0);
        // A scroll view, so that a window smaller than the page can reach all of it.
        ui.scroll(page, |ui| {
            state_transitions(ui, &theme, &heading, &muted);

            keyframes_and_static_layers(ui, &theme, &heading);

            self.enter_exit_and_layout(ui, &theme, &heading, &muted);
        });
        self.animated_dialog(ui);
    }
}

impl Animations {
    fn enter_exit_and_layout(
        &self,
        ui: &mut Ui<'_, Msg>,
        theme: &Theme,
        heading: &Style,
        muted: &Style,
    ) {
        ui.label(Label::new("Enter, exit and layout").style(heading.clone()));
        ui.row(
            Style::default()
                .gap(8.0)
                .width(Length::Percent(1.0))
                .wrap_items(true),
            |ui| {
                ui.button(Button::new("Add toast").on_click(Msg::AddToast));
                ui.button(Button::new("Remove first").on_click(Msg::RemoveFirst));
                ui.button(Button::new("Rotate order").on_click(Msg::RotateOrder));
                ui.button(
                    Button::new(if self.expanded { "Collapse" } else { "Expand" })
                        .on_click(Msg::ToggleExpanded),
                );
                ui.button(Button::new("Open dialog").on_click(Msg::OpenDialog));
                // What every menu, drop-down list and popover in it comes and goes with.
                let slide = Effect::slide(0.0, -6.0, 140);
                ui.popup_effects(Some(slide), Some(Effect::fade(100)), |ui| {
                    let items = [
                        MenuItem::new("Dismiss all"),
                        MenuItem::new("Only a new one"),
                    ];
                    ui.menu("Toasts", &items, Msg::Menu);
                });
            },
        );
        if self.expanded {
            ui.label(
                Label::new(
                    "This block enters with a slide and pushes the toasts down; they follow \
                     with a layout transition instead of jumping.",
                )
                .style(
                    muted
                        .clone()
                        .enter(Effect::slide(0.0, -8.0, 180))
                        .exit(Effect::fade(120)),
                ),
            );
        }
        for toast in &self.toasts {
            ui.keyed(format!("toast-{toast}"), |ui| {
                ui.row(
                    Style::default()
                        .padding(10.0)
                        .gap(12.0)
                        .radius(8.0)
                        .width(Length::Percent(1.0))
                        .max_width(Length::Px(360.0))
                        .background(theme.surface)
                        .align_items(Align::Center)
                        .layout_transition(Transition::new(220).easing(Easing::EaseInOut))
                        .enter(Effect::slide(-24.0, 0.0, 220))
                        .exit(Effect::slide(40.0, 0.0, 200)),
                    |ui| {
                        ui.label(
                            Label::new(format!("Toast #{toast}")).style(Style::default().grow(1.0)),
                        );
                        ui.button(Button::new("Dismiss").on_click(Msg::Dismiss(*toast)));
                    },
                );
            });
        }
    }

    fn animated_dialog(&self, ui: &mut Ui<'_, Msg>) {
        ui.dialog(
            "animated",
            self.dialog,
            DialogOptions::new("Animated dialog").style(
                Style::default()
                    .enter(Effect::zoom(0.92, 160))
                    .exit(Effect::zoom(0.96, 120)),
            ),
            Msg::SetDialog,
            |ui| {
                ui.label(
                    Label::new("The panel zooms in, and fades out after it is removed.").style(
                        Style::default()
                            .wrap(TextWrap::Word)
                            .width(Length::Percent(1.0)),
                    ),
                );
                ui.button(Button::new("Close").on_click(Msg::SetDialog(false)));
            },
        );
    }
}

fn state_transitions(ui: &mut Ui<'_, Msg>, theme: &Theme, heading: &Style, muted: &Style) {
    ui.label(Label::new("State transitions").style(heading.clone()));
    ui.label(
        Label::new(
            "Hover and press: colours, opacity and transforms ease between states. \
                 Transforms are visual only, so hit testing keeps the layout bounds.",
        )
        .style(muted.clone()),
    );
    // Ancestors clip to their bounds, so rows leave room for transformed pixels.
    ui.row(
        Style::default()
            .gap(12.0)
            .padding(8.0)
            .width(Length::Percent(1.0))
            .wrap_items(true),
        |ui| {
            let ease = Transition::new(160);
            ui.button(
                Button::new("Colour").style(
                    // The window colour is the one that reads on the accent in
                    // both themes; the rose of the hover needs dark text in both.
                    Style::button()
                        .background(theme.accent)
                        .foreground(theme.window)
                        .transition(ease)
                        .on_hover(Paint {
                            background: Some(Color(232, 93, 117, 255)),
                            foreground: Some(Color(15, 23, 34, 255)),
                            ..Paint::default()
                        }),
                ),
            );
            ui.button(
                Button::new("Lift").style(
                    Style::button()
                        .transition(ease)
                        .on_hover(Paint::transform(Transform {
                            translate: (0.0, -3.0),
                            scale: (1.06, 1.06),
                            rotate: 0.0,
                        }))
                        .on_pressed(Paint::transform(Transform::scale(0.94))),
                ),
            );
            ui.button(
                Button::new("Fade").style(
                    Style::button()
                        .transition(Transition::new(300).easing(Easing::EaseInOut))
                        .on_hover(Paint::opacity(0.35)),
                ),
            );
            ui.button(
                Button::new("Tilt").style(
                    Style::button()
                        .transition(
                            Transition::new(260).easing(Easing::CubicBezier(0.3, 1.8, 0.6, 1.0)),
                        )
                        .on_hover(Paint::transform(Transform::rotate(-6.0))),
                ),
            );
        },
    );
}

fn keyframes_and_static_layers(ui: &mut Ui<'_, Msg>, theme: &Theme, heading: &Style) {
    ui.label(Label::new("Keyframes and static layers").style(heading.clone()));
    ui.row(
        Style::default()
            .gap(24.0)
            .padding(16.0)
            .align_items(Align::Center)
            .width(Length::Percent(1.0))
            .wrap_items(true),
        |ui| {
            let tile = Style::default()
                .width(Length::Px(44.0))
                .height(Length::Px(44.0))
                .radius(8.0);
            ui.label(
                Label::new("").style(
                    tile.clone()
                        .background(theme.accent)
                        .animation(Animation::spin(1600)),
                ),
            );
            ui.label(
                Label::new("").style(
                    tile.clone()
                        .radius(22.0)
                        .background(Color(232, 93, 117, 255))
                        .animation(Animation::pulse(0.25, 900)),
                ),
            );
            ui.label(
                Label::new("").style(
                    tile.clone().background(Color(240, 180, 40, 255)).animation(
                        Animation::new(
                            vec![
                                Keyframe::at(0.0).transform(Transform::translate(0.0, 0.0)),
                                Keyframe::at(0.5)
                                    .transform(Transform::translate(0.0, -14.0))
                                    .background(Color(250, 120, 40, 255)),
                                Keyframe::at(1.0).transform(Transform::translate(0.0, 0.0)),
                            ],
                            700,
                        )
                        .easing(Easing::EaseInOut)
                        .repeat(Repeat::Forever),
                    ),
                ),
            );
            // A resting layer: group opacity and rotation, text included.
            ui.container(
                Style::default()
                    .padding(12.0)
                    .radius(8.0)
                    .max_width(Length::Percent(1.0))
                    .background(theme.surface)
                    .opacity(0.8)
                    .transform(Transform::rotate(-4.0)),
                |ui| {
                    ui.label(
                        Label::new("Rotated group at 80% opacity")
                            .style(Style::default().wrap(TextWrap::Word)),
                    );
                },
            );
        },
    );
}

/// The window the example opens in.
const SIZE: Size = Size::new(900.0, 780.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let open = std::env::args().any(|arg| arg == "--open");
    // Without the flag the application follows the system, where the host reads
    // it (Windows, and GNOME through gsettings).
    let reduced_motion = std::env::args().any(|arg| arg == "--reduced-motion");
    let toasts = if open { vec![1, 2, 3] } else { vec![1] };
    let next_toast = toasts.len() as u32 + 1;
    run(
        AppOptions {
            title: "Glassmere / Animations".into(),
            size: SIZE,
            frame_limit: smoke.then_some(3),
            reduced_motion,
            ..AppOptions::default()
        },
        Animations {
            toasts,
            next_toast,
            dialog: false,
            expanded: open,
        },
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
    use glassmere_testing::Harness;

    /// Everything the page can show: the details block and three toasts.
    fn open(size: Size) -> Harness<Animations> {
        Harness::app(
            size,
            Animations {
                toasts: vec![1, 2, 3],
                next_toast: 4,
                dialog: false,
                expanded: true,
            },
        )
    }

    #[test]
    fn the_default_window_shows_the_whole_page() {
        assert_eq!(page_scroll(&open(SIZE)).maximum, 0.0);
    }

    #[test]
    fn a_small_window_scrolls_to_the_toasts_and_keeps_the_buttons_inside() {
        assert_page_reachable(&mut open(SMALL), SMALL);
    }
}
