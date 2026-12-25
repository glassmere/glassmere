use glassmere_core::{
    App, AppDriver, Context, Effects, Messages, MonospaceMeasurer, PropertyGridOptions,
    PropertyGridState, PropertyMsg, Toast, Ui,
};
use glassmere_fluent::FluentMessages;
use glassmere_scene::Size;

const ENGLISH: &str = "
greeting = Hello, { $name }!
files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
only-english = Only in English
";

const CZECH: &str = "
greeting = Ahoj, { $name }!
files = { $count ->
    [one] { $count } soubor
    [few] { $count } soubory
   *[other] { $count } souborů
}
";

fn czech() -> FluentMessages {
    let mut messages = FluentMessages::new("cs-CZ", "en").unwrap();
    assert_eq!(messages.chain().collect::<Vec<_>>(), ["cs-CZ", "cs", "en"]);
    assert!(messages.add("cs", CZECH).unwrap());
    assert!(messages.add("en", ENGLISH).unwrap());
    assert!(
        !messages.add("de", "greeting = Hallo").unwrap(),
        "not in the chain"
    );
    messages
}

#[test]
fn plurals_follow_the_language_and_missing_keys_fall_back_along_the_chain() {
    let messages = czech();
    assert_eq!(messages.locale(), "cs-CZ");
    let files = |count: i32| messages.text("files", &[("count", count.into())]).unwrap();
    assert_eq!(files(1), "1 soubor");
    assert_eq!(files(3), "3 soubory");
    assert_eq!(files(5), "5 souborů");
    assert_eq!(
        messages
            .text("greeting", &[("name", "Ado".into())])
            .unwrap(),
        "Ahoj, Ado!"
    );
    // Not translated yet: the fallback locale has it.
    assert_eq!(
        messages.text("only-english", &[]).unwrap(),
        "Only in English"
    );
    assert_eq!(messages.text("nowhere", &[]), None);

    // A regional catalog overrides its language key by key.
    let mut messages = czech();
    messages
        .add("cs-CZ", "greeting = Nazdar, { $name }!")
        .unwrap();
    assert_eq!(
        messages
            .text("greeting", &[("name", "Ado".into())])
            .unwrap(),
        "Nazdar, Ado!"
    );
    assert_eq!(files_of(&messages, 2), "2 soubory");
}

fn files_of(messages: &FluentMessages, count: i32) -> String {
    messages.text("files", &[("count", count.into())]).unwrap()
}

#[test]
fn a_context_shows_catalog_text_then_built_in_english_then_the_key() {
    let mut context = Context::new();
    context.set_messages(Some(Box::new(czech())));
    assert_eq!(context.locale(), "cs-CZ");
    let mut shown = Vec::new();
    context.run(Size::new(400.0, 300.0), &mut MonospaceMeasurer, |ui| {
        shown.push(ui.tr_args("files", &[("count", 2.into())]));
        shown.push(ui.tr("glassmere-toast-dismiss"));
        shown.push(ui.tr("not-written-yet"));
        shown.push(ui.tr("not-written-yet"));
    });
    // The framework's own text comes from the shipped Czech catalog.
    assert_eq!(
        shown,
        ["2 soubory", "Zavřít", "not-written-yet", "not-written-yet"]
    );
    // A language without one falls back to the built-in English.
    let polish = FluentMessages::new("pl", "pl").unwrap();
    assert_eq!(polish.text("glassmere-toast-dismiss", &[]), None);
    let mut other = Context::new();
    other.set_messages(Some(Box::new(polish)));
    assert_eq!(other.tr("glassmere-toast-dismiss", &[]), "Dismiss");
    assert_eq!(context.missing_messages(), ["not-written-yet"]);

    // The language changes while the app runs; a catalog may restate a built-in key.
    let mut english = FluentMessages::new("en", "en").unwrap();
    english.add("en", ENGLISH).unwrap();
    english
        .add("en", "glassmere-toast-dismiss = Close")
        .unwrap();
    context.set_messages(Some(Box::new(english)));
    assert_eq!(context.tr("files", &[("count", 1.into())]), "1 file");
    assert_eq!(context.tr("glassmere-toast-dismiss", &[]), "Close");
    assert!(
        context.missing_messages().is_empty(),
        "a new language starts a new list"
    );
}

