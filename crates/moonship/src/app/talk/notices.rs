//! The notice line over a chat's field: what holds the chat up, or what
//! the last thing done came to, in one line of its tone with what can be
//! done about it. The agent signed out, the plan's stop, the queue held,
//! the line to the chat lost, a word on what was just done: each is one
//! line, and where more than one holds they stand one over another, in
//! that order from the top. Some take more lines where they need them, for
//! they are said nowhere else: why something was not done, what is said of
//! a computer that does not answer, and what became of a chat on its way to
//! another one.

use super::asking::Pick;
use super::carried::Does;
use super::composer::Press;
use super::view::{Talk, Want};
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
use std::time::{Duration, Instant};

/// How long a chat is without its line before that is said. Its program
/// begins anew in a moment, as its folder is trusted, as it goes on in
/// another one and after an update, and what is asked meanwhile waits.
const LOST_FOR: Duration = Duration::from_secs(3);

/// Between a notice and what stands under it, in points.
pub const GAP: f64 = 8.;
/// What each line more of a warning adds, and the most it has.
const LINE: f64 = 18.;
const LINES: usize = 8;
/// The least room its words need beside the buttons, in points: else these
/// stand under them, as high as so many lines.
const LEAST: f64 = 96.;
const UNDER: usize = 2;

/// What a notice tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Of {
    Abreast,
    PutAway,
    /// Another branch is checked out than when it last worked (0.53).
    Branch,
    SignIn,
    Hook,
    Going,
    Held,
    Lost,
    Changing,
    Unsent,
    Undo,
    Unheard,
    Once,
    Anew,
    Warning,
    /// What a Helper asks that the agent began.
    Helper,
    /// What the person is to do elsewhere, counted from the field.
    Waits(usize),
    Aloud,
    Carried,
    /// How much memory its agent uses, where the computer is short of it.
    Memory,
    /// What it works on until that holds.
    Goal,
    /// What the agent, or what works in it, says of itself.
    Says,
}

impl Of {
    /// Its name, for the description.
    fn name(self) -> &'static str {
        match self {
            Of::Abreast => "abreast",
            Of::PutAway => "put-away",
            Of::Branch => "branch",
            Of::SignIn => "sign-in",
            Of::Hook => "hook",
            Of::Going => "plan",
            Of::Held => "held",
            Of::Lost => "lost",
            Of::Changing => "changing",
            Of::Unsent => "unsent",
            Of::Undo => "undo",
            Of::Unheard => "unheard",
            Of::Once => "once",
            Of::Anew => "anew",
            Of::Warning => "warning",
            Of::Helper => "helper",
            Of::Waits(_) => "waits",
            Of::Aloud => "aloud",
            Of::Carried => "carried",
            Of::Memory => "memory",
            Of::Goal => "goal",
            Of::Says => "says",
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

/// What the button beside a message that waits for its files says.
fn once_button(press: &Press) -> &'static str {
    if *press == Press::TryFiles { "Try Again" } else { "Don’t Send" }
}

/// Words laid out in `r` beside their buttons, and the lines they take: one
/// where that has room for all.
pub(super) fn in_lines(words: &str, buttons: &[&str], r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
    let laid = page::notice_at(r, &Notice { words, buttons, boxed: true, ..Notice::default() }, scale);
    if laid.shown == words {
        return (laid, vec![words.to_owned()]);
    }
    let room = |laid: &NoticeLaid| laid.spots.rect(Part::Words).unwrap_or_default().width;
    if buttons.is_empty() || f64::from(room(&laid)) >= LEAST * scale {
        let lines = lines_of(words, Style::Entry, room(&laid), LINES, scale);
        return (laid, lines);
    }
    // Too little is left beside the buttons to read anything in.
    let laid = laid.with_buttons_under(scale);
    let mut lines = lines_of(words, Style::Entry, room(&laid), LINES, scale);
    lines.extend(vec![String::new(); UNDER]);
    (laid, lines)
}

/// Draws a notice on the lines `one`, a line high, says it takes, as high
/// upwards as they need: `lay` lays it out there, as it did the one.
pub(super) fn paint_lines(p: &mut Paint<'_, '_>, t: &Theme, one: (NoticeLaid, Vec<String>), n: &Notice<'_>, lit: Lit, lay: impl Fn(Rect) -> (NoticeLaid, Vec<String>)) -> NoticeLaid {
    let (r, more) = (one.0.rect, p.px(LINE) * (one.1.len() as i32 - 1));
    let (mut laid, lines) = lay(Rect { y: r.y - more, height: r.height + more, ..r });
    laid.shown.clear();
    page::notice(p, &laid, n, lit, t, &mut page::quiet);
    let at = laid.spots.rect(Part::Words).unwrap_or_default();
    for (k, line) in lines.iter().enumerate() {
        p.text(Rect { y: at.y + p.px(LINE) * k as i32, height: at.height - more, ..at }, line, Style::Entry, Align::Start, t.chrome.label);
    }
    laid
}

/// What a chat with Codex says once: Codex runs a hook only after it asked
/// about it, which it does in a Terminal alone.
const UNAPPROVED: &str = "Codex has not been told yet that it may run Moonship’s hook.";
const APPROVE: &str = "Approve in Codex…";

/// Of another branch than before: to stay on it, or to go back.
pub(super) const BRANCH: [&str; 2] = ["Stay", "Switch Back"];

/// The way back while the next message begins another conversation.
const BRING_BACK: &str = "Bring Back";

fn said_of_hook(r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
    in_lines(UNAPPROVED, &[APPROVE], r, scale)
}

impl Talk {
    /// A message went: who wrote it had what stood over the field before
    /// them, and goes on without.
    pub(super) fn heard_of_hook(&mut self) {
        if self.notices_said.iter().any(|(name, ..)| *name == Of::Hook.name()) {
            self.unapproved = false;
            self.wants.push(Want::Heard(self.terminal));
        }
    }

