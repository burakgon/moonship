//! The notice over a chat's field while its plan stopped it and nothing
//! happened since: which limit, until when, and what can be done about it.
//! Go On at the reset sends "continue" then, once, unless somebody writes
//! first; Continue With starts another profile beside it now, handed what
//! was said here, in its field to send; where that one is another account of
//! the same agent, all of the chat goes on there instead (`carried`). What is
//! rarer is behind its dots:
//! the conversation put away until then, what its agent said, its Terminal.
//! As T3 Code's usage-limit banner
//! (`apps/web/src/components/chat/UsageLimitRecoveryBanner.tsx`) and
//! Orca's limit card (`native-chat/usage/NativeChatUsageLimitCard.tsx`),
//! in Moonship's words. Said where the agent told that its plan stopped
//! the turn, or where the plan of the profile it runs in is used up as its
//! computer reads it; Go On only where the agent told when the plan starts
//! anew: Claude Code and Codex as chats; nothing is guessed of the rest.

use super::view::{Talk, Want};
use crate::app::card::Paint;
use crate::app::icons::Icon;
use crate::app::look::{self, Kind, State};
use crate::app::new_tab::capital_first;
use crate::app::page::{self, Lit, Notice, NoticeLaid, Part, Tone};
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::js::J;
use desktop::window::{Mouse, MouseKind, Pointer, View};

/// The words a chat goes on with that keeps no note of its plan's stop: a
/// bare "continue" goes on with the smaller model Claude Code fell back to.
const WORDS: &str = "Continue where you left off. Retry with the same models you were using, including for subagents.";
/// What is handed to the profile that goes on, at most, in bytes: what was
/// said last is kept. T3 Code hands over 16,000 tokens at most
/// (`packages/provider-core/src/server/handoffBudget.ts`); this is read
/// in a field before it goes, so it is less.
const HANDED: usize = 32_000;
/// Its dots, as high as the buttons beside them, in points.
const DOTS: f64 = 26.;

/// What the window knows, as it draws, of the profile a chat runs in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The profile, by its id, and as it is called: "Work".
    pub id: String,
    pub name: String,
    /// What a press of Continue starts in its place, as it is called;
    /// none where one is to be chosen.
    pub fallback: Option<String>,
    /// How much that one's plan has left, in percent, where it was read.
    pub left: Option<u32>,
    /// That one is another account of the same agent: all of the chat goes on
    /// there, where its program can.
    pub same: bool,
    /// Now, in seconds since 1970, and the clock's offset.
    pub now: u64,
    pub offset: i64,
    /// Its plan is used up as its computer reads it, until when where that
    /// is told; and which of its limits.
    pub used_up: Option<Option<u64>>,
    pub limit: Option<String>,
}

/// A control of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Go on at the reset.
    At,
    /// Not at the reset after all.
    Off,
    /// The reset is past, or another model was chosen: go on now.
    Now,
    /// Only one model's limit is used up: another one is chosen.
    Model,
    /// Continue with another profile now.
    Carry,
    /// The rest, in a menu.
    More,
}

