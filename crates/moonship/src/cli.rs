//! The `moonship` command's side of the conversation with the Core.

use crate::runtime::Runtime;
use crate::sys;
use crate::wire::{self, Reply, Request};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What a new Terminal runs, where, and with what: the user's shell, as a
/// login shell, in their home folder, with this process's environment but
/// for what was its own shell's, so that one opened from a Terminal is not
/// that Terminal's Helper.
pub fn new_shell() -> (Vec<String>, String, Vec<String>) {
    let shell = std::env::var("SHELL").ok().filter(|shell| shell.starts_with('/')).unwrap_or_else(|| "/bin/zsh".to_owned());
    let home = std::env::var("HOME").ok().filter(|home| home.starts_with('/')).unwrap_or_else(|| "/".to_owned());
    let mut env: Vec<String> = std::env::vars()
        .filter(|(name, _)| !["MOONSHIP_TERMINAL", "PWD", "OLDPWD", "SHLVL"].contains(&name.as_str()))
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    // A program needs a language to read and write UTF-8, as Turkish letters
    // do; launchd, which starts the App from the Finder or the Dock, sets
    // none. The user's, as macOS has it, if there is a locale for it.
    let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.is_empty());
    if !["LANG", "LC_ALL", "LC_CTYPE"].into_iter().any(set) {
        env.push(format!("LANG={}", language()));
    }
    (vec![shell, "-l".to_owned()], home, env)
}

/// The user's language as a locale of UTF-8, as macOS names it: theirs if
/// there is a locale for it (`tr_TR.UTF-8`), else U.S. English.
fn language() -> String {
    let identifier = macos::cf::locale().unwrap_or_default();
    let identifier = identifier.split('@').next().unwrap_or_default();
    let locale = format!("{identifier}.UTF-8");
    let known = !identifier.is_empty() && std::path::Path::new("/usr/share/locale").join(&locale).is_dir();
    if known { locale } else { "en_US.UTF-8".to_owned() }
}

/// Asks the Core and waits for its reply, starting Moonship if it is not
/// running.
pub fn ask(request: &Request) -> io::Result<Reply> {
    exchange(&mut connect()?, request)
}

/// A connection to the Core, starting Moonship if it is not running.
pub fn connect() -> io::Result<UnixStream> {
    Ok(connect_to(true)?.expect("a started Core accepts connections"))
}

/// A connection to the running Core, if there is one.
pub fn connect_running() -> io::Result<Option<UnixStream>> {
    connect_to(false)
}

/// How often, and how far apart, a client tries to reach the Core again
/// once its connection broke: the Keeper starts a new Core at once, and
/// holds its socket meanwhile, so the first try normally succeeds.
const RECONNECT_TRIES: u32 = 40;
const RECONNECT_PAUSE: Duration = Duration::from_millis(50);

/// A connection to the Core the Keeper starts after the last one crashed,
/// unless none comes.
pub fn reconnect() -> Option<UnixStream> {
    for _ in 0..RECONNECT_TRIES {
        if let Ok(Some(stream)) = connect_running() {
            return Some(stream);
        }
        std::thread::sleep(RECONNECT_PAUSE);
    }
    None
}

/// Asks the Core only if one is running.
pub fn ask_running(request: &Request) -> io::Result<Option<Reply>> {
    match connect_running()? {
        Some(mut stream) => exchange(&mut stream, request).map(Some),
        None => Ok(None),
    }
}

fn exchange(stream: &mut UnixStream, request: &Request) -> io::Result<Reply> {
    wire::send(stream, &request.encode())?;
    let message = wire::receive(stream, wire::MAX_FRAME)?;
    Reply::decode(&message).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "malformed reply"))
}

/// Has a connection that a Terminal's output is to stream on, as a
/// viewer's or a watcher's, hold [`sys::SOCKET_BUFFER`] bytes on its way:
/// the Core's side is set as it starts sending. Connections that ask and
/// are answered, or follow the Sidebar, keep the system's 8 KiB, so that a
/// follower that falls behind is found behind soon, and hears the latest.
pub fn for_output(stream: &UnixStream) {
    let _ = sys::socket_buffers(stream.as_raw_fd());
}

fn connect_to(start: bool) -> io::Result<Option<UnixStream>> {
    let runtime = Runtime::locate();
    match UnixStream::connect(runtime.socket()) {
        Ok(stream) => return Ok(Some(stream)),
        Err(e) if !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => return Err(e),
        Err(_) if !start => return Ok(None),
        Err(_) => {}
    }
    start_keeper(&runtime)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match UnixStream::connect(runtime.socket()) {
            Ok(stream) => return Ok(Some(stream)),
            Err(e) if Instant::now() > deadline => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
}

/// Starts a Keeper, which starts a Core, in a session of its own, so that
/// both outlive this command and the terminal it was typed in.
fn start_keeper(runtime: &Runtime) -> io::Result<()> {
    std::fs::create_dir_all(&runtime.dir)?;
    let log = std::fs::File::options().create(true).append(true).open(runtime.log())?;
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("keeper").stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    // Nothing of the terminal this was typed in, whose own sweep may end
    // whatever carries its variables (herdr-core's HC_SCOPE).
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(crate::core::foreign) {
            command.env_remove(name);
        }
    }
    // SAFETY: `detach` only calls setsid, which is async-signal-safe.
    #[allow(unsafe_code)]
    unsafe {
        command.pre_exec(sys::detach);
    }
    // The process started goes on as the Keeper in another, and ends at
    // once: collected here, it leaves nothing behind.
    command.spawn()?.wait().map(drop)
}
