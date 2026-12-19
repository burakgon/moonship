//! The keys a person gives for services that hear: in the login keychain
//! on a Mac, in a file only its owner may read on Linux, as the owner's
//! desktop app keeps them (README, "Privacy"). A key is never written to
//! the settings file, never sent to a phone, and never shown again once
//! kept: what is told of it is whether there is one.
//!
//! Where `MOONSHIP_SETTINGS` names a settings file, as tests and labs do,
//! the keys are kept in a file beside it on every computer, and the
//! keychain is never asked.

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

/// The keys of the file, each `provider = key` on a line.
fn read_file() -> Vec<(String, String)> {
    let Some(path) = file() else { return Vec::new() };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(|line| line.split_once('=')).map(|(id, key)| (id.trim().to_owned(), key.trim().to_owned())).filter(|(id, key)| !id.is_empty() && !key.is_empty()).collect()
}

/// Writes the file whole, readable by its owner alone, through a file of
/// its own made so from the start, then moved into place.
fn write_file(keys: &[(String, String)]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = file().ok_or("no settings folder")?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let next = path.with_file_name(format!(".voice-keys.{}", std::process::id()));
    let mut text = String::from("# Keys for the services that hear what you say. Kept for you alone.\n");
    for (id, key) in keys {
        text.push_str(&format!("{id} = {key}\n"));
    }
    let mut out = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&next).map_err(|e| e.to_string())?;
    out.write_all(text.as_bytes()).and_then(|()| out.sync_all()).map_err(|e| e.to_string())?;
    std::fs::rename(&next, &path).map_err(|e| e.to_string())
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
/// unlock the keychain, nothing waits on them (as `secrets.rs` does).
#[cfg(target_os = "macos")]
fn within<T: Send + 'static>(ask: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("voice-key".into()).spawn(move || drop(tell.send(ask()))).map_err(|_| "The keychain could not be asked.".to_owned())?;
    told.recv_timeout(std::time::Duration::from_secs(2))
        .map_err(|_| "The keychain did not answer in time: it may be locked, or asking someone at this Mac to allow it.".to_owned())?
}

/// The key kept for a service, if one is; or why the keychain did not
/// say. Slow where macOS asks the person: never on the window's thread.
pub fn read(id: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        let id = id.to_owned();
        return within(move || desktop::keychain::read(SERVICE, &id)).map(|found| found.and_then(|bytes| String::from_utf8(bytes).ok()).filter(|key| clean(key).is_some()));
    }
    Ok(read_file().into_iter().find(|(of, _)| of == id).map(|(_, key)| key))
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
    Ok(read_file().into_iter().find(|(of, _)| of == id).map(|(_, value)| value))
}

/// Keeps a value for an account, checked by its caller.
fn write_raw(id: &str, value: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        return desktop::keychain::write(SERVICE, id, &format!("{SERVICE}: {id}"), value.as_bytes());
    }
    let mut keys: Vec<(String, String)> = read_file().into_iter().filter(|(of, _)| of != id).collect();
    keys.push((id.to_owned(), value.to_owned()));
    write_file(&keys)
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
    let mut keys: Vec<(String, String)> = read_file().into_iter().filter(|(of, _)| of != id).collect();
    keys.push((id.to_owned(), key.to_owned()));
    write_file(&keys)
}

/// Forgets the key of a service.
pub fn remove(id: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        return desktop::keychain::delete(SERVICE, id);
    }
    let keys: Vec<(String, String)> = read_file().into_iter().filter(|(of, _)| of != id).collect();
    write_file(&keys)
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
}
