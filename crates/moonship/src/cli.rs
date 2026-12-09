//! The `moonship` command's side of the conversation with the Core.

use crate::runtime::Runtime;
use crate::sys;
use crate::wire::{self, Reply, Request};
use std::io;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
    // SAFETY: `detach` only calls setsid, which is async-signal-safe.
    #[allow(unsafe_code)]
    unsafe {
        command.pre_exec(sys::detach);
    }
    command.spawn().map(drop)
}
