//! The chat of an agent in a Terminal that may be put to sleep, around what
//! follows the agent there. As it falls asleep nothing of the page changes:
//! the follower rests with all it told, and a chat begun later shows the
//! conversation as it was kept ([`whole`]). The next message wakes the agent
//! and waits meanwhile; once the agent stands at its prompt again, in the
//! same conversation, its follower goes on, and the message goes the way
//! every message goes. A note at the end says how the agent stands.

use super::claude::tools::AGENT;
use super::live::Runs;
use super::nested::All;
use super::side::{self, Lies};
use super::watch::{EVERY, SLOWEST, Told, Watch, worked};
use super::{Back, Driver, Event, Message, Recorder, Withdrawn, open, pi, prompt};
use crate::asleep::{ASKS, NOT_KEPT, TALK_NOT_WOKEN, TALK_WAKING};
use crate::chat::holds::servers::Given;
use crate::chat::js::J;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::fd::RawFd;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub mod whole;
use whole::{Whole, merge};

/// The note that says how the agent stands, by this id in the conversation,
/// and the one over it where the conversation could not be kept.
pub const NOTE: &str = "asleep";
const UNKEPT: &str = "asleep-unkept";
/// The buttons of that note: a client opens the Terminal by itself.
const WAKE: (&str, &str) = ("wake", "Wake");
const TRY_AGAIN: (&str, &str) = ("wake", "Try Again");
const SHOW: (&str, &str) = ("terminal", "Show Terminal");

/// Why what only the agent itself can do is not done.
const WAKE_FIRST: &str = "It is asleep. Wake it first.";
/// Why what was asked of the agent is not done: it fell asleep meanwhile.
pub(super) const FELL_ASLEEP: &str = "It fell asleep before that was done.";
/// Why it is not woken now.
const UNREACHED: &str = "Moonship could not be reached. Try again.";

/// How long an agent that woke has to stand at its prompt before what stands
/// still in its place is taken for a question.
const DRAWS: Duration = Duration::from_secs(3);
/// How long the Core may go on telling that an agent sleeps which it was
/// asked to wake, before it is asked again.
const AGAIN: Duration = Duration::from_secs(5);

/// Begins a follower of the agent in a Terminal, which is awake.
type Follows = Box<dyn FnMut(u32) -> Result<Box<dyn Driver>, String>>;

/// What this asks of the rest of Moonship, by the Terminal's number.
pub struct Ways {
    pub follows: Follows,
    /// What the Terminal shows.
    pub screen: Box<dyn FnMut(u32) -> Option<vt::Screen>>,
    /// Has the Core wake the agent there: whether it could be asked.
    pub wakes: Box<dyn FnMut(u32) -> bool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Its follower has the conversation.
    Awake,
    Asleep,
    /// Asked to wake then, or the Core says that it does.
    Waking(Instant),
    /// Its program runs, since then: it draws itself, or asks something
    /// before its prompt.
    Rising(Instant),
    NotWoken,
}

pub struct Asleep {
    /// The agent's own follower. None until it wakes where this began as it
    /// slept.
    inner: Option<Box<dyn Driver>>,
    ways: Ways,
    phase: Phase,
    /// The follower's own, while the agent sleeps.
    watch: Watch,
    agent: String,
    name: String,
    session: String,
    /// Where its conversation is kept while it sleeps.
    file: PathBuf,
    events: Vec<Event>,
    /// The state as the follower told it, which holds again once the agent
    /// is awake.
    state: J,
    /// The items shown as they were kept, each with a mark of what it said.
    kept: HashMap<String, u64>,
    note: Option<J>,
    /// A message waits for the agent.
    waits: bool,
    /// Others do that something else holds, which wake it not.
    holds: bool,
    /// As it wakes: whether it asks something before its prompt, whether it
    /// stood at its prompt at the last look, and what stood there then.
    asks: bool,
    stood: bool,
    shown: String,
    clients: usize,
    over: bool,
}

impl Asleep {
    /// Around `inner`, which follows the agent `name` in Terminal `terminal`
    /// as the Core `told` of it.
    pub fn around(inner: Box<dyn Driver>, terminal: u32, told: &Told, name: &str, ways: Ways) -> Asleep {
        Asleep::with(Some(inner), Phase::Awake, Watch::nobody(terminal), told, name, ways)
    }

    /// Of one that sleeps already: all that was kept of its conversation.
    pub fn of(watch: Watch, told: &Told, name: &str, ways: Ways) -> Asleep {
        let mut asleep = Asleep::with(None, Phase::Asleep, watch, told, name, ways);
        match whole::read(Path::new(&told.kind)) {
            Some((state, items)) => {
                asleep.state = state;
                asleep.kept = items.iter().map(|item| (named(item).to_owned(), mark(item))).collect();
                asleep.events.extend(items.into_iter().map(Event::Set));
            }
            None => asleep.events.push(Event::Set(J::obj().with("id", UNKEPT).with("kind", "note").with("tone", "plain").with("text", NOT_KEPT))),
        }
        asleep.state.set("cut", asleep.watch.cut_off());
        asleep.events.push(Event::State(resting(&asleep.state)));
        asleep.sleeps(told, Instant::now());
        asleep
    }

    fn with(inner: Option<Box<dyn Driver>>, phase: Phase, watch: Watch, told: &Told, name: &str, ways: Ways) -> Asleep {
        Asleep {
            inner,
            ways,
            phase,
            watch,
            agent: told.agent.clone(),
            name: name.to_owned(),
            session: told.session.clone(),
            file: PathBuf::new(),
            events: Vec::new(),
            state: J::obj(),
            kept: HashMap::new(),
            note: None,
            waits: false,
            holds: false,
            asks: false,
            stood: false,
            shown: String::new(),
            clients: 0,
            over: false,
        }
    }

    /// The agent's own follower, while the agent is awake.
    fn inner(&self) -> Option<&(dyn Driver + 'static)> {
        self.inner.as_deref().filter(|_| self.phase == Phase::Awake)
    }

    fn inner_mut(&mut self) -> Option<&mut (dyn Driver + 'static)> {
        self.inner.as_deref_mut().filter(|_| self.phase == Phase::Awake)
    }

    /// What its follower told of the state and of the conversation it is in
    /// is known here, for when the agent sleeps.
    fn learns(&mut self, told: &[Event]) {
        for event in told {
            match event {
                Event::State(change) => merge(&mut self.state, change),
                Event::Session(session) => self.session.clone_from(session),
                Event::Head(change) => {
                    if let Some(session) = change.str("session") {
                        session.clone_into(&mut self.session);
                    }
                }
                _ => {}
            }
        }
    }

    /// Once its follower heard that the agent sleeps, it rests with all it
    /// told.
    fn heard(&mut self, now: Instant) {
        let Some((watch, told)) = self.inner_mut().and_then(|inner| inner.slept()) else { return };
        let last = self.inner_mut().map(|inner| inner.events()).unwrap_or_default();
        self.learns(&last);
        self.events.extend(last);
        self.events.push(Event::State(resting(&self.state)));
        // One that is ended to begin again is on its way at once.
        let comes = self.inner.as_deref().is_some_and(Driver::comes_back);
        (self.watch, self.phase) = (watch, if comes { Phase::Waking(now) } else { Phase::Asleep });
        // Its follower may have looked only once in a minute.
        if comes {
            let _ = self.watch.due(now, true);
            self.watch.again(now + EVERY);
        }
        self.sleeps(&told, now);
    }

