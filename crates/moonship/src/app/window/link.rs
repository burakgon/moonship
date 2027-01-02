//! While the computer in front does not answer: its Terminals stay as they
//! were last seen, faded, and a word says what goes on and leads back: at the
//! foot of the work, or over the field of a chat, whose own buttons it would
//! lie over there. It says so too where nothing was seen of it yet, as the App
//! opens (ADR-0094).
use super::*;
use crate::app::{
    card::{self, Paint},
    computers::TRY_AGAIN,
    connection::{Offers, Said, Why},
    icons::Icon,
    look,
    renderer::Align,
    talk::model::Host,
    tasks_page::lines_of,
};

/// A break shorter than this is over before it could be read.
const SAY_AFTER: Duration = Duration::from_millis(700);
/// How much of a screen that is out of date gives way to the window.
const FADE: u8 = 0x8c;
/// What each line after the first adds to a card at the foot of the work, in
/// points, and the most it has.
pub(super) const LINE: f64 = 18.;
const LINES: usize = 4;
/// What the person gives to somebody who can help, and how long it is said
/// that they have it.
const COPY_DETAILS: &str = "Copy Details";
const COPIED: &str = "Copied";
const COPIED_FOR: Duration = Duration::from_millis(1600);
/// After how long a Core is asked again what it is.
const ASKED_AGAIN: Duration = Duration::from_secs(1);

struct Word {
    card: Rect,
    button: Option<(Rect, Leads)>,
    label: &'static str,
    says: String,
    lines: Vec<String>,
}

/// What its button does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leads {
    /// Connects again, or begins what ended.
    Back,
    /// Asks for the tabs again now.
    Tabs,
    /// Copies what was tried, and what came of it.
    Details,
    /// Ends the program behind the window that hangs: another begins.
    Anew,
}

/// What the window said last of the computer in front not being there yet,
/// and when it has something else to say.
#[derive(Default)]
pub(super) struct Unreached {
    said: Option<(Said, Offers)>,
    wakes: Option<Instant>,
    details: Option<mpsc::Receiver<String>>,
    copied: Option<Instant>,
    /// It said that the Core keeps ending, and the one that came up after all
    /// did not say yet what it is.
    kept_ending: bool,
    /// Its answer to that.
    runs: Option<mpsc::Receiver<Option<String>>>,
    /// Its card has a mark that turns, as it was drawn last.
    turns: std::cell::Cell<bool>,
}

impl Unreached {
    fn says(&mut self, said: Option<(Said, Offers)>) {
        self.kept_ending |= matches!(said, Some((Said::Why(Why::Ends), _)));
        self.said = said;
    }

    /// Whether the Core is to be asked what it is: one is there after others
    /// that kept ending, whatever else was the matter in between.
    fn asks(&self) -> bool {
        self.kept_ending && self.runs.is_none() && !matches!(self.said, Some((Said::Why(_), _)))
    }
}

/// Begins what ended.
const START_AGAIN: &str = "Start Again";
/// Begins another in the place of what hangs, and what is said beside that.
const START_IT_AGAIN: &str = "Start It Again";
const HANGS: &str = "Moonship’s background program does not answer. Your programs run on";

/// What is said of a computer that Moonship reaches again by itself, and the
/// button for one who will not wait.
pub(super) fn retrying(name: &str) -> (String, Option<&'static str>) {
    (format!("{name} does not answer. Retrying…"), Some(TRY_AGAIN))
}

impl Viewer {
    /// Follows whether the computer in front answers. Once that was said not
    /// to, it stands until its Terminals here take keys again, which is a
    /// moment after its list comes.
    pub(super) fn tend_link(&mut self, view: View) {
        let comes = |pane: &Pane| lock(&pane.live).comes_back();
        if !self.connection.disconnected() && !(self.is_lost() && self.panes.iter().any(comes)) {
            if self.lost.take().is_some() {
                view.request_frame();
            }
        } else if self.lost.is_none() {
            self.lost = Some(Instant::now());
            view.waker().wake_after(SAY_AFTER + Duration::from_millis(1));
        } else {
            view.request_frame();
        }
        self.tend_unreached(view);
    }

