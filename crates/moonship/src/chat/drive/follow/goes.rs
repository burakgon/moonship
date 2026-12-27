//! Claude Code's own program goes on in another folder, in the same process
//! and with the same conversation, whose model it tells of that (`/cd`). That
//! is typed at its empty prompt, alone, as a person would; what stands there
//! unsent is in the way. That it did is seen by where its process works, or by
//! what it says under the command. It may ask something first, as whether the
//! folder is trusted, which the person answers in the Terminal.
use super::typed::{There, free, says_there};
use crate::chat::drive::alone::{Alone, Stands, Went};
use crate::chat::drive::watch::Watch;
use crate::chat::drive::{open, prompt, same_folder};
use crate::chat::holds::{self, Homes};
use std::time::{Duration, Instant};

/// How long it has to say so once the command is in, and how often it is
/// looked at meanwhile.
const SAYS: Duration = Duration::from_secs(10);
const LOOK: Duration = Duration::from_millis(100);
/// How many looks in a row something stands in place of its prompt before
/// that is taken for a question.
const ASKS: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    There,
    Asks,
}

/// Whether the Claude Code in process `pid` works in `folder` by now, as its
/// process or the `screen` of its Terminal tells.
pub fn is_there(pid: i32, screen: &vt::Screen, folder: &str) -> bool {
    crate::sys::folder(pid).is_some_and(|works| same_folder(&works, folder)) || says_there(screen, folder)
}

/// Has the Claude Code in Terminal `terminal` go on in `folder`: an error is
/// why it stays where it is.
pub fn goes(terminal: u32, folder: &str) -> Result<Came, String> {
    let (mut watch, told) = Watch::open(terminal)?;
    let pid = told.pid;
    let homes = Homes { claude: crate::claude::home_of(pid), ..Homes::here() };
    if free(&["/cd"], &holds::commands("claude", &told.folder, &homes)).is_none() {
        return Err(open::taken("/cd").why);
    }
    let line = There::new(folder).ok_or_else(|| format!("The name of {folder} cannot be typed in the Terminal."))?;
    let mut alone = Alone::new(Box::new(line), Instant::now());
    loop {
        match alone.tick(&mut watch, |told| told.pid == pid, Instant::now()) {
            Went::On | Went::Now => std::thread::sleep(alone.wake().saturating_duration_since(Instant::now())),
            Went::Done => return Ok(Came::There),
            Went::Unsigned => break,
            Went::Not(why) => return Err(why.why),
        }
    }
    let until = Instant::now() + SAYS;
    let mut asks = 0;
    while Instant::now() < until {
        let Ok(screen) = crate::screen_of(&terminal.to_string()) else { break };
        if is_there(pid, &screen, folder) {
            return Ok(Came::There);
        }
        match prompt::stands(&screen) {
            Stands::Other => asks += 1,
            Stands::Empty if prompt::said_to(&screen, "/cd").is_some_and(|said| !said.starts_with("Moved to ")) => {
                return Err(format!("Claude Code stays where it is: {}", prompt::said_to(&screen, "/cd").unwrap_or_default()));
            }
            _ => asks = 0,
        }
        if asks >= ASKS {
            return Ok(Came::Asks);
        }
        std::thread::sleep(LOOK);
    }
    Err(format!("Claude Code did not say that it went there.{}", open::NOTHING))
}
