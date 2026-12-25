//! `tr!(ui, "key", name = value, ...)`: a message lookup whose key and
//! argument names are checked against the default-locale catalog at compile
//! time.
use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::{Error, Expr, Ident, LitStr, Token};

pub struct Call {
    ui: Expr,
    key: LitStr,
    args: Vec<(Ident, Expr)>,
}

impl Parse for Call {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let ui = input.parse()?;
        input.parse::<Token![,]>()?;
        let key = input.parse()?;
        let mut args = Vec::new();
        while input.parse::<Option<Token![,]>>()?.is_some() && !input.is_empty() {
            // A Fluent variable may be named like a keyword, as `type`.
            let name = input.call(Ident::parse_any)?.unraw();
            input.parse::<Token![=]>()?;
            args.push((name, input.parse()?));
        }
        Ok(Self { ui, key, args })
    }
}

/// The catalog named by `[package.metadata.glassmere] messages = "..."` in the
/// manifest of the crate being compiled, relative to that manifest.
fn catalog() -> Option<PathBuf> {
    let directory = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR")?);
    let manifest = std::fs::read_to_string(directory.join("Cargo.toml")).ok()?;
    catalog_in(&directory, &manifest)
}

/// The catalog that the text of the manifest in `directory` names.
fn catalog_in(directory: &Path, manifest: &str) -> Option<PathBuf> {
    // A line scan instead of a TOML parser; the table has one key.
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            let header = line.split('#').next().unwrap_or_default().trim_end();
            inside = header == "[package.metadata.glassmere]";
        } else if inside
            && let Some(value) = line.strip_prefix("messages")
            && let Some(path) = value.trim_start().strip_prefix('=')
        {
            let path = path.trim();
            // A comment may follow the string.
            let path = match path.chars().next() {
                Some(quote @ ('"' | '\'')) => path[1..].split(quote).next().unwrap_or_default(),
                _ => path,
            };
            return Some(directory.join(path));
        }
    }
    None
}

/// Variables a message uses, and the messages it refers to.
#[derive(Default)]
struct Uses<'a> {
    variables: Vec<&'a str>,
    messages: Vec<&'a str>,
}

impl<'a> Uses<'a> {
    fn inline(&mut self, expression: &InlineExpression<&'a str>) {
        match expression {
            InlineExpression::VariableReference { id } => self.variables.push(id.name),
            InlineExpression::MessageReference { id, .. } => self.messages.push(id.name),
            InlineExpression::FunctionReference { arguments, .. } => {
                for argument in &arguments.positional {
                    self.inline(argument);
                }
                for argument in &arguments.named {
                    self.inline(&argument.value);
                }
            }
            InlineExpression::TermReference {
                arguments: Some(arguments),
                ..
            } => {
                for argument in &arguments.named {
                    self.inline(&argument.value);
                }
            }
            InlineExpression::Placeable { expression } => self.expression(expression),
            _ => {}
        }
    }

    fn expression(&mut self, expression: &Expression<&'a str>) {
        match expression {
            Expression::Inline(expression) => self.inline(expression),
            Expression::Select { selector, variants } => {
                self.inline(selector);
                for variant in variants {
                    self.pattern(&variant.value);
                }
            }
        }
    }

    fn pattern(&mut self, pattern: &Pattern<&'a str>) {
        for element in &pattern.elements {
            if let PatternElement::Placeable { expression } = element {
                self.expression(expression);
            }
        }
    }
}

/// Every message of a catalog with the variables it needs, including those of
/// the messages it refers to.
fn variables(source: &str) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let resource =
        fluent_syntax::parser::parse(source).map_err(|(_, errors)| errors[0].to_string())?;
    let mut direct = BTreeMap::new();
    for entry in &resource.body {
        if let Entry::Message(message) = entry {
            let mut uses = Uses::default();
            if let Some(value) = &message.value {
                uses.pattern(value);
            }
            direct.insert(message.id.name, uses);
        }
    }
    Ok(direct
        .keys()
        .map(|key| {
            let (mut all, mut pending, mut seen) = (BTreeSet::new(), vec![*key], BTreeSet::new());
            while let Some(next) = pending.pop() {
                if let (true, Some(uses)) = (seen.insert(next), direct.get(next)) {
                    all.extend(uses.variables.iter().map(|name| (*name).to_owned()));
                    pending.extend(&uses.messages);
                }
            }
            ((*key).to_owned(), all)
        })
        .collect())
}

/// Checks a call against the catalog `source`, which `shown` names: the key
/// must be in it, and the arguments must be the variables the message uses.
fn check(
    name: &str,
    key: &LitStr,
    args: &[(Ident, Expr)],
    shown: &str,
    source: &str,
) -> syn::Result<()> {
    let messages = variables(source)
        .map_err(|error| Error::new(Span::call_site(), format!("tr!: {shown}: {error}")))?;
    let Some(wanted) = messages.get(name) else {
        return Err(Error::new(
            key.span(),
            format!("no message `{name}` in {shown}"),
        ));
    };
    for (argument, _) in args {
        if !wanted.contains(&argument.to_string()) {
            return Err(Error::new(
                argument.span(),
                format!("message `{name}` has no `${argument}`"),
            ));
        }
    }
    if let Some(missing) = wanted
        .iter()
        .find(|wanted| !args.iter().any(|(given, _)| given == wanted.as_str()))
    {
        return Err(Error::new(
            key.span(),
            format!("message `{name}` needs `{missing} = ...`"),
        ));
    }
    Ok(())
}

