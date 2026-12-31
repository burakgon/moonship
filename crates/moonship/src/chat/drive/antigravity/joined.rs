//! The conversation an Antigravity in a Terminal has, shown as a chat
//! without stopping it (ADR 0023). Its program runs a server on this
//! computer, for its own screens and its web page; this joins the
//! Terminal's conversation there as one more client: what is said and done
//! comes to both as it happens, and what a person says or answers in the
//! chat is so in the Terminal, too. Nothing is typed there.
//!
//! Nobody promised that server's calls to anyone. Where it does not answer
//! as it did, the conversation stays in the Terminal, and that is said.

mod helpers;

use super::steps;
use crate::antigravity::{COMMANDS, server};
use crate::chat::drive::calls::{Came, Calls, Failed, Place};
use crate::chat::drive::claude::uuid_of;
use crate::chat::drive::follow::said_with;
use crate::chat::drive::join::{AGAIN, AWAY, Elsewhere, NEWEST, Outbox, Reads, ask_there};
use crate::chat::drive::watch::{Told, Watch};
use crate::chat::drive::{Driver, Event, Message, Withdrawn};
use crate::chat::js::{self, J};
use crate::chat::talk::now::WROTE;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::Instant;

/// The calls this makes, and the header that lets them in.
const SERVICE: &str = "exa.language_server_pb.LanguageServerService";
const PASS: &str = "x-codeium-csrf-token";
/// How many of the last steps are read first, and how many at once before
/// those.
const FIRST: usize = 60;
const PAGE: usize = 120;
/// How many sub-agents are listened to, the last of them, and how often one
/// is listened to again whose stream broke.
const KIN: usize = 16;
const TIMES: u32 = 4;

const GONE: &str = "Antigravity’s server does not answer.";
const OTHER: &str = "This version of Antigravity shows its conversation in the Terminal only.";
const ASKS: &str = "Antigravity asks something in the Terminal.";

/// What a call was for.
#[derive(Debug)]
enum For {
    /// A message of the person's, by its uuid.
    Message(String),
    /// An answer to the card of this name.
    Answer(String),
    /// Something they chose: told if it was not taken.
    Choice,
    Models,
    Commands,
}

/// A run of the agent's, from what began it until it has no more to do.
#[derive(Debug)]
struct Turn {
    id: String,
    began: f64,
    told: bool,
    /// When its last step was, and how that says it ended.
    last: f64,
    how: &'static str,
}

impl Turn {
    fn item(&self) -> J {
        J::obj().with("id", named(&self.id)).with("kind", "turn").with("began", self.began)
    }
}

/// How a run is called here.
fn named(run: &str) -> String {
    format!("t-{run}")
}

/// A step that was told.
#[derive(Debug)]
struct Step {
    turn: String,
    /// Its items, by their ids.
    items: Vec<String>,
    /// The cards that were put after it.
    cards: Vec<String>,
}

/// What was told of an item: the whole of one that goes on, and of one that
/// is done only enough to know it again.
#[derive(Debug)]
enum Shown {
    Whole(J),
    Known([u8; 32]),
}

fn mark(item: &J) -> [u8; 32] {
    crate::sys::sha256(item.text().as_bytes())
}

#[derive(Debug)]
struct Ask {
    /// The conversation that asks, and the step there.
    of: String,
    step: usize,
    asks: J,
    /// How many questions of that step were answered before.
    before: usize,
    item: J,
    /// What was answered here.
    sent: Option<J>,
}

/// A sub-agent.
#[derive(Debug)]
struct Kin {
    name: String,
    trajectory: String,
    stream: u64,
}

/// A sub-agent's stream that broke: how often, one time after another, and
/// when it is opened again.
#[derive(Debug)]
struct Broken {
    times: u32,
    again: Instant,
}

#[derive(Debug)]
pub struct Joined {
    watch: Watch,
    told: Told,
    folder: String,
    calls: Option<Calls>,
    /// Since when the server is away, and when it is looked for next.
    away: Option<(Instant, Instant)>,
    /// The call this conversation is told on.
    stream: u64,
    pending: HashMap<u64, For>,
    events: Vec<Event>,
    /// Which line of the conversation counts: another after a rewind.
    trajectory: String,
    /// The first step that was read.
    first: usize,
    steps: BTreeMap<usize, Step>,
    shown: HashMap<String, Shown>,
    turn: Option<Turn>,
    working: bool,
    compacting: bool,
    asks: HashMap<String, Ask>,
    kin: HashMap<String, Kin>,
    /// The step each sub-agent was begun by, and its turn.
    parents: HashMap<String, (String, String)>,
    /// The steps that began some, with those that work.
    helped: HashMap<String, helpers::Helped>,
    /// Sub-agents its steps name, not listened to yet.
    found: Vec<(String, String)>,
    broken: HashMap<String, Broken>,
    out: Outbox<()>,
    /// Every model, as its steps name it and as a person reads it.
    models: HashMap<String, String>,
    model: String,
    commands: Vec<J>,
    elsewhere: Elsewhere,
    context: Option<J>,
    state: J,
    /// How much of the conversation is read as it is joined.
    reads: Reads,
    over: bool,
}

