//! Going on when a plan starts anew. A conversation its plan stopped
//! sends "continue" once when the plan resets: where the person asked for
//! it, or where the setting `go-on-at-reset` says so for every one its
//! plan stops.
//!
//! Only a conversation its plan stopped: a turn that ended failed because
//! its agent said the plan is used up. A limit told in a turn that goes on
//! with extra usage or another model, and ends well, is none. At the reset
//! "continue" goes only while that failed turn is still the last thing
//! that happened: no turn since, no message of a person's since (by its
//! id: one taken back and another written is written), nothing waiting,
//! no Stop since, the same profile, and the same conversation: the agent's
//! own id of it, as it told it, so that `/clear`, `/new`, a resume of
//! another, a copy in its place or the agent begun anew under another id
//! each take it off. Anything else takes it off without a word, and the
//! line over the field goes. Where that cannot be known, it does not go on:
//! a reset already past when the turn stopped tells a time that is stale or
//! wrong, what was said in the Terminal meanwhile may not have been read
//! back, and a conversation whose id was never told cannot be told apart.
//!
//! As T3 Code's usage-limit recovery
//! (`apps/server/src/orchestration-v2/usageLimitRecovery.ts`): once for
//! one reset, never for a reset more than a day gone, and a message the
//! person sends takes it off. Kept in the journal's head, so that a chat
//! whose program was replaced meanwhile still goes on.
use super::{J, Talk, js};
use crate::chat::drive::Driver;
use crate::chat::drive::claude::tools::{AGENT, RUN};
use crate::chat::drive::flows;
use std::time::{Duration, Instant};

/// What is sent at the reset.
pub const WORDS: &str = "continue";
/// How the key of that message begins: the time it was to go follows, and
/// which try it was after a limit that held on.
const WENT: &str = "go-on-";
/// Why it does not go on while a message waits; and why what waits does
/// not go by itself after the turn its plan stopped.
pub(super) const WAITS: &str = "A message waits to be sent: send it once its plan starts anew.";
/// Why one whose reset was over when it stopped does not go on.
const PASSED: &str = "Its plan stopped this turn. The reset time it gave has passed: send a message to go on.";
/// So long after its limit was found to hold still it tries again, one after
/// the other; then it gives up, as T3 Code does
/// (`packages/shared/src/orchestrationV2ThreadError.ts`).
const AGAIN: [f64; 3] = [120_000.0, 300_000.0, 900_000.0];
/// How long after the reset it goes: the agent's own clock may be a
/// little behind this computer's.
const AFTER: f64 = 20_000.0;
/// A reset this long gone is not gone on from, as T3 Code's 24 hours; and
/// an arming older than its limit lasts and this goes by itself.
const LATE: f64 = 86_400_000.0;

/// A turn its plan stopped.
#[derive(Debug, Clone, PartialEq)]
struct Stopped {
    turn: String,
    /// When it stopped, in ms since 1970.
    at: f64,
    /// The agent's own id of the conversation then; empty where it told
    /// none.
    session: String,
    /// The last message of a person's then, by its id.
    user: Option<String>,
    /// When its plan starts anew, in ms since 1970, and how long its limit
    /// lasts, in ms: where its agent told them.
    until: Option<f64>,
    span: Option<f64>,
    /// What its agent called the limit (0.29): "5-hour limit".
    name: Option<String>,
    /// The setting armed it once, or a person took that off: the setting
    /// arms it no more.
    offered: bool,
    /// What was said in its Terminal since could not be read back: whether
    /// it is still the last thing there is not known.
    unread: bool,
    /// What took off its going on where it could not be known: "terminal"
    /// or "conversation".
    missed: Option<String>,
    /// Which of its tries after a limit that held on `until` is, 0 where it is
    /// the reset its agent told.
    again: usize,
}

/// It goes on at `at`, as armed at `since` (both ms since 1970) in the
/// profile then.
#[derive(Debug, Clone, PartialEq)]
struct Armed {
    at: f64,
    since: f64,
    profile: String,
}

#[derive(Debug, Default)]
pub struct GoingOn {
    stopped: Option<Stopped>,
    armed: Option<Armed>,
    /// The turn its agent said the plan stops, until that turn ends.
    stopping: Option<String>,
    /// Its time came while its agent could not take a message: asked once.
    asked: bool,
    /// The setting as a test fixes it; else as the settings file says.
    fixed: Option<bool>,
}

/// The profile this program runs in, by its id: none outside one.
fn profile() -> String {
    std::env::var(crate::profiles::VARIABLE).unwrap_or_default()
}