    /// Asks the Core how the agent is.
    fn hear(&mut self, now: Instant) {
        let began = Instant::now();
        let heard = self.watch.hear_all(now);
        // Left as it is in the list, it is offered nowhere.
        if self.watch.cut != self.state.flag("cut") {
            let change = J::obj().with("cut", self.watch.cut_off());
            merge(&mut self.state, &change);
            self.events.push(Event::State(change));
        }
        match heard {
            Some(Ok(told)) if told.sleeps() => self.sleeps(&told, now),
            // Another conversation is another chat's.
            Some(Ok(told)) if told.session.is_empty() || told.session == self.session => self.rises(&told, now),
            Some(_) => self.ends(),
            // Only a Core out of reach for longer than an update takes ends
            // it.
            None if self.watch.lost(now) => self.ends(),
            None => return,
        }
        if self.under_way() {
            let pause = if self.asks { SLOWEST } else { EVERY };
            self.watch.again(worked(now, began) + pause);
        }
    }

    /// Whether the agent is on its way awake.
    fn under_way(&self) -> bool {
        matches!(self.phase, Phase::Waking(_) | Phase::Rising(_))
    }

    /// The Core says it sleeps, wakes or did not wake.
    fn sleeps(&mut self, told: &Told, now: Instant) {
        self.file = PathBuf::from(&told.kind);
        match told.status.as_str() {
            TALK_WAKING => {
                if !matches!(self.phase, Phase::Waking(_)) {
                    self.phase = Phase::Waking(now);
                }
                self.asks = told.message == ASKS;
            }
            TALK_NOT_WOKEN => {
                self.phase = Phase::NotWoken;
                // What waited for it stays in the conversation, not sent.
                if std::mem::take(&mut self.waits) {
                    self.events.push(Event::NotStarted);
                }
            }
            _ => match self.phase {
                // It heard of it a moment ago.
                Phase::Waking(asked) if now < asked + AGAIN => {}
                _ if self.waits => {
                    self.wakes(now);
                    return;
                }
                _ => self.phase = Phase::Asleep,
            },
        }
        self.tell(&told.message);
    }

    /// Has the Core wake it: whether that could be asked.
    fn wakes(&mut self, now: Instant) -> bool {
        let asked = (self.ways.wakes)(self.watch.terminal);
        self.phase = if asked { Phase::Waking(now) } else { Phase::Asleep };
        self.asks = false;
        self.watch.again(now + if asked { EVERY } else { SLOWEST });
        self.tell("");
        asked
    }

    /// Its program runs again: it goes on once the agent stands at its
    /// prompt at two looks, as it draws that anew while it opens the
    /// conversation. What stands still in its place asks the person
    /// something.
    fn rises(&mut self, told: &Told, now: Instant) {
        if !matches!(self.phase, Phase::Rising(_)) {
            (self.phase, self.stood, self.asks) = (Phase::Rising(now), false, false);
            self.shown.clear();
        }
        let screen = (self.ways.screen)(self.watch.terminal);
        // What it asks in the conversation is told by its follower.
        let asks = told.status == "blocked" && told.kind != "auth";
        let stands = asks || screen.as_ref().is_some_and(|screen| at_prompt(&self.agent, screen));
        if std::mem::replace(&mut self.stood, stands) && stands && self.goes_on(told, now).is_ok() {
            return;
        }
        let shown = screen.map(|screen| screen.rows().join("\n").trim().to_owned()).unwrap_or_default();
        let still = !shown.is_empty() && shown == self.shown;
        self.shown = shown;
        self.asks |= still && matches!(self.phase, Phase::Rising(since) if now >= since + DRAWS);
        self.tell("");
    }

    /// Its follower goes on, or one begins, whose conversation is told as
    /// far as it is not here.
    fn goes_on(&mut self, told: &Told, now: Instant) -> Result<(), String> {
        let terminal = self.watch.terminal;
        // Whoever left it to wake need not be there for what waits to go.
        self.watch.anew(now);
        let (mut inner, new) = match self.inner.take() {
            Some(mut inner) => {
                if let Err(why) = inner.woke(&mut self.watch, told) {
                    self.inner = Some(inner);
                    return Err(why);
                }
                (inner, false)
            }
            None => ((self.ways.follows)(terminal)?, true),
        };
        inner.clients(self.clients);
        let first = inner.events();
        self.inner = Some(inner);
        self.watch = Watch::nobody(terminal);
        (self.phase, self.waits, self.asks) = (Phase::Awake, false, false);
        self.events.push(Event::Gone(vec![NOTE.into(), UNKEPT.into()]));
        self.note = None;
        if new {
            self.compared(first);
        } else {
            self.learns(&first);
            self.events.extend(first);
        }
        self.events.push(Event::State(self.state.clone()));
        Ok(())
    }

    /// What a follower that begins tells is the whole conversation: of that,
    /// what stands here already is not told again, and what stood before all
    /// of it stays left out.
    fn compared(&mut self, first: Vec<Event>) {
        let mut whole = Whole::default();
        let others: Vec<Event> = first.into_iter().filter_map(|event| whole.take(event)).filter(|event| !matches!(event, Event::Session(session) if *session == self.session)).collect();
        // What it does not tell of the state is no longer so.
        let mut gone = J::obj();
        for (part, _) in self.state.members().iter().filter(|(part, _)| whole.state.get(part).is_none()) {
            gone.set(part, J::Null);
        }
        self.events.push(Event::State(gone));
        self.state = std::mem::take(&mut whole.state);
        let (items, kept) = (whole.items(), std::mem::take(&mut self.kept));
        let last = items.iter().rposition(|item| kept.contains_key(named(item)));
        if kept.contains_key(whole::LEFT_OUT) {
            self.events.push(Event::Set(whole::left_out("What was said before this is in the Terminal.")));
        }
        for (n, item) in items.into_iter().enumerate() {
            let same = match kept.get(named(&item)) {
                Some(was) => *was == mark(&item),
                None => last.is_some_and(|last| n < last),
            };
            if !same {
                self.events.push(Event::Set(item));
            }
        }
        self.events.extend(others);
    }

    /// The Terminal is closed, or shows something else: what waited is not
    /// sent, and says so.
    fn ends(&mut self) {
        if std::mem::take(&mut self.waits) {
            self.events.push(Event::NotStarted);
        }
        self.over = true;
    }

    /// The note as the agent stands now, and `why` where it did not wake:
    /// one item that changes in its place, whose `of` names the state.
    fn tell(&mut self, why: &str) {
        let name = &self.name;
        let (of, tone, text, buttons) = match self.phase {
            Phase::Awake => return,
            // One that waits there held would be taken for the next.
            Phase::Asleep if self.holds => ("asleep", "plain", "Asleep. A new message wakes it.".to_owned(), vec![WAKE]),
            Phase::Asleep => ("asleep", "plain", "Asleep. Your next message wakes it.".to_owned(), vec![WAKE]),
            Phase::NotWoken if why.is_empty() => ("asleep", "bad", format!("{name} did not wake."), vec![TRY_AGAIN, SHOW]),
            Phase::NotWoken => ("asleep", "bad", format!("{name} did not wake: {why}"), vec![TRY_AGAIN, SHOW]),
            Phase::Waking(_) | Phase::Rising(_) if self.asks => ("asks", "plain", format!("{name} asks something in the Terminal."), vec![SHOW]),
            Phase::Waking(_) | Phase::Rising(_) => ("waking", "plain", format!("Waking {name}…"), Vec::new()),
        };
        let mut note = J::obj().with("id", NOTE).with("kind", "note").with("tone", tone).with("of", of).with("text", text);
        let buttons: Vec<J> = buttons.into_iter().map(|(id, name)| J::obj().with("id", id).with("name", name)).collect();
        if let Some(first) = buttons.first().cloned() {
            note.set("action", first);
            note.set("actions", J::Arr(buttons));
        }
        if self.note.as_ref() != Some(&note) {
            // What it chose is shown, and stays as it is, for the reason that
            // the note says.
            let options: Vec<J> = self.state.arr("options").iter().map(|option| option.clone().with("locked", true).with("why", note.str("text").unwrap_or_default())).collect();
            if !options.is_empty() {
                self.events.push(Event::State(J::obj().with("options", J::Arr(options))));
            }
            self.note = Some(note.clone());
            self.events.push(Event::Set(note));
        }
    }