impl Joined {
    /// Joins the conversation the Core `told` of, and `reads` what was said.
    pub fn open(watch: Watch, told: Told, reads: Reads) -> Result<Joined, String> {
        let mut joined = Joined::new(watch, told);
        joined.reads = reads;
        joined.join()?;
        Ok(joined)
    }

    fn new(watch: Watch, told: Told) -> Joined {
        Joined {
            watch,
            folder: told.folder.clone(),
            told,
            calls: None,
            away: None,
            stream: 0,
            pending: HashMap::new(),
            events: Vec::new(),
            trajectory: String::new(),
            first: 0,
            steps: BTreeMap::new(),
            shown: HashMap::new(),
            turn: None,
            working: false,
            compacting: false,
            asks: HashMap::new(),
            kin: HashMap::new(),
            parents: HashMap::new(),
            helped: HashMap::new(),
            found: Vec::new(),
            broken: HashMap::new(),
            out: Outbox::new(),
            models: HashMap::new(),
            model: String::new(),
            commands: Vec::new(),
            elsewhere: Elsewhere::default(),
            context: None,
            state: J::obj(),
            reads: NEWEST,
            over: false,
        }
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Joins the conversation at the server, also again: only what is new
    /// is told then.
    fn join(&mut self) -> Result<(), String> {
        let begun = Instant::now();
        let until = begun + self.reads.join;
        let there = server(self.told.pid).ok_or(GONE)?;
        let mut calls = Calls::new(Place { port: there.port, service: SERVICE, pass: (PASS, there.token) }).map_err(|_| GONE)?;
        let stream = calls.stream("StreamAgentStateUpdates", &listens(&self.told.session, last(FIRST)));
        let models = calls.call("GetAvailableModels", &J::obj());
        let commands = calls.call("GetSlashCommands", &J::obj().with("cascadeId", self.told.session.as_str()));
        let mut early = Vec::new();
        let state = first(&mut calls, stream, &mut early, until)?;
        // It goes on from what is here already, unless it was wound back.
        let same = state.str("trajectoryId") == Some(&self.trajectory);
        let known = if same { self.steps.keys().next_back().map_or(0, |last| last + 1) } else { self.first };
        let mut from = places(&state).first().copied().unwrap_or(0);
        let (mut before, mut count) = (Vec::new(), 0);
        while from > known && count < self.reads.items && calls.read() < self.reads.bytes && begun.elapsed() < self.reads.read {
            let page = J::obj().with("startIndex", from.saturating_sub(PAGE).max(known)).with("endIndexExclusive", from);
            let older = calls.stream("StreamAgentStateUpdates", &listens(&self.told.session, page));
            let Ok(state) = first(&mut calls, older, &mut early, until) else { break };
            calls.end(older);
            let Some(next) = places(&state).first().copied().filter(|next| *next < from) else { break };
            (from, count) = (next, count + PAGE);
            before.push(state);
        }
        if self.trajectory.is_empty() {
            self.first = from;
            if from > 0 {
                self.set(J::obj().with("id", "note-earlier").with("kind", "note").with("tone", "plain").with("text", "What was said before this is in the Terminal."));
            }
        }
        self.calls = Some(calls);
        self.stream = stream;
        self.pending = HashMap::from([(models, For::Models), (commands, For::Commands)]);
        self.away = None;
        self.found.extend(self.kin.drain().map(|(id, kin)| (id, kin.name)));
        self.broken.clear();
        self.trajectory = state.str("trajectoryId").unwrap_or_default().to_owned();
        self.cut(&state);
        for state in before.iter().rev() {
            self.take(state);
        }
        self.update(&state);
        for (id, came) in early {
            self.came(id, came);
        }
        self.give(Instant::now());
        self.tell_state();
        Ok(())
    }

    fn call(&mut self, method: &str, request: &J, what: For) {
        if let Some(calls) = self.calls.as_mut() {
            self.pending.insert(calls.call(method, request), what);
        }
    }

    fn set(&mut self, item: J) {
        self.events.push(Event::Set(item));
    }

    fn note(&mut self, tone: &str, text: &str) {
        let id = format!("note-{}", &crate::chat::journal_id()[..16]);
        self.set(J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text));
    }

    /// What came for a call.
    fn came(&mut self, id: u64, came: Came) {
        if id == self.stream {
            return match came {
                Came::Next(answer) => self.update(answer.get("update").unwrap_or(&J::Null)),
                Came::Over(_) => self.lost(Instant::now()),
            };
        }
        if let Some(kin) = self.kin.iter().find(|(_, kin)| kin.stream == id).map(|(kin, _)| kin.clone()) {
            match came {
                Came::Next(answer) => self.beside(&kin, answer.get("update").unwrap_or(&J::Null)),
                Came::Over(Err(Failed::Lost | Failed::Unreached)) => self.broke(kin, Instant::now()),
                Came::Over(_) => {
                    self.kin.remove(&kin);
                    self.broken.remove(&kin);
                    self.helper_is(&kin, false, None);
                }
            }
            return;
        }
        let (Some(what), Came::Over(answer)) = (self.pending.remove(&id), came) else { return };
        self.answered(what, answer);
    }

