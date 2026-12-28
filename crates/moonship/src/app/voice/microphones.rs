//! The microphones a person chose, in the order they are used: the first
//! that is connected hears them. The one chosen last in the menu of Settings
//! goes before the others, which stay for when it is not there. None chosen
//! is the system's own.
use super::Known;
use crate::app::text_field::visible;

/// As many as are kept.
pub const MOST: usize = 8;

const PLACES: [&str; MOST] = ["First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth"];

/// What the settings hold, a line each: a microphone's name and its lasting
/// id, `Desk = AppleUSBAudioEngine:…`, or that id alone.
fn read(line: &str) -> (&str, &str) {
    line.rsplit_once(" = ").map_or((line, line), |(name, id)| (id.trim(), name.trim()))
}

/// The ids chosen, the first to be used first.
pub fn ids(lines: &str) -> Vec<String> {
    lines.lines().map(|line| read(line).0.to_owned()).collect()
}

/// The line of one, with its name where the id does not say it, so that one
/// that is not connected is known again.
fn line(id: &str, name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() || matches!(c, '=' | '#') { ' ' } else { c }).collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name == id { id.to_owned() } else { format!("{name} = {id}") }
}

/// The list once `id` was chosen: before the others.
fn chosen(lines: &str, id: &str, name: &str) -> String {
    let others = lines.lines().filter(|line| read(line).0 != id).map(str::to_owned);
    std::iter::once(line(id, name)).chain(others).take(MOST).collect::<Vec<_>>().join("\n")
}

/// One microphone in the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    pub name: String,
    pub holds: bool,
    /// Its place among those chosen, and whether it is not there.
    pub says: String,
    /// The list once it was chosen.
    pub value: String,
}

/// What the menu offers: the system's own, those chosen in their order, and
/// the others.
pub fn menu(known: &Known, lines: &str) -> [Vec<Offered>; 3] {
    let there = |id: &str| known.microphones.iter().find(|(of, _)| of == id).map(|(_, name)| name.as_str());
    let mine: Vec<(&str, &str)> = lines.lines().map(read).collect();
    let several = mine.len() > 1;
    let ours = mine.iter().enumerate().map(|(at, (id, name))| {
        // Nothing known is nothing missing: they are listed beside the window.
        let gone = there(id).is_none() && !known.microphones.is_empty();
        let place = several.then(|| PLACES.get(at).copied()).flatten();
        let says = [place, gone.then_some("Not connected")].into_iter().flatten().collect::<Vec<_>>().join(", ");
        Offered { name: visible(there(id).unwrap_or(name)), holds: true, says, value: chosen(lines, id, there(id).unwrap_or(name)) }
    });
    let others = known.microphones.iter().filter(|(id, _)| !mine.iter().any(|(of, _)| of == id));
    [
        vec![Offered { name: "The system's own".into(), holds: mine.is_empty(), says: String::new(), value: String::new() }],
        ours.collect(),
        others.map(|(id, name)| Offered { name: visible(name), holds: false, says: String::new(), value: chosen(lines, id, name) }).collect(),
    ]
}

/// What the control shows: the one that hears now, or the first where none
/// of them is there.
pub fn label(known: &Known, lines: &str) -> String {
    let mine: Vec<(&str, &str)> = lines.lines().map(read).collect();
    let now = mine.iter().find_map(|(id, _)| known.microphones.iter().find(|(of, _)| of == id));
    match (now, mine.first()) {
        (Some((_, name)), _) => visible(name),
        (None, Some((_, name))) if known.microphones.is_empty() => visible(name),
        (None, Some((_, name))) => format!("{} (not connected)", visible(name)),
        (None, None) => "The system's own".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(there: &[(&str, &str)]) -> Known {
        Known { microphones: there.iter().map(|(id, name)| ((*id).to_owned(), (*name).to_owned())).collect(), ..Known::default() }
    }

    #[test]
    fn the_one_chosen_last_comes_first_and_the_others_stay_for_when_it_is_not_there() {
        let mut lines = String::new();
        for (press, stands) in [
            ("usb:7,1", "Desk = usb:7,1"),
            ("built-in", "MacBook = built-in\nDesk = usb:7,1"),
            ("Headset", "Headset\nMacBook = built-in\nDesk = usb:7,1"),
            ("usb:7,1", "Desk = usb:7,1\nHeadset\nMacBook = built-in"),
            ("usb:7,1", "Desk = usb:7,1\nHeadset\nMacBook = built-in"),
        ] {
            let name = [("usb:7,1", "Desk"), ("built-in", "MacBook")].into_iter().find(|(id, _)| *id == press).map_or(press, |(_, name)| name);
            lines = chosen(&lines, press, name);
            assert_eq!(lines, stands, "{press}");
        }
        assert_eq!(ids("Desk = usb:7,1\nHeadset"), ["usb:7,1", "Headset"]);
        // A name that would not come back as it is loses what would part it.
        assert_eq!(line("x", "A = #1\tmicrophone "), "A 1 microphone = x");
        let many = (0..12).fold(String::new(), |lines, n| chosen(&lines, &format!("m{n}"), ""));
        assert_eq!((many.lines().count(), many.lines().next()), (MOST, Some("m11")), "the oldest go");
    }

    #[test]
    fn the_menu_says_the_place_of_each_and_which_are_not_there() {
        let known = known(&[("built-in", "MacBook Microphone"), ("usb:7,1", "Desk"), ("cam", "Camera")]);
        let said = |lines: &str| menu(&known, lines).map(|part| part.into_iter().map(|one| format!("{}{} | {}", if one.holds { "+" } else { "" }, one.name, one.says)).collect::<Vec<_>>());
        assert_eq!(said(""), [vec!["+The system's own | "], vec![], vec!["MacBook Microphone | ", "Desk | ", "Camera | "]]);
        assert_eq!(said("Desk = usb:7,1"), [vec!["The system's own | "], vec!["+Desk | "], vec!["MacBook Microphone | ", "Camera | "]], "one alone needs no place");
        assert_eq!(
            said("Headset = 00-11:input\nDesk = usb:7,1\nMacBook = built-in"),
            [vec!["The system's own | "], vec!["+Headset | First, Not connected", "+Desk | Second", "+MacBook Microphone | Third"], vec!["Camera | "]]
        );
        for (lines, shows) in [
            ("", "The system's own"),
            ("Desk = usb:7,1", "Desk"),
            ("Headset = 00-11:input\nMacBook = built-in", "MacBook Microphone"),
            ("Headset = 00-11:input", "Headset (not connected)"),
        ] {
            assert_eq!(label(&known, lines), shows, "{lines:?}");
        }
        assert_eq!(label(&Known::default(), "Headset = 00-11:input"), "Headset", "not yet known, none is missing");
        assert_eq!(menu(&Known::default(), "a\nb")[1][0].says, "First");
    }
}
