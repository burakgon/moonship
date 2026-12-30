//! The computers that may come in here: those whose Moonship said its key as
//! it connected over SSH, where the account's own keys or its password let it
//! in. A file for each, `link/computers/KEY.json` beside the settings, for
//! this account alone. A person sees them on the map and takes them away
//! there; one that still gets in over SSH is known again by that.

use super::way::is_key;
use crate::chat::js::J;
use crate::network::connection::Connection;
use crate::network::message::{NAME, said};
use crate::network::records;
use std::fs;
use std::io;
use std::path::PathBuf;

/// The version of a file. One of another is not read.
const VERSION: f64 = 1.;

/// The largest file that is read.
const MOST: u64 = 16 << 10;

/// How often it is written down that a computer was here, in seconds.
const KEEPS: u64 = 600;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub key: String,
    /// What it calls itself.
    pub name: String,
    /// Its Moonship's version.
    pub moonship: String,
    /// When it was let in, and when it was last here, in seconds since 1970.
    pub added: u64,
    pub seen: u64,
}

impl Computer {
    fn json(&self) -> String {
        let kept = J::obj().with("version", VERSION).with("name", &self.name).with("moonship", &self.moonship);
        kept.with("added", self.added).with("seen", self.seen).pretty() + "\n"
    }

    fn read(text: &str, key: &str) -> Option<Self> {
        let told = J::parse(text)?;
        let time = |field: &str| told.num(field).filter(|at| *at >= 0.).map(|at| at as u64);
        let word = |field: &str| said(told.str(field).unwrap_or_default(), NAME);
        (told.num("version") == Some(VERSION)).then_some(())?;
        Some(Self { key: key.to_owned(), name: word("name"), moonship: word("moonship"), added: time("added")?, seen: time("seen")? })
    }
}

fn folder() -> io::Result<PathBuf> {
    Ok(super::folder()?.join("computers"))
}

fn file(key: &str) -> io::Result<PathBuf> {
    if !is_key(key) {
        return Err(io::Error::other("no computer has such a key"));
    }
    Ok(folder()?.join(format!("{key}.json")))
}

/// The one with this key: none where it may not come in.
pub fn one(key: &str) -> Option<Computer> {
    let file = file(key).ok()?;
    let text = fs::metadata(&file).ok().filter(|told| told.len() <= MOST).and_then(|_| fs::read_to_string(&file).ok())?;
    Computer::read(&text, key)
}

/// All of them, in the order they were let in. One whose file cannot be read
/// does not come in.
pub fn all() -> io::Result<Vec<Computer>> {
    let entries = match fs::read_dir(folder()?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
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

/// The computer with this key is here: from now on it may come in, where it
/// was not known.
pub fn meets(key: &str, name: &str, moonship: &str, now: u64) -> io::Result<()> {
    let (name, moonship) = (said(name, NAME), said(moonship, NAME));
    let before = one(key);
    if before.as_ref().is_some_and(|known| (&known.name, &known.moonship) == (&name, &moonship) && (known.seen..known.seen + KEEPS).contains(&now)) {
        return Ok(());
    }
    let computer = Computer { key: key.to_owned(), name, moonship, added: before.as_ref().map_or(now, |known| known.added), seen: now };
    super::private(&folder()?)?;
    super::put(&file(key)?, computer.json().as_bytes())?;
    // Only one that is new is anything to whoever looks at the list.
    if before.is_none() {
        super::guests::write()?;
        crate::network::revision::rises_beside();
    }
    Ok(())
}

/// The computer that this process served has gone: that is when it was here
/// last.
pub fn left() {
    let Some(Connection::Link(key)) = Connection::mine() else { return };
    let Some(computer) = one(&key) else { return };
    let now = Computer { seen: computer.seen.max(records::now()), ..computer };
    // One that a person takes away meanwhile stays away.
    let _ = file(&key).map(|file| if file.exists() { drop(super::put(&file, now.json().as_bytes())) });
}

/// It does not come in any more, and is put out within a second.
pub fn remove(key: &str) -> io::Result<()> {
    match fs::remove_file(file(key)?) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    super::guests::write()?;
    crate::network::revision::rises();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_read_as_it_was_kept_and_one_of_another_version_is_not() {
        let key = "c".repeat(64);
        let computer = Computer { key: key.clone(), name: "MacBook Pro".into(), moonship: "0.58.0".into(), added: 5, seen: 9 };
        assert_eq!(Computer::read(&computer.json(), &key), Some(computer.clone()));
        assert_eq!(Computer::read(&computer.json().replace("\"version\": 1", "\"version\": 2"), &key), None);
        assert_eq!(Computer::read("{}", &key), None);
        assert!(file("../settings").is_err() && file(&key.to_uppercase()).is_err());
    }
}