impl Stopped {
    fn kept(&self) -> J {
        let mut kept = J::obj().with("turn", self.turn.as_str()).with("at", self.at).with("session", self.session.as_str());
        if let Some(user) = &self.user {
            kept.set("user", user.as_str());
        }
        if let Some(until) = self.until {
            kept.set("until", until);
        }
        if let Some(span) = self.span {
            kept.set("span", span);
        }
        if let Some(name) = &self.name {
            kept.set("name", name.as_str());
        }
        for (key, on) in [("offered", self.offered), ("unread", self.unread)] {
            if on {
                kept.set(key, true);
            }
        }
        if let Some(missed) = &self.missed {
            kept.set("missed", missed.as_str());
        }
        if self.again > 0 {
            kept.set("again", self.again);
        }
        kept
    }

    fn of(kept: &J) -> Option<Stopped> {
        Some(Stopped {
            turn: kept.str("turn")?.to_owned(),
            at: kept.num("at")?,
            session: kept.str("session").unwrap_or_default().to_owned(),
            user: kept.str("user").map(str::to_owned),
            until: kept.num("until"),
            span: kept.num("span"),
            name: kept.str("name").map(str::to_owned),
            offered: kept.flag("offered"),
            unread: kept.flag("unread"),
            missed: kept.str("missed").map(str::to_owned),
            again: kept.num("again").unwrap_or(0.0) as usize,
        })
    }

    /// The reset it names was over when it stopped: a time stale or wrong.
    fn passed(&self) -> bool {
        self.until.is_some_and(|until| until <= self.at)
    }
}

impl Armed {
    /// After this it goes by itself, in ms since 1970: a day after the
    /// reset, or after its limit lasted and a day from the press.
    fn late(&self, span: Option<f64>) -> f64 {
        let late = self.at + LATE;
        span.map_or(late, |span| late.min(self.since + span + LATE))
    }
}

impl Talk {
    /// The last item of `kind` in the conversation, by its id: a message
    /// that waits to be sent is not given to its agent yet (0.30).
    fn last_of(&self, kind: &str) -> Option<&str> {
        let waits = |item: Option<&J>| item.and_then(|i| i.str("state")) == Some("waiting");
        self.entries.iter().rev().find(|e| e.kind == kind && !waits(e.item.as_ref())).map(|e| e.id.as_str())
    }

    /// The agent's own id of the conversation it holds now, as read in the
    /// journal's head, which each change of it writes first: empty where it
    /// told none.
    fn conversation(&self) -> &str {
        self.head.str("session").unwrap_or_default()
    }

    /// Whether the turn its plan stopped is still the last thing that
    /// happened, in the same conversation: no message since, and no turn
    /// but a line the person ran with `!`, which the plan has no part in.
    fn still(&self, stopped: &Stopped) -> bool {
        self.conversation() == stopped.session && self.last_of("user") == stopped.user.as_deref() && self.ran_only_since(&stopped.turn)
    }

    /// Whether every turn after `turn` holds a line the person ran and
    /// nothing of the agent's: as Codex and Pi run a `!` line, in a turn of
    /// its own. One that ended holding nothing, or holds anything the model
    /// said or did, is a turn the model answered; one that runs and holds
    /// nothing yet is not known to be either.
    fn ran_only_since(&self, turn: &str) -> bool {
        let Some(&at) = self.ids.get(turn) else { return false };
        // The turn since, and whether a line of the person's is in it.
        let mut since: Option<(&str, bool)> = None;
        let known = |since: Option<(&str, bool)>| since.is_none_or(|(id, ran)| ran || self.running.as_deref() == Some(id));
        for entry in &self.entries[at + 1..] {
            let of = entry.turn.as_deref();
            if entry.kind == "turn" {
                if !known(since) {
                    return false;
                }
                since = Some((entry.id.as_str(), false));
            } else if of == Some(turn) {
                // Told late, of the turn its plan stopped.
            } else if entry.kind == "step" && self.item(&entry.id).is_some_and(|item| item.str("by") == Some("you")) {
                if let Some((_, ran)) = &mut since {
                    *ran = true;
                }
            } else if of.is_some() && of == since.map(|(id, _)| id) {
                return false;
            }
        }
        known(since)
    }

    /// The turn its plan stopped, while that is the last thing that
    /// happened.
    fn standing(&self) -> Option<&Stopped> {
        self.going.stopped.as_ref().filter(|stopped| self.still(stopped))
    }

