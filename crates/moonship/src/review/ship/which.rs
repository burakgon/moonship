//! Which Git it is that Moonship runs, and its tests with it.
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// The one Git Moonship runs, by the name the system has for it.
pub const GIT: &str = "/usr/bin/git";

/// That Git itself. A Mac has a program of Apple's under its name, which
/// looks up the developer's tools at every start and then begins theirs: 8 ms
/// where theirs alone takes 5, and 46 in a home it has not seen, for which it
/// starts Xcode (1 January 2027). One turn of a chat asks Git dozens of
/// times. Where no such tools are found, Apple's program says so itself.
pub fn git() -> PathBuf {
    developers().unwrap_or_else(|| GIT.into())
}

/// The Git of a Mac's developer's tools, looked for where Apple's program
/// looks and in its order.
pub fn developers() -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let named = std::env::var_os("DEVELOPER_DIR").map(PathBuf::from).filter(|at| at.is_absolute());
    let chosen = std::fs::read_link("/var/db/xcode_select_link").ok();
    let usual = ["/Applications/Xcode.app/Contents/Developer", "/Library/Developer/CommandLineTools"].map(|at| Some(at.into()));
    let all = [named, chosen].into_iter().chain(usual).flatten();
    // Each name of an app leads to the folder within it.
    let within = all.map(|at| if at.extension().is_some_and(|end| end == "app") { at.join("Contents/Developer") } else { at });
    let runs = |git: &PathBuf| std::fs::metadata(git).is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0);
    within.map(|at| at.join("usr/bin/git")).find(runs)
}
