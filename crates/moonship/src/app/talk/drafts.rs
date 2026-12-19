//! The drafts put aside in a project (⌘S), as a panel over the field: the
//! newest first, each with when it was put aside and what goes with it;
//! a press or Return takes one up in the field, × or ⌘⌫ lets it go (Ctrl+
//! Backspace on Linux).

use super::chips::{Parked, parked_changes};
use super::panel::{Do, Panel, Reply};
use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;
use desktop::window::{Key, Mouse, MouseKind, modifiers};
use std::fmt::Write as _;

/// What names it among panels.
pub const OF: &str = "drafts";

/// Its line of words over the rows, a row, and what is round them, in
/// points.
const HEADER: f64 = 34.;
const ROW: f64 = 36.;
const PAD: f64 = 6.;
/// What shows with nothing put aside.
const EMPTY: f64 = 52.;

const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;
const BACKSPACE: u16 = 0x33;
const FORWARD_DELETE: u16 = 0x75;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Row(usize),
    Remove(usize),
    Close,
}

pub struct Drafts {
    computer: String,
    project: String,
    /// The newest first.
    drafts: Vec<J>,
    /// Why the list could not be read, where it could not.
    unreadable: Option<String>,
    seen: u64,
    chosen: usize,
    /// How far its rows are scrolled, in points.
    top: f64,
    /// How many rows it showed, last drawn.
    rows_shown: usize,
    hits: Vec<(Spot, Rect)>,
    pressed: Option<Spot>,
}

impl Drafts {
    pub fn new(computer: &str, project: &str) -> Drafts {
        let mut drafts = Drafts { computer: computer.to_owned(), project: project.to_owned(), drafts: vec![], unreadable: None, seen: u64::MAX, chosen: 0, top: 0., rows_shown: 0, hits: vec![], pressed: None };
        drafts.read();
        drafts
    }

    /// Reads the list again where it changed in this window.
    fn read(&mut self) {
        let changes = parked_changes();
        if changes == self.seen {
            return;
        }
        self.seen = changes;
        let parked = Parked::of(&self.computer, &self.project);
        self.unreadable = parked.unreadable.as_deref().map(Parked::unreadable_words);
        let mut drafts = parked.drafts;
        drafts.reverse();
        self.drafts = drafts;
        self.chosen = self.chosen.min(self.drafts.len().saturating_sub(1));
    }

    /// Its place in the kept list, of the row `n` shown.
    fn kept_at(&self, n: usize) -> Option<usize> {
        (n < self.drafts.len()).then(|| self.drafts.len() - 1 - n)
    }

    fn take(&self, n: usize) -> Reply {
        let Some(at) = self.kept_at(n) else { return Reply::taken() };
        Reply::taken().and(Do::Then(Box::new(move |talk| talk.take_parked(at)))).and(Do::Close)
    }

    fn remove(&mut self, n: usize) -> Reply {
        let Some(at) = self.kept_at(n) else { return Reply::taken() };
        let mut parked = Parked::of(&self.computer, &self.project);
        // Only the one shown: the list may have changed in another window.
        if parked.drafts.get(at).map(|d| d.num("parked")) != self.drafts.get(n).map(|d| d.num("parked")) {
            self.seen = u64::MAX;
            self.read();
            return Reply::taken();
        }
        let left = parked.take(at).is_some();
        self.read();
        let count = self.drafts.len();
        let reply = Reply::taken().and(Do::Then(Box::new(move |talk| talk.composer.parked = count)));
        if left { reply } else { reply.and(Do::Then(Box::new(|talk| talk.composer.warning = Some("It could not be let go.".into())))) }
    }

    fn rows_room(&self, room: f64) -> usize {
        (((room - HEADER - 2. * PAD) / ROW).floor().max(1.) as usize).min(self.drafts.len().max(1))
    }

    fn keep_chosen_in_sight(&mut self) {
        let rows = self.rows_shown.max(1) as f64;
        let at = self.chosen as f64 * ROW;
        if at < self.top {
            self.top = at;
        } else if at + ROW > self.top + rows * ROW {
            self.top = at + ROW - rows * ROW;
        }
    }

    fn age(draft: &J) -> String {
        let now = crate::chat::js::now_ms() / 1000.;
        draft.num("parked").map(|at| crate::app::shipping::age(now.max(0.) as u64, (at / 1000.).max(0.) as u64)).unwrap_or_default()
    }
}

