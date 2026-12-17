//! Codex's own program in a Terminal, as far as the Core knows it: which
//! server it speaks with. Since 0.156 every Codex of a user shares one, kept
//! running in the background; its conversation goes on there, and any other
//! client can join it.

use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::PathBuf;

/// Whether `argv` resumes a Codex that speaks with the shared server: one
/// begun without it says `--no-daemon`.
pub fn resumes(argv: &[String]) -> bool {
    crate::resume::trusted(argv).is_some_and(|argv| matches!(argv.as_slice(), [agent, how, _] if agent == "codex" && how == "resume"))
}

/// The socket of the server the Codex in process `pid` speaks with: in the
/// CODEX_HOME that process has, and this user's own. Where the system does
/// not tell what it has, the usual one.
pub fn server(pid: i32) -> Option<PathBuf> {
    let named = |name| crate::sys::variable(pid, name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let usual = || named("HOME").or_else(|| std::env::var_os("HOME").map(PathBuf::from)).map(|home| home.join(".codex"));
    let home = named("CODEX_HOME").or_else(usual)?;
    // It is a link to a place whose name is short enough for a socket's.
    let path = std::fs::canonicalize(home.join("app-server-control/app-server-control.sock")).ok()?;
    let meta = std::fs::metadata(&path).ok()?;
    (meta.file_type().is_socket() && meta.uid() == crate::sys::uid()).then_some(path)
}
