//! While the computer in front does not answer: its Terminals stay as they
//! were last seen, faded, and a word says what goes on and leads back: at the
//! foot of the work, or over the field of a chat, whose own buttons it would
//! lie over there.
use super::*;
use crate::app::{
    card::{self, Paint},
    computers::TRY_AGAIN,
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

struct Word {
    card: Rect,
    /// Connects again, or begins what ended.
    button: Option<Rect>,
    label: &'static str,
    says: String,
    lines: Vec<String>,
}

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
        if !self.is_lost() {
            return None;
        }
        Some(match self.connection.host() {
            Some(host) if self.link_waits() => (format!("{} is not connected", host.name), Some("Connect")),
            Some(host) => retrying(&host.name),
            None => self.ended_word().map(|(says, button)| (says.to_owned(), button.then_some("Start Again")))?,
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
        let (says, label) = self.lost_word()?;
        let (away, label) = (label.is_some(), label.unwrap_or_default());
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let button = if away { look::button_wide(label, false, self.glyphs.scale).max(px(75.)) + px(5.) } else { 0 };
        let (card, lines) = self.said_at_foot(&says, px(48.) + button, 38.);
        let button = away.then(|| Rect { x: card.x + card.width - button, y: card.y + (card.height - px(28.)) / 2, width: button - px(5.), height: px(28.) });
        Some(Word { card, button, label, says, lines })
    }

    /// Whether a press was for the word.
    pub(super) fn link_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        let Some(word) = self.link_word().filter(|word| word.card.contains(m.x, m.y)) else { return false };
        if m.kind == MouseKind::Down && word.button.is_some_and(|button| button.contains(m.x, m.y)) {
            self.reach_again(view);
        }
        true
    }

    /// Connects to the computer in front again, or begins what ended there:
    /// the main window does, which looks after them.
    pub(super) fn reach_again(&mut self, view: View) {
        let name = self.connection.name().to_owned();
        match self.main() {
            true => self.connect(view, name, None),
            false => windows::tell_main(windows::Word::Connect(name, view)),
        }
    }

    pub(super) fn describe_link(&self, rows: &mut String) {
        let Some(word) = self.link_word() else { return };
        rows.push_str(&format!("link {} {}\n", word.card, word.says));
        if let Some(button) = word.button {
            rows.push_str(&format!("button {} {button}\n", if self.connection.remote() { "connect" } else { "begin" }));
        }
    }

    pub(super) fn draw_link(&self, marks: &mut Vec<Mark<'_>>) {
        let (c, scale) = (self.theme.chrome, self.glyphs.scale);
        let Some(word) = self.link_word() else { return };
        card::small(word.card, 11., scale, &self.theme, marks);
        let mut p = Paint { marks, scale };
        let area = Rect { height: p.px(38.), ..word.card };
        let (icon, ink) = match word.button {
            Some(_) if word.label != TRY_AGAIN => (Icon::Computers, c.secondary),
            _ => (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), self.theme.accent()),
        };
        p.sized(Rect { x: area.x + p.px(13.), width: p.px(15.), ..area }, icon, 15., ink);
        let x = area.x + p.px(36.);
        let end = word.button.map_or(area.x + area.width - p.px(12.), |button| button.x - p.px(8.));
        for (n, line) in word.lines.iter().enumerate() {
            p.text(Rect { x, y: area.y + p.px(LINE) * n as i32, width: end - x, ..area }, line, Style::Tab, Align::Start, c.label);
        }
        if let Some(button) = word.button {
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
