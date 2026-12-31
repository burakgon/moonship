//! `moonship-simulator`, the program that reaches into what Apple keeps to
//! its own simulators (`simulator/Host.m`), and on a Mac also what shows an
//! emulator's pictures. A fault there ends neither this process nor a
//! window: it is begun again.
use super::keep::Event;
use super::wire::{self, Said};
use crate::chat::js::J;
use std::collections::HashMap;
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Which one of them speaks, so that the last words of one that has ended
/// are not taken for the next one's.
static NEXT: AtomicU64 = AtomicU64::new(1);

pub struct Host {
    pub number: u64,
    to: Sender<String>,
    asked: Arc<Mutex<HashMap<u64, Sender<J>>>>,
    count: AtomicU64,
}

/// Where it lies: beside this program, or within one that is alone on another
/// Mac. None on Linux, and none where this build has none.
pub fn program() -> Option<PathBuf> {
    let beside = || crate::beside::program("MOONSHIP_SIMULATOR_PROGRAM", "moonship-simulator");
    cfg!(target_os = "macos").then(|| beside().or_else(|| crate::within::SIMULATOR.program())).flatten()
}

impl Host {
    /// Begins it, for the simulators of the Xcode in `developer`, or for an
    /// emulator's pictures alone.
    pub fn begin(developer: Option<&Path>, events: &Sender<Event>) -> io::Result<Arc<Self>> {
        let program = program().ok_or_else(|| io::Error::other("This Moonship has no moonship-simulator."))?;
        let mut child = Command::new(program).arg(developer.unwrap_or(Path::new(""))).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (to, words) = mpsc::channel::<String>();
        let (mut stdin, stdout) = (child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?, child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?);
        let host = Arc::new(Self { number: NEXT.fetch_add(1, Ordering::Relaxed), to, asked: Arc::default(), count: AtomicU64::new(1) });
        std::thread::Builder::new().name("simulator-says".into()).spawn(move || {
            // Ends as nobody holds the host any more, and its program with it.
            for mut line in words {
                line.push('\n');
                if stdin.write_all(line.as_bytes()).is_err() {
                    break;
                }
            }
        })?;
        let (number, asked, events) = (host.number, host.asked.clone(), events.clone());
        std::thread::Builder::new().name("simulator-hears".into()).spawn(move || {
            hear(number, BufReader::with_capacity(1 << 18, stdout), &asked, &events);
            end(child);
            asked.lock().unwrap().clear();
            let _ = events.send(Event::HostGone(number));
        })?;
        Ok(host)
    }

    pub fn say(&self, told: &J) {
        let _ = self.to.send(told.text());
    }

    /// What comes with every picture, in a few words.
    pub fn word(&self, line: String) {
        let _ = self.to.send(line);
    }

    /// Asks and waits, on a thread that has time.
    pub fn ask(&self, told: J, within: Duration) -> Result<J, String> {
        let number = self.count.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = mpsc::channel();
        self.asked.lock().unwrap().insert(number, answer);
        self.say(&told.with("ask", number));
        let told = answered.recv_timeout(within);
        self.asked.lock().unwrap().remove(&number);
        let told = told.map_err(|_| "The simulator does not answer.".to_owned())?;
        told.str("failed").map_or(Ok(()), |why| Err(why.to_owned())).map(|()| told)
    }
}

fn hear(number: u64, mut from: impl io::Read, asked: &Mutex<HashMap<u64, Sender<J>>>, events: &Sender<Event>) {
    while let Ok(Some(said)) = wire::read(&mut from) {
        let sent = match said {
            Said::Picture(watch, picture) => events.send(Event::Picture(watch, picture)),
            Said::Json(told) => match told.num("answer") {
                Some(which) => {
                    if let Some(waits) = asked.lock().unwrap().remove(&(which as u64)) {
                        let _ = waits.send(told);
                    }
                    Ok(())
                }
                None => events.send(Event::Host(number, told)),
            },
        };
        if sent.is_err() {
            break;
        }
    }
}

fn end(mut child: Child) {
    let _ = child.kill();
    let _ = child.wait();
}
