//! The small bar at words chosen in a conversation with the pointer (0.53):
//! Add to Chat quotes them in the message, Ask on the Side takes them into a
//! question beside the chat, and Copy copies them. It comes once the button
//! was let go a moment ago, over the words and never on those under them,
//! and is away while the conversation scrolls. A right click on the words has
//! the same as a menu, with their keys: that takes the bar's place, as only
//! one of them stands at a time (0.55).

use super::view::{Frame, Hit, Point, Talk, Want, text_left, text_top, words_in, x_at};
use crate::app::{
    card::{self, Paint},
    glyphs::Style,
    menus::Command,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// How long after the last move it comes, so that it is not in the way of a
/// double click or of a choice that goes on.
const COMES: Duration = Duration::from_millis(300);
/// How high it is, how far from the words, and the room beside a button's.
const HIGH: f64 = 30.;
const AIR: f64 = 6.;
const SIDE: f64 = 11.;

/// What a button of it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Quote,
    Aside,
    Copy,
}

impl Does {
    fn name(self) -> &'static str {
        match self {
            Does::Quote => "Add to Chat",
            Does::Aside => "Ask on the Side",
            Does::Copy => "Copy",
        }
    }

    /// What its row of the menu is told by.
    fn key(self) -> &'static str {
        match self {
            Does::Quote => "@add-to-chat",
            Does::Aside => "@aside",
            Does::Copy => "@copy",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Does::Quote if cfg!(target_os = "linux") => "Quote these words in the message (Ctrl+Shift+L)",
            Does::Quote => "Quote these words in the message (⇧⌘L)",
            Does::Aside => "Ask about these words beside the chat; its agent does not hear of it",
            Does::Copy if cfg!(target_os = "linux") => "Copy (Ctrl+C)",
            Does::Copy => "Copy (⌘C)",
        }
    }
}

/// Since when the words chosen stand still, and whether it shows.
#[derive(Debug, Default)]
pub struct ChosenBar {
    since: Option<Instant>,
    shows: bool,
}

/// Where it stands in `feed` for words from `first` to `last`, both in pixels:
/// over them, else under them, else at the top of what is seen of them.
fn stands(feed: Rect, first: Rect, last: Rect, (width, height, air): (i32, i32, i32)) -> Option<Rect> {
    let bottom = feed.y + feed.height;
    if last.y + last.height <= feed.y || first.y >= bottom || feed.height < height + 2 * air {
        return None;
    }
    let (over, under) = (first.y - air - height, last.y + last.height + air);
    let (y, line) = if over >= feed.y + air {
        (over, first)
    } else if under + height + air <= bottom {
        (under, last)
    } else {
        (feed.y + air, first)
    };
    let most = (feed.x + feed.width - air - width).max(feed.x + air);
    Some(Rect { x: crate::between(line.x + (line.width - width) / 2, feed.x + air, most), y, width, height })
}

impl Talk {
    /// Words were chosen, or the conversation moved under those that are: it
    /// comes once that rests.
    pub(super) fn chosen_rests(&mut self) {
        self.chosen_bar = ChosenBar { since: Some(Instant::now()), shows: false };
        self.waker.wake_after(COMES + Duration::from_millis(5));
    }

    /// The same where it was there or on its way.
    pub(super) fn chosen_moved(&mut self) {
        if self.chosen_bar.since.is_some() {
            self.chosen_rests();
        }
    }

    /// At a wake: whether it is to be drawn now.
    pub(super) fn chosen_comes(&mut self) -> bool {
        let Some(since) = self.chosen_bar.since.filter(|_| !self.chosen_bar.shows) else { return false };
        if self.selection.is_none() {
            self.chosen_bar = ChosenBar::default();
            return false;
        }
        match COMES.checked_sub(since.elapsed()).filter(|left| !left.is_zero()) {
            Some(left) => {
                self.waker.wake_after(left + Duration::from_millis(5));
                false
            }
            None => {
                self.chosen_bar.shows = true;
                true
            }
        }
    }

