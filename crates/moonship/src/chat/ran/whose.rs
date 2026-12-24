//! Of which of a project's repositories a test or a check was: of the one it
//! ran in, or the one that an option of its own sends it to. It is of none
//! where nobody knows the folder, and where its words may name something of
//! another besides.

use super::ends::Tool;
use super::line::{assigns, into_folder};
use super::{PRINTS_WITH, goes};
use crate::chat::several::Place;
use std::path::{Path, PathBuf};

/// Options that send a program to another folder than the one it begins in, or
/// to a file there.
const SENT: [&str; 16] = [
    "-C", "--directory", "--dir", "--cwd", "--prefix", "--root", "--rootDir", "--project-dir", "--working-dir", "--working-directory", "--manifest-path", "--package-path", "--test-dir", "--build", "-project", "-workspace",
];

/// `at` as the disk names it, as far as it is there.
pub fn real(at: &Path) -> PathBuf {
    let there = |up: &Path| Some(std::fs::canonicalize(up).ok()?.join(at.strip_prefix(up).ok()?));
    at.ancestors().find_map(there).unwrap_or_else(|| at.to_owned())
}

/// The one of `places`, as the disk names them, that a run called with
/// `words` in the folder `here` was of; none where there is but one.
pub fn repository<'a>(places: &'a [Place], here: &str, words: &[String], tool: Tool) -> Option<&'a Place> {
    // One of the project's own commands is one word, whatever it is made of.
    let whole = words.len() == 1 && words[0].contains(' ');
    if places.len() < 2 || whole && goes(&words[0]) {
        return None;
    }
    let holds = |at: &str| {
        let at = at.starts_with('/').then(|| real(Path::new(at)))?;
        places.iter().filter(|place| place.holds(&at)).max_by_key(|place| place.folder.as_os_str().len())
    };
    let words: Vec<&str> = words.iter().flat_map(|word| if whole { word.split(' ').collect() } else { vec![word.as_str()] }).collect();
    let (mut at, mut named) = (here.to_owned(), Vec::new());
    // Whose a tool is says nothing; a script of the project's is what runs.
    let mut words = words.into_iter().skip(usize::from(tool != Tool::Any));
    while let Some(word) = words.next() {
        let (name, value) = word.split_once('=').filter(|_| word.starts_with('-') || assigns(word)).map_or((word, None), |(name, value)| (name, Some(value)));
        if !whole && SENT.contains(&name) {
            at = into_folder(&at, value.or_else(|| words.next()).unwrap_or_default());
        } else if PRINTS_WITH.contains(&name) {
            value.or_else(|| words.next());
        } else {
            // Of a pattern the folder it stands in.
            named.extend(value.unwrap_or(word).split(['*', '?', '[', '{']).next().filter(|word| !word.is_empty()));
        }
    }
    let own = holds(&at)?;
    // A word that is no path is as good as one of a file here.
    let within = |word: &&str| {
        let path = into_folder(&at, word);
        !word.starts_with(['~', '$']) && holds(&path).map_or_else(|| !own.folder.starts_with(real(Path::new(&path))), |place| place == own)
    };
    named.iter().all(within).then_some(own)
}