    /// What the note says of the agent now.
    fn said(&self) -> Option<&str> {
        self.note.as_ref()?.str("text")
    }
}

fn named(item: &J) -> &str {
    item.str("id").unwrap_or_default()
}

/// What an item says, in a number: another once it says something else.
fn mark(item: &J) -> u64 {
    let mut hasher = DefaultHasher::new();
    item.text().hash(&mut hasher);
    hasher.finish()
}

/// Whether `agent` stands at its prompt and takes what is pasted there. One
/// that is spoken to at its server is there once that can be joined.
fn at_prompt(agent: &str, screen: &vt::Screen) -> bool {
    match agent {
        "claude" => screen.modes().bracketed_paste && prompt::prompt(screen).is_some(),
        "pi" => screen.modes().bracketed_paste && pi::follow::editor(screen).is_some(),
        _ => true,
    }
}

/// The state while the agent sleeps, from what its follower told last: a
/// message can be written, with files, and what only the agent itself can do
/// is off. Its options come with the note, which says why they stay.
fn resting(state: &J) -> J {
    let stays = ["images", "queue", "steer"];
    let can: Vec<J> = match state.get("can") {
        Some(can) => can.as_arr().iter().filter(|can| can.as_str().is_some_and(|can| stays.contains(&can))).cloned().collect(),
        None => stays.map(J::from).to_vec(),
    };
    let mut told = J::obj().with("follows", true).with("form", "chat").with("phase", "quiet").with("can", J::Arr(can));
    for gone in [open::BACK, "background", "going"] {
        told.set(gone, J::Null);
    }
    // How full it was, and what else was told of it, stays in sight.
    for (key, value) in state.members() {
        if key != "options" && told.get(key).is_none() {
            told.set(key, value.clone());
        }
    }
    told
}

impl Driver for Asleep {
    fn follows(&self) -> bool {
        true
    }

    fn types(&self) -> bool {
        self.inner().is_some_and(|inner| inner.types())
    }

    fn asleep(&self) -> bool {
        self.phase != Phase::Awake
    }

    /// Until the agent stands at its prompt, and what came with that is told.
    fn blocked(&self) -> bool {
        self.inner().is_none_or(|inner| !self.events.is_empty() || inner.blocked())
    }

    fn waits_for_person(&self) -> bool {
        self.inner().is_some_and(|inner| inner.waits_for_person())
    }

    fn waiting(&mut self) {
        if self.phase == Phase::Awake {
            return;
        }
        // Where the Core could not be asked it is again, in a while.
        if !std::mem::replace(&mut self.waits, true) && !self.under_way() {
            self.wakes(Instant::now());
        }
    }

    fn stays(&mut self, ordered: bool) {
        self.watch.stays(ordered);
        if let Some(inner) = &mut self.inner {
            inner.stays(ordered);
        }
    }

    fn goes_by(&mut self, name: &str) {
        if let Some(inner) = &mut self.inner {
            inner.goes_by(name);
        }
    }

    fn minds(&mut self, at_work: bool) {
        if let Some(inner) = &mut self.inner {
            inner.minds(at_work);
        }
    }

    fn holds(&mut self, held: bool) {
        if std::mem::replace(&mut self.holds, held) != held && self.phase == Phase::Asleep {
            self.tell("");
        }
    }

    fn tick(&mut self, now: Instant) {
        if let Some(inner) = self.inner_mut() {
            inner.tick(now);
            return self.heard(now);
        }
        if self.watch.left(now) && !self.waits {
            self.over = true;
        } else if self.watch.due(now, self.waits || self.under_way()) {
            self.hear(now);
        }
    }

    fn wake(&self) -> Option<Instant> {
        if self.over || !self.events.is_empty() {
            return Some(Instant::now());
        }
        match self.inner() {
            Some(inner) => inner.wake(),
            None => Some(self.watch.wake()),
        }
    }

