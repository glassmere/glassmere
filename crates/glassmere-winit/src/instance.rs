//! One running instance per application, for `AppOptions::single_instance`.
//!
//! The first start takes an exclusive lock on a file in a directory of the
//! user's own, and listens on a loopback port it writes, with a random token,
//! to a second file beside it. A later start that finds the lock taken reads
//! the port, sends the token, its working directory and its arguments, and
//! ends once the first start has answered. The lock goes with the process
//! that holds it, however it ends, so a crash leaves nothing to clean up.
//! The token keeps other programs of the same user from posing as a start;
//! the files are the user's own, so only the user's programs can read it.

use std::{
    ffi::OsString,
    fs::{self, File, TryLockError},
    hash::{BuildHasher, Hasher, RandomState},
    io::{self, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

/// How long a second start keeps trying to reach the first, which may still
/// be starting, before it gives up and runs on its own.
const REACH_TIMEOUT: Duration = Duration::from_secs(3);
/// How long one connection may take to send its message or to be answered.
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// No message is longer: a command line is far shorter.
const MAX_MESSAGE: u64 = 1 << 20;
/// The first byte of the file of the port and token, so that a damaged or
/// foreign file is not taken for one.
const HEADER: &str = "glassmere-instance v1";

/// What the start that claims the instance does.
pub(crate) enum Claim {
    /// This is the first start: it keeps the lock and listens.
    First(Instance),
    /// Another start is running and took this one's arguments: end now.
    Handed,
}

/// The lock and the listener of the first start. The lock is held as long as
/// this lives, which is the life of the application.
pub(crate) struct Instance {
    _lock: File,
    listener: TcpListener,
    token: String,
}

/// A start handed over by a later one: its arguments and where it ran.
pub(crate) struct Arrival {
    pub(crate) args: Vec<OsString>,
    pub(crate) directory: PathBuf,
}

/// The directory where the files of `app_id` are kept: the runtime
/// directory where there is one, which only the user can enter, otherwise
/// the temporary directory, which is the user's own on Windows and macOS.
fn directory() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// A file name made only of what any file system takes, from `app_id`.
fn file_stem(app_id: &str) -> String {
    let safe: String = app_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("glassmere-{safe}")
}

/// Claims the instance of `app_id` in `dir`, handing `args` and
/// `directory` to the running one if there is one. Anything that goes wrong
/// on the way is no claim: the application runs as if the option were off,
/// which is better than not running at all.
pub(crate) fn claim_in(
    dir: &Path,
    app_id: &str,
    args: &[OsString],
    directory: &Path,
) -> Option<Claim> {
    let stem = file_stem(app_id);
    let lock_path = dir.join(format!("{stem}.lock"));
    let port_path = dir.join(format!("{stem}.port"));
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .ok()?;
    match lock.try_lock() {
        Ok(()) => {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
            let port = listener.local_addr().ok()?.port();
            let token = new_token();
            write_atomically(&port_path, &format!("{HEADER}\n{port}\n{token}\n")).ok()?;
            Some(Claim::First(Instance {
                _lock: lock,
                listener,
                token,
            }))
        }
        Err(TryLockError::WouldBlock) => {
            hand_over(&port_path, args, directory).then_some(Claim::Handed)
        }
        Err(TryLockError::Error(_)) => None,
    }
}

/// Claims the instance of `app_id` for this process.
pub(crate) fn claim(app_id: &str) -> Option<Claim> {
    // Windows lets only the process in front bring a window forward; this
    // start may be it, and it hands that on to the running one.
    #[cfg(windows)]
    glassmere_win32::allow_foreground();
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let directory = std::env::current_dir().unwrap_or_default();
    claim_in(&self::directory(), app_id, &args, &directory)
}

/// 128 random bits as hexadecimal, from the standard library's randomly
/// keyed hasher: a new key for every `RandomState`.
fn new_token() -> String {
    let half = || {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u128(Instant::now().elapsed().as_nanos() ^ u128::from(std::process::id()));
        hasher.finish()
    };
    format!("{:016x}{:016x}", half(), half())
}

/// Writes `text` to a file beside `path` and renames it over `path`, so that
/// a reader never sees half of it.
fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    let partial = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&partial, text)?;
    fs::rename(&partial, path).inspect_err(|_| {
        let _ = fs::remove_file(&partial);
    })
}

