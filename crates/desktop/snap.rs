// A picture of a window of another app: what the system tells of the windows
// on the screen, which of them its person has in front, and which of its
// words go along. The systems' own parts are in their adapters; nothing here
// asks a system anything.

use std::collections::HashSet;
use std::time::{Duration, Instant};

/// A window on the screen, as the system tells it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    pub number: u32,
    /// The process it is of, and what that app is called.
    pub pid: i32,
    pub app: String,
    pub title: String,
    /// 0 for the windows one works in: panels, menus and the Dock lie above
    /// them, the desktop under them.
    pub layer: i64,
    pub alpha: f64,
    /// Its left and its top edge, its width and its height, in points.
    pub frame: [f64; 4],
    /// Its app lets nobody have a picture of it.
    pub kept: bool,
}

/// A picture that was taken: what it is of, and what the window's app told
/// of its words, where they were wanted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taken {
    pub app: String,
    pub title: String,
    pub words: Option<String>,
}

/// Why there is no picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The system does not let this app have pictures of others.
    NotAllowed,
    /// This app has no window on the screen; none where no app has one.
    NoWindow(Option<String>),
    /// This app keeps its windows out of every picture.
    Kept(String),
    /// The person thought better of it.
    CalledOff,
    /// This desktop has no way to take one.
    NoWay,
    /// What the system said.
    Failed(String),
}

/// The most of a strip an app lays over the edge of the window it belongs to,
/// as a part of that window.
const STRIP: f64 = 0.25;

/// The window its person has in front, of `windows`, those in front first:
/// one of the app that has the keys, `front`. Where that is this app, `own`,
/// or none, it is the first of any other. Why there is none, else.
pub fn in_front(windows: &[Shown], front: Option<(i32, &str)>, own: i32) -> Result<Shown, Refused> {
    let front = front.filter(|(pid, _)| *pid != own);
    let seen: Vec<&Shown> = windows
        .iter()
        .filter(|one| one.pid != own && front.is_none_or(|(pid, _)| one.pid == pid) && one.layer == 0 && one.alpha > 0. && one.frame[2] > 0. && one.frame[3] > 0.)
        .collect();
    let found = seen.iter().enumerate().find(|(at, one)| !sharing(one) && !strip(one, &seen[at + 1..])).map(|(_, one)| *one);
    match found {
        Some(one) if one.kept => Err(Refused::Kept(one.app.clone())),
        Some(one) => Ok(one.clone()),
        None => Err(Refused::NoWindow(front.map(|(_, name)| name.to_owned()))),
    }
}

/// While a window is shown to others macOS lays a small sign on it, which it
/// counts among the windows of its app.
fn sharing(one: &Shown) -> bool {
    one.title == "Window" && one.frame[2] < 100. && one.frame[3] < 28.
}

/// Whether it is a thin strip without a name along an edge of a window of the
/// same app behind it, as a bar of tabs that slides out: what one looks at is
/// that window.
fn strip(one: &Shown, behind: &[&Shown]) -> bool {
    let [x, y, width, height] = one.frame;
    one.title.trim().is_empty()
        && behind.iter().filter(|whole| whole.pid == one.pid).any(|whole| {
            let [left, top, wide, high] = whole.frame;
            let along = |same: bool, at: f64, edge: f64, thick: f64, long: f64, whole: f64| same && at <= edge && edge - at <= whole * STRIP && thick <= long * STRIP && thick <= whole * STRIP;
            along(x == left && width == wide, y, top, height, width, high) || along(y == top && height == high, x, left, width, height, wide)
        })
}

/// How large a picture is made of a window of this many pixels: no edge of it
/// longer than `longest`, and never larger than the window.
pub fn fitting(width: f64, height: f64, longest: usize) -> (usize, usize) {
    let part = (longest as f64 / width.max(height)).min(1.);
    let edge = |long: f64| ((long * part).round() as usize).max(1);
    (edge(width), edge(height))
}

