//! What a client asks of a Pi that goes on in its Terminal, beside a message:
//! back to before one and that undone, a new conversation, a summary, its
//! model and how hard it thinks, and the extension that some of it needs. One
//! at a time, each over with one answer, while Pi is quiet: through the
//! extension where it is there, else typed into Pi's prompt alone, where Pi
//! has a command for it that holds for this conversation only.

use super::extension::{begun_before, kept_out};
use super::*;
use crate::chat::drive::alone::{Alone, Errand, Next, Stands, Went, unmet};
use crate::chat::drive::open::Offer;
use std::cell::Cell;
use vt::Screen;

/// How long a choice, or the beginning of a summary, may take.
const CHOICE: Duration = Duration::from_secs(5);
/// How long another conversation may, a little less than whoever asked waits.
const SHOWN: Duration = Duration::from_secs(9);
/// How long Pi may take to load its extensions anew.
const LOADS: Duration = Duration::from_secs(12);
/// How much earlier than that the extension does it no more: it is told in
/// time that it did not.
const EARLIER: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq)]
enum What {
    /// Back to before the message of this row of Pi's file.
    Back(String),
    Undo,
    New,
    Model(String),
    Effort(String),
    /// With what the summary is to keep.
    Compact(String),
    /// The extension put where Pi loads it, and loaded.
    SetUp,
}

impl What {
    /// Why it was not done, where nobody can say more.
    fn not(&self) -> Refusal {
        match self {
            What::Back(_) => open::not_back(NAME),
            What::Undo => open::not_undone(NAME),
            What::New | What::Compact(_) => open::in_the_terminal(),
            What::Model(_) | What::Effort(_) => open::choose_there(),
            What::SetUp => kept_out(),
        }
    }

    /// Why it waits for an answer to end.
    fn works(&self) -> Refusal {
        match self {
            What::Compact(_) => "Compact once it is quiet.".into(),
            _ => open::works(),
        }
    }

    /// The option it is of, by its id, and the value: none for what is none.
    fn option(&self) -> Option<(&'static str, &str)> {
        match self {
            What::Model(value) => Some(("model", value)),
            What::Effort(level) => Some(("effort", level)),
            _ => None,
        }
    }

    fn most(&self) -> Duration {
        match self {
            What::Back(_) | What::Undo | What::New => SHOWN,
            What::Model(_) | What::Effort(_) | What::Compact(_) => CHOICE,
            What::SetUp => LOADS,
        }
    }
}

/// How far it is.
#[derive(Debug)]
enum At {
    /// A message half typed goes first.
    Waits,
    /// Asked of the extension, which answers with this number.
    Asked(u64),
    /// On its way into Pi's prompt, or something the extension does with
    /// nobody's keys in between.
    Alone(Alone),
    /// Typed: Pi's own sign of it is looked for.
    Typed,
}

#[derive(Debug)]
pub(super) struct Wish {
    /// The request it answers; none where another conversation is to be shown
    /// (`Driver::open`).
    key: Option<String>,
    what: What,
    at: At,
    until: Instant,
    /// The conversation Pi showed as it was asked for, how many summaries that
    /// had, and the Status report of then.
    from: String,
    summaries: u32,
    reports: u64,
}

/// A command for Pi's prompt, typed and sent in one write once the prompt is
/// in front with nothing in it. Where Pi changes more than itself with it, a
/// person's keys wait until it did (`holds`).
#[derive(Debug)]
struct Command {
    words: String,
    holds: bool,
    typed: bool,
}

/// What Pi's prompt holds; that it works is told by its Status.
fn stands(screen: &Screen) -> Stands {
    match editor(screen).filter(|_| screen.modes().bracketed_paste) {
        None => Stands::Other,
        Some(words) if words.trim().is_empty() => Stands::Empty,
        Some(_) => Stands::Words,
    }
}

impl Errand for Command {
    fn next(&mut self, screen: &Screen) -> Next {
        if self.typed {
            return if self.holds { Next::Wait } else { Next::Done };
        }
        if let Some(why) = stands(screen).refusal() {
            return Next::Later(why);
        }
        self.typed = true;
        let mut keys = screen.modes().paste(&closed(&self.words));
        keys.push(b'\r');
        Next::Type(keys)
    }
}

