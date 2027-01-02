//! A number that is another one after every change that concerns a phone:
//! which computers there are and how each is reached, what a phone may do,
//! what it is called, and what an agent asks for. It stands in the list of
//! projects, which every phone has read again as soon as that list changes:
//! so a phone sees that there is something new, and asks once more, and none
//! asks over and over.
//!
//! It is kept in the runtime folder. Where that begins anew with the
//! computer, so does the number: a phone looks whether it is another one,
//! never whether it is higher.

use crate::sys::Waits as _;
use crate::{projects::Call, runtime::Runtime, sys, wire::Request};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The most a phone's JSON reads without losing a digit.
const MOST: u64 = 1 << 53;

/// How long one that changes it waits for another, and for the Core.
const PATIENCE: Duration = Duration::from_secs(1);

fn file() -> PathBuf {
    Runtime::locate().dir.join("network")
}

/// The number now; 1 before the first change.
pub fn now() -> u64 {
    read(&file())
}

fn read(file: &Path) -> u64 {
    fs::read_to_string(file).ok().and_then(|text| text.trim().parse().ok()).filter(|number| (1..=MOST).contains(number)).unwrap_or(1)
}

/// Something changed: the number is another one from now on, and whoever
/// shows this computer's projects reads their list again. To be called once
/// the change can be read, never before. It may wait a moment for the Core.
pub fn rises() {
    let runtime = Runtime::locate();
    // A test of the program's parts changes nothing of the Moonship that a
    // person works in on this computer.
    #[cfg(test)]
    if crate::runtime::account_dir().is_some_and(|theirs| crate::runtime::same_place(&theirs, &runtime.dir)) {
        return;
    }
    // Where not even that can be written, the phones learn of it with the
    // next change, or as they connect again.
    let _ = runtime.ensure_private().and_then(|()| raise(&file()));
    if let Ok(Some(mut core)) = crate::cli::local_connection(false) {
        let _ = core.reads_within(Some(PATIENCE));
        let _ = core.writes_within(Some(PATIENCE));
        let _ = crate::cli::exchange(&mut core, &Request::Projects(Call(vec!["list-changed".into()])));
    }
}

/// The same for a process that has something else to do meanwhile.
pub fn rises_beside() {
    let _ = std::thread::Builder::new().name("network".into()).spawn(rises);
}

fn raise(file: &Path) -> io::Result<u64> {
    let lock = File::options().write(true).create(true).truncate(false).open(file.with_extension("lock"))?;
    let until = Instant::now() + PATIENCE;
    while !sys::try_lock(&lock)? && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
    // By the clock, so that one that was lost with the folder does not come
    // back as a number that some phone has seen already.
    let next = (read(file) + 1).max(crate::chat::js::now_ms() as u64);
    let next = if next > MOST { 1 } else { next };
    let fresh = file.with_extension(std::process::id().to_string());
    fs::write(&fresh, next.to_string()).and_then(|()| fs::rename(&fresh, file)).inspect_err(|_| drop(fs::remove_file(&fresh)))?;
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_makes_it_another_number_also_of_many_at_once() {
        let dir = std::env::temp_dir().join(format!("moonship-revision-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("network");
        assert_eq!(read(&file), 1);
        let mut seen: Vec<u64> = std::thread::scope(|scope| {
            let all: Vec<_> = (0..8).map(|_| scope.spawn(|| raise(&file).unwrap())).collect();
            all.into_iter().map(|one| one.join().unwrap()).collect()
        });
        let last = read(&file);
        assert_eq!(seen.iter().max(), Some(&last));
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 8);
        // What is no number of ours is none, and the next is one again.
        for other in ["", "x", "0", "-5", "9007199254740993"] {
            fs::write(&file, other).unwrap();
            assert_eq!(read(&file), 1, "{other:?}");
        }
        assert!(raise(&file).unwrap() > 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
