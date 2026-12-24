//! `glassmere-dev [--watch PATH]... [--poll MS] [cargo build args]... [-- app args...]`
//!
//! Builds the app, runs it, and when a watched `.rs` or `.toml` file changes
//! rebuilds it. After a successful build the running app is asked to stop
//! (it saves its state through `App::save_state`), and the new build starts
//! where the previous one was. A failed build leaves the running app alone.
#![expect(clippy::print_stderr, reason = "a command line tool")]
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant, SystemTime};

/// Same names as `glassmere::hot::{STATE_ENV, STOP_ENV}`.
const STATE_ENV: &str = "GLASSMERE_HOT_STATE";
const STOP_ENV: &str = "GLASSMERE_HOT_STOP";
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq)]
struct Options {
    watch: Vec<PathBuf>,
    poll: Duration,
    cargo: Vec<String>,
    app: Vec<String>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        watch: Vec::new(),
        poll: Duration::from_millis(500),
        cargo: Vec::new(),
        app: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => {
                options.app.extend(args);
                break;
            }
            "--watch" => options
                .watch
                .push(args.next().ok_or("--watch needs a path")?.into()),
            "--poll" => {
                let value = args.next().ok_or("--poll needs milliseconds")?;
                let millis: u64 = value
                    .parse()
                    .map_err(|_| format!("invalid --poll value `{value}`"))?;
                options.poll = Duration::from_millis(millis.max(50));
            }
            _ => options.cargo.push(arg),
        }
    }
    if options.watch.is_empty() {
        options.watch.push(".".into());
    }
    Ok(options)
}

/// What is said of each watched path that is not there, since no change to it
/// will be seen.
fn missing(watch: &[PathBuf]) -> impl Iterator<Item = String> {
    watch
        .iter()
        .filter(|path| !path.exists())
        .map(|path| format!("--watch {}: no such path", path.display()))
}

/// The last executable named in cargo's JSON build messages.
// String search instead of a JSON parser; cargo writes one message
// per line with the field spelled exactly like this.
fn executable_from(lines: impl IntoIterator<Item = String>) -> Option<PathBuf> {
    const FIELD: &str = "\"executable\":\"";
    let mut found = None;
    for line in lines {
        let Some(start) = line.find(FIELD) else {
            continue;
        };
        let mut path = String::new();
        let mut chars = line[start + FIELD.len()..].chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => break,
                '\\' => path.extend(chars.next()),
                other => path.push(other),
            }
        }
        found = Some(PathBuf::from(path));
    }
    found
}

/// Newest modification time and count of the sources under the watch roots.
fn snapshot(roots: &[PathBuf]) -> (Option<SystemTime>, usize) {
    fn visit(path: &Path, newest: &mut Option<SystemTime>, count: &mut usize) {
        let Ok(metadata) = std::fs::metadata(path) else {
            return;
        };
        if metadata.is_dir() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if name == "target" || (name.starts_with('.') && name.len() > 1) {
                return;
            }
            for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
                visit(&entry.path(), newest, count);
            }
        } else if matches!(
            path.extension().and_then(|extension| extension.to_str()),
            Some("rs" | "toml")
        ) {
            *count += 1;
            if let Ok(modified) = metadata.modified() {
                *newest = Some(newest.map_or(modified, |old| old.max(modified)));
            }
        }
    }
    let (mut newest, mut count) = (None, 0);
    for root in roots {
        visit(root, &mut newest, &mut count);
    }
    (newest, count)
}

fn build(cargo: &[String]) -> Option<PathBuf> {
    let mut child = Command::new("cargo")
        .arg("build")
        .arg("--message-format=json-render-diagnostics")
        .args(cargo)
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| eprintln!("glassmere-dev: cannot run cargo: {error}"))
        .ok()?;
    let lines = BufReader::new(child.stdout.take()?)
        .lines()
        .map_while(Result::ok);
    let executable = executable_from(lines);
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    if executable.is_none() {
        eprintln!("glassmere-dev: the build produced no executable; pass --bin or --example");
    }
    executable
}

/// The file to run for a built `executable`. Windows lets no one replace a
/// program that runs, so there it is a copy beside the one cargo writes, where
/// the app still finds what is next to it.
fn runnable(executable: &Path) -> std::io::Result<PathBuf> {
    if !cfg!(windows) {
        return Ok(executable.to_owned());
    }
    let stem = executable.file_stem().unwrap_or_default().to_string_lossy();
    let copy = executable.with_file_name(format!("{stem}-hot.exe"));
    if std::fs::copy(executable, &copy).is_ok() {
        return Ok(copy);
    }
    // Another session runs that one.
    let copy = executable.with_file_name(format!("{stem}-hot-{}.exe", std::process::id()));
    std::fs::copy(executable, &copy)?;
    Ok(copy)
}

