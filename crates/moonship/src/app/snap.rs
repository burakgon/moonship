//! A picture of a window of another app for one's message: what the file of
//! it is called, where it is kept, and what is said where there is none. The
//! systems take it (`desktop::snap`); where it goes is `window/snapping.rs`'s.

use crate::app::talk::chips;
use crate::network::joining::{self, Access, Allowed};
use desktop::snap::{self, Refused, Taken};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// No edge of a picture is longer: what the agents' models look at at most.
const LONGEST: usize = 2_576;
/// What a picture is called where nobody tells what is on it.
const UNNAMED: &str = "Screenshot";
/// A window's title goes into the name so far, in bytes: a file's name has
/// room for 255, and an end of its own.
const NAME_MOST: usize = 180;

/// The files of a picture, in the order they go into a message: the picture,
/// and the words of its window where they are wanted and were told.
pub type Files = Vec<String>;

/// Takes a picture of the window in front, `front` being the app that has the
/// keys, and keeps it among the drafts: a file called as the app and its
/// window are, and one of its words beside it. It waits for the system, for
/// that app and, where the desktop asks its person what to take, for them: on
/// a thread of its own. `tested` where a test has the window that asks.
pub fn take(front: Option<(i32, String)>, words: bool, tested: bool) -> Result<Files, Refused> {
    let folder = chips::kept_folder("window").ok_or_else(|| Refused::Failed("it could not be kept on this computer".into()))?;
    let taken = into(&folder, front, words, tested);
    if taken.is_err() {
        let _ = std::fs::remove_dir_all(&folder);
    }
    taken
}

fn into(folder: &Path, front: Option<(i32, String)>, words: bool, tested: bool) -> Result<Files, Refused> {
    use std::os::unix::fs::PermissionsExt;
    let failed = |e: std::io::Error| Refused::Failed(e.to_string());
    let picture = new_file(folder, "taking.png").map_err(failed)?;
    let taken = system(front, &picture, words, tested)?;
    // The systems put a file of their own there, which others may read.
    std::fs::set_permissions(&picture, std::fs::Permissions::from_mode(0o600)).map_err(failed)?;
    if std::fs::metadata(&picture).map_err(failed)?.len() == 0 {
        return Err(Refused::Failed("it is empty".into()));
    }
    let name = called(&taken.app, &taken.title);
    let kept = folder.join(format!("{name}.png"));
    std::fs::rename(&picture, &kept).map_err(failed)?;
    let mut files = vec![kept.to_string_lossy().into_owned()];
    // Its words are more than was asked for first: the picture goes without
    // them where they cannot be kept.
    if let Some(words) = taken.words.filter(|_| words)
        && let Ok(path) = new_file(folder, &format!("{name}.txt"))
        && std::fs::write(&path, words).is_ok()
    {
        files.push(path.to_string_lossy().into_owned());
    }
    Ok(files)
}

/// An empty file that is this user's alone.
fn new_file(folder: &Path, name: &str) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let path = folder.join(name);
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path)?;
    Ok(path)
}

fn system(front: Option<(i32, String)>, to: &Path, words: bool, tested: bool) -> Result<Taken, Refused> {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("MOONSHIP_TEST_SNAP") {
        return stand_in(Path::new(&folder), to, words);
    }
    // A window that a test drives takes no picture of the screen it runs on.
    if tested {
        return Err(Refused::NoWay);
    }
    snap::take(front, to, LONGEST, words)
}

/// For tests, in place of the system: a folder in which `window` has an app
/// and a title, a line each, or what refuses it; `window.png` is the picture,
/// and `words` what the window says. `asked` gets a line for each time, and
/// nothing comes of it while there is a `hold`.
#[cfg(debug_assertions)]
fn stand_in(folder: &Path, to: &Path, words: bool) -> Result<Taken, Refused> {
    use std::io::Write as _;
    let failed = |e: std::io::Error| Refused::Failed(e.to_string());
    let mut asked = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("asked")).map_err(failed)?;
    writeln!(asked, "{}", if words { "with words" } else { "picture" }).map_err(failed)?;
    while folder.join("hold").exists() {
        std::thread::sleep(Duration::from_millis(10));
    }
    let told = std::fs::read_to_string(folder.join("window")).map_err(failed)?;
    let mut lines = told.lines().map(str::to_owned);
    let (first, second) = (lines.next().unwrap_or_default(), lines.next());
    match first.as_str() {
        "!not-allowed" => return Err(Refused::NotAllowed),
        "!no-window" => return Err(Refused::NoWindow(second)),
        "!kept" => return Err(Refused::Kept(second.unwrap_or_default())),
        "!called-off" => return Err(Refused::CalledOff),
        "!no-way" => return Err(Refused::NoWay),
        "!failed" => return Err(Refused::Failed(second.unwrap_or_default())),
        _ => {}
    }
    std::fs::copy(folder.join("window.png"), to).map_err(failed)?;
    Ok(Taken { app: first, title: second.unwrap_or_default(), words: if words { std::fs::read_to_string(folder.join("words")).ok() } else { None } })
}

