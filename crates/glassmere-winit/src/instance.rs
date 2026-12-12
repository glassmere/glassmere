//! One running instance per application, for `AppOptions::single_instance`.
//!
//! The first start takes an exclusive lock on a file in a directory only the
//! user can enter, and listens on a loopback port it writes, with a random
//! token, to a second file beside it that only the user can read. A later
//! start that finds the lock taken reads the port, sends the token, its
//! working directory and its arguments, and ends once the first start has
//! answered that the application has them. The lock goes with the process
//! that holds it, however it ends, so a crash leaves nothing to clean up.
//! Any local program can reach a loopback port, so nothing is read from a
//! connection before its token checks out, and nothing it sends can make the
//! application allocate more than `MAX_MESSAGE`.

use std::{
    ffi::OsString,
    fs::{self, File, TryLockError},
    hash::{BuildHasher, Hasher, RandomState},
    io::{self, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::{Duration, Instant},
};

/// How long a second start keeps trying to reach the first, which may still
/// be starting, before it gives up and runs on its own.
const REACH_TIMEOUT: Duration = Duration::from_secs(3);
/// How long one connection may take, from its first byte to the answer.
const IO_TIMEOUT: Duration = Duration::from_secs(2);
/// No message is longer: a command line is far shorter.
const MAX_MESSAGE: usize = 1 << 20;
/// No token is longer; the ones made here are 32 characters.
const MAX_TOKEN: usize = 64;
/// The first line of the file of the port and token, so that a damaged or
/// foreign file is not taken for one.
const HEADER: &str = "glassmere-instance v1";
/// How many connections are read at once. A start is a few bytes sent in
/// one go, so more than this at a time is not a start; the rest are closed.
const MAX_READERS: usize = 16;
/// How long the listener waits after a connection it could not accept, so
/// that an error that does not go away, such as no file handle left, does not
/// keep it spinning.
const ACCEPT_RETRY: Duration = Duration::from_millis(50);

/// What the start that claims the instance does.
pub(crate) enum Claim {
    /// This is the first start: it keeps the lock and listens.
    First(Instance),
    /// Another start is running and took this one's arguments: end now.
    Handed,
}

/// The lock and the listener of the first start. The lock is held as long as
/// this lives, which is as long as the application takes later starts.
pub(crate) struct Instance {
    lock: File,
    listener: TcpListener,
    token: String,
}

/// A start handed over by a later one: its arguments and where it ran.
pub(crate) struct Arrival {
    pub(crate) args: Vec<OsString>,
    pub(crate) directory: PathBuf,
}

/// The directory where the files are kept: the runtime directory where
/// there is one, which only the user can enter. Otherwise a directory of the
/// user's own in the temporary directory, which on Linux is shared by every
/// user; `None` when that cannot be made private, and then there is no
/// single instance.
fn directory() -> Option<PathBuf> {
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_dir())
    {
        return Some(runtime);
    }
    private_directory(&std::env::temp_dir())
}

/// `glassmere-<user>` in `parent`, made with access for the user alone, or
/// taken as it is when it already is such a directory of the user's own.
#[cfg(unix)]
fn private_directory(parent: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("LOGNAME"))
        .unwrap_or_else(|_| "user".into());
    let dir = parent.join(format!("glassmere-{}", file_safe(&user)));
    #[expect(
        clippy::let_underscore_must_use,
        reason = "an existing directory is fine, and the checks below judge it"
    )]
    let _ = fs::DirBuilder::new().mode(0o700).create(&dir);
    let meta = fs::symlink_metadata(&dir).ok()?;
    if !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return None;
    }
    // A file this process makes is the user's own: the directory must be too.
    let probe = dir.join(format!(".owner-{}", std::process::id()));
    let mine = File::options()
        .create(true)
        .truncate(true)
        .write(true)
        .mode(0o600)
        .open(&probe)
        .and_then(|file| file.metadata())
        .ok()
        .map(|file| file.uid());
    #[expect(
        clippy::let_underscore_must_use,
        reason = "the probe is a stray file at worst"
    )]
    let _ = fs::remove_file(&probe);
    (mine == Some(meta.uid())).then_some(dir)
}

/// The temporary directory is the user's own on Windows.
#[cfg(not(unix))]
fn private_directory(parent: &Path) -> Option<PathBuf> {
    Some(parent.to_path_buf())
}