/// Runs what was built, and returns the process and the file it runs.
fn start(
    executable: &Path,
    options: &Options,
    state: &Path,
    stop: &Path,
) -> Option<(Child, PathBuf)> {
    let running = runnable(executable)
        .map_err(|error| {
            eprintln!(
                "glassmere-dev: cannot copy {}: {error}",
                executable.display()
            );
        })
        .ok()?;
    let child = Command::new(&running)
        .args(&options.app)
        .env(STATE_ENV, state)
        .env(STOP_ENV, stop)
        .spawn()
        .map_err(|error| {
            eprintln!("glassmere-dev: cannot start {}: {error}", running.display());
        })
        .ok()?;
    Some((child, running))
}

/// Asks the app to save and exit, and kills it if it does not.
fn stop(child: &mut Child, stop_file: &Path) {
    if let Err(error) = std::fs::write(stop_file, "stop") {
        eprintln!("glassmere-dev: cannot ask the app to stop: {error}");
    }
    let deadline = Instant::now() + STOP_TIMEOUT;
    while Instant::now() < deadline {
        if matches!(child.try_wait(), Ok(Some(_))) {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a stop file that is already gone is fine"
            )]
            let _ = std::fs::remove_file(stop_file);
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    eprintln!("glassmere-dev: the app did not stop in time; its state may be stale");
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the app may have exited already"
    )]
    let _ = child.kill();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the app may have exited already"
    )]
    let _ = child.wait();
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a stop file that is already gone is fine"
    )]
    let _ = std::fs::remove_file(stop_file);
}

/// How many names `state_directory` tries before it gives up.
const DIRECTORY_ATTEMPTS: u32 = 16;

/// A builder of one directory, for its owner alone where the system has modes.
#[cfg(unix)]
fn directory_builder() -> std::fs::DirBuilder {
    use std::os::unix::fs::DirBuilderExt;
    let mut builder = std::fs::DirBuilder::new();
    builder.mode(0o700);
    builder
}

/// A builder of one directory, for its owner alone where the system has modes.
#[cfg(not(unix))]
fn directory_builder() -> std::fs::DirBuilder {
    std::fs::DirBuilder::new()
}

/// Makes this session's directory for the state and stop files under
/// `parent`, named for the process. It has to be new, so that a directory
/// another user left or planted under the same name is not taken over, and
/// it is for its owner alone on Unix.
fn state_directory(parent: &Path, process: u32) -> std::io::Result<PathBuf> {
    let builder = directory_builder();
    for attempt in 0..DIRECTORY_ATTEMPTS {
        let name = match attempt {
            0 => format!("glassmere-dev-{process}"),
            _ => format!("glassmere-dev-{process}-{attempt}"),
        };
        let directory = parent.join(name);
        match builder.create(&directory) {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

fn main() -> ExitCode {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("glassmere-dev: {error}");
            return ExitCode::from(2);
        }
    };
    for warning in missing(&options.watch) {
        eprintln!("glassmere-dev: {warning}");
    }
    let temporary = std::env::temp_dir();
    let directory = match state_directory(&temporary, std::process::id()) {
        Ok(directory) => directory,
        Err(error) => {
            eprintln!("glassmere-dev: {}: {error}", temporary.display());
            return ExitCode::FAILURE;
        }
    };
    let (state_file, stop_file) = (directory.join("state"), directory.join("stop"));
    let mut seen = snapshot(&options.watch);
    let mut child: Option<(Child, PathBuf)> = build(&options.cargo)
        .and_then(|executable| start(&executable, &options, &state_file, &stop_file));
    if child.is_none() {
        eprintln!("glassmere-dev: waiting for a change");
    }
    let code = loop {
        std::thread::sleep(options.poll);
        if let Some((running, _)) = &mut child
            && let Ok(Some(status)) = running.try_wait()
        {
            // Closing the app ends the session.
            break status.code().unwrap_or(1);
        }
        let now = snapshot(&options.watch);
        if now == seen {
            continue;
        }
        seen = now;
        eprintln!("glassmere-dev: change detected, rebuilding");
        let Some(executable) = build(&options.cargo) else {
            eprintln!("glassmere-dev: build failed; the running app is unchanged");
            continue;
        };
        if let Some((running, _)) = &mut child {
            stop(running, &stop_file);
        }
        child = start(&executable, &options, &state_file, &stop_file);
    };
    if cfg!(windows)
        && let Some((_, copy)) = child
    {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a copy left beside the build is harmless"
        )]
        let _ = std::fs::remove_file(copy);
    }
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a state directory left behind is harmless"
    )]
    let _ = std::fs::remove_dir_all(&directory);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "cleanup of a scratch directory that may not exist"
)]
#[cfg(test)]
mod tests {
    use super::*;

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn arguments_split_into_runner_cargo_and_app_parts() {
        let options = parse_args(strings(&[
            "--watch",
            "src",
            "-p",
            "app",
            "--poll",
            "10",
            "--example",
            "demo",
            "--",
            "--smoke",
            "--watch",
        ]))
        .unwrap();
        assert_eq!(
            options,
            Options {
                watch: vec!["src".into()],
                poll: Duration::from_millis(50),
                cargo: strings(&["-p", "app", "--example", "demo"]),
                app: strings(&["--smoke", "--watch"]),
            }
        );
        assert_eq!(
            parse_args(strings(&[])).unwrap().watch,
            [PathBuf::from(".")]
        );
        assert!(parse_args(strings(&["--poll", "soon"])).is_err());
        assert!(parse_args(strings(&["--watch"])).is_err());
        let watch = [PathBuf::from("."), PathBuf::from("no-such-directory")];
        assert_eq!(
            missing(&watch).collect::<Vec<_>>(),
            ["--watch no-such-directory: no such path"]
        );
    }

