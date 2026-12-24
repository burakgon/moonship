//! The end of what a program writes, however much it writes: a log of a
//! check can be many megabytes, and only its last lines are read.
use std::collections::VecDeque;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How much is read at most before the rest is left unread.
const ALL: usize = 96 << 20;

pub(super) fn capture(command: &mut Command, timeout: Duration, most: usize) -> Result<Vec<u8>, ()> {
    let (done, kept) = run(command.stdout(Stdio::piped()).stderr(Stdio::null()), timeout, most)?;
    if done { Ok(kept) } else { Err(()) }
}

/// What a program that fails says of it, in what it writes for errors alone.
/// The error has nothing of one that did not end in time.
pub(super) fn complaint(command: &mut Command, timeout: Duration, most: usize) -> Result<(), Option<Vec<u8>>> {
    match run(command.stdout(Stdio::null()).stderr(Stdio::piped()), timeout, most) {
        Ok((true, _)) => Ok(()),
        Ok((false, kept)) => Err(Some(kept)),
        Err(()) => Err(None),
    }
}

/// Whether it succeeded, and the end of the one stream of it that is read.
fn run(command: &mut Command, timeout: Duration, most: usize) -> Result<(bool, Vec<u8>), ()> {
    let mut child = command.process_group(0).stdin(Stdio::null()).spawn().map_err(|_| ())?;
    let group = child.id() as crate::sys::Pid;
    let out = child.stdout.take().map(|out| Box::new(out) as Box<dyn Read + Send>);
    let Some(mut out) = out.or_else(|| child.stderr.take().map(|out| Box::new(out) as Box<dyn Read + Send>)) else {
        let _ = crate::sys::signal_group(group, crate::sys::SIGKILL);
        let _ = child.wait();
        return Err(());
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::Builder::new().name("log-tail".into()).spawn(move || {
        let mut kept = VecDeque::with_capacity(most.min(1 << 20));
        let mut block = [0u8; 16384];
        let mut read = 0usize;
        loop {
            match out.read(&mut block) {
                Ok(0) => break,
                Ok(n) => {
                    read += n;
                    kept.extend(&block[..n]);
                    while kept.len() > most {
                        kept.pop_front();
                    }
                    if read > ALL {
                        break;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = tx.send(Vec::from(kept));
    });
    if reader.is_err() {
        let _ = crate::sys::signal_group(group, crate::sys::SIGKILL);
        let _ = child.wait();
        return Err(());
    }
    let until = Instant::now() + timeout;
    let kept = loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(kept) => break kept,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if Instant::now() < until => {}
            _ => {
                let _ = crate::sys::signal_group(group, crate::sys::SIGKILL);
                let _ = child.wait();
                return Err(());
            }
        }
    };
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = crate::sys::signal_group(group, crate::sys::SIGKILL);
                let _ = child.wait();
                return Err(());
            }
        }
    };
    Ok((status.success(), kept))
}
