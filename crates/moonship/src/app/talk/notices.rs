//! The notice line over a chat's field: what holds the chat up, or what
//! the last thing done came to, in one line of its tone with what can be
//! done about it. The agent signed out, the plan's stop, the queue held,
//! the line to the chat lost, a word on what was just done: each is one
//! line, and where more than one holds they stand one over another, in
//! that order from the top. Only the last takes more lines where it needs
//! them: why something was not done is said nowhere else.

use super::asking::Pick;
use super::composer::Press;
use super::going_on;
use super::view::Talk;
use crate::app::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    page::{self, Lit, Notice, NoticeLaid, Part, Tone},
    renderer::Align,
    sidebar::Rect,
    tasks_page::lines_of,
    theme::Theme,
};
use crate::chat::open::Offer;

/// Between a notice and what stands under it, in points.
pub const GAP: f64 = 8.;
/// What each line more of a warning adds, and the most it has.
const LINE: f64 = 18.;
const LINES: usize = 8;

/// What a notice tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    SignIn,
    Going,
    Held,
    Lost,
    Changing,
    Warning,
}

impl Of {
    /// Its name, for the description.
    fn name(self) -> &'static str {
        match self {
            Of::SignIn => "sign-in",
            Of::Going => "plan",
            Of::Held => "held",
            Of::Lost => "lost",
            Of::Changing => "changing",
            Of::Warning => "warning",
        }
    }
}

/// What the button of `offer` says.
pub(super) fn offered(offer: Offer) -> &'static str {
    match offer {
        Offer::Terminal => "Show Terminal",
        Offer::SetUp => "Set Up…",
    }
}

impl Talk {
    /// The notices that hold now, from the top.
    fn notices_of(&self) -> Vec<Of> {
        let mut of = vec![];
        if self.conv.state.flag("signin") {
            of.push(Of::SignIn);
        }
        if self.going_shown() {
            of.push(Of::Going);
        }
        if self.conv.state.str("held").is_some() && !self.queued().is_empty() {
            of.push(Of::Held);
        }
        if self.lost.is_some() {
            of.push(Of::Lost);
        }
        if self.changing_words().is_some() {
            of.push(Of::Changing);
        }
        if self.composer.warning.is_some() {
            of.push(Of::Warning);
        }
        of
    }

    /// How high the notices stand over a field `width` points wide, in
    /// points.
    pub(super) fn notices_height(&self, width: f64, scale: f64) -> f64 {
        let of = self.notices_of();
        let more = if of.contains(&Of::Warning) { self.warned(Rect { width: (width * scale).round() as i32, ..Rect::default() }, scale).1.len() - 1 } else { 0 };
        of.len() as f64 * (page::NOTICE + GAP) + more as f64 * LINE
    }

    /// The warning laid out in `r`, with the button that helps where its
    /// answer named one, and its lines: one where that has room for all.
    pub(super) fn warned(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let words = self.composer.warning.as_deref().unwrap_or_default();
        let help = self.offer().map(offered);
        let laid = page::notice_at(r, &Notice { words, buttons: help.as_slice(), boxed: true, ..Notice::default() }, scale);
        if laid.shown == words {
            return (laid, vec![words.to_owned()]);
        }
        let lines = lines_of(words, Style::Entry, laid.spots.rect(Part::Words).unwrap_or_default().width, LINES, scale);
        (laid, lines)
    }

