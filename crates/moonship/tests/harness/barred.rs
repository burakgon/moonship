//! A file that nobody can read for a while, also where a Core begins
//! meanwhile. That opens what is the person's and was shut, and puts aside what
//! is no file in the place of one (`store/whose.rs`): the way to a file is
//! neither.
use std::fs::{self, Permissions};
use std::os::unix::fs::{PermissionsExt as _, symlink};
use std::path::{Path, PathBuf};

pub struct Barred {
    path: PathBuf,
    behind: PathBuf,
}

/// Bars the way to the file at `path`, whether there is one or not, as where it
/// lies on a disk that is locked still.
pub fn bar(path: &Path) -> Barred {
    let name = path.file_name().unwrap();
    let behind = path.with_file_name(format!("behind-{}", name.to_str().unwrap()));
    fs::create_dir_all(&behind).unwrap();
    if path.exists() {
        fs::rename(path, behind.join(name)).unwrap();
    }
    symlink(behind.join(name), path).unwrap();
    fs::set_permissions(&behind, Permissions::from_mode(0o000)).unwrap();
    Barred { path: path.to_owned(), behind }
}

impl Barred {
    /// Has it stand in its place again.
    pub fn open(self) {
        fs::set_permissions(&self.behind, Permissions::from_mode(0o700)).unwrap();
        fs::remove_file(&self.path).unwrap();
        let file = self.behind.join(self.path.file_name().unwrap());
        if file.exists() {
            fs::rename(file, &self.path).unwrap();
        }
        fs::remove_dir(&self.behind).unwrap();
    }
}

impl Drop for Barred {
    fn drop(&mut self) {
        // The lab is to be deleted, also where a test fell.
        let _ = fs::set_permissions(&self.behind, Permissions::from_mode(0o700));
    }
}
