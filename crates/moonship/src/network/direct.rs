//! The phones that may connect with this Mac through Moonship Direct, as
//! Direct keeps them, and taking one's access back. Who each of them is
//! stands beside it (`records`), by the hash of its certificate.
//!
//! Direct (the Swift listener in the desktop process, `mobile/Host`) keeps
//! each paired phone as the SHA-256 of its certificate and the time its
//! access ends, in `members.json` of its folder, and takes `changes.lock`
//! while it changes that file. Its listener reads the file again for every
//! connection it accepts (`HostStore.allowed`) and once a second closes the
//! connections of a phone no longer in it (`LinkListener.revalidate`): so a
//! phone this file no longer holds is refused at once. This module reads and
//! writes the file as Direct does, with the same checks of who owns it.

use crate::road::distrust;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A phone that may connect, as Direct keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paired {
    /// The SHA-256 of its certificate, 32 bytes.
    pub pin: Vec<u8>,
    /// When its access ends, in seconds since 1970.
    pub expires: i64,
}

/// How long a phone's access lasts, in seconds (`HostStore.grant`).
const LASTS: i64 = 90 * 86_400;

impl Paired {
    /// Its pin in hexadecimal digits, as `records::Record::pins` has it.
    pub fn hex(&self) -> String {
        super::me::hex(&self.pin)
    }

    /// When it was connected, in seconds since 1970.
    pub fn since(&self) -> u64 {
        u64::try_from(self.expires - LASTS).unwrap_or(0)
    }
}

/// Never through a link, as Direct opens its lock.
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x100;
#[cfg(not(target_os = "macos"))]
const O_NOFOLLOW: i32 = 0o400_000;

/// The largest file Direct reads.
const MOST: u64 = 64 << 10;

/// For tests only: another folder than this account's.
const FOLDER: &str = "MOONSHIP_TEST_DIRECT";

/// Direct's folder: `~/Library/Application Support/Moonship/Direct`.
pub fn folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os(FOLDER) {
        return Some(folder.into());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute())?;
    Some(home.join("Library/Application Support/Moonship/Direct"))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The folder as Direct trusts it: a folder of this user's that no one else
/// can have put anything into. Direct closes one that others could look into.
fn trusted(folder: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(folder).map_err(|e| e.to_string())?;
    if !meta.is_dir() || distrust(&meta).is_some() {
        return Err("Moonship Direct's folder is not this account's alone".into());
    }
    Ok(())
}

/// The phones that may connect now: none where Direct never paired one.
/// A file that is not as Direct writes it is an error, never an empty
/// list read as "no phone".
pub fn paired(folder: &Path) -> Result<Vec<Paired>, String> {
    let file = folder.join("members.json");
    match fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    trusted(folder)?;
    let text = read(&file)?;
    let now = now();
    Ok(parse(&text).ok_or("Moonship Direct's list of phones could not be read")?.into_iter().filter(|phone| phone.expires > now).collect())
}

/// Reads the file as Direct does: this user's, no one else's to write, a
/// plain file, small.
fn read(file: &Path) -> Result<String, String> {
    let opened = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(file).map_err(|e| e.to_string())?;
    let meta = opened.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MOST || distrust(&meta).is_some() {
        return Err("Moonship Direct's list of phones is not this account's alone".into());
    }
    let mut text = String::new();
    (&opened).take(MOST + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}

/// `[{"pin":"<base64>","expires":<seconds>}, …]`, as Swift's JSONEncoder
/// writes `[HostStore.Member]`.
fn parse(text: &str) -> Option<Vec<Paired>> {
    let value = crate::json::parse(text)?;
    let crate::json::Kind::Array(items) = &value.kind else { return None };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let pin = item.get("pin")?.as_str()?;
        let pin = crate::resume::base64(pin.as_bytes())?;
        let expires = item.get("expires")?;
        if !matches!(expires.kind, crate::json::Kind::Number) {
            return None;
        }
        let expires: i64 = text.get(expires.start..expires.end)?.parse().ok()?;
        if pin.len() != 32 {
            return None;
        }
        out.push(Paired { pin, expires });
    }
    Some(out)
}

fn written(phones: &[Paired]) -> String {
    let items: Vec<String> = phones.iter().map(|phone| format!("{{\"pin\":\"{}\",\"expires\":{}}}", crate::hearing::base64(&phone.pin), phone.expires)).collect();
    format!("[{}]", items.join(","))
}