    fn events(&mut self) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.events);
        if let Some(told) = self.inner_mut().map(|inner| inner.events()) {
            self.learns(&told);
            events.extend(told);
        }
        events
    }

    /// One that comes as the agent has just fallen asleep goes back to the
    /// queue, and wakes it.
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        if let Some(inner) = self.inner_mut() {
            return inner.send(message);
        }
        self.events.push(Event::Unread(message.id.to_owned()));
        self.waiting();
        Ok(false)
    }

    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        if item.str("id") != Some(NOTE) {
            return self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.act(item, action));
        }
        let wakes = action == WAKE.0 && matches!(self.phase, Phase::Asleep | Phase::NotWoken);
        if wakes && !self.wakes(Instant::now()) { Err(UNREACHED.into()) } else { Ok(()) }
    }

    fn over(&self) -> bool {
        self.over || self.inner().is_some_and(|inner| inner.over())
    }

    fn clients(&mut self, count: usize) {
        self.clients = count;
        match self.inner_mut() {
            Some(inner) => inner.clients(count),
            None => self.watch.clients(count),
        }
    }

    /// Of one that sleeps since before anybody looked, too.
    fn side(&mut self, step: &J, member: Option<&str>) -> Lies {
        if let Some(inner) = self.inner_mut() {
            return inner.side(step, member);
        }
        let record = super::claude::transcript_anywhere(&self.session).filter(|_| self.agent == "claude" && step.str("verb") == Some("agent"));
        let Some((record, id)) = record.zip(step.str("id")) else { return Lies::Inside };
        let known = step.get(AGENT).and_then(|agent| agent.str("id")).map(str::to_owned);
        let name = known.or_else(|| side::begun_by(&side::folder(&record), id));
        side::lies(&record, "", step, name.as_deref(), vec![(id.to_owned(), step.num("began").unwrap_or(0.0))])
    }

    fn runs_beside(&mut self, runs: Vec<Runs>) {
        if let Some(inner) = self.inner_mut() {
            inner.runs_beside(runs);
        }
    }

    fn sub_agents(&mut self) -> Option<All> {
        if let Some(inner) = self.inner_mut() {
            return inner.sub_agents();
        }
        let record = super::claude::transcript_anywhere(&self.session).filter(|_| self.agent == "claude")?;
        Some(All { kept: side::folder(&record), ..All::default() })
    }

    fn end(&mut self) {
        if let Some(inner) = self.inner_mut() {
            inner.end();
        }
    }

    fn serves(&mut self, session: &str) -> bool {
        let own = self.session == session;
        self.inner_mut().map_or(own, |inner| inner.serves(session))
    }

    fn conversation(&self) -> Option<String> {
        self.inner().map_or_else(|| Some(self.session.clone()), |inner| inner.conversation())
    }

    fn refuses(&self, inside: bool, what: &str, request: &J) -> Option<String> {
        match self.inner() {
            Some(inner) => inner.refuses(inside, what, request),
            None => matches!(what, "option" | "compact").then(|| self.said().filter(|_| what == "option").unwrap_or(WAKE_FIRST).into()),
        }
    }

    fn stop(&mut self, hard: bool) -> Result<(), String> {
        self.inner_mut().map_or(Ok(()), |inner| inner.stop(hard))
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.answer(ask, answer))
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.option(id, value))
    }

    fn control(&mut self, what: &str, request: &J) -> Result<(), String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.control(what, request))
    }

    fn asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.asks(key, what, request))
    }

    /// One that sleeps has no MCP servers, and is given them as the list is
    /// when it wakes. Those of its own are its account's.
    fn given(&self) -> Given {
        match self.inner() {
            Some(inner) => inner.given(),
            None => Given { home: crate::core::home_beside(&self.file), ..Given::default() },
        }
    }

    fn outdated(&mut self) -> bool {
        self.inner_mut().is_some_and(|inner| inner.outdated())
    }

    fn about(&mut self) {
        if let Some(inner) = self.inner_mut() {
            inner.about();
        }
    }

    /// Whether another conversation can be shown there: also of one that
    /// sleeps, which says why not.
    fn opens(&self) -> bool {
        self.inner().map_or(self.agent != "antigravity", |inner| inner.opens())
    }

    fn may_open(&mut self, what: &open::Open) -> Result<(), open::Refusal> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.may_open(what))
    }

    fn open(&mut self, what: open::Open) -> Result<(), open::Refusal> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.open(what))
    }

    fn went_back(&self) -> Option<bool> {
        self.inner()?.went_back()
    }

    fn takes_a_moment(&self, what: &str) -> bool {
        self.inner().is_some_and(|inner| inner.takes_a_moment(what))
    }

    fn begins(&mut self) -> Option<&mut super::coming::Coming> {
        self.inner_mut()?.begins()
    }

    fn withdraw(&mut self, id: &str) -> Withdrawn {
        self.inner_mut().map_or(Withdrawn::No, |inner| inner.withdraw(id))
    }

    fn commands(&mut self) -> J {
        self.inner_mut().map_or_else(|| J::Arr(Vec::new()), |inner| inner.commands())
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn home(&self) -> Option<std::path::PathBuf> {
        self.inner()?.home()
    }

    fn tells_servers(&self) -> bool {
        self.inner().is_some_and(|inner| inner.tells_servers())
    }

    fn profile(&self) -> Option<String> {
        self.inner()?.profile()
    }

    fn comes_back(&self) -> bool {
        self.inner().is_some_and(Driver::comes_back)
    }

    fn goes_on_elsewhere(&mut self) {
        if let Some(inner) = self.inner_mut() {
            inner.goes_on_elsewhere();
        }
    }

    fn busy(&self) -> bool {
        self.inner().is_some_and(|inner| inner.busy())
    }

    fn fds(&self) -> Vec<RawFd> {
        self.inner().map(|inner| inner.fds()).unwrap_or_default()
    }

    fn ready(&mut self, fd: RawFd) {
        if let Some(inner) = self.inner_mut() {
            inner.ready(fd);
        }
    }

    fn rest(&mut self) -> bool {
        self.inner_mut().is_some_and(|inner| inner.rest())
    }

    fn keeps(&self) -> bool {
        self.inner().is_some_and(|inner| inner.keeps())
    }

    fn steers_anew(&self) -> bool {
        self.inner().is_some_and(|inner| inner.steers_anew())
    }

    fn reader(&mut self, after: Option<&str>) -> Box<dyn FnOnce() -> Vec<J> + Send> {
        match self.inner_mut() {
            Some(inner) => inner.reader(after),
            None => Box::new(Vec::new),
        }
    }

    fn tells(&self) -> Option<&'static str> {
        self.inner()?.tells()
    }

    fn recorder(&self) -> Option<Recorder> {
        self.inner()?.recorder()
    }

    fn take_up(&mut self, session: &str) -> Result<(), String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.take_up(session))
    }

    fn closed(&mut self) {
        if let Some(inner) = self.inner_mut() {
            inner.closed();
        }
    }

    fn helper(&self) -> bool {
        self.inner().is_some_and(|inner| inner.helper())
    }

    fn take_back(&mut self, id: &str) -> Result<(), String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.take_back(id))
    }

    fn go_on(&mut self) -> Result<(), String> {
        self.inner_mut().map_or(Ok(()), |inner| inner.go_on())
    }

    fn can_go_back(&self) -> bool {
        self.inner().is_some_and(|inner| inner.can_go_back())
    }

    fn knows_typed(&self) -> bool {
        self.inner().is_some_and(|inner| inner.knows_typed())
    }

    fn goes_into_turns(&self) -> bool {
        self.inner().is_some_and(|inner| inner.goes_into_turns())
    }

    fn only_behind(&self) -> bool {
        self.inner().is_some_and(|inner| inner.only_behind())
    }

    fn go_back(&mut self, back: &Back) -> Result<J, String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.go_back(back))
    }

    fn undo_back(&mut self, was: &J) -> Result<(), String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.undo_back(was))
    }

    fn slept(&mut self) -> Option<(Watch, Told)> {
        self.inner_mut()?.slept()
    }

    fn woke(&mut self, watch: &mut Watch, told: &Told) -> Result<(), String> {
        self.inner_mut().map_or_else(|| Err(WAKE_FIRST.into()), |inner| inner.woke(watch, told))
    }
}

#[cfg(test)]
mod tests {
    use super::super::watch::CLOSED;
    use super::*;
    use crate::asleep::{CONVERSATION_GONE, TALK_ASLEEP};
    use crate::chat::talk::{FAILED, PAUSED, Talk, Who, reset_came};
    use crate::wire::{Reply, Request};
    use std::cell::RefCell;
    use std::os::unix::net::UnixStream;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    const SESSION: &str = "5a2f";
    /// What stands in a Terminal whose agent asks before its prompt.
    const TRUST: &str = "Do you trust this folder?\r\n\r\n❯ 1. Yes\r\n  2. No";

    /// Claude Code's prompt, as it takes what is pasted.
    fn prompt() -> String {
        let rule = "─".repeat(40);
        format!("\x1b[?2004h{rule}\r\n❯ \r\n{rule}\r\n  ? for shortcuts")
    }

    fn told(pid: i32, status: &str, message: &str) -> Told {
        Told { agent: "claude".into(), pid, session: SESSION.into(), folder: "/nowhere".into(), status: status.into(), kind: String::new(), message: message.into(), reports: 1, keys: 0, cut: false }
    }

    /// What the test has the Core tell of Terminal 7, and what the Terminal
    /// shows; what was asked of either, and what the agent's own follower,
    /// which stands in here, tells and was given.
    #[derive(Default)]
    struct Room {
        shows: String,
        woken: usize,
        /// Whether the Core cannot be asked to wake.
        away: bool,
        tells: Vec<Event>,
        given: Vec<String>,
        /// It is told that the agent sleeps, at its next turn.
        sleeps: Option<(Watch, Told)>,
        /// The agent's new process cannot be joined yet.
        apart: bool,
        /// It was ended to be woken at once.
        comes: bool,
        woke: usize,
    }

    #[derive(Clone)]
    struct Follower(Rc<RefCell<Room>>);

    impl Driver for Follower {
        fn events(&mut self) -> Vec<Event> {
            std::mem::take(&mut self.0.borrow_mut().tells)
        }
        fn send(&mut self, message: &Message) -> Result<bool, String> {
            let mut room = self.0.borrow_mut();
            room.given.push(message.text.to_owned());
            room.tells.push(Event::Sent(message.id.to_owned()));
            Ok(false)
        }
        fn slept(&mut self) -> Option<(Watch, Told)> {
            self.0.borrow_mut().sleeps.take()
        }
        fn woke(&mut self, _watch: &mut Watch, _told: &Told) -> Result<(), String> {
            let mut room = self.0.borrow_mut();
            room.woke += usize::from(!room.apart);
            if room.apart { Err("Its server is not there.".into()) } else { Ok(()) }
        }
        fn comes_back(&self) -> bool {
            self.0.borrow().comes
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
        fn given(&self) -> Given {
            Given { pid: Some(41), ..Default::default() }
        }
        fn outdated(&mut self) -> bool {
            true
        }
    }