    /// What it offers: a question on the side where the agent can be asked
    /// one from here.
    fn chosen_offers(&self) -> Vec<Does> {
        let answered = || self.conv.items.iter().any(|item| item.kind == "turn" && item.j.get("end").is_some());
        let aside = !self.inner && self.can("side") && super::takeback::side_of(&self.conv).is_none() && answered();
        [(self.inner || !self.fieldless()).then_some(Does::Quote), aside.then_some(Does::Aside), Some(Does::Copy)].into_iter().flatten().collect()
    }

    /// The line of the conversation that `point` is in, in pixels, from the
    /// letter there on or up to it.
    fn chosen_line_at(&self, frame: &Frame, origin: f64, point: &Point, (from, to): (usize, usize)) -> Option<Rect> {
        let row = self.built.as_ref()?.1.rows.get(point.row)?;
        let at = |x: f64, y: f64, width: f64, height: f64| {
            let px = |v: f64| (v * frame.scale).round() as i32;
            Rect { x: frame.column.x + px(row.x + x), y: px(origin + row.y + y), width: px(width), height: px(height) }
        };
        let Some(line) = words_in(row).and_then(|laid| laid.lines.get(point.line)) else { return Some(at(0., 0., row.width, row.height)) };
        let (left, right) = (x_at(line, from), x_at(line, to));
        Some(at(text_left(row) + left, (text_top(row) + line.y).min(row.height), (right - left).max(0.), line.height))
    }

    /// Whether a right click at a point is about the words chosen: on them, or
    /// beside them where nothing else is meant.
    pub(super) fn about_chosen(&mut self, frame: &Frame, hit: Option<&Hit>, y: f64) -> bool {
        let Some((a, b)) = self.selection.clone().filter(|(a, b)| a != b) else { return false };
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        match hit {
            Some(Hit::Text(point)) => a <= *point && *point <= b,
            Some(Hit::Chosen(_)) => true,
            Some(_) => false,
            None => {
                let (height, _) = self.settle(frame);
                let origin = self.origin(frame, height);
                let line = |point: &Point| self.chosen_line_at(frame, origin, point, (0, usize::MAX));
                line(&a).zip(line(&b)).is_some_and(|(first, last)| y >= f64::from(first.y) && y < f64::from(last.y + last.height))
            }
        }
    }

    /// The menu of the words chosen: what the bar has, which it stands for from
    /// then on.
    pub(super) fn chosen_menu(&mut self) -> Vec<(String, bool, String)> {
        let lines = self.chosen_offers().into_iter().map(|does| (String::new(), false, does.key().to_owned())).collect();
        self.chosen_bar = ChosenBar::default();
        lines
    }

    /// Where it and its buttons stand, while it shows.
    fn chosen_places(&self, frame: &Frame, height: f64) -> Option<(Rect, Vec<(Does, Rect)>)> {
        if !self.chosen_bar.shows || self.selecting() {
            return None;
        }
        let (a, b) = self.selection.as_ref().filter(|(a, b)| a != b)?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let origin = self.origin(frame, height);
        let one = (a.row, a.line) == (b.row, b.line);
        let first = self.chosen_line_at(frame, origin, a, (a.char, if one { b.char } else { usize::MAX }))?;
        let last = self.chosen_line_at(frame, origin, b, (if one { a.char } else { 0 }, b.char))?;
        let wide = |does: &Does| frame.px(Style::Note.wide(does.name()) + 2. * SIDE);
        let offers = self.chosen_offers();
        let edge = frame.px(3.);
        let width = offers.iter().map(wide).sum::<i32>() + 2 * edge;
        let bar = stands(frame.feed, first, last, (width, frame.px(HIGH), frame.px(AIR)))?;
        let mut x = bar.x + edge;
        let buttons = offers
            .into_iter()
            .map(|does| {
                let r = Rect { x, y: bar.y + edge, width: wide(&does), height: bar.height - 2 * edge };
                x += r.width;
                (does, r)
            })
            .collect();
        Some((bar, buttons))
    }