/// Takes `changes.lock` as Direct does, waiting a few seconds at most.
fn lock(folder: &Path) -> Result<File, String> {
    let file = OpenOptions::new().read(true).write(true).create(true).mode(0o600).custom_flags(O_NOFOLLOW).open(folder.join("changes.lock")).map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        if crate::sys::try_lock(&file).map_err(|e| e.to_string())? {
            return Ok(file);
        }
        if Instant::now() >= until {
            return Err("Moonship Direct is changing its list of phones: try again".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Takes back the access of the phone whose pin this is: Direct refuses
/// its next connection and ends those it has within a second. Phones whose
/// access ran out leave the file too, as Direct's own revoke does.
pub fn revoke(folder: &Path, pin: &[u8]) -> Result<(), String> {
    trusted(folder)?;
    let _held = lock(folder)?;
    let file = folder.join("members.json");
    let now = now();
    let text = read(&file)?;
    let phones = parse(&text).ok_or("Moonship Direct's list of phones could not be read")?;
    let kept: Vec<Paired> = phones.into_iter().filter(|phone| phone.expires > now && phone.pin != pin).collect();
    crate::road::put(&file, written(&kept).as_bytes()).map_err(|e| crate::store::words(&e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ms-phones-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    fn put(dir: &Path, text: &str) {
        let file = dir.join("members.json");
        fs::write(&file, text).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    }

    /// The security kind: a revoked phone leaves the file Direct asks for
    /// every connection, at once, and no other phone loses its access.
    /// The file is written as Swift's JSONEncoder writes it, with its `\/`.
    #[test]
    fn a_revoked_phone_is_no_longer_paired_and_the_others_stay() {
        let dir = folder("revoke");
        let later = now() + 86_400;
        let a = vec![0xAB; 32];
        let mut b = vec![0x0F; 32];
        b[0] = 0xFF;
        let encoded = |pin: &[u8]| crate::hearing::base64(pin).replace('/', "\\/");
        put(&dir, &format!("[{{\"pin\":\"{}\",\"expires\":{later}}},{{\"expires\":{later},\"pin\":\"{}\"}},{{\"pin\":\"{}\",\"expires\":10}}]", encoded(&a), encoded(&b), encoded(&[1; 32])));
        let before = paired(&dir).unwrap();
        assert_eq!(before.iter().map(|p| p.pin.clone()).collect::<Vec<_>>(), vec![a.clone(), b.clone()], "the one whose access ran out is not listed");
        revoke(&dir, &a).unwrap();
        let after = paired(&dir).unwrap();
        assert_eq!(after, vec![Paired { pin: b.clone(), expires: later }]);
        let meta = fs::metadata(dir.join("members.json")).unwrap();
        assert_eq!(meta.mode() & 0o777, 0o600, "others may read who comes in");
        assert!(fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with('.')));
        // Revoking it twice, or a phone never paired, changes nothing else.
        revoke(&dir, &a).unwrap();
        revoke(&dir, &[7; 32]).unwrap();
        assert_eq!(paired(&dir).unwrap(), after);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_phone_is_out_or_in_wherever_taking_it_out_ends_and_the_others_stay() {
        let phone = |n: u8| Paired { pin: vec![n; 32], expires: 4_000_000_000 };
        crate::alone::at_every_step(
            |dir| put(dir, &written(&[phone(1), phone(2)])),
            |dir| drop(revoke(dir, &[1; 32])),
            |dir, how| {
                let left = paired(dir).unwrap();
                assert!(left == [phone(1), phone(2)] || left == [phone(2)], "{how}: {left:?}");
                revoke(dir, &[1; 32]).unwrap();
                assert_eq!(paired(dir).unwrap(), [phone(2)], "{how}");
            },
        );
    }

    /// A list that is not Direct's is an error, never "no phone paired",
    /// and nothing is written over it.
    #[test]
    fn a_list_others_could_write_or_that_is_not_directs_is_refused() {
        let dir = folder("refused");
        put(&dir, "not json");
        assert!(paired(&dir).is_err());
        assert!(revoke(&dir, &[1; 32]).is_err());
        assert_eq!(fs::read_to_string(dir.join("members.json")).unwrap(), "not json");
        put(&dir, "[]");
        let file = dir.join("members.json");
        let may = |path: &Path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
        for (path, open, closed) in [(&file, 0o666, 0o644), (&dir, 0o777, 0o755)] {
            may(path, open);
            assert!(paired(&dir).is_err() && revoke(&dir, &[1; 32]).is_err());
            // As a copy without its permissions leaves it: no phone is out by
            // that.
            may(path, closed);
            assert_eq!(paired(&dir).unwrap(), vec![]);
        }
        fs::remove_file(dir.join("members.json")).unwrap();
        assert_eq!(paired(&dir).unwrap(), vec![], "no file: Direct never paired a phone");
        fs::remove_dir_all(&dir).unwrap();
    }
}
