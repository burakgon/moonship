//! The home folder of this computer.
use super::*;

/// It by its real path.
pub(super) fn home() -> Option<String> {
    crate::review::workspaces::home()?.to_str().filter(|home| path_ok(home)).map(str::to_owned)
}
