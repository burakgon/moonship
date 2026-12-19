//! The line above a chat's field while its plan stopped it and nothing
//! happened since: until when, and what can be done about it. Go On at the reset sends "continue"
//! then, once, unless somebody writes first; Continue With starts another
//! profile beside it now, handed what was said here, in its field to send.
//! As T3 Code's usage-limit banner
//! (`apps/web/src/components/chat/UsageLimitRecoveryBanner.tsx`) and
//! Orca's limit card (`native-chat/usage/NativeChatUsageLimitCard.tsx`),
//! in Moonship's words. Said only where the agent told that its plan
//! stopped the turn, and Go On only where it told when the plan starts
//! anew: Claude Code and Codex as chats; nothing is guessed of the rest.

use super::text;
use super::view::{Talk, Want};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    marks::{self, Tone},
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::js::J;
use desktop::window::{Mouse, MouseKind, Pointer, View};

/// The words a chat goes on with, as its program sends them at a reset.
const WORDS: &str = "continue";
/// How high the line stands over the composer, in points.
const HIGH: f64 = 40.;
/// What is handed to the profile that goes on, at most, in bytes: what was
/// said last is kept. T3 Code hands over 16,000 tokens at most
/// (`packages/provider-core/src/server/handoffBudget.ts`); this is read
/// in a field before it goes, so it is less.
const HANDED: usize = 32_000;

/// What the window knows, as it draws, of the profile a chat runs in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The profile, by its id, and as it is called: "Work".
    pub id: String,
    pub name: String,
    /// What a press of Continue starts in its place, as it is called;
    /// none where one is to be chosen.
    pub fallback: Option<String>,
    /// Now, in seconds since 1970, and the clock's offset.
    pub now: u64,
    pub offset: i64,
}

/// A control of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Go on at the reset.
    At,
    /// Not at the reset after all.
    Off,
    /// The reset is past: go on now.
    Now,
    /// Continue with another profile now.
    Carry,
}

/// The line's state between frames.
#[derive(Debug, Default)]
pub struct Line {
    pub plan: Option<Plan>,
    /// Its buttons where they were drawn, with the words they said.
    hits: Vec<(Press, Rect, String)>,
    hover: Option<Press>,
    pressed: Option<Press>,
    /// What it said last, for the description.
    said: Option<(Rect, String)>,
}

/// The profile Terminal `id` runs in, as the window knows it now, with the
/// one that would go on in its place.
pub(super) fn plan_of(route: &Connection, bar: &Bar, id: u32) -> Option<Plan> {
    use crate::app::new_tab;
    let profile = bar.profile_of(id)?;
    let profiles = bar.projects.profiles.as_deref().unwrap_or_default();
    let now = new_tab::now();
    let fallback = new_tab::fallback_for(profiles, &profile.id, |id| route.reading(id), now)
        .and_then(|to| profiles.iter().find(|listed| listed.id == to))
        .map(|to| if to.agent == profile.agent { to.called().to_owned() } else { to.title.clone() });
    Some(Plan { id: profile.id.clone(), name: profile.called().to_owned(), fallback, now, offset: new_tab::offset() })
}

impl Talk {
    /// That its plan stopped it, with the reset its agent told, while
    /// nothing happened since.
    fn limit(&self) -> Option<&J> {
        self.conv.state.get("usedUp").filter(|limit| **limit != J::Null)
    }

    /// When it goes on by itself, in ms since 1970.
    fn going_at(&self) -> Option<f64> {
        self.conv.state.get("goOn").and_then(|on| on.num("at"))
    }

    /// Whether the line stands over the field: its plan stopped it, and
    /// nothing runs or asks.
    fn going_shown(&self) -> bool {
        let quiet = self.conv.running().is_none() && !matches!(self.conv.phase(), "working" | "asking" | "compacting" | "stopping" | "starting");
        quiet && !self.followed && (self.limit().is_some() || self.going_at().is_some())
    }

    /// How high it stands, in points; none where it is not shown.
    pub(super) fn going_height(&self) -> f64 {
        if self.going_shown() { HIGH } else { 0. }
    }