/// The extension does it while nobody's keys go in: a message sent there at
/// the same moment would go to the conversation Pi leaves.
#[derive(Debug, Default)]
struct Shut(bool);

impl Errand for Shut {
    fn next(&mut self, _screen: &Screen) -> Next {
        if std::mem::replace(&mut self.0, true) { Next::Wait } else { Next::Act }
    }
}

/// A new conversation typed there: the Core knows it with its first message.
fn began_there() -> Refusal {
    Refusal::offering("A new conversation began in the Terminal.", Offer::Terminal)
}

/// The extension is put there, and Pi did not take the command to load it.
fn load_it() -> Refusal {
    Refusal::offering("Moonship's extension is there now. Type /reload in Pi once it is quiet.", Offer::Terminal)
}

/// Why the extension did not do `what`, by its words of it.
fn refused(what: &What, why: &str) -> Refusal {
    match (what, why) {
        (what, "working") => what.works(),
        (What::Undo, "not there") => open::TOO_LATE.into(),
        (What::Compact(_), why) if !matches!(why, "late" | "unknown") => Refusal::new(uncompacted(why)),
        (what, _) => what.not(),
    }
}

impl Follow {
    /// Whether Pi can be asked to show `what` now, as far as is known at once:
    /// said before any file is taken back.
    pub(super) fn may_wish(&mut self, what: &Open) -> Result<(), Refusal> {
        if self.extension.awaited(Instant::now()) {
            self.await_extension();
        }
        match self.told.status.as_str() {
            "working" => return Err(open::works()),
            "blocked" => return Err(open::asks()),
            _ if !self.out.is_empty() || !self.wishes.is_empty() => return Err(open::works()),
            _ => {}
        }
        if *what != Open::New
            && let Some(refusal) = self.without(Instant::now())
        {
            return Err(refusal);
        }
        match what {
            Open::Before { message, .. } if self.row_of(message).is_none() => return Err(open::not_back(NAME)),
            Open::Again { .. } if self.went_back() != Some(true) => return Err(open::TOO_LATE.into()),
            _ => {}
        }
        self.in_front()
    }

    /// Whether Pi has its Terminal in front: stopped in its shell, or behind
    /// another program, it does nothing it is asked.
    fn in_front(&mut self) -> Result<(), Refusal> {
        let pid = self.told.pid;
        match self.watch.front(|told| told.pid == pid) {
            Wrote::Yes | Wrote::Older => Ok(()),
            other => Err(unmet(other)),
        }
    }

    pub(super) fn wish_open(&mut self, what: &Open) -> Result<(), Refusal> {
        let what = match what {
            Open::Before { message, .. } => What::Back(self.row_of(message).ok_or_else(|| open::not_back(NAME))?),
            Open::Again { .. } => What::Undo,
            Open::New => What::New,
        };
        self.ask(None, what);
        Ok(())
    }

    /// The row of Pi's file that `message` of the chat's is.
    fn row_of(&self, message: &J) -> Option<String> {
        let id = message.str("id").filter(|id| self.known.contains_key(*id))?;
        let named = self.sent.iter().find(|(_, sent)| sent.id == id).map_or(id, |(named, _)| named.as_str());
        named.strip_prefix("u-").map(str::to_owned)
    }

    /// A choice, a summary, or the extension: answered later by `key`, what
    /// cannot be done now at once.
    pub(super) fn asked_for(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        let value = || request.str("value").filter(|value| !value.is_empty()).map(str::to_owned).ok_or("Choose one of the choices.");
        let what = match (what, request.str("id")) {
            ("compact", _) => What::Compact(squash(request.str("words").unwrap_or_default())),
            ("set-up", _) => What::SetUp,
            (_, Some("model")) => What::Model(value()?),
            (_, Some("effort")) => What::Effort(value()?),
            _ => return Err("It has no such option.".into()),
        };
        let holds = match &what {
            What::Model(value) => self.model().as_ref() == Some(value),
            What::Effort(value) => self.effort() == Some(value),
            What::SetUp => self.extension.line.here(),
            _ => false,
        };
        if holds && self.wishes.is_empty() {
            return Ok(Some(J::obj()));
        }
        let refusal = match self.told.status.as_str() {
            _ if what == What::SetUp => None,
            "working" => Some(what.works()),
            "blocked" => Some(open::asks()),
            _ => self.in_front().err(),
        };
        match refusal {
            Some(refusal) => self.events.push(Event::Answer(key.to_owned(), Err(refusal))),
            None => {
                self.ask(Some(key.to_owned()), what);
                self.tell_state();
            }
        }
        Ok(None)
    }