pub fn expand(call: Call) -> syn::Result<TokenStream> {
    let Call { ui, key, args } = call;
    let name = key.value();
    let mut tracked = quote! {};
    // The framework's own keys are not in an app's catalog.
    if let (false, Some(path)) = (name.starts_with("glassmere-"), catalog()) {
        let shown = path.display().to_string();
        let source = std::fs::read_to_string(&path).map_err(|error| {
            Error::new(
                Span::call_site(),
                format!("tr!: cannot read the message catalog {shown}: {error}"),
            )
        })?;
        check(&name, &key, &args, &shown, &source)?;
        // Makes the compiler rebuild this crate when the catalog changes.
        tracked = quote! { const _: &str = include_str!(#shown); };
    }
    let names = args.iter().map(|(name, _)| name.to_string());
    let values = args.iter().map(|(_, value)| value);
    // `*ui.tr_args(..)` would be read as `*(ui.tr_args(..))`.
    let ui = match &ui {
        Expr::Path(_)
        | Expr::Field(_)
        | Expr::MethodCall(_)
        | Expr::Call(_)
        | Expr::Index(_)
        | Expr::Paren(_) => quote! { #ui },
        _ => quote! { (#ui) },
    };
    Ok(quote! {{
        #tracked
        #ui.tr_args(#key, &[#((#names, ::core::convert::Into::into(#values))),*])
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = "title = Title
files = { $count } files
saved = Saved { $name }
both = { files }, { saved }
";

    fn checked(call: &str, source: &str) -> Result<(), String> {
        let Call { key, args, .. } = syn::parse_str(call).expect("a call");
        check(&key.value(), &key, &args, "en.ftl", source).map_err(|error| error.to_string())
    }

    fn rejected(call: &str) -> String {
        match syn::parse_str::<Call>(call) {
            Err(error) => error.to_string(),
            Ok(_) => panic!("`{call}` should not parse"),
        }
    }

    #[test]
    fn a_call_that_matches_the_catalog_passes() {
        assert_eq!(checked(r#"ui, "title""#, CATALOG), Ok(()));
        assert_eq!(checked(r#"ui, "files", count = 3,"#, CATALOG), Ok(()));
        // A message that refers to others needs their variables too.
        assert_eq!(
            checked(r#"ui, "both", count = 3, name = "a""#, CATALOG),
            Ok(())
        );
    }

    #[test]
    fn an_unknown_key_is_named_with_its_catalog() {
        assert_eq!(
            checked(r#"ui, "nonesuch""#, CATALOG),
            Err("no message `nonesuch` in en.ftl".to_owned())
        );
    }

    #[test]
    fn an_argument_the_message_does_not_use_is_named() {
        assert_eq!(
            checked(r#"ui, "title", count = 3"#, CATALOG),
            Err("message `title` has no `$count`".to_owned())
        );
    }

    #[test]
    fn a_missing_argument_is_named() {
        assert_eq!(
            checked(r#"ui, "files""#, CATALOG),
            Err("message `files` needs `count = ...`".to_owned())
        );
        assert_eq!(
            checked(r#"ui, "both", count = 3"#, CATALOG),
            Err("message `both` needs `name = ...`".to_owned())
        );
    }

    #[test]
    fn a_catalog_that_does_not_parse_is_an_error() {
        let error = checked(r#"ui, "title""#, "title = { $").unwrap_err();
        assert!(error.starts_with("tr!: en.ftl: "), "{error}");
    }

    #[test]
    fn a_call_needs_a_comma_a_key_and_named_arguments() {
        assert!(!rejected(r"ui").is_empty());
        assert!(!rejected(r#"ui "title""#).is_empty());
        assert!(!rejected("ui, 3").is_empty());
        assert!(!rejected(r#"ui, "files", count"#).is_empty());
        assert!(!rejected(r#"ui, "files", 3"#).is_empty());
    }

    #[test]
    fn the_catalog_is_the_one_the_manifest_names() {
        let manifest = "[package]
name = \"x\"
messages = \"wrong.ftl\"

                        [package.metadata.glassmere]
messages = \"locales/en.ftl\"
";
        assert_eq!(
            catalog_in(Path::new("app"), manifest),
            Some(Path::new("app").join("locales/en.ftl"))
        );
        assert_eq!(
            catalog_in(
                Path::new("app"),
                "[package]
name = \"x\"
"
            ),
            None
        );
    }

    fn expanded(call: &str) -> String {
        expand(syn::parse_str(call).expect("a call"))
            .expect("the crate names no catalog")
            .to_string()
    }

    #[test]
    fn an_argument_may_be_named_by_a_keyword() {
        let catalog = "kind = A { $type }\n";
        for call in [r#"ui, "kind", type = 1"#, r#"ui, "kind", r#type = 1"#] {
            assert_eq!(checked(call, catalog), Ok(()), "{call}");
            assert!(expanded(call).contains("(\"type\""), "{call}");
        }
    }

    /// `*ui.tr_args(..)` would call on `ui` and dereference the text.
    #[test]
    fn the_ui_may_be_any_expression() {
        assert!(expanded(r#"*ui, "k""#).contains("(* ui) . tr_args"));
        assert!(expanded(r#"self.ui, "k""#).contains("self . ui . tr_args"));
    }

    #[test]
    fn the_manifest_entry_may_be_written_any_way_toml_allows_a_string() {
        let named = Some(Path::new("app").join("en.ftl"));
        for manifest in [
            "[package.metadata.glassmere] # catalogs\nmessages = \"en.ftl\" # default\n",
            "[package.metadata.glassmere]\nmessages = 'en.ftl'\n",
        ] {
            assert_eq!(catalog_in(Path::new("app"), manifest), named, "{manifest}");
        }
    }
}
