//! A plan's stop: a conversation whose turn its agent's plan stopped waits
//! for that plan, and is no failure. One fact, made where the conversation
//! is held (`chat/talk/going_on.rs`, of what its agent told) and told the
//! same everywhere, in the words kept here alone: the line over the chat's
//! field, the fold of its turn, its row in the list, the bell and the
//! banners.
//!
//! It travels three ways, each a field a reader of before passes by: in
//! the chat's lines as `planStop`; in the Status the chat's program reports
//! to its Terminal, as the `plan` of OSC 7501 beside the `error` a reader of
//! before shows as it always did; and in the Sidebar answer (0.29), each
//! Terminal's with its number.

use crate::chat::js::J;
use crate::wire::{Reader, Writer};

/// Which way it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    /// It goes on by itself at the reset: "continue" goes then, once,
    /// unless somebody writes first.
    GoesOn,
    /// Its plan is used up until the reset, and nothing is set to go on
    /// then: Go On could set it, where its agent told when.
    UsedUp,
    /// The reset passed and nothing went on: a message goes on. Never
    /// told: one used up is this once its reset passed.
    Anew,
    /// The reset its agent named had passed already when the turn stopped:
    /// a time stale or wrong, so a message goes on.
    Passed,
    /// It will not go on at the reset, for what Moonship cannot know.
    WillNot(Missed),
}

/// What Moonship cannot know, that keeps a conversation from going on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missed {
    /// What was said in its Terminal could not be read back.
    Terminal,
    /// Which conversation the chat holds cannot be told.
    Conversation,
}

impl Case {
    const ALL: [Case; 6] = [Case::GoesOn, Case::UsedUp, Case::Anew, Case::Passed, Case::WillNot(Missed::Terminal), Case::WillNot(Missed::Conversation)];

    /// As every field tells it.
    pub fn word(self) -> &'static str {
        match self {
            Case::GoesOn => "goes-on",
            Case::UsedUp => "used-up",
            Case::Anew => "anew",
            Case::Passed => "passed",
            Case::WillNot(Missed::Terminal) => "will-not-terminal",
            Case::WillNot(Missed::Conversation) => "will-not-conversation",
        }
    }

    pub fn named(word: &str) -> Option<Case> {
        Case::ALL.into_iter().find(|case| case.word() == word)
    }
}

/// That a conversation waits for its plan, until when, and which way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStop {
    pub case: Case,
    /// When its plan starts anew, in seconds since 1970 by the clock of
    /// the computer it runs on, where its agent told it; of one that goes
    /// on by itself, when it goes on.
    pub until: Option<u64>,
    /// What its limit is called: "5-hour limit", "weekly limit", "usage
    /// limit".
    pub limit: String,
}

/// The longest name of a limit kept, in bytes.
const NAME: usize = 48;

/// What a limit is called: as its agent named it, else by how long it
/// lasts, in ms.
pub fn called(name: Option<&str>, span: Option<f64>) -> String {
    if let Some(name) = name.map(str::trim).filter(|name| !name.is_empty() && !name.contains(char::is_control)) {
        let mut end = name.len().min(NAME);
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        return name[..end].to_owned();
    }
    let hours = span.filter(|span| span.is_finite()).map_or(0, |span| (span / 3_600_000.0).round() as i64);
    match hours {
        5 => "5-hour limit",
        168 => "weekly limit",
        672..=744 => "monthly limit",
        _ => "usage limit",
    }
    .to_owned()
}

/// Seconds since 1970 of a time a chat tells in ms: none where it is no
/// time.
fn seconds(ms: f64) -> Option<u64> {
    (ms.is_finite() && ms > 0.0).then(|| (ms / 1000.0) as u64)
}

impl PlanStop {
    /// Made of what a chat tells: that its plan stopped it (`usedUp`, with
    /// `until`, `passed` and `missed`), when it goes on by itself (`goOn`'s
    /// `at`), in ms, and what its limit is called. The one place each way
    /// is told apart.
    pub fn made(used: Option<&J>, going_at: Option<f64>, limit: String) -> PlanStop {
        let until = used.and_then(|used| used.num("until")).and_then(seconds);
        let going_at = going_at.and_then(seconds);
        let case = match (used.and_then(|used| used.str("missed")), used.is_some_and(|used| used.flag("passed")), going_at) {
            (Some("terminal"), ..) => Case::WillNot(Missed::Terminal),
            (Some(_), ..) => Case::WillNot(Missed::Conversation),
            (None, true, _) => Case::Passed,
            (None, false, Some(_)) => Case::GoesOn,
            (None, false, None) => Case::UsedUp,
        };
        let until = if case == Case::GoesOn { going_at } else { until.or(going_at) };
        PlanStop { case, until, limit }
    }