    fn keep_stopped(&mut self, stopped: Option<Stopped>) {
        if self.going.stopped == stopped {
            return;
        }
        let kept = stopped.as_ref().map_or(J::Null, Stopped::kept);
        self.going.stopped = stopped;
        self.head.set("usedUp", kept.clone());
        self.journal.note(&[J::obj().with("usedUp", kept).text()], true);
    }

    fn arm(&mut self, armed: Option<Armed>) {
        self.going.asked = false;
        if self.going.armed == armed {
            return;
        }
        let kept = armed.as_ref().map_or(J::Null, |on| J::obj().with("at", on.at).with("since", on.since).with("profile", on.profile.as_str()));
        self.going.armed = armed;
        self.head.set("goOn", kept.clone());
        self.journal.note(&[J::obj().with("goOn", kept).text()], true);
    }

    /// What its journal's head kept of an earlier program's: the turn its
    /// plan stopped, and the arming, where this program runs in the
    /// profile that armed it.
    pub(super) fn going_kept(&mut self) {
        self.going.stopped = self.head.get("usedUp").and_then(Stopped::of);
        self.going.armed = self.head.get("goOn").and_then(|on| Some(Armed { at: on.num("at")?, since: on.num("since")?, profile: on.str("profile")?.to_owned() }));
        if self.going.armed.as_ref().is_some_and(|on| self.going.stopped.is_none() || on.profile != profile()) {
            self.arm(None);
        }
    }