/// Whether the system lets this app have pictures of others' windows, as far
/// as it tells without asking its person.
pub fn allowed() -> bool {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("MOONSHIP_TEST_SNAP") {
        return !std::fs::read_to_string(Path::new(&folder).join("window")).is_ok_and(|told| told.starts_with("!not-allowed"));
    }
    snap::pictures_allowed()
}

/// What macOS lets Moonship do for this, as it was heard last, and when.
#[derive(Clone, Copy)]
struct Heard {
    at: Option<Instant>,
    pictures: Allowed,
    words: Allowed,
}

static HEARD: Mutex<Heard> = Mutex::new(Heard { at: None, pictures: Allowed::Yes, words: Allowed::Yes });

fn heard() -> Heard {
    *HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Asks macOS again where that is longer ago than `old`: Settings says what
/// it has still to allow, and one may have allowed it a moment ago.
pub fn look(old: Duration) {
    if !cfg!(target_os = "macos") || heard().at.is_some_and(|at| at.elapsed() < old) {
        return;
    }
    hear(joining::settings().map(|told| (told.screens_allowed, told.input_allowed)));
}

/// Has macOS ask its person for it; or, where it did before, gives the place
/// in System Settings where one allows it.
pub fn allow(access: Access) -> Option<&'static str> {
    let now = heard();
    let is = if access == Access::Screens { now.pictures } else { now.words };
    if is == Allowed::Asked {
        return Some(access.place());
    }
    let told = joining::allow(access);
    let place = told.is_none().then(|| access.place());
    hear(told.map(|told| (told.screens_allowed, told.input_allowed)));
    place
}

/// What Moonship's own way for phones tells of it, which asked macOS before
/// for a phone. Without that, whether macOS allows it is all one knows.
fn hear(told: Option<(Allowed, Allowed)>) {
    let known = |yes: bool| if yes { Allowed::Yes } else { Allowed::Asked };
    let (pictures, words) = told.unwrap_or_else(|| (known(snap::pictures_allowed()), known(snap::words_allowed())));
    *HEARD.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Heard { at: Some(Instant::now()), pictures, words };
}

/// What macOS has still to allow for this, in words, and what the button
/// beside them does.
pub fn wants(access: Access) -> Option<(String, &'static str)> {
    let now = heard();
    let (allowed, asks, list) = match access {
        Access::Screens => (now.pictures, "macOS asks you once whether Moonship may see the screens.", "Screen & System Audio Recording"),
        Access::Input => (now.words, "macOS asks you once whether Moonship may control this computer, which is what it calls reading a window.", "Accessibility"),
    };
    match allowed {
        Allowed::Yes => None,
        Allowed::Unasked => Some((asks.into(), "Allow…")),
        Allowed::Asked => {
            let then = if access.after_reopening() { " Then open Moonship again." } else { "" };
            Some((format!("Turn Moonship on in System Settings, under {list}.{then}"), "System Settings…"))
        }
    }
}

/// What the file of a picture is called, without its end: the app and the
/// title of its window, "Safari · Groceries". Most apps write their own name
/// at the title's end, as "Groceries — Safari": it is said once.
pub fn called(app: &str, title: &str) -> String {
    let (app, title) = (in_a_name(app), in_a_name(title));
    let title = without(&title, &app);
    let whole = match (app.is_empty(), title.is_empty()) {
        (true, true) => UNNAMED.to_owned(),
        (false, true) => app,
        (true, false) => title.to_owned(),
        (false, false) => format!("{app} · {title}"),
    };
    // A file whose name begins with a dot is hidden.
    let whole = whole.trim_start_matches('.').trim();
    if whole.len() <= NAME_MOST {
        return if whole.is_empty() { UNNAMED.to_owned() } else { whole.to_owned() };
    }
    let mut end = NAME_MOST;
    while !whole.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", whole[..end].trim_end())
}