    fn answered(&mut self, what: For, answer: Result<J, Failed>) {
        let why = |failed: &Failed| match failed {
            Failed::Refused(why) => format!("Antigravity did not take it: {why}"),
            _ => GONE.to_owned(),
        };
        match (what, answer) {
            (For::Message(uuid), Ok(_)) => {
                self.events.extend(self.out.taken(&uuid));
                self.events.extend(self.out.read_later(&uuid).filter(|_| self.turn.is_some()));
            }
            (For::Message(uuid), Err(Failed::Lost)) => self.events.extend(self.out.unsure(&uuid)),
            (For::Message(uuid), Err(failed)) => self.events.extend(self.out.failed(&uuid, &why(&failed))),
            // Answered there already, or not as it is to be answered: it is
            // open here until the server says otherwise.
            (For::Answer(id), Err(failed)) => {
                if let Some(ask) = self.asks.get_mut(&id) {
                    ask.sent = None;
                    let card = ask.item.clone();
                    self.set(card);
                }
                if !matches!(&failed, Failed::Refused(why) if why.starts_with("input not registered")) {
                    self.note("bad", &why(&failed));
                }
            }
            (For::Choice, Err(failed)) => self.note("bad", &why(&failed)),
            (For::Models, Ok(answer)) => {
                let models = answer.get("response").and_then(|all| all.get("models")).map(J::members).unwrap_or_default();
                self.models = models.iter().filter_map(|(_, model)| Some((model.str("model")?.to_owned(), model.str("displayName")?.to_owned()))).collect();
            }
            (For::Commands, Ok(answer)) => self.commands = answer.arr("commands").to_vec(),
            _ => {}
        }
    }

    /// What goes on in the conversation.
    fn update(&mut self, update: &J) {
        if let Some(line) = update.str("trajectoryId").filter(|line| !line.is_empty()) {
            self.trajectory = line.to_owned();
        }
        self.cut(update);
        self.take(update);
        if let Some(usage) = update.get("contextWindowUsage") {
            self.context = usage.num("maxContextTokens").map(|of| J::obj().with("used", usage.num("estimatedTokensUsed").unwrap_or(0.0)).with("of", of));
        }
        if let Some(status) = update.str("status") {
            self.working = status != "CASCADE_RUN_STATUS_IDLE";
        }
        if !self.working {
            let ended = update.get("executorMetadata").filter(|ended| self.turn.as_ref().is_some_and(|turn| ended.str("executionId") == Some(&turn.id)));
            let how = match ended.and_then(|ended| ended.str("terminationReason")) {
                Some("EXECUTOR_TERMINATION_REASON_USER_CANCELED") => Some("stopped"),
                Some("EXECUTOR_TERMINATION_REASON_ERROR") => Some("failed"),
                _ => None,
            };
            self.ended(how);
            // It is left where it is, in the Terminal as well.
            if how == Some("stopped") && self.out.unread() {
                self.note("plain", "Antigravity reads your last message together with the next one.");
            }
            self.give(Instant::now());
        }
        // Nothing goes on any more, whatever its steps say.
        if update.flag("fullyIdle") {
            self.settle();
        }
        self.listen(Instant::now());
    }

    /// Forgets the steps that are no longer in the conversation: it was
    /// wound back.
    fn cut(&mut self, update: &J) {
        let told = update.get("mainTrajectoryUpdate").and_then(|main| main.get("stepsUpdate"));
        let Some(total) = told.map(|told| told.num("totalLength").unwrap_or(0.0) as usize).filter(|total| *total > 0 || told.is_some_and(|told| told.arr("steps").is_empty())) else { return };
        let cut = self.steps.split_off(&total);
        if cut.is_empty() {
            return;
        }
        let stays: HashSet<&String> = self.steps.values().flat_map(|step| &step.items).collect();
        let mut gone: Vec<String> = cut.values().flat_map(|step| step.items.iter().chain(&step.cards)).filter(|id| !stays.contains(id)).cloned().collect();
        let runs: HashSet<&String> = self.steps.values().map(|step| &step.turn).collect();
        let over: HashSet<&String> = cut.values().map(|step| &step.turn).filter(|run| !runs.contains(run)).collect();
        gone.extend(over.iter().map(|run| named(run)));
        if self.turn.as_ref().is_some_and(|turn| over.contains(&turn.id)) {
            self.turn = None;
        }
        for id in &gone {
            self.shown.remove(id);
            self.asks.remove(id);
            self.helped.remove(id);
        }
        self.events.push(Event::Gone(gone));
    }