impl Panel for Drafts {
    fn height(&self, _width: f64, room: f64) -> f64 {
        if self.drafts.is_empty() { HEADER + EMPTY } else { HEADER + 2. * PAD + self.rows_room(room) as f64 * ROW }
    }

    fn paint(&mut self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, pointer: Option<(f64, f64)>) {
        self.read();
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        crate::app::card::small(r, 12., scale, t, p.marks);
        self.hits.clear();
        let over = |b: Rect| pointer.is_some_and(|(x, y)| b.contains(x, y));
        // Its line: what it is, and Close.
        let head = Rect { x: r.x, y: r.y, width: r.width, height: px(HEADER) };
        let close = Rect { x: r.x + r.width - px(8. + 24.), y: head.y + (head.height - px(24.)) / 2, width: px(24.), height: px(24.) };
        if over(close) {
            p.fill(close, 7., tint(c.label, 0x14));
        }
        p.sized(close, Icon::Close, 12., if over(close) { c.label } else { c.secondary });
        self.hits.push((Spot::Close, close));
        let title = "Drafts put aside in this project";
        let tw = px(text::wide(Style::Section, title));
        p.text(Rect { x: r.x + px(14.), width: tw + 2, ..head }, title, Style::Section, Align::Start, c.label);
        let keys = match (self.drafts.is_empty(), cfg!(target_os = "linux")) {
            (true, _) => "",
            (false, false) => "↩ takes it up · ⌘⌫ lets it go",
            (false, true) => "Return takes it up · Ctrl+Backspace lets it go",
        };
        let kw = px(text::wide(Style::Note, keys));
        if r.x + px(14.) + tw + px(16.) + kw < close.x - px(8.) {
            p.text(Rect { x: close.x - px(8.) - kw, width: kw + 2, ..head }, keys, Style::Note, Align::Start, c.tertiary);
        }
        p.fill(Rect { x: r.x + px(1.), y: head.y + head.height, width: r.width - px(2.), height: px(1.).max(1) }, 0., tint(c.label, 0x14));
        if self.drafts.is_empty() {
            let line = Rect { x: r.x + px(14.), y: head.y + head.height + px(8.), width: r.width - px(28.), height: px(EMPTY - 16.) };
            let words = self.unreadable.as_deref().unwrap_or("Nothing is put aside. ⌘S puts what the field holds here, for any chat of the project to take up.");
            p.text(line, words, Style::Message, Align::Start, if self.unreadable.is_some() { c.status[2] } else { c.secondary });
            self.rows_shown = 0;
            return;
        }
        let rows_top = head.y + head.height + px(PAD);
        let room = f64::from(r.y + r.height - rows_top - px(PAD)) / scale;
        let rows = ((room / ROW).floor().max(1.) as usize).min(self.drafts.len());
        self.rows_shown = rows;
        let most_top = (self.drafts.len() - rows) as f64 * ROW;
        self.top = self.top.clamp(0., most_top);
        let first = (self.top / ROW).floor() as usize;
        let shift = px(self.top - first as f64 * ROW);
        for n in first..(first + rows + 1).min(self.drafts.len()) {
            let Some(draft) = self.drafts.get(n) else { break };
            let y = rows_top + px((n - first) as f64 * ROW) - shift;
            let row = Rect { x: r.x + px(6.), y, width: r.width - px(12.), height: px(ROW) };
            // Only what is in the panel's rows.
            if row.y < rows_top - px(ROW) / 2 || row.y + row.height > r.y + r.height - px(PAD) + px(ROW) / 2 {
                continue;
            }
            let lit = over(row);
            if n == self.chosen || lit {
                p.fill(row, 7., if n == self.chosen { c.focus_on_card() } else { tint(c.label, 0x0c) });
            }
            let remove = Rect { x: row.x + row.width - px(30.), y: row.y + (row.height - px(24.)) / 2, width: px(24.), height: px(24.) };
            if lit || n == self.chosen {
                if over(remove) {
                    p.fill(remove, 7., tint(c.label, 0x16));
                }
                p.sized(remove, Icon::Close, 11., if over(remove) { c.label } else { c.secondary });
                self.hits.push((Spot::Remove(n), remove));
            }
            let age = Self::age(draft);
            let aw = px(text::wide(Style::Note, &age));
            let age_x = remove.x - px(8.) - aw;
            p.text(Rect { x: age_x, width: aw + 2, ..row }, &age, Style::Note, Align::Start, c.tertiary);
            let mut x = row.x + px(10.);
            // What goes with it besides words.
            let quotes = draft.arr("quotes").len();
            let files = draft.arr("files").len();
            let marks: Vec<(Icon, usize)> = [(Icon::Reply, quotes), (Icon::File, files)].into_iter().filter(|(_, n)| *n > 0).collect();
            let marks_w: i32 = marks.iter().map(|(_, k)| px(14. + 3. + text::wide(Style::Note, &k.to_string()) + 8.)).sum();
            let title = Parked::title(draft);
            let room = (age_x - px(12.) - x - marks_w).max(px(20.));
            let tw = px(text::wide(Style::Quiet, &title)).min(room);
            p.text(Rect { x, width: tw + 1, ..row }, &title, Style::Quiet, Align::Start, c.label);
            x += tw + px(8.);
            for (glyph, k) in marks {
                p.sized(Rect { x, width: px(14.), ..row }, glyph, 13., c.tertiary);
                x += px(14. + 3.);
                let k = k.to_string();
                p.text(Rect { x, width: px(text::wide(Style::Note, &k)) + 2, ..row }, &k, Style::Note, Align::Start, c.tertiary);
                x += px(text::wide(Style::Note, &k) + 8.);
            }
            self.hits.push((Spot::Row(n), row));
        }
    }

