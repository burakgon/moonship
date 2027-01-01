//! Word Wrap, by kind of file: the kinds whose long lines run on rather
//! than wrap, kept for the next launch in a small file of their own. Every
//! window of the App has the same. A file of a newer Moonship is neither
//! read nor written over, and one that cannot be read now is asked for again.
use crate::app::kept;
use std::{path::PathBuf, sync::Mutex, time::Instant};

const KIND: &str = "file-view";
const VERSION: &str = "1";
/// The most kinds kept, the last turned off first.
const MOST: usize = 200;

#[derive(Default)]
struct Kept {
    off: Vec<String>,
    newer: bool,
    /// When it could not be read.
    unread: Option<Instant>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn place() -> Option<PathBuf> {
    kept::path(KIND, &["wrap"])
}

/// What kind of file it is: what its name ends with after its last dot,
/// in small letters, or its whole name when it has none.
fn kind(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && !end.is_empty() => end,
        _ => name,
    }
    .to_lowercase()
}

/// A kind that can be kept: a line of the file, and short.
fn keepable(kind: &str) -> bool {
    !kind.is_empty() && kind.len() <= 64 && !kind.contains(['\n', '\r'])
}

fn read(bytes: &[u8]) -> Kept {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines();
    match lines.next() {
        Some(VERSION) => Kept { off: lines.filter(|kind| keepable(kind)).take(MOST).map(str::to_owned).collect(), ..Kept::default() },
        Some(version) if version.parse::<u32>().is_ok_and(|v| v > 1) => Kept { newer: true, ..Kept::default() },
        _ => Kept::default(),
    }
}

/// As the file has it, and before that what was turned off since.
fn take_up(since: Vec<String>) -> Kept {
    match place().map_or(Ok(None), |place| kept::read(&place)) {
        Ok(bytes) => {
            let mut kept = read(&bytes.unwrap_or_default());
            kept.off.retain(|kind| !since.contains(kind));
            kept.off.splice(0..0, since);
            kept
        }
        Err(_) => Kept { off: since, newer: false, unread: Some(Instant::now()) },
    }
}

fn with<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = kept.get_or_insert_with(|| take_up(Vec::new()));
    if now.unread.is_some_and(|tried| tried.elapsed() > kept::ASKED_AGAIN) {
        *now = take_up(std::mem::take(&mut now.off));
    }
    f(now)
}

/// Whether files of the kind of `path` have their long lines wrapped.
pub(super) fn wraps(path: &str) -> bool {
    let kind = kind(path);
    with(|kept| !kept.off.contains(&kind))
}

/// Wraps the long lines of files of the kind of `path`, or lets them run
/// on, from now on.
pub(super) fn set(path: &str, on: bool) {
    let kind = kind(path);
    if !keepable(&kind) {
        return;
    }
    with(|kept| {
        kept.off.retain(|k| *k != kind);
        if !on {
            kept.off.insert(0, kind);
            kept.off.truncate(MOST);
        }
        if kept.newer || kept.unread.is_some() {
            return;
        }
        if let Some(place) = place() {
            let text = std::iter::once(VERSION).chain(kept.off.iter().map(String::as_str)).collect::<Vec<_>>().join("\n");
            let _ = kept::put(&place, if kept.off.is_empty() { &[] } else { text.as_bytes() });
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn kinds_that_cannot_be_read_now_are_not_written_over_and_hold_once_they_can_be() {
        crate::alone::alone(|_| {
            let place = place().unwrap();
            fs::create_dir_all(&place).unwrap();
            set("notes.md", false);
            assert!(!wraps("other.md") && wraps("table.csv") && place.is_dir());
            fs::remove_dir(&place).unwrap();
            fs::write(&place, "1\ncsv\nmd").unwrap();
            assert!(wraps("table.csv"), "not at every turn");
            KEPT.lock().unwrap().as_mut().unwrap().unread = Instant::now().checked_sub(kept::ASKED_AGAIN * 2);
            assert!(!wraps("table.csv") && !wraps("other.md"));
            set("main.rs", false);
            assert_eq!(fs::read_to_string(place).unwrap(), "1\nrs\nmd\ncsv");
        });
    }

    #[test]
    fn a_kind_more_costs_none_wherever_its_writing_ends() {
        kept::before_or_after(|| place().unwrap(), "1\ncsv", "1\nmd\ncsv", || set("notes.md", false));
    }
}
