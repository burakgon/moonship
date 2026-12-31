//! The part of `moonship-simulator` that runs inside a simulator, where it is
//! a touch screen, a keyboard and the buttons at the side
//! (`simulator/Guest.m`). `simctl` begins it there.
use super::apple;
use super::keep::Event;
use crate::chat::js::J;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};

static NEXT: AtomicU64 = AtomicU64::new(1);

pub struct Guest {
    pub number: u64,
    to: Sender<String>,
}

impl Guest {
    pub fn begin(developer: &Path, id: &str, program: &Path, events: &Sender<Event>) -> io::Result<Self> {
        let mut child = apple::within(developer, id, program).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (to, lines) = mpsc::channel::<String>();
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let (mut stdin, stdout) = (child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?, child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?);
        std::thread::Builder::new().name("guest-hears".into()).spawn(move || {
            for mut line in lines {
                line.push('\n');
                if stdin.write_all(line.as_bytes()).is_err() {
                    break;
                }
            }
        })?;
        let (id, events) = (id.to_owned(), events.clone());
        std::thread::Builder::new().name("guest-says".into()).spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(told) = J::parse(&line) {
                    let _ = events.send(Event::Guest(id.clone(), number, told));
                }
            }
            // It ends with its simulator, or by a fault of its own.
            let _ = child.kill();
            let _ = child.wait();
            let _ = events.send(Event::GuestGone(id, number));
        })?;
        Ok(Self { number, to })
    }

    pub fn says(&self, line: String) {
        let _ = self.to.send(line);
    }
}