/// The port and token in the text of the port file.
fn parse_port_file(text: &str) -> Option<(u16, String)> {
    let mut lines = text.lines();
    if lines.next()? != HEADER {
        return None;
    }
    let port = lines.next()?.parse().ok()?;
    let token = lines.next()?.to_owned();
    (!token.is_empty()).then_some((port, token))
}

/// Sends `args` and `directory` to the start whose port file is
/// `port_path`, trying until `REACH_TIMEOUT`: it may hold the lock and not
/// have written the file yet, or the file may still be a crashed run's.
/// Whether the running start answered that it took them.
fn hand_over(port_path: &Path, args: &[OsString], directory: &Path) -> bool {
    let started = Instant::now();
    while started.elapsed() < REACH_TIMEOUT {
        if let Some((port, token)) = fs::read_to_string(port_path)
            .ok()
            .and_then(|text| parse_port_file(&text))
            && send(port, &token, args, directory).is_ok()
        {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    false
}

fn send(port: u16, token: &str, args: &[OsString], directory: &Path) -> io::Result<()> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, IO_TIMEOUT)?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.write_all(&encode(token, args, directory))?;
    let mut answer = [0];
    stream.read_exact(&mut answer)?;
    if answer[0] == 1 {
        Ok(())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

/// The message: the token, the directory and each argument, each as a
/// length and its bytes, after their number.
fn encode(token: &str, args: &[OsString], directory: &Path) -> Vec<u8> {
    let mut parts: Vec<Vec<u8>> = vec![token.as_bytes().to_vec(), os_bytes(directory.as_os_str())];
    parts.extend(args.iter().map(|arg| os_bytes(arg)));
    let mut out = Vec::new();
    out.extend((parts.len() as u32).to_le_bytes());
    for part in parts {
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(part);
    }
    out
}

fn decode(mut input: impl Read) -> io::Result<(String, Arrival)> {
    let read_u32 = |input: &mut dyn Read| -> io::Result<u32> {
        let mut bytes = [0; 4];
        input.read_exact(&mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    };
    let count = read_u32(&mut input)?;
    if count < 2 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut parts = Vec::new();
    for _ in 0..count {
        let len = read_u32(&mut input)? as usize;
        let mut part = vec![0; len];
        input.read_exact(&mut part)?;
        parts.push(part);
    }
    let mut parts = parts.into_iter();
    let token = String::from_utf8(parts.next().unwrap_or_default())
        .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
    let directory = PathBuf::from(from_os_bytes(parts.next().unwrap_or_default()));
    let args = parts.map(from_os_bytes).collect();
    Ok((token, Arrival { args, directory }))
}

#[cfg(unix)]
fn os_bytes(text: &std::ffi::OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    text.as_bytes().to_vec()
}

#[cfg(unix)]
fn from_os_bytes(bytes: Vec<u8>) -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(bytes)
}

/// Windows arguments are UTF-16 and nearly always valid; one that is not
/// arrives with its broken parts replaced.
#[cfg(not(unix))]
fn os_bytes(text: &std::ffi::OsStr) -> Vec<u8> {
    text.to_string_lossy().into_owned().into_bytes()
}

#[cfg(not(unix))]
fn from_os_bytes(bytes: Vec<u8>) -> OsString {
    String::from_utf8_lossy(&bytes).into_owned().into()
}

impl Instance {
    /// Listens on a thread of its own for the rest of the application's life
    /// and calls `arrived` with each start handed over. A connection that
    /// does not bring the token is closed unanswered.
    pub(crate) fn serve(self, arrived: impl Fn(Arrival) + Send + 'static) {
        let Instance {
            _lock,
            listener,
            token,
        } = self;
        let _ = thread::Builder::new()
            .name("glassmere-instance".into())
            .spawn(move || {
                // The lock lives as long as the thread, which is as long as
                // the process.
                let _lock = _lock;
                for stream in listener.incoming().flatten() {
                    if let Some(arrival) = receive(stream, &token) {
                        arrived(arrival);
                    }
                }
            });
    }

    #[cfg(test)]
    fn accept_one(&self) -> Option<Arrival> {
        let (stream, _) = self.listener.accept().ok()?;
        receive(stream, &self.token)
    }
}

/// The start one connection hands over, answered, when it brings `token`.
fn receive(mut stream: TcpStream, token: &str) -> Option<Arrival> {
    stream.set_read_timeout(Some(IO_TIMEOUT)).ok()?;
    stream.set_write_timeout(Some(IO_TIMEOUT)).ok()?;
    let (sent, arrival) = decode(BufReader::new((&stream).take(MAX_MESSAGE))).ok()?;
    if sent != token {
        return None;
    }
    stream.write_all(&[1]).ok()?;
    Some(arrival)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "glassmere-instance-test-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_second_start_hands_its_arguments_to_the_first() {
        let dir = temp_dir("hand");
        let Some(Claim::First(first)) = claim_in(&dir, "com.example.App", &[], &dir) else {
            panic!("the first start claims the instance");
        };
        let args = vec![OsString::from("notes.txt"), OsString::from("--new-window")];
        let working = dir.join("work");
        let second = {
            let (dir, args, working) = (dir.clone(), args.clone(), working.clone());
            thread::spawn(move || claim_in(&dir, "com.example.App", &args, &working))
        };
        let arrival = first.accept_one().expect("the start arrives");
        assert_eq!(arrival.args, args);
        assert_eq!(arrival.directory, working);
        assert!(matches!(second.join().unwrap(), Some(Claim::Handed)));
        drop(first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lock_goes_with_the_first_start() {
        let dir = temp_dir("release");
        let first = claim_in(&dir, "app", &[], &dir);
        assert!(matches!(first, Some(Claim::First(_))));
        drop(first);
        assert!(
            matches!(claim_in(&dir, "app", &[], &dir), Some(Claim::First(_))),
            "a later start is the first again"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wrong_token_is_not_answered() {
        let dir = temp_dir("token");
        let Some(Claim::First(first)) = claim_in(&dir, "app", &[], &dir) else {
            panic!("claimed");
        };
        let port = first.listener.local_addr().unwrap().port();
        let sender = thread::spawn(move || send(port, "not-the-token", &[], Path::new("/")));
        assert!(first.accept_one().is_none());
        assert!(sender.join().unwrap().is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn messages_and_port_files_round_trip_and_reject_damage() {
        let args = vec![OsString::from("a b"), OsString::from("ü")];
        let bytes = encode("t0k", &args, Path::new("/home/x"));
        let (token, arrival) = decode(&bytes[..]).unwrap();
        assert_eq!(token, "t0k");
        assert_eq!(arrival.args, args);
        assert_eq!(arrival.directory, PathBuf::from("/home/x"));
        assert!(decode(&bytes[..bytes.len() - 1]).is_err(), "cut short");
        assert!(decode(&[1, 0, 0, 0][..]).is_err(), "no directory");

        assert_eq!(
            parse_port_file(&format!("{HEADER}\n4242\nabc\n")),
            Some((4242, "abc".into()))
        );
        for text in [
            "",
            "4242\nabc",
            &format!("{HEADER}\nport\nabc"),
            &format!("{HEADER}\n1\n"),
        ] {
            assert_eq!(parse_port_file(text), None, "{text:?}");
        }
        assert_eq!(
            file_stem("com.example/App 1"),
            "glassmere-com.example_App_1"
        );
        assert_ne!(new_token(), new_token());
    }
}
