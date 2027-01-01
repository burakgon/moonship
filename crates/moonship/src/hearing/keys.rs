//! The keys a person gives for services that hear: in the login keychain
//! on a Mac, in a file only its owner may read on Linux, as the owner's
//! desktop app keeps them (README, "Privacy"). A key is never written to
//! the settings file, never sent to a phone, and never shown again once
//! kept: what is told of it is whether there is one.
//!
//! Where `MOONSHIP_SETTINGS` names a settings file, as tests and labs do,
//! the keys are kept in a file beside it on every computer, and the
//! keychain is never asked.

use crate::store::{self, New, Store};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const SERVICE: &str = "Moonship voice";

/// The file of keys, where they are kept in a file.
fn file() -> Option<PathBuf> {
    Some(crate::settings::path()?.with_file_name("voice-keys"))
}

/// Whether the keys are in the login keychain here.
fn in_keychain() -> bool {
    cfg!(target_os = "macos") && !cfg!(test) && std::env::var_os("MOONSHIP_SETTINGS").is_none()
}

fn store() -> Result<Store, String> {
    Ok(Store::new(file().ok_or("no settings folder")?))
}

/// What a line of the file, `provider = key`, keeps for `id`.
fn kept_for<'a>(line: &'a str, id: &str) -> Option<&'a str> {
    let (of, key) = line.split_once('=')?;
    (of.trim() == id && !key.trim().is_empty()).then(|| key.trim())
}

fn in_file(id: &str) -> Result<Option<String>, String> {
    let store = store()?;
    let held = store.read().map_err(|why| format!("Cannot read {}: {}.", crate::projects::tools::tilde(store.path()), why.reason()))?;
    Ok(store::text_of(held.as_deref()).lines().find_map(|line| kept_for(line, id)).map(str::to_owned))
}

/// Has the file keep `value` for `id`, or nothing. Every other line of it stays
/// as it is, also one that is no text.
fn keep_in_file(id: &str, value: Option<&str>) -> Result<(), String> {
    let store = store()?;
    // One that a copy left open to others is its owner's alone before another
    // key goes into it.
    if store.path().metadata().is_ok_and(|meta| meta.permissions().mode() & 0o077 != 0) {
        std::fs::set_permissions(store.path(), std::fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
    }
    let reads = |bytes: &[u8]| store::text_of(Some(bytes)).lines().find_map(|line| kept_for(line, id)) == value;
    store.change(reads, |held| {
        let text = store::text_of(held);
        let mut lines = store::lines_of(&text);
        if held.is_none() {
            lines.push("# Keys for the services that hear what you say. Kept for you alone.");
        }
        let count = lines.len();
        lines.retain(|line| line.split_once('=').is_none_or(|(of, _)| of.trim() != id));
        if value.is_none() && lines.len() == count {
            return Ok((New::Same, ()));
        }
        let line = value.map(|value| format!("{id} = {value}"));
        lines.extend(line.as_deref());
        Ok((New::Bytes(store::bytes_of(&(lines.join("\n") + "\n"), held)), ()))
    })
}

/// A key may hold no line end, no space and nothing unprintable.
fn clean(key: &str) -> Option<&str> {
    let key = key.trim();
    (!key.is_empty() && key.len() <= 4096 && !key.chars().any(|c| c.is_whitespace() || c.is_control() || c == '=')).then_some(key)
}

/// Where keys are kept here, as Settings says it.
pub fn kept_where() -> &'static str {
    if in_keychain() { "kept in this Mac's keychain" } else { "kept in a file only you can read" }
}

/// What the keychain answers, on a thread of its own, waited for two
/// seconds at most: where macOS asks someone at this Mac to allow it or to
/// unlock the keychain, nothing waits on them.
#[cfg(target_os = "macos")]
fn within<T: Send + 'static>(ask: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("voice-key".into()).spawn(move || drop(tell.send(ask()))).map_err(|_| "The keychain could not be asked.".to_owned())?;
    told.recv_timeout(std::time::Duration::from_secs(2))
        .map_err(|_| "The keychain did not answer in time: it may be locked, or asking someone at this Mac to allow it.".to_owned())?
}

