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
    #[cfg_attr(target_os = "macos", link_name = "renameatx_np")]
    #[cfg_attr(target_os = "linux", link_name = "renameat2")]
    fn exchange(src: i32, a: *const c_char, dst: i32, b: *const c_char, flags: u32) -> i32;
}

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
