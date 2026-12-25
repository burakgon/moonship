//! A person's logins at a Mac are told apart by a number each, and a process
//! is of the one it was begun in for as long as it lives, through every exec.
//! Once a login ends, what of it goes on has no account any more: ssh does
//! not know who runs it, the keychain is not there, and no sign-in that wants
//! either works. The Keeper goes on past a window on purpose, and so past a
//! log-out (ADR-0052); so do the links to other computers and the server a
//! person's Codex conversations share. What is begun over SSH while nobody
//! is logged in at the screen is of a login of its own too, where the
//! keychain is locked.
//!
//! On Linux a program keeps its account when its person logs out: there no
//! login is told from another, and none has ended.

use crate::sys::{self, Pid};
use std::time::Duration;

/// What a login is told by: its number, and whether it is one at a screen of
/// this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Login {
    number: u32,
    screen: bool,
}

/// For tests only: the number of the login a process is taken to be of, by
/// its environment, on Linux too; with "ended" after it, one that has ended,
/// and with "background", one at no screen, as over SSH.
pub const STAND_IN: &str = "MOONSHIP_TEST_LOGIN";

fn stand_in() -> Option<(Login, bool)> {
    given(std::env::var(STAND_IN).ok()?.as_str())
}

/// The login such a variable gives, and whether it has ended.
fn given(told: &str) -> Option<(Login, bool)> {
    let (number, what) = told.split_once(' ').unwrap_or((told, ""));
    let (screen, ended) = match what {
        "" => (true, false),
        "ended" => (true, true),
        "background" => (false, false),
        _ => return None,
    };
    Some((Login { number: number.parse().ok()?, screen }, ended))
}

fn own() -> Option<Login> {
    match stand_in() {
        Some((login, _)) => Some(login),
        None => sys::login().map(|(number, screen)| Login { number, screen }),
    }
}

/// Whether this process is of a login at a screen of this Mac, where the
/// person's keychain is open.
pub fn at_the_screen() -> bool {
    own().is_some_and(|own| own.screen)
}

/// Whether it is of one in the background, as what sshd begins on a Mac is:
/// the login keychain is locked there. Never on Linux.
pub fn in_the_background() -> bool {
    own().is_some_and(|own| !own.screen)
}

/// The number of the login process `pid` is of, where it runs and is this
/// person's.
fn of(pid: Pid) -> Option<u32> {
    if stand_in().is_some() {
        return given(sys::variable(pid, STAND_IN)?.to_str()?).map(|(login, _)| login.number);
    }
    sys::login_of(pid)
}

/// Whether this computer tells one login of a person's from another.
pub fn told_apart() -> bool {
    own().is_some()
}

/// Whether process `pid` is of another login than this one, which is at the
/// screen: what is of it can be begun anew here, where an account and a
/// keychain are. A process that is itself in the background, as over SSH, or
/// in a login that has ended, has nothing better to offer.
pub fn another(pid: Pid) -> bool {
    differs(own(), of(pid)) && !ended()
}

fn differs(own: Option<Login>, other: Option<u32>) -> bool {
    own.zip(other).is_some_and(|(own, other)| own.screen && own.number != other)
}

/// Whether the login this process is of has ended: the system knows no
/// account for it. Asked again a second later before that is believed, as
/// the service that answers is begun anew at times: never on a thread that
/// draws or serves.
pub fn ended() -> bool {
    if let Some((_, ended)) = stand_in() {
        return ended;
    }
    let unknown = || sys::account_home().is_none();
    own().is_some() && unknown() && {
        std::thread::sleep(Duration::from_secs(1));
        unknown()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_of_another_login_only_as_seen_from_one_at_the_screen() {
        let at = |number, screen| Some(Login { number, screen });
        assert!(differs(at(136016, true), Some(100020)));
        assert!(!differs(at(136016, true), Some(136016)));
        // Begun over SSH, this one is the odd one itself.
        assert!(!differs(at(100051, false), Some(136016)));
        // What cannot be told is no other login.
        assert!(!differs(at(136016, true), None) && !differs(None, Some(100020)) && !differs(None, None));
    }

    #[test]
    fn a_test_says_of_which_login_a_process_is_and_whether_that_has_ended() {
        assert_eq!(given("7"), Some((Login { number: 7, screen: true }, false)));
        assert_eq!(given("7 ended"), Some((Login { number: 7, screen: true }, true)));
        assert_eq!(given("7 background"), Some((Login { number: 7, screen: false }, false)));
        assert_eq!((given(""), given("ended"), given("seven"), given("7 so")), (None, None, None, None));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn what_a_process_starts_is_of_its_own_login_and_the_account_of_that_is_known() {
        let (number, _) = sys::login().unwrap();
        let mut child = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let told = [std::process::id(), child.id()].map(|pid| sys::login_of(pid as Pid));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(told, [Some(number); 2]);
        // None that runs no more, and none of another person's.
        assert_eq!((sys::login_of(child.id() as Pid), sys::login_of(1)), (None, None));
        assert!(!another(std::process::id() as Pid) && !ended());
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn elsewhere_a_program_keeps_its_account_when_its_person_logs_out() {
        assert_eq!((sys::login(), sys::login_of(std::process::id() as Pid)), (None, None));
        assert!(!another(1) && !another(std::process::id() as Pid) && !ended());
    }
}