/// The key kept for a service, if one is; or why the keychain or the file
/// did not say. Slow where macOS asks the person: never on the window's thread.
pub fn read(id: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        let id = id.to_owned();
        return within(move || desktop::keychain::read(SERVICE, &id)).map(|found| found.and_then(|bytes| String::from_utf8(bytes).ok()).filter(|key| clean(key).is_some()));
    }
    in_file(id)
}

/// The key kept for a service, if one is.
pub fn get(id: &str) -> Option<String> {
    read(id).ok().flatten()
}

/// The account the person's own server's key is kept under, with the
/// address it was given for, as one item: `ADDRESS KEY`. The key goes to
/// that address alone; both are kept, or neither.
const SERVER: &str = "server";

/// An address as the item keeps it: no space, nothing unprintable. Its own
/// check, not a key's: an address may hold `=`, as a query does.
fn address_of(address: &str) -> Result<String, String> {
    let at = address.trim().trim_end_matches('/');
    let fine = !at.is_empty() && at.len() <= 2048 && !at.chars().any(|c| c.is_whitespace() || c.is_control());
    if fine { Ok(at.to_owned()) } else { Err("That address has spaces or nothing in it.".into()) }
}

/// The item for a key given for an address.
fn binding(address: &str, key: &str) -> Result<String, String> {
    let at = address_of(address)?;
    let key = clean(key).ok_or("That is not a key: it has spaces or nothing in it.")?;
    Ok(format!("{at} {key}"))
}

/// The key of an item, where it was given for `address`.
fn bound(item: &str, address: &str) -> Option<String> {
    let (at, key) = item.trim().split_once(' ')?;
    (Ok(at.to_owned()) == address_of(address) && clean(key).is_some()).then(|| key.to_owned())
}

/// The key of the person's own server, where it was given for `address`:
/// none where the address in the settings is not the one it was given for.
pub fn server_key(address: &str) -> Option<String> {
    bound(&read_raw(SERVER).ok().flatten()?, address)
}

/// The own server's item as kept, if one is: slow on a Mac.
pub fn server_item() -> Result<Option<String>, String> {
    read_raw(SERVER)
}

/// Keeps the key of the person's own server, for `address` alone: one
/// item, checked whole before anything is kept.
pub fn set_server(address: &str, key: &str) -> Result<(), String> {
    let item = binding(address, key)?;
    write_raw(SERVER, &item)
}

/// Forgets the key of the person's own server.
pub fn remove_server() -> Result<(), String> {
    remove(SERVER)
}

/// What is kept for an account, unread as a key.
fn read_raw(id: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        let id = id.to_owned();
        return within(move || desktop::keychain::read(SERVICE, &id)).map(|found| found.and_then(|bytes| String::from_utf8(bytes).ok()));
    }
    in_file(id)
}

/// Keeps a value for an account, checked by its caller.
fn write_raw(id: &str, value: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        return desktop::keychain::write(SERVICE, id, &format!("{SERVICE}: {id}"), value.as_bytes());
    }
    keep_in_file(id, Some(value))
}

/// Whether a key is kept for a service.
pub fn has(id: &str) -> bool {
    get(id).is_some()
}

/// Keeps a key for a service, in place of one kept before.
pub fn set(id: &str, key: &str) -> Result<(), String> {
    let key = clean(key).ok_or("That is not a key: it has spaces or nothing in it.")?;
    #[cfg(target_os = "macos")]
    if in_keychain() {
        return desktop::keychain::write(SERVICE, id, &format!("{SERVICE}: {id}"), key.as_bytes());
    }
    keep_in_file(id, Some(key))
}