    /// The process that the test below starts and stops.
    #[test]
    #[ignore = "run by another test, as a program that stays up"]
    fn stays_up() {
        std::thread::sleep(Duration::from_secs(30));
    }

    /// Cargo replaces the executable when it builds again, and Windows lets
    /// no one replace a program that runs.
    #[test]
    fn the_executable_can_be_rebuilt_while_the_app_runs() {
        let directory =
            std::env::temp_dir().join(format!("glassmere-dev-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let executable = directory.join(format!("app{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(std::env::current_exe().unwrap(), &executable).unwrap();
        let options =
            parse_args(strings(&["--", "--exact", "tests::stays_up", "--ignored"])).unwrap();
        let state = directory.join("state");
        let (mut child, _) = start(&executable, &options, &state, &directory.join("stop")).unwrap();
        let replaced = std::fs::remove_file(&executable);
        child.kill().unwrap();
        child.wait().unwrap();
        replaced.unwrap();
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn the_last_executable_of_the_build_messages_is_used() {
        let lines = strings(&[
            r#"{"reason":"compiler-artifact","target":{"name":"dep"},"executable":null}"#,
            r#"{"reason":"compiler-artifact","executable":"D:\\dev\\target\\debug\\examples\\old.exe","fresh":true}"#,
            r#"{"reason":"compiler-artifact","executable":"D:\\dev\\my \"app\"\\demo.exe","fresh":false}"#,
            r#"{"reason":"build-finished","success":true}"#,
        ]);
        assert_eq!(
            executable_from(lines),
            Some(PathBuf::from(r#"D:\dev\my "app"\demo.exe"#))
        );
        assert_eq!(executable_from(strings(&["{}"])), None);
    }

    #[test]
    fn the_state_directory_is_new_even_when_its_name_is_taken() {
        let parent =
            std::env::temp_dir().join(format!("glassmere-dev-parent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&parent);
        std::fs::create_dir_all(&parent).unwrap();
        let planted = parent.join("glassmere-dev-7");
        std::fs::create_dir(&planted).unwrap();
        std::fs::write(planted.join("state"), "planted").unwrap();
        let first = state_directory(&parent, 7).unwrap();
        assert_eq!(first, parent.join("glassmere-dev-7-1"));
        assert_eq!(std::fs::read_dir(&first).unwrap().count(), 0);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&first).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "for its owner alone");
        }
        assert_eq!(
            std::fs::read_to_string(planted.join("state")).unwrap(),
            "planted"
        );
        assert_eq!(
            state_directory(&parent, 7).unwrap(),
            parent.join("glassmere-dev-7-2")
        );
        assert_eq!(
            state_directory(&parent, 8).unwrap(),
            parent.join("glassmere-dev-8")
        );
        std::fs::remove_dir_all(&parent).unwrap();
    }

    #[test]
    fn snapshots_see_source_changes_and_ignore_build_output() {
        let root = std::env::temp_dir().join(format!("glassmere-dev-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]").unwrap();
        std::fs::write(root.join("notes.md"), "ignored").unwrap();
        std::fs::write(root.join("target/built.rs"), "ignored").unwrap();
        std::fs::write(root.join(".git/config.toml"), "ignored").unwrap();
        let roots = [root.clone()];
        let first = snapshot(&roots);
        assert_eq!(first.1, 2);
        assert_eq!(snapshot(&roots), first);
        std::fs::write(root.join("src/extra.rs"), "").unwrap();
        let second = snapshot(&roots);
        assert_eq!(second.1, 3);
        // An edit moves the newest modification time.
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(root.join("src/main.rs"))
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_ne!(snapshot(&roots), second);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
