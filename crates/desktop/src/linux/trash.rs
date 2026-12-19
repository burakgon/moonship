//! The Trash as the freedesktop.org Trash specification has it, which every
//! Linux file manager reads: an item goes to the home trash when it lives on
//! the home's file system, else to the trash at the top of its own; with an
//! info file that says where it was and when, so that "Restore" knows.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

unsafe extern "C" {
    fn syscall(number: i64, ...) -> i64;
    fn getuid() -> u32;
    fn time(out: *mut i64) -> i64;
    fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
}

#[repr(C)]
#[derive(Default)]
struct Tm {
    sec: i32,
    min: i32,
    hour: i32,
    mday: i32,
    mon: i32,
    year: i32,
    wday: i32,
    yday: i32,
    isdst: i32,
    gmtoff: i64,
    zone: usize,
}

/// Moves the file or folder at `path` to a trash: where it went there. An
/// error means it did not move.
pub fn trash(path: &Path) -> Result<Option<PathBuf>, String> {
    let item = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    let (trash, written) = place(path, item.dev()).ok_or("this file system has no trash")?;
    let name = path.file_name().and_then(|n| n.to_str()).ok_or("a name that cannot be read")?;
    let (files, info) = (trash.join("files"), trash.join("info"));
    for folder in [&files, &info] {
        match fs::DirBuilder::new().mode(0o700).create(folder) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.to_string()),
            _ => {}
        }
    }
    // The info file, made first and alone, reserves the name.
    for n in 1..10_000u32 {
        let base = if n == 1 { name.to_owned() } else { numbered(name, n) };
        let card = info.join(format!("{base}.trashinfo"));
        let mut file = match OpenOptions::new().write(true).create_new(true).mode(0o600).open(&card) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let target = files.join(&base);
        let said = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", escaped(&written), now());
        match file.write_all(said.as_bytes()).and_then(|()| rename_new(path, &target)) {
            Ok(()) => return Ok(Some(target)),
            // Something has the name in files/ with no card of its own:
            // the next number.
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&card);
                continue;
            }
            Err(e) => {
                let _ = fs::remove_file(&card);
                return Err(e.to_string());
            }
        }
    }
    Err("the trash has too many items of this name".into())
}

/// Gives the item at `from` the path `to`, only where nothing is there: a
/// file system that cannot do it so moves nothing.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    const NUMBER: i64 = if cfg!(target_arch = "aarch64") { 276 } else { 316 };
    const NO_REPLACE: u32 = 1;
    let from = std::ffi::CString::new(from.as_os_str().as_bytes())?;
    let to = std::ffi::CString::new(to.as_os_str().as_bytes())?;
    // SAFETY: both terminated paths outlive the call; -100 is the current
    // folder, which absolute paths do not use.
    let done = unsafe { syscall(NUMBER, -100i32, from.as_ptr(), -100i32, to.as_ptr(), NO_REPLACE) };
    if done == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Whether `item` is at the top of a trash's `files`: one `trash` put there.
pub fn trashed(item: &Path) -> bool {
    item.parent().is_some_and(|files| files.ends_with("files") && files.parent().is_some_and(trash_folder))
        && item.file_name().is_some_and(|n| n != "." && n != "..")
}

/// An item taken out of a trash: its info file goes.
pub fn forget(item: &Path) {
    if let (Some(trash), Some(name)) = (item.parent().and_then(Path::parent), item.file_name().and_then(|n| n.to_str()))
        && trashed(item)
    {
        let _ = fs::remove_file(trash.join("info").join(format!("{name}.trashinfo")));
    }
}

/// Whether `folder` is a trash this computer's user has: the home trash, or
/// one at the top of a file system.
pub fn trash_folder(folder: &Path) -> bool {
    // SAFETY: it takes nothing and cannot fail.
    let uid = unsafe { getuid() };
    folder == home_trash().as_path()
        || folder.file_name().and_then(|n| n.to_str()) == Some(&format!(".Trash-{uid}"))
        || folder.file_name().and_then(|n| n.to_str()) == Some(&uid.to_string())
            && folder.parent().and_then(Path::file_name).is_some_and(|n| n == ".Trash")
}

fn home_trash() -> PathBuf {
    match std::env::var_os("XDG_DATA_HOME").filter(|d| Path::new(d).is_absolute()) {
        Some(data) => PathBuf::from(data).join("Trash"),
        None => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share/Trash"),
    }
}

/// The trash for an item on device `dev`, and the path its info file names:
/// the whole path in the home trash, else one from the top of its file system.
fn place(path: &Path, dev: u64) -> Option<(PathBuf, PathBuf)> {
    let home = home_trash();
    let _ = fs::DirBuilder::new().recursive(true).mode(0o700).create(&home);
    if fs::metadata(&home).is_ok_and(|m| m.dev() == dev) {
        return Some((home, path.to_owned()));
    }
    let mut top = path.parent()?;
    while let Some(up) = top.parent().filter(|up| fs::metadata(up).is_ok_and(|m| m.dev() == dev)) {
        top = up;
    }
    // SAFETY: it takes nothing and cannot fail.
    let uid = unsafe { getuid() };
    let shared = top.join(".Trash");
    // A shared one must be a real folder with the sticky bit.
    let own = match fs::symlink_metadata(&shared) {
        Ok(m) if m.is_dir() && m.mode() & 0o1000 != 0 => shared.join(uid.to_string()),
        _ => top.join(format!(".Trash-{uid}")),
    };
    match fs::DirBuilder::new().mode(0o700).create(&own) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return None,
        _ => {}
    }
    let m = fs::symlink_metadata(&own).ok()?;
    if !m.is_dir() || m.uid() != uid {
        return None;
    }
    Some((own, path.strip_prefix(top).ok()?.to_owned()))
}

/// "name.2.ext": the next free name, as the trash's other users write it.
fn numbered(name: &str, n: u32) -> String {
    match name.rsplit_once('.').filter(|(stem, _)| !stem.is_empty()) {
        Some((stem, ext)) => format!("{stem}.{n}.{ext}"),
        None => format!("{name}.{n}"),
    }
}

/// A path as the info file writes it: its bytes escaped as in a URL.
fn escaped(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The local time, as the info file writes it.
fn now() -> String {
    let mut tm = Tm::default();
    // SAFETY: both calls write only to what they are given.
    unsafe {
        let t = time(std::ptr::null_mut());
        localtime_r(&t, &mut tm);
    }
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", tm.year + 1900, tm.mon + 1, tm.mday, tm.hour, tm.min, tm.sec)
}
