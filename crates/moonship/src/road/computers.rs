//! The computers that may come in here: those whose Moonship said its key as
//! it connected over SSH, where the account's own keys or its password let it
//! in. A file for each, `link/computers/KEY.json` beside the settings, for
//! this account alone. A person sees them on the map and takes them away
//! there; one that still gets in over SSH is known again by that.
//!
//! One whose file does not read, or is of a later Moonship, is there all the
//! same, and its file stays as it is: it may come in where it might before
//! (`guests`), and nothing more is known of it.

use super::way::is_key;
use crate::chat::js::J;
use crate::network::connection::Connection;
use crate::network::message::{NAME, said};
use crate::network::records;
use crate::store::{self, New, Store};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The version of a file. One of another is not read.
const VERSION: f64 = 1.;

/// The largest file that is read.
const MOST: u64 = 16 << 10;

/// How often it is written down that a computer was here, in seconds.
const KEEPS: u64 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub key: String,
    /// What it calls itself. Empty where that is not known.
    pub name: String,
    /// Its Moonship's version.
    pub moonship: String,
    /// When it was let in, and when it was last here, in seconds since 1970.
    pub added: u64,
    pub seen: u64,
    /// Why no more is known of it, where its file does not read: the times
    /// are then those of the file.
    pub unread: Option<String>,
}

impl Computer {
    /// As it stands in its file, over what stood there: what a later Moonship
    /// keeps of it besides stays.
    fn json(&self, mut kept: J) -> String {
        for (field, value) in [
            ("version", J::from(VERSION)),
            ("name", J::from(&self.name)),
            ("moonship", J::from(&self.moonship)),
            ("added", J::from(self.added)),
            ("seen", J::from(self.seen)),
        ] {
            kept.set(field, value);
        }
        kept.pretty() + "\n"
    }

    fn read(held: &[u8], key: &str) -> Result<Self, String> {
        let told = std::str::from_utf8(held).ok().and_then(J::parse).ok_or("it is not as Moonship writes it")?;
        let time = |field: &str| told.num(field).filter(|at| *at >= 0.).map(|at| at as u64).ok_or("it is not as Moonship writes it");
        let word = |field: &str| said(told.str(field).unwrap_or_default(), NAME);
        match told.num("version") {
            Some(version) if version > VERSION => return Err("a later Moonship wrote it".into()),
            Some(VERSION) => {}
            _ => return Err("it is not as Moonship writes it".into()),
        }
        Ok(Self { key: key.to_owned(), name: word("name"), moonship: word("moonship"), added: time("added")?, seen: time("seen")?, unread: None })
    }

    fn unread(key: &str, file: &Path, why: String) -> Self {
        let changed = fs::metadata(file).and_then(|told| told.modified()).ok();
        let changed = changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map_or(0, |at| at.as_secs());
        Self { key: key.to_owned(), name: String::new(), moonship: String::new(), added: changed, seen: changed, unread: Some(why) }
    }

    /// What it is called here: by what its key begins with where it has no
    /// name.
    pub fn called(&self) -> String {
        if self.name.is_empty() { self.key.chars().take(8).collect() } else { self.name.clone() }
    }
}

fn folder() -> io::Result<PathBuf> {
    Ok(super::folder()?.join("computers"))
}

fn store(key: &str) -> io::Result<Store> {
    if !is_key(key) {
        return Err(io::Error::other("no computer has such a key"));
    }
    Ok(Store::new(folder()?.join(format!("{key}.json"))).at_most(MOST))
}

/// The one with this key: none where it may not come in.
pub fn one(key: &str) -> Option<Computer> {
    let store = store(key).ok()?;
    let read = match store.read() {
        Ok(None) => return None,
        Ok(Some(held)) => Computer::read(&held, key),
        Err(why) => Err(why.reason()),
    };
    Some(read.unwrap_or_else(|why| Computer::unread(key, store.path(), why)))
}