    /// As a chat's state holds it: its own field, or, of a chat's program
    /// of before 0.29, made of what it told.
    pub fn of_state(state: &J) -> Option<PlanStop> {
        if let Some(told) = state.get("planStop").filter(|told| **told != J::Null) {
            return PlanStop::from_json(told);
        }
        let used = state.get("usedUp").filter(|used| **used != J::Null);
        let going_at = state.get("goOn").and_then(|on| on.num("at"));
        (used.is_some() || going_at.is_some()).then(|| PlanStop::made(used, going_at, called(None, None)))
    }

    /// In the chat's lines: `{"case":"goes-on","until":1797003600000,
    /// "limit":"5-hour limit"}`, the time in ms as the rest of them.
    pub fn json(&self) -> J {
        let mut told = J::obj().with("case", self.case.word());
        if let Some(until) = self.until {
            told.set("until", until as f64 * 1000.0);
        }
        told.with("limit", self.limit.as_str())
    }

    pub fn from_json(told: &J) -> Option<PlanStop> {
        Some(PlanStop { case: Case::named(told.str("case")?)?, until: told.num("until").and_then(seconds), limit: called(told.str("limit"), None) })
    }

    /// As the value of OSC 7501's `plan`: `goes-on,1797003600,` and the
    /// limit's name in base64, each part empty where there is none.
    pub fn osc(&self) -> String {
        let until = self.until.map(|until| until.to_string()).unwrap_or_default();
        format!("{},{until},{}", self.case.word(), crate::resume::encoded(self.limit.as_bytes()))
    }

    pub fn from_osc(value: &str) -> Option<PlanStop> {
        let mut parts = value.split(',');
        let case = Case::named(parts.next()?)?;
        let until = match parts.next().unwrap_or_default() {
            "" => None,
            digits => Some(digits.parse().ok().filter(|&until| until > 0)?),
        };
        let name = crate::resume::base64(parts.next().unwrap_or_default().as_bytes()).and_then(|name| String::from_utf8(name).ok());
        Some(PlanStop { case, until, limit: called(name.as_deref(), None) })
    }

    /// In the Sidebar answer: its case's word, the time (0 for none) and
    /// the limit's name.
    pub fn write(&self, w: &mut Writer) {
        w.str(self.case.word()).u64(self.until.unwrap_or(0)).str(&self.limit);
    }

    /// One of a Sidebar answer, if its case is one this version knows.
    /// What it holds is read whole either way, so that what follows reads.
    pub fn read(r: &mut Reader) -> Option<Option<PlanStop>> {
        let (case, until, limit) = (r.str()?, r.u64()?, r.str()?);
        Some(Case::named(&case).map(|case| PlanStop { case, until: (until > 0).then_some(until), limit: called(Some(&limit), None) }))
    }

    /// Its time by another clock: the one that said `theirs` says `ours`.
    pub fn by_clock(mut self, theirs: u64, ours: u64) -> PlanStop {
        self.until = self.until.map(|until| (until as i128 + ours as i128 - theirs as i128).clamp(1, u64::MAX as i128) as u64);
        self
    }

    /// Its way at `now`: one used up started anew once its reset passed.
    pub fn case_at(&self, now: u64) -> Case {
        match (self.case, self.until) {
            (Case::UsedUp, Some(until)) if until <= now => Case::Anew,
            (case, _) => case,
        }
    }

    /// Whether it needs the person at `now`: where nothing goes on without
    /// them. One that goes on by itself, or whose plan is used up until a
    /// time told, waits for its plan.
    pub fn needs_you(&self, now: u64) -> bool {
        match self.case_at(now) {
            Case::GoesOn => false,
            Case::UsedUp => self.until.is_none(),
            Case::Anew | Case::Passed | Case::WillNot(_) => true,
        }
    }

    /// Since when it needs the person, where it does: from its reset where
    /// that passed, which a Core started later knows too; otherwise from
    /// when it was told, which its Status says (0).
    pub fn needs_from(&self, now: u64) -> Option<u64> {
        self.needs_you(now).then(|| self.until.filter(|until| *until <= now).unwrap_or(0))
    }