    /// What of it is at a point: its ground is none of the words under it.
    pub(super) fn chosen_at(&self, frame: &Frame, height: f64, x: f64, y: f64) -> Option<Option<Hit>> {
        let (bar, buttons) = self.chosen_places(frame, height)?;
        bar.contains(x, y).then(|| buttons.into_iter().find(|(_, r)| r.contains(x, y)).map(|(does, _)| Hit::Chosen(does)))
    }

    pub(super) fn chosen_does(&mut self, does: Does) {
        self.chosen_bar = ChosenBar::default();
        match does {
            Does::Quote => self.wants.push(Want::Command(self.terminal, Command::AddToChat)),
            Does::Aside => self.wants.push(Want::Command(self.terminal, Command::AskOnTheSide)),
            Does::Copy => {
                let copied = self.copied();
                self.wants.extend(copied.map(Want::Words));
            }
        }
    }

    pub(super) fn paint_chosen(&self, frame: &Frame, height: f64, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some((bar, buttons)) = self.chosen_places(frame, height) else { return };
        card::small(bar, 8., frame.scale, t, p.marks);
        for (k, (does, r)) in buttons.iter().enumerate() {
            if self.hover == Some(Hit::Chosen(*does)) {
                p.fill(*r, 6., t.chrome.hover);
            }
            if k > 0 {
                p.fill(Rect { y: r.y + r.height / 4, width: 1, height: r.height / 2, ..*r }, 0., t.chrome.rule);
            }
            p.text(*r, does.name(), Style::Note, Align::Center, t.chrome.label);
        }
    }