    /// Cards nobody can answer any more, of one conversation or of all.
    fn unasked(&mut self, of: Option<&str>) {
        let gone: Vec<String> = self.asks.iter().filter(|(_, ask)| of.is_none_or(|of| ask.of == of)).map(|(id, _)| id.clone()).collect();
        for ask in gone.iter().filter_map(|id| self.asks.remove(id)).filter(|ask| ask.sent.is_none()) {
            self.events.push(Event::Set(ask.item.with("state", "gone")));
        }
    }

    /// The steps an update tells of, each whole.
    fn take(&mut self, update: &J) {
        let steps = update.get("mainTrajectoryUpdate").and_then(|main| main.get("stepsUpdate")).map(|told| told.arr("steps")).unwrap_or_default();
        for (n, step) in places(update).into_iter().zip(steps) {
            // What is before the first is not here.
            if n >= self.first {
                self.step(n, step);
            }
        }
    }

    fn step(&mut self, n: usize, step: &J) {
        let run = step.get("metadata").and_then(|about| about.str("executionId")).unwrap_or_default().to_owned();
        let id = called(n, step);
        let when = steps::at(step, "completedAt").or_else(|| steps::at(step, "createdAt")).unwrap_or_else(js::now_ms);
        let new = self.steps.keys().next_back().is_none_or(|last| n > *last);
        if new && self.turn.as_ref().is_none_or(|turn| turn.id != run) {
            self.ended(None);
            self.turn = Some(Turn { id: run.clone(), began: when, told: false, last: when, how: "done" });
        }
        if let Some(turn) = self.turn.as_mut().filter(|turn| turn.id == run) {
            turn.last = turn.last.max(when);
            turn.how = match steps::state(step) {
                "stopped" => "stopped",
                _ if steps::kind(step) == "ERROR_MESSAGE" => "failed",
                _ => "done",
            };
        }
        let items = match steps::kind(step) {
            "USER_INPUT" if new && steps::compacts(step) => {
                self.compacting = true;
                Vec::new()
            }
            "USER_INPUT" => return self.person(n, step, id, run),
            kind => {
                self.compacting &= kind != "CHECKPOINT" || steps::state(step) != "done";
                steps::items(step, &id, &self.folder)
            }
        };
        if let Some(model) = step.get("metadata").and_then(|about| about.str("generatorModel")).filter(|_| new) {
            self.model = model.to_owned();
        }
        for (kid, _) in steps::kin(step) {
            self.parents.insert(kid, (id.clone(), run.clone()));
        }
        self.found.extend(steps::kin(step));
        let items = items.into_iter().map(|item| {
            // What it means to do is one list for the turn.
            let item = if item.str("kind") == Some("plan") { item.with("id", format!("plan-{run}")) } else { item };
            item.with("turn", named(&run)).with(WROTE, when)
        });
        let mut items: Vec<J> = items.collect();
        // Questions answered before anyone was here.
        let answered = step.arr("completedInteractions").iter().enumerate().filter(|(_, one)| new && one.get("request").is_some_and(|asks| asks.get("askQuestion").is_some()));
        items.extend(answered.filter_map(|(k, one)| {
            let card = steps::card(step, one.get("request")?, &format!("ask-{id}-{k}"), &id, &self.folder)?;
            Some(card.with("state", "answered").with("answer", steps::settled(one.get("response")?)).with("turn", named(&run)))
        }));
        if !steps::kin(step).is_empty() {
            self.helps(&id, when, &mut items);
        }
        self.show(n, run, items);
        let own = self.told.session.clone();
        self.asked(&own, n, step, &id, None);
    }

    /// What a person said: ours is here already, what came from the
    /// Terminal is new. What begins a turn is before it.
    fn person(&mut self, n: usize, step: &J, id: String, run: String) {
        if self.steps.contains_key(&n) {
            return;
        }
        let opens = self.turn.as_ref().is_some_and(|turn| turn.id == run && !turn.told);
        let ours = step.get("userInput").and_then(|said| said.str("clientMessageId")).and_then(|uuid| self.out.found(uuid));
        let mut items = Vec::new();
        if let Some(told) = ours {
            self.events.extend(told);
        } else {
            let user = steps::user(step);
            if user.str("text").is_some_and(|text| !text.is_empty()) || !user.arr("files").is_empty() {
                let user = user.with("id", id.as_str()).with("by", "Terminal");
                items.push(id);
                self.set(if opens { user } else { user.with("turn", named(&run)) });
            }
        }
        self.tell_turn(&run);
        self.steps.insert(n, Step { turn: run, items, cards: Vec::new() });
    }

    /// Tells the turn, if it was not yet.
    fn tell_turn(&mut self, run: &str) {
        if let Some(turn) = self.turn.as_mut().filter(|turn| turn.id == run && !turn.told) {
            turn.told = true;
            let item = turn.item();
            self.set(item);
        }
    }

