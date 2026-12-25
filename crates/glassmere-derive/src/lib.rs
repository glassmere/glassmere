//! `#[derive(Properties)]`: property grid rows from a struct's fields.
//!
//! ```ignore
//! #[derive(Properties)]
//! struct Card {
//!     #[property(group = "Content")]
//!     title: String,
//!     #[property(choices("Start", "Center", "End"))]
//!     align: usize,
//!     #[property(group = "Layout", min = 80.0, max = 420.0, step = 10.0, suffix = " px", default = 260.0)]
//!     width: f64,
//!     #[property(name = "Corner radius", min = 0, max = 60)]
//!     radius: u8,
//!     #[property(group = "Appearance")]
//!     fill: Color,
//!     #[property(flatten)]
//!     shadow: Shadow,          // another `Properties` struct, as a nested group
//!     #[property(readonly)]
//!     revision: u32,
//!     #[property(with = edit_anchor)]   // see below
//!     anchor: Anchor,
//!     #[property(skip)]
//!     cache: Vec<u8>,
//! }
//! ```
//!
//! Field types decide the editor: `bool`, `String`, `Color`, the number types
//! (a number steps by 1 unless `step` says otherwise; an integer keeps its
//! type's range unless `min` and `max` narrow it, and shows no decimals
//! unless `decimals` gives some), `usize` with `choices(...)`, and an enum
//! that derives [`PropertyChoice`] (a drop-down of its variants). `default`
//! gives the row a reset button that sends that value, enabled while the
//! field differs from it; a `readonly` or `with` field ignores it.
//! `Option<T>` of any of these is edited as `T` beside
//! a checkbox that sets or clears it: setting gives the value `default`
//! names, or else `false`, an empty text, white, the first choice or variant,
//! or zero within the range. `group` stays in force for the fields that
//! follow until another one is given; `group = ""` returns to the top level.
//! Names default to the field name with spaces and a capital.
//!
//! The attributes of a field are `name`, `group`, `default`, `min`, `max`,
//! `step`, `decimals`, `suffix`, `choices(..)`, `readonly`, `flatten`, `many`,
//! `with` and `skip`; `min`, `max`, `step`, `decimals` and `suffix` are for
//! number fields only, and `choices(..)` for a `usize`. The message the
//! struct generates derives `Clone`, `Debug` and `PartialEq`, so the type of
//! each field other than a `readonly`, `skip` or `flatten` one needs them too.
//!
//! It generates `CardMsg`, with a variant per editable field, `Card::apply`,
//! which stores one, and `Card::properties`, which declares the rows. A
//! `flatten` field is a nested group whose variant wraps the inner struct's
//! own message (`ShadowMsg`, which must be derived beside it in the same
//! module path). A `with` field is declared through `PropertyGrid::custom` by
//! a function of your own that sends the new value as a message:
//!
//! ```ignore
//! fn edit_anchor<M: 'static>(
//!     ui: &mut Ui<'_, M>,
//!     label: &str,
//!     anchor: &Anchor,
//!     on: impl Fn(Anchor) -> M + 'static,
//! ) { /* declare widgets, `on(next)` as their messages */ }
//! ```
//!
//! `Card::properties_many(&[&a, &b], grid, on)` edits several cards at once:
//! a row shows the first card's value where all of them agree and "Mixed"
//! where they differ, so the fields need `PartialEq` (a `readonly` field is
//! compared as the text it shows, and a choice by its position). The
//! application applies each message to
//! every card: `for card in &mut cards { card.apply(message.clone()) }`. A
//! `flatten` group shows the first card's rows unless the field is
//! `#[property(flatten, many)]`, which needs `properties_many` on the nested
//! type and then marks its mixed rows too. A
//! `with` editor is given the first card's value and cannot show a mixed one.
//! `properties` is `properties_many` over one card.
//!
//! A struct with generics cannot derive it.
#![warn(missing_docs)]

use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Error, Expr, Fields, LitStr, Path, Type, parse_macro_input};

mod sheet;
mod tr;