    pub(super) fn describe_chosen(&self, frame: &Frame, height: f64, out: &mut String) {
        for (does, r) in self.chosen_places(frame, height).into_iter().flat_map(|(_, buttons)| buttons) {
            let _ = writeln!(out, "talk-chosen {} {} {} {} {} {}", self.terminal, r.x, r.y, r.width, r.height, does.name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stands_over_the_words_else_under_them_and_in_the_feed() {
        let feed = Rect { x: 100, y: 50, width: 600, height: 400 };
        let size = (180, 30, 6);
        let line = |x, y, width| Rect { x, y, width, height: 20 };
        // Over one line, in the middle of what is chosen.
        assert_eq!(stands(feed, line(300, 200, 100), line(300, 200, 100), size), Some(Rect { x: 260, y: 164, width: 180, height: 30 }));
        // Under it where there is no room over it, and within the feed.
        assert_eq!(stands(feed, line(110, 60, 20), line(110, 60, 20), size), Some(Rect { x: 106, y: 86, width: 180, height: 30 }));
        assert_eq!(stands(feed, line(690, 200, 8), line(690, 200, 8), size).unwrap().x, 514);
        // More than is in sight: at the top of that. Out of sight: nowhere.
        assert_eq!(stands(feed, line(110, -500, 20), line(110, 900, 20), size).unwrap().y, 56);
        assert_eq!(stands(feed, line(110, 900, 20), line(110, 920, 20), size), None);
        assert_eq!(stands(feed, line(110, -90, 20), line(110, 0, 20), size), None);
    }

    /// The box under a command that was opened is text like an answer: words of
    /// it are chosen, by the letter and by the word, and go to the clipboard.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_a_command_ran_and_printed_is_chosen_where_it_stands() {
        use crate::app::talk::feed::Body;
        use crate::app::talk::stops::tests::drawn::{with, with_items};
        let printed = "219 [\\u0027_id\\u0027]\\nsee https://example.com/orbit/README.md for the setup";
        let mut talk = with_items(&format!(r#"{{"id":"u","kind":"user","at":1,"state":"sent","text":"Look"}},{{"id":"t","kind":"turn","at":2,"began":1000}},{{"id":"s","kind":"step","turn":"t","at":3,"verb":"run","title":"Ran","what":"cat notes.md\necho","out":"{printed}","state":"done","exit":0}}"#));
        talk.press(&Hit::Act(crate::app::talk::feed::Act::Step("s".into())));
        let at = |talk: &mut Talk, words: &str, char: usize| {
            with(talk, |talk, frame| {
                let (height, _) = talk.settle(frame);
                let origin = talk.origin(frame, height);
                let (k, row) = talk.built.as_ref().unwrap().1.rows.iter().enumerate().find(|(_, row)| matches!(row.body, Body::Box { .. })).expect("a box");
                let laid = words_in(row).unwrap();
                let line = laid.lines.iter().find(|line| crate::app::talk::feed::line_text(line).contains(words)).unwrap_or_else(|| panic!("{words}: {laid:?}"));
                let from = crate::app::talk::feed::line_text(line).find(words).unwrap() + char;
                let x = f64::from(frame.column.x) + (row.x + text_left(row) + line.x + x_at(line, from) + 0.5) * frame.scale;
                let y = (origin + row.y + text_top(row) + line.y + line.height / 2.) * frame.scale;
                let hit = talk.hit(frame, x, y);
                assert!(matches!(&hit, Some(Hit::Text(point)) if point.row == k), "{words}: {hit:?}");
                (hit, x, y)
            })
        };
        // From a letter of the command to one of what it printed.
        let (from, ..) = at(&mut talk, "notes.md", 0);
        let (to, x, y) = at(&mut talk, "_id", 3);
        talk.mouse_down(from, false, 1);
        assert!(with(&mut talk, |talk, frame| talk.mouse_drag(frame, x, y)));
        talk.mouse_up(to);
        assert_eq!(talk.copied().unwrap().text, "notes.md\necho\n219 ['_id");
        // The second click takes the word there, the third its line.
        let (hit, ..) = at(&mut talk, "README", 2);
        talk.mouse_down(hit.clone(), false, 2);
        talk.mouse_up(hit.clone());
        assert!(talk.copied().unwrap().text.ends_with("README.md"), "{:?}", talk.copied().unwrap().text);
        talk.mouse_down(hit.clone(), false, 3);
        talk.mouse_up(hit.clone());
        assert_eq!(talk.copied().unwrap().text, "see https://example.com/orbit/README.md for the setup");
        // A right click on them is about them; a press beside lets go.
        assert!(with(&mut talk, |talk, frame| talk.about_chosen(frame, hit.as_ref(), y)));
        talk.mouse_down(hit.clone(), false, 1);
        talk.mouse_up(hit);
        assert!(talk.copied().is_none());
    }

    /// A chat can be made by itself on Linux alone.
    #[cfg(target_os = "linux")]
    #[test]
    fn it_comes_once_the_choice_rests_and_goes_as_it_did_its_work() {
        use crate::app::talk::stops::tests::drawn::{answered, with};
        let mut talk = answered();
        talk.select_all();
        let said = |talk: &mut Talk| {
            let mut said = String::new();
            with(talk, |talk, frame| {
                let (height, _) = talk.settle(frame);
                talk.describe_chosen(frame, height, &mut said);
            });
            said
        };
        assert_eq!(said(&mut talk), "");
        talk.chosen_rests();
        assert!(!talk.chosen_comes() && said(&mut talk).is_empty());
        talk.chosen_bar.since = Instant::now().checked_sub(COMES);
        assert!(talk.chosen_comes() && !talk.chosen_comes());
        let bar = said(&mut talk);
        assert!(bar.contains(" Add to Chat\n") && bar.ends_with(" Copy\n"), "{bar}");
        talk.wants.clear();
        talk.chosen_does(Does::Quote);
        assert!(matches!(talk.wants[..], [Want::Command(_, Command::AddToChat)]));
        assert_eq!(said(&mut talk), "");
        // A right click on them has the same as a menu, in the bar's place.
        talk.chosen_rests();
        talk.chosen_bar.shows = true;
        let menu: Vec<String> = talk.chosen_menu().into_iter().map(|(_, _, key)| key).collect();
        assert_eq!((menu.first().map(String::as_str), menu.last().map(String::as_str)), (Some("@add-to-chat"), Some("@copy")));
        assert_eq!(said(&mut talk), "");
        assert!(!talk.chosen_comes());
        // Words no longer chosen take it along.
        talk.chosen_rests();
        talk.selection = None;
        assert!(!talk.chosen_comes() && talk.chosen_bar.since.is_none());
    }
}