    /// The turn is over, as its last step says where nothing says it better.
    fn ended(&mut self, how: Option<&'static str>) {
        self.compacting = false;
        let Some(turn) = self.turn.take().filter(|turn| turn.told) else { return };
        let how = how.unwrap_or(turn.how);
        self.set(turn.item().with("end", how).with("ms", (turn.last - turn.began).max(0.0)));
    }

    /// Tells what is new of a step's items.
    fn show(&mut self, n: usize, run: String, items: Vec<J>) {
        let ids: Vec<String> = items.iter().filter_map(|item| item.str("id").map(str::to_owned)).collect();
        let step = self.steps.entry(n).or_insert_with(|| Step { turn: run.clone(), items: Vec::new(), cards: Vec::new() });
        let mut gone = std::mem::replace(&mut step.items, ids);
        gone.retain(|id| !step.items.contains(id));
        if !gone.is_empty() {
            gone.iter().for_each(|id| drop(self.shown.remove(id)));
            self.events.push(Event::Gone(gone));
        }
        for item in items {
            self.tell_turn(&run);
            self.tell(item);
        }
    }

    fn tell(&mut self, item: J) {
        let id = item.str("id").unwrap_or_default().to_owned();
        let mut bare = item.clone();
        bare.remove(crate::chat::pictures::FROM);
        match self.shown.get(&id) {
            Some(Shown::Known(known)) if *known == mark(&bare) => return,
            Some(Shown::Whole(whole)) if *whole == bare => return,
            Some(Shown::Whole(whole)) if let Some((field, more)) = grown(whole, &bare) => {
                self.events.push(Event::Grow { id: id.clone(), field, text: more });
            }
            _ => self.events.push(Event::Set(item)),
        }
        let goes_on = bare.flag("open") || bare.str("state") == Some("doing");
        self.shown.insert(id, if goes_on { Shown::Whole(bare) } else { Shown::Known(mark(&bare)) });
    }

    /// Steps that were at work when its program ended stay so in what it
    /// wrote down. What a sub-agent works on ends as its own conversation
    /// says.
    fn settle(&mut self) {
        let open: Vec<J> = self.shown.iter().filter(|(id, _)| !self.is_helped(id)).filter_map(|(_, shown)| if let Shown::Whole(item) = shown { Some(item.clone()) } else { None }).collect();
        for mut item in open {
            if item.remove("open").is_none() {
                item.set("state", "stopped");
            }
            self.tell(item);
        }
    }

    /// A step asks, or no more: `of` names the conversation it is in, `kin`
    /// the sub-agent whose that is.
    fn asked(&mut self, of: &str, n: usize, step: &J, id: &str, kin: Option<&str>) {
        let asks = step.get("requestedInteraction").filter(|asks| !asks.members().is_empty() && steps::state(step) == "doing");
        let answers = step.arr("completedInteractions");
        let key = format!("ask-{id}-{}", answers.len());
        let over: Vec<String> = self.asks.iter().filter(|(one, ask)| ask.of == of && ask.step == n && (asks.is_none() || **one != key)).map(|(one, _)| one.clone()).collect();
        for one in over {
            let Some(ask) = self.asks.remove(&one) else { continue };
            let answer = answers.get(ask.before).and_then(|done| done.get("response")).map(steps::settled);
            match (answer, ask.sent) {
                // Ours counted.
                (Some(answer), Some(sent)) if answer == steps::settled(&sent) => {}
                (Some(answer), _) => self.set(ask.item.with("state", "answered").with("answer", answer)),
                (None, None) => self.set(ask.item.with("state", "gone")),
                (None, Some(_)) => {}
            }
        }
        let Some(asks) = asks.filter(|_| !self.asks.contains_key(&key)) else { return };
        let mut item = steps::card(step, asks, &key, id, &self.folder).unwrap_or_else(|| ask_there(&key, ASKS));
        if let Some(name) = kin {
            // Its steps are not here.
            item.remove("step");
            let why = item.str("why").map_or_else(String::new, |why| format!("\n{why}"));
            item.set("why", format!("For a sub-agent: {name}{why}"));
            if let Some((helped, _)) = self.parents.get(of).filter(|(step, _)| self.is_helped(step)) {
                item.set("in", helped.as_str());
            }
        }
        // A sub-agent's comes after what was told last.
        let last = self.steps.keys().next_back().copied();
        if let Some(step) = if kin.is_some() { last } else { Some(n) }.and_then(|n| self.steps.get_mut(&n)) {
            step.cards.push(key.clone());
        }
        self.asks.insert(key, Ask { of: of.to_owned(), step: n, asks: asks.clone(), before: answers.len(), item: item.clone(), sent: None });
        self.set(item);
    }

    /// The connection of a sub-agent's stream went, but not the server's: it
    /// is listened to again, after twice as long each time, and no more
    /// where that goes on.
    fn broke(&mut self, kid: String, now: Instant) {
        let name = self.kin.remove(&kid).map(|kin| kin.name).unwrap_or_default();
        // One that held for a while broke for the first time.
        let times = self.broken.get(&kid).filter(|broken| now < broken.again + AWAY).map_or(0, |broken| broken.times);
        if times == TIMES {
            self.broken.remove(&kid);
            return self.helper_is(&kid, false, None);
        }
        self.broken.insert(kid.clone(), Broken { times: times + 1, again: now + AGAIN * (1 << times) });
        self.found.push((kid, name));
    }

