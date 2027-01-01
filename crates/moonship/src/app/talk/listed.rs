//! The lists beside a chat's draft in which every window with that chat keeps
//! what is its own: what it sent and heard no answer to (`sent`), and what was
//! written under the agent's questions (`answers`). Each window wrote the list
//! as it knew it, and with every change of its own it took away what another
//! one had kept there. So each makes its changes alone, in the list as it is by
//! then.

use crate::chat::js::J;
use crate::store::{New, Store};
use std::path::Path;

/// The most such a list holds, for who writes it and who reads it: a row may
/// have a long text.
const MOST: u64 = 64 << 20;

/// The list `name` kept at `path`: empty where there is none, or one that says
/// nothing any more, and why where there is one that cannot be read.
pub(super) fn read(path: &Path, name: &str) -> Result<Vec<J>, String> {
    let held = store(path).read().map_err(|trouble| trouble.reason())?;
    Ok(held.and_then(|held| rows(&held, name)).unwrap_or_default())
}

/// Takes what is in `before` and not in `now` out of the list `name` at `path`,
/// and puts in what is new: `before` is what this window has there, and is
/// `now` once that is done. Which two are one row says `same`.
pub(super) fn keep(path: &Path, name: &str, before: &mut Vec<J>, now: Vec<J>, same: fn(&J, &J) -> bool) -> Result<(), String> {
    let without = |from: &[J], what: &[J]| {
        let mut rest = from.to_vec();
        for one in what {
            if let Some(at) = rest.iter().position(|other| same(one, other)) {
                rest.remove(at);
            }
        }
        rest
    };
    let (gone, new) = (without(before, &now), without(&now, before));
    if !(gone.is_empty() && new.is_empty()) {
        let store = store(path);
        store.change(
            |bytes| rows(bytes, name).is_some(),
            |held| {
                let all = match held.map(|held| rows(held, name)) {
                    Some(Some(there)) => [without(&there, &gone), new.clone()].concat(),
                    // It stays beside the one begun in its place.
                    Some(None) => store.aside().map(|_| now.clone())?,
                    None => new.clone(),
                };
                let list = || J::obj().with(name, J::Arr(all.clone())).text().into_bytes();
                Ok((if all.is_empty() { New::Gone } else { New::Bytes(list()) }, ()))
            },
        )?;
    }
    *before = now;
    Ok(())
}

/// It is written with every key somebody types under a question, and waits for
/// no disk: what leaves it for good is on the disk elsewhere first.
fn store(path: &Path) -> Store {
    Store::new(path).at_most(MOST).quick()
}

fn rows(held: &[u8], name: &str) -> Option<Vec<J>> {
    J::parse(std::str::from_utf8(held).ok()?)?.get(name).filter(|rows| matches!(rows, J::Arr(_))).map(|rows| rows.as_arr().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_changes_its_own_rows_alone() {
        let folder = std::env::temp_dir().join(format!("ms-listed-{}", std::process::id()));
        let path = folder.join("ab12.sent.json");
        let row = |key: &str| J::obj().with("key", key);
        let same = |one: &J, other: &J| one.str("key") == other.str("key");
        let there = || read(&path, "sent").unwrap().iter().filter_map(|row| row.str("key").map(str::to_owned)).collect::<Vec<_>>().join(" ");
        let (mut one, mut two) = (Vec::new(), Vec::new());
        keep(&path, "sent", &mut one, vec![row("a")], same).unwrap();
        keep(&path, "sent", &mut two, vec![row("b"), row("c")], same).unwrap();
        keep(&path, "sent", &mut one, vec![row("a"), row("d")], same).unwrap();
        assert_eq!(there(), "a b c d");
        // What another one took out is not put back with the next change.
        let mut three = read(&path, "sent").unwrap();
        keep(&path, "sent", &mut two, vec![row("c")], same).unwrap();
        keep(&path, "sent", &mut three, vec![row("a"), row("b"), row("c"), row("d"), row("e")], same).unwrap();
        assert_eq!(there(), "a c d e");
        // Damaged all through it is none, and stays beside the next.
        std::fs::write(&path, b"{\"sent\":[{\"key\"").unwrap();
        assert_eq!(there(), "");
        keep(&path, "sent", &mut one, vec![row("a"), row("f")], same).unwrap();
        assert_eq!((there().as_str(), std::fs::read(folder.join("ab12.sent.json.aside-1")).unwrap().len()), ("a f", 15));
        // The last row takes the list with it.
        keep(&path, "sent", &mut one, Vec::new(), same).unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