    /// When it can be armed, for the reset as its agent told it; or why
    /// not.
    fn armable(&self) -> Result<f64, &'static str> {
        let stopped = self.standing().ok_or("Only a conversation its plan stopped goes on at the reset.")?;
        if !self.lined().is_empty() {
            return Err(WAITS);
        }
        if stopped.unread {
            return Err("Moonship could not read what was said in the Terminal: send a message to go on.");
        }
        if stopped.session.is_empty() {
            return Err("Moonship cannot tell which conversation this chat holds: send a message to go on.");
        }
        let until = stopped.until.ok_or("Its agent told no time its plan starts anew: send a message once it has.")?;
        if stopped.passed() {
            return Err(PASSED);
        }
        let now = js::now_ms();
        let armed = Armed { at: until, since: now, profile: String::new() };
        if until + LATE < now {
            return Err("Its plan started anew more than a day ago: send a message to go on.");
        }
        if until + AFTER > armed.late(stopped.span) {
            return Err("Its agent told a reset later than its limit lasts: send a message once its plan starts anew.");
        }
        Ok(until)
    }

    /// Armed for the reset as its agent told it, from now.
    fn arm_at(&mut self, at: f64) {
        let since = self.going.armed.as_ref().map_or_else(js::now_ms, |on| on.since);
        self.arm(Some(Armed { at, since, profile: profile() }));
    }

    /// With the setting on, a conversation its plan stopped goes on at the
    /// reset, once for each stop.
    fn offer_going(&mut self) {
        let Some(mut stopped) = self.going.stopped.clone() else { return };
        if stopped.offered || self.going.armed.is_some() || !self.going.fixed.unwrap_or_else(|| crate::settings::current().go_on) {
            return;
        }
        let Ok(at) = self.armable() else { return };
        stopped.offered = true;
        self.keep_stopped(Some(stopped));
        self.arm_at(at);
    }

    /// Its agent told of its limit: that the plan stops the turn that runs
    /// (`usedUp`, said once and not kept), or when the plan starts anew.
    pub(super) fn limit_told(&mut self) {
        if self.told.remove("usedUp").is_some() {
            self.going.stopping = self.running.clone();
        }
        let limit = self.told.get("limit").filter(|limit| **limit != J::Null);
        let (until, span) = (limit.and_then(|l| l.num("until")), limit.and_then(|l| l.num("span")));
        let name = limit.and_then(|l| l.str("name")).map(str::to_owned);
        let Some(mut stopped) = self.standing().cloned() else { return };
        // A limit taken back keeps the reset it told: the plan started anew.
        if stopped.again > 0 && until.is_none_or(|until| until <= js::now_ms()) {
            return;
        }
        if until.is_none() || (stopped.until == until && (span.is_none() || stopped.span == span)) {
            return;
        }
        stopped.until = until;
        stopped.again = 0;
        stopped.span = span.or(stopped.span);
        stopped.name = name.or(stopped.name);
        self.keep_stopped(Some(stopped));
        // Told a later reset, it goes on at that one.
        if self.going.armed.is_some() {
            match self.armable() {
                Ok(at) => self.arm_at(at),
                Err(_) => self.arm(None),
            }
        }
        self.offer_going();
    }

    /// The turn that runs ended `end`: one its plan stopped is kept.
    pub(super) fn going_ended(&mut self, turn: &str, end: &str) {
        let by_plan = self.going.stopping.take().is_some_and(|stopping| stopping == turn) && end == "failed";
        if !by_plan {
            return;
        }
        let limit = self.told.get("limit").filter(|limit| **limit != J::Null);
        let stopped = Stopped {
            turn: turn.to_owned(),
            at: js::now_ms(),
            session: self.conversation().to_owned(),
            user: self.last_of("user").map(str::to_owned),
            until: limit.and_then(|l| l.num("until")),
            span: limit.and_then(|l| l.num("span")),
            name: limit.and_then(|l| l.str("name")).map(str::to_owned),
            offered: false,
            unread: false,
            missed: None,
            again: 0,
        };
        self.arm(None);
        let until = self.tries_again(&stopped);
        if let Some((again, until)) = until {
            // It was to go on, by the setting or a press: so it still is.
            self.keep_stopped(Some(Stopped { until: Some(until), again, offered: true, ..stopped }));
            self.arm_at(until);
        } else {
            self.keep_stopped(Some(stopped));
            self.offer_going();
        }
        // Its fold says that its plan ran out: a field a reader of before
        // passes by, which sees it failed as it did.
        if let Some(mut item) = self.item(turn).filter(|item| item.str("by").is_none()) {
            item.set("by", "plan");
            self.put(item);
        }
    }

    /// Which try comes next, and when, where the turn that `stopped` is of was
    /// the chat's own going on and its agent told no reset still to come.
    fn tries_again(&self, stopped: &Stopped) -> Option<(usize, f64)> {
        let last = self.item(stopped.user.as_deref()?)?;
        let went = last.str("key")?.strip_prefix(WENT)?;
        let tried: usize = went.split_once('-').map_or(Some(0), |(_, again)| again.parse().ok())?;
        let later = stopped.until.is_some_and(|until| until > stopped.at);
        let after = AGAIN.get(tried).filter(|_| !later && !stopped.session.is_empty() && self.lined().is_empty())?;
        Some((tried + 1, stopped.at + after))
    }

    /// A person stopped it: it does not go on by itself after that, and
    /// the setting arms it no more for this stop.
    pub(super) fn going_stopped(&mut self) {
        if let Some(mut stopped) = self.going.stopped.clone() {
            stopped.offered = true;
            self.keep_stopped(Some(stopped));
        }
        self.arm(None);
    }

    /// What was said in its Terminal could not be read back: whether the
    /// turn its plan stopped is still the last thing there is not known, so
    /// it does not go on for that turn, and says so where it was to.
    pub fn going_unread(&mut self) {
        let Some(mut stopped) = self.going.stopped.clone() else { return };
        if self.going.armed.is_some() && stopped.missed.is_none() {
            stopped.missed = Some("terminal".into());
        }
        stopped.unread = true;
        stopped.offered = true;
        self.keep_stopped(Some(stopped));
        self.arm(None);
    }

    /// parity (0.29): which conversation its Terminal form held cannot be
    /// told: the one its plan stopped is not known to be this chat's, so it
    /// does not go on, and says so where it was to.
    pub fn going_untold(&mut self) {
        let Some(mut stopped) = self.going.stopped.clone() else { return };
        if self.going.armed.is_some() && stopped.missed.is_none() {
            stopped.missed = Some("conversation".into());
        }
        stopped.session.clear();
        stopped.offered = true;
        self.keep_stopped(Some(stopped));
        self.arm(None);
    }

    /// `{"do":"go-on","at":"reset"}` arms it for the reset its agent told;
    /// `"off"` takes that off.
    pub(super) fn go_on(&mut self, request: &J) -> Result<J, String> {
        match request.str("at").unwrap_or("reset") {
            "off" => {
                self.going_stopped();
                Ok(J::obj())
            }
            "reset" => {
                let until = self.armable()?;
                self.arm_at(until);
                Ok(J::obj().with("at", until))
            }
            other => Err(format!("Go on at the reset or off, not “{other}”.")),
        }
    }

    /// When it goes on, for the program's clock: never now for one that
    /// waits for its agent, but when that is over.
    pub(super) fn going_wake(&self) -> Option<Instant> {
        // A line the person runs ends first: its end wakes it.
        if self.running.is_some() {
            return None;
        }
        let armed = self.going.armed.as_ref()?;
        let due = armed.at + AFTER;
        let now = js::now_ms();
        let at = if now < due || !self.going.asked { due } else { armed.late(self.going.stopped.as_ref().and_then(|s| s.span)) };
        Some(Instant::now() + Duration::from_millis((at - now).max(0.0) as u64))
    }

    /// Whether it is to go on by itself at the reset.
    pub(super) fn goes_on_later(&self) -> bool {
        self.going.armed.is_some()
    }

    /// Sends "continue" once its time came, while its plan's stop is still
    /// the last thing that happened; else takes it off. While its agent
    /// cannot take a message yet, it waits as a message does, and asks
    /// once.
    pub fn go_on_if_due(&mut self, driver: &mut dyn Driver) {
        if self.going.stopped.as_ref().is_some_and(|stopped| !self.still(stopped)) {
            self.keep_stopped(None);
        }
        let Some(armed) = self.going.armed.clone() else { return };
        let now = js::now_ms();
        let span = self.going.stopped.as_ref().and_then(|s| s.span);
        // Which conversation it holds cannot be told: it does not go on,
        // and says so.
        if let Some(mut stopped) = self.going.stopped.clone().filter(|s| s.session.is_empty()) {
            stopped.missed = Some("conversation".into());
            stopped.offered = true;
            self.keep_stopped(Some(stopped));
            self.arm(None);
            return;
        }
        let unknown = self.going.stopped.as_ref().is_none_or(|s| s.unread || s.passed());
        if unknown || !self.lined().is_empty() || armed.profile != profile() || now > armed.late(span) {
            self.arm(None);
            return;
        }
        if now < armed.at + AFTER || self.running.is_some() {
            return;
        }
        if driver.blocked() || self.holds() {
            if !std::mem::replace(&mut self.going.asked, true) {
                driver.waiting();
            }
            return;
        }
        // Which conversation its agent has, as it says now: one a Terminal
        // shows may have changed since it last told.
        if !self.going.stopped.as_ref().is_some_and(|stopped| driver.serves(&stopped.session)) {
            self.keep_stopped(None);
            self.arm(None);
            return;
        }
        let (again, turn) = self.going.stopped.as_ref().map(|stopped| (stopped.again, stopped.turn.clone())).unzip();
        let again = again.filter(|again| *again > 0);
        self.arm(None);
        let key = format!("{WENT}{}{}", armed.at as u64, again.map(|again| format!("-{again}")).unwrap_or_default());
        let flows = turn.and_then(|turn| self.flows_left(&turn, driver));
        let words = flows.map_or_else(|| WORDS.to_owned(), |flows| format!("{WORDS}\n\n{flows}"));
        let request = J::obj().with("key", key.as_str()).with("text", words);
        if let Err(why) = self.send(&super::Who::reset(), &key, &request, driver) {
            self.stays_unsent(request.str("text").unwrap_or_default(), &why, Some(super::AT_RESET));
        }
    }

    /// The workflows of turn `turn`, which its plan stopped, whose sub-agents had
    /// its limit for an answer: Claude Code says of such a run that it completed,
    /// so that nobody would go on with it. As Orca says it to Claude
    /// (`structured-agent-session-usage-limit-workflows.ts`).
    pub(super) fn flows_left(&self, turn: &str, driver: &mut dyn Driver) -> Option<String> {
        if self.item(turn)?.str("by") != Some("plan") {
            return None;
        }
        let steps = self.entries.iter().filter(|entry| entry.kind == "step" && entry.turn.as_deref() == Some(turn)).filter_map(|entry| self.item(&entry.id));
        let runs: Vec<(String, String)> = steps.filter_map(|step| Some((step.get(AGENT)?.str(RUN)?.to_owned(), step.str("what").or(step.str("title")).unwrap_or("a workflow").to_owned()))).collect();
        if runs.is_empty() {
            return None;
        }
        let kept = driver.sub_agents()?.kept;
        let left: Vec<String> = runs.iter().filter_map(|(run, name)| flows::left(&kept, run).map(|(left, all)| format!("“{name}” (run {run}: {left} of its {all} sub-agents did not finish)"))).collect();
        (!left.is_empty()).then(|| {
            format!("The plan’s limit cut these workflows short, though they may say that they completed: {}. Take each up again with the Workflow tool, with its same script and resumeFromRunId set to that run: what was done is not done again.", left.join(", "))
        })
    }

    /// Tells clients that its plan stopped it, until when; that it goes on
    /// then, and that it can.
    pub(super) fn tell_going(&self, state: &mut J, can: &mut Vec<J>) {
        let Some(stopped) = self.standing() else { return };
        let mut used = stopped.until.map_or_else(J::obj, |until| J::obj().with("until", until));
        if stopped.passed() {
            used.set("passed", true);
        }
        if let Some(missed) = &stopped.missed {
            used.set("missed", missed.as_str());
        }
        state.set("usedUp", used);
        if self.armable().is_ok() {
            can.push(J::from("go-on"));
        }
        let going_at = self.going.armed.as_ref().map(|armed| armed.at);
        if let Some(at) = going_at {
            let going = J::obj().with("at", at);
            state.set("goOn", if stopped.again > 0 { going.with("try", stopped.again).with("tries", AGAIN.len()) } else { going });
        }
        // The one fact, of all that: that it waits for its plan, which way
        // and until when (0.29).
        let limit = crate::plan_stop::called(stopped.name.as_deref(), stopped.span);
        let stop = crate::plan_stop::PlanStop::made(state.get("usedUp"), going_at, limit);
        state.set("planStop", stop.json());
    }
}