    /// Listens to the sub-agents that were begun, the last of them: what
    /// they ask is asked here, too.
    fn listen(&mut self, now: Instant) {
        let Some(calls) = self.calls.as_mut() else { return };
        let mut found = std::mem::take(&mut self.found);
        let mut seen = HashSet::new();
        found.reverse();
        found.retain(|(id, _)| *id != self.told.session && !self.kin.contains_key(id) && seen.insert(id.clone()));
        (self.found, found) = found.into_iter().partition(|(id, _)| self.broken.get(id).is_some_and(|broken| now < broken.again));
        found.truncate(KIN);
        let mut left = Vec::new();
        // Those that work stay the longest.
        let works = |kid: &String| self.parents.get(kid).and_then(|(step, _)| self.helped.get(step)).is_some_and(|helped| helped.by(kid));
        for (id, name) in found.into_iter().rev() {
            while self.kin.len() >= KIN
                && let Some(oldest) = self.kin.iter().min_by_key(|(id, kin)| (works(id), kin.stream)).map(|(id, _)| id.clone())
                && let Some(kin) = self.kin.remove(&oldest)
            {
                calls.end(kin.stream);
                left.push(oldest);
            }
            let stream = calls.stream("StreamAgentStateUpdates", &listens(&id, last(FIRST)));
            self.kin.insert(id, Kin { name, trajectory: String::new(), stream });
        }
        for kid in left {
            self.helper_is(&kid, false, None);
        }
    }

    /// What goes on in a sub-agent's conversation: it may ask.
    fn beside(&mut self, id: &str, update: &J) {
        let Some(kin) = self.kin.get_mut(id) else { return };
        if let Some(line) = update.str("trajectoryId").filter(|line| !line.is_empty()) {
            kin.trajectory = line.to_owned();
        }
        let name = kin.name.clone();
        self.helper_told(id, update);
        let steps = update.get("mainTrajectoryUpdate").and_then(|main| main.get("stepsUpdate")).map(|told| told.arr("steps")).unwrap_or_default();
        for (n, step) in places(update).into_iter().zip(steps) {
            self.found.extend(steps::kin(step));
            let key = format!("{}-{}", &id[..id.len().min(8)], called(n, step));
            // What it made or looked at is in sight under the step that
            // asked it (0.31): its other steps are its own.
            if let Some((parent, run)) = self.parents.get(id).cloned() {
                for item in steps::items(step, &key, &self.folder).into_iter().filter(|item| item.get("pictures").is_some()) {
                    self.tell(item.with("id", format!("{key}-made")).with("in", parent.as_str()).with("turn", named(&run)));
                }
            }
            self.asked(id, n, step, &key, Some(&name));
        }
        if update.flag("fullyIdle") {
            self.unasked(Some(id));
        }
        self.listen(Instant::now());
    }

    /// Gives the server what waits for it.
    fn give(&mut self, now: Instant) {
        if self.away.is_some() || self.calls.is_none() {
            return;
        }
        for going in self.out.next(self.turn.is_none(), now) {
            let name = going.text.trim().strip_prefix('/').and_then(|text| text.split_whitespace().next());
            let command = name.and_then(|name| self.commands.iter().filter_map(|command| command.get("info")).find(|info| info.str("name") == Some(name)));
            let sent = steps::message(&going.text, &going.files, command).with("cascadeId", self.told.session.as_str()).with("clientMessageId", going.uuid.as_str());
            self.call("SendUserCascadeMessage", &sent, For::Message(going.uuid));
        }
    }

    /// A message of the person's that this puts into the conversation.
    fn speak(&mut self, item: J, text: &str) {
        self.set(item.clone());
        self.out.put(uuid_of(&crate::chat::journal_id()), item, text, false, ());
        self.give(Instant::now());
    }

    /// The server went: what it was given and did not say it read may have
    /// arrived, and it is looked for again.
    fn lost(&mut self, now: Instant) {
        (self.calls, self.stream) = (None, 0);
        self.pending.clear();
        self.events.extend(self.out.lost());
        self.unasked(None);
        self.away = Some((self.away.map_or(now, |(since, _)| since), now + AGAIN));
    }

    /// Asks the Core what the Terminal shows: another conversation is another
    /// chat's.
    fn look(&mut self, now: Instant) {
        match self.watch.hear(now) {
            Some(Ok(told)) if (told.pid, &told.session) == (self.told.pid, &self.told.session) => {
                let asks = told.status == "blocked" && self.asks.is_empty() && self.away.is_none();
                self.events.extend(self.elsewhere.tell(asks, ASKS, now));
            }
            Some(_) => self.over = true,
            None => {}
        }
    }

