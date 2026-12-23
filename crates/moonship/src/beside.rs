//! The programs shipped beside this one, each for what outside code does:
//! `moonship-hear` and `moonship-draw`.
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder this process's program was started from, asked for as the
/// process begins. An update puts the new version there. On Linux the path
/// of this program's own file then names the old one, which is deleted.
pub fn folder() -> Option<&'static Path> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER.get_or_init(|| Some(std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_owned())).as_deref()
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