    /// The notices that hold now, from the top.
    fn notices_of(&self) -> Vec<Of> {
        let mut of = vec![];
        if self.abreast > 0 {
            of.push(Of::Abreast);
        }
        // Its row comes back by itself for much of what an agent does: what
        // is said of it is for one at rest.
        if self.put_away.is_some() && !self.working() {
            of.push(Of::PutAway);
        }
        if self.branch_words().is_some() {
            of.push(Of::Branch);
        }
        if self.signed_out_line().is_some() {
            of.push(Of::SignIn);
        } else if self.unapproved && !self.conv.state.flag("signin") {
            of.push(Of::Hook);
        }
        if self.going_shown() {
            of.push(Of::Going);
        }
        if self.carried_line().is_some() {
            of.push(Of::Carried);
        }
        if self.conv.held().is_some() && !self.queued().is_empty() {
            of.push(Of::Held);
        }
        if self.away.is_some() || self.lost.is_some() && self.lost_at.is_none() {
            of.push(Of::Lost);
        }
        if self.changing_words().is_some() {
            of.push(Of::Changing);
        }
        if self.unsent_line().is_some() {
            of.push(Of::Unsent);
        }
        if self.undo_words().is_some() {
            of.push(Of::Undo);
        }
        if self.conv.unheard() {
            of.push(Of::Unheard);
        }
        if self.composer.once_says().is_some() {
            of.push(Of::Once);
        }
        if self.anew_words().is_some() {
            of.push(Of::Anew);
        }
        if self.composer.warning.is_some() {
            of.push(Of::Warning);
        }
        if self.memory_words().is_some() {
            of.push(Of::Memory);
        }
        if self.goal_words().is_some() {
            of.push(Of::Goal);
        }
        if self.has_helper_line() {
            of.push(Of::Helper);
        }
        // It stands for as long as the person is elsewhere: what comes and
        // goes over it moves it not.
        of.extend((0..self.waits_shown()).rev().map(Of::Waits));
        // Its buttons stay where they are, whatever is said over them.
        if self.reads_aloud() {
            of.push(Of::Aloud);
        }
        // The least of all: it gives way to whatever else stands there.
        if of.is_empty() && self.says_shown() {
            of.push(Of::Says);
        }
        of
    }

    /// How high the notices stand over a field `width` points wide, in
    /// points.
    pub(super) fn notices_height(&self, width: f64, scale: f64) -> f64 {
        let of = self.notices_of();
        let r = Rect { width: (width * scale).round() as i32, ..Rect::default() };
        let more = |of: &Of| match of {
            Of::Hook => said_of_hook(r, scale).1.len() - 1,
            Of::Warning => self.warned(r, scale).1.len() - 1,
            Of::Once => self.said_once(r, scale).1.len() - 1,
            Of::Lost => self.said_lost(r, scale).1.len() - 1,
            Of::Unheard => self.said_unheard(r, scale).1.len() - 1,
            Of::Anew => self.said_anew(r, scale).1.len() - 1,
            Of::Branch => self.said_branch(r, scale).1.len() - 1,
            Of::Waits(n) => self.waits_lines(*n, r, scale) - 1,
            Of::Carried => self.said_carried(r, scale).1.len() - 1,
            Of::Memory => self.said_memory(r, scale).1.len() - 1,
            Of::Goal => self.said_goal(r, scale).1.len() - 1,
            Of::Says => self.said_itself(r, scale).1.len() - 1,
            _ => 0,
        };
        of.len() as f64 * (page::NOTICE + GAP) + of.iter().map(more).sum::<usize>() as f64 * LINE
    }

