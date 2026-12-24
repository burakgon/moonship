//! While the computer in front does not answer: its Terminals stay as they
//! were last seen, faded, and a word says what goes on and leads back.
use super::*;
use crate::app::{
    card::{self, Paint},
    icons::Icon,
    look,
    renderer::Align,
};

/// A break shorter than this is over before it could be read.
const SAY_AFTER: Duration = Duration::from_millis(700);
/// How much of a screen that is out of date gives way to the window.
const FADE: u8 = 0x8c;

struct Word {
    card: Rect,
    /// Connects again, or begins: none while that goes on by itself.
    button: Option<Rect>,
    label: &'static str,
    says: String,
}

impl Viewer {
    /// Follows whether the computer in front answers.
    pub(super) fn tend_link(&mut self, view: View) {
        if !self.connection.disconnected() {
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

    fn link_word(&self) -> Option<Word> {
        // The card of the computers says it too, and is enough.
        if !self.is_lost() || self.opening() || self.computers.is_some() {
            return None;
        }
        let (says, away, label) = match self.connection.host() {
            Some(host) if self.fleet.connected(&host.name) == Some(false) => (format!("{} is disconnected", host.name), true, "Connect"),
            Some(host) => (format!("Reconnecting to {}…", host.name), false, ""),
            None => self.ended_word().map(|(says, button)| (says.to_owned(), button, "Start Again"))?,
        };
        let px = |n: f64| (self.glyphs.scale * n).round() as i32;
        let main = self.main_workspace();
        let button = if away { look::button_wide(label, false, self.glyphs.scale).max(px(75.)) + px(5.) } else { 0 };
        let wide = (Style::Tab.wide(&says) * self.glyphs.scale).ceil() as i32 + px(48.) + button;
        let width = wide.min(main.width - px(24.)).max(0);
        let height = px(38.);
        let card = Rect { x: main.x + (main.width - width) / 2, y: main.y + main.height - height - px(16.), width, height };
        let button = away.then(|| Rect { x: card.x + card.width - button, y: card.y + px(5.), width: button - px(5.), height: height - px(10.) });
        Some(Word { card, button, label, says })
    }

    /// Whether a press was for the word.
    pub(super) fn link_input(&mut self, view: View, event: &Event) -> bool {
        let Event::Mouse(m) = event else { return false };
        let Some(word) = self.link_word().filter(|word| word.card.contains(m.x, m.y)) else { return false };
        if m.kind == MouseKind::Down && word.button.is_some_and(|button| button.contains(m.x, m.y)) {
            if self.connection.remote() {
                let name = self.connection.name().to_owned();
                self.reach(view, name);
            } else {
                self.begin_keeper(view);
            }
        }
        true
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
        let area = word.card;
        let (icon, ink) = match word.button {
            Some(_) => (Icon::Computers, c.secondary),
            None => (Icon::Spinner(self.bar.as_ref().map_or(0, Bar::step)), self.theme.accent()),
        };
        p.sized(Rect { x: area.x + p.px(13.), width: p.px(15.), ..area }, icon, 15., ink);
        let x = area.x + p.px(36.);
        let end = word.button.map_or(area.x + area.width - p.px(12.), |button| button.x - p.px(8.));
        p.text(Rect { x, width: end - x, ..area }, &word.says, Style::Tab, Align::Start, c.label);
        if let Some(button) = word.button {
            p.fill(button, 7., card::tint(c.label, 255));
            p.text(button, word.label, Style::Heading, Align::Center, self.theme.background);
        }
    }

    /// Lays what is out of date back.
    pub(super) fn fade_lost(&self, marks: &mut Vec<Mark<'_>>) {
        if !self.is_lost() {
            return;
        }
        for pane in &self.panes {
            let room = Rect { x: pane.at.0 as i32, y: pane.at.1 as i32, width: pane.room.0 as i32, height: pane.room.1 as i32 };
            marks.push(card::filled(room, 0., self.glyphs.scale, card::tint(self.theme.background, FADE)));
        }
    }
}
