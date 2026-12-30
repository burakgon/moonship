//! What the helper keeps beside Moonship's settings: this computer's key, and
//! how it is to be found. One helper at a time has them: two endpoints with
//! one key would take each other's connections.

use moonship_link::way::PORT;
use moonship_link::{RelayUrl, SecretKey};
use serde_json::Value;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Home {
    folder: PathBuf,
    lock: File,
}

/// What a person may set of it. Whoever writes it is Moonship.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub port: u16,
    pub relay: Option<RelayUrl>,
    pub mapper: bool,
    pub alone: bool,
}

impl Home {
    /// Takes them, or none where another helper has them.
    pub fn take(folder: &Path, version: &str) -> io::Result<Option<Self>> {
        let open = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(folder.join("lock"));
        let mut lock = open?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(fs::TryLockError::Error(why)) => return Err(why),
        }
        lock.set_len(0)?;
        writeln!(lock, "{version} {}", std::process::id())?;
        Ok(Some(Self { folder: folder.to_owned(), lock }))
    }

    /// Whether the lock is still the file that others look at: the folder may
    /// have been removed, or put in the place of another one.
    pub fn is_ours(&self) -> bool {
        let place = fs::metadata(self.folder.join("lock")).map(|now| (now.dev(), now.ino()));
        place.ok() == self.lock.metadata().map(|held| (held.dev(), held.ino())).ok()
    }

    /// This computer's key, made where there is none yet.
    pub fn secret(&self) -> io::Result<SecretKey> {
        let place = self.folder.join("key");
        match fs::read_to_string(&place) {
            Ok(text) => {
                if let Some(secret) = secret(text.trim()) {
                    return Ok(secret);
                }
            }
            Err(why) if why.kind() == io::ErrorKind::NotFound => {}
            Err(why) => return Err(why),
        }
        let secret = SecretKey::generate();
        let new = self.folder.join("key.new");
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        writeln!(file, "{}", hex(&secret.to_bytes()))?;
        // Whole on the disk before it counts: without it every phone would
        // have to be connected anew.
        file.sync_all()?;
        fs::rename(new, place)?;
        File::open(&self.folder)?.sync_all()?;
        Ok(secret)
    }

    pub fn plan(&self) -> Plan {
        let said = fs::read(self.folder.join("settings.json")).ok();
        let said: Value = said.and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        let is = |key: &str| said.get(key).and_then(Value::as_bool);
        let port = said.get("port").and_then(Value::as_u64).and_then(|port| port.try_into().ok());
        let relay = said.get("relay").and_then(Value::as_str).filter(|url| !url.is_empty());
        Plan {
            port: port.unwrap_or(PORT),
            relay: relay.and_then(|url| url.parse().ok()),
            mapper: is("mapper") != Some(false),
            alone: is("alone") == Some(true),
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.chars().map(|digit| digit.to_digit(16).map(|digit| digit as u8)).collect::<Option<_>>()?;
    digits.len().is_multiple_of(2).then(|| digits.chunks(2).map(|both| both[0] << 4 | both[1]).collect())
}

fn secret(text: &str) -> Option<SecretKey> {
    Some(SecretKey::from_bytes(&<[u8; 32]>::try_from(unhex(text)?).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_stays_and_one_helper_alone_has_it() {
        let folder = std::env::temp_dir().join(format!("moonship-link-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).unwrap();
        let home = Home::take(&folder, "0.58.0").unwrap().unwrap();
        assert!(Home::take(&folder, "0.58.0").unwrap().is_none(), "another one took it, too");
        let key = home.secret().unwrap();
        assert_eq!(home.secret().unwrap().to_bytes(), key.to_bytes());
        assert_eq!(fs::metadata(folder.join("key")).unwrap().mode() & 0o777, 0o600);
        assert_eq!(home.plan(), Plan { port: PORT, relay: None, mapper: true, alone: false });
        fs::write(folder.join("settings.json"), r#"{"port": 5, "relay": "https://relay.example", "mapper": false}"#).unwrap();
        assert_eq!(home.plan().port, 5);
        assert!(home.plan().relay.is_some() && !home.plan().mapper);
        assert!(home.is_ours());
        fs::remove_file(folder.join("lock")).unwrap();
        assert!(!home.is_ours());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn hexadecimal_digits_are_read_as_they_were_written() {
        assert_eq!(unhex(&hex(&[0, 9, 0xaf, 0xff])), Some(vec![0, 9, 0xaf, 0xff]));
        assert_eq!((unhex("0"), unhex("0g"), unhex("")), (None, None, Some(vec![])));
    }
}