    fn tell_state(&mut self) {
        let mut can = ["images", "queue", "steer"].map(J::from).to_vec();
        can.push(J::from(if self.working { "stop" } else { "compact" }));
        let phase = match self.working {
            true if self.compacting => "compacting",
            true => "working",
            false => "quiet",
        };
        let mut state = J::obj().with("follows", true).with("form", "chat").with("phase", phase).with("can", J::Arr(can));
        // It is chosen in the Terminal: here it is only shown.
        let options = self.models.get(&self.model).map(|name| J::obj().with("id", "model").with("name", "Model").with("value", self.model.as_str()).with("shown", name).with("locked", true).with("choices", J::Arr(Vec::new())));
        state.set("options", J::Arr(options.into_iter().collect()));
        if let Some(context) = &self.context {
            state.set("context", context.clone());
        }
        state.set("background", Some(self.helpers_at_work()).filter(|count| *count > 0).map_or(J::Null, J::from));
        state.set("cut", self.watch.cut_off());
        if state != self.state {
            self.state = state.clone();
            self.events.push(Event::State(state));
        }
    }
}

/// How step `n` is called here: after a rewind another may have its place.
fn called(n: usize, step: &J) -> String {
    let made = step.get("metadata").and_then(|about| about.str("createdAt")).unwrap_or_default();
    format!("s{n}-{}", made.chars().skip(11).filter(char::is_ascii_digit).collect::<String>())
}

/// The last `n` steps, as the server takes it.
fn last(n: usize) -> J {
    J::obj().with("startIndex", -(n as f64))
}

/// Asks for a conversation as it goes on, beginning with these `steps`.
fn listens(conversation: &str, steps: J) -> J {
    // How each answer was asked for of its model is much, and nothing here.
    let none = || J::obj().with("startIndex", 0u64).with("endIndexExclusive", 0u64);
    J::obj()
        .with("conversationId", conversation)
        .with("subscriberId", format!("moonship-{}", &crate::chat::journal_id()[..16]))
        .with("trajectoryVerbosity", "CLIENT_TRAJECTORY_VERBOSITY_FULL")
        .with("initialStepsPageBounds", steps)
        .with("initialGeneratorMetadatasPageBounds", none())
        .with("initialExecutorMetadatasPageBounds", none())
}

/// The first a stream tells. What else comes meanwhile is kept for later.
fn first(calls: &mut Calls, stream: u64, early: &mut Vec<(u64, Came)>, until: Instant) -> Result<J, String> {
    loop {
        match calls.wait(until).ok_or(GONE)? {
            (id, Came::Next(answer)) if id == stream => return answer.get("update").filter(|update| update.get("mainTrajectoryUpdate").is_some()).cloned().ok_or_else(|| OTHER.to_owned()),
            (id, Came::Over(over)) if id == stream => return Err(if matches!(over, Err(Failed::Refused(_))) { OTHER } else { GONE }.to_owned()),
            other => early.push(other),
        }
    }
}

/// Where the steps an update tells of have their places.
fn places(update: &J) -> Vec<usize> {
    let told = update.get("mainTrajectoryUpdate").and_then(|main| main.get("stepsUpdate"));
    told.map(|told| told.arr("indices").iter().filter_map(J::as_num).map(|n| n as usize).collect()).unwrap_or_default()
}

/// What an item has more than before, if that is all that is new of it: its
/// words, or what a command printed.
fn grown(before: &J, now: &J) -> Option<(&'static str, String)> {
    let (before, now) = (before.members(), now.members());
    let same = before.len() == now.len() && before.iter().zip(now).all(|((a, _), (b, _))| a == b);
    let mut new = before.iter().zip(now).filter(|((_, a), (_, b))| a != b).map(|((name, a), (_, b))| (name.as_str(), a, b)).filter(|_| same);
    let (name, a, b) = new.next()?;
    let field = ["text", "out"].into_iter().find(|field| *field == name)?;
    let more = b.as_str()?.strip_prefix(a.as_str()?)?;
    new.next().is_none().then(|| (field, more.to_owned()))
}

impl Driver for Joined {
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    /// What its Terminal shows now, not a moment ago.
    fn serves(&mut self, session: &str) -> bool {
        self.look(Instant::now());
        session == self.told.session && !self.over
    }

    fn over(&self) -> bool {
        self.over
    }

    fn minds(&mut self, at_work: bool) {
        self.watch.minds(at_work);
    }

    fn clients(&mut self, count: usize) {
        self.watch.clients(count);
    }

    fn slept(&mut self) -> Option<(Watch, Told)> {
        let slept = self.watch.slept()?;
        self.lost(Instant::now());
        self.events.extend(self.out.give_back());
        Some(slept)
    }

    /// Joined again as after a server that went: only what is new is told.
    fn woke(&mut self, watch: &mut Watch, told: &Told) -> Result<(), String> {
        self.told.pid = told.pid;
        self.join()?;
        std::mem::swap(&mut self.watch, watch);
        Ok(())
    }