    /// The warning laid out in `r`, with the button that helps where its
    /// answer named one, and its lines: one where that has room for all.
    pub(super) fn warned(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        in_lines(self.composer.warning.as_deref().unwrap_or_default(), self.offer().map(offered).as_slice(), r, scale)
    }

    /// That the chat does not answer, laid out as `warned` is: in the
    /// window's words, with its button, where the computer does not.
    fn lost_words(&self) -> (&str, Option<&'static str>) {
        match &self.away {
            Some((words, button)) => (words, *button),
            None => (self.lost.as_deref().unwrap_or_default(), None),
        }
    }

    /// Says that the chat's line is lost once it stayed so for a moment:
    /// whether it does from now on, or how long until then.
    pub(super) fn lost_yet(&mut self, now: Instant) -> Result<bool, Duration> {
        let Some(at) = self.lost_at else { return Ok(false) };
        match LOST_FOR.checked_sub(now.saturating_duration_since(at)).filter(|left| !left.is_zero()) {
            Some(left) => Err(left),
            None => Ok(self.lost_at.take().is_some()),
        }
    }

    /// Whether the window's words of the computer stand over the field, as
    /// it was drawn last.
    pub fn says_away(&self) -> bool {
        self.away.is_some() && self.notices_said.iter().any(|(name, ..)| *name == Of::Lost.name())
    }

    pub(super) fn said_lost(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let (words, button) = self.lost_words();
        in_lines(words, button.as_slice(), r, scale)
    }

    /// Where it goes on, laid out as `warned` is: why it could not get to
    /// another computer, or what is another there, is said nowhere else.
    fn said_carried(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let (words, buttons) = self.carried_line().unwrap_or_default();
        in_lines(&words, &buttons.into_iter().map(Does::says).collect::<Vec<_>>(), r, scale)
    }

    /// That Stop is not heard, laid out as `warned` is: what ends with the
    /// agent is read whole before it is ended.
    fn said_unheard(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let (words, button) = self.unheard().unwrap_or_default();
        in_lines(&words, &[button], r, scale)
    }

    /// That a message goes once its files are there, or what holds it up,
    /// laid out as `warned` is.
    fn said_once(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let (words, button) = self.composer.once_says().unwrap_or((String::new(), Press::DontSend));
        in_lines(&words, &[once_button(&button)], r, scale)
    }

    fn said_branch(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        in_lines(&self.branch_words().unwrap_or_default(), &BRANCH, r, scale)
    }

