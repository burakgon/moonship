//! The cookies of Chrome and the browsers made of Chromium, as T3 Code's
//! `ChromiumCookies.ts` and Orca's `browser-cookie-decryption.ts` read
//! them: a SQLite table whose values are sealed with AES-128-CBC under a
//! key made from a password the keychain keeps.
use super::crypto::{decrypt_cbc, pbkdf2_sha1};
use super::sqlite::{Database, Value};
use super::{Cookie, Failure, SameSite, snapshot};
use std::path::{Path, PathBuf};

/// Microseconds from 1601 to 1970, as Chromium counts its times.
const WINDOWS_EPOCH: i64 = 11_644_473_600;

/// The profiles of a Chromium browser with a cookie database: those its
/// `Local State` names, or the folders that have one.
pub fn profiles(root: &Path) -> Vec<(String, PathBuf)> {
    let database = |folder: &str| -> Option<PathBuf> {
        // Profile folder names come from a file anyone may write.
        if folder.is_empty() || folder.contains(['/', '\\']) || folder == "." || folder == ".." {
            return None;
        }
        ["Network/Cookies", "Cookies"].into_iter().map(|file| root.join(folder).join(file)).find(|path| path.is_file())
    };
    let mut found = Vec::new();
    let state = std::fs::read_to_string(root.join("Local State")).unwrap_or_default();
    if let Some(state) = crate::json::parse(&state).or_else(|| crate::json::parse_lenient(&state))
        && let Some(crate::json::Kind::Object(profiles)) = state.get("profile").and_then(|p| p.get("info_cache")).map(|cache| &cache.kind)
    {
        for member in profiles {
            let name = member.value.get("name").and_then(crate::json::Value::as_str).map(str::trim).filter(|name| !name.is_empty());
            if let Some(file) = database(&member.name) {
                found.push((name.unwrap_or(&member.name).to_owned(), file));
            }
        }
    }
    if found.is_empty() {
        let mut folders: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
        folders.sort();
        found.extend(folders.into_iter().filter_map(|folder| database(&folder).map(|file| (folder, file))));
    }
    // The first profile first, as the browser opens it.
    found.sort_by_key(|(_, file)| !file.components().any(|part| part.as_os_str() == "Default"));
    found
}

/// Whether the browser of `root` runs now: its `SingletonLock` names a
/// process of this computer that is alive.
pub fn running(root: &Path) -> bool {
    let Ok(target) = std::fs::read_link(root.join("SingletonLock")) else { return false };
    let target = target.to_string_lossy().into_owned();
    let Some((_, pid)) = target.rsplit_once('-') else { return false };
    let Ok(pid) = pid.parse::<i32>() else { return false };
    // A signal of none only asks whether the process is there.
    pid > 0 && crate::sys::signal_process(pid, 0).is_ok()
}

struct Columns {
    host: usize,
    name: usize,
    value: usize,
    sealed: Option<usize>,
    path: usize,
    expires: usize,
    secure: usize,
    http_only: usize,
    has_expires: Option<usize>,
    persistent: Option<usize>,
    same_site: Option<usize>,
    partition: Option<usize>,
}

fn open(file: &Path) -> Result<(Database, super::sqlite::Table, Columns, i64), Failure> {
    let (bytes, log) = snapshot(file)?;
    let db = Database::read(bytes, log.as_deref()).map_err(Failure::Unreadable)?;
    let version = match db.table("meta") {
        Ok(meta) => {
            let mut version = 0;
            let _ = db.rows(&meta, &mut |row| {
                if row.first().map(Value::text) == Some("version") {
                    version = row.get(1).map_or(0, Value::int);
                }
            });
            version
        }
        Err(_) => 0,
    };
    let table = db.table("cookies").map_err(Failure::Unreadable)?;
    let one = |names: &[&str]| names.iter().find_map(|name| table.column(name));
    let need = |names: &[&str]| one(names).ok_or_else(|| Failure::Unreadable(format!("its cookies have no {}", names[0])));
    let columns = Columns {
        host: need(&["host_key"])?,
        name: need(&["name"])?,
        value: need(&["value"])?,
        sealed: one(&["encrypted_value"]),
        path: need(&["path"])?,
        expires: need(&["expires_utc"])?,
        secure: need(&["is_secure", "secure"])?,
        http_only: need(&["is_httponly", "httponly"])?,
        has_expires: one(&["has_expires"]),
        persistent: one(&["is_persistent", "persistent"]),
        same_site: one(&["samesite", "firstpartyonly"]),
        partition: one(&["top_frame_site_key"]),
    };
    Ok((db, table, columns, version))
}

/// The hosts of the database's cookies, one for each cookie, read without
/// any key: cookies of a partition, kept for one site inside another, are
/// left out as they are when read.
pub fn hosts(file: &Path) -> Result<Vec<String>, Failure> {
    let (db, table, c, _) = open(file)?;
    let mut hosts = Vec::new();
    db.rows(&table, &mut |row| {
        if c.partition.is_none_or(|at| row[at].text().is_empty()) {
            hosts.push(row[c.host].text().to_owned());
        }
    })
    .map_err(Failure::Unreadable)?;
    Ok(hosts)
}