    fn blocked(&self) -> bool {
        false
    }

    fn fds(&self) -> Vec<std::os::fd::RawFd> {
        self.calls.iter().map(Calls::fd).collect()
    }

    fn ready(&mut self, _fd: std::os::fd::RawFd) {
        for (id, came) in self.calls.as_mut().map(Calls::heard).unwrap_or_default() {
            self.came(id, came);
        }
        self.tell_state();
    }

    fn wake(&self) -> Option<Instant> {
        let again = self.found.iter().filter(|_| self.calls.is_some()).filter_map(|(id, _)| self.broken.get(id)).map(|broken| broken.again).min();
        [Some(self.watch.wake()), self.away.map(|(_, next)| next), self.out.wake(), again].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        if self.watch.left(now) && !self.out.under_way() {
            self.over = true;
            return;
        }
        if self.watch.due(now, false) {
            self.look(now);
        }
        if let Some((since, next)) = self.away.filter(|_| !self.over) {
            if now >= since + AWAY {
                self.over = true;
            } else if now >= next && self.join().is_err() {
                self.lost(now);
            }
        }
        self.events.extend(self.out.late(GONE, now));
        self.listen(now);
        self.tell_state();
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn send(&mut self, message: &Message) -> Result<bool, String> {
        let command = message.text.trim().strip_prefix('/').and_then(|text| text.split_whitespace().next());
        if command == Some("compact") {
            self.control("compact", &J::Null)?;
            self.events.push(Event::Gone(vec![message.id.to_owned()]));
            return Ok(false);
        }
        if let Some(command) = command.filter(|command| COMMANDS.contains(command)) {
            return Err(format!("Antigravity takes /{command} in the Terminal only."));
        }
        let item = J::obj().with("id", message.id).with("kind", "user").with("text", message.text).with("files", J::Arr(message.files.to_vec())).with("key", message.key);
        self.out.put(uuid_of(message.key), item, message.text, false, ());
        self.give(Instant::now());
        // Its turn begins when Antigravity says so.
        Ok(false)
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let id = ask.str("id").unwrap_or_default().to_owned();
        if self.away.is_some() {
            return Err(GONE.into());
        }
        let asked = self.asks.get_mut(&id).filter(|asked| asked.sent.is_none()).ok_or("Antigravity no longer waits for this.")?;
        let told = steps::reply(&asked.asks, answer);
        asked.sent = Some(told.clone());
        let (of, step) = (asked.of.clone(), asked.step);
        let line = if of == self.told.session { Some(&self.trajectory) } else { self.kin.get(&of).map(|kin| &kin.trajectory) };
        let mut interaction = J::obj().with("trajectoryId", line.map(String::as_str).unwrap_or_default()).with("stepIndex", step);
        told.members().iter().for_each(|(name, value)| interaction.set(name, value.clone()));
        self.call("HandleCascadeUserInteraction", &J::obj().with("cascadeId", of).with("interaction", interaction), For::Answer(id));
        if let Some(words) = answer.str("words").map(str::trim).filter(|words| !words.is_empty()) {
            // Those that go with a no are read with it.
            if told.get("permission").is_some_and(|told| told.get("userDenyInstruction").is_some()) {
                self.set(said_with(ask, words, "sent"));
            } else {
                self.speak(said_with(ask, words, "sending"), words);
            }
        }
        Ok(true)
    }

    fn withdraw(&mut self, id: &str) -> Withdrawn {
        // Stopped, it keeps what it was given for the next turn.
        self.out.withdraw(id, Withdrawn::No)
    }

    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        if !self.working {
            return Err("Antigravity has nothing to stop.".into());
        }
        self.call("CancelCascadeInvocation", &J::obj().with("cascadeId", self.told.session.as_str()), For::Choice);
        Ok(())
    }

    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Err("Do it in the Terminal.".into())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Antigravity has nothing to do about this here.".into())
    }

    fn commands(&mut self) -> J {
        let command = |command: &J| {
            let name = command.get("info")?.str("name").filter(|name| !COMMANDS.contains(name))?;
            Some(J::obj().with("name", format!("/{name}")).with("about", command.str("description").unwrap_or_default()).with("hint", ""))
        };
        J::Arr(self.commands.iter().filter_map(command).collect())
    }

    fn control(&mut self, what: &str, _request: &J) -> Result<(), String> {
        match what {
            "compact" if self.working => Err("Compact once it is quiet.".into()),
            "compact" if self.away.is_some() => Err(GONE.into()),
            "compact" => {
                let info = self.commands.iter().filter_map(|command| command.get("info")).find(|info| info.str("name") == Some("compact"));
                let sent = steps::message("/compact", &[], Some(info.ok_or("Do it in the Terminal.")?)).with("cascadeId", self.told.session.as_str());
                self.call("SendUserCascadeMessage", &sent, For::Choice);
                Ok(())
            }
            _ => Err("Do it in the Terminal.".into()),
        }
    }
}