    fn said_anew(&self, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        in_lines(&self.anew_words().unwrap_or_default(), &[BRING_BACK], r, scale)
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
                Of::Abreast => {
                    let words = match (self.abreast, self.abreast_works) {
                        (1, true) => "1 other works on this".to_owned(),
                        (1, false) => "1 other worked on this".to_owned(),
                        (n, true) => format!("{n} others work on this"),
                        (n, false) => format!("{n} others worked on this"),
                    };
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Fork), words: &words, buttons: &["Compare", "Keep This One"], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let presses = [Press::Compare, Press::KeepOne];
                    let lit = Lit::hover(presses.iter().position(|press| self.dock_hover.as_ref() == Some(press)).map(Part::NoticeButton));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    self.dock_hits.extend(presses.into_iter().enumerate().filter_map(|(n, press)| Some((press, laid.spots.rect(Part::NoticeButton(n))?))));
                    said.push((of, r, words));
                }
                Of::PutAway => {
                    let (words, button) = self.put_away.clone().unwrap_or_default();
                    let icon = if words.starts_with("Snoozed") { Icon::Clock } else { Icon::Complete };
                    let n = Notice { tone: Tone::Plain, icon: Some(icon), words: &words, buttons: &[button], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover((self.dock_hover == Some(Press::BringBack)).then_some(Part::NoticeButton(0)));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::BringBack, b)));
                    said.push((of, r, words));
                }
                Of::SignIn => {
                    let (words, button) = self.signed_out_line().unwrap_or_default();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::User), words: &words, buttons: &[button], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover((self.card_hover == Some(Pick::SignIn)).then_some(Part::NoticeButton(0)));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    picks.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Pick::SignIn, b)));
                    said.push((of, r, words));
                }
                Of::Hook => {
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Info), words: UNAPPROVED, buttons: &[APPROVE], boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::Approve)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, said_of_hook(r, scale), &n, lit, |r| said_of_hook(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Approve, b)));
                    said.push((of, laid.rect, UNAPPROVED.to_owned()));
                }
                Of::Going => {
                    let words = self.paint_going(p, t, r);
                    said.push((of, r, words));
                }
                Of::Held => {
                    let why = self.conv.held().unwrap_or_default();
                    let count = self.queued().len();
                    let words = format!("{why} {count} waiting.");
                    // The key that does it with nothing written, behind it.
                    let resume = if self.goes_on().is_some() { format!("Resume {}", self.send_sign()) } else { "Resume".to_owned() };
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Warn), words: &words, buttons: &["Clear All", &resume], boxed: true };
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
                    let (words, button) = self.lost_words();
                    let (words, icon) = (words.to_owned(), if self.away.is_some() { Icon::Computers } else { Icon::Info });
                    let laid = self.said_lost(r, scale);
                    let n = Notice { tone: Tone::Plain, icon: Some(icon), words: &words, buttons: button.as_slice(), boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::Reach)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, laid, &n, lit, |r| self.said_lost(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Reach, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Changing => {
                    let words = self.changing_words().unwrap_or_default().to_owned();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Clock), words: &words, buttons: &[], boxed: true };
                    page::notice(p, &page::notice_at(r, &n, scale), &n, Lit::default(), t, &mut page::quiet);
                    said.push((of, r, words));
                }
                Of::Unsent => {
                    let (words, button) = self.unsent_line().unwrap_or_default();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Prompt), words: &words, buttons: &[button], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover((self.dock_hover == Some(Press::Unsent)).then_some(Part::NoticeButton(0)));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Unsent, b)));
                    said.push((of, r, words));
                }
                Of::Carried => {
                    let (words, does) = self.carried_line().unwrap_or_default();
                    let labels: Vec<&str> = does.iter().map(|does| does.says()).collect();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Fork), words: &words, buttons: &labels, boxed: true };
                    let lit = Lit::hover(does.iter().position(|does| self.dock_hover == Some(Press::Carried(*does))).map(Part::NoticeButton));
                    let laid = paint_lines(p, t, self.said_carried(r, scale), &n, lit, |r| self.said_carried(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(does.into_iter().enumerate().filter_map(|(i, does)| Some((Press::Carried(does), laid.spots.rect(Part::NoticeButton(i))?))));
                    said.push((of, laid.rect, words));
                }
                Of::Undo => {
                    let words = self.undo_words().unwrap_or_default();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Info), words: &words, buttons: &["Undo"], boxed: true };
                    let laid = page::notice_at(r, &n, scale);
                    let lit = Lit::hover((self.dock_hover == Some(Press::Undo)).then_some(Part::NoticeButton(0)));
                    page::notice(p, &laid, &n, lit, t, &mut page::quiet);
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Undo, b)));
                    said.push((of, r, words));
                }
                Of::Unheard => {
                    let (words, button) = self.unheard().unwrap_or_default();
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Warn), words: &words, buttons: &[button], boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::End)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, self.said_unheard(r, scale), &n, lit, |r| self.said_unheard(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::End, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Once => {
                    let Some((words, press)) = self.composer.once_says() else { continue };
                    let held = press == Press::TryFiles;
                    let n = Notice { tone: if held { Tone::Warn } else { Tone::Plain }, icon: Some(if held { Icon::Warn } else { Icon::Clock }), words: &words, buttons: &[once_button(&press)], boxed: true };
                    let lit = Lit::hover((self.dock_hover.as_ref() == Some(&press)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, self.said_once(r, scale), &n, lit, |r| self.said_once(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (press, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Anew => {
                    let words = self.anew_words().unwrap_or_default();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Chat), words: &words, buttons: &[BRING_BACK], boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::NotAnew)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, self.said_anew(r, scale), &n, lit, |r| self.said_anew(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::NotAnew, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Branch => {
                    let words = self.branch_words().unwrap_or_default();
                    let presses = [Press::BranchStays, Press::BranchBack];
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Branch), words: &words, buttons: &BRANCH, boxed: true };
                    let lit = Lit::hover(presses.iter().position(|press| self.dock_hover.as_ref() == Some(press)).map(Part::NoticeButton));
                    let laid = paint_lines(p, t, self.said_branch(r, scale), &n, lit, |r| self.said_branch(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(presses.into_iter().enumerate().filter_map(|(i, press)| Some((press, laid.spots.rect(Part::NoticeButton(i))?))));
                    said.push((of, laid.rect, words));
                }
                Of::Warning => {
                    let words = self.composer.warning.clone().unwrap_or_default();
                    let help = self.offer().map(offered);
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Warn), words: &words, buttons: help.as_slice(), boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::Offer)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, self.warned(r, scale), &n, lit, |r| self.warned(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Offer, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Memory => {
                    let words = self.memory_words().unwrap_or_default().to_owned();
                    let n = Notice { tone: Tone::Warn, icon: Some(Icon::Warn), words: &words, buttons: self.sleep_button(), boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::Sleep)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, self.said_memory(r, scale), &n, lit, |r| self.said_memory(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::Sleep, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Goal => {
                    let words = self.goal_words().unwrap_or_default();
                    let icon = if self.goal_met() { Icon::Check } else { Icon::Refresh };
                    let n = Notice { tone: Tone::Plain, icon: Some(icon), words: &words, buttons: self.goal_button(), boxed: true };
                    let lit = Lit::hover((self.dock_hover == Some(Press::EndGoal)).then_some(Part::NoticeButton(0)));
                    let laid = paint_lines(p, t, self.said_goal(r, scale), &n, lit, |r| self.said_goal(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.extend(laid.spots.rect(Part::NoticeButton(0)).map(|b| (Press::EndGoal, b)));
                    said.push((of, laid.rect, words));
                }
                Of::Says => {
                    let words = self.says_itself();
                    let n = Notice { tone: Tone::Plain, icon: Some(Icon::Info), words: &words, buttons: &[], boxed: true };
                    let laid = paint_lines(p, t, self.said_itself(r, scale), &n, Lit::default(), |r| self.said_itself(r, scale));
                    y = laid.rect.y;
                    self.dock_hits.push((Press::Says, laid.rect));
                    said.push((of, laid.rect, words));
                }
                Of::Helper => {
                    let words = self.paint_helper_line(p, t, r);
                    said.push((of, r, words));
                }
                Of::Waits(n) => {
                    let (r, words) = self.paint_wait(n, p, t, r);
                    y = r.y;
                    said.push((of, r, words));
                }
                Of::Aloud => {
                    let words = self.paint_read(p, t, r);
                    said.push((of, r, words));
                }
            }
        }
        self.notices_said = said.into_iter().rev().map(|(of, r, words)| (of.name(), r, words)).collect();
        self.waits_drawn();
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// It is said nowhere else: a narrow chat shows all of it, on more lines.
    #[test]
    fn what_is_said_of_codexs_hook_is_read_whole_in_a_narrow_chat_too() {
        // With no room beside its button, that stands under the words.
        let (_, lines) = said_of_hook(Rect { x: 0, y: 500, width: 220, height: 38 }, 1.);
        assert!(lines.ends_with(&[String::new(), String::new()]) && lines.join(" ").trim_end() == UNAPPROVED, "{lines:?}");
        for (width, one) in [(340, false), (480, false), (860, true)] {
            let (_, lines) = said_of_hook(Rect { x: 0, y: 500, width, height: 38 }, 1.);
            assert_eq!(lines.join(" "), UNAPPROVED, "{width}");
            assert_eq!(lines.len() == 1, one, "{width}: {lines:?}");
        }
    }

    /// Who sends a message has read what stood over the field; signed out,
    /// Codex runs no hook anyway, and the chat says that alone.
    #[test]
    fn a_message_sent_under_what_is_said_of_codexs_hook_puts_it_away() {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some("a"), true);
        talk.heard_of_hook();
        assert!(talk.wants.is_empty());
        talk.unapproved = true;
        assert_eq!(talk.notices_of(), [Of::Hook]);
        talk.conv.state = crate::chat::js::J::parse(r#"{"signin":true}"#).unwrap();
        assert_eq!(talk.notices_of(), [Of::SignIn]);
        talk.conv.state = Default::default();
        talk.notices_said = vec![(Of::Hook.name(), Rect::default(), UNAPPROVED.to_owned())];
        talk.heard_of_hook();
        assert!(talk.notices_of().is_empty() && matches!(talk.wants.as_slice(), [Want::Heard(1)]));
    }
}