/// Of a window's words go along at most so many letters.
pub const LETTERS: usize = 32_000;
/// They are read of at most so many parts of it, so deep in one another, and
/// for so long: what was read by then goes along.
const PARTS: usize = 10_000;
const LEVELS: usize = 512;
pub const PATIENCE: Duration = Duration::from_secs(3);
/// Of a text longer than this goes along what is in sight, where its app
/// tells what that is.
const LONG: usize = 8_000;

/// What goes along of a text that stands in one part of a window, a file or
/// all a shell said, where of it so many letters from there on are in sight,
/// each counted as UTF-16 counts it.
pub fn in_sight(text: &str, from: isize, count: isize) -> String {
    let (Ok(from), Ok(count)) = (usize::try_from(from), usize::try_from(count)) else { return text.to_owned() };
    if count == 0 || text.chars().nth(LONG).is_none() {
        return text.to_owned();
    }
    let mut at = 0;
    text.chars()
        .skip_while(|c| {
            let before = at < from;
            at += if before { c.len_utf16() } else { 0 };
            before
        })
        .scan(0, |taken, c| {
            *taken += c.len_utf16();
            (*taken <= count).then_some(c)
        })
        .collect()
}

/// A part of a window, as its app tells it to a screen reader.
pub trait Part: Sized {
    /// Whether it is a field for a password. Nothing of it goes along.
    fn secret(&self) -> bool;
    /// What it is called, and the words that stand in it.
    fn says(&self) -> Vec<String>;
    /// The parts in it, in their order.
    fn parts(&self) -> Vec<Self>;
}