    /// The short words, where there is little room: a row's second line,
    /// a notification's, the chat's line in a narrow column. `clock` says a
    /// time in seconds since 1970 as the person reads it.
    pub fn line(&self, now: u64, clock: &dyn Fn(u64) -> String) -> String {
        match (self.case_at(now), self.until) {
            (Case::GoesOn, Some(at)) => format!("Goes on at {}", clock(at)),
            (Case::GoesOn, None) => "Goes on at the reset".into(),
            (Case::UsedUp, Some(until)) => format!("Plan used up until {}", clock(until)),
            (Case::UsedUp, None) => "Plan used up".into(),
            (Case::Anew, Some(until)) => format!("Plan started anew at {}", clock(until)),
            (Case::Anew, None) => "Plan started anew".into(),
            (Case::Passed, _) => "Its reset time passed".into(),
            (Case::WillNot(_), Some(until)) if until <= now => format!("Did not go on at {}", clock(until)),
            (Case::WillNot(_), Some(until)) => format!("Will not go on at {}", clock(until)),
            (Case::WillNot(_), None) => "Will not go on at the reset".into(),
        }
    }

    /// The long words, over a chat's field: `whose` plan it is, "Work's" or
    /// "Its", and which of its limits, where that is known.
    pub fn long(&self, now: u64, whose: &str, clock: &dyn Fn(u64) -> String) -> String {
        let limit = if self.limit == "usage limit" { "plan" } else { &self.limit };
        match (self.case_at(now), self.until) {
            (Case::WillNot(missed), until) => {
                let then = match until {
                    Some(until) if until <= now => "Did not go on at the reset".to_owned(),
                    Some(until) => format!("Will not go on at {}", clock(until)),
                    None => "Will not go on at the reset".to_owned(),
                };
                let why = match missed {
                    Missed::Terminal => "Moonship could not read the Terminal",
                    Missed::Conversation => "Moonship could not tell which conversation the chat holds",
                };
                format!("{then}: {why}.")
            }
            (Case::Passed, _) => format!("{whose} plan stopped this turn. The reset time it gave has passed: send a message to go on."),
            (Case::GoesOn, Some(at)) => format!("Goes on at {} unless you write first.", clock(at)),
            (Case::Anew, Some(until)) => format!("{whose} {limit} started anew at {}.", clock(until)),
            (Case::UsedUp, Some(until)) => format!("{whose} {limit} is used up until {}.", clock(until)),
            (Case::GoesOn | Case::Anew | Case::UsedUp, None) => format!("{whose} {limit} is used up."),
        }
    }

    /// What a notification of it is called: "Claude Code reached its
    /// 5-hour limit".
    pub fn title(&self, agent: &str) -> String {
        format!("{agent} reached its {}", self.limit)
    }
}

/// What the fold of a turn its plan stopped says: for how long it worked,
/// where that can be told.
pub fn fold(took: Option<String>) -> String {
    took.map_or_else(|| "Plan ran out".to_owned(), |took| format!("Plan ran out after {took}"))
}