    /// Draws the notices upwards from `bottom`, a column wide; the top of
    /// the highest, and what of them a card's press takes. Their buttons
    /// are pressed where those they stand for always were: the plan's in
    /// its line, the queue's in the dock, signing in as a card's.
    pub(super) fn paint_notices(&mut self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, bottom: i32) -> (i32, Vec<(Pick, Rect)>) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let mut picks = vec![];
        let mut said = vec![];
        self.going.hits.clear();
        self.going.said = None;
        let mut y = bottom;
        for of in self.notices_of().into_iter().rev() {
            let r = Rect { x: column.x, y: y - px(GAP + page::NOTICE), width: column.width, height: px(page::NOTICE) };
            y = r.y;
            match of {
                Of::SignIn => {
                    let words = format!("{} is not signed in on this computer.", self.conv.agent_name());
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::User), words: &words, buttons: &["Sign In in Terminal"], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover((self.card_hover == Some(Pick::SignIn)).then_some(Part::NoticeButton(0)));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    picks.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Pick::SignIn, b)));
                    said.push((of, r, words));
                }
                Of::Going => {
                    let (long, short, mut controls) = self.going_forms();
                    controls.truncate(2);
                    // Where all does not fit, the words say it shorter
                    // first, then Continue says less, and last the words
                    // are cut.
                    let lay = |words: &str, controls: &[(going_on::Press, String)]| {
                        let labels: Vec<&str> = controls.iter().map(|(_, l)| l.as_str()).collect();
                        let n = Notice { tone: Tone::Warn, icon: Some(Icon::Clock), words, buttons: &labels, boxed: true };
                        page::notice_at(r, &n, scale).shown == words
                    };
                    let words = if lay(&long, &controls) { long } else { short };
                    if !lay(&words, &controls) {
                        for (press, label) in &mut controls {
                            if *press == going_on::Press::Carry {
                                *label = "Continue…".to_owned();
                            }
                        }
                    }
                    let labels: Vec<&str> = controls.iter().map(|(_, l)| l.as_str()).collect();
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Clock), words: &words, buttons: &labels, boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover(self.going.hover.and_then(|h| controls.iter().position(|(press, _)| *press == h)).map(Part::NoticeButton));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    for (i, (press, label)) in controls.iter().enumerate() {
                        if let Some(b) = laid.spots.rect(Part::NoticeButton(i)) {
                            self.going.hits.push((*press, b, label.clone()));
                        }
                    }
                    self.going.said = Some((r, words.clone()));
                    said.push((of, r, words));
                }
                Of::Held => {
                    let why = self.conv.state.str("held").unwrap_or_default();
                    let count = self.queued().len();
                    let words = format!("{why} {count} waiting.");
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Warn), words: &words, buttons: &["Clear All", "Resume"], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover(match self.dock_hover {
                        Some(Press::ClearAll) => Some(Part::NoticeButton(0)),
                        Some(Press::Go) => Some(Part::NoticeButton(1)),
                        _ => None,
                    });
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::ClearAll, b)));
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(1)).map(|b| (Press::Go, b)));
                    said.push((of, r, words));
                }
                Of::Lost => {
                    let words = self.lost.clone().unwrap_or_default();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Info), words: &words, buttons: &[], boxed: true };
                    page::notice(p, &page::notice_at(r, &n, scale), &n, Lit::default(), t, &mut page::quiet);
                    said.push((of, r, words));
                }
                Of::Changing => {
                    let words = self.changing_words().unwrap_or_default().to_owned();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Clock), words: &words, buttons: &[], boxed: true };
                    page::notice(p, &page::notice_at(r, &n, scale), &n, Lit::default(), t, &mut page::quiet);
                    said.push((of, r, words));
                }
                Of::Warning => {
                    let words = self.composer.warning.clone().unwrap_or_default();
                    let help = self.offer().map(offered);
                    let more = px(LINE) * (self.warned(r, scale).1.len() as i32 - 1);
                    let r = Rect { y: r.y - more, height: r.height + more, ..r };
                    y = r.y;
                    let (mut laid, lines) = self.warned(r, scale);
                    laid.shown.clear();
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Warn), words: &words, buttons: help.as_slice(), boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::Offer)).then_some(Part::NoticeButton(0)));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    let at = laid.spots.rect(Part::Words).unwrap_or_default();
                    for (k, line) in lines.iter().enumerate() {
                        p.text(Rect { y: at.y + px(LINE) * k as i32, height: at.height - more, ..at }, line, Style::Entry, Align::Start, t.chrome.label);
                    }
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Offer, b)));
                    said.push((of, r, words));
                }
            }
        }
        self.notices_said = said.into_iter().rev().map(|(of, r, words)| (of.name(), r, words)).collect();
        (y, picks)
    }

    /// The notices in words, for the control channel: each with where it
    /// stands, from the top.
    pub(super) fn describe_notices(&self, out: &mut String) {
        use std::fmt::Write as _;
        for (name, r, words) in &self.notices_said {
            let _ = writeln!(out, "talk-notice {} {} {} {} {} {name} | {words}", self.terminal, r.x, r.y, r.width, r.height);
        }
    }
}