/// What the notice says: the same in fewer words each time, the longest
/// first; whether it can go on by now; and its controls, the most useful
/// first.
pub(super) type Forms = (Vec<String>, bool, Vec<(Press, String)>);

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
    let to = new_tab::fallback_for(profiles, &profile.id, |id| route.reading(id), now).and_then(|to| profiles.iter().find(|listed| listed.id == to));
    let left = to.and_then(|to| new_tab::least_left(&route.reading(&to.id)?, now));
    let same = to.is_some_and(|to| to.agent == profile.agent);
    let fallback = to.map(|to| if same { to.called().to_owned() } else { to.title.clone() });
    let told = route.reading(&profile.id);
    let used_up = told.as_ref().and_then(|told| new_tab::used_up(told, now));
    let limit = told.as_ref().and_then(|told| new_tab::used_up_limit(told, now));
    Some(Plan { id: profile.id.clone(), name: profile.called().to_owned(), fallback, left, same, now, offset: new_tab::offset(), used_up, limit })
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
        let plan = self.going.plan.as_ref()?;
        Some(PlanStop { case: Case::UsedUp, until: plan.used_up?, limit: called(plan.limit.as_deref(), None) })
    }

    /// The note its program keeps of that, while nothing was said since.
    fn limit_note(&self) -> Option<&super::model::Item> {
        self.conv.items.iter().rev().take(24).find(|item| super::failure::kind(item) == Some("limit")).filter(|item| !item.j.arr("actions").is_empty())
    }

    /// That its agent goes on by itself at the reset, without Moonship.
    fn goes_on_itself(&self) -> bool {
        self.conv.state.get("goOn").and_then(|on| on.str("by")) == Some("agent")
    }

    /// Whether the notice stands over the field: its plan stopped it, or is
    /// used up, and nothing runs or asks.
    pub(super) fn going_shown(&self) -> bool {
        // One that goes on elsewhere has nothing more to do about it here.
        let quiet = !self.conv.at_work() && !self.goes_on_elsewhere();
        quiet && (self.going_at().is_some() || self.limit().is_some() || self.used_up_read().is_some())
    }

    /// The plan's stop as it stands: told by its agent, or read.
    fn going_stop(&self) -> Option<crate::plan_stop::PlanStop> {
        crate::plan_stop::PlanStop::of_state(&self.conv.state).or_else(|| self.used_up_read())
    }

    /// What it says, in the words of its plan's stop that every place says
    /// (`plan_stop`), and its controls with their words.
    pub(super) fn going_forms(&self) -> Forms {
        use crate::plan_stop::{Case, PlanStop};
        let plan = self.going.plan.clone().unwrap_or_default();
        let whose = if plan.name.is_empty() { "Its".to_owned() } else { format!("{}'s", plan.name) };
        let clock = |at: u64| crate::usage::when(at, plan.now, plan.offset);
        // Read, not told: nothing was stopped that could go on at the reset.
        let can = self.used_up_read().is_none() && self.can("go-on");
        let way = if self.carries(&plan) { "as" } else { "with" };
        let carry = (Press::Carry, plan.fallback.as_ref().map_or_else(|| "Continue With…".to_owned(), |to| format!("Continue {way} {to}")));
        let Some(stop) = self.going_stop() else { return (vec![String::new()], false, vec![carry]) };
        let now = plan.now;
        let case = stop.case_at(now);
        let go = || (Press::Now, "Go On Now".to_owned());
        let mut controls = match case {
            // Where it cannot be known, it did not go on, and says why.
            Case::WillNot(_) if stop.until.is_some_and(|until| until <= now) => vec![go(), carry],
            Case::WillNot(_) => vec![carry],
            Case::Passed => vec![go(), carry],
            Case::GoesOn => vec![(Press::Off, "Don't Go On".to_owned()), carry],
            Case::Anew => vec![go()],
            Case::UsedUp => match stop.until.filter(|_| can) {
                Some(until) => vec![(Press::At, format!("Go On at {}", clock(until))), carry],
                None => vec![carry],
            },
        };
        // One model's limit is no limit of the others: with another one it
        // goes on now.
        let note = self.limit_note().filter(|_| matches!(case, Case::UsedUp | Case::WillNot(_)));
        if let Some((_, name)) = self.opened.helps.chosen.as_ref().filter(|(of, _)| note.is_some_and(|note| note.id == *of)) {
            controls.insert(0, (Press::Now, super::failure::goes_on_with(name)));
        } else if note.is_some_and(|note| self.opened.helps.models && note.j.arr("actions").iter().any(|action| action.str("id") == Some(crate::chat::failed::MODEL))) {
            controls.insert(0, (Press::Model, "Choose Model…".to_owned()));
        }
        let long = if case == Case::GoesOn && self.goes_on_itself() {
            let when = stop.until.map_or_else(|| "at the reset".to_owned(), |until| format!("at {}", clock(until)));
            format!("{} goes on {when} by itself.", self.conv.agent_name())
        } else if let Some((n, of)) = self.conv.state.get("goOn").and_then(|on| on.num("try").zip(on.num("tries"))).filter(|_| case == Case::GoesOn) {
            let when = stop.until.map(|until| format!(" at {}", clock(until))).unwrap_or_default();
            format!("Still used up. Tries again{when} ({n} of {of}).")
        } else {
            stop.long(now, &whose, &clock)
        };
        let mut words = Vec::new();
        let which = PlanStop { case: Case::UsedUp, until: None, ..stop.clone() }.long(now, &whose, &clock);
        // In the fewest words that still name the limit.
        let brief = format!("{} used up.", if stop.limit == "usage limit" { "Plan".to_owned() } else { capital_first(&stop.limit) });
        // Its button tells the time: with little room the words need not.
        let timed = matches!(controls.first(), Some((Press::At, _)));
        match (&plan.fallback, plan.left) {
            // Which limit it waits for.
            _ if case == Case::GoesOn && !long.starts_with("Still") => words.push(format!("{which} {long}")),
            // What the other account has left, where one can go on with it:
            // rather than the time, where a button beside it tells that.
            (Some(to), Some(left)) if controls.iter().any(|(press, _)| *press == Press::Carry) => {
                words.push(format!("{long} {to} has {left}% left."));
                if timed {
                    words.extend([&which, &brief].map(|said| format!("{said} {to} has {left}% left.")));
                }
            }
            _ => {}
        }
        if timed {
            words.extend([long, brief, "Plan used up.".to_owned()]);
            words.dedup();
        } else {
            words.extend([long, format!("{}.", stop.line(now, &clock))]);
        }
        (words, matches!(case, Case::Anew | Case::Passed), controls)
    }

    /// What is behind its dots, but for what `shown` has: another profile
    /// than the one that would go on, the conversation put away until its
    /// plan starts anew, what its agent said, and its Terminal.
    fn going_more(&self, shown: &[Press]) -> Vec<(String, bool, String)> {
        let plan = self.going.plan.clone().unwrap_or_default();
        let line = |name: String, does: &str| (name, false, format!("going:{does}"));
        let mut lines = Vec::new();
        for (press, name) in self.going_forms().2 {
            let does = match press {
                _ if shown.contains(&press) => continue,
                Press::At => "at",
                Press::Off => "off",
                Press::Now => "now",
                Press::Model => "model",
                Press::Carry => "carry",
                Press::More => continue,
            };
            lines.push(line(name, does));
        }
        if self.opened.helps.others {
            lines.push(line("Continue with Another Agent…".to_owned(), "another"));
        }
        if let Some(until) = self.going_stop().and_then(|stop| stop.until).filter(|until| *until > plan.now) {
            lines.push(line(format!("Snooze Until {}", crate::usage::when(until, plan.now, plan.offset)), "snooze"));
        }
        if self.followed {
            lines.push(line("Show Terminal".to_owned(), "terminal"));
        }
        if self.limit_note().is_some_and(|note| !note.str("more").trim().is_empty()) {
            lines.push(Default::default());
            lines.push(line("Copy What It Said".to_owned(), "copy"));
        }
        lines
    }

    /// A line of the menu behind its dots was chosen.
    pub(super) fn going_picked(&mut self, key: &str) {
        let press = match key.strip_prefix("going:").unwrap_or_default() {
            "at" => Press::At,
            "off" => Press::Off,
            "now" => Press::Now,
            "model" => Press::Model,
            "carry" => Press::Carry,
            "another" => return self.wants.push(Want::Another(self.terminal)),
            "terminal" => return self.wants.push(Want::Terminal(self.terminal)),
            "snooze" => {
                let now = self.going.plan.as_ref().map_or(0, |plan| plan.now);
                if let Some(after) = self.going_stop().and_then(|stop| stop.until).and_then(|until| until.checked_sub(now)).filter(|after| *after > 0) {
                    self.wants.push(Want::Snooze(self.terminal, after));
                }
                return;
            }
            "copy" => {
                if let Some((id, words)) = self.limit_note().map(|note| (note.id.clone(), note.str("more").trim().to_owned())) {
                    self.copy(format!("{id}/failure"), words);
                }
                return;
            }
            _ => return,
        };
        let under = self.going.hits.iter().find(|(of, ..)| *of == Press::More).map(|(_, r, _)| *r).unwrap_or_default();
        self.going_press(press, under);
    }

    /// How it stands in `r`: with the most words that have room beside its
    /// buttons. Then Continue says less, then it goes behind the dots too, and
    /// last the words are cut.
    fn going_laid(&self, r: Rect, scale: f64) -> (NoticeLaid, String, Vec<(Press, String)>, Option<Rect>) {
        let (all, _, mut controls) = self.going_forms();
        controls.truncate(2);
        let short = all.last().cloned().unwrap_or_default();
        let mut forms: Vec<(String, Vec<(Press, String)>)> = all.into_iter().map(|words| (words, controls.clone())).collect();
        let less = controls.iter().map(|(press, name)| (*press, if *press == Press::Carry { "Continue…".to_owned() } else { name.clone() })).collect();
        forms.extend([(short.clone(), less), (short, controls.into_iter().take(1).collect())]);
        let px = |v: f64| (v * scale).round() as i32;
        let last = forms.len() - 1;
        let mut laid = forms.into_iter().enumerate().map(|(n, (words, controls))| {
            let shown: Vec<Press> = controls.iter().map(|(press, _)| *press).collect();
            let dots = (!self.going_more(&shown).is_empty()).then(|| Rect { x: r.x + r.width - px(4. + DOTS), y: r.y + (r.height - px(DOTS)) / 2, width: px(DOTS), height: px(DOTS) });
            let room = Rect { width: dots.map_or(r.width, |dots| dots.x - px(2.) - r.x), ..r };
            let labels: Vec<&str> = controls.iter().map(|(_, name)| name.as_str()).collect();
            let mut laid = page::notice_at(room, &Notice { words: &words, buttons: &labels, boxed: true, ..Notice::default() }, scale);
            laid.rect = r;
            (n == last || laid.shown == words, (laid, words, controls, dots))
        });
        laid.find_map(|(fits, laid)| fits.then_some(laid)).unwrap_or_default()
    }

    /// Draws the notice in `r`, and says what it says.
    pub(super) fn paint_going(&mut self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect) -> String {
        let ready = self.going_forms().1;
        let (laid, words, controls, dots) = self.going_laid(r, p.scale);
        let labels: Vec<&str> = controls.iter().map(|(_, name)| name.as_str()).collect();
        // A clock while its plan is waited for, never red: a tick once it can
        // go on.
        let (tone, icon) = if ready { (Tone::Good, None) } else { (Tone::Warn, Some(Icon::Clock)) };
        let n = Notice { tone, icon, words: &words, buttons: &labels, boxed: true };
        let lit = Lit::hover(self.going.hover.and_then(|over| controls.iter().position(|(press, _)| *press == over)).map(Part::NoticeButton));
        page::notice(p, &laid, &n, lit, t, &mut page::quiet);
        if let Some(dots) = dots {
            let state = State::hover(self.going.hover == Some(Press::More));
            look::button(p, dots, "", None, Kind::Plain, state, t);
            p.sized(dots, Icon::More, 14., if state.hover { t.chrome.label } else { t.chrome.secondary });
        }
        let buttons = controls.into_iter().enumerate().filter_map(|(n, (press, name))| Some((press, laid.spots.rect(Part::NoticeButton(n))?, name)));
        self.going.hits = buttons.chain(dots.map(|dots| (Press::More, dots, "More".to_owned()))).collect();
        self.going.said = Some((r, words.clone()));
        words
    }

    /// Whether all of it goes on under what starts in its profile's place,
    /// rather than a new chat that is told what was said.
    fn carries(&self, plan: &Plan) -> bool {
        plan.same && self.can(super::carried::ACCOUNT)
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
                Press::Model => "model",
                Press::Carry => "carry",
                Press::More => "more",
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
            Press::At => format!("Goes on by itself at {until}, once, if nobody writes before."),
            Press::Off => format!("Nothing is sent at {until}."),
            Press::Now => "Asks it to go on where it left off.".to_owned(),
            Press::Model => "Only this model's limit is used up: with another one it goes on now.".to_owned(),
            Press::Carry => match &plan.fallback {
                Some(to) => {
                    let left = plan.left.map(|left| format!(" It has {left}% left.")).unwrap_or_default();
                    if self.carries(&plan) {
                        format!("All of it goes on as {to}, from where it was stopped. It asks first.{left}")
                    } else {
                        format!("Starts {to} beside it, with what was said here in its field, to go on now.{left}")
                    }
                }
                None => "Choose a profile to start beside it, with what was said here in its field, to go on now.".to_owned(),
            },
            Press::More => "More".to_owned(),
        }
    }

    pub(super) fn going_press(&mut self, press: Press, under: Rect) {
        match press {
            Press::At => {
                self.ask(J::obj().with("do", "go-on").with("at", "reset"));
            }
            Press::Off => {
                self.ask(J::obj().with("do", "go-on").with("at", "off"));
            }
            // By its note its program asks for it in its own words, and once.
            Press::Now => {
                let ask = match self.limit_note() {
                    Some(note) => J::obj().with("do", "act").with("id", note.id.as_str()).with("action", crate::chat::failed::GO),
                    None => J::obj().with("do", "send").with("text", WORDS).with("files", J::Arr(vec![])).with("when", "now"),
                };
                self.ask(ask);
                self.has_sent();
            }
            Press::Model => self.wants.push(Want::Menu(self.terminal, "model".into(), self.dock.model)),
            Press::More => {
                let shown: Vec<Press> = self.going.hits.iter().map(|(press, ..)| *press).collect();
                let lines = self.going_more(&shown);
                self.wants.push(Want::Pick(self.terminal, lines, Some(under)));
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

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::super::failure::Helps;
    use super::*;
    use crate::app::theme::DARK;

    const NOW: u64 = 1_797_000_000;
    const UNTIL: u64 = NOW + 3 * 3600;
    const NOTE: &str = r#"{"id":"n","kind":"note","turn":"t","at":3,"tone":"warn","text":"Your 5-hour limit is used up.","more":"You've hit your session limit","failure":{"kind":"limit"},"actions":[{"id":"go-on","name":"Go On"},{"id":"other-account","name":"Continue with Another Agent…"}]}"#;

    /// A chat its plan stopped, with what its program tells of that.
    fn stopped(case: &str, state: &str, note: &str) -> Talk {
        let mut talk = chat();
        let until = UNTIL * 1000;
        let set = if note.is_empty() { String::new() } else { format!(r#","set":[{{"id":"t","kind":"turn","at":2,"end":"failed"}},{note}]"#) };
        hears(&mut talk, &[format!(r#"{{"state":{{"phase":"quiet","usedUp":{{"until":{until}}},"planStop":{{"case":"{case}","until":{until},"limit":"5-hour limit"}}{state}}}{set}}}"#)]);
        talk.going.plan = Some(Plan { id: "claude@work".into(), name: "Work".into(), fallback: Some("Personal".into()), left: Some(62), now: NOW, ..Plan::default() });
        talk
    }

    fn at() -> String {
        crate::usage::when(UNTIL, NOW, 0)
    }

    fn names(talk: &Talk) -> Vec<String> {
        talk.going_forms().2.into_iter().map(|(_, name)| name).collect()
    }

    fn more(talk: &Talk) -> Vec<String> {
        let shown: Vec<Press> = talk.going_forms().2.into_iter().map(|(press, _)| press).take(2).collect();
        talk.going_more(&shown).into_iter().map(|(name, ..)| name).collect()
    }

    /// Which limit, until when, and what another account has left: in a chat
    /// of a Terminal, too, where it had been left to the Terminal to say.
    #[test]
    fn a_limit_says_which_one_and_until_when() {
        let at = at();
        for followed in [false, true] {
            let mut talk = stopped("used-up", r#","can":["go-on"]"#, NOTE);
            talk.followed = followed;
            let (words, ready, _) = talk.going_forms();
            assert!(talk.going_shown() && !ready);
            let until = format!("Work's 5-hour limit is used up until {at}.");
            let whole = format!("{until} Personal has 62% left.");
            let fewer = ["Work's 5-hour limit is used up. Personal has 62% left.", "5-hour limit used up. Personal has 62% left.", until.as_str(), "5-hour limit used up.", "Plan used up."];
            assert_eq!((words[0].as_str(), &words[1..]), (whole.as_str(), &fewer.map(str::to_owned)[..]));
            assert!(talk.going_tip(Press::Carry).ends_with(" It has 62% left."), "{}", talk.going_tip(Press::Carry));
            assert_eq!(names(&talk), [format!("Go On at {at}"), "Continue with Personal".to_owned()]);
        }
        // One whose name says no more than that is its plan.
        let mut talk = stopped("used-up", "", NOTE);
        hears(&mut talk, &[format!(r#"{{"state":{{"phase":"quiet","can":["go-on"],"planStop":{{"case":"used-up","until":{},"limit":"usage limit"}}}}}}"#, UNTIL * 1000)]);
        let until = format!("Work's plan is used up until {at}.");
        assert_eq!(talk.going_forms().0[1..], ["Work's plan is used up. Personal has 62% left.", "Plan used up. Personal has 62% left.", until.as_str(), "Plan used up."]);
        // What the computer of a chat reads, where nothing was stopped yet.
        let mut talk = chat();
        assert!(!talk.going_shown());
        talk.going.plan = Some(Plan { name: "Work".into(), now: NOW, used_up: Some(Some(UNTIL)), limit: Some("weekly limit".into()), ..Plan::default() });
        assert!(talk.going_shown());
        assert_eq!((talk.going_forms().0[0].as_str(), names(&talk)), (format!("Work's weekly limit is used up until {at}.").as_str(), vec!["Continue With…".to_owned()]));
    }

    /// Set to go on it says so, and who does it: where that is its agent
    /// itself, Moonship offers no other way to have it so.
    #[test]
    fn one_that_goes_on_says_who_does_it_and_can_be_kept_from_it() {
        let at = at();
        let told = |by: &str| {
            let talk = stopped("goes-on", &format!(r#","can":["go-on"],"goOn":{{"at":{}{by}}}"#, UNTIL * 1000), NOTE);
            (talk.going_forms().0, names(&talk))
        };
        let controls = vec!["Don't Go On".to_owned(), "Continue with Personal".to_owned()];
        assert_eq!(told(""), (vec![format!("Work's 5-hour limit is used up. Goes on at {at} unless you write first."), format!("Goes on at {at} unless you write first."), format!("Goes on at {at}.")], controls.clone()));
        // Its limit held on as it went.
        let again = format!("Still used up. Tries again at {at} (2 of 3).");
        assert_eq!(told(r#","try":2,"tries":3"#), (vec![format!("{again} Personal has 62% left."), again, format!("Goes on at {at}.")], controls.clone()));
        let own = format!("Claude Code goes on at {at} by itself.");
        let (words, ways) = told(r#","by":"agent""#);
        assert_eq!((words[1].replace("The agent", "Claude Code"), ways), (own, controls));
    }

    /// One model's limit is none of the others: another is chosen first, and
    /// then it goes on with that one, once, as its program asks for it.
    #[test]
    fn with_one_models_limit_another_model_is_chosen_first() {
        let note = NOTE.replace(r#""actions":["#, r#""actions":[{"id":"other-model","name":"Choose Model…"},"#);
        let mut talk = stopped("used-up", "", &note);
        assert_eq!(names(&talk), ["Continue with Personal"]);
        talk.opened.helps = Helps { models: true, others: true, ..Helps::default() };
        assert_eq!(names(&talk), ["Choose Model…", "Continue with Personal"]);
        talk.going_press(Press::Model, Rect::default());
        assert!(matches!(&talk.wants[..], [Want::Menu(1, model, _)] if model == "model"));
        talk.opened.helps.chosen = Some(("n".into(), "Sonnet 5.6".into()));
        assert_eq!(names(&talk), ["Continue with Sonnet 5.6", "Continue with Personal"]);
        talk.going_press(Press::Now, Rect::default());
        let asked = &talk.asked.last().unwrap().1;
        assert_eq!((asked.str("do"), asked.str("id"), asked.str("action")), (Some("act"), Some("n"), Some("carry-on")));
    }

    /// Once its plan started anew, and where the time it gave was over, a
    /// press goes on: with a sign of its own, no clock and no warning.
    #[test]
    fn once_the_plan_started_anew_one_press_goes_on() {
        let mut talk = stopped("used-up", r#","can":["go-on"]"#, "");
        talk.going.plan.as_mut().unwrap().now = UNTIL + 60;
        let (words, ready, _) = talk.going_forms();
        assert!(ready && words[0].starts_with("Work's 5-hour limit started anew at "), "{words:?}");
        assert_eq!(names(&talk), ["Go On Now"]);
        // Without a note of its program's the window says what it asks for.
        talk.going_press(Press::Now, Rect::default());
        assert_eq!(talk.asked.last().unwrap().1.str("text"), Some(WORDS));
        assert_eq!(names(&stopped("passed", "", NOTE)), ["Go On Now", "Continue with Personal"]);
        // One whose going on failed says why, as ever.
        assert_eq!(names(&stopped("will-not-terminal", "", NOTE)), ["Continue with Personal"]);
    }

    /// Behind its dots: another agent, the conversation put away until then,
    /// its Terminal and what its agent said, and only what can be done.
    #[test]
    fn the_rest_is_behind_its_dots() {
        let at = at();
        let mut talk = stopped("used-up", r#","can":["go-on"]"#, NOTE);
        talk.opened.helps.others = true;
        assert_eq!(more(&talk), ["Continue with Another Agent…", &format!("Snooze Until {at}"), "", "Copy What It Said"]);
        talk.followed = true;
        assert_eq!(more(&talk)[2], "Show Terminal");
        talk.picked("going:snooze");
        talk.picked("going:terminal");
        talk.picked("going:another");
        talk.picked("going:copy");
        assert!(matches!(&talk.wants[..], [Want::Snooze(1, 10_800), Want::Terminal(1), Want::Another(1), Want::Clipboard(words)] if words == "You've hit your session limit"), "{:?}", talk.wants);
        let mut talk = stopped("used-up", "", "");
        talk.going.plan.as_mut().unwrap().now = UNTIL + 1;
        assert!(more(&talk).is_empty());
        // What had no room beside the words is there as well.
        let talk = stopped("used-up", r#","can":["go-on"]"#, "");
        assert_eq!(talk.going_more(&[Press::At]).into_iter().map(|(name, ..)| name).collect::<Vec<_>>(), ["Continue with Personal".to_owned(), format!("Snooze Until {at}")]);
    }

    /// In every width all that is pressed lies in the notice, apart from the
    /// rest of it, and its words are whole as long as fewer of them fit.
    #[test]
    fn it_says_less_the_less_room_it_has() {
        let talk = stopped("used-up", r#","can":["go-on"]"#, NOTE);
        let mut seen = Vec::new();
        for width in (260..=1000).step_by(20) {
            let r = Rect { x: 40, y: 500, width, height: 34 };
            let (laid, words, controls, dots) = talk.going_laid(r, 1.);
            let mut spots: Vec<Rect> = (0..controls.len()).filter_map(|n| laid.spots.rect(Part::NoticeButton(n))).chain(dots).collect();
            assert_eq!((spots.len(), laid.rect), (controls.len() + 1, r), "{width}");
            spots.sort_by_key(|spot| spot.x);
            let words_at = laid.spots.rect(Part::Words).unwrap();
            assert!(words_at.x + words_at.width <= spots[0].x && spots.windows(2).all(|two| two[0].x + two[0].width <= two[1].x), "{width}: {spots:?}");
            assert!(spots.iter().all(|spot| spot.x >= r.x && spot.x + spot.width <= r.x + r.width && spot.y >= r.y && spot.y + spot.height <= r.y + r.height), "{width}");
            assert!(laid.shown == words || controls.len() == 1, "{width}: {words}");
            seen.push((words, controls.len()));
        }
        seen.dedup();
        let (all, _, _) = talk.going_forms();
        let last = all.len() - 1;
        let told: Vec<(usize, usize)> = seen.iter().map(|(words, controls)| (all.iter().position(|form| form == words).unwrap(), *controls)).collect();
        assert_eq!((told.first(), told.last()), (Some(&(last, 1)), Some(&(0, 2))), "{seen:?}");
        // More with more room, and never less again. Of two about as long one
        // may never be seen: how wide each is lies with the letters.
        assert!(told.windows(2).all(|two| two[1].0 <= two[0].0 && two[1].1 >= two[0].1) && told.len() >= last, "{seen:?}");
        for telling in ["5-hour limit used up.", "5-hour limit used up. Personal has 62% left.", "Work's 5-hour limit is used up. Personal has 62% left."] {
            assert!(seen.iter().any(|(words, _)| words == telling), "{telling}: {seen:?}");
        }
    }

    #[test]
    fn it_is_drawn_with_its_dots_and_tells_each_control() {
        let mut talk = stopped("used-up", r#","can":["go-on"]"#, NOTE);
        let mut marks = Vec::new();
        let said = talk.paint_going(&mut Paint { marks: &mut marks, scale: 1. }, &DARK, Rect { x: 40, y: 500, width: 900, height: 34 });
        let mut out = String::new();
        talk.describe_going(&mut out);
        let at = at();
        assert!(out.lines().next().unwrap().ends_with(&format!("| {said}")) && said.ends_with("Personal has 62% left."), "{out}");
        for (name, label) in [("at", format!("Go On at {at}")), ("carry", "Continue with Personal".to_owned()), ("more", "More".to_owned())] {
            assert!(out.lines().any(|line| line.starts_with(&format!("button profiles-going-{name} ")) && line.ends_with(&format!("| {label}"))), "{name}: {out}");
        }
    }
}
