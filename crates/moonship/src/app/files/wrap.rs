//! Word Wrap, by kind of file: the kinds whose long lines run on rather
//! than wrap, kept for the next launch in a small file of their own. Every
//! window of the App has the same. A file of a newer Moonship is neither
//! read nor written over.
use crate::app::kept;
use std::{path::PathBuf, sync::Mutex};

const KIND: &str = "file-view";
const VERSION: &str = "1";
/// The most kinds kept, the last turned off first.
const MOST: usize = 200;

#[derive(Default)]
struct Kept {
    off: Vec<String>,
    newer: bool,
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
        Some(VERSION) => Kept { off: lines.filter(|kind| keepable(kind)).take(MOST).map(str::to_owned).collect(), newer: false },
        Some(version) if version.parse::<u32>().is_ok_and(|v| v > 1) => Kept { off: Vec::new(), newer: true },
        _ => Kept::default(),
    }
}

fn with<T>(f: impl FnOnce(&mut Kept) -> T) -> T {
    let mut kept = KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    f(kept.get_or_insert_with(|| place().and_then(|place| kept::get(&place)).map_or_else(Kept::default, |bytes| read(&bytes))))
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
        if kept.newer {
            return;
        }
        if let Some(place) = place() {
            let text = std::iter::once(VERSION).chain(kept.off.iter().map(String::as_str)).collect::<Vec<_>>().join("\n");
            let _ = kept::put(&place, if kept.off.is_empty() { &[] } else { text.as_bytes() });
        }
    })
}