/// The keys a password makes: macOS derives with 1003 rounds, Linux with
/// one, and Linux seals `v10` values with "peanuts" whatever its keyring
/// holds.
struct Keys {
    v10: Option<[u8; 16]>,
    v11: Option<[u8; 16]>,
    empty: Option<[u8; 16]>,
}

fn derive(password: &[u8], rounds: u32) -> [u8; 16] {
    let mut key = [0u8; 16];
    pbkdf2_sha1(password, b"saltysalt", rounds, &mut key);
    key
}

impl Keys {
    fn of(password: Option<&[u8]>) -> Keys {
        if cfg!(target_os = "macos") {
            Keys { v10: password.map(|p| derive(p, 1003)), v11: None, empty: None }
        } else {
            Keys { v10: Some(derive(b"peanuts", 1)), v11: password.map(|p| derive(p, 1)), empty: Some(derive(b"", 1)) }
        }
    }
}

/// The value of a sealed cookie, or none where no key opens it. Since
/// version 24 a value begins with the SHA-256 of its host, which shows
/// the right key was used.
fn open_value(sealed: &[u8], host: &str, keys: &Keys, version: i64) -> Option<String> {
    let iv = [b' '; 16];
    let (prefix, body) = (sealed.get(..3)?, sealed.get(3..)?);
    let candidates = match prefix {
        b"v10" => [keys.v10, keys.empty],
        b"v11" => [keys.v11, keys.empty],
        _ => return None,
    };
    for key in candidates.into_iter().flatten() {
        let Some(mut plain) = decrypt_cbc(&key, &iv, body) else { continue };
        if version >= 24 {
            if plain.len() < 32 || plain[..32] != crate::sys::sha256(host.as_bytes()) {
                continue;
            }
            plain.drain(..32);
        }
        if let Ok(text) = String::from_utf8(plain) {
            return Some(text);
        }
    }
    None
}

/// The cookies of the hosts `wanted` takes, opened with the key of
/// `password`, and the hosts of those no key opened.
pub fn read(file: &Path, wanted: &dyn Fn(&str) -> bool, password: Option<&[u8]>) -> Result<(Vec<Cookie>, Vec<String>), Failure> {
    let (db, table, c, version) = open(file)?;
    let keys = Keys::of(password);
    let mut cookies = Vec::new();
    let mut closed = Vec::new();
    let mut sealed_count = 0;
    db.rows(&table, &mut |row| {
        let host = row[c.host].text();
        if !wanted(host) || c.partition.is_some_and(|at| !row[at].text().is_empty()) {
            return;
        }
        let sealed = c.sealed.map(|at| row[at].bytes()).filter(|bytes| !bytes.is_empty());
        let value = match sealed {
            Some(sealed) => {
                sealed_count += 1;
                match open_value(sealed, host, &keys, version) {
                    Some(value) => value,
                    None => {
                        closed.push(host.to_owned());
                        return;
                    }
                }
            }
            None => row[c.value].text().to_owned(),
        };
        let flag = |at: Option<usize>, otherwise: bool| at.map_or(otherwise, |at| row[at].int() != 0);
        let expires_utc = row[c.expires].int();
        let lasting = flag(c.has_expires, true) && flag(c.persistent, true) && expires_utc > 0;
        cookies.push(Cookie {
            host: host.to_owned(),
            name: row[c.name].text().to_owned(),
            value,
            path: row[c.path].text().to_owned(),
            expires: lasting.then(|| expires_utc / 1_000_000 - WINDOWS_EPOCH),
            secure: row[c.secure].int() != 0,
            http_only: row[c.http_only].int() != 0,
            same_site: c.same_site.map_or(SameSite::Unspecified, |at| match row[at] {
                Value::Null => SameSite::Unspecified,
                ref value => SameSite::numbered(value.int()),
            }),
        });
    })
    .map_err(Failure::Unreadable)?;
    // Not one opened: the key is not this browser's.
    if sealed_count > 0 && closed.len() == sealed_count {
        return Err(if password.is_none() && cfg!(target_os = "macos") { Failure::KeychainMissing } else { Failure::WrongKey });
    }
    Ok((cookies, closed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cookies::crypto::encrypt_cbc;

    #[test]
    fn values_open_with_their_key_and_only_with_it() {
        let password = b"pw";
        let keys = Keys::of(Some(password));
        let host = ".example.com";
        let key = if cfg!(target_os = "macos") { derive(password, 1003) } else { derive(b"peanuts", 1) };
        let mut plain = crate::sys::sha256(host.as_bytes()).to_vec();
        plain.extend_from_slice(b"session-1");
        let mut sealed = b"v10".to_vec();
        sealed.extend(encrypt_cbc(&key, &[b' '; 16], &plain));
        assert_eq!(open_value(&sealed, host, &keys, 24).as_deref(), Some("session-1"));
        // Another host's prefix shows the value is not this cookie's.
        assert_eq!(open_value(&sealed, ".other.com", &keys, 24), None);
        assert_eq!(open_value(&sealed[..10], host, &keys, 24), None);
        assert_eq!(open_value(b"v99abc", host, &keys, 24), None);
        let mut old = b"v10".to_vec();
        old.extend(encrypt_cbc(&key, &[b' '; 16], b"older"));
        assert_eq!(open_value(&old, host, &keys, 20).as_deref(), Some("older"));
    }
}
