//! What the designer does with the file it writes and the file it reads again: it
//! replaces the file instead of rewriting it, says so while a write fails, and does
//! not act on an element it has lost track of after another program changed the file.
#![expect(
    clippy::let_underscore_must_use,
    reason = "cleanup of a scratch file that may not exist"
)]
use glassmere::markup::{Markup, Node};
use glassmere::{AppDriver, Context, MonospaceMeasurer, Role, Size};
use glassmere_designer::{Designer, Msg};
use std::io::Read;
use std::path::PathBuf;

const VIEW: &str = "column { gap: 8\n    button \"Go\" { on-click: go }\n    label \"Hello\"\n}\n";

/// The designer in a host of its own, with a file watcher that is fed by hand.
struct Host {
    app: Designer,
    driver: AppDriver<Msg>,
    context: Context,
    path: PathBuf,
    /// The permissions the file had before `lock`.
    unlocked: Option<std::fs::Permissions>,
}

impl Host {
    fn open(name: &str, text: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "glassmere-designer-save-{}-{name}.glass",
            std::process::id()
        ));
        std::fs::write(&path, text).unwrap();
        let mut host = Self {
            app: Designer::open(&path).unwrap(),
            driver: AppDriver::new(|| true),
            context: Context::new(),
            path,
            unlocked: None,
        };
        host.send_all([]);
        host
    }

    /// `open` on `VIEW` with the button selected.
    fn selected(name: &str) -> Self {
        let mut host = Self::open(name, VIEW);
        host.send(Msg::Select(host.id_of("button")));
        host
    }

    fn send_all(&mut self, messages: impl IntoIterator<Item = Msg>) {
        messages
            .into_iter()
            .for_each(|message| self.driver.send(message));
        let size = Size::new(1280.0, 800.0);
        self.driver.frame(
            &mut self.app,
            &mut self.context,
            size,
            &mut MonospaceMeasurer,
        );
    }

    fn send(&mut self, message: Msg) {
        self.send_all([message]);
    }

    /// What the file watcher does after the file changed on disk.
    fn deliver(&mut self) {
        let bytes = std::fs::read(&self.path).unwrap();
        self.context.set_watched_file(&self.path, Ok(bytes));
        self.send_all([]);
    }

    fn disk(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap()
    }

    /// Makes the file read-only, so that writing it fails.
    fn lock(&mut self) {
        let before = std::fs::metadata(&self.path).unwrap().permissions();
        let mut locked = before.clone();
        locked.set_readonly(true);
        std::fs::set_permissions(&self.path, locked).unwrap();
        self.unlocked = Some(before);
    }

    fn unlock(&mut self) {
        if let Some(before) = self.unlocked.take() {
            std::fs::set_permissions(&self.path, before).unwrap();
        }
    }

    /// The accessible labels on screen, and the (label, text) of the text inputs.
    fn screen(&self) -> (Vec<String>, Vec<(String, String)>) {
        let nodes = self.context.snapshots();
        let labels = nodes.iter().map(|node| node.semantics.label.clone());
        let inputs = nodes
            .iter()
            .filter(|node| node.semantics.role == Role::TextInput)
            .map(|node| {
                (
                    node.semantics.label.clone(),
                    node.value.clone().unwrap_or_default(),
                )
            });
        (labels.collect(), inputs.collect())
    }

    /// Whether a label on screen names the file, as a write error does.
    fn reports_the_file(&self) -> bool {
        let file = self.path.display().to_string();
        self.screen().0.iter().any(|label| label.contains(&file))
    }

    /// The ids and kinds of the elements of the designer's current text.
    fn elements(&self) -> Vec<(usize, String)> {
        fn walk(nodes: &[Node], out: &mut Vec<(usize, String)>) {
            for node in nodes {
                if let Node::Element(element) = node {
                    out.push((element.id, element.kind.clone()));
                    walk(&element.children, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(Markup::parse(&self.app.source()).unwrap().nodes(), &mut out);
        out
    }

    fn id_of(&self, kind: &str) -> usize {
        self.elements()
            .into_iter()
            .find(|(_, found)| found == kind)
            .unwrap()
            .0
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // A read-only file cannot be removed on Windows.
        self.unlock();
        let _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn a_save_replaces_the_file_and_a_reader_that_had_it_open_keeps_the_old_text() {
    let mut host = Host::selected("replace");
    let mut reader = std::fs::File::open(&host.path).unwrap();
    host.send(Msg::Text("Start".into()));
    assert!(host.disk().contains("button \"Start\""));
    let mut seen = String::new();
    reader.read_to_string(&mut seen).unwrap();
    assert_eq!(seen, VIEW, "the file was rewritten in place");
    let name = host
        .path
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let leftovers: Vec<_> = std::fs::read_dir(host.path.parent().unwrap())
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|found| found.starts_with(&name) && *found != name)
        .collect();
    assert_eq!(leftovers, Vec::<String>::new(), "a temporary file stayed");
}

#[test]
fn a_failed_save_is_reported_until_a_save_succeeds() {
    let mut host = Host::selected("failing");
    host.lock();
    host.send(Msg::Text("Start".into()));
    assert_eq!(host.disk(), VIEW, "the write was meant to fail");
    assert!(host.reports_the_file(), "no error after the failed save");
    // The change stays in the window, which says the file lacks it.
    assert!(host.app.source().contains("button \"Start\""));

    // Selecting another element does not hide it.
    host.send(Msg::Select(host.id_of("label")));
    assert!(host.reports_the_file(), "the error went with the selection");

    host.unlock();
    host.send(Msg::Text("Hi".into()));
    assert!(!host.reports_the_file(), "the save succeeded");
    assert_eq!(
        host.disk(),
        VIEW.replace("Go", "Start").replace("Hello", "Hi"),
        "the save also carries the change that was refused"
    );
}

#[test]
fn a_selection_whose_number_names_another_element_after_an_external_edit_is_dropped() {
    let mut host = Host::selected("shifted");
    let button = host.id_of("button");
    let external = VIEW.replace("    button", "    label \"Inserted\"\n    button");
    std::fs::write(&host.path, &external).unwrap();
    host.deliver();
    assert_eq!(host.app.source(), external, "the designer did not reload");
    assert_eq!(
        host.id_of("button"),
        button + 1,
        "the numbers did not shift"
    );

    assert_eq!(host.app.selected(), None);
    host.send(Msg::Delete);
    host.send(Msg::Move(false));
    assert_eq!(
        host.disk(),
        external,
        "an element nobody selected was changed"
    );
}

#[test]
fn a_draft_for_the_old_element_is_not_shown_after_an_external_edit_shifted_it() {
    let mut host = Host::selected("draft");
    host.send(Msg::Text("a\"b".into()));
    assert!(host.screen().1.contains(&("Text".into(), "a\"b".into())));
    let external = VIEW.replace("    button", "    label \"Inserted\"\n    button");
    std::fs::write(&host.path, &external).unwrap();
    host.deliver();
    assert!(!host.screen().1.iter().any(|(_, text)| text == "a\"b"));

    // Select what the old number names now: its own text is shown.
    host.send(Msg::Select(host.id_of("button") - 1));
    let shown = host.screen().1;
    assert!(
        shown.contains(&("Text".into(), "Inserted".into())),
        "{shown:?}"
    );
}

#[test]
fn a_selection_stays_when_an_external_edit_leaves_its_element_where_it_was() {
    let mut host = Host::selected("kept");
    let button = host.app.selected();
    let external = VIEW.replace("Hello", "Hello there");
    std::fs::write(&host.path, &external).unwrap();
    host.deliver();
    assert_eq!(host.app.source(), external, "the designer did not reload");
    assert_eq!(host.app.selected(), button);
    host.send(Msg::Delete);
    assert!(!host.disk().contains("Go"));
    assert!(host.disk().contains("Hello there"));
}

#[test]
fn a_move_the_file_cannot_take_leaves_the_selection_where_it_was() {
    // Written on one line, the two swap into a file that does not parse.
    let text = "column { label \"a\" spacer}\n";
    let mut host = Host::open("refused-move", text);
    let label = host.id_of("label");
    host.send(Msg::Select(label));
    host.send(Msg::Move(false));
    assert_eq!(host.disk(), text, "the probe is meant to be refused");
    assert_eq!(host.app.selected(), Some(label));
}

#[test]
fn a_file_another_program_broke_is_not_edited_by_the_numbers_of_the_version_that_parsed() {
    // The broken label is the one selected: with its old numbers and spans an edit
    // would take out what it covers in the new text, and leave a file that parses.
    let mut host = Host::open("broken", VIEW);
    let label = host.id_of("label");
    host.send(Msg::Select(label));
    let broken = VIEW.replace("Hello\"", "Hello");
    std::fs::write(&host.path, &broken).unwrap();
    host.deliver();
    assert_eq!(host.app.source(), broken, "the designer did not reload");
    assert_eq!(
        host.app.selected(),
        Some(label),
        "the selection waits for a fix"
    );
    host.send_all([Msg::NewName("gap".into()), Msg::NewValue("4".into())]);
    for message in [
        Msg::Text("y".into()),
        Msg::Class("c".into()),
        Msg::Property("gap".into(), "4".into()),
        Msg::RemoveProperty("on-click".into()),
        Msg::AddProperty,
        Msg::Move(true),
        Msg::Move(false),
        Msg::Add(true),
        Msg::Add(false),
        Msg::Delete,
    ] {
        host.send(message);
        assert_eq!(host.disk(), broken);
    }
}
