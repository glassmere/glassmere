//! Pins what the `Harness` and `assert_snapshot` documentation says: how the
//! finders and `path` name nodes declared with and without keys, what the
//! input helpers do with a node that cannot take them, and what
//! `assert_snapshot` does with `UPDATE_SNAPSHOTS`, a missing file and a
//! difference.
use glassmere_core::{App, Button, Effects, Key, Style, Ui};
use glassmere_scene::Size;
use glassmere_testing::{Harness, assert_snapshot};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

#[derive(Clone)]
enum Msg {
    Text(String),
    Click,
}

#[derive(Default)]
struct Form {
    text: String,
    clicks: u32,
    hidden: bool,
}

impl App for Form {
    type Message = Msg;

    fn update(&mut self, message: Msg, _: &mut Effects<'_, Msg>) {
        match message {
            Msg::Text(text) => self.text = text,
            Msg::Click => self.clicks += 1,
        }
    }

    fn view(&self, ui: &mut Ui<'_, Msg>) {
        ui.column(Style::default(), |ui| {
            ui.label("hello");
            ui.keyed("actions", |ui| {
                ui.row(Style::default(), |ui| {
                    if !self.hidden {
                        ui.button(Button::new("Go").on_click(Msg::Click));
                    }
                    ui.text_input("Name", &self.text, Msg::Text);
                });
            });
        });
    }
}

fn form() -> Harness<Form> {
    Harness::app(Size::new(300.0, 200.0), Form::default())
}

fn panic_text(result: std::thread::Result<()>) -> String {
    let payload = result.unwrap_err();
    match payload.downcast::<String>() {
        Ok(text) => *text,
        Err(payload) => (*payload.downcast::<&str>().unwrap()).to_owned(),
    }
}

#[test]
fn paths_use_explicit_keys_and_call_sites_and_find_follows_them() {
    let h = form();
    let go = h.by_label("Go");
    let path = h.path(go);
    let parts: Vec<&str> = path.split('/').collect();
    assert_eq!(parts.len(), 3, "{path}");
    assert!(parts[0].starts_with("docs_harness.rs:"), "{path}");
    assert_eq!(parts[1], "actions");
    assert!(parts[2].starts_with("docs_harness.rs:"), "{path}");
    assert_eq!(h.find(&parts), go);
    assert_eq!(h.path(h.context().root()), "");
    assert_eq!(h.find(&[]), h.context().root());
    // Indentation is two spaces per level and unkeyed nodes are `#n`.
    let tree = h.snapshot_tree();
    assert_eq!(
        tree,
        "#0 Column Group \"\"\n  #0 Label Label \"hello\"\n  actions Row Group \"\"\n    #0 Button Button \"Go\" [focusable]\n    #1 TextInput TextInput \"Name\" [focusable]\n"
    );
    let message = panic_text(catch_unwind(AssertUnwindSafe(|| {
        h.find(&[parts[0], "missing"]);
    })));
    assert!(
        message.contains("\"missing\"")
            && message.contains("actions")
            && message.contains("available"),
        "{message}"
    );
}

#[test]
fn finders_by_label_need_exactly_one_match() {
    let h = form();
    assert!(h.query_label("Go").is_some());
    assert!(h.query_label("G").is_none());
    let message = panic_text(catch_unwind(AssertUnwindSafe(|| {
        h.by_label("G");
    })));
    assert!(
        message.contains("no node labelled")
            && message.contains("near matches")
            && message.contains("Go\\\" at docs_harness.rs:"),
        "{message}"
    );
}

