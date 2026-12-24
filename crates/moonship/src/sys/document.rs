//! Project files are opened relative to a pinned directory descriptor.
//! Each name is a single component. No component may be a symbolic link.
use super::*;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

#[cfg(target_os = "macos")]
const FLAGS: (i32, i32, i32) = (0x1000000 | 0x100, 0x100000, 0x200 | 0x800);
#[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
const FLAGS: (i32, i32, i32) = (0o2000000 | 0o400000, 0o200000, 0o100 | 0o200);
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const FLAGS: (i32, i32, i32) = (0o2000000 | 0o100000, 0o40000, 0o100 | 0o200);

#[cfg(target_os = "macos")]
type Mode = u16;
#[cfg(target_os = "linux")]
type Mode = u32;

unsafe extern "C" {
    fn openat(dir: i32, name: *const c_char, flags: i32, ...) -> i32;
    fn mkdirat(dir: i32, name: *const c_char, mode: Mode) -> i32;
    fn linkat(src: i32, a: *const c_char, dst: i32, b: *const c_char, flags: i32) -> i32;
    fn unlinkat(dir: i32, name: *const c_char, flags: i32) -> i32;
    #[cfg(target_os = "macos")]
    #[link_name = "renameatx_np"]
    fn exchange(src: i32, a: *const c_char, dst: i32, b: *const c_char, flags: u32) -> i32;
}
#[cfg(target_os = "linux")]
use os::renameat2 as exchange;

fn component(name: &str) -> io::Result<CString> {
    if matches!(name, "" | "." | "..") || name.contains('/') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(CString::new(name)?)
}

fn open(dir: &File, name: &CStr, flags: i32) -> io::Result<File> {
    // SAFETY: name is terminated, the directory lives through the call.
    // O_CLOEXEC, O_NOFOLLOW and O_NONBLOCK also cover new files.
    let fd = check(unsafe {
        openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            FLAGS.0 | O_NONBLOCK | O_NOCTTY | flags,
            0o600u32,
        )
    })?;
    // SAFETY: a successful openat gives us a new descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub fn directory(parent: &File, name: &str) -> io::Result<File> {
    open(parent, &component(name)?, FLAGS.1)
}

/// Open or create one private component, refusing even a link placed
/// between the two calls.
pub fn ensure_directory(parent: &File, name: &str) -> io::Result<File> {
    match directory(parent, name) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        other => return other,
    }
    let name = component(name)?;
    // SAFETY: a live directory and a terminated single component.
    if let Err(e) = check(unsafe { mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o700) })
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    open(parent, &name, FLAGS.1)
}

/// Reopen an absolute project folder without following a replacement
/// link anywhere in the path, or blocking on a replacement pipe.
pub fn folder(path: &std::path::Path) -> io::Result<File> {
    let mut dir = File::open("/")?;
    let parts = path.strip_prefix("/").map_err(|_| io::ErrorKind::InvalidInput)?;
    for part in parts {
        dir = directory(&dir, part.to_str().ok_or(io::ErrorKind::InvalidInput)?)?;
    }
    Ok(dir)
}

pub fn read(parent: &File, name: &str) -> io::Result<File> {
    open(parent, &component(name)?, 0)
}

