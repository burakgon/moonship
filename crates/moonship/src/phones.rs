//! The phones paired with this Mac through Moonship Direct, as Direct keeps
//! them, and taking one's access back.
//!
//! Direct (the Swift listener in the desktop process, `mobile/Host`) keeps
//! each paired phone as the SHA-256 of its certificate and the time its
//! access ends, in `members.json` of its folder, and takes `changes.lock`
//! while it changes that file. Its listener reads the file again for every
//! connection it accepts (`HostStore.allowed`) and once a second closes the
//! connections of a phone no longer in it (`LinkListener.revalidate`): so a
//! phone this file no longer holds is refused at once. This module reads and
//! writes the file as Direct does, with the same checks of who owns it.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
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

impl Paired {
    /// The first bytes of its key, as Direct's window and the phone show
    /// them: "AB CD EF 01 23 45".
    pub fn key(&self) -> String {
        self.pin.iter().take(6).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }

    /// When its access ends, as a day: "18 March 2027".
    pub fn until(&self) -> String {
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let days = u64::try_from(self.expires.max(0)).unwrap_or(0) / 86_400;
        let (year, month, day) = crate::crash::civil(days);
        let month = MONTHS.get(usize::try_from(month).unwrap_or(1).saturating_sub(1)).copied().unwrap_or("");
        format!("{day} {month} {year}")
    }
}

/// Never through a link, as Direct opens its lock.
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x100;
#[cfg(not(target_os = "macos"))]
const O_NOFOLLOW: i32 = 0o400_000;

/// The largest file Direct reads.
const MOST: u64 = 64 << 10;

/// Direct's folder: `~/Library/Application Support/Moonship/Direct`.
pub fn folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute())?;
    Some(home.join("Library/Application Support/Moonship/Direct"))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The folder as Direct trusts it: a folder of this user's that no one
/// else may read or enter.
fn trusted(folder: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(folder).map_err(|e| e.to_string())?;
    if !meta.is_dir() || meta.uid() != crate::sys::uid() || meta.mode() & 0o077 != 0 {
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

/// Reads the file as Direct does: this user's, no one else's to read, a
/// plain file, small.
fn read(file: &Path) -> Result<String, String> {
    let opened = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(file).map_err(|e| e.to_string())?;
    let meta = opened.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MOST || meta.uid() != crate::sys::uid() || meta.mode() & 0o077 != 0 {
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
    // As Foundation's atomic write: a file beside it, then a rename.
    let fresh = folder.join(format!(".members.json.{}", std::process::id()));
    let result = (|| {
        let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(O_NOFOLLOW).open(&fresh).map_err(|e| e.to_string())?;
        out.write_all(written(&kept).as_bytes()).map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        fs::rename(&fresh, &file).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(meta.mode() & 0o777, 0o600, "Direct refuses a file others may read");
        assert!(fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with(".members")));
        // Revoking it twice, or a phone never paired, changes nothing else.
        revoke(&dir, &a).unwrap();
        revoke(&dir, &[7; 32]).unwrap();
        assert_eq!(paired(&dir).unwrap(), after);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A list that is not Direct's is an error, never "no phone paired",
    /// and nothing is written over it.
    #[test]
    fn a_list_others_may_read_or_that_is_not_directs_is_refused() {
        let dir = folder("refused");
        put(&dir, "not json");
        assert!(paired(&dir).is_err());
        assert!(revoke(&dir, &[1; 32]).is_err());
        assert_eq!(fs::read_to_string(dir.join("members.json")).unwrap(), "not json");
        put(&dir, "[]");
        fs::set_permissions(dir.join("members.json"), fs::Permissions::from_mode(0o644)).unwrap();
        assert!(paired(&dir).is_err());
        fs::set_permissions(dir.join("members.json"), fs::Permissions::from_mode(0o600)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(paired(&dir).is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(paired(&dir).unwrap(), vec![]);
        fs::remove_file(dir.join("members.json")).unwrap();
        assert_eq!(paired(&dir).unwrap(), vec![], "no file: Direct never paired a phone");
        fs::remove_dir_all(&dir).unwrap();
    }
}
