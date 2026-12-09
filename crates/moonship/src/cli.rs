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
    let mut stream = connect(true)?.expect("a started Core accepts connections");
    exchange(&mut stream, request)
}

/// A connection to the running Core, if there is one.
pub fn connect_running() -> io::Result<Option<UnixStream>> {
    connect(false)
}

/// Asks the Core only if one is running.
pub fn ask_running(request: &Request) -> io::Result<Option<Reply>> {
    match connect(false)? {
        Some(mut stream) => exchange(&mut stream, request).map(Some),
        None => Ok(None),
    }
}

fn exchange(stream: &mut UnixStream, request: &Request) -> io::Result<Reply> {
    wire::send(stream, &request.encode())?;
    let message = wire::receive(stream, wire::MAX_FRAME)?;
    Reply::decode(&message).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "malformed reply"))
}

fn connect(start: bool) -> io::Result<Option<UnixStream>> {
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