    /// A chat, turned as its program turns it, on a clock of the test's own.
    struct Chat {
        talk: Talk,
        driver: Asleep,
        room: Rc<RefCell<Room>>,
        core: Arc<Mutex<Told>>,
        now: Instant,
        sends: usize,
    }

    /// A watch over Terminal 7 whose Core says what `core` has.
    fn watch(core: &Arc<Mutex<Told>>, now: Instant) -> Watch {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        let core = Arc::clone(core);
        std::thread::spawn(move || {
            while let Ok(frame) = crate::wire::receive(&mut theirs, crate::wire::MAX_FRAME) {
                let told = core.lock().unwrap().clone();
                let reply = match Request::decode(&frame) {
                    Some(Request::Talk { .. }) if !told.agent.is_empty() => {
                        Reply::Talk { session: told.session, folder: told.folder, pid: told.pid, status: told.status, kind: told.kind, message: told.message, reports: told.reports, agent: told.agent, keys: told.keys, cut: told.cut }
                    }
                    _ => Reply::Failed { reason: CLOSED.into() },
                };
                if crate::wire::send(&mut theirs, &reply.encode()).is_err() {
                    return;
                }
            }
        });
        Watch::stand_in(7, ours, now)
    }

    impl Chat {
        fn with(room: Room, core: Told, driver: impl FnOnce(Watch, &Told, Ways, Follower) -> Asleep) -> Chat {
            let (room, now) = (Rc::new(RefCell::new(room)), Instant::now());
            let first = core.clone();
            let core = Arc::new(Mutex::new(core));
            let (follows, shows, wakes, asked) = (Follower(room.clone()), room.clone(), room.clone(), Arc::clone(&core));
            let ways = Ways {
                follows: Box::new(move |_| Ok(Box::new(follows.clone()))),
                screen: Box::new(move |_| {
                    let mut screen = vt::Screen::new(40, 12);
                    screen.feed(shows.borrow().shows.as_bytes());
                    Some(screen)
                }),
                wakes: Box::new(move |_| {
                    let mut room = wakes.borrow_mut();
                    if !room.away {
                        room.woken += 1;
                        *asked.lock().unwrap() = told(0, TALK_WAKING, "");
                    }
                    !room.away
                }),
            };
            let driver = driver(watch(&core, now), &first, ways, Follower(room.clone()));
            let path = std::env::temp_dir().join(format!("ms-asleep-{}", crate::chat::journal::new_id().unwrap()));
            let talk = Talk::fleeting("0123456789abcdef0123456789abcdef", J::obj().with("name", "Claude Code"), &path).unwrap();
            let mut chat = Chat { talk, driver, room, core, now, sends: 0 };
            chat.driver.clients(1);
            chat.settle();
            chat
        }

        /// The chat of an agent that is awake, whose follower told `tells`.
        fn awake(tells: Vec<Event>) -> Chat {
            Chat::with(Room { tells, ..Room::default() }, told(41, "idle", ""), |_, told, ways, follower| Asleep::around(Box::new(follower), 7, told, "Claude Code", ways))
        }

        /// The agent falls asleep.
        fn sleeps(&mut self) {
            let slept = told(0, TALK_ASLEEP, "");
            self.tell(slept.clone());
            let watch = watch(&self.core, self.now);
            self.room.borrow_mut().sleeps = Some((watch, slept));
            self.turn();
        }

        /// The Core tells this from now on.
        fn tell(&self, told: Told) {
            *self.core.lock().unwrap() = told;
        }

        fn settle(&mut self) {
            self.talk.go_on_if_due(&mut self.driver);
            self.talk.send_next(&mut self.driver);
            for event in self.driver.events() {
                self.talk.apply(event, &mut self.driver);
            }
            self.talk.send_next(&mut self.driver);
            self.talk.rouse(&mut self.driver);
        }

        fn turn(&mut self) {
            self.driver.tick(self.now);
            self.settle();
        }

        /// Turned until `lasts` is over, it ends or it asks for no more,
        /// each time when it asked for it, which is always later: how often.
        fn turns(&mut self, lasts: Duration) -> usize {
            let (until, mut turns) = (self.now + lasts, 0);
            while let Some(wake) = self.driver.wake().filter(|wake| !self.driver.over() && *wake <= until) {
                assert!(wake > self.now, "it asked for a time that is served");
                self.now = wake;
                self.turn();
                turns += 1;
            }
            turns
        }

        /// A person's request, and its answer.
        fn asks(&mut self, what: &str, request: J) -> J {
            self.sends += 1;
            let answer = self.talk.request(&Who::default(), &request.with("key", format!("k{}", self.sends)).with("do", what), &mut self.driver);
            self.turn();
            J::parse(&answer).unwrap()
        }

        /// Sends `text`: its item's id.
        fn say(&mut self, text: &str) -> String {
            let answer = self.asks("send", J::obj().with("text", text));
            answer.str("id").unwrap_or_else(|| panic!("{answer:?}")).to_owned()
        }

        fn press(&mut self, action: &str) -> J {
            self.asks("act", J::obj().with("id", NOTE).with("action", action))
        }

        /// Why its model cannot be chosen now, as its choice shows it.
        fn not_now(&self) -> Option<String> {
            Some(self.talk.state().arr("options").first()?.str("why")?.to_owned())
        }

        /// Chooses `model` as a person: why it was not taken.
        fn choose(&mut self, model: &str) -> Option<String> {
            self.asks("option", J::obj().with("id", "model").with("value", model)).str("error").map(str::to_owned)
        }

        /// The agent is awake now, and stands at its prompt.
        fn wakes(&mut self) {
            self.room.borrow_mut().shows = prompt();
            self.tell(told(42, "idle", ""));
            self.turns(Duration::from_secs(3));
        }

        /// What waits, in its order, and why it is held.
        fn queue(&self) -> (Vec<String>, Option<String>) {
            let state = self.talk.state();
            let words = state.arr("queue").iter().filter_map(|id| self.part(id.as_str()?, "text"));
            (words.collect(), state.str("held").map(str::to_owned))
        }

        fn part(&self, id: &str, part: &str) -> Option<String> {
            Some(self.talk.item(id)?.str(part)?.to_owned())
        }

        /// The note: its `of`, its words and its buttons.
        fn note(&self) -> Option<(String, String, Vec<String>)> {
            let note = self.talk.item(NOTE)?;
            let buttons = note.arr("actions").iter().filter_map(|button| button.str("name").map(str::to_owned)).collect();
            Some((note.str("of")?.to_owned(), note.str("text")?.to_owned(), buttons))
        }
    }

    fn note(of: &str, text: &str, buttons: &[&str]) -> Option<(String, String, Vec<String>)> {
        Some((of.into(), text.into(), buttons.iter().map(|button| (*button).to_owned()).collect()))
    }

    fn why(words: &str) -> Option<String> {
        Some(words.to_owned())
    }

    fn item(id: &str, text: &str) -> J {
        J::obj().with("id", id).with("kind", "text").with("text", text)
    }

