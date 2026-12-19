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

/// The key kept for a service, if one is; or why the keychain did not
/// say. Slow where macOS asks the person: never on the window's thread.
pub fn read(id: &str) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    if in_keychain() {
        return desktop::keychain::read(SERVICE, id).map(|found| found.and_then(|bytes| String::from_utf8(bytes).ok()).filter(|key| clean(key).is_some()));
    }
    Ok(read_file().into_iter().find(|(of, _)| of == id).map(|(_, key)| key))
}

/// The key kept for a service, if one is.
pub fn get(id: &str) -> Option<String> {
    read(id).ok().flatten()
}

/// The account the person's own server's key is kept under, and the one
/// its address is kept under: the key goes to that address alone.
const SERVER: &str = "server";
const SERVER_AT: &str = "server-address";

/// The key of the person's own server, where it was given for `address`:
/// none where the address in the settings is not the one it was given for.
pub fn server_key(address: &str) -> Option<String> {
    let at = get(SERVER_AT)?;
    if at != address.trim_end_matches('/') {
        return None;
    }
    get(SERVER)
}

/// Keeps the key of the person's own server, for `address` alone.
pub fn set_server(address: &str, key: &str) -> Result<(), String> {
    set(SERVER, key)?;
    set(SERVER_AT, address.trim_end_matches('/'))
}

/// Forgets the key of the person's own server, and where it was for.
pub fn remove_server() -> Result<(), String> {
    remove(SERVER)?;
    remove(SERVER_AT)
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