    /// The value of option `id` that is on its way into Pi, the last where
    /// more are.
    pub(super) fn comes(&self, id: &str) -> Option<&str> {
        self.wishes.iter().rev().filter_map(|wish| wish.what.option()).find(|(of, _)| *of == id).map(|(_, value)| value)
    }

    fn ask(&mut self, key: Option<String>, what: What) {
        let until = Instant::now() + what.most();
        self.wishes.push_back(Wish { key, what, at: At::Waits, until, from: self.told.session.clone(), summaries: self.said.summaries, reports: self.told.reports });
    }

    /// When the first of them has its next turn.
    pub(super) fn wish_wake(&self) -> Option<Instant> {
        self.wishes.front().map(|wish| match &wish.at {
            At::Waits | At::Typed => Instant::now() + STEP,
            At::Alone(alone) => alone.wake().min(wish.until),
            At::Asked(_) => wish.until,
        })
    }

    /// The first of them, a step on.
    pub(super) fn wish(&mut self, now: Instant) {
        let Some(mut wish) = self.wishes.pop_front() else { return };
        if !matches!(wish.at, At::Waits) {
            self.grow();
            if self.has(&wish) {
                return self.done(wish, Ok(J::obj()));
            }
            if let Some(why) = self.has_not(&wish) {
                return self.done(wish, Err(why));
            }
        }
        if now >= wish.until {
            let why = wish.what.not();
            return self.done(wish, Err(why));
        }
        match &mut wish.at {
            At::Waits => {
                let goes_first = self.out.front().is_some_and(|out| !matches!(out.step, Step::Waits | Step::Begins));
                if !goes_first && !(self.extension.awaited(now) && self.without(now).is_none()) {
                    match self.begins(&wish.what, wish.until, now) {
                        Ok(at) => wish.at = at,
                        Err(why) => return self.done(wish, Err(why)),
                    }
                }
            }
            At::Alone(alone) => {
                let (pid, works) = (self.told.pid, Cell::new(false));
                let there = |told: &Told| {
                    works.set(told.pid == pid && matches!(told.status.as_str(), "working" | "blocked"));
                    told.pid == pid && !works.get()
                };
                match alone.tick(&mut self.watch, there, now) {
                    Went::On => {}
                    // Nobody's keys go in now. Its next hello is the sign.
                    Went::Now if self.extension.line.ask(J::obj().with("do", "new"), wish.until.saturating_duration_since(now + EARLIER)).is_some() => {}
                    Went::Now => return self.done(wish, Err(open::in_the_terminal())),
                    // The keys go on. What was asked for may still come.
                    Went::Done | Went::Unsigned => wish.at = At::Typed,
                    Went::Not(_) if wish.what == What::SetUp => return self.done(wish, Err(load_it())),
                    Went::Not(_) if works.get() => {
                        let why = wish.what.works();
                        return self.done(wish, Err(why));
                    }
                    Went::Not(why) => return self.done(wish, Err(why)),
                }
            }
            At::Typed => {
                // The Core tells the rest: a summary under way, none known.
                let soon = now + STEP * 2;
                if matches!(wish.what, What::New | What::Compact(_)) && self.watch.wake() > soon {
                    self.watch.again(soon);
                }
            }
            At::Asked(_) => {}
        }
        self.wishes.push_front(wish);
    }