    fn mouse(&mut self, m: &Mouse, _r: Rect) -> Reply {
        let spot = self.hits.iter().find(|(_, b)| b.contains(m.x, m.y)).map(|(s, _)| *s);
        match m.kind {
            MouseKind::Down if m.button == 0 => {
                self.pressed = spot;
                if let Some(Spot::Row(n)) = spot {
                    self.chosen = n;
                }
                Reply::taken()
            }
            MouseKind::Up if m.button == 0 => {
                let pressed = self.pressed.take();
                match spot.filter(|s| Some(*s) == pressed) {
                    Some(Spot::Row(n)) => self.take(n),
                    Some(Spot::Remove(n)) => self.remove(n),
                    Some(Spot::Close) => Reply::taken().and(Do::Close),
                    None => Reply::taken(),
                }
            }
            _ => Reply::taken(),
        }
    }

    fn key(&mut self, key: &Key) -> Reply {
        if key.composing {
            return Reply::passed();
        }
        // ⌘ is Ctrl on Linux, as in the field.
        let primary = key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0;
        let plain = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT) == 0;
        match key.code {
            UP if plain && !self.drafts.is_empty() => {
                self.chosen = self.chosen.saturating_sub(1);
                self.keep_chosen_in_sight();
                Reply::taken()
            }
            DOWN if plain && !self.drafts.is_empty() => {
                self.chosen = (self.chosen + 1).min(self.drafts.len() - 1);
                self.keep_chosen_in_sight();
                Reply::taken()
            }
            RETURN | ENTER if plain && !self.drafts.is_empty() => self.take(self.chosen),
            // ⌘⌫ or ⌘⌦ lets the chosen one go, Ctrl+Backspace or Ctrl+Delete
            // on Linux: never a key alone, which a person who meant the
            // field would press, as nothing brings a draft back.
            BACKSPACE | FORWARD_DELETE if primary && !self.drafts.is_empty() => {
                let n = self.chosen;
                self.remove(n)
            }
            _ => Reply::passed(),
        }
    }

    fn scroll(&mut self, dy: f64) -> bool {
        let before = self.top;
        let most = self.drafts.len().saturating_sub(self.rows_shown) as f64 * ROW;
        self.top = (self.top + dy).clamp(0., most);
        self.top != before
    }

    fn describe(&self, _r: Rect, out: &mut String) {
        let _ = writeln!(out, "write-drafts {} 0 0 0 0 chosen {}{}", self.drafts.len(), self.chosen, self.unreadable.as_deref().map_or(String::new(), |w| format!(" says \"{w}\"")));
        for (spot, b) in &self.hits {
            let (name, n) = match spot {
                Spot::Row(n) => ("write-draft", Some(*n)),
                Spot::Remove(n) => ("write-draft-remove", Some(*n)),
                Spot::Close => ("write-drafts-close", None),
            };
            let words = n.and_then(|n| self.drafts.get(n)).map_or(String::new(), Parked::title);
            let n = n.map_or(String::new(), |n| format!("-{n}"));
            let _ = writeln!(out, "{name}{n} {} {} {} {} {words}", b.x, b.y, b.width, b.height);
        }
    }
}
