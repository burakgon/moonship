//! The notice over a chat's field while its plan stopped it and nothing
//! happened since: until when, and what can be done about it. Go On at the reset sends "continue"
//! then, once, unless somebody writes first; Continue With starts another
//! profile beside it now, handed what was said here, in its field to send.
//! As T3 Code's usage-limit banner
//! (`apps/web/src/components/chat/UsageLimitRecoveryBanner.tsx`) and
//! Orca's limit card (`native-chat/usage/NativeChatUsageLimitCard.tsx`),
//! in Moonship's words. Said where the agent told that its plan stopped
//! the turn, or where the plan of the profile it runs in is used up as its
//! computer reads it; Go On only where the agent told when the plan starts
//! anew: Claude Code and Codex as chats; nothing is guessed of the rest.

use super::view::{Talk, Want};
use crate::app::sidebar::Rect;
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::js::J;
use desktop::window::{Mouse, MouseKind, Pointer, View};

/// The words a chat goes on with, as its program sends them at a reset.
const WORDS: &str = "continue";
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
    /// Its plan is used up as its computer reads it, until when where that
    /// is told.
    pub used_up: Option<Option<u64>>,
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

/// The notice's state between frames.
#[derive(Debug, Default)]
pub struct Line {
    pub plan: Option<Plan>,
    /// Its buttons where they were drawn, with the words they said.
    pub(super) hits: Vec<(Press, Rect, String)>,
    pub(super) hover: Option<Press>,
    pressed: Option<Press>,
    /// What it said last, for the description.
    pub(super) said: Option<(Rect, String)>,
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
    let used_up = route.reading(&profile.id).as_ref().and_then(|told| new_tab::used_up(told, now));
    Some(Plan { id: profile.id.clone(), name: profile.called().to_owned(), fallback, now, offset: new_tab::offset(), used_up })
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

    /// That the plan of the profile it runs in is used up, as its computer
    /// reads it, where the agent told nothing of it: no turn was stopped
    /// for it yet, or it was told before this window began.
    fn used_up_read(&self) -> Option<crate::plan_stop::PlanStop> {
        use crate::plan_stop::{Case, PlanStop, called};
        if self.limit().is_some() || self.going_at().is_some() {
            return None;
        }
        let until = self.going.plan.as_ref()?.used_up?;
        Some(PlanStop { case: Case::UsedUp, until, limit: called(None, None) })
    }

    /// Whether the notice stands over the field: its plan stopped it, or is
    /// used up, and nothing runs or asks. A Terminal says so itself, but not
    /// that the conversation is to go on at the reset.
    pub(super) fn going_shown(&self) -> bool {
        let quiet = self.conv.running().is_none() && !matches!(self.conv.phase(), "working" | "asking" | "compacting" | "stopping" | "starting");
        quiet && (self.going_at().is_some() || !self.followed && (self.limit().is_some() || self.used_up_read().is_some()))
    }

    /// What it says, the same said shorter for a narrow column, and its
    /// controls with their words: the words of its plan's stop, as every
    /// place says them (`plan_stop`).
    pub(super) fn going_forms(&self) -> (String, String, Vec<(Press, String)>) {
        use crate::plan_stop::{Case, PlanStop};
        let plan = self.going.plan.clone().unwrap_or_default();
        let whose = if plan.name.is_empty() { "Its".to_owned() } else { format!("{}'s", plan.name) };
        let clock = |at: u64| crate::usage::when(at, plan.now, plan.offset);
        // Read, not told: nothing was stopped that could go on at the reset.
        let read = self.used_up_read();
        let can = read.is_none() && self.conv.state.arr("can").iter().any(|c| c.as_str() == Some("go-on"));
        let carry = (Press::Carry, plan.fallback.as_ref().map_or_else(|| "Continue With…".to_owned(), |to| format!("Continue with {to}")));
        let Some(stop) = PlanStop::of_state(&self.conv.state).or(read) else { return (String::new(), String::new(), vec![carry]) };
        let (now, until) = (plan.now, stop.until);
        let long = stop.long(now, &whose, &clock);
        let controls = match stop.case_at(now) {
            // Where it cannot be known, it did not go on, and says why.
            Case::WillNot(_) if until.is_some_and(|until| until <= now) => vec![(Press::Now, "Go On Now".to_owned()), carry],
            Case::WillNot(_) | Case::Passed => vec![carry],
            Case::GoesOn => vec![(Press::Off, "Don't Go On".to_owned()), carry],
            Case::Anew => vec![(Press::Now, "Go On Now".to_owned())],
            Case::UsedUp => match until.filter(|_| can) {
                Some(until) => vec![(Press::At, format!("Go On at {}", clock(until))), carry],
                None => vec![carry],
            },
        };
        // Its button tells the time: the shortest words need not.
        let short = match controls.first() {
            Some((Press::At, _)) => "Plan used up.".to_owned(),
            _ => format!("{}.", stop.line(now, &clock)),
        };
        (long, short, controls)
    }

    /// The notice in words, for the description.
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
