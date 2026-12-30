//! Conversations that were gone back in and go on as a copy up to before the
//! message (`drive::open`, `talk::back`), while the one it was stays whole. To
//! its person the two are one: the list has it once, where it goes on, the one
//! it was is found by the words that were said in it, and it is deleted with
//! the other.
//!
//! `<state>/chats/left/<agent>-<session>.json` of the one it was: what the
//! agent calls the copy, and since when. No word of what was said is in it. It
//! goes as Undo opens that one again.

use super::js::J;
use super::unsent;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder of these files.
const PLACE: &str = "left";
/// So long after that its agent may write to it still, in ms.
const WRITES: f64 = 60_000.0;
/// The most of them that are kept, the newest.
const MOST: usize = 2000;

/// The conversation `from` of `agent` goes on as `to` from now on.
pub fn note(agent: &str, from: &str, to: &str) {
    let Some(path) = unsent::place(PLACE, agent, from) else { return };
    let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as f64;
    let told = J::obj().with("to", to).with("at", at).text();
    let kept = path.parent().map_or(Ok(()), unsent::folder).and_then(|()| unsent::place_whole(&path, &told));
    if let Err(e) = kept {
        eprintln!("moonship: it is not kept where a conversation goes on: {e}");
    }
}

/// A going back in `from` was undone: that one is shown again as it was. Nothing
/// was said in the `copy`; where its agent keeps it (Codex does), that is the
/// one which goes on as the other.
pub fn undone(agent: &str, from: &str, copy: Option<&str>) {
    back(agent, from);
    if let Some(copy) = copy {
        note(agent, copy, from);
    }
}

/// It is shown again as it was.
pub fn back(agent: &str, session: &str) {
    if let Some(path) = unsent::place(PLACE, agent, session) {
        let _ = std::fs::remove_file(path);
    }
}

/// What the conversation `session` of `agent` goes on as, which was written
/// last at `used` (ms since 1970): none where it was not left, or something was
/// said in it since.
pub fn goes_on(agent: &str, session: &str, used: u64) -> Option<String> {
    let (to, at) = read(&unsent::place(PLACE, agent, session)?)?;
    (used as f64 <= at + WRITES).then_some(to)
}

/// Those of `agent` that went on as `session`.
pub fn went_on_as(agent: &str, session: &str) -> Vec<String> {
    let its = |path: PathBuf| {
        let id = path.file_stem()?.to_str()?.strip_prefix(agent)?.strip_prefix('-')?;
        (read(&path)?.0 == session).then(|| id.to_owned())
    };
    let mut all: Vec<String> = files().filter_map(its).collect();
    all.sort();
    all
}

/// Lets go of the oldest, where they are too many.
pub(super) fn sweep() {
    let mut all: Vec<(SystemTime, PathBuf)> = files().filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path))).collect();
    all.sort();
    for (_, path) in &all[..all.len().saturating_sub(MOST)] {
        let _ = std::fs::remove_file(path);
    }
}

fn files() -> impl Iterator<Item = PathBuf> {
    let folder = unsent::place(PLACE, "any", "any").and_then(|any| std::fs::read_dir(any.parent()?).ok());
    folder.into_iter().flatten().flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|ending| ending == "json"))
}

fn read(path: &std::path::Path) -> Option<(String, f64)> {
    let told = J::parse(&std::fs::read_to_string(path).ok()?)?;
    Some((told.str("to")?.to_owned(), told.num("at")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_was_gone_back_in_is_known_as_what_it_goes_on_as_until_something_is_said_in_it() {
        let id = |name: &str| format!("{name}-{}", std::process::id());
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        let on = |name: &str, used: u64| goes_on("claude", &id(name), used);
        assert_eq!((on("one", 0), went_on_as("claude", &id("two"))), (None, vec![]));
        note("claude", &id("one"), &id("two"));
        note("claude", &id("two"), &id("three"));
        // Its agent writes a last line as it opens the other; words said there
        // a while later are its own.
        assert_eq!((on("one", now), on("one", now + 5_000), on("one", now + 300_000)), (Some(id("two")), Some(id("two")), None));
        assert_eq!((on("three", 0), goes_on("codex", &id("one"), 0)), (None, None));
        assert_eq!((went_on_as("claude", &id("three")), went_on_as("claude", &id("two")), went_on_as("codex", &id("two"))), (vec![id("two")], vec![id("one")], vec![]));
        // Undo.
        back("claude", &id("two"));
        assert_eq!((on("two", 0), went_on_as("claude", &id("three")), on("one", 0)), (None, vec![], Some(id("two"))));
        undone("claude", &id("one"), Some(&id("two")));
        assert_eq!((on("one", 0), on("two", 0)), (None, Some(id("one"))));
        // A name that leads elsewhere is none.
        note("claude", "../x", "y");
        assert_eq!(goes_on("claude", "../x", 0), None);
        back("claude", &id("two"));
    }
}
