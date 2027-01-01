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
        let text = read(&place)?.unwrap_or_default();
        // An editor may have put its mark before it.
        if let Some(secret) = secret(text.trim_start_matches('\u{feff}').trim()) {
            return Ok(secret);
        }
        if !text.trim().is_empty() {
            let free = |n: &u32| fs::symlink_metadata(self.aside(*n)).is_err_and(|why| why.kind() == io::ErrorKind::NotFound);
            let aside = self.aside((1..1000).find(free).ok_or(io::ErrorKind::AlreadyExists)?);
            fs::rename(&place, &aside)?;
            let (place, aside) = (place.display(), aside.display());
            eprintln!("moonship-link: {place} held no key. It is {aside} now, and phones and computers have to be connected anew.");
        }
        let secret = SecretKey::generate();
        self.put("key", &hex(&secret.to_bytes()))?;
        Ok(secret)
    }

    fn aside(&self, n: u32) -> PathBuf {
        self.folder.join(format!("key.aside-{n}"))
    }

    /// Writes a file of one line: whole on the disk before it counts. Without
    /// its key every phone would have to be connected anew, and without its
    /// port nobody who is away would find this computer.
    fn put(&self, name: &str, line: &str) -> io::Result<()> {
        let new = self.folder.join(format!("{name}.new"));
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new)?;
        writeln!(file, "{line}")?;
        file.sync_all()?;
        fs::rename(new, self.folder.join(name))?;
        File::open(&self.folder)?.sync_all()
    }

    /// The port that this computer was found on last, where everybody looks
    /// for it: none where it was on none yet.
    pub fn port(&self) -> io::Result<Option<u16>> {
        Ok(read(&self.folder.join("port"))?.and_then(|port| port.trim().parse().ok()).filter(|port| *port != 0))
    }

    pub fn keep_port(&self, port: u16) {
        if let Err(why) = self.put("port", &port.to_string()) {
            eprintln!("moonship-link: its port could not be written down: {why}");
        }
    }

    /// What a person set. None where that does not read: then it is not known
    /// what they set.
    pub fn plan(&self) -> Option<Plan> {
        let said: Value = match read(&self.folder.join("settings.json")) {
            Ok(None) => Value::Object(serde_json::Map::new()),
            Ok(Some(text)) => serde_json::from_str(&text).ok().filter(Value::is_object)?,
            Err(_) => return None,
        };
        let is = |key: &str| said.get(key).and_then(Value::as_bool);
        let port = said.get("port").and_then(Value::as_u64).and_then(|port| port.try_into().ok());
        let relay = said.get("relay").and_then(Value::as_str).filter(|url| !url.is_empty());
        Some(Plan {
            port: port.unwrap_or(PORT),
            relay: relay.and_then(|url| url.parse().ok()),
            mapper: is("mapper") != Some(false),
            alone: is("alone") == Some(true),
        })
    }
}

/// What a file holds: none only where there is no such file.
fn read(file: &Path) -> io::Result<Option<String>> {
    match fs::read(file) {
        Ok(held) => Ok(Some(String::from_utf8_lossy(&held).into_owned())),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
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
        assert_eq!(home.plan(), Some(Plan { port: PORT, relay: None, mapper: true, alone: false }));
        fs::write(folder.join("settings.json"), r#"{"port": 5, "relay": "https://relay.example", "mapper": false}"#).unwrap();
        assert!(home.plan().is_some_and(|plan| plan.port == 5 && plan.relay.is_some() && !plan.mapper));
        for broken in [&b""[..], b"{\"mapper\": fal", b"[]"] {
            fs::write(folder.join("settings.json"), broken).unwrap();
            assert_eq!(home.plan(), None, "{broken:?}");
        }
        assert_eq!(home.port().unwrap(), None);
        home.keep_port(47762);
        assert_eq!(home.port().unwrap(), Some(47762));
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

    #[test]
    fn a_key_that_is_there_is_never_lost() {
        let folder = std::env::temp_dir().join(format!("moonship-link-key-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir(&folder).unwrap();
        let home = Home::take(&folder, "0.61.0").unwrap().unwrap();
        let (place, digits) = (folder.join("key"), "17".repeat(32));
        // As an editor leaves it, with a mark before it or an end as on
        // Windows.
        for text in [format!("\u{feff}{digits}\n"), format!("{digits}\r\n"), digits.clone()] {
            fs::write(&place, &text).unwrap();
            assert_eq!(hex(&home.secret().unwrap().to_bytes()), digits);
            assert_eq!(fs::read_to_string(&place).unwrap(), text);
        }
        // One that is none is kept beside the new one, each of them.
        for (n, text) in [(1, &digits[1..]), (2, "\0\0\0")] {
            fs::write(&place, text).unwrap();
            let new = home.secret().unwrap();
            assert_eq!(home.secret().unwrap().to_bytes(), new.to_bytes());
            assert_eq!(fs::read_to_string(folder.join(format!("key.aside-{n}"))).unwrap(), text);
        }
        // Nothing at all is none yet.
        fs::write(&place, "").unwrap();
        home.secret().unwrap();
        assert!(!folder.join("key.aside-3").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}