#[test]
fn a_broken_catalog_names_its_line_and_directories_load_by_locale() {
    let mut messages = FluentMessages::new("cs", "en").unwrap();
    let error = messages
        .add("cs", "fine = ok\n\nbroken = { $count ->\n")
        .unwrap_err();
    assert_eq!((error.locale.as_str(), error.line), ("cs", 3));
    assert!(FluentMessages::new("not a tag!", "en").is_err());

    let directory = std::env::temp_dir().join(format!("glassmere-fluent-{}", std::process::id()));
    std::fs::create_dir_all(directory.join("cs")).unwrap();
    std::fs::write(directory.join("en.ftl"), ENGLISH).unwrap();
    std::fs::write(directory.join("cs").join("10-main.ftl"), CZECH).unwrap();
    std::fs::write(
        directory.join("cs").join("20-more.ftl"),
        "greeting = Čau, { $name }!",
    )
    .unwrap();
    std::fs::write(directory.join("de.ftl"), "greeting = Hallo").unwrap();
    assert_eq!(
        messages.load_dir(&directory).unwrap(),
        3,
        "de is not in the chain"
    );
    assert_eq!(
        messages
            .text("greeting", &[("name", "Evo".into())])
            .unwrap(),
        "Čau, Evo!",
        "files load in name order and later ones win"
    );
    std::fs::write(directory.join("cs.ftl"), "oops = {").unwrap();
    let error = messages.load_dir(&directory).unwrap_err();
    assert!(error.to_string().contains("cs.ftl:1:"), "{error}");
    std::fs::remove_dir_all(&directory).unwrap();
}

/// Greets in the language `update` installs for the locale it is sent.
struct Greeter;

impl App for Greeter {
    type Message = &'static str;

    fn update(&mut self, locale: &'static str, effects: &mut Effects<'_, &'static str>) {
        let mut messages = FluentMessages::new(locale, "en").unwrap();
        messages.add("cs", CZECH).unwrap();
        messages.add("en", ENGLISH).unwrap();
        effects.set_messages(Some(Box::new(messages)));
    }

    fn view(&self, ui: &mut Ui<'_, &'static str>) {
        let text = ui.tr_args("greeting", &[("name", "Ido".into())]);
        ui.keyed("greeting", |ui| ui.label(text));
    }
}

fn greeting(context: &Context) -> String {
    let id = context.find(&["greeting"]).unwrap();
    context.details(id).expect("the greeting").text
}

#[test]
fn a_message_installs_and_switches_the_language_and_the_same_frame_speaks_it() {
    let mut context = Context::new();
    let mut app = Greeter;
    let mut driver = AppDriver::new(|| true);
    let size = Size::new(400.0, 300.0);
    driver.frame(&mut app, &mut context, size, &mut MonospaceMeasurer);
    assert_eq!(greeting(&context), "greeting");

    driver.send("cs");
    driver.frame(&mut app, &mut context, size, &mut MonospaceMeasurer);
    assert_eq!(greeting(&context), "Ahoj, Ido!");
    assert_eq!(context.locale(), "cs");

    driver.send("en");
    driver.frame(&mut app, &mut context, size, &mut MonospaceMeasurer);
    assert_eq!(greeting(&context), "Hello, Ido!");
}

#[test]
fn shipped_catalogs_translate_every_built_in_key_and_nothing_else() {
    use glassmere_core::BUILTIN_MESSAGES;
    for (language, source) in glassmere_fluent::FRAMEWORK_CATALOGS {
        let messages = FluentMessages::new(language, language).unwrap();
        let args = [
            ("name", "[name]".into()),
            ("month", "[month]".into()),
            ("year", "[year]".into()),
            ("date", "[date]".into()),
            ("start", "[start]".into()),
            ("end", "[end]".into()),
            ("index", "[index]".into()),
            ("total", "[total]".into()),
            ("shortcut", "[shortcut]".into()),
        ];
        for (key, english) in BUILTIN_MESSAGES {
            let text = messages
                .text(key, &args)
                .unwrap_or_else(|| panic!("{language} lacks {key}"));
            assert!(
                !text.is_empty() && !text.contains("{"),
                "{language} {key}: {text}"
            );
            // An argument the English text uses has to appear in the translation.
            for (argument, _) in &args {
                assert_eq!(
                    english.contains(&format!("${argument}")),
                    text.contains(&format!("[{argument}]")),
                    "{language} {key} {argument}"
                );
            }
        }
        let keys = source
            .lines()
            .filter_map(|line| line.split_once(" = "))
            .map(|(key, _)| key);
        for key in keys {
            assert!(
                BUILTIN_MESSAGES.iter().any(|(known, _)| *known == key),
                "{language} translates unknown key {key}"
            );
        }
    }
}

