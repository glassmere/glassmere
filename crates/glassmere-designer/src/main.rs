//! The `glassmere-designer` program: opens a window that previews one markup
//! file, follows every change saved to it and edits it in place.
//!
//! Start it with `glassmere-designer <view.glass> [--style <sheet.style>]`.
//! A file that does not exist is created with a starting view, and without
//! `--style` a stylesheet of the same name beside the file is used. The
//! designer itself is in the library crate; this file reads the arguments
//! and runs it.
#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a command line tool"
)]
use glassmere::{AppOptions, Size, run};
use glassmere_designer::{Designer, STARTER};
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: glassmere-designer <view.glass> [--style <sheet.style>]

Shows the markup file and follows every change saved to it. A file that
does not exist is created with a small starting view. Without --style, a
stylesheet next to the file with the same name (view.style) is used.";

/// What the command line asks for.
#[derive(Debug, Default, PartialEq)]
struct Arguments {
    path: Option<PathBuf>,
    style: Option<PathBuf>,
    smoke: bool,
    help: bool,
}

/// Reads the command line, or names the option that is not one.
fn read_arguments(mut arguments: impl Iterator<Item = String>) -> Result<Arguments, String> {
    let mut read = Arguments::default();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--style" => {
                let style = arguments.next().ok_or("`--style` needs a stylesheet")?;
                read.style = Some(style.into());
            }
            // Two frames and out, for automated runs.
            "--smoke" => read.smoke = true,
            "-h" | "--help" => {
                read.help = true;
                return Ok(read);
            }
            // A mistyped option is not the name of a file to create.
            option if option.starts_with('-') => return Err(format!("unknown option `{option}`")),
            _ => read.path = Some(argument.into()),
        }
    }
    Ok(read)
}

/// Writes the starting view to `path`, naming the file when that fails.
fn create(path: &Path) -> std::io::Result<()> {
    std::fs::write(path, STARTER)
        .map_err(|error| std::io::Error::new(error.kind(), format!("{}: {error}", path.display())))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments = match read_arguments(std::env::args().skip(1)) {
        Ok(arguments) => arguments,
        Err(message) => {
            eprintln!(
                "{message}

{USAGE}"
            );
            std::process::exit(2);
        }
    };
    if arguments.help {
        println!("{USAGE}");
        return Ok(());
    }
    let Some(path) = arguments.path else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    if !path.exists() {
        create(&path)?;
    }
    // The watcher and the stylesheet's images want a full path.
    let path = std::path::absolute(&path)?;
    let style = arguments.style.or_else(|| {
        let beside = path.with_extension("style");
        beside.exists().then_some(beside)
    });
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    run(
        AppOptions {
            title: format!("{name} - Glassmere Designer"),
            size: Size::new(1280.0, 800.0),
            stylesheet: style,
            frame_limit: arguments.smoke.then_some(2),
            ..AppOptions::default()
        },
        Designer::open(path)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Arguments, create, read_arguments};
    use std::path::PathBuf;

    fn read(arguments: &[&str]) -> Result<Arguments, String> {
        read_arguments(arguments.iter().map(|argument| (*argument).to_owned()))
    }

    #[test]
    fn a_path_and_the_options_are_read() {
        let given = read(&["view.glass", "--style", "a.style", "--smoke"]).unwrap();
        assert_eq!(given.path, Some(PathBuf::from("view.glass")));
        assert_eq!(given.style, Some(PathBuf::from("a.style")));
        assert!(given.smoke && !given.help);
        assert!(read(&["-h"]).unwrap().help);
    }

    /// A mistyped option must not become the name of a file the designer creates.
    #[test]
    fn an_unknown_option_is_an_error_and_not_a_path() {
        for option in ["--styel", "-x", "--"] {
            let error = read(&["view.glass", option]).unwrap_err();
            assert!(error.contains(option), "{error}");
        }
    }

    #[test]
    fn style_without_a_stylesheet_is_an_error() {
        let error = read(&["view.glass", "--style"]).unwrap_err();
        assert!(error.contains("--style"), "{error}");
    }

    #[test]
    fn a_failure_to_create_the_file_names_it() {
        let path = std::env::temp_dir()
            .join(format!("glassmere-designer-missing-{}", std::process::id()))
            .join("view.glass");
        let error = create(&path).unwrap_err();
        assert!(error.to_string().contains("view.glass"), "{error}");
    }
}