/// A time as the person reads it on this computer, by its clock then.
pub fn clock(now: u64) -> impl Fn(u64) -> String {
    move |at| crate::usage::when(at, now, crate::sys::utc_offset(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Read from the C library's own record of the time zone: one laid out
    // wrong would say every time wrong.
    #[test]
    fn the_clocks_offset_is_the_one_date_says() {
        assert_eq!(crate::sys::utc_offset(crate::core::seconds()), crate::usage::offset());
    }

    fn at(at: u64) -> String {
        format!("{:02}:{:02}", at / 3600 % 24, at / 60 % 60)
    }

    // The same fact must read the same wherever it went: a case or a time
    // lost on the way shows a row that goes on by itself as one that needs
    // the person, or the other way round.
    #[test]
    fn a_plans_stop_reads_back_the_same_from_each_way_it_travels() {
        let used = J::obj().with("until", 34_200_000.0);
        let all = [
            PlanStop::made(Some(&used), Some(34_200_000.0), called(Some("5-hour limit"), None)),
            PlanStop::made(Some(&used), None, called(None, Some(7.0 * 86_400_000.0))),
            PlanStop::made(Some(&J::obj()), None, called(None, None)),
            PlanStop::made(Some(&used.clone().with("passed", true)), None, called(Some("weekly Opus limit"), None)),
            PlanStop::made(Some(&used.clone().with("missed", "terminal")), None, called(None, Some(18_000_000.0))),
            PlanStop::made(Some(&J::obj().with("missed", "conversation")), None, called(None, None)),
        ];
        let cases: Vec<Case> = all.iter().map(|stop| stop.case).collect();
        assert_eq!(cases, [Case::GoesOn, Case::UsedUp, Case::UsedUp, Case::Passed, Case::WillNot(Missed::Terminal), Case::WillNot(Missed::Conversation)]);
        assert_eq!((all[1].limit.as_str(), all[4].limit.as_str(), all[2].limit.as_str()), ("weekly limit", "5-hour limit", "usage limit"));
        for stop in &all {
            assert_eq!(PlanStop::from_json(&stop.json()).as_ref(), Some(stop));
            assert_eq!(PlanStop::from_osc(&stop.osc()).as_ref(), Some(stop));
            let mut w = Writer::default();
            stop.write(w.tag(1));
            let bytes = w.finish();
            assert_eq!(PlanStop::read(&mut Reader(&bytes[5..])), Some(Some(stop.clone())));
            // What OSC 7501 lets a value hold.
            assert!(stop.osc().bytes().all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b)), "{}", stop.osc());
        }
        // A case of a later version is read past, and leaves what follows.
        let mut w = Writer::default();
        w.tag(1).str("sleeps").u64(9).str("x").u32(7);
        let bytes = w.finish();
        let mut r = Reader(&bytes[5..]);
        assert_eq!((PlanStop::read(&mut r), r.u32()), (Some(None), Some(7)));
        assert_eq!(PlanStop::from_osc("sleeps,9,"), None);
        // A chat's program of before 0.29 tells only what it made it of.
        let state = J::obj().with("usedUp", used.clone()).with("goOn", J::obj().with("at", 34_200_000.0));
        assert_eq!(PlanStop::of_state(&state).map(|stop| stop.case), Some(Case::GoesOn));
        assert_eq!(PlanStop::of_state(&J::obj()), None);
    }

    // Whether it needs the person decides whether a row counts among those
    // that wait for them and whether a notification needs them: one set to
    // go on by itself must never be.
    #[test]
    fn each_way_says_its_words_and_only_those_nothing_goes_on_without_need_the_person() {
        let stop = |case: Case, until: Option<u64>| PlanStop { case, until, limit: "5-hour limit".into() };
        let now = 30_000;
        let (later, before) = (34_200, 27_000);
        let said = |stop: PlanStop| (stop.line(now, &at), stop.needs_you(now));
        assert_eq!(said(stop(Case::GoesOn, Some(later))), ("Goes on at 09:30".into(), false));
        assert_eq!(said(stop(Case::UsedUp, Some(later))), ("Plan used up until 09:30".into(), false));
        assert_eq!(said(stop(Case::UsedUp, Some(before))), ("Plan started anew at 07:30".into(), true));
        assert_eq!(said(stop(Case::UsedUp, None)), ("Plan used up".into(), true));
        assert_eq!(said(stop(Case::Passed, Some(before))), ("Its reset time passed".into(), true));
        assert_eq!(said(stop(Case::WillNot(Missed::Terminal), Some(later))), ("Will not go on at 09:30".into(), true));
        assert_eq!(said(stop(Case::WillNot(Missed::Conversation), Some(before))), ("Did not go on at 07:30".into(), true));
        assert_eq!(stop(Case::GoesOn, Some(later)).long(now, "Work's", &at), "Goes on at 09:30 unless you write first.");
        assert_eq!(stop(Case::UsedUp, Some(before)).long(now, "Work's", &at), "Work's 5-hour limit started anew at 07:30.");
        assert_eq!(stop(Case::UsedUp, Some(later)).long(now, "Work's", &at), "Work's 5-hour limit is used up until 09:30.");
        // Which one it is was not told.
        assert_eq!(PlanStop { limit: called(None, None), ..stop(Case::UsedUp, None) }.long(now, "Its", &at), "Its plan is used up.");
        assert_eq!(stop(Case::GoesOn, None).title("Claude Code"), "Claude Code reached its 5-hour limit");
        assert_eq!((fold(Some("5 m 12 s".into())), fold(None)), ("Plan ran out after 5 m 12 s".to_owned(), "Plan ran out".to_owned()));
        // Told by a computer whose clock is an hour ahead.
        assert_eq!(stop(Case::UsedUp, Some(later)).by_clock(now + 3600, now).until, Some(later - 3600));
    }
}