#[test]
fn the_find_bars_count_agrees_its_noun_with_the_number_in_every_language() {
    let total = |count: usize| [("total", count.into())];
    let english = Context::new();
    for (count, expected) in [(0, "0 results"), (1, "1 result"), (2, "2 results")] {
        assert_eq!(english.tr("glassmere-find-total", &total(count)), expected);
    }
    for (language, expected) in [
        ("de", ["0 Ergebnisse", "1 Ergebnis", "2 Ergebnisse"]),
        ("cs", ["Výsledků: 0", "Výsledků: 1", "Výsledků: 2"]),
    ] {
        let messages = FluentMessages::new(language, language).unwrap();
        for (count, expected) in expected.into_iter().enumerate() {
            assert_eq!(
                messages
                    .text("glassmere-find-total", &total(count))
                    .unwrap(),
                expected,
                "{language} {count}"
            );
        }
    }
}

/// A property grid of one number, which the application stores.
struct Form {
    state: PropertyGridState,
    width: f64,
}

impl App for Form {
    type Message = PropertyMsg;

    fn update(&mut self, message: PropertyMsg, _effects: &mut Effects<'_, PropertyMsg>) {
        if let PropertyMsg::Number { value, .. } = &message {
            self.width = *value;
        }
        self.state.apply(&message);
    }

    fn view(&self, ui: &mut Ui<'_, PropertyMsg>) {
        ui.keyed("grid", |ui| {
            ui.property_grid(
                &self.state,
                PropertyGridOptions::new("Karta"),
                |message| message,
                |grid| {
                    grid.group("Rozměry", |grid| {
                        grid.default(2.0).number(
                            "Šířka",
                            self.width,
                            glassmere_core::NumberOptions::default(),
                        );
                    });
                },
            );
        });
    }
}

#[test]
fn the_frameworks_own_controls_speak_the_installed_language() {
    let mut context = Context::new();
    context.set_messages(Some(Box::new(FluentMessages::new("cs-CZ", "en").unwrap())));
    let mut app = Form {
        state: PropertyGridState::default(),
        width: 1.0,
    };
    let mut driver = AppDriver::new(|| true);
    context.push_toast(Toast::new("Uloženo"));
    for _ in 0..2 {
        driver.frame(
            &mut app,
            &mut context,
            Size::new(600.0, 600.0),
            &mut MonospaceMeasurer,
        );
    }
    let label = |path: &[&str]| {
        let node = context.node(context.find(path).unwrap()).unwrap();
        (node.semantics.label.clone(), node.description.clone())
    };
    assert_eq!(label(&["grid", "$filter"]).0, "Filtr: Karta");
    assert_eq!(
        label(&["grid", "$rows", "group:Rozměry", "$header"])
            .1
            .as_deref(),
        Some("Sbalit skupinu Rozměry")
    );
    assert_eq!(
        label(&["grid", "$rows", "group:Rozměry", "row:Šířka", "$reset"])
            .1
            .as_deref(),
        Some("Obnovit výchozí hodnotu: Šířka")
    );
    let more = [
        "grid",
        "$rows",
        "group:Rozměry",
        "row:Šířka",
        "$editor",
        "$value",
        "$more",
    ];
    assert_eq!(label(&more).1.as_deref(), Some("Zvýšit"));
    let toasts = context.node(context.find(&["$toasts"]).unwrap()).unwrap();
    let toast = context.node(toasts.children[0]).unwrap();
    let close = context.node(*toast.children.last().unwrap()).unwrap();
    assert_eq!(close.description.as_deref(), Some("Zavřít"));
    assert!(context.missing_messages().is_empty());
}

/// The parser panics on this; a catalog edited by hand must not end the
/// application.
#[test]
fn a_broken_unicode_escape_is_an_error_and_not_a_panic() {
    let mut messages = FluentMessages::new("en", "en").unwrap();
    let error = messages.add("en", "a = {\"x\\u00é\"}\nok = fine\n");
    assert_eq!(error.map_err(|error| error.locale), Err("en".to_owned()));
}