/// Forgets the key of a service.
pub fn remove(id: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        return desktop::keychain::delete(SERVICE, id);
    }
    keep_in_file(id, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_servers_key_goes_to_the_address_it_was_given_for_alone() {
        let item = binding("http://h:8000/v1?token=x/", "sk-1").unwrap();
        assert_eq!(item, "http://h:8000/v1?token=x sk-1");
        assert_eq!(bound(&item, "http://h:8000/v1?token=x").as_deref(), Some("sk-1"));
        assert_eq!(bound(&item, " http://h:8000/v1?token=x/ ").as_deref(), Some("sk-1"));
        for other in ["http://h:8001/v1?token=x", "http://evil/v1", "", "http://h:8000/v1"] {
            assert_eq!(bound(&item, other), None, "{other}");
        }
        // Nothing half kept: a bad key or a bad address makes no item.
        assert!(binding("http://h/v1", "sk 1").is_err() && binding("http://h/v1", "").is_err());
        assert!(binding("http://h /v1", "sk-1").is_err() && binding("", "sk-1").is_err());
        // A file line holds an address with `=` whole.
        let line = format!("server = {item}");
        let (id, value) = line.split_once('=').map(|(a, b)| (a.trim(), b.trim())).unwrap();
        assert_eq!((id, bound(value, "http://h:8000/v1?token=x").as_deref()), ("server", Some("sk-1")));
    }

    /// A line that is no text costs no other one its key.
    #[test]
    fn a_key_that_is_given_or_taken_back_changes_its_own_line_alone() {
        crate::alone::alone(|dir| {
            let file = dir.join("voice-keys");
            let held = || std::fs::read(&file).unwrap();
            remove("openai").unwrap();
            assert!(!file.exists());
            set("openai", "sk-1").unwrap();
            assert!(held().starts_with(b"# Keys for") && held().ends_with(b"openai = sk-1\n"));
            let odd = b"# mine\nopenai = sk-1\nother = \xff\ngroq = gk-1";
            std::fs::write(&file, odd).unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            set("groq", "gk-2").unwrap();
            assert_eq!(held(), b"# mine\nopenai = sk-1\nother = \xff\ngroq = gk-2\n");
            assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
            set_server("http://h:8000/v1?token=x", "sk-2").unwrap();
            assert_eq!((get("openai").as_deref(), server_key("http://h:8000/v1?token=x").as_deref()), (Some("sk-1"), Some("sk-2")));
            remove("openai").unwrap();
            remove_server().unwrap();
            assert_eq!(held(), b"# mine\nother = \xff\ngroq = gk-2\n");
            // One that cannot be read holds keys, and is not written over.
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
            assert_eq!(read("groq"), Err("Cannot read ~/voice-keys: Permission denied.".into()));
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(get("groq").as_deref(), Some("gk-2"));
        });
    }

    #[test]
    fn of_keys_that_are_given_at_once_each_is_kept() {
        crate::alone::alone(|_| {
            let all: Vec<String> = (0..8).map(|n| format!("service-{n}")).collect();
            std::thread::scope(|scope| all.iter().for_each(|id| drop(scope.spawn(move || set(id, &format!("key-of-{id}")).unwrap()))));
            assert!(all.iter().all(|id| get(id) == Some(format!("key-of-{id}"))));
        });
    }

    #[test]
    fn giving_a_key_costs_no_other_one_wherever_it_ends() {
        crate::alone::at_every_step(
            |dir| std::fs::write(dir.join("voice-keys"), "openai = sk-1\ngroq = gk-1\n").unwrap(),
            |_| drop(set("groq", "gk-2")),
            |_, how| {
                assert_eq!(get("openai").as_deref(), Some("sk-1"), "{how}");
                assert!(["gk-1", "gk-2"].contains(&get("groq").unwrap().as_str()), "{how}");
                set("groq", "gk-3").unwrap();
                assert_eq!((get("openai").as_deref(), get("groq").as_deref()), (Some("sk-1"), Some("gk-3")), "{how}");
            },
        );
    }
}