/// The words of a window, from its top to its end, a line for each part that
/// says something and each thing said once. None where it says nothing.
pub fn words(window: impl Part, until: Instant) -> Option<String> {
    let (mut out, mut known, mut letters, mut read) = (String::new(), HashSet::new(), 0, 0);
    let mut next = vec![(window, 0)];
    'reading: while let Some((part, level)) = next.pop() {
        if read == PARTS || Instant::now() >= until {
            break;
        }
        read += 1;
        if part.secret() {
            continue;
        }
        for said in part.says() {
            let said: String = said.replace('\0', "").trim().chars().take(LETTERS).collect();
            if said.is_empty() || !known.insert(said.clone()) {
                continue;
            }
            if letters > 0 {
                out.push('\n');
                letters += 1;
            }
            let room = LETTERS.saturating_sub(letters);
            let whole = said.chars().count();
            out.extend(said.chars().take(room));
            letters += whole.min(room);
            if letters >= LETTERS {
                break 'reading;
            }
        }
        if level < LEVELS {
            next.extend(part.parts().into_iter().rev().map(|part| (part, level + 1)));
        }
    }
    let out = out.trim_end();
    (!out.is_empty()).then(|| out.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: i32 = 7;
    const NOTES: i32 = 40;
    const SHOP: i32 = 50;

    fn window(number: u32, pid: i32, title: &str, frame: [f64; 4]) -> Shown {
        Shown { number, pid, app: format!("App {pid}"), title: title.into(), layer: 0, alpha: 1., frame, kept: false }
    }

    fn found(windows: &[Shown], front: i32) -> Result<u32, Refused> {
        in_front(windows, Some((front, "Orbit")), OWN).map(|one| one.number)
    }

    #[test]
    fn it_is_the_first_window_of_the_app_that_has_the_keys_that_one_can_see() {
        let page = [0., 40., 1200., 800.];
        let windows = [
            window(1, SHOP, "Shop", page),
            Shown { layer: 25, ..window(2, NOTES, "Menu", page) },
            Shown { alpha: 0., ..window(3, NOTES, "Faded", page) },
            window(4, NOTES, "Nothing of it", [0., 0., 0., 800.]),
            window(5, NOTES, "Groceries", page),
            window(6, NOTES, "Other", page),
        ];
        assert_eq!(found(&windows, NOTES), Ok(5));
        assert_eq!(found(&windows, SHOP), Ok(1));
        // An app that shows none, and a screen that has none.
        assert_eq!(found(&windows, 60), Err(Refused::NoWindow(Some("Orbit".into()))));
        assert_eq!(in_front(&[], None, OWN), Err(Refused::NoWindow(None)));
    }

    #[test]
    fn with_this_app_in_front_it_is_the_window_right_behind_it() {
        let page = [0., 40., 1200., 800.];
        let windows = [window(1, OWN, "Moonship", page), Shown { layer: 25, ..window(2, SHOP, "Menu", page) }, window(3, NOTES, "Groceries", page), window(4, SHOP, "Shop", page)];
        assert_eq!(found(&windows, OWN), Ok(3));
        assert_eq!(in_front(&windows, None, OWN).map(|one| one.number), Ok(3));
        assert_eq!(found(&windows[..1], OWN), Err(Refused::NoWindow(None)));
    }

    #[test]
    fn what_an_app_lays_on_its_window_is_not_taken_for_it() {
        let page = [100., 80., 1000., 700.];
        // The sign of a window that is shown to others, a strip over its top
        // and one at its side.
        for over in [
            window(1, NOTES, "Window", [110., 90., 66., 20.]),
            window(1, NOTES, "", [100., 80., 1000., 40.]),
            window(1, NOTES, " ", [100., 40., 1000., 40.]),
            window(1, NOTES, "", [40., 80., 60., 700.]),
        ] {
            assert_eq!(found(&[over, window(2, NOTES, "Groceries", page)], NOTES), Ok(2));
        }
        // A window of its own is one, thin or not, where it has a name, no
        // edge in common with what is behind it, or is as large as it.
        for own in [
            window(1, NOTES, "Search", [100., 80., 1000., 40.]),
            window(1, NOTES, "", [200., 80., 500., 40.]),
            window(1, NOTES, "", [100., 80., 1000., 400.]),
            window(1, NOTES, "Window", [110., 90., 600., 400.]),
        ] {
            assert_eq!(found(&[own, window(2, NOTES, "Groceries", page)], NOTES), Ok(1));
        }
        // The window behind the strip is another app's: it is no strip of it.
        assert_eq!(in_front(&[window(1, NOTES, "", [100., 80., 1000., 40.]), window(2, SHOP, "Shop", page)], None, OWN).map(|one| one.number), Ok(1));
    }

    #[test]
    fn a_window_its_app_keeps_to_itself_is_said_to_be_so_and_not_the_next_one() {
        let page = [0., 40., 1200., 800.];
        let windows = [Shown { kept: true, ..window(1, NOTES, "Vault", page) }, window(2, NOTES, "Groceries", page)];
        assert_eq!(found(&windows, NOTES), Err(Refused::Kept("App 40".into())));
    }

    #[test]
    fn a_picture_is_as_large_as_its_window_up_to_a_point() {
        assert_eq!(fitting(1200., 800., 2_576), (1200, 800));
        assert_eq!(fitting(5120., 2880., 2_576), (2_576, 1_449));
        assert_eq!(fitting(1000., 4000., 2_000), (500, 2_000));
        assert_eq!(fitting(4000., 0.4, 2_000), (2_000, 1));
        assert_eq!(fitting(0., 0., 2_000), (1, 1));
    }

    #[test]
    fn of_a_very_long_text_goes_along_what_is_in_sight() {
        let short = "ab\u{1f355}cd";
        assert_eq!(in_sight(short, 2, 2), short);
        // The pizza counts as two, as macOS counts it.
        let long = format!("ab\u{1f355}cd{}", "x".repeat(LONG));
        assert_eq!(in_sight(&long, 2, 4), "\u{1f355}cd");
        assert_eq!(in_sight(&long, 4, 3), "cdx");
        assert_eq!(in_sight(&long, 1, 1), "b");
        assert_eq!(in_sight(&long, LONG as isize + 4, 900), "xx");
        // Nothing told of what is in sight, or nonsense: all of it.
        for (from, count) in [(0, 0), (-1, 5), (3, -1)] {
            assert_eq!(in_sight(&long, from, count), long);
        }
    }

    #[derive(Clone, Default)]
    struct Made {
        says: Vec<String>,
        secret: bool,
        parts: Vec<Made>,
        slow: Duration,
    }

    impl Part for Made {
        fn secret(&self) -> bool {
            std::thread::sleep(self.slow);
            self.secret
        }
        fn says(&self) -> Vec<String> {
            assert!(!self.secret, "a field for a password was read");
            self.says.clone()
        }
        fn parts(&self) -> Vec<Made> {
            assert!(!self.secret, "what is in a field for a password was read");
            self.parts.clone()
        }
    }

    fn part(says: &[&str], parts: Vec<Made>) -> Made {
        Made { says: says.iter().map(|said| (*said).to_owned()).collect(), parts, ..Made::default() }
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(60)
    }

    #[test]
    fn the_words_of_a_window_are_told_from_its_top_each_once_and_a_password_never() {
        let secret = Made { says: vec!["hunter2".into()], secret: true, parts: vec![part(&["hunter2"], vec![])], ..Made::default() };
        let window = part(
            &["Alışveriş", ""],
            vec![part(&["Name", "  Ada\0 "], vec![part(&["İki elma\nüç armut"], vec![])]), secret, part(&["Name", "Save"], vec![]), part(&["Ada"], vec![part(&["Cancel"], vec![])])],
        );
        assert_eq!(words(window, soon()).as_deref(), Some("Alışveriş\nName\nAda\nİki elma\nüç armut\nSave\nCancel"));
        assert_eq!(words(part(&["", " \0 "], vec![part(&[], vec![])]), soon()), None);
    }

    #[test]
    fn a_window_that_says_very_much_is_told_up_to_a_point() {
        let long = "ş".repeat(20_000);
        let other = "ğ".repeat(20_000);
        let told = words(part(&[&long, &other, "the end"], vec![]), soon()).unwrap();
        assert_eq!((told.chars().count(), told.contains('\n'), told.contains("the end")), (LETTERS, true, false));
        assert_eq!(told.chars().filter(|c| *c == 'ğ').count(), LETTERS - 20_001);
        // Only so many parts are read, as of a list without an end, and only so
        // deep.
        let many = |at: usize| match at {
            5 => "early",
            _ if at == PARTS + 40 => "late",
            _ => "",
        };
        let many = part(&["top"], (0..PARTS + 50).map(|at| part(&[many(at)], vec![])).collect());
        assert_eq!(words(many, soon()).as_deref(), Some("top\nearly"));
        let mut deep = part(&["bottom"], vec![]);
        for level in (0..LEVELS as u32 + 10).rev() {
            deep = part(&[&format!("{level}")], vec![deep]);
        }
        assert_eq!(words(deep, soon()).unwrap().lines().last(), Some(LEVELS.to_string().as_str()));
    }

    #[test]
    fn an_app_that_is_slow_to_tell_is_waited_for_only_so_long() {
        let slow = |says: &str| Made { slow: Duration::from_millis(60), ..part(&[says], vec![]) };
        let window = Made { parts: vec![slow("one"), slow("two"), slow("three"), slow("four"), slow("five"), slow("six"), slow("seven"), slow("eight")], ..part(&["top"], vec![]) };
        let begun = Instant::now();
        let told = words(window, begun + Duration::from_millis(100)).unwrap();
        assert!(told.starts_with("top\none") && !told.contains("eight"), "{told}");
        assert!(begun.elapsed() < Duration::from_millis(400));
    }
}
