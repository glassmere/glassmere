#![cfg(feature = "std")]
//! `App::launched_again`: a later start's arguments reach the app's own
//! `update`, with the files among them made absolute.
mod support;

use glassmere_core::{App, Effects, Launch, Ui};
use std::ffi::OsString;
use support::Host;

#[derive(Default)]
struct Opener {
    opened: Vec<std::path::PathBuf>,
    args: usize,
}

impl App for Opener {
    type Message = ();
    fn update(&mut self, _: (), _: &mut Effects<'_, ()>) {}
    fn view(&self, ui: &mut Ui<'_, ()>) {
        ui.label(format!("{} files", self.opened.len()));
    }
    fn launched_again(&mut self, launch: Launch, _: &mut Effects<'_, ()>) {
        self.args = launch.args.len();
        self.opened = launch.files;
    }
}

#[test]
fn files_are_the_arguments_that_exist_made_absolute() {
    let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let launch = Launch::new(
        vec![
            OsString::from("Cargo.toml"),
            OsString::from("--flag"),
            OsString::from("no-such-file.txt"),
            OsString::new(),
        ],
        directory.clone(),
    );
    assert_eq!(launch.files, vec![directory.join("Cargo.toml")]);
    assert_eq!(launch.args.len(), 4);
}

#[test]
fn the_app_is_told_in_its_own_update() {
    let mut host = Host::new(Opener::default(), glassmere_scene::Size::new(200.0, 100.0));
    host.frame();
    let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let launch = Launch::new(vec![OsString::from("Cargo.toml")], directory);
    host.driver.launched_again(&mut host.app, launch);
    host.frame();
    assert_eq!(host.app.args, 1);
    assert_eq!(host.app.opened.len(), 1);
}
