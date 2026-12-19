//! The Trash, through Foundation's file manager: an item goes where Finder
//! puts it, on its own volume, and Finder's Put Back knows where it was.

use crate::cf;
use crate::objc::{self, Id, methods};
use std::ffi::c_char;
use std::path::{Path, PathBuf};

methods! {
    fn default_manager() -> Id = Class c"NSFileManager" c"defaultManager";
    fn trash_item(url: Id, resulting: *mut Id, error: *mut Id) -> bool = Instance c"NSFileManager" c"trashItemAtURL:resultingItemURL:error:";
    fn url_path() -> Id = Instance c"NSURL" c"path";
    fn utf8() -> *const c_char = Instance c"NSString" c"UTF8String";
}

/// Moves the file or folder at `path` to the Trash: where it went there,
/// if the system said. An error means it did not move.
pub fn trash(path: &Path) -> Result<Option<PathBuf>, String> {
    crate::os()?;
    let url = cf::url(path)?;
    let class = objc::class(c"NSFileManager").ok_or("no NSFileManager")?;
    objc::autoreleasepool(|| {
        let (mut resulting, mut error): (Id, Id) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: the shared file manager lives for the process; the URL is
        // a live CFURL, toll-free an NSURL; both out pointers are ours and
        // receive autoreleased objects, used inside this pool.
        unsafe {
            let manager = default_manager(class);
            if manager.is_null() {
                return Err("no file manager".to_owned());
            }
            if !trash_item(manager, url.as_ptr().cast_mut().cast(), &mut resulting, &mut error) {
                return Err(cf::error_text(error));
            }
            // Moved: where to is told if the system says it.
            let path = if resulting.is_null() { std::ptr::null_mut() } else { url_path(resulting) };
            let text = if path.is_null() { std::ptr::null() } else { utf8(path) };
            if text.is_null() {
                return Ok(None);
            }
            Ok(std::ffi::CStr::from_ptr(text).to_str().ok().map(PathBuf::from))
        }
    })
}

/// Whether `item` is at the top of a Trash of this user: the home's, or the
/// one Finder keeps on another volume.
pub fn trashed(item: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Some(folder) = item.parent() else { return false };
    let named = item.file_name().is_some_and(|n| n != "." && n != "..");
    // SAFETY: getuid cannot fail.
    let uid = unsafe { getuid() };
    // A home's ".Trash", or a volume's ".Trashes/<uid>", of this user: where
    // Finder's trash puts what it is given, whatever HOME says.
    let mine = std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir() && m.uid() == uid);
    named
        && mine
        && (folder.file_name().is_some_and(|n| n == ".Trash")
            || folder.file_name().is_some_and(|n| n.to_str() == Some(&uid.to_string()))
                && folder.parent().and_then(Path::file_name).is_some_and(|n| n == ".Trashes"))
}

unsafe extern "C" {
    fn getuid() -> u32;
}

/// An item taken out of the Trash: Finder keeps nothing to forget.
pub fn forget(_item: &Path) {}