#[test]
fn helpers_leave_what_cannot_take_them_alone() {
    let mut h = form();
    let go = h.by_label("Go");
    let label = h.by_label("hello");
    let name = h.by_label("Name");
    // Text with nothing focused, and with a button focused, goes nowhere.
    h.type_text("abc");
    h.focus(go);
    assert_eq!(h.context().focused(), Some(go));
    h.type_text("abc");
    assert_eq!(h.state().text, "");
    // A node that cannot take focus leaves it where it was.
    h.focus(label);
    assert_eq!(h.context().focused(), Some(go));
    // `event` and `action` run no batch.
    h.focus(name);
    assert!(h.event(glassmere_core::Event::Text(
        glassmere_core::TextEdit::Insert("x".into())
    )));
    assert_eq!(h.state().text, "");
    h.run();
    assert_eq!(h.state().text, "x");
    // `type_text` is one insertion.
    h.type_text("yz");
    assert_eq!(h.state().text, "xyz");
    // The key press is one down and one up, no repeat, no Shift.
    h.focus(go);
    h.press(Key::Enter);
    assert_eq!(h.state().clicks, 1);
}

#[test]
fn input_on_a_node_that_is_gone_panics() {
    let mut h = form();
    let go = h.by_label("Go");
    h.app_mut().hidden = true;
    h.run();
    for helper in [Harness::hover, Harness::click] {
        let message = panic_text(catch_unwind(AssertUnwindSafe(|| {
            helper(&mut h, go);
        })));
        assert!(message.contains("is not a live node"), "{message}");
    }
}

/// A directory under the temp directory that is deleted when the test ends, whether
/// it passed or not.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        Self(std::env::temp_dir().join(format!("glassmere-harness-{}-{name}", std::process::id())))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The child of `update_snapshots_with_any_value_rewrites`: only runs when its
/// parent started it.
#[test]
fn child_assert_snapshot() {
    let Some(dir) = std::env::var_os("GLASSMERE_TEST_DIR") else {
        return;
    };
    assert_snapshot(PathBuf::from(dir).join("nested"), "sample", "new\n");
}

/// Whether the environment of this run would make `assert_snapshot` rewrite.
fn updating_snapshots() -> bool {
    std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|value| {
        !(value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false"))
    })
}

#[test]
fn update_snapshots_with_a_true_value_rewrites_and_a_false_one_does_not() {
    if updating_snapshots() {
        return;
    }
    let scratch = TempDir::new("update");
    let dir = &scratch.0;
    let run = |value: Option<&str>| {
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "child_assert_snapshot", "--test-threads=1"])
            .env("GLASSMERE_TEST_DIR", dir)
            .env_remove("UPDATE_SNAPSHOTS");
        if let Some(value) = value {
            command.env("UPDATE_SNAPSHOTS", value);
        }
        command.output().unwrap().status.success()
    };
    let file = dir.join("nested").join("sample.snap");
    // Without the variable: a missing file is written and the call panics.
    assert!(!run(None));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
    // With a true value the file is rewritten and nothing is compared.
    for value in ["1", "true", "yes"] {
        std::fs::write(&file, "old\n").unwrap();
        assert!(run(Some(value)), "{value:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
    }
    // With a false one it is as if the variable were not set: the difference
    // fails the call and the file is left alone.
    for value in ["0", "false", "FALSE", ""] {
        std::fs::write(&file, "old\n").unwrap();
        assert!(!run(Some(value)), "{value:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old\n");
    }
    std::fs::write(&file, "new\n").unwrap();
    // Without it, a matching file passes.
    assert!(run(None));
}

#[test]
fn snapshot_differences_name_the_first_differing_line() {
    if updating_snapshots() {
        return;
    }
    let scratch = TempDir::new("diff");
    let dir = &scratch.0;
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("s.snap"), "a\r\nb\r\nc\r\n").unwrap();
    assert_snapshot(dir, "s", "a\nb\nc\n");
    let longer = panic_text(catch_unwind(|| assert_snapshot(dir, "s", "a\nb\nc\nd\n")));
    assert!(
        longer.contains("line 4")
            && longer.contains("expected: <end>")
            && longer.contains("actual:   d"),
        "{longer}"
    );
    let shorter = panic_text(catch_unwind(|| assert_snapshot(dir, "s", "a\nb\n")));
    assert!(
        shorter.contains("line 3") && shorter.contains("actual:   <end>"),
        "{shorter}"
    );
}
