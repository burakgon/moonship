//! What a field's words name with an "@" by its whole path, outside of the
//! folder they are about: the folder of another project, one that was
//! dropped, a file somewhere on this computer. Each is looked for once, on a
//! thread of its own, for the window never waits for a disk; until it is
//! found there it is only letters.

use crate::app::multiline::pieces::Sort;
use desktop::window::Waker;
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

/// So many paths are remembered for one field; what is typed letter by
/// letter asks for many that are not there.
const MOST: usize = 100;

/// The paths looked for by one field, and what is at each.
#[derive(Debug, Clone)]
pub struct Elsewhere {
    seen: Arc<Mutex<HashMap<String, Option<Sort>>>>,
    /// How many were found so far.
    found: Arc<AtomicU64>,
    waker: Waker,
}

impl Elsewhere {
    pub fn new(waker: &Waker) -> Elsewhere {
        Elsewhere { seen: Arc::default(), found: Arc::default(), waker: waker.clone() }
    }

    /// Whether a name is one of these: a whole path, or one from the home
    /// folder.
    pub fn takes(name: &str) -> bool {
        name.starts_with('/') || name.starts_with("~/")
    }

    /// How many were found so far: more than before, and the words say more.
    pub fn found(&self) -> u64 {
        self.found.load(Ordering::Acquire)
    }

    /// What is at `path`, as far as that is known; asked for where nobody
    /// has looked yet, and the window is woken once it is there.
    pub fn at(&self, path: &str) -> Option<Sort> {
        {
            let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(sort) = seen.get(path) {
                return *sort;
            }
            if seen.len() >= MOST {
                seen.retain(|_, sort| sort.is_some());
            }
            if seen.len() >= MOST {
                return None;
            }
            seen.insert(path.to_owned(), None);
        }
        let (this, path) = (self.clone(), path.to_owned());
        let _ = std::thread::Builder::new().name("named-elsewhere".into()).spawn(move || {
            let place = whole(&path, std::env::var("HOME").ok().as_deref());
            let Ok(meta) = std::fs::metadata(&place) else { return };
            let sort = if meta.is_dir() { Sort::Folder } else { Sort::File };
            this.seen.lock().unwrap_or_else(PoisonError::into_inner).insert(path, Some(sort));
            this.found.fetch_add(1, Ordering::Release);
            this.waker.wake();
        });
        None
    }

    /// What was not there may be by the next message.
    pub fn look_again(&self) {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).retain(|_, sort| sort.is_some());
    }
}

/// A path as the disk has it, where it was written from the home folder.
fn whole(path: &str, home: Option<&str>) -> String {
    match (path.strip_prefix("~/"), home.filter(|home| !home.is_empty())) {
        (Some(rest), Some(home)) => format!("{}/{rest}", home.trim_end_matches('/')),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder and a file of this computer are found, once each; what is not
    /// there stays letters, and is looked for again with the next message.
    #[test]
    fn a_path_of_this_computer_is_looked_for_once() {
        let folder = std::env::temp_dir().join(format!("moonship-elsewhere-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("my parts")).unwrap();
        std::fs::write(folder.join("notes.txt"), "One").unwrap();
        let place = |name: &str| folder.join(name).display().to_string();
        let elsewhere = Elsewhere::new(&Waker::default());
        let names = ["my parts", "notes.txt", "later.txt"].map(place);
        assert_eq!(names.each_ref().map(|name| elsewhere.at(name)), [None; 3]);
        assert!(crate::patience::comes(|| elsewhere.found() == 2));
        assert_eq!(names.each_ref().map(|name| elsewhere.at(name)), [Some(Sort::Folder), Some(Sort::File), None]);
        // The look for the one that is not there is over, too.
        assert!(crate::patience::comes(|| Arc::strong_count(&elsewhere.seen) == 1));
        std::fs::write(place("later.txt"), "Two").unwrap();
        assert_eq!(elsewhere.at(&names[2]), None);
        elsewhere.look_again();
        assert_eq!(elsewhere.at(&names[2]), None);
        assert!(crate::patience::comes(|| elsewhere.at(&names[2]) == Some(Sort::File)));
        // A path that is typed leaves room for the one it becomes.
        (0..3 * MOST).for_each(|n| assert_eq!(elsewhere.at(&place(&format!("not{n}"))), None));
        std::fs::write(place("last.txt"), "Three").unwrap();
        assert!(crate::patience::comes(|| elsewhere.at(&place("last.txt")) == Some(Sort::File)));
        assert_eq!([whole("~/notes.txt", Some("/home/ada/")), whole("~/notes.txt", None), whole("/w/~/a", Some("/home/ada"))], ["/home/ada/notes.txt", "~/notes.txt", "/w/~/a"]);
        assert!(Elsewhere::takes("/w") && Elsewhere::takes("~/w") && !Elsewhere::takes("w/~/a") && !Elsewhere::takes("~ada/w"));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