    /// What it says, the same said shorter for a narrow column, and its
    /// controls with their words.
    fn going_forms(&self) -> (String, String, Vec<(Press, String)>) {
        let plan = self.going.plan.clone().unwrap_or_default();
        let name = if plan.name.is_empty() { "Its".to_owned() } else { format!("{}'s", plan.name) };
        let clock = |ms: f64| crate::usage::when((ms / 1000.) as u64, plan.now, plan.offset);
        let until = self.limit().and_then(|limit| limit.num("until")).or(self.going_at());
        let can = self.conv.state.arr("can").iter().any(|c| c.as_str() == Some("go-on"));
        let carry = (Press::Carry, plan.fallback.as_ref().map_or_else(|| "Continue With…".to_owned(), |to| format!("Continue with {to}")));
        let past = until.is_some_and(|until| until / 1000. <= plan.now as f64);
        // Where it cannot be known, it did not go on, and says why.
        if let Some(missed) = self.limit().and_then(|limit| limit.str("missed")) {
            let then = if past { "Did not go on at the reset".to_owned() } else { until.map_or_else(|| "Will not go on at the reset".to_owned(), |until| format!("Will not go on at {}", clock(until))) };
            let (why, short) = match missed {
                "terminal" => ("Moonship could not read the Terminal", "Could not read the Terminal."),
                _ => ("Moonship could not tell which conversation the chat holds", "Conversation not known."),
            };
            let controls = if past { vec![(Press::Now, "Go On Now".to_owned()), carry] } else { vec![carry] };
            return (format!("{then}: {why}."), short.to_owned(), controls);
        }
        if self.limit().is_some_and(|limit| limit.flag("passed")) {
            return (format!("{name} plan stopped this turn. The reset time it gave has passed: send a message to go on."), "Its reset time passed.".to_owned(), vec![carry]);
        }
        match (self.going_at(), until) {
            (Some(at), _) => (format!("Goes on at {} unless you write first.", clock(at)), format!("Goes on at {}.", clock(at)), vec![(Press::Off, "Don't Go On".to_owned()), carry]),
            (None, Some(until)) if past => (format!("{name} plan started anew at {}.", clock(until)), format!("Started anew at {}.", clock(until)), vec![(Press::Now, "Go On Now".to_owned())]),
            // Its button tells the time: the shortest words need not.
            (None, Some(until)) if can => (format!("{name} plan is used up until {}.", clock(until)), "Used up.".to_owned(), vec![(Press::At, format!("Go On at {}", clock(until))), carry]),
            (None, Some(until)) => (format!("{name} plan is used up until {}.", clock(until)), format!("Used up until {}.", clock(until)), vec![carry]),
            (None, None) => (format!("{name} plan is used up."), "Used up.".to_owned(), vec![carry]),
        }
    }

    /// Draws the line over the dock's top, `top`; where the dock's top is
    /// then.
    pub(super) fn paint_going(&mut self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, top: i32) -> i32 {
        self.going.hits.clear();
        self.going.said = None;
        if !self.going_shown() {
            return top;
        }
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let wide = |style: Style, words: &str| px(text::wide(style, words));
        let c = &t.chrome;
        let r = Rect { x: column.x, y: top - px(HIGH), width: column.width, height: px(HIGH - 6.) };
        p.fill(r, 12., tint(c.status[2], if t.is_dark() { 0x1f } else { 0x16 }));
        let (long, short, mut controls) = self.going_forms();
        // The controls from the right. Where all does not fit, the words
        // say it shorter first, then Continue says less, and last the
        // words are cut.
        let button = |words: &str| wide(Style::Quiet, words) + px(20.);
        let room = |controls: &[(Press, String)]| controls.iter().map(|(_, words)| button(words) + px(6.)).sum::<i32>();
        let fits = |words: &str, controls: &[(Press, String)]| px(12. + 14. + 8.) + wide(Style::Quiet, words) + px(8. + 5.) + room(controls) <= r.width;
        let words = if fits(&long, &controls) { long } else { short };
        if !fits(&words, &controls) {
            for (press, words) in &mut controls {
                if *press == Press::Carry {
                    *words = "Continue…".to_owned();
                }
            }
        }
        let mut x = r.x + r.width - px(5.);
        for (press, label) in controls.iter().rev() {
            let w = button(label);
            if x - w < r.x + px(30.) {
                break;
            }
            x -= w;
            let b = Rect { x, y: r.y + px(5.), width: w, height: r.height - px(10.) };
            let lit = self.going.hover == Some(*press);
            p.fill(b, 8., if lit { tint(c.label, 0x1c) } else { c.tile });
            p.text(Rect { x: b.x + px(10.), width: w - px(20.) + 1, ..b }, label, Style::Quiet, Align::Start, c.label);
            self.going.hits.push((*press, b, label.clone()));
            x -= px(6.);
        }
        // The plan's ring, empty, then the words, as much as fits.
        let ring = Rect { x: r.x + px(12.), y: r.y + (r.height - px(14.)) / 2, width: px(14.), height: px(14.) };
        marks::ring(p, ring, 0., Tone::Error, t);
        let at = ring.x + ring.width + px(8.);
        let room = (x - px(8.) - at).max(0);
        if room > px(24.) {
            p.text(Rect { x: at, y: r.y, width: room, height: r.height }, &words, Style::Quiet, Align::Start, c.label);
        }
        self.going.said = Some((r, words));
        r.y
    }