/// A private sibling. Errors before the swap remove only the file we
/// created. After a swap the old version is retained until verified.
#[derive(Debug)]
pub struct Sibling<'a> {
    dir: &'a File,
    name: CString,
    file: File,
    own: bool,
}
impl<'a> Sibling<'a> {
    pub fn new(dir: &'a File) -> io::Result<Self> {
        let mut seed = [0u8; 16];
        random(&mut seed)?;
        let name = CString::new(format!(".moonship-{:032x}.tmp", u128::from_le_bytes(seed)))?;
        // O_RDWR | O_CREAT | O_EXCL
        let file = open(dir, &name, 2 | FLAGS.2)?;
        Ok(Self {
            dir,
            name,
            file,
            own: true,
        })
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    pub fn prepare(&self, source: &File) -> io::Result<()> {
        let old = source.metadata()?;
        let new = self.file.metadata()?;
        if old.uid() != new.uid() || old.gid() != new.gid() || old.mode() & 0o7000 != 0 {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        attributes(source, &self.file)?;
        self.file
            .set_permissions(std::fs::Permissions::from_mode(old.mode() & 0o777))?;
        self.file.sync_all()
    }

    /// Publish a complete copy only if the name is still free. Drop
    /// removes the private name, whether or not publication succeeded.
    pub fn publish(&self, name: &str) -> io::Result<()> {
        let name = component(name)?;
        let dir = self.dir.as_raw_fd();
        // SAFETY: both names live in this open directory. No link is followed.
        check(unsafe { linkat(dir, self.name.as_ptr(), dir, name.as_ptr(), 0) }).map(drop)
    }

    pub fn swap(&mut self, name: &str) -> io::Result<()> {
        let name = component(name)?;
        let dir = self.dir.as_raw_fd();
        // SAFETY: live descriptor, two distinct terminated names within
        // it. Both Darwin RENAME_SWAP and Linux RENAME_EXCHANGE are 2.
        check(unsafe { exchange(dir, self.name.as_ptr(), dir, name.as_ptr(), 2) })?;
        self.own = !self.own;
        Ok(())
    }

    /// Puts it in the place of what has the name, in one step, though what
    /// was there is gone then: where the file system does not swap.
    pub fn over(&self, name: &str) -> io::Result<()> {
        let name = component(name)?;
        let dir = self.dir.as_raw_fd();
        // SAFETY: as in `swap`.
        check(unsafe { renameat(dir, self.name.as_ptr(), dir, name.as_ptr()) }).map(drop)
    }

    pub fn matches(&self, file: &File) -> bool {
        let Ok(found) = open(self.dir, &self.name, 0).and_then(|f| f.metadata()) else {
            return false;
        };
        file.metadata()
            .is_ok_and(|m| m.dev() == found.dev() && m.ino() == found.ino())
    }

    pub fn discard(&self, file: &File) -> io::Result<()> {
        if !self.matches(file) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        // SAFETY: the name refers to the verified file within this directory.
        check(unsafe { unlinkat(self.dir.as_raw_fd(), self.name.as_ptr(), 0) }).map(drop)
    }
}

impl Drop for Sibling<'_> {
    fn drop(&mut self) {
        if self.own {
            let _ = self.discard(&self.file);
        }
    }
}

#[cfg(target_os = "macos")]
fn attributes(src: &File, dst: &File) -> io::Result<()> {
    unsafe extern "C" {
        fn fcopyfile(from: i32, to: i32, state: *mut c_void, flags: u32) -> i32;
    }
    // SAFETY: copy ACL and extended attributes between live files.
    // Null selects a transient copy state. File data is never copied.
    check(unsafe { fcopyfile(src.as_raw_fd(), dst.as_raw_fd(), ptr::null_mut(), 1 | 4) }).map(drop)
}

#[cfg(target_os = "linux")]
fn attributes(src: &File, dst: &File) -> io::Result<()> {
    // Refuse a replacement that would silently discard ACLs or labels.
    unsafe extern "C" {
        fn flistxattr(fd: i32, names: *mut c_char, size: usize) -> isize;
    }
    for file in [src, dst] {
        // SAFETY: a null buffer with size zero requests just the list length.
        if unsafe { flistxattr(file.as_raw_fd(), ptr::null_mut(), 0) } != 0 {
            return Err(io::ErrorKind::Unsupported.into());
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
const NO_REPLACE: u32 = 4;
#[cfg(target_os = "linux")]
const NO_REPLACE: u32 = 1;
#[cfg(target_os = "macos")]
const HERE: i32 = -2;
#[cfg(target_os = "linux")]
const HERE: i32 = -100;

unsafe extern "C" {
    fn renameat(src: i32, a: *const c_char, dst: i32, b: *const c_char) -> i32;
}

/// Makes a folder that is not there yet, as `mkdir` does: its mode what the
/// user's mask leaves of 0777.
pub fn make_directory(parent: &File, name: &str) -> io::Result<File> {
    let name = component(name)?;
    // SAFETY: a live directory and a terminated single component.
    check(unsafe { mkdirat(parent.as_raw_fd(), name.as_ptr(), 0o777) })?;
    open(parent, &name, FLAGS.1)
}

/// Makes an empty file that is not there yet, as an editor makes one: its
/// mode what the user's mask leaves of 0666.
pub fn make_file(parent: &File, name: &str) -> io::Result<File> {
    let name = component(name)?;
    // SAFETY: as `open`; O_RDWR | O_CREAT | O_EXCL never takes a file that
    // is there, nor follows a link.
    let fd = check(unsafe {
        openat(parent.as_raw_fd(), name.as_ptr(), FLAGS.0 | O_NONBLOCK | O_NOCTTY | 2 | FLAGS.2, 0o666u32)
    })?;
    // SAFETY: a successful openat gives us a new descriptor.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Gives the item `a` of folder `from` the name `b` in folder `to`, only
/// where nothing has that name: nothing is ever replaced.
pub fn rename_new(from: &File, a: &str, to: &File, b: &str) -> io::Result<()> {
    let (a, b) = (component(a)?, component(b)?);
    // SAFETY: live descriptors and terminated single components; no link
    // is followed by a rename.
    check(unsafe { exchange(from.as_raw_fd(), a.as_ptr(), to.as_raw_fd(), b.as_ptr(), NO_REPLACE) }).map(drop)
}

/// Gives an item a name that differs from its own in case alone, where the
/// file system takes both names for the one item: the only rename that
/// finds its new name taken, and is let through as nothing else is there.
pub fn rename_case(dir: &File, a: &str, b: &str) -> io::Result<()> {
    let (a, b) = (component(a)?, component(b)?);
    let same = |x: &CStr, y: &CStr| {
        let (Ok(x), Ok(y)) = (open(dir, x, 0).and_then(|f| f.metadata()), open(dir, y, 0).and_then(|f| f.metadata())) else { return false };
        x.dev() == y.dev() && x.ino() == y.ino()
    };
    if a == b || a.to_string_lossy().to_lowercase() != b.to_string_lossy().to_lowercase() || !same(&a, &b) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    // SAFETY: a live descriptor and two terminated components of it, both
    // names of the one item.
    check(unsafe { renameat(dir.as_raw_fd(), a.as_ptr(), dir.as_raw_fd(), b.as_ptr()) }).map(drop)
}

/// Brings the item at the absolute path `from` to the name `b` in folder
/// `to`, only where nothing has that name.
pub fn bring(from: &std::path::Path, to: &File, b: &str) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let a = CString::new(from.as_os_str().as_bytes())?;
    let b = component(b)?;
    // SAFETY: a terminated absolute path, a live descriptor and a
    // terminated single component.
    check(unsafe { exchange(HERE, a.as_ptr(), to.as_raw_fd(), b.as_ptr(), NO_REPLACE) }).map(drop)
}