    fn state() -> J {
        J::parse(r#"{"follows":true,"form":"chat","phase":"quiet","can":["images","queue","steer","back","clear","compact"],"options":[{"id":"model","value":"opus"}],"context":{"used":7}}"#).unwrap()
    }

    #[test]
    fn a_message_to_one_that_fell_asleep_wakes_it_and_goes_once_it_stands_at_its_prompt() {
        let mut chat = Chat::awake(vec![Event::Set(item("a", "Done.")), Event::State(state())]);
        // Which MCP servers its program has is looked for there.
        assert_eq!((chat.driver.given().pid, chat.driver.outdated()), (Some(41), true));
        chat.sleeps();
        assert_eq!((chat.driver.given().pid, chat.driver.outdated()), (None, false));
        assert_eq!(chat.note(), note("asleep", "Asleep. Your next message wakes it.", &["Wake"]));
        // The page is as it was, and what only the agent does is off.
        assert_eq!(chat.part("a", "text").as_deref(), Some("Done."));
        let resting = chat.talk.state();
        let can = |state: &J, what: &str| state.arr("can").iter().any(|can| can.as_str() == Some(what));
        assert_eq!(["images", "queue", "steer", "back", "clear", "compact"].map(|what| can(&resting, what)), [true, true, true, false, false, false]);
        assert!(resting.arr("options")[0].flag("locked") && resting.get("context").is_some());
        let compacts = J::obj().with("key", "c").with("do", "compact");
        assert!(chat.talk.request(&Who::default(), &compacts, &mut chat.driver).contains(WAKE_FIRST));
        // A model is not chosen for it, for the reason its choice shows, and
        // the wish wakes nothing.
        assert_eq!((chat.not_now(), chat.choose("haiku")), (why("Asleep. Your next message wakes it."), why("Asleep. Your next message wakes it.")));
        assert_eq!((chat.room.borrow().woken, chat.note().unwrap().0.as_str()), (0, "asleep"));

        let first = chat.say("Go on");
        let second = chat.say("And then rest");
        assert_eq!(chat.room.borrow().woken, 1);
        assert_eq!((chat.note(), chat.not_now()), (note("waking", "Waking Claude Code…", &[]), why("Waking Claude Code…")));
        chat.turns(Duration::from_secs(2));
        // It runs, and draws what is no prompt yet.
        chat.room.borrow_mut().shows = "Resuming…".into();
        chat.tell(told(42, "idle", ""));
        chat.turns(Duration::from_secs(1));
        assert!(chat.room.borrow().given.is_empty() && chat.room.borrow().woke == 0);
        assert_eq!((chat.part(&first, "state").as_deref(), chat.part(&second, "state").as_deref()), (Some("waiting"), Some("waiting")));

        chat.room.borrow_mut().shows = prompt();
        chat.turns(Duration::from_secs(1));
        chat.turns(Duration::from_secs(1));
        chat.turn();
        assert_eq!(chat.room.borrow().given, ["Go on", "And then rest"]);
        assert_eq!((chat.room.borrow().woke, chat.room.borrow().woken), (1, 1));
        assert_eq!((chat.part(&first, "state").as_deref(), chat.note()), (Some("sent"), None));
        let awake = chat.talk.state();
        assert!(can(&awake, "compact") && can(&awake, "back") && !awake.arr("options")[0].flag("locked"), "{}", awake.text());
        assert_eq!((chat.not_now(), chat.choose("haiku")), (None, None));
    }

    /// One that heard no Stop is ended and woken by whoever asked for that: the
    /// chat says that it wakes, and has nobody wake it once more.
    #[test]
    fn one_that_was_ended_to_come_back_is_on_its_way_at_once() {
        let mut chat = Chat::awake(vec![Event::State(state())]);
        chat.room.borrow_mut().comes = true;
        chat.sleeps();
        assert_eq!(chat.note(), note("waking", "Waking Claude Code…", &[]));
        chat.tell(told(0, TALK_WAKING, ""));
        chat.turns(Duration::from_secs(1));
        let id = chat.say("Go on");
        chat.wakes();
        chat.turn();
        assert_eq!((chat.room.borrow().woken, chat.room.borrow().woke, chat.note()), (0, 1, None));
        assert_eq!((chat.room.borrow().given.as_slice(), chat.part(&id, "state").as_deref()), (["Go on".to_owned()].as_slice(), Some("sent")));
        // Where nobody woke it after all, it sleeps as any other.
        let mut chat = Chat::awake(vec![Event::State(state())]);
        chat.room.borrow_mut().comes = true;
        chat.sleeps();
        chat.turns(AGAIN + Duration::from_secs(5));
        assert_eq!((chat.note(), chat.room.borrow().woken), (note("asleep", "Asleep. Your next message wakes it.", &["Wake"]), 0));
    }

    #[test]
    fn a_message_waits_while_the_agent_asks_on_its_way_awake() {
        let mut chat = Chat::awake(Vec::new());
        chat.sleeps();
        let id = chat.say("Go on");
        let asks = note("asks", "Claude Code asks something in the Terminal.", &["Show Terminal"]);
        // As the Core tells it.
        chat.tell(told(0, TALK_WAKING, ASKS));
        chat.turns(Duration::from_secs(1));
        assert_eq!(chat.note(), asks);
        chat.tell(told(0, TALK_WAKING, ""));
        chat.turns(Duration::from_secs(2));
        assert_eq!(chat.note(), note("waking", "Waking Claude Code…", &[]));
        // And as it stands there, once the Core knows its conversation.
        chat.room.borrow_mut().shows = TRUST.into();
        chat.tell(told(42, "idle", ""));
        chat.turns(DRAWS + Duration::from_secs(1));
        assert_eq!(chat.note(), asks);
        // For as long as it takes, with nobody there.
        chat.driver.clients(0);
        assert!(chat.turns(Duration::from_secs(600)) <= 650);
        assert!(!chat.driver.over() && chat.room.borrow().given.is_empty());
        assert_eq!(chat.part(&id, "state").as_deref(), Some("waiting"));
        chat.room.borrow_mut().shows = prompt();
        chat.turns(Duration::from_secs(3));
        assert_eq!((chat.room.borrow().given.as_slice(), chat.note()), (["Go on".to_owned()].as_slice(), None));
    }

    #[test]
    fn a_message_stays_to_be_sent_again_where_the_agent_does_not_wake() {
        let mut chat = Chat::awake(vec![Event::State(state())]);
        chat.sleeps();
        let id = chat.say("Go on");
        chat.tell(told(0, TALK_NOT_WOKEN, CONVERSATION_GONE));
        chat.turns(Duration::from_secs(1));
        let gone = note("asleep", "Claude Code did not wake: Its conversation is gone.", &["Try Again", "Show Terminal"]);
        assert_eq!((chat.note(), chat.part(NOTE, "tone").as_deref()), (gone.clone(), Some("bad")));
        assert_eq!(chat.not_now(), why("Claude Code did not wake: Its conversation is gone."));
        assert_eq!((chat.part(&id, "state").as_deref(), chat.part(&id, "text").as_deref()), (Some("failed"), Some("Go on")));
        assert_eq!(chat.room.borrow().woken, 1);
        // Tried again by its button and by the next message.
        assert!(chat.press("wake").flag("ok"));
        assert_eq!((chat.room.borrow().woken, chat.note()), (2, note("waking", "Waking Claude Code…", &[])));
        chat.tell(told(0, TALK_NOT_WOKEN, CONVERSATION_GONE));
        chat.turns(Duration::from_secs(1));
        assert_eq!(chat.note(), gone);
        let next = chat.say("Once more");
        assert_eq!((chat.room.borrow().woken, chat.part(&next, "state").as_deref()), (3, Some("waiting")));
        // Where nothing can be asked now it is said, and tried again.
        chat.tell(told(0, TALK_NOT_WOKEN, CONVERSATION_GONE));
        chat.turns(Duration::from_secs(1));
        chat.room.borrow_mut().away = true;
        assert_eq!(chat.press("wake").str("error"), Some(UNREACHED));
        chat.tell(told(0, TALK_ASLEEP, ""));
        let last = chat.say("Are you there?");
        chat.turns(Duration::from_secs(2));
        chat.room.borrow_mut().away = false;
        chat.turns(Duration::from_secs(2));
        assert_eq!((chat.room.borrow().woken, chat.part(&last, "state").as_deref()), (4, Some("waiting")));
    }

    #[test]
    fn a_message_given_and_not_typed_as_the_agent_fell_asleep_wakes_it() {
        let mut chat = Chat::awake(Vec::new());
        let id = chat.say("Go on");
        assert_eq!(chat.room.borrow().given, ["Go on"]);
        chat.room.borrow_mut().tells = vec![Event::Unread(id.clone())];
        chat.sleeps();
        chat.turn();
        assert_eq!((chat.room.borrow().woken, chat.part(&id, "state").as_deref()), (1, Some("waiting")));
        assert_eq!(chat.note(), note("waking", "Waking Claude Code…", &[]));
    }

    /// The chat of an agent whose turn, with "Second" waiting behind it,
    /// ended as `end` says.
    fn behind(end: &'static str) -> Chat {
        let turn = J::obj().with("id", "t1").with("kind", "turn").with("began", 1.0);
        let mut chat = Chat::awake(vec![Event::State(state().with("phase", "working")), Event::Set(turn)]);
        chat.asks("send", J::obj().with("text", "Second").with("when", "after"));
        if end == "stopped" {
            assert!(chat.asks("stop", J::obj()).flag("ok"));
        }
        assert!(chat.talk.working() && chat.queue().0 == ["Second"]);
        chat.room.borrow_mut().tells = vec![Event::Ended(end), Event::State(state())];
        chat
    }

    /// What waits at the stop of a turn is paused, which wakes no agent and
    /// is no next message; the person's new message lifts that, as with one
    /// that is awake, and so do Resume, Send Now and Don't Send.
    #[test]
    fn what_a_stopped_turn_paused_wakes_nothing_and_goes_in_its_order_with_the_next_message() {
        let queue = |waits: &[&str], held: Option<&str>| (waits.iter().map(|words| (*words).to_owned()).collect::<Vec<_>>(), held.map(str::to_owned));
        let asleep = || {
            let mut chat = behind("stopped");
            chat.turn();
            chat.sleeps();
            chat.turns(Duration::from_secs(5));
            let held = "Asleep. A new message wakes it.";
            assert_eq!((chat.note(), chat.not_now()), (note("asleep", held, &["Wake"]), why(held)));
            assert_eq!((chat.queue(), chat.room.borrow().woken), (queue(&["Second"], Some(PAUSED)), 0));
            chat
        };
        for (what, waits, held, given) in [("send", &["Second", "Third"][..], None, &["Second", "Third"][..]), ("go", &["Second"][..], None, &["Second"][..]), ("now", &["Second"][..], Some(PAUSED), &["Second"][..])] {
            let mut chat = asleep();
            let id = chat.talk.state().arr("queue")[0].clone();
            let answer = chat.asks(what, J::obj().with("text", "Third").with("id", id));
            assert_eq!((answer.str("error"), chat.queue()), (None, queue(waits, held)), "{what}");
            chat.turns(Duration::from_secs(5));
            assert_eq!((chat.room.borrow().woken, chat.note()), (1, note("waking", "Waking Claude Code…", &[])), "{what}");
            chat.wakes();
            assert_eq!((chat.room.borrow().given.as_slice(), chat.queue(), chat.note()), (given.iter().map(|words| (*words).to_owned()).collect::<Vec<_>>().as_slice(), queue(&[], None), None), "{what}");
        }
        // Once that is taken away, the next message is the only one.
        let mut chat = asleep();
        let id = chat.talk.state().arr("queue")[0].clone();
        assert!(chat.asks("drop", J::obj().with("id", id)).flag("ok"));
        chat.turn();
        assert_eq!((chat.note(), chat.room.borrow().woken), (note("asleep", "Asleep. Your next message wakes it.", &["Wake"]), 0));
    }

    /// A message that waited for the turn's end, which is heard as the agent
    /// falls asleep or once it is awake again, was due then.
    #[test]
    fn a_message_that_waited_behind_the_last_turn_wakes_the_agent() {
        for ended in [true, false] {
            let mut chat = behind("done");
            let tells = std::mem::take(&mut chat.room.borrow_mut().tells);
            if ended {
                chat.room.borrow_mut().tells = tells.clone();
            }
            chat.sleeps();
            chat.turns(Duration::from_secs(5));
            assert_eq!((chat.room.borrow().woken, chat.note(), chat.queue().0.len()), (1, note("waking", "Waking Claude Code…", &[]), 1));
            if !ended {
                chat.room.borrow_mut().tells = tells;
            }
            chat.wakes();
            assert_eq!((chat.room.borrow().given.as_slice(), chat.queue().0.len()), (["Second".to_owned()].as_slice(), 0));
        }
    }

    /// As with one that is awake, a new message goes past what a failed turn
    /// holds, which stays held.
    #[test]
    fn a_message_wakes_the_agent_and_goes_past_what_a_failed_turn_holds() {
        let asleep = || {
            let mut chat = behind("failed");
            chat.turn();
            chat.sleeps();
            assert_eq!(chat.note(), note("asleep", "Asleep. A new message wakes it.", &["Wake"]));
            chat
        };
        let held = |waits: &[&str]| (waits.iter().map(|words| (*words).to_owned()).collect::<Vec<_>>(), why(FAILED));
        let mut chat = asleep();
        let (third, fourth) = (chat.say("Third"), chat.say("Fourth"));
        assert_eq!((chat.queue(), chat.room.borrow().woken), (held(&["Third", "Fourth", "Second"]), 1));
        chat.wakes();
        chat.turn();
        assert_eq!((chat.room.borrow().given.as_slice(), chat.queue()), (["Third".to_owned(), "Fourth".to_owned()].as_slice(), held(&["Second"])));
        assert_eq!((chat.part(&third, "state").as_deref(), chat.part(&fourth, "state").as_deref()), (Some("sent"), Some("sent")));
        chat.asks("go", J::obj());
        assert_eq!((chat.room.borrow().given.last().cloned(), chat.queue().0.len()), (why("Second"), 0));
        // Where the agent does not wake, the message alone is not sent.
        let mut chat = asleep();
        let third = chat.say("Third");
        chat.tell(told(0, TALK_NOT_WOKEN, CONVERSATION_GONE));
        chat.turns(Duration::from_secs(5));
        assert_eq!((chat.part(&third, "state").as_deref(), chat.queue(), chat.room.borrow().woken), (Some("failed"), held(&["Second"]), 1));
        assert_eq!(chat.note(), note("asleep", "Claude Code did not wake: Its conversation is gone.", &["Try Again", "Show Terminal"]));
        // One on its way past it as the agent fell asleep goes still.
        let mut chat = behind("failed");
        chat.turn();
        let third = chat.say("Third");
        assert_eq!(chat.room.borrow().given, ["Third"]);
        chat.room.borrow_mut().tells = vec![Event::Unread(third)];
        chat.sleeps();
        assert_eq!((chat.queue(), chat.room.borrow().woken), (held(&["Third", "Second"]), 1));
        chat.wakes();
        assert_eq!((chat.room.borrow().given.len(), chat.queue()), (2, held(&["Second"])));
    }

    /// That it goes on at its plan's reset was ordered beforehand: it does,
    /// once, though the agent sleeps and nobody looks. Until then the chat
    /// says so, and it can be taken back.
    #[test]
    fn the_reset_of_its_plan_wakes_an_agent_that_is_to_go_on_then() {
        let limit = |until: f64| J::obj().with("until", until).with("span", 18_000_000.0).with("name", "5-hour limit");
        let asleep = || {
            let limit = limit(crate::chat::js::now_ms() + 3_600_000.0);
            let turn = J::obj().with("id", "t1").with("kind", "turn").with("began", 1.0);
            let mut chat = Chat::awake(vec![Event::Session(SESSION.into()), Event::State(state().with("phase", "working").with("limit", limit)), Event::Set(turn)]);
            chat.room.borrow_mut().tells = vec![Event::State(J::obj().with("usedUp", true)), Event::Ended("failed"), Event::State(state())];
            chat.turn();
            let armed = chat.asks("go-on", J::obj().with("at", "reset"));
            assert!(armed.flag("ok"), "{armed:?}");
            chat.sleeps();
            chat.driver.clients(0);
            chat.turns(Duration::from_secs(600));
            assert!(!chat.driver.over() && chat.room.borrow().woken == 0);
            let state = chat.talk.state();
            assert!(state.get("goOn").is_some() && state.get("planStop").is_some(), "{state:?}");
            chat
        };
        let mut chat = asleep();
        reset_came(&mut chat.talk);
        // Its limit is told with the rest again as it wakes: that same reset.
        let came = chat.talk.state().get("usedUp").and_then(|used| used.num("until")).unwrap();
        chat.driver.state.set("limit", limit(came));
        chat.turns(Duration::from_secs(5));
        assert_eq!((chat.room.borrow().woken, chat.note()), (1, note("waking", "Waking Claude Code…", &[])));
        chat.wakes();
        chat.turn();
        chat.turn();
        assert_eq!((chat.room.borrow().given.as_slice(), chat.room.borrow().woken), (["continue".to_owned()].as_slice(), 1));
        let mut chat = asleep();
        assert!(chat.asks("go-on", J::obj().with("at", "off")).flag("ok"));
        chat.turns(Duration::from_secs(5));
        assert!(chat.talk.state().get("goOn").is_none() && chat.driver.over() && chat.room.borrow().woken == 0);
    }

    #[test]
    fn what_was_kept_is_shown_and_what_is_new_alone_follows_as_the_agent_wakes() {
        let path = std::env::temp_dir().join(format!("ms-asleep-{}.json", crate::chat::journal::new_id().unwrap()));
        // Its follower had read no more of it than this either.
        let kept = [item("note-earlier", "In the Terminal."), item("b", "two"), item("c", "three")];
        whole::keep(&path, kept.iter().cloned().map(Event::Set).chain([Event::State(state())]).collect()).unwrap();
        let slept = |path: &Path| Told { kind: path.display().to_string(), ..told(0, TALK_ASLEEP, "") };
        let first = vec![Event::Session(SESSION.into()), Event::Set(item("a", "one")), Event::Set(item("b", "two")), Event::Set(item("c", "Three")), Event::Set(item("d", "four")), Event::State(state().with("back", J::Null))];
        let mut chat = Chat::with(Room::default(), slept(&path), |watch, told, ways, _| Asleep::of(watch, told, "Claude Code", ways));
        std::fs::remove_file(&path).unwrap();
        assert_eq!((chat.part("b", "text").as_deref(), chat.part("c", "text").as_deref()), (Some("two"), Some("three")));
        assert!(chat.talk.state().arr("options")[0].flag("locked") && chat.talk.item(UNKEPT).is_none());
        assert_eq!(chat.not_now(), why("Asleep. Your next message wakes it."));

        assert!(chat.press("wake").flag("ok"));
        (chat.room.borrow_mut().shows, chat.room.borrow_mut().tells) = (prompt(), first);
        chat.tell(told(42, "idle", ""));
        chat.driver.tick(chat.now + Duration::from_secs(1));
        chat.driver.tick(chat.now + Duration::from_secs(2));
        let events = chat.driver.events();
        let set: Vec<&str> = events.iter().filter_map(|event| if let Event::Set(item) = event { item.str("text") } else { None }).collect();
        assert_eq!(set, ["What was said before this is in the Terminal.", "Three", "four"], "{events:?}");
        assert!(events.contains(&Event::Gone(vec![NOTE.into(), UNKEPT.into()])) && !events.iter().any(|event| matches!(event, Event::Session(_))));

        // One that could not be kept says so, over the note.
        let chat = Chat::with(Room::default(), slept(&path), |watch, told, ways, _| Asleep::of(watch, told, "Claude Code", ways));
        assert_eq!(chat.part(UNKEPT, "text").as_deref(), Some(NOT_KEPT));
        assert!(chat.talk.item(UNKEPT).unwrap().num("at") < chat.talk.item(NOTE).unwrap().num("at"));
    }

    /// The list offers to go on with it as with one that is awake, and the
    /// person may leave it as it is.
    #[test]
    fn one_cut_off_at_its_work_goes_on_with_a_press_as_it_sleeps() {
        let path = std::env::temp_dir().join(format!("ms-asleep-{}.json", crate::chat::journal::new_id().unwrap()));
        let turn = J::obj().with("id", "t1").with("kind", "turn").with("began", 1.0).with("end", "done").with("ms", 5u64);
        whole::keep(&path, vec![Event::Set(turn), Event::State(state().with("cut", true))]).unwrap();
        let slept = |cut: bool| Told { kind: path.display().to_string(), cut, ..told(0, TALK_ASLEEP, "") };
        let mut chat = Chat::with(Room::default(), slept(false), |watch, told, ways, _| Asleep::of(watch, told, "Claude Code", ways));
        std::fs::remove_file(&path).unwrap();
        let offered = |chat: &mut Chat| {
            chat.talk.publish_state();
            chat.talk.recent(9).into_iter().find(|item| item.get("action").and_then(|action| action.str("id")) == Some("carry-on")).map(|item| item.str("id").unwrap().to_owned())
        };
        // Not as it was kept, but as the Core says it now.
        assert_eq!(offered(&mut chat), None);
        for cut in [true, false, true] {
            chat.tell(slept(cut));
            chat.turns(Duration::from_secs(2));
            assert_eq!(offered(&mut chat).is_some(), cut);
        }
        let id = offered(&mut chat).unwrap();
        assert!(chat.asks("act", J::obj().with("id", id).with("action", "carry-on")).flag("ok"));
        assert_eq!(chat.room.borrow().woken, 1);
        chat.wakes();
        assert_eq!(chat.room.borrow().given.len(), 1);
        assert_eq!(offered(&mut chat), None);
    }

    #[test]
    fn left_alone_it_ends_in_a_minute_and_rests_until_then() {
        let mut chat = Chat::awake(Vec::new());
        chat.sleeps();
        chat.driver.clients(0);
        assert!(chat.turns(Duration::from_secs(120)) <= 3);
        assert!(chat.driver.over() && chat.room.borrow().woken == 0);
    }

    #[test]
    fn one_that_wakes_in_another_conversation_or_is_closed_has_the_chat_end_with_its_message_kept() {
        for after in [Told { session: "another".into(), ..told(42, "idle", "") }, Told::default()] {
            let mut chat = Chat::awake(Vec::new());
            chat.sleeps();
            let id = chat.say("Go on");
            (chat.room.borrow_mut().shows, *chat.core.lock().unwrap()) = (prompt(), after);
            chat.turns(Duration::from_secs(2));
            assert!(chat.driver.over() && chat.room.borrow().given.is_empty());
            assert_eq!(chat.part(&id, "state").as_deref(), Some("failed"));
        }
    }

    #[test]
    fn one_whose_server_is_not_there_yet_is_joined_once_it_is() {
        let mut chat = Chat::awake(Vec::new());
        chat.sleeps();
        chat.say("Go on");
        (chat.room.borrow_mut().shows, chat.room.borrow_mut().apart) = (prompt(), true);
        chat.tell(told(42, "idle", ""));
        chat.turns(Duration::from_secs(2));
        assert!(chat.room.borrow().given.is_empty() && !chat.driver.over());
        chat.room.borrow_mut().apart = false;
        chat.turns(Duration::from_secs(1));
        assert_eq!((chat.room.borrow().given.as_slice(), chat.room.borrow().woken), (["Go on".to_owned()].as_slice(), 1));
    }
}