/// All of them, in the order they were let in. An error is a folder that
/// cannot be read, which says nothing of who they are.
pub fn all() -> io::Result<Vec<Computer>> {
    let folder = folder()?;
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound && store::absent(&folder) == Ok(true) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut all = Vec::new();
    for entry in entries {
        let name = entry?.file_name();
        let key = name.to_str().and_then(|name| name.strip_suffix(".json"));
        all.extend(key.filter(|key| is_key(key)).and_then(one));
    }
    all.sort_by(|a, b| (a.added, &a.key).cmp(&(b.added, &b.key)));
    Ok(all)
}

/// Writes down what `change` makes of the one with this key: of none where it
/// may not come in, and then none is none still. Says what it was before.
fn change(key: &str, change: impl Fn(Option<&Computer>) -> Option<Computer>) -> Result<Option<Computer>, String> {
    let store = store(key).map_err(|e| e.to_string())?;
    let unread = |why: String| format!("{} does not read: {why}. Nothing was changed.", crate::projects::tools::tilde(store.path()));
    store.change(
        |bytes| Computer::read(bytes, key).is_ok(),
        |held| {
            let before = held.map(|held| Computer::read(held, key)).transpose().map_err(unread)?;
            let new = match change(before.as_ref()).filter(|now| Some(now) != before.as_ref()) {
                Some(now) => New::Bytes(now.json(J::parse(&store::text_of(held)).unwrap_or_else(J::obj)).into_bytes()),
                None => New::Same,
            };
            Ok((new, before))
        },
    )
}

/// What such a computer is from now on, where it is here and says this of
/// itself.
fn now_here(before: Option<&Computer>, key: &str, name: &str, moonship: &str, now: u64) -> Computer {
    let (name, moonship) = (said(name, NAME), said(moonship, NAME));
    let seen = before.filter(|known| (&known.name, &known.moonship) == (&name, &moonship) && (known.seen..known.seen + KEEPS).contains(&now));
    Computer { key: key.to_owned(), name, moonship, added: before.map_or(now, |known| known.added), seen: seen.map_or(now, |known| known.seen), unread: None }
}