/// `text` with whatever a file name cannot hold replaced.
fn file_safe(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The name of the files of `app_id`: readable, and with a hash of the exact
/// id so that ids that differ only where `file_safe` replaced something, or
/// only in case, do not share them. FNV-1a, which is the same in every
/// build, so a new version of the application finds an old one running.
fn file_stem(app_id: &str) -> String {
    let hash = app_id
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("glassmere-{}-{:08x}", file_safe(app_id), hash as u32)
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
            // A crashed run's file could send a start to whatever has its
            // port now.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the file is usually not there"
            )]
            let _ = fs::remove_file(&port_path);
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
            let port = listener.local_addr().ok()?.port();
            let token = new_token();
            write_private(&port_path, &format!("{HEADER}\n{port}\n{token}\n")).ok()?;
            Some(Claim::First(Instance {
                lock,
                listener,
                token,
            }))
        }
        Err(TryLockError::WouldBlock) => {
            // Windows lets only the process in front bring a window forward;
            // this start is it, and it hands that on to the running one.
            #[cfg(windows)]
            glassmere_win32::allow_foreground();
            hand_over(&port_path, args, directory).then_some(Claim::Handed)
        }
        Err(TryLockError::Error(_)) => None,
    }
}

/// Claims the instance of `app_id` for this process.
pub(crate) fn claim(app_id: &str) -> Option<Claim> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let directory = std::env::current_dir().unwrap_or_default();
    claim_in(&self::directory()?, app_id, &args, &directory)
}

/// 128 random bits as hexadecimal, from the standard library's randomly
/// keyed hasher: a new key for every `RandomState`.
fn new_token() -> String {
    let half = || {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    format!("{:016x}{:016x}", half(), half())
}

/// Writes `text` to a file beside `path`, readable by the user alone, and
/// renames it over `path`, so that a reader never sees half of it.
fn write_private(path: &Path, text: &str) -> io::Result<()> {
    let partial = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut options = File::options();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(&partial)?.write_all(text.as_bytes())?;
    fs::rename(&partial, path).inspect_err(|_| {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "cleanup after the rename failed; that error is returned"
        )]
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
    (!token.is_empty() && token.len() <= MAX_TOKEN).then_some((port, token))
}

/// How a try to hand over went.
#[derive(Debug, PartialEq, Eq)]
enum Sent {
    /// The running start answered that the application has it.
    Taken,
    /// Nothing was delivered: no file yet, nothing listening, or a listener
    /// that closed without an answer. Worth another try.
    NotDelivered,
    /// All of it was written but no answer came in time: a busy listener
    /// may still deliver it, so it is not sent again.
    Unanswered,
}

/// Sends `args` and `directory` to the start whose port file is
/// `port_path`, trying until `REACH_TIMEOUT`: it may hold the lock and not
/// have written the file yet. Whether this start should end. A message that
/// was written whole is never sent again, so the application never gets one
/// start twice; when it was not answered, this start ends all the same,
/// since the running one most likely has it.
fn hand_over(port_path: &Path, args: &[OsString], directory: &Path) -> bool {
    let started = Instant::now();
    while started.elapsed() < REACH_TIMEOUT {
        let sent = fs::read_to_string(port_path)
            .ok()
            .and_then(|text| parse_port_file(&text))
            .map_or(Sent::NotDelivered, |(port, token)| {
                send(port, &token, args, directory)
            });
        match sent {
            Sent::Taken | Sent::Unanswered => return true,
            Sent::NotDelivered => thread::sleep(Duration::from_millis(50)),
        }
    }
    false
}

fn send(port: u16, token: &str, args: &[OsString], directory: &Path) -> Sent {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, IO_TIMEOUT) else {
        return Sent::NotDelivered;
    };
    let timeouts = stream
        .set_write_timeout(Some(IO_TIMEOUT))
        .and_then(|()| stream.set_read_timeout(Some(IO_TIMEOUT)));
    if timeouts.is_err() || stream.write_all(&encode(token, args, directory)).is_err() {
        return Sent::NotDelivered;
    }
    // The end of the message: the listener reads parts until it sees it.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a failure shows when the answer is read next"
    )]
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut answer = [0];
    match stream.read_exact(&mut answer) {
        Ok(()) if answer[0] == 1 => Sent::Taken,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            Sent::Unanswered
        }
        _ => Sent::NotDelivered,
    }
}

