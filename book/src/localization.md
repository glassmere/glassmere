# Localization

Texts come from a *message source* that you install, and the framework's own controls (calendar month names, the minimize, maximize and close buttons of a title bar you draw) read from it too.

## Fluent catalogs

`glassmere-fluent` reads [Fluent](https://projectfluent.org) files. It is the `fluent` feature, which is not on by default:

```toml
glassmere = { version = "0.2", features = ["fluent"] }
```

Plurals and gender are the catalog's business, not yours:

```text
# locales/en.ftl
files = { $count ->
    [0] No files selected
    [one] { $count } file selected
   *[other] { $count } files selected
}
```

```rust,ignore
use glassmere::Messages;
use glassmere::fluent::{FluentError, FluentMessages};

fn catalogs() -> Result<Box<dyn Messages>, FluentError> {
    let mut messages = FluentMessages::new("cs", "en")?; // locale, fallback
    messages.load_dir("locales")?;                         // en.ftl, cs.ftl, ...
    Ok(Box::new(messages))
}

// In `init` or `update`:
if let Ok(messages) = catalogs() {
    effects.set_messages(Some(messages));
}
```

In `view`, `tr!` looks a message up and **checks it while compiling**:

```rust,ignore
ui.label(tr!(ui, "files", count = self.selected));
```

An unknown key, an argument the message doesn't use, and a variable the call doesn't pass are all build errors, provided that your manifest names the default catalog. Without this entry the macro checks nothing:

```toml
[package.metadata.glassmere]
messages = "locales/en.ftl"
```

A key that the catalog of the locale lacks is looked up in the catalog of its bare language (`cs` for `cs-CZ`) and then in the fallback locale. A key that no catalog has gets the framework's built-in English text if it is one of the framework's own, and is otherwise shown as the key itself, which `Context::missing_messages` lists.

## Numbers, dates and times

With the `icu` feature, `IcuFormat::new("cs-CZ")` formats from CLDR data, so `1 234 567,50` and `21. září 2026` come out right, and the number field and the number editors of a data grid follow:

```toml
glassmere = { version = "0.2", features = ["icu"] }
```

```rust,ignore
effects.set_format(
    glassmere::icu::IcuFormat::new("cs-CZ")
        .ok()
        .map(|format| Box::new(format) as Box<dyn glassmere::LocaleFormat>),
);
```

It adds roughly a megabyte of compiled data, which is why it is opt-in. The window's layout direction is separate from the messages: `AppOptions::direction` takes it from the OS locale unless you set it, and `Style::direction` overrides a subtree; in a right-to-left window rows and grids run from the right and text blocks align there.

`examples/localization.rs` switches language at run time, and `examples/dates.rs` does the same for a calendar and date picker.

Next: [where to go next](next.md).