/// A stylesheet parsed while the crate compiles:
/// `style_sheet!("styles/app.style")`.
///
/// The path is relative to the crate's manifest. An unknown property, a
/// value the parser cannot read, an undeclared variable and an unclosed or
/// unsupported nested rule are compile errors that name the line, and editing
/// the file rebuilds the crate. It expands to `StyleSheet::parse` over the
/// text of the file, which was already parsed once while compiling, so it
/// cannot fail at start.
#[proc_macro]
pub fn style_sheet(input: TokenStream) -> TokenStream {
    let path = parse_macro_input!(input as LitStr);
    sheet::expand(path)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// A localized text whose key and arguments are checked while compiling:
/// `tr!(ui, "files-selected", count = files.len())`.
///
/// Name the default-locale catalog in the manifest of the crate that uses it:
///
/// ```toml
/// [package.metadata.glassmere]
/// messages = "locales/en.ftl"
/// ```
///
/// An unknown key, an argument the message does not use and a variable the
/// call does not pass are compile errors, and editing the catalog rebuilds
/// the crate. Without that entry the macro checks nothing. Keys starting with
/// `glassmere-` are the framework's own and are not checked. It expands to
/// `ui.tr_args(key, &[(name, value.into()), ...])`.
#[proc_macro]
pub fn tr(input: TokenStream) -> TokenStream {
    let call = parse_macro_input!(input as tr::Call);
    tr::expand(call)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Derives property grid rows from a struct's fields: an editor by type,
/// shaped by `#[property(..)]`, which takes `name`, `group`, `default`, `min`,
/// `max`, `step`, `decimals`, `suffix`, `choices(..)`, `readonly`, `flatten`,
/// `many`, `with` and `skip`. The crate's own documentation says what each
/// does.
#[proc_macro_derive(Properties, attributes(property))]
pub fn properties(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Makes a fieldless enum a choice that `#[derive(Properties)]` can edit: the
/// property grid shows a drop-down of its variants.
///
/// ```ignore
/// #[derive(Clone, Copy, PartialEq, PropertyChoice)]
/// enum Anchor {
///     Top,
///     #[property(name = "Bottom edge")]
///     Bottom,
///     TopLeft,        // listed as "Top left"
/// }
/// ```
///
/// Names default to the variant name in words; `#[property(name = "..")]` on
/// a variant gives its own.
#[proc_macro_derive(PropertyChoice, attributes(property))]
pub fn property_choice(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_choice(&input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[derive(Default)]
struct Options {
    name: Option<String>,
    group: Option<String>,
    skip: bool,
    readonly: bool,
    flatten: bool,
    many: bool,
    with: Option<Path>,
    default: Option<Expr>,
    min: Option<Expr>,
    max: Option<Expr>,
    step: Option<Expr>,
    decimals: Option<Expr>,
    suffix: Option<String>,
    choices: Vec<String>,
}

fn options(field: &syn::Field) -> syn::Result<Options> {
    let mut options = Options::default();
    for attribute in &field.attrs {
        if !attribute.path().is_ident("property") {
            continue;
        }
        attribute.parse_nested_meta(|meta| {
            let text = |meta: &syn::meta::ParseNestedMeta<'_>| {
                Ok::<_, Error>(meta.value()?.parse::<LitStr>()?.value())
            };
            let key = meta
                .path
                .get_ident()
                .map(ToString::to_string)
                .unwrap_or_default();
            match key.as_str() {
                "name" => options.name = Some(text(&meta)?),
                "group" => options.group = Some(text(&meta)?),
                "suffix" => options.suffix = Some(text(&meta)?),
                "skip" => options.skip = true,
                "readonly" => options.readonly = true,
                "flatten" => options.flatten = true,
                "many" => options.many = true,
                "with" => options.with = Some(meta.value()?.parse()?),
                "default" => options.default = Some(meta.value()?.parse()?),
                "min" => options.min = Some(meta.value()?.parse()?),
                "max" => options.max = Some(meta.value()?.parse()?),
                "step" => options.step = Some(meta.value()?.parse()?),
                "decimals" => options.decimals = Some(meta.value()?.parse()?),
                "choices" => {
                    let content;
                    syn::parenthesized!(content in meta.input);
                    options.choices = content
                        .parse_terminated(<LitStr as syn::parse::Parse>::parse, syn::Token![,])?
                        .iter()
                        .map(LitStr::value)
                        .collect();
                }
                _ => {
                    return Err(meta.error(
                        "unknown property option; expected name, group, default, min, max, step, \
                         decimals, suffix, choices(...), readonly, flatten, many, with or skip",
                    ));
                }
            }
            Ok(())
        })?;
    }
    Ok(options)
}

/// `corner_radius` becomes `Corner radius`.
fn title(field: &str) -> String {
    let spaced = field.trim_start_matches("r#").replace('_', " ");
    let mut characters = spaced.chars();
    match characters.next() {
        Some(first) => first.to_uppercase().chain(characters).collect(),
        None => spaced,
    }
}

const INTEGERS: [&str; 12] = [
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize",
];

fn expand(input: &DeriveInput) -> syn::Result<Tokens> {
    let Data::Struct(data) = &input.data else {
        return Err(Error::new_spanned(
            input,
            "Properties can be derived for structs with named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new_spanned(
            input,
            "Properties can be derived for structs with named fields",
        ));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &input.generics,
            "Properties cannot be derived for a struct with generics",
        ));
    }
    let name = &input.ident;
    let message = format_ident!("{}Msg", name);
    // Consecutive fields of one group share one `grid.group` call.
    let mut message_groups: Vec<(String, Vec<Tokens>)> = Vec::new();
    let mut variants = Vec::new();
    let mut arms = Vec::new();
    let mut current = String::new();
    for field in &fields.named {
        let options = options(field)?;
        if let Some(group) = &options.group {
            current.clone_from(group);
        }
        if options.skip {
            continue;
        }
        let (carried, row) = message_row(field, &options, &message)?;
        if let Some((variant, ty, arm)) = carried {
            // For a crate that denies `missing_docs`.
            let ident = field.ident.iter();
            let doc = format!("A new value of the `{}` field.", quote! { #(#ident)* });
            variants.push(quote! { #[doc = #doc] #variant(#ty) });
            arms.push(arm);
        }
        push_row(&mut message_groups, &current, row);
    }
    let message_body = bodies(&message_groups);
    let doc = format!(
        "What the property grid of `{name}` sends: one variant per editable property, with its new value."
    );
    let declares = format!(
        "Declares the rows of `{name}` in `Ui::property_grid`'s grid: each edit sends the `{message}` of its property, as the message `on` makes of it, and `apply` stores it."
    );
    let declares_many = format!(
        "Declares the rows of several `{name}` at once: a row shows the first one's value, or \"Mixed\" where they differ, and each edit sends the `{message}` that the application applies to all of them. Nothing is declared for no objects."
    );
    Ok(quote! {
            #[doc = #doc]
            #[derive(Clone, Debug, PartialEq)]
            pub enum #message {
                #(#variants,)*
            }

            impl #name {
                /// Stores a change the property grid sent.
                pub fn apply(&mut self, message: #message) {
                    match message {
                        #(#arms)*
                    }
                }

                #[doc = #declares]
                pub fn properties<M: 'static>(
                    &self,
                    grid: &mut ::glassmere::PropertyGrid<'_, '_, M>,
                    on: impl Fn(#message) -> M + 'static,
                ) {
                    Self::properties_many(&[self], grid, on);
                }

                #[doc = #declares_many]
                #[allow(unused_variables)]
                pub fn properties_many<M: 'static>(
                    objects: &[&Self],
                    grid: &mut ::glassmere::PropertyGrid<'_, '_, M>,
                    on: impl Fn(#message) -> M + 'static,
                ) {
                    let Some(&__first) = objects.first() else {
                        return;
                    };
                    let __others = &objects[1..];
                    let __on = ::std::rc::Rc::new(on);
                    #(#message_body)*
                }
            }
    })
}

fn push_row(groups: &mut Vec<(String, Vec<Tokens>)>, current: &str, row: Tokens) {
    match groups.last_mut() {
        Some((group, rows)) if group.as_str() == current => rows.push(row),
        _ => groups.push((current.to_owned(), vec![row])),
    }
}

fn bodies(groups: &[(String, Vec<Tokens>)]) -> Vec<Tokens> {
    groups
        .iter()
        .map(|(group, rows)| {
            if group.is_empty() {
                quote! { #(#rows)* }
            } else {
                quote! { grid.group(#group, |grid| { #(#rows)* }); }
            }
        })
        .collect()
}

/// The `NumberOptions` a number field declares. Integers keep their own
/// range unless a narrower one is given; all numbers travel through the grid
/// as `f64`.
fn number_options(options: &Options, kind: &str) -> Tokens {
    let integer = kind != "f64" && kind != "f32";
    let ty = format_ident!("{}", kind);
    let min = match (&options.min, integer) {
        (Some(min), _) => quote! { (#min) as f64 },
        (None, true) => quote! { <#ty>::MIN as f64 },
        (None, false) => quote! { f64::NEG_INFINITY },
    };
    let max = match (&options.max, integer) {
        (Some(max), _) => quote! { (#max) as f64 },
        (None, true) => quote! { <#ty>::MAX as f64 },
        (None, false) => quote! { f64::INFINITY },
    };
    let step = match &options.step {
        Some(step) => quote! { (#step) as f64 },
        None => quote! { 1.0 },
    };
    let decimals = match (&options.decimals, integer) {
        (Some(decimals), _) => quote! { .decimals((#decimals) as usize) },
        (None, true) => quote! { .decimals(0) },
        (None, false) => quote! {},
    };
    let suffix = options
        .suffix
        .as_ref()
        .map(|suffix| quote! { .suffix(#suffix) });
    quote! { ::glassmere::NumberOptions::default().range(#min, #max).step(#step) #decimals #suffix }
}

/// A field's variant name: `corner_radius` becomes `CornerRadius`.
fn variant_name(ident: &syn::Ident) -> syn::Ident {
    let text = ident.to_string();
    let camel: String = text
        .trim_start_matches("r#")
        .split('_')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut characters = part.chars();
            match characters.next() {
                Some(first) => first.to_uppercase().chain(characters).collect::<String>(),
                None => String::new(),
            }
        })
        .collect();
    // `__`, `_1` and `self_` leave nothing that can name a variant.
    let starts = camel.starts_with(|first: char| !first.is_numeric());
    if starts && camel != "Self" {
        format_ident!("{}", camel)
    } else {
        format_ident!("Field{}", camel)
    }
}

/// A message variant, the type it carries and the `apply` arm that stores it.
type Carried = (syn::Ident, Tokens, Tokens);

/// The message form of one row. It declares the editor with a closure that
/// sends the field's message variant, and returns that variant with the field
/// and its type; a read-only row carries nothing.
fn message_row(
    field: &syn::Field,
    options: &Options,
    message: &syn::Ident,
) -> syn::Result<(Option<Carried>, Tokens)> {
    let editor = Editor::new(field, options, message);
    if options.flatten {
        return editor.flatten();
    }
    if options.readonly {
        return Ok((None, editor.readonly()));
    }
    let carried = Some(editor.carried());
    if let Some(with) = &options.with {
        return Ok((carried, editor.custom(with)));
    }
    editor.check_number_only()?;
    let row = if !options.choices.is_empty() {
        editor.choices()?
    } else if editor.numeric() {
        editor.number()
    } else {
        match editor.kind.as_str() {
            "bool" => editor.boolean(),
            "String" => editor.text(),
            "Color" => editor.color(),
            // Any other type is an enum that derives `PropertyChoice`.
            _ => editor.choice_enum(),
        }
    };
    Ok((carried, row))
}

/// What the rows of one field are built from, and a method for each kind of row.
struct Editor<'a> {
    field: &'a syn::Field,
    ident: &'a syn::Ident,
    options: &'a Options,
    message: &'a syn::Ident,
    name: String,
    variant: syn::Ident,
    /// Whether the field is an `Option<T>`, edited as `T` beside a toggle for
    /// whether it is there.
    optional: bool,
    /// The type the editor edits: the field's, or the `T` of an `Option<T>`.
    inner: &'a Type,
    /// The last segment of that type's path, which picks the editor.
    kind: String,
}

impl<'a> Editor<'a> {
    fn new(field: &'a syn::Field, options: &'a Options, message: &'a syn::Ident) -> Self {
        let ident = field.ident.as_ref().unwrap();
        let name = options
            .name
            .clone()
            .unwrap_or_else(|| title(&ident.to_string()));
        let (inner, optional) = match option_inner(&field.ty) {
            Some(inner) => (inner, true),
            None => (&field.ty, false),
        };
        let kind = match ungrouped(inner) {
            Type::Path(path) => path
                .path
                .segments
                .last()
                .map(|segment| segment.ident.to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        Self {
            field,
            ident,
            options,
            message,
            name,
            variant: variant_name(ident),
            optional,
            inner,
            kind,
        }
    }

    fn numeric(&self) -> bool {
        self.kind == "f64" || self.kind == "f32" || INTEGERS.contains(&self.kind.as_str())
    }

    /// The closure that sends a new value of the field as its message variant.
    fn send(&self) -> Tokens {
        let (message, variant) = (self.message, &self.variant);
        quote! { { let __on = __on.clone(); move |__value| (*__on)(#message::#variant(__value)) } }
    }

    /// The message variant, the type it carries and the `apply` arm that stores it.
    fn carried(&self) -> Carried {
        let (message, variant, ident, ty) =
            (self.message, &self.variant, self.ident, &self.field.ty);
        (
            variant.clone(),
            quote! { #ty },
            quote! { #message::#variant(__value) => self.#ident = __value, },
        )
    }

    fn flatten(&self) -> syn::Result<(Option<Carried>, Tokens)> {
        let (message, variant, ident, ty) =
            (self.message, &self.variant, self.ident, &self.field.ty);
        let (name, send) = (&self.name, self.send());
        let Type::Path(path) = ungrouped(ty) else {
            return Err(Error::new_spanned(
                ty,
                "`flatten` needs a path to a struct that derives Properties",
            ));
        };
        // `Shadow` or `shapes::Shadow` names `ShadowMsg` beside it.
        let inner: Tokens = format!("{}Msg", quote! { #path }.to_string().replace(' ', ""))
            .parse()
            .map_err(|_| Error::new_spanned(ty, "`flatten` needs a plain path to the struct"))?;
        // A nested type is only known to have `properties`; `many` says it
        // has `properties_many` too, and can show where the objects differ.
        let nested = if self.options.many {
            quote! {
                let __inner: ::std::vec::Vec<&#ty> =
                    objects.iter().map(|__object| &__object.#ident).collect();
                <#ty>::properties_many(&__inner, grid, #send);
            }
        } else {
            quote! { __first.#ident.properties(grid, #send); }
        };
        Ok((
            Some((
                variant.clone(),
                inner,
                quote! { #message::#variant(__value) => self.#ident.apply(__value), },
            )),
            quote! {
                grid.group(#name, |grid| {
                    #nested
                });
            },
        ))
    }

    fn readonly(&self) -> Tokens {
        let (ident, name) = (self.ident, &self.name);
        quote! {
            {
                let __text = ::std::format!("{}", __first.#ident);
                grid.mixed(
                    __others
                        .iter()
                        .any(|__other| ::std::format!("{}", __other.#ident) != __text),
                );
                grid.readonly(#name, __text);
            }
        }
    }

    fn custom(&self, with: &Path) -> Tokens {
        let (ident, name, send) = (self.ident, &self.name, self.send());
        // The closure's names must not hide a `with` function of that name.
        quote! { grid.custom(#name, |__ui, __label| #with(__ui, __label, &__first.#ident, #send)); }
    }

    /// `min`, `max`, `step`, `decimals` and `suffix` are for number fields only.
    fn check_number_only(&self) -> syn::Result<()> {
        let options = self.options;
        let number_only = [
            (&options.min, "min"),
            (&options.max, "max"),
            (&options.step, "step"),
            (&options.decimals, "decimals"),
        ];
        if let Some((_, option)) = number_only
            .iter()
            .find(|(value, _)| value.is_some() && !self.numeric())
        {
            return Err(Error::new_spanned(
                self.field,
                format!("`{option}` applies to number fields only"),
            ));
        }
        if options.suffix.is_some() && !self.numeric() {
            return Err(Error::new_spanned(
                self.field,
                "`suffix` applies to number fields only",
            ));
        }
        Ok(())
    }

    /// What the editor sends as the message's value: `Some` of it for an `Option`.
    fn sender(&self, param: &Tokens, value: Tokens) -> Tokens {
        let (message, variant) = (self.message, &self.variant);
        let value = if self.optional {
            quote! { ::std::option::Option::Some(#value) }
        } else {
            value
        };
        quote! {
            {
                let __on = __on.clone();
                move |__value: #param| (*__on)(#message::#variant(#value))
            }
        }
    }

    /// The toggle of an optional property: on gives it `starts`, off removes it.
    fn toggle(&self, starts: &Tokens) -> Option<Tokens> {
        let (message, variant, ident) = (self.message, &self.variant, self.ident);
        self.optional.then(|| {
            quote! {
                grid.optional(
                    objects.iter().all(|__object| __object.#ident.is_some()),
                    {
                        let __on = __on.clone();
                        move |__set| {
                            (*__on)(#message::#variant(if __set {
                                ::std::option::Option::Some(#starts)
                            } else {
                                ::std::option::Option::None
                            }))
                        }
                    },
                );
            }
        })
    }

    /// Where the objects disagree about this field.
    fn mixed(&self) -> Tokens {
        let ident = self.ident;
        quote! {
            grid.mixed(__others.iter().any(|__other| __other.#ident != __first.#ident));
        }
    }

    /// The value the editor shows: `plain`, that of the field, or `some` while
    /// an optional field has none.
    fn shown(&self, plain: Tokens, some: Tokens) -> Tokens {
        if self.optional { some } else { plain }
    }

    fn choices(&self) -> syn::Result<Tokens> {
        if self.kind != "usize" {
            return Err(Error::new_spanned(
                self.field,
                "`choices(...)` needs a `usize` field holding the chosen index",
            ));
        }
        let (options, ident, name) = (self.options, self.ident, &self.name);
        let choices = &options.choices;
        let initial = options
            .default
            .as_ref()
            .map_or(quote! { 0usize }, |d| quote! { #d });
        let default = options
            .default
            .as_ref()
            .map(|default| quote! { grid.default::<usize>(#default); });
        let toggle = self.toggle(&initial);
        let shown = self.shown(
            quote! { __first.#ident },
            quote! { __first.#ident.unwrap_or(#initial) },
        );
        let send = self.sender(&quote! { usize }, quote! { __value });
        let mixed = self.mixed();
        Ok(quote! {
            #default
            #toggle
            #mixed
            grid.choice_with(#name, #shown, &[#(#choices),*], #send);
        })
    }

    fn number(&self) -> Tokens {
        let (options, ident, name, inner) = (self.options, self.ident, &self.name, self.inner);
        let number = number_options(options, &self.kind);
        let initial = match &options.default {
            Some(default) => quote! { (#default) as f64 },
            None => quote! { (#number).constrain(0.0) },
        };
        let default = options
            .default
            .as_ref()
            .map(|default| quote! { grid.default::<f64>((#default) as f64); });
        let toggle = self.toggle(&quote! { (#initial) as #inner });
        let shown = self.shown(
            quote! { __first.#ident as f64 },
            quote! { __first.#ident.map_or(#initial, |__number| __number as f64) },
        );
        let send = self.sender(&quote! { f64 }, quote! { __value as #inner });
        let mixed = self.mixed();
        quote! {
            #default
            #toggle
            #mixed
            grid.number_with(#name, #shown, #number, #send);
        }
    }

    fn boolean(&self) -> Tokens {
        let (options, ident, name) = (self.options, self.ident, &self.name);
        let initial = options
            .default
            .as_ref()
            .map_or(quote! { false }, |d| quote! { #d });
        let shown = self.shown(
            quote! { __first.#ident },
            quote! { __first.#ident.unwrap_or(#initial) },
        );
        let send = self.sender(&quote! { bool }, quote! { __value });
        let row = quote! { grid.bool_with(#name, #shown, #send); };
        let default = options
            .default
            .as_ref()
            .map(|default| quote! { grid.default::<bool>(#default); });
        let (toggle, mixed) = (self.toggle(&initial), self.mixed());
        quote! { #default #toggle #mixed #row }
    }

    fn text(&self) -> Tokens {
        let (options, ident, name) = (self.options, self.ident, &self.name);
        let initial = options
            .default
            .as_ref()
            .map_or(quote! { "" }, |d| quote! { #d });
        let shown = self.shown(
            quote! { &__first.#ident },
            quote! { __first.#ident.as_deref().unwrap_or(#initial) },
        );
        let send = self.sender(&quote! { ::std::string::String }, quote! { __value });
        let row = quote! { grid.text_with(#name, #shown, #send); };
        let default = options.default.as_ref().map(|default| {
            quote! {
                grid.default::<::std::string::String>(
                    ::std::string::String::from(#default)
                );
            }
        });
        let toggle = self.toggle(&quote! { ::std::string::String::from(#initial) });
        let mixed = self.mixed();
        quote! { #default #toggle #mixed #row }
    }

    fn color(&self) -> Tokens {
        let (options, ident, name) = (self.options, self.ident, &self.name);
        let initial = options
            .default
            .as_ref()
            .map_or(quote! { ::glassmere::Color::WHITE }, |d| quote! { #d });
        let shown = self.shown(
            quote! { __first.#ident },
            quote! { __first.#ident.unwrap_or(#initial) },
        );
        let send = self.sender(&quote! { ::glassmere::Color }, quote! { __value });
        let row = quote! { grid.color_with(#name, #shown, #send); };
        let default = options
            .default
            .as_ref()
            .map(|default| quote! { grid.default::<::glassmere::Color>(#default); });
        let (toggle, mixed) = (self.toggle(&initial), self.mixed());
        quote! { #default #toggle #mixed #row }
    }

    /// A drop-down of the variants of an enum that derives `PropertyChoice`.
    fn choice_enum(&self) -> Tokens {
        let (options, ident, name, inner) = (self.options, self.ident, &self.name, self.inner);
        let choice = quote! { <#inner as ::glassmere::PropertyChoice> };
        let initial = options
            .default
            .as_ref()
            .map_or(quote! { 0usize }, |d| quote! { #choice::index(&(#d)) });
        let shown = self.shown(
            quote! { #choice::index(&__first.#ident) },
            quote! { __first.#ident.as_ref().map_or(#initial, #choice::index) },
        );
        let send = self.sender(&quote! { usize }, quote! { #choice::from_index(__value) });
        // Compared by position, which needs no `PartialEq`.
        let mixed = if self.optional {
            quote! {
                grid.mixed(__others.iter().any(|__other| {
                    __other.#ident.as_ref().map(#choice::index)
                        != __first.#ident.as_ref().map(#choice::index)
                }));
            }
        } else {
            quote! {
                grid.mixed(__others.iter().any(|__other| {
                    #choice::index(&__other.#ident) != #choice::index(&__first.#ident)
                }));
            }
        };
        let row = quote! { grid.choice_with(#name, #shown, #choice::NAMES, #send); };
        let default = options
            .default
            .as_ref()
            .map(|_| quote! { grid.default::<usize>(#initial); });
        let toggle = self.toggle(&quote! { #choice::from_index(#initial) });
        quote! { #default #toggle #mixed #row }
    }
}

/// The type itself: one that a `macro_rules!` passed in arrives in an
/// invisible group.
fn ungrouped(ty: &Type) -> &Type {
    match ty {
        Type::Group(group) => ungrouped(&group.elem),
        Type::Paren(paren) => ungrouped(&paren.elem),
        ty => ty,
    }
}

/// `T` of `Option<T>`.
fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ungrouped(ty) else {
        return None;
    };
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    match arguments.args.first()? {
        syn::GenericArgument::Type(inner) => Some(inner),
        _ => None,
    }
}

/// `TopLeft` becomes `Top left`.
fn words(variant: &str) -> String {
    let mut text = String::new();
    let mut previous = None::<char>;
    for character in variant.trim_start_matches("r#").chars() {
        let boundary =
            previous.is_some_and(|before: char| before.is_lowercase() || before.is_ascii_digit());
        if character.is_uppercase() && boundary {
            text.push(' ');
            text.extend(character.to_lowercase());
        } else {
            text.push(character);
        }
        previous = Some(character);
    }
    text
}

fn expand_choice(input: &DeriveInput) -> syn::Result<Tokens> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            input,
            "PropertyChoice can be derived for enums whose variants have no fields",
        ));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new_spanned(
            &input.generics,
            "PropertyChoice cannot be derived for an enum with generics",
        ));
    }
    let Some(last) = data.variants.last() else {
        return Err(Error::new_spanned(
            input,
            "PropertyChoice needs at least one variant",
        ));
    };
    let mut names = Vec::new();
    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new_spanned(
                variant,
                "PropertyChoice can be derived for enums whose variants have no fields",
            ));
        }
        let mut name = words(&variant.ident.to_string());
        for attribute in &variant.attrs {
            if attribute.path().is_ident("property") {
                attribute.parse_nested_meta(|meta| {
                    if meta.path.is_ident("name") {
                        name = meta.value()?.parse::<LitStr>()?.value();
                        Ok(())
                    } else {
                        Err(meta.error("unknown property option; a variant takes name"))
                    }
                })?;
            }
        }
        names.push(name);
    }
    let name = &input.ident;
    let last = &last.ident;
    let index = data.variants.iter().enumerate().map(|(position, variant)| {
        let variant = &variant.ident;
        quote! { Self::#variant => #position, }
    });
    let from = data
        .variants
        .iter()
        .enumerate()
        .take(data.variants.len() - 1)
        .map(|(position, variant)| {
            let variant = &variant.ident;
            quote! { #position => Self::#variant, }
        });
    Ok(quote! {
        impl ::glassmere::PropertyChoice for #name {
            const NAMES: &'static [&'static str] = &[#(#names),*];

            fn index(&self) -> usize {
                match self {
                    #(#index)*
                }
            }

            fn from_index(index: usize) -> Self {
                match index {
                    #(#from)*
                    _ => Self::#last,
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    const NAMED_STRUCTS: &str = "Properties can be derived for structs with named fields";
    const NO_FIELDS: &str = "PropertyChoice can be derived for enums whose variants have no fields";

    fn properties(input: DeriveInput) -> String {
        expand(&input)
            .expect_err("the derive rejects it")
            .to_string()
    }

    fn choice(input: DeriveInput) -> String {
        expand_choice(&input)
            .expect_err("the derive rejects it")
            .to_string()
    }

    #[test]
    fn properties_is_for_structs_with_named_fields_and_no_generics() {
        assert_eq!(properties(parse_quote! { enum Card { A } }), NAMED_STRUCTS);
        assert_eq!(
            properties(parse_quote! { struct Card(u8, u8); }),
            NAMED_STRUCTS
        );
        assert_eq!(properties(parse_quote! { struct Card; }), NAMED_STRUCTS);
        assert_eq!(
            properties(parse_quote! { struct Card<T> { value: T } }),
            "Properties cannot be derived for a struct with generics"
        );
    }

    #[test]
    fn a_flattened_field_needs_a_path() {
        assert_eq!(
            properties(parse_quote! { struct Card { #[property(flatten)] pair: (u8, u8) } }),
            "`flatten` needs a path to a struct that derives Properties"
        );
        assert!(expand(&parse_quote! { struct Card { #[property(flatten)] pair: Pair } }).is_ok());
    }

    #[test]
    fn number_options_are_for_number_fields() {
        for option in ["min = 1", "max = 9", "step = 2", "decimals = 1"] {
            let name = option.split(' ').next().unwrap();
            let input: DeriveInput = syn::parse_str(&format!(
                "struct Card {{ #[property({option})] title: String }}"
            ))
            .unwrap();
            assert_eq!(
                properties(input),
                format!("`{name}` applies to number fields only")
            );
        }
        assert_eq!(
            properties(parse_quote! { struct Card { #[property(suffix = "px")] on: bool } }),
            "`suffix` applies to number fields only"
        );
        let numbers = parse_quote! {
            struct Card {
                #[property(min = 1, max = 9, step = 2, decimals = 1, suffix = "px")] width: f64,
                #[property(min = 1)] steps: Option<u8>,
            }
        };
        assert!(expand(&numbers).is_ok());
    }

    #[test]
    fn choices_are_for_a_usize_field() {
        assert_eq!(
            properties(parse_quote! { struct Card { #[property(choices("A", "B"))] pick: u8 } }),
            "`choices(...)` needs a `usize` field holding the chosen index"
        );
        assert!(
            expand(&parse_quote! { struct Card { #[property(choices("A", "B"))] pick: usize } })
                .is_ok()
        );
    }

    #[test]
    fn an_unknown_property_option_lists_the_known_ones() {
        let message =
            properties(parse_quote! { struct Card { #[property(colour = "red")] on: bool } });
        assert_eq!(
            message,
            "unknown property option; expected name, group, default, min, max, step, \
             decimals, suffix, choices(...), readonly, flatten, many, with or skip"
        );
    }

    #[test]
    fn property_choice_is_for_enums_of_unit_variants() {
        assert_eq!(choice(parse_quote! { struct Side; }), NO_FIELDS);
        assert_eq!(
            choice(parse_quote! { enum Side { Left, Right(u8) } }),
            NO_FIELDS
        );
        assert_eq!(
            choice(parse_quote! { enum Side { Left { by: u8 } } }),
            NO_FIELDS
        );
        assert_eq!(
            choice(parse_quote! { enum Side<T> { Left, Right(T) } }),
            "PropertyChoice cannot be derived for an enum with generics"
        );
        assert_eq!(
            choice(parse_quote! { enum Side {} }),
            "PropertyChoice needs at least one variant"
        );
        assert_eq!(
            choice(parse_quote! { enum Side { #[property(group = "x")] Left } }),
            "unknown property option; a variant takes name"
        );
    }

    /// `with = label` must call the function, not the closure's parameter.
    #[test]
    fn a_custom_editor_may_be_named_like_a_parameter_of_its_closure() {
        let code = expand(&parse_quote! {
            struct Card { #[property(with = label)] title: String }
        })
        .unwrap()
        .to_string();
        assert!(code.contains("label (__ui , __label ,"), "{code}");
    }

    /// A crate that denies `missing_docs` must be able to use the derive.
    #[test]
    fn every_message_variant_is_documented() {
        let code = expand(&parse_quote! {
            struct Card { title: String, #[property(flatten)] shadow: Shadow }
        })
        .unwrap()
        .to_string();
        assert!(code.contains("field.\"] Title (String)"), "{code}");
        assert!(code.contains("field.\"] Shadow (ShadowMsg)"), "{code}");
    }

    /// A field type that a `macro_rules!` passed in arrives in an invisible group.
    #[test]
    fn a_type_from_a_declarative_macro_keeps_its_editor() {
        let mut input: DeriveInput = parse_quote! { struct Card { on: bool, size: Option<u8> } };
        let Data::Struct(data) = &mut input.data else {
            panic!("a struct");
        };
        for field in &mut data.fields {
            field.ty = Type::Group(syn::TypeGroup {
                attrs: Vec::new(),
                group_token: syn::token::Group::default(),
                elem: Box::new(field.ty.clone()),
            });
        }
        let code = expand(&input).unwrap().to_string();
        assert!(code.contains("bool_with"), "{code}");
        assert!(code.contains("number_with"), "{code}");
    }

    #[test]
    fn a_field_whose_name_leaves_no_variant_name_gets_one() {
        let code = expand(&parse_quote! { struct Card { __: bool, _1: bool, self_: bool } })
            .unwrap()
            .to_string();
        for variant in ["Field (bool)", "Field1 (bool)", "FieldSelf (bool)"] {
            assert!(code.contains(variant), "{variant}: {code}");
        }
    }
}
