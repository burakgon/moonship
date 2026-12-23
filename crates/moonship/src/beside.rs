//! This process's own program, and those shipped beside it, each for what
//! outside code does: `moonship-hear` and `moonship-draw`.
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The path this process's program was started from, asked for as the
/// process begins: whatever lives over an update starts another by this one.
/// An update puts the new version there. On Linux the system then names the
/// old one's file, which is deleted, and nothing starts under that name.
pub fn own() -> io::Result<&'static Path> {
    static OWN: OnceLock<Option<PathBuf>> = OnceLock::new();
    OWN.get_or_init(|| std::env::current_exe().ok()).as_deref().ok_or_else(|| io::Error::other("Moonship cannot find its own program."))
}

/// The folder it lies in, asked for with it.
pub fn folder() -> Option<&'static Path> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER.get_or_init(|| Some(own().ok()?.canonicalize().ok()?.parent()?.to_owned())).as_deref()
}

/// The program `name` as this Moonship has it, or the one `variable` names
/// in its place: in a Mac's bundle, in `Contents/Helpers`; on Linux, beside
/// the program. None where this build has none.
pub fn program(variable: &str, name: &str) -> Option<PathBuf> {
    if let Some(path) = std::env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file()) {
        return Some(path);
    }
    let folder = folder()?;
    [folder.join("../Helpers").join(name), folder.join(name)].into_iter().find(|path| path.is_file())
}
