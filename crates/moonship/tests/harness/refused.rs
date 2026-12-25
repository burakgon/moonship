//! Windows of tests that macOS refuses before they begin.
//!
//! macOS knows an app by the number of its process, and holds some for a
//! while after they ended. A window that is given such a number is taken for
//! that app: it has a place in the Dock already, may not do without one, and
//! ends before it did anything (two of six thousand, 25 December 2026). To be
//! asked again changes nothing; started again, it has another number.
use super::patience::found;
use std::process::{Child, Command};

/// What a window ends with that was refused (`begin` in `app/window.rs`).
const REFUSED: i32 = 75;

/// The same program in the same surroundings.
pub fn like(command: &Command) -> Command {
    let mut like = Command::new(command.get_program());
    like.args(command.get_args());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => like.env(name, value),
            None => like.env_remove(name),
        };
    }
    if let Some(folder) = command.get_current_dir() {
        like.current_dir(folder);
    }
    like
}

/// Whether this window, which answers nothing any more, ended so.
pub fn refused(window: &mut Child) -> bool {
    cfg!(target_os = "macos") && found(|| window.try_wait().unwrap()).is_some_and(|ended| ended.code() == Some(REFUSED))
}