    /// Asks the extension for `what`, or begins to type it.
    fn begins(&mut self, what: &What, until: Instant, now: Instant) -> Result<At, Refusal> {
        let alone = |errand: Box<dyn Errand>| At::Alone(Alone::new(errand, now));
        let typed = |words: String, holds: bool| Ok(alone(Box::new(Command { words, holds, typed: false })));
        if *what == What::SetUp {
            let path = self.extension_path().ok_or("There is no folder to put Moonship's extension in.")?;
            crate::agents::put_extension(&path).map_err(|why| Refusal::new(format!("Moonship {why}.")))?;
            self.look_again();
            return if self.works() { Err(load_it()) } else { typed("/reload".into(), true) };
        }
        if self.extension.line.here() {
            let ask = match what {
                What::Back(row) => J::obj().with("do", "back").with("message", row.as_str()),
                What::Undo => J::obj().with("do", "undo"),
                What::Model(value) => {
                    let (provider, model) = value.split_once('/').ok_or("Choose one of the choices.")?;
                    J::obj().with("do", "model").with("provider", provider).with("model", model)
                }
                What::Effort(level) => J::obj().with("do", "thinking").with("level", level.as_str()),
                What::Compact(about) => J::obj().with("do", "compact").with("about", about.as_str()),
                What::New | What::SetUp => return Ok(alone(Box::<Shut>::default())),
            };
            if let Some(n) = self.extension.line.ask(ask, until.saturating_duration_since(now + EARLIER)) {
                return Ok(At::Asked(n));
            }
        }
        match what {
            What::Model(value) => typed(format!("/model {value}"), false),
            What::Effort(level) => typed(format!("/thinking {level}"), false),
            What::Compact(about) => typed(format!("/compact {about}").trim_end().to_owned(), false),
            What::New => typed("/new".into(), true),
            What::Back(_) | What::Undo | What::SetUp => Err(self.without(now).unwrap_or_else(begun_before)),
        }
    }

    /// Whether Pi did it, by its own signs.
    fn has(&self, wish: &Wish) -> bool {
        match &wish.what {
            What::Back(row) => matches!(&self.said.moved, Some(Moved::Back(to)) if to == row),
            What::Undo => self.said.moved == Some(Moved::Undone),
            What::New => self.told.session != wish.from,
            What::Model(value) => self.model().as_ref() == Some(value),
            What::Effort(level) => self.effort() == Some(level),
            What::Compact(_) => self.sums_up() || self.said.summaries > wish.summaries,
            What::SetUp => self.extension.line.here(),
        }
    }

    /// Why Pi did not, where its Status says it: a summary it refused.
    fn has_not(&self, wish: &Wish) -> Option<Refusal> {
        let told = matches!(wish.what, What::Compact(_)) && self.told.reports != wish.reports;
        self.failed_to_sum_up().filter(|_| told).map(Refusal::new)
    }

    /// The extension answered what was asked with `n`.
    pub(super) fn wished(&mut self, n: u64, result: Result<J, String>) {
        let Some(wish) = self.wishes.pop_front_if(|wish| match wish.at {
            At::Asked(asked) => asked == n,
            // A new conversation has no answer but why it did not begin.
            At::Alone(_) | At::Typed => wish.what == What::New && result.is_err(),
            At::Waits => false,
        }) else {
            return;
        };
        let result = result.map_err(|why| refused(&wish.what, &why)).map(|told| {
            if told.get("rows").is_some() {
                self.extension.state = told;
            }
            J::obj()
        });
        self.grow();
        self.done(wish, result);
    }

    /// The line is gone, and with it the answer to what was asked over it:
    /// Pi's file tells for a moment longer whether Pi did it.
    pub(super) fn unanswered(&mut self, now: Instant) {
        if let Some(wish) = self.wishes.front_mut().filter(|wish| matches!(wish.at, At::Asked(_))) {
            wish.until = wish.until.min(now + EARLIER);
        }
    }

    /// The Core knows no conversation there any more: a `/new` typed for a
    /// client began one.
    pub(super) fn began_there(&mut self) {
        if let Some(wish) = self.wishes.pop_front_if(|wish| wish.what == What::New && !matches!(wish.at, At::Waits)) {
            self.done(wish, Err(began_there()));
        }
    }

    /// It is over: whoever asked is answered, the keys a person typed
    /// meanwhile go on, and so do the messages that waited.
    pub(super) fn done(&mut self, wish: Wish, result: Result<J, Refusal>) {
        if let At::Alone(alone) = wish.at {
            alone.signed(&mut self.watch);
        }
        self.tell_state();
        self.events.push(match wish.key {
            Some(key) => Event::Answer(key, result),
            None => Event::Opened(result.map(|_| self.told.session.clone())),
        });
        if let Some(next) = self.out.front_mut().filter(|next| next.step == Step::Waits) {
            next.at = Instant::now();
        }
    }
}