    /// The line in words, for the description.
    pub(super) fn describe_going(&self, out: &mut String) {
        use std::fmt::Write as _;
        let Some((r, words)) = &self.going.said else { return };
        let _ = writeln!(out, "profiles going {} {} {} {} {} | {words}", self.terminal, r.x, r.y, r.width, r.height);
        for (press, b, label) in &self.going.hits {
            let name = match press {
                Press::At => "at",
                Press::Off => "off",
                Press::Now => "now",
                Press::Carry => "carry",
            };
            let _ = writeln!(out, "button profiles-going-{name} {} {} {} {} | {label}", b.x, b.y, b.width, b.height);
        }
    }

    /// A pointer on the line: whether it took it.
    pub(super) fn going_input(&mut self, view: View, m: &Mouse) -> bool {
        let hit = self.going.hits.iter().find(|(_, r, _)| r.contains(m.x, m.y)).map(|(press, r, _)| (*press, *r));
        match m.kind {
            MouseKind::Moved => {
                let over = hit.map(|(press, _)| press);
                if over != self.going.hover {
                    self.going.hover = over;
                    view.tool_tip(over.map(|press| self.going_tip(press)).as_deref());
                    view.request_frame();
                }
                if hit.is_some() {
                    desktop::window::set_pointer(Pointer::Link);
                }
                hit.is_some()
            }
            MouseKind::Down if m.button == 0 => {
                self.going.pressed = hit.map(|(press, _)| press);
                hit.is_some()
            }
            MouseKind::Up if m.button == 0 => {
                let Some(pressed) = self.going.pressed.take() else { return false };
                if let Some((press, under)) = hit.filter(|(press, _)| *press == pressed) {
                    self.going_press(press, under);
                    view.request_frame();
                }
                true
            }
            _ => hit.is_some(),
        }
    }

    fn going_tip(&self, press: Press) -> String {
        let plan = self.going.plan.clone().unwrap_or_default();
        let until = self.limit().and_then(|limit| limit.num("until")).or(self.going_at()).map(|ms| crate::usage::when((ms / 1000.) as u64, plan.now, plan.offset)).unwrap_or_default();
        match press {
            Press::At => format!("Sends “{WORDS}” at {until}, once, if nobody writes before."),
            Press::Off => format!("Nothing is sent at {until}."),
            Press::Now => format!("Sends “{WORDS}” now."),
            Press::Carry => match &plan.fallback {
                Some(to) => format!("Starts {to} beside it, with what was said here in its field, to go on now."),
                None => "Choose a profile to start beside it, with what was said here in its field, to go on now.".to_owned(),
            },
        }
    }

    fn going_press(&mut self, press: Press, under: Rect) {
        match press {
            Press::At => {
                self.ask(J::obj().with("do", "go-on").with("at", "reset"));
            }
            Press::Off => {
                self.ask(J::obj().with("do", "go-on").with("at", "off"));
            }
            Press::Now => {
                self.ask(J::obj().with("do", "send").with("text", WORDS).with("files", J::Arr(vec![])).with("when", "now"));
            }
            Press::Carry => {
                let words = self.handed_words();
                self.wants.push(Want::Carry(self.terminal, under, words));
            }
        }
    }

    /// What is handed to the profile that goes on: what was asked and
    /// answered, oldest first, as much of the last as fits.
    fn handed_words(&self) -> String {
        let plan = self.going.plan.clone().unwrap_or_default();
        let agent = self.conv.agent_name().to_owned();
        let from = if plan.name.is_empty() { agent.clone() } else { plan.name.clone() };
        let mut parts: Vec<String> = Vec::new();
        let mut size = 0;
        let mut left_out = false;
        for item in self.conv.items.iter().rev().filter(|item| item.inside.is_none()) {
            let who = match item.kind.as_str() {
                "user" => "Asked",
                "text" => "Answered",
                _ => continue,
            };
            let said = item.str("text").trim();
            if said.is_empty() {
                continue;
            }
            let part = format!("{who}:\n{said}");
            if size + part.len() > HANDED {
                left_out = true;
                break;
            }
            size += part.len() + 2;
            parts.push(part);
        }
        parts.reverse();
        let mut words = format!("Go on with this work. It began in a conversation with {agent} in {from}, whose plan is used up, and stopped there. What was said, oldest first:");
        if left_out || self.conv.more {
            words += "\n\n(What was said before this is left out.)";
        }
        for part in parts {
            words += "\n\n";
            words += &part;
        }
        words
    }
}