/// The computer with this key is here: from now on it may come in, where it
/// was not known.
pub fn meets(key: &str, name: &str, moonship: &str, now: u64) -> Result<(), String> {
    super::private(&folder().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let before = change(key, |before| Some(now_here(before, key, name, moonship, now)))?;
    // Only one that is new is anything to whoever looks at the list.
    if before.is_none() {
        super::guests::write().map_err(|e| e.to_string())?;
        crate::network::revision::rises_beside();
    }
    Ok(())
}

/// The same of one that came in by its key: whether it still may. One that a
/// person took away since is not let in again by that.
pub fn came(key: &str, name: &str, moonship: &str, now: u64) -> bool {
    let known = change(key, |before| before.map(|before| now_here(Some(before), key, name, moonship, now)));
    // Without having it written down the computer is no less let in.
    known.unwrap_or_else(|_| one(key)).is_some()
}

/// The computer that this process served has gone: that is when it was here
/// last.
pub fn left() {
    let Some(Connection::Link(key)) = Connection::mine() else { return };
    // One that a person takes away meanwhile stays away.
    let _ = change(&key, |before| before.map(|before| Computer { seen: before.seen.max(records::now()), ..before.clone() }));
}

/// It does not come in any more, and is put out within a second. It goes in its
/// turn: a visit that is just being written down would let it in again. One that
/// does not read, or may not be written, goes all the same.
pub fn remove(key: &str) -> io::Result<()> {
    let store = store(key)?;
    if store.change(|_| true, |_| Ok((New::Gone, ()))).is_err() {
        match crate::fall::step("remove", store.path()).and_then(|()| fs::remove_file(store.path())) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    super::guests::write()?;
    crate::network::revision::rises();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alone::{alone, at_every_step};

    fn key() -> String {
        "c".repeat(64)
    }

    fn file(key: &str) -> PathBuf {
        store(key).unwrap().path().to_owned()
    }

    #[test]
    fn a_computer_is_read_as_it_was_kept_and_one_of_another_version_is_not() {
        let key = key();
        let computer = Computer { key: key.clone(), name: "MacBook Pro".into(), moonship: "0.58.0".into(), added: 5, seen: 9, unread: None };
        let text = computer.json(J::obj());
        assert_eq!(Computer::read(text.as_bytes(), &key), Ok(computer));
        assert_eq!(Computer::read(text.replace("\"version\": 1", "\"version\": 2").as_bytes(), &key), Err("a later Moonship wrote it".into()));
        assert!(Computer::read(b"{}", &key).is_err() && Computer::read(b"", &key).is_err());
        assert!(store("../settings").is_err() && store(&key.to_uppercase()).is_err());
    }

    #[test]
    fn what_a_later_moonship_knows_of_a_computer_is_not_written_over() {
        alone(|_| {
            let (key, times) = (key(), |one: Computer| (one.added, one.seen));
            meets(&key, "build", "0.58.0", 5).unwrap();
            let known = file(&key);
            // What it adds stays, and one of a version of its own stays whole.
            fs::write(&known, r#"{"version":1,"more":"keep","name":"build","moonship":"0.58.0","added":5,"seen":5}"#).unwrap();
            meets(&key, "studio", "0.58.0", 5000).unwrap();
            assert!(fs::read_to_string(&known).unwrap().contains("\"more\": \"keep\""));
            assert_eq!(one(&key).map(|one| (one.name.clone(), times(one))), Some(("studio".into(), (5, 5000))));
            let later = r#"{"version":2,"name":"build","added":1,"seen":2,"more":"keep"}"#;
            fs::write(&known, later).unwrap();
            let why = meets(&key, "build", "", 9000).unwrap_err();
            assert!(why.starts_with("~/link/computers/cccc") && why.ends_with(".json does not read: a later Moonship wrote it. Nothing was changed."), "{why}");
            assert!(came(&key, "build", "", 9000), "it was let in before");
            assert_eq!(fs::read_to_string(&known).unwrap(), later);
            let [there] = &all().unwrap()[..] else { panic!("{:?}", all()) };
            assert_eq!((there.called().as_str(), there.unread.as_deref()), ("cccccccc", Some("a later Moonship wrote it")));
            // A person takes it away all the same.
            remove(&key).unwrap();
            assert!(one(&key).is_none() && all().unwrap().is_empty());
        });
    }

    #[test]
    fn one_that_a_person_took_away_is_let_in_by_ssh_alone() {
        alone(|_| {
            let key = key();
            assert!(!came(&key, "build", "", 5) && !file(&key).exists());
            meets(&key, "build", "", 5).unwrap();
            assert!(came(&key, "build", "0.62.0", 6));
            assert_eq!(one(&key).unwrap().moonship, "0.62.0");
            remove(&key).unwrap();
            assert!(!came(&key, "build", "0.62.0", 7) && one(&key).is_none());
        });
    }

    /// The security kind: that it is here is just being written down as a person
    /// takes it away.
    #[test]
    fn one_that_is_taken_away_while_it_comes_in_is_not_let_in_by_that() {
        alone(|_| {
            let (key, visit) = (key(), store(&key()).unwrap());
            meets(&key, "build", "", 5).unwrap();
            std::thread::scope(|both| {
                let written = visit.change(
                    |_| true,
                    |held| {
                        both.spawn(|| remove(&key).unwrap());
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        assert!(visit.path().exists(), "it did not wait until that was written");
                        Ok((New::Bytes(store::text_of(held).replace("build", "studio").into_bytes()), ()))
                    },
                );
                written.unwrap();
            });
            assert!(one(&key).is_none() && !fs::read_to_string(crate::road::folder().unwrap().join("in")).unwrap().contains(&key));
        });
    }

    #[test]
    fn a_visit_that_ends_at_any_step_leaves_the_computer_as_it_was_or_as_it_is() {
        let known = |dir: &Path| dir.join("link/computers").join(key() + ".json");
        at_every_step(
            |dir| {
                fs::create_dir_all(known(dir).parent().unwrap()).unwrap();
                fs::write(known(dir), r#"{"version":1,"name":"build","moonship":"0.58.0","added":5,"seen":5}"#).unwrap();
            },
            |_| drop(meets(&key(), "build", "0.62.0", 5000)),
            |_, how| {
                let there = one(&key()).unwrap();
                assert!(there.unread.is_none() && there.added == 5 && [("0.58.0", 5), ("0.62.0", 5000)].contains(&(there.moonship.as_str(), there.seen)), "{how}: {there:?}");
            },
        );
    }
}