/// `words` on one line and without what a file's name cannot have: a slash,
/// and a colon, which a Mac's Finder shows as one.
fn in_a_name(words: &str) -> String {
    let words: String = words.chars().filter(|c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')).map(|c| if matches!(c, '/' | ':' | '\\') { '-' } else if c.is_control() { ' ' } else { c }).collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A title without the name of its app at its end, or where it is no more
/// than that.
fn without<'a>(title: &'a str, app: &str) -> &'a str {
    if app.is_empty() {
        return title;
    }
    let Some(before) = title.strip_suffix(app) else { return title };
    if before.is_empty() {
        return "";
    }
    match before.trim_end().strip_suffix(['-', '–', '—', '|', '·']) {
        // "Name -App" is no such end.
        Some(rest) if before.ends_with(' ') && (rest.is_empty() || rest.ends_with(' ')) => rest.trim_end(),
        _ => title,
    }
}

/// What is said where there is no picture. Nothing where its person thought
/// better of it.
pub fn why(refused: &Refused) -> Option<String> {
    Some(match refused {
        Refused::CalledOff => return None,
        Refused::NotAllowed => "macOS does not let Moonship take pictures of windows yet.".into(),
        Refused::NoWindow(Some(app)) if !app.is_empty() => format!("{app} has no window to take a picture of."),
        Refused::NoWindow(_) => "No other app has a window to take a picture of.".into(),
        Refused::Kept(app) => format!("{app} keeps this window out of every picture."),
        Refused::NoWay => "This desktop lets no app have a picture: it has no Screenshot portal (xdg-desktop-portal).".into(),
        Refused::Failed(why) => format!("The picture could not be taken: {}", ended(why)),
    })
}

/// A reason as the end of a sentence.
fn ended(why: &str) -> String {
    let why = why.trim();
    if why.is_empty() { "the system did not say why.".into() } else if why.ends_with(['.', '!', '?']) { why.into() } else { format!("{why}.") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_called_by_its_app_and_the_title_of_its_window() {
        for (app, title, name) in [
            ("Safari", "Groceries", "Safari · Groceries"),
            // The app's own name at the end of the title is said once.
            ("Safari", "Groceries — Safari", "Safari · Groceries"),
            ("Google Chrome", "Hava durumu - Google Chrome", "Google Chrome · Hava durumu"),
            ("Notes", "Notes", "Notes"),
            ("Notes", " - Notes", "Notes"),
            // No such end: a name that only ends so, or a word of the title.
            ("Notes", "My Notes", "Notes · My Notes"),
            ("Pages", "Web-Pages", "Pages · Web-Pages"),
            ("Notes", "", "Notes"),
            ("", "Groceries", "Groceries"),
            ("", " ", "Screenshot"),
        ] {
            assert_eq!(called(app, title), name, "{app:?} {title:?}");
        }
    }

    #[test]
    fn the_name_of_a_picture_is_one_a_file_can_have() {
        assert_eq!(called("Orbit", "src/main.rs: line 12\n\tof 40"), "Orbit · src-main.rs- line 12 of 40");
        assert_eq!(called("", "../../etc/passwd"), "-..-etc-passwd");
        assert_eq!(called("", "..."), "Screenshot");
        // Turned round by a sign nobody sees, a name would say another end.
        assert_eq!(called("Orbit", "photo\u{202e}gnp.exe"), "Orbit · photognp.exe");
        let long = called("Orbit", &"çok uzun bir başlık ".repeat(40));
        assert!(long.len() <= NAME_MOST + '…'.len_utf8() && long.starts_with("Orbit · çok uzun") && long.ends_with('…'), "{long}");
        assert!(long.len() + ".png".len() < 255);
    }

    #[test]
    fn it_is_said_why_there_is_no_picture_but_not_where_it_was_called_off() {
        let said = |refused| why(&refused).unwrap();
        assert_eq!(why(&Refused::CalledOff), None);
        assert_eq!(said(Refused::NoWindow(Some("Notes".into()))), "Notes has no window to take a picture of.");
        assert_eq!(said(Refused::NoWindow(None)), "No other app has a window to take a picture of.");
        assert_eq!(said(Refused::Kept("Vault".into())), "Vault keeps this window out of every picture.");
        assert_eq!(said(Refused::Failed("macOS did not answer".into())), "The picture could not be taken: macOS did not answer.");
        assert_eq!(said(Refused::Failed(" ".into())), "The picture could not be taken: the system did not say why.");
    }
}