/// The message: the token, the directory and each argument, each as a
/// length and its bytes, the token first so that it is checked before the
/// rest is read. The sender closes its side after the last part.
fn encode(token: &str, args: &[OsString], directory: &Path) -> Vec<u8> {
    let mut parts: Vec<Vec<u8>> = vec![token.as_bytes().to_vec(), os_bytes(directory.as_os_str())];
    parts.extend(args.iter().map(|arg| os_bytes(arg)));
    let mut out = Vec::new();
    for part in parts {
        out.extend((part.len() as u32).to_le_bytes());
        out.extend(part);
    }
    out
}

/// One part of a message, no longer than `limit`. `None` at the clean end
/// of the message, before a part begins.
fn read_part(input: &mut impl Read, limit: usize) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = [0; 4];
    let first = input.read(&mut bytes[..1])?;
    if first == 0 {
        return Ok(None);
    }
    input.read_exact(&mut bytes[1..])?;
    let len = u32::from_le_bytes(bytes) as usize;
    if len > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut part = vec![0; len];
    input.read_exact(&mut part)?;
    Ok(Some(part))
}

/// A part that must be there.
fn required_part(input: &mut impl Read, limit: usize) -> io::Result<Vec<u8>> {
    read_part(input, limit)?.ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
}

/// The start a message hands over, when it begins with `token`. Nothing
/// after the token is read unless it matches, and the whole message is at
/// most `MAX_MESSAGE`.
fn decode(mut input: impl Read, token: &str) -> io::Result<Arrival> {
    if required_part(&mut input, MAX_TOKEN)? != token.as_bytes() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let directory = required_part(&mut input, MAX_MESSAGE)?;
    let mut left = MAX_MESSAGE - directory.len();
    let mut args = Vec::new();
    while let Some(arg) = read_part(&mut input, left)? {
        left -= arg.len();
        args.push(from_os_bytes(arg));
    }
    Ok(Arrival {
        args,
        directory: PathBuf::from(from_os_bytes(directory)),
    })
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

/// What the listener shares with the thread of each connection: the token
/// and what hands a start to the application.
type Taker = (String, Box<dyn Fn(Arrival) -> bool + Send + Sync>);

impl Instance {
    /// Listens on a thread of its own and hands each start to `arrived`,
    /// which says whether the application took it; only then is the start
    /// answered. Once the application takes no more (its event loop ended),
    /// the listening stops and the lock goes, so a later start runs on its
    /// own. Each connection is read on a thread of its own, so a slow one
    /// holds up no other, and at most `MAX_READERS` are read at once.
    pub(crate) fn serve(self, arrived: impl Fn(Arrival) -> bool + Send + Sync + 'static) {
        let Instance {
            lock,
            listener,
            token,
        } = self;
        let shared: std::sync::Arc<Taker> = std::sync::Arc::new((token, Box::new(arrived)));
        if let Err(error) = thread::Builder::new()
            .name("glassmere-instance".into())
            .spawn(move || {
                listen(&listener, &shared);
                drop(lock);
            })
        {
            tracing::warn!("instance listener not started: {error}");
        }
    }

    #[cfg(test)]
    fn accept_one(&self) -> Option<Arrival> {
        let (stream, _) = self.listener.accept().ok()?;
        let taken = std::sync::Mutex::new(None);
        receive(stream, &self.token, &|arrival| {
            *taken.lock().unwrap() = Some(arrival);
            true
        })?;
        taken.into_inner().unwrap()
    }
}

/// A connection being read, counted while it is.
struct Reading(std::sync::Arc<AtomicUsize>);

impl Reading {
    fn begin(count: &std::sync::Arc<AtomicUsize>) -> Self {
        count.fetch_add(1, Ordering::AcqRel);
        Self(count.clone())
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Accepts the connections of `listener` and reads each on a thread of its
/// own, until the application takes no more starts.
fn listen(listener: &TcpListener, shared: &std::sync::Arc<Taker>) {
    let (closed_tx, closed_rx) = std::sync::mpsc::channel::<()>();
    let readers = std::sync::Arc::new(AtomicUsize::new(0));
    // A listener that keeps failing says so once, not on every retry.
    let mut failing = false;
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(error) => {
                if !failing {
                    tracing::warn!("instance connection not accepted: {error}");
                }
                failing = true;
                thread::sleep(ACCEPT_RETRY);
                continue;
            }
        };
        failing = false;
        if closed_rx.try_recv().is_ok() {
            break;
        }
        // Only this thread adds readers, so the count can only fall between
        // the look and the start.
        if readers.load(Ordering::Acquire) >= MAX_READERS {
            continue;
        }
        let reading = Reading::begin(&readers);
        let shared = shared.clone();
        let closed = closed_tx.clone();
        if let Err(error) = thread::Builder::new()
            .name("glassmere-instance-read".into())
            .spawn(move || {
                let _reading = reading;
                let (token, arrived) = &*shared;
                if receive(stream, token, arrived.as_ref()) == Some(false) {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "the listener loop has already ended"
                    )]
                    let _ = closed.send(());
                }
            })
        {
            tracing::warn!("instance reader not started: {error}");
        }
    }
}