/// The clock past the reset: every time kept moves back by as much, as if that
/// much time had gone by.
#[cfg(test)]
pub fn reset_came(talk: &mut Talk) {
    let Some(until) = talk.going.stopped.as_ref().and_then(|stopped| stopped.until) else { return };
    let back = until + AFTER + 1.0 - js::now_ms();
    if let Some(stopped) = talk.going.stopped.as_mut() {
        stopped.at -= back;
        stopped.until = Some(until - back);
    }
    if let Some(armed) = talk.going.armed.as_mut() {
        armed.at -= back;
        armed.since -= back;
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Event, Journal, Message, Who};
    use super::*;

    /// A driver that takes every message, and remembers its words.
    #[derive(Default)]
    struct Taker(Vec<String>);

    impl Driver for Taker {
        fn events(&mut self) -> Vec<Event> {
            Vec::new()
        }
        fn send(&mut self, message: &Message) -> Result<bool, String> {
            self.0.push(message.text.to_owned());
            Ok(false)
        }
        fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
            Ok(false)
        }
        fn stop(&mut self, _hard: bool) -> Result<(), String> {
            Ok(())
        }
        fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
            Ok(())
        }
        fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
            Ok(())
        }
        fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
            Ok(())
        }
        fn serves(&mut self, _session: &str) -> bool {
            true
        }
    }

    // An unwanted "continue" sets an agent to work on the person's files:
    // it goes once, and never over a message written meanwhile.
    #[test]
    fn it_goes_on_once_at_the_reset_and_not_after_somebody_wrote() {
        let (mut talk, dir) = kept("once");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        let until = later();
        stopped(&mut talk, &mut driver, "t1", until);
        assert!(talk.state().arr("can").iter().any(|c| c.as_str() == Some("go-on")));
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        assert_eq!(talk.state().get("goOn").and_then(|on| on.num("at")), Some(until));
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        talk.go_on_if_due(&mut driver);
        assert_eq!(driver.0, [WORDS], "it did not go on once");
        stopped(&mut talk, &mut driver, "t2", later());
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        talk.send(&person(), "mine", &J::obj().with("key", "mine").with("text", "Wait"), &mut driver).unwrap();
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        assert_eq!(driver.0, [WORDS, "Wait"], "it went on over a message written meanwhile");
        assert!(talk.state().get("goOn").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Its limit may hold a little longer than was told: it tries again after
    /// two, five and fifteen minutes, and then no more.
    #[test]
    fn a_limit_that_holds_on_is_tried_again_three_times() {
        let (mut talk, dir) = kept("again");
        talk.going.fixed = Some(true);
        let mut driver = Taker::default();
        stopped(&mut talk, &mut driver, "t0", later());
        for (n, minutes) in [(1, 2.0), (2, 5.0), (3, 15.0)] {
            let told = talk.state().get("goOn").unwrap().clone();
            assert_eq!(told.num("try"), (n > 1).then_some(f64::from(n) - 1.0));
            reset_came(&mut talk);
            talk.go_on_if_due(&mut driver);
            assert_eq!(driver.0.len(), n as usize);
            stopped(&mut talk, &mut driver, &format!("t{n}"), js::now_ms() - 60_000.0);
            let told = talk.state().get("goOn").unwrap().clone();
            assert_eq!((told.num("try"), told.num("tries")), (Some(f64::from(n)), Some(3.0)));
            let left = told.num("at").unwrap() - js::now_ms();
            assert!((left - minutes * 60_000.0).abs() < 5_000.0, "{left}");
        }
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        stopped(&mut talk, &mut driver, "t4", js::now_ms() - 60_000.0);
        assert!(talk.state().get("goOn").is_none() && talk.state().get("usedUp").unwrap().flag("passed"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A conversation of its own, kept in a folder of the test's.
    fn kept(name: &str) -> (Talk, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("ms-going-on-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // The agent's own id of the conversation, as it told it.
        let head = J::obj().with("agent", "test").with("session", "session-1");
        let journal = Journal::create(&dir.join("c.jsonl"), &head).unwrap();
        (Talk::with("0123456789abcdef0123456789abcdef", head, journal, Vec::new()), dir)
    }

    /// A turn its plan stopped, as a driver tells it: the limit with its
    /// reset `until`, then the turn failed for it.
    fn stopped(talk: &mut Talk, driver: &mut Taker, turn: &str, until: f64) {
        talk.apply(Event::Set(J::obj().with("id", turn).with("kind", "turn").with("began", js::now_ms())), driver);
        talk.apply(Event::State(J::obj().with("limit", J::obj().with("until", until))), driver);
        talk.apply(Event::State(J::obj().with("usedUp", true)), driver);
        talk.apply(Event::Ended("failed"), driver);
    }

    /// A reset a minute from now.
    fn later() -> f64 {
        js::now_ms() + 60_000.0
    }

    fn person() -> Who {
        Who { inside: false, by: "Ada's iPhone".into() }
    }

    // Claude Code tells a limit while a turn goes on with extra usage or
    // another model, and of calls it makes of its own between turns: a
    // turn that ends well is no conversation its plan stopped, and
    // "continue" would start work nobody asked for.
    #[test]
    fn a_limit_told_in_a_turn_that_ends_well_or_after_it_arms_nothing() {
        let (mut talk, dir) = kept("well");
        talk.going.fixed = Some(true);
        let mut driver = Taker::default();
        let limit = |until: f64| Event::State(J::obj().with("limit", J::obj().with("until", until)));
        talk.apply(Event::Set(J::obj().with("id", "t1").with("kind", "turn").with("began", js::now_ms())), &mut driver);
        talk.apply(limit(js::now_ms() - AFTER - 2.0), &mut driver);
        talk.apply(Event::Ended("done"), &mut driver);
        talk.apply(limit(js::now_ms() - AFTER - 1.0), &mut driver);
        talk.go_on_if_due(&mut driver);
        assert!(driver.0.is_empty(), "it went on after a turn that ended well");
        assert!(talk.state().get("goOn").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A plan that says it stopped a turn although the reset it names is
    // over tells a time that is stale or wrong: going on at once could go
    // round, stopped, "continue", stopped.
    #[test]
    fn a_reset_already_past_when_its_turn_stopped_arms_nothing() {
        let (mut talk, dir) = kept("passed");
        talk.going.fixed = Some(true);
        let mut driver = Taker::default();
        stopped(&mut talk, &mut driver, "t1", js::now_ms() - AFTER - 1.0);
        talk.go_on_if_due(&mut driver);
        assert!(driver.0.is_empty(), "it went on from a reset already past");
        assert!(talk.go_on(&J::obj().with("at", "reset")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // What was said in the Terminal could not be read back: whether the
    // stopped turn is still the last thing there is not known, and not
    // knowing does not send.
    #[test]
    fn a_terminal_not_read_back_takes_off_going_on() {
        let (mut talk, dir) = kept("unread");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        stopped(&mut talk, &mut driver, "t1", later());
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        talk.going_unread();
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        assert!(driver.0.is_empty(), "it went on without knowing what was said in the Terminal");
        assert_eq!(talk.state().get("usedUp").and_then(|used| used.str("missed")), Some("terminal"));
        assert!(talk.go_on(&J::obj().with("at", "reset")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // "/clear", "/new", a resume of another conversation or a copy in its
    // place: "continue" would go into a conversation its plan never
    // stopped, words nobody wrote there.
    #[test]
    fn a_conversation_begun_anew_takes_off_going_on() {
        let (mut talk, dir) = kept("anew");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        stopped(&mut talk, &mut driver, "t1", later());
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        assert!(talk.state().get("goOn").is_some());
        // As `/clear` goes: asked of the agent, which tells another id.
        talk.request(&person(), &J::obj().with("key", "c1").with("do", "clear"), &mut driver);
        talk.apply(Event::Session("session-2".into()), &mut driver);
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        assert!(driver.0.is_empty(), "it went on into another conversation");
        let state = talk.state();
        assert!(state.get("goOn").is_none() && state.get("usedUp").is_none(), "{}", state.text());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A line the person runs with `!` after the stop is no answer of the
    // model's: the plan is still used up, and the chat still goes on at
    // the reset. A turn the model answers ends the stop.
    #[test]
    fn a_line_the_person_ran_keeps_a_plans_stop() {
        let (mut talk, dir) = kept("ran");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        let turn = |id: &str| Event::Set(J::obj().with("id", id).with("kind", "turn").with("began", js::now_ms()));
        stopped(&mut talk, &mut driver, "t1", later());
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        // As Codex runs it: a turn of its own, the line in it by "you".
        talk.apply(turn("t2"), &mut driver);
        talk.apply(Event::Set(J::obj().with("id", "s2").with("kind", "step").with("turn", "t2").with("by", "you").with("what", "ls")), &mut driver);
        talk.go_on_if_due(&mut driver);
        assert!(talk.state().get("usedUp").is_some(), "the plan's stop went while the person's line ran");
        talk.apply(Event::Ended("done"), &mut driver);
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        assert_eq!(driver.0, [WORDS], "it did not go on after a line the person ran");
        stopped(&mut talk, &mut driver, "t3", later());
        talk.apply(turn("t4"), &mut driver);
        talk.apply(Event::Set(J::obj().with("id", "a4").with("kind", "text").with("turn", "t4").with("text", "Done.")), &mut driver);
        talk.apply(Event::Ended("done"), &mut driver);
        assert!(talk.state().get("usedUp").is_none(), "a turn the model answered left the plan's stop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A turn its plan stopped is no failure: what waits after it says so
    // in the plan's words, and goes once a later turn ended well (0.29); a
    // line the person ran is no sign of the plan.
    #[test]
    fn what_waits_after_a_plans_stop_says_so_and_goes_once_a_turn_ends_well() {
        let (mut talk, dir) = kept("waits");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        let turn = |id: &str| Event::Set(J::obj().with("id", id).with("kind", "turn").with("began", js::now_ms()));
        stopped(&mut talk, &mut driver, "t1", later());
        let part = Who { inside: true, by: "Pull requests".into() };
        talk.send(&part, "give-1", &crate::chat::giving("give-1", "The checks failed."), &mut driver).unwrap();
        assert_eq!(talk.state().str("held"), Some(WAITS));
        assert!(crate::plan_stop::PlanStop::of_state(&talk.state()).is_some(), "a message that waits took the plan's stop off its row");
        talk.apply(turn("t2"), &mut driver);
        talk.apply(Event::Set(J::obj().with("id", "s2").with("kind", "step").with("turn", "t2").with("by", "you").with("what", "ls")), &mut driver);
        talk.apply(Event::Ended("done"), &mut driver);
        assert_eq!(talk.state().str("held"), Some(WAITS));
        assert!(driver.0.is_empty(), "{:?}", driver.0);
        talk.send(&person(), "mine", &J::obj().with("key", "mine").with("text", "Go on"), &mut driver).unwrap();
        talk.apply(turn("t3"), &mut driver);
        talk.apply(Event::Ended("done"), &mut driver);
        assert_eq!(driver.0, ["Go on", "The checks failed."]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A Stop is a person saying no more for now: nothing goes on after it.
    #[test]
    fn a_stop_takes_off_going_on() {
        let (mut talk, dir) = kept("stop");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        stopped(&mut talk, &mut driver, "t1", later());
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        assert!(talk.state().get("goOn").is_some());
        talk.request(&person(), &J::obj().with("key", "s1").with("do", "stop"), &mut driver);
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        assert!(driver.0.is_empty(), "it went on after a Stop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A message taken back and another written leaves as many as before:
    // somebody wrote all the same. Its stopped turn stays the last, and the
    // new one waits for nothing: only whose message is last tells it.
    #[test]
    fn a_message_taken_back_and_another_written_takes_off_going_on() {
        let (mut talk, dir) = kept("back");
        talk.going.fixed = Some(false);
        let mut driver = Taker::default();
        talk.request(&person(), &J::obj().with("key", "u1").with("do", "send").with("text", "Tidy the tests"), &mut driver);
        let first = talk.entries.iter().find(|e| e.kind == "user").map(|e| e.id.clone()).unwrap();
        stopped(&mut talk, &mut driver, "t1", later());
        talk.go_on(&J::obj().with("at", "reset")).unwrap();
        assert!(talk.state().get("goOn").is_some());
        talk.apply(Event::Gone(vec![first]), &mut driver);
        talk.request(&person(), &J::obj().with("key", "u2").with("do", "send").with("text", "Only the first file"), &mut driver);
        assert!(talk.queue().is_empty() && talk.last_of("turn") == Some("t1"));
        reset_came(&mut talk);
        talk.go_on_if_due(&mut driver);
        assert_eq!(driver.0, ["Tidy the tests", "Only the first file"], "it went on over a message written after one taken back");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