    /// Follows what is said of a computer that is not there yet.
    fn tend_unreached(&mut self, view: View) {
        let (said, (offers, next)) = (self.connection.not_yet(), self.connection.not_yet_offers());
        let said = said.map(|said| (said, offers));
        match self.unreached.runs.as_ref().map(mpsc::Receiver::try_recv) {
            None | Some(Err(mpsc::TryRecvError::Empty)) => {}
            Some(told) => {
                self.unreached.runs = None;
                if let Ok(why) = told {
                    self.unreached.kept_ending = false;
                    if let Some(why) = why {
                        self.toast(view, None, why, None);
                    }
                }
            }
        }
        if self.unreached.said != said {
            view.request_frame();
            self.unreached.says(said);
        }
        if self.unreached.asks() {
            self.ask_what_runs(view);
        }
        let now = Instant::now();
        if let Some(left) = next
            && self.unreached.wakes.is_none_or(|at| at <= now || at > now + left)
        {
            let left = left + Duration::from_millis(1);
            self.unreached.wakes = Some(now + left);
            view.waker().wake_after(left);
        }
        if let Some(details) = self.unreached.details.as_ref().and_then(|details| details.try_recv().ok()) {
            self.unreached.details = None;
            if view.set_pasteboard_text(&details).is_ok() {
                self.unreached.copied = Some(now);
                view.waker().wake_after(COPIED_FOR + Duration::from_millis(1));
                view.request_frame();
            }
        }
        if self.unreached.copied.take_if(|at| at.elapsed() >= COPIED_FOR).is_some() {
            view.request_frame();
        }
    }

    /// A press on what needs the computer in front: where something is in the
    /// way that is said at once. Whether nothing can come of it now.
    pub(super) fn pressed_unreached(&mut self, view: View) -> bool {
        let said = self.connection.not_yet_for_a_press();
        if said.is_some() {
            self.tend_unreached(view);
        }
        matches!(said, Some(Said::Why(_)))
    }

    /// One came up after all. Where that is another than the one that kept
    /// ending it says so (ADR-0092), and whoever read of that reads this.
    fn ask_what_runs(&mut self, view: View) {
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (self.connection.clone(), view.waker());
        self.unreached.runs = Some(rx);
        std::thread::spawn(move || {
            match route.what_runs() {
                Ok(why) => _ = tx.send(why),
                // It is at work with what it begins with, or gone again: it is
                // asked once more.
                Err(_) => {
                    std::thread::sleep(ASKED_AGAIN);
                    drop(tx);
                }
            }
            waker.wake();
        });
    }