/// Reads one connection and answers it when `arrived` takes its start.
/// `None` when it was not a start, else whether the application took it.
fn receive(stream: TcpStream, token: &str, arrived: &dyn Fn(Arrival) -> bool) -> Option<bool> {
    let mut reader = Deadline {
        stream: &stream,
        deadline: Instant::now() + IO_TIMEOUT,
    };
    let arrival = decode(&mut reader, token).ok()?;
    if !arrived(arrival) {
        return Some(false);
    }
    stream.set_write_timeout(Some(IO_TIMEOUT)).ok()?;
    (&stream).write_all(&[1]).ok()?;
    Some(true)
}

/// A stream that is read until `deadline` in all, however it trickles in.
struct Deadline<'a> {
    stream: &'a TcpStream,
    deadline: Instant,
}

impl Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "cleanup of a scratch directory that may not exist"
)]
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
    fn a_start_the_application_cannot_take_is_not_answered() {
        let dir = temp_dir("closed");
        let Some(Claim::First(first)) = claim_in(&dir, "app", &[], &dir) else {
            panic!("claimed");
        };
        let port = first.listener.local_addr().unwrap().port();
        let token = first.token.clone();
        let sender = thread::spawn(move || send(port, &token, &[], Path::new("/")));
        let (stream, _) = first.listener.accept().unwrap();
        assert_eq!(receive(stream, &first.token, &|_| false), Some(false));
        assert_eq!(sender.join().unwrap(), Sent::NotDelivered);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lock_goes_with_the_first_start() {
        let dir = temp_dir("release");
        let first = claim_in(&dir, "app", &[], &dir);
        assert!(matches!(first, Some(Claim::First(_))));
        drop(first);
        // A process another test is spawning holds a copy of the lock file
        // until it execs, so on Linux the lock can come free a moment after
        // the drop, and a start that finds it held gives up after three seconds.
        let again = (0..5)
            .map(|_| claim_in(&dir, "app", &[], &dir))
            .find(|claim| matches!(claim, Some(Claim::First(_))));
        assert!(again.is_some(), "a later start is the first again");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn connections_past_the_cap_are_closed_without_a_reader() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared: std::sync::Arc<Taker> =
            std::sync::Arc::new(("token".into(), Box::new(|_| true)));
        // Ends with the test process, as it only ends when a start is refused.
        thread::spawn(move || listen(&listener, &shared));
        // Silent connections: each holds a reader until `IO_TIMEOUT`.
        let mut clients: Vec<TcpStream> = (0..=MAX_READERS)
            .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap())
            .collect();
        let held = |client: &mut TcpStream, wait: Duration| {
            client.set_read_timeout(Some(wait)).unwrap();
            // A signal handler in the process, a child exiting under another
            // test, interrupts a read that has a timeout, which answers
            // nothing: read again.
            let read = loop {
                match client.read(&mut [0]) {
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    read => break read,
                }
            };
            matches!(
                read,
                Err(error) if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                )
            )
        };
        let mut extra = clients.pop().unwrap();
        // The read ends as soon as the listener closes the connection. The
        // wait is how long a starved listener thread is given, and is short
        // of `IO_TIMEOUT`, when a reader would have closed it anyway.
        assert!(
            !held(&mut extra, IO_TIMEOUT * 3 / 4),
            "the connection past the cap is closed"
        );
        let short = Duration::from_millis(300);
        assert!(held(&mut clients[0], short), "the first one is being read");
        assert!(
            held(&mut clients[MAX_READERS - 1], short),
            "so is the last under the cap"
        );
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
        assert_eq!(sender.join().unwrap(), Sent::NotDelivered);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn messages_round_trip_and_damage_or_huge_lengths_are_refused() {
        let args = vec![OsString::from("a b"), OsString::from("ü")];
        let bytes = encode("t0k", &args, Path::new("/home/x"));
        let arrival = decode(&bytes[..], "t0k").unwrap();
        assert_eq!(arrival.args, args);
        assert_eq!(arrival.directory, PathBuf::from("/home/x"));
        assert!(decode(&bytes[..], "other").is_err(), "wrong token");
        assert!(
            decode(&bytes[..bytes.len() - 1], "t0k").is_err(),
            "cut short"
        );
        assert!(decode(&bytes[..7], "t0k").is_err(), "no directory");
        // A length far past the limit is refused before anything is
        // allocated for it, the token's above all.
        assert!(decode(&u32::MAX.to_le_bytes()[..], "t0k").is_err());
        let mut huge = encode("t0k", &[], Path::new("/"));
        huge.extend(u32::MAX.to_le_bytes());
        assert!(decode(&huge[..], "t0k").is_err());
    }

    #[test]
    fn port_files_are_parsed_and_their_names_are_the_same_in_every_build() {
        assert_eq!(
            parse_port_file(&format!("{HEADER}\n4242\nabc\n")),
            Some((4242, "abc".into()))
        );
        let long = "x".repeat(MAX_TOKEN + 1);
        for text in [
            "",
            "4242\nabc",
            &format!("{HEADER}\nport\nabc"),
            &format!("{HEADER}\n1\n"),
            &format!("{HEADER}\n1\n{long}\n"),
        ] {
            assert_eq!(parse_port_file(text), None, "{text:?}");
        }
        assert!(file_stem("com.example/App 1").starts_with("glassmere-com.example_App_1-"));
        assert_ne!(file_stem("a/b"), file_stem("a_b"));
        assert_ne!(file_stem("App"), file_stem("app"));
        // FNV-1a of the exact id, so that a new build finds an old one running.
        assert_eq!(file_stem("App"), "glassmere-App-a04066ec");
        assert_eq!(
            file_stem("com.example.App"),
            "glassmere-com.example.App-24dafecb"
        );
        assert_ne!(new_token(), new_token());
    }

    #[test]
    fn a_file_written_privately_replaces_the_last_whole_and_leaves_no_partial_one() {
        let dir = temp_dir("write");
        let path = dir.join("app.port");
        write_private(&path, "one").unwrap();
        write_private(&path, "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_port_file_that_holds_the_token_is_the_users_alone() {
        use std::os::unix::fs::MetadataExt;
        let dir = temp_dir("mode");
        let first = claim_in(&dir, "app", &[], &dir);
        assert!(matches!(first, Some(Claim::First(_))));
        let port_file = dir.join(format!("{}.port", file_stem("app")));
        assert_eq!(fs::metadata(&port_file).unwrap().mode() & 0o777, 0o600);
        // The token is in it for the one who may read it.
        let text = fs::read_to_string(&port_file).unwrap();
        assert!(parse_port_file(&text).is_some(), "{text:?}");
        drop(first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_running_listener_refuses_a_wrong_token_and_still_takes_the_right_one() {
        let dir = temp_dir("live");
        let Some(Claim::First(first)) = claim_in(&dir, "app", &[], &dir) else {
            panic!("claimed");
        };
        let port = first.listener.local_addr().unwrap().port();
        let token = first.token.clone();
        let (taken, arrivals) = std::sync::mpsc::channel();
        first.serve(move |arrival| taken.send(arrival).is_ok());
        let wrong = send(
            port,
            "not-the-token",
            &[OsString::from("evil")],
            Path::new("/"),
        );
        assert_eq!(wrong, Sent::NotDelivered);
        assert!(
            arrivals.try_recv().is_err(),
            "nothing reached the application"
        );
        let args = [OsString::from("notes.txt")];
        let right = send(port, &token, &args, Path::new("/work"));
        assert_eq!(right, Sent::Taken);
        let arrival = arrivals.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(arrival.args, args);
        assert_eq!(arrival.directory, Path::new("/work"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_fallback_directory_is_the_users_alone() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let parent = temp_dir("private");
        let dir = private_directory(&parent).expect("made");
        assert_eq!(fs::metadata(&dir).unwrap().mode() & 0o777, 0o700);
        assert_eq!(private_directory(&parent), Some(dir.clone()), "taken again");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(private_directory(&parent), None, "open to others");
        let _ = fs::remove_dir_all(&parent);
    }
}
