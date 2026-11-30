# Localization

Texts come from a *message source* that you install, and the framework's own controls (calendar month names, dialog buttons) read from it too.

## Fluent catalogs

`glassmere-fluent` reads [Fluent](https://projectfluent.org) files. Plurals and gender are the catalog's business, not yours:

```text
# locales/en.ftl
files = { $count ->
    [0] No files selected
    [one] { $count } file selected
   *[other] { $count } files selected
}
```

```rust,ignore
use glassmere::fluent::FluentMessages;

let mut messages = FluentMessages::new("cs", "en")?; // locale, fallback
messages.load_dir("locales")?;                         // en.ftl, cs.ftl, ...
effects.set_messages(Some(Box::new(messages)));       // in `update` or `init`
```

In `view`, `tr!` looks a message up and **checks it at compile time**:

```rust,ignore
ui.label(tr!(ui, "files", count = self.selected));
```

An unknown key, an argument the message doesn't use, and a variable the call doesn't pass are all build errors. Name the default catalog in your manifest so the macro has something to check against:

```toml
[package.metadata.glassmere]
messages = "locales/en.ftl"
```

A language without a translation for a key falls back to the fallback locale, and then to the key, which `Context::missing_messages` lists.

## Numbers, dates and times

With the `icu` feature, `IcuFormat::new("cs-CZ")` formats from CLDR data, so `1 234 567,50` and `21. září 2026` come out right, and the number field and data grid follow:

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

It adds roughly a megabyte of compiled data, which is why it is opt-in. Right-to-left languages mirror layout and widgets without further work.

`examples/localization.rs` switches language at run time, and `examples/dates.rs` does the same for a calendar and date picker.

Next: [where to go next](next.md).