    /// What was tried is gathered beside the window: files are read for it.
    pub(super) fn copy_details(&mut self, view: View) {
        let (tx, rx) = mpsc::channel();
        let (route, waker) = (self.connection.clone(), view.waker());
        self.unreached.details = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(route.details());
            waker.wake();
        });
    }

    /// Whether its mark turns, for as long as the card is in sight.
    pub(super) fn link_turns(&self) -> bool {
        self.unreached.turns.get()
    }

    pub(super) fn is_lost(&self) -> bool {
        self.lost.is_some_and(|since| since.elapsed() >= SAY_AFTER)
    }

    /// Whether the computer in front comes back at a person's word alone. The
    /// main window looks after the computers, and knows it for the others.
    fn link_waits(&self) -> bool {
        match self.main() {
            true => self.fleet.waits(&self.connection),
            false => windows::connected(self.connection.name()) == Some(false),
        }
    }

    /// What is said of the computer in front while it does not answer, and
    /// the button that leads back to it, at once where that goes on by itself.
    pub(super) fn lost_word(&self) -> Option<(String, Option<&'static str>)> {
        self.says_lost().map(|(says, button)| (says, button.map(|(label, _)| label)))
    }

    fn says_lost(&self) -> Option<(String, Option<(&'static str, Leads)>)> {
        let back = |(says, label): (String, Option<&'static str>)| (says, label.map(|label| (label, Leads::Back)));
        let unreached = self.unreached.said.as_ref().filter(|_| self.connection.identity_notice().is_none());
        if self.is_lost() {
            match self.connection.host() {
                Some(host) if self.link_waits() => return Some((format!("{} is not connected", host.name), Some(("Connect", Leads::Back)))),
                Some(host) => return Some(back(retrying(&host.name))),
                None => match (self.ended_word(), unreached) {
                    // It does not begin: why not, where that is known.
                    (Some((_, true)), Some((said @ Said::Why(_), _))) => return Some((said.to_string(), Some((START_AGAIN, Leads::Back)))),
                    (Some((says, button)), _) => return Some((says.to_owned(), button.then_some((START_AGAIN, Leads::Back)))),
                    (None, _) => {}
                },
            }
        }
        let (said, offers) = unreached?;
        Some(match (self.connection.host(), said) {
            (Some(host), Said::Why(_)) => back(retrying(&host.name)),
            (_, Said::Refused(_)) => (said.to_string(), Some((TRY_AGAIN, Leads::Tabs))),
            _ => match offers {
                Offers::Nothing => (said.to_string(), None),
                Offers::Details => (said.to_string(), Some((if self.unreached.copied.is_some() { COPIED } else { COPY_DETAILS }, Leads::Details))),
                Offers::Anew => (HANGS.to_owned(), Some((START_IT_AGAIN, Leads::Anew))),
            },
        })
    }

    /// Whether nothing of the window's own lies over the work, and so over
    /// its chats.
    pub(super) fn chats_in_sight(&self) -> bool {
        !self.starting.writing() && self.changes.is_none() && self.files.is_none() && !self.page_in_front()
    }

    /// Where a card this wide and high says something over the work: in its
    /// middle at the foot, and over the field of a chat that has that place.
    pub(super) fn at_foot(&self, width: i32, height: i32) -> Rect {
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let main = self.main_workspace();
        let card = Rect { x: main.x + (main.width - width) / 2, y: main.y + main.height - height - px(16.), width, height };
        let y = if self.chats_in_sight() { self.talks.over_feet(card, px(8.)).max(main.y) } else { card.y };
        Rect { y, ..card }
    }

    /// A card there as wide as `words` and what stands `beside` them, `high`
    /// points with one line of them: in a narrow window they go on to the
    /// next, as a toast's do.
    pub(super) fn said_at_foot(&self, words: &str, beside: i32, high: f64) -> (Rect, Vec<String>) {
        let scale = self.glyphs.scale;
        let px = |n: f64| (scale * n).round() as i32;
        let wide = (Style::Tab.wide(words) * scale).ceil() as i32 + beside;
        let width = wide.min(self.main_workspace().width - px(24.)).max(0);
        let lines = lines_of(words, Style::Tab, width - beside, LINES, scale);
        (self.at_foot(width, px(high) + px(LINE) * (lines.len().max(1) as i32 - 1)), lines)
    }

    /// Hands it to the chats, each of which says it in its sentence.
    pub(super) fn tell_chats_of_link(&self) {
        let word = self.lost_word().map(|(says, button)| (if says.ends_with('…') { says } else { says + "." }, button));
        self.talks.away(&self.connection, word.as_ref());
        if let Some(bar) = &self.bar {
            let called = if self.world().many() { bar.computer_called(self.connection.name()) } else { String::new() };
            self.talks.stand_on(&self.connection, &Host { called, home: bar.home_there().unwrap_or_default(), near: self.near() });
        }
    }

    fn link_word(&self) -> Option<Word> {
        // The card of the computers says it too, and is enough. So is a chat
        // that says it, or a page, which would lie over the word.
        let told = self.chats_in_sight() && self.talks.said_away() || self.bar.as_ref().is_some_and(Bar::says_away);
        if self.opening_told() || self.computers.is_some() || told {
            return None;
        }
        let (says, leads) = self.says_lost()?;
        let label = leads.map_or("", |(label, _)| label);
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        // It stays as wide while it says that the person has the details.
        let wide = |label: &str| look::button_wide(label, false, self.glyphs.scale).max(px(75.)) + px(5.);
        let button = leads.map_or(0, |(label, leads)| wide(if leads == Leads::Details { COPY_DETAILS } else { label }));
        let (card, lines) = self.said_at_foot(&says, px(48.) + button, 38.);
        let button = leads.map(|(_, leads)| (Rect { x: card.x + card.width - button, y: card.y + (card.height - px(28.)) / 2, width: button - px(5.), height: px(28.) }, leads));
        Some(Word { card, button, label, says, lines })
    }

    /// Whether a press was for the word.
    pub(super) fn link_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        let Some(word) = self.link_word().filter(|word| word.card.contains(m.x, m.y)) else { return false };
        if m.kind == MouseKind::Down && word.button.is_some_and(|(button, _)| button.contains(m.x, m.y)) {
            self.reach_again(view);
        }
        true
    }

    /// Connects to the computer in front again, or begins what ended there:
    /// the main window does, which looks after them. Or what the button beside
    /// what is said of it does else.
    pub(super) fn reach_again(&mut self, view: View) {
        match self.says_lost().and_then(|(_, button)| button) {
            Some((_, Leads::Tabs)) => return self.connection.hurry_tabs(),
            Some((_, Leads::Details)) => return self.copy_details(view),
            Some((_, Leads::Anew)) => {
                self.connection.end_core();
                return self.tend_unreached(view);
            }
            _ => {}
        }
        let name = self.connection.name().to_owned();
        match self.main() {
            true => self.connect(view, name, None),
            false => windows::tell_main(windows::Word::Connect(name, view)),
        }
    }

    pub(super) fn describe_link(&self, rows: &mut String) {
        let Some(word) = self.link_word() else { return };
        rows.push_str(&format!("link {} {}\n", word.card, word.says));
        if let Some((button, leads)) = word.button {
            let named = match leads {
                Leads::Back if self.connection.remote() => "connect",
                Leads::Back => "begin",
                Leads::Tabs => "tabs-again",
                Leads::Details => "copy-details",
                Leads::Anew => "core-anew",
            };
            rows.push_str(&format!("button {named} {button}\n"));
        }
    }

    pub(super) fn draw_link(&self, marks: &mut Vec<Mark<'_>>) {
        let (c, scale) = (self.theme.chrome, self.glyphs.scale);
        let word = self.link_word();
        let goes_on = word.as_ref().is_some_and(|word| word.label == TRY_AGAIN || word.button.is_none_or(|(_, leads)| leads != Leads::Back));
        self.unreached.turns.set(goes_on);
        let Some(word) = word else { return };
        card::small(word.card, 11., scale, &self.theme, marks);
        let mut p = Paint { marks, scale };
        let area = Rect { height: p.px(38.), ..word.card };
        let (icon, ink) = match goes_on {
            false => (Icon::Computers, c.secondary),
            true => (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), self.theme.accent()),
        };
        p.sized(Rect { x: area.x + p.px(13.), width: p.px(15.), ..area }, icon, 15., ink);
        let x = area.x + p.px(36.);
        let end = word.button.map_or(area.x + area.width - p.px(12.), |(button, _)| button.x - p.px(8.));
        for (n, line) in word.lines.iter().enumerate() {
            p.text(Rect { x, y: area.y + p.px(LINE) * n as i32, width: end - x, ..area }, line, Style::Tab, Align::Start, c.label);
        }
        if let Some((button, _)) = word.button {
            p.fill(button, 7., card::tint(c.label, 255));
            p.text(button, word.label, Style::Heading, Align::Center, self.theme.background);
        }
    }

    /// Lays what is out of date back: all of a computer that is away, and
    /// the last screen of an agent that sleeps.
    pub(super) fn fade_lost(&self, marks: &mut Vec<Mark<'_>>) {
        let lost = self.is_lost();
        for pane in self.panes.iter().filter(|pane| lost || pane.asleep && !pane.talk) {
            let room = Rect { x: pane.at.0 as i32, y: pane.at.1 as i32, width: pane.room.0 as i32, height: pane.room.1 as i32 };
            marks.push(card::filled(room, 0., self.glyphs.scale, card::tint(self.theme.background, FADE)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_core_that_came_after_others_that_kept_ending_is_asked_what_it_is_whatever_was_said_in_between() {
        let why = |why: Why| Some((Said::Why(why), Offers::Nothing));
        let mut unreached = Unreached::default();
        for said in [why(Why::Silent), None] {
            unreached.says(said);
            assert!(!unreached.asks());
        }
        for between in [None, why(Why::Silent)] {
            for said in [why(Why::Ends), between] {
                unreached.says(said);
            }
            let there = unreached.said.is_none();
            assert_eq!(unreached.asks(), there);
            // Its tabs are on their way, which it can say beside that.
            unreached.says(Some((Said::Bringing, Offers::Nothing)));
            assert!(unreached.asks());
            // While it is asked, and once it said so, it is not asked.
            let (_tx, rx) = mpsc::channel();
            unreached.runs = Some(rx);
            assert!(!unreached.asks());
            (unreached.runs, unreached.kept_ending) = (None, false);
            assert!(!unreached.asks());
        }
    }
}
