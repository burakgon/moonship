//! Where the place of a window on the screen is kept.
use crate::app::sidebar::Holds;

/// What a window's place on the screen is kept under: one of its own by its
/// computer and by what it holds, in letters and digits.
pub(super) fn frame_name(computer: &str, holds: &Holds) -> String {
    let (kind, of) = match holds {
        Holds::Everything => return "Moonship".into(),
        Holds::Project(root) => ("project", root),
        Holds::Workspace(id) => ("workspace", id),
    };
    let digest = crate::sys::sha256([computer, kind, of].join("\0").as_bytes());
    digest[..16].iter().fold(String::from("Own"), |name, byte| name + &format!("{byte:02x}"))
}
