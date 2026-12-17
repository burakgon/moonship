//! The conversation a Codex in a Terminal has, shown as a chat without
//! stopping it (ADR 0023). Every Codex of a user speaks with one server in
//! the background, and this joins the Terminal's conversation there as one
//! more client: what is said and done comes to both as it happens, and what
//! a person says, answers or chooses in the chat is so in the Terminal, too.
//! Nothing is typed there.

use super::items;
use crate::chat::drive::claude::uuid_of;
use crate::chat::drive::follow::said_with;
use crate::chat::drive::socket::Socket;
use crate::chat::drive::watch::{Told, Watch};
use crate::chat::drive::{Driver, Event, Message};
use crate::chat::js::{self, J};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// How long joining may take, and how much of it reading what was said: a
/// client waits for it.
const JOIN: Duration = Duration::from_millis(2500);
const READ: Duration = Duration::from_millis(1200);
/// How much of a long conversation is read, from its end: this many items,
/// or this many bytes of them.
const ITEMS: usize = 3000;
const BYTES: usize = 24 << 20;
/// How many turns and items the server tells of at once, at most.
const PAGE: usize = 100;
/// How many of the server's other conversations are looked through for
/// sub-agents of this one.
const KIN: usize = 64;
/// How soon and for how long the server is looked for once it went: Codex
/// starts it anew, as for an update.
const AGAIN: Duration = Duration::from_millis(500);
const AWAY: Duration = Duration::from_secs(20);
/// How long a message may wait for the server to say that it has it.
const HEARD: Duration = Duration::from_secs(20);
/// How long the Terminal asks something this chat knows nothing of before a
/// card says so: its Status comes a moment after what the server tells.
const ASKS: Duration = Duration::from_secs(1);

const GONE: &str = "Codex’s server does not answer.";
/// One that was started to run without the server, where another runs.
const ALONE: &str = "This Codex runs by itself, so its conversation is in the Terminal only.";
const OLD: &str = "This version of Codex shows its conversation in the Terminal only. Update Codex to see it here.";
/// What Codex's own program sends for a yes to its plan.
const IMPLEMENT: &str = "Implement the plan.";
/// Commands of that program, which the server knows nothing of.
const COMMANDS: [&str; 34] = [
    "agent", "approvals", "apps", "archive", "clear", "cloud", "collab", "copy", "diff", "exit", "experimental", "fast", "feedback", "fork", "goal", "init", "logout", "mcp", "memories", "mention",
    "model", "new", "permissions", "personality", "plan", "plugins", "ps", "quit", "rename", "resume", "review", "side", "status", "theme",
];

/// What a request of ours was for.
#[derive(Debug)]
enum For {
    /// A message of the person's, by its uuid.
    Message(String),
    /// Something they chose: told if it was not taken.
    Choice,
    Models,
    /// Whether another conversation that asks is a sub-agent's of this one.
    Whose(Beside),
    Rest,
}

/// What another conversation the server has open asks.
#[derive(Debug)]
struct Beside {
    thread: String,
    /// The sub-agent's name, once it was told.
    name: Option<String>,
    request: J,
    method: String,
    params: J,
}

/// A turn as it is told: the message that opened it comes first.
#[derive(Debug)]
struct Turn {
    /// Codex's id.
    id: String,
    began: f64,
    told: bool,
    /// How it ended, with its length, when that is known already.
    ended: Option<(&'static str, f64)>,
}

impl Turn {
    fn item(&self) -> J {
        let item = J::obj().with("id", named(&self.id)).with("kind", "turn").with("began", self.began);
        match self.ended {
            Some((end, ms)) => item.with("end", end).with("ms", ms),
            None => item,
        }
    }
}

/// How a turn of Codex's is called here.
fn named(turn: &str) -> String {
    format!("t-{}", items::id(turn))
}

/// A message of the person's on its way.
#[derive(Debug)]
struct Out {
    item: J,
    text: String,
    since: Instant,
    /// Whether the server was given it, and whether it has it.
    given: bool,
    there: bool,
    /// It goes once no turn runs.
    after: bool,
    /// The mode it begins its turn in.
    mode: Option<&'static str>,
}

#[derive(Debug)]
struct Ask {
    /// The server's request, or none for the card under a plan.
    request: Option<J>,
    method: String,
    params: J,
    item: J,
}

/// An item that goes on.
#[derive(Debug)]
struct Open {
    /// Codex's, as it began.
    item: J,
    turn: String,
    began: f64,
    told: bool,
}

#[derive(Debug)]
pub struct Joined {
    watch: Watch,
    told: Told,
    folder: String,
    socket: Option<Socket>,
    /// Since when the server is away, and when it is looked for next.
    away: Option<(Instant, Instant)>,
    next: u64,
    pending: HashMap<u64, For>,
    /// What came while something else was waited for.
    early: Vec<J>,
    /// How many bytes came.
    read: usize,
    events: Vec<Event>,
    turn: Option<Turn>,
    /// The turn that ran when the server went.
    here: Option<String>,
    /// Turns that ended.
    over_turns: HashSet<String>,
    active: bool,
    compacting: bool,
    /// It said why it goes slower: shown until the next thing it does.
    trouble: bool,
    open: HashMap<String, Open>,
    /// The last plan, if nothing came after it.
    planned: bool,
    asks: HashMap<String, Ask>,
    /// The conversations of its sub-agents, with the name of each.
    kin: HashMap<String, String>,
    /// The edits they make, while they do.
    edits: HashMap<String, J>,
    out: HashMap<String, Out>,
    models: Vec<J>,
    model: String,
    effort: String,
    mode: String,
    /// How much it thinks in its default mode, which another keeps to itself.
    base: J,
    /// Since when its Terminal asks something this chat shows no card for,
    /// and the card that says so.
    elsewhere: Option<(Instant, Option<J>)>,
    context: Option<J>,
    state: J,
    over: bool,
    notes: u64,
}

impl Joined {
    /// Joins the conversation the Core `told` of, and reads what was said.
    pub fn open(watch: Watch, told: Told) -> Result<Joined, String> {
        let mut joined = Joined {
            watch,
            folder: told.folder.clone(),
            told,
            socket: None,
            away: None,
            next: 0,
            pending: HashMap::new(),
            early: Vec::new(),
            read: 0,
            events: Vec::new(),
            turn: None,
            here: None,
            over_turns: HashSet::new(),
            active: false,
            compacting: false,
            trouble: false,
            open: HashMap::new(),
            planned: false,
            asks: HashMap::new(),
            kin: HashMap::new(),
            edits: HashMap::new(),
            out: HashMap::new(),
            models: Vec::new(),
            model: String::new(),
            effort: String::new(),
            mode: String::new(),
            base: J::Null,
            elsewhere: None,
            context: None,
            state: J::obj(),
            over: false,
            notes: 0,
        };
        joined.join()?;
        Ok(joined)
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Joins the conversation at the server, also again: what it was not
    /// told yet comes first, then what goes on.
    fn join(&mut self) -> Result<(), String> {
        let begun = Instant::now();
        let until = begun + JOIN;
        let path = crate::codex::server(self.told.pid).ok_or(GONE)?;
        self.socket = Some(Socket::connect(&path).map_err(|_| GONE)?);
        (self.pending, self.early) = (HashMap::new(), Vec::new());
        let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", env!("CARGO_PKG_VERSION"));
        self.exchange("initialize", J::obj().with("clientInfo", info).with("capabilities", J::obj().with("experimentalApi", true)), until)?;
        self.say(&J::obj().with("method", "initialized"));
        // One the server does not have open goes on elsewhere: opened here,
        // two would write it.
        let open = self.exchange("thread/loaded/list", J::obj(), until)?;
        if !open.arr("data").iter().any(|id| id.as_str() == Some(&self.told.session)) {
            return Err(ALONE.into());
        }
        let joined = self.exchange("thread/resume", self.thread().with("excludeTurns", true), until)?;
        let thread = joined.get("thread").cloned().unwrap_or_default();
        self.folder = thread.str("cwd").map_or_else(|| std::mem::take(&mut self.folder), str::to_owned);
        self.active = thread.get("status").and_then(|s| s.str("type")) == Some("active");
        self.chosen(&joined, joined.str("reasoningEffort"));
        if self.mode == "plan" && self.base == J::Null {
            let config = self.exchange("config/read", J::obj().with("cwd", self.folder.as_str()), until)?;
            self.base = config.get("config").and_then(|config| config.get("model_reasoning_effort")).cloned().unwrap_or_default();
        }
        let (mut items, mut cursor, before) = (Vec::new(), J::Null, self.read);
        let again = !self.over_turns.is_empty() || self.here.is_some();
        loop {
            let page = self.exchange("thread/items/list", self.thread().with("limit", PAGE).with("sortDirection", "desc").with("cursor", cursor), until).map_err(|why| if why == GONE { why } else { OLD.into() })?;
            // Joined again, what comes before the turns that had ended is here.
            let known = again && page.arr("data").iter().any(|entry| entry.str("turnId").is_some_and(|turn| self.over_turns.contains(turn)));
            items.extend(page.arr("data").iter().cloned());
            cursor = page.get("nextCursor").cloned().unwrap_or_default();
            if cursor == J::Null || known || items.len() >= ITEMS || self.read - before >= BYTES || begun.elapsed() >= READ {
                break;
            }
        }
        if cursor != J::Null && !again {
            self.note("earlier", "plain", "What was said before this is in the Terminal.");
        }
        // Their turns: how each ended.
        let first = items.last().and_then(|entry| entry.str("turnId")).map(str::to_owned);
        let (mut turns, mut cursor) = (Vec::new(), J::Null);
        loop {
            let page = self.exchange("thread/turns/list", self.thread().with("limit", PAGE).with("itemsView", "notLoaded").with("sortDirection", "desc").with("cursor", cursor), until)?;
            turns.extend(page.arr("data").iter().cloned());
            cursor = page.get("nextCursor").cloned().unwrap_or_default();
            if cursor == J::Null || page.arr("data").iter().any(|turn| turn.str("id") == first.as_deref()) {
                break;
            }
        }
        self.history(&turns, items);
        self.here = None;
        self.call("model/list", J::obj(), For::Models);
        self.join_kin(open.arr("data"), until);
        self.away = None;
        for message in std::mem::take(&mut self.early) {
            self.hear(&message);
        }
        self.offer_plan();
        self.give(Instant::now());
        self.tell_state();
        Ok(())
    }

    /// Joins the sub-agents that are at work already, of the conversations
    /// the server has `open`: what they ask is asked here, too. Those begun
    /// later tell by themselves.
    fn join_kin(&mut self, open: &[J], until: Instant) {
        let mut others = Vec::new();
        for id in open.iter().filter_map(J::as_str).take(KIN) {
            if id == self.told.session {
                continue;
            }
            let Ok(read) = self.exchange("thread/read", J::obj().with("threadId", id), until) else { return };
            others.extend(read.get("thread").cloned());
        }
        while let Some(at) = others.iter().position(|thread| parent(thread).is_some_and(|of| of == self.told.session || self.kin.contains_key(of))) {
            let thread = others.swap_remove(at);
            let id = thread.str("id").unwrap_or_default().to_owned();
            if thread.get("status").and_then(|s| s.str("type")) == Some("active") {
                let _ = self.exchange("thread/resume", J::obj().with("threadId", id.as_str()).with("excludeTurns", true), until);
            }
            self.kin.insert(id, nick(&thread));
        }
    }

    fn thread(&self) -> J {
        J::obj().with("threadId", self.told.session.as_str())
    }

    fn say(&mut self, message: &J) -> bool {
        self.socket.as_ref().is_some_and(|socket| socket.say(&message.text()))
    }

    fn call(&mut self, method: &str, params: J, what: For) -> u64 {
        self.next += 1;
        self.pending.insert(self.next, what);
        self.say(&J::obj().with("id", self.next).with("method", method).with("params", params));
        self.next
    }

    /// What has come since, each a message.
    fn heard(&mut self) -> Vec<J> {
        let Some(socket) = self.socket.as_mut() else { return Vec::new() };
        let mut lines = socket.whole();
        if lines.is_empty() {
            lines = socket.read();
        }
        self.read += lines.iter().map(String::len).sum::<usize>();
        lines.iter().filter_map(|line| J::parse_agent(line)).collect()
    }

    /// Asks and waits for the answer, until `until`: what comes meanwhile is
    /// heard later.
    fn exchange(&mut self, method: &str, params: J, until: Instant) -> Result<J, String> {
        let id = self.call(method, params, For::Rest) as f64;
        self.pending.remove(&self.next);
        loop {
            let mut answer = None;
            for message in self.heard() {
                if message.get("method").is_none() && message.num("id") == Some(id) {
                    answer = Some(message);
                } else {
                    self.early.push(message);
                }
            }
            if let Some(answer) = answer {
                return match answer.get("error") {
                    Some(error) => Err(error.str("message").unwrap_or(GONE).to_owned()),
                    None => Ok(answer.get("result").cloned().unwrap_or_default()),
                };
            }
            if self.socket.as_ref().is_none_or(Socket::gone) || Instant::now() >= until {
                return Err(GONE.into());
            }
        }
    }

    fn note(&mut self, id: &str, tone: &str, text: &str) {
        self.set(J::obj().with("id", format!("note-{id}")).with("kind", "note").with("tone", tone).with("text", text));
    }

    fn set(&mut self, item: J) {
        self.events.push(Event::Set(item));
    }

    /// Tells what was said until now, from its `entries`, the last first.
    fn history(&mut self, turns: &[J], entries: Vec<J>) {
        let turns: HashMap<&str, &J> = turns.iter().filter_map(|turn| Some((turn.str("id")?, turn))).collect();
        let mut failed: Option<(String, String)> = None;
        // What goes on in the background past its turn.
        let behind = entries.iter().any(|e| e.get("item").is_some_and(|i| i.str("status") == Some("inProgress")));
        let behind: Vec<String> = match behind {
            true => self.exchange("thread/backgroundTerminals/list", self.thread(), Instant::now() + Duration::from_millis(300)).map(|all| all.arr("data").iter().filter_map(|t| t.str("itemId")).map(str::to_owned).collect()).unwrap_or_default(),
            false => Vec::new(),
        };
        // Joined again, a turn that ended meanwhile does so here, after what
        // was said in it.
        let mut closes: Option<J> = None;
        for entry in entries.into_iter().rev() {
            let (Some(id), Some(item)) = (entry.str("turnId"), entry.get("item")) else { continue };
            if self.over_turns.contains(id) && self.turn.as_ref().is_none_or(|turn| turn.id != id) {
                // Told already, but for what went on past it.
                if item.str("id").is_some_and(|id| self.open.contains_key(id)) && item.str("status") != Some("inProgress") {
                    self.done(&item.clone(), id);
                }
                continue;
            }
            if self.turn.as_ref().is_none_or(|turn| turn.id != id) {
                if let Some((turn, why)) = failed.take() {
                    self.note(&turn, "bad", &why);
                }
                let turn = turns.get(id).copied().cloned().unwrap_or_default();
                let runs = self.active && turn.str("status") == Some("inProgress");
                let began = item.num("startedAtMs").or_else(|| entry.num("startedAtMs")).or_else(|| Some(turn.num("startedAt")? * 1000.0)).unwrap_or_else(js::now_ms);
                let mut how = None;
                if !runs {
                    let (end, why) = items::ended(&turn);
                    let end = if turn.str("status").is_none_or(|s| s == "inProgress") { "unknown" } else { end };
                    failed = why.filter(|_| end == "failed").map(|why| (id.to_owned(), why));
                    how = Some((end, turn.num("durationMs").unwrap_or(0.0)));
                    self.over_turns.insert(id.to_owned());
                }
                // Joined again, a turn that was here goes on from what is.
                let now = Turn { id: id.to_owned(), began, told: self.here.as_deref() == Some(id), ended: how };
                let ended = (now.told && now.ended.is_some()).then(|| now.item());
                self.events.extend(std::mem::replace(&mut closes, ended).map(Event::Set));
                self.turn = Some(now);
            }
            let goes_on = item.str("status") == Some("inProgress");
            let runs = self.turn.as_ref().is_some_and(|turn| turn.ended.is_none());
            if goes_on && !runs && item.str("id").is_some_and(|i| behind.iter().any(|b| b == i)) {
                self.began(item.clone(), id);
                self.behind(Some(id));
            } else if goes_on && runs {
                self.began(item.clone(), id);
            } else {
                let mut item = item.clone();
                if goes_on {
                    item.set("status", "completed");
                }
                self.done(&item, id);
            }
        }
        if let Some((turn, why)) = failed {
            self.note(&turn, "bad", &why);
        }
        self.events.extend(closes.map(Event::Set));
        if self.turn.as_ref().is_some_and(|turn| turn.ended.is_some()) {
            self.turn = None;
        }
    }

    /// Tells the turn, if it was not yet: after the message that opened it.
    fn tell_turn(&mut self, turn: &str) {
        let Some(now) = self.turn.as_mut().filter(|now| now.id == turn && !now.told) else { return };
        now.told = true;
        let item = now.item();
        self.set(item);
    }

    /// What a person said: ours is here already, what came from the Terminal
    /// is new.
    fn person(&mut self, item: &J, turn: &str) {
        let opens = self.turn.as_ref().is_some_and(|now| now.id == turn && !now.told);
        let ours = item.str("clientId").and_then(|uuid| self.out.get_mut(uuid));
        if let Some(ours) = ours {
            if !std::mem::replace(&mut ours.there, true) {
                let id = ours.item.str("id").unwrap_or_default().to_owned();
                self.events.push(Event::Sent(id));
            }
        } else {
            let mut user = items::user(item);
            if user.str("text").is_none_or(str::is_empty) && user.arr("files").is_empty() {
                return;
            }
            user.set("id", items::id(item.str("id").unwrap_or_default()));
            user.set("by", "Terminal");
            if !opens {
                user.set("turn", named(turn));
            }
            self.set(user);
        }
        self.tell_turn(turn);
    }

    /// An item of Codex's that is done.
    fn done(&mut self, item: &J, turn: &str) {
        let id = item.str("id").unwrap_or_default();
        let open = self.open.remove(id);
        if item.str("type") == Some("userMessage") {
            self.planned = false;
            return self.person(item, turn);
        }
        self.planned = item.str("type") == Some("plan");
        self.compacting &= item.str("type") != Some("contextCompaction");
        let shown = items::item(item, true, &self.folder);
        self.tell_turn(turn);
        match shown {
            Some(mut shown) => {
                shown.set("turn", named(turn));
                // A command that went on past its turn.
                if let Some(open) = open.filter(|open| open.item.flag("behind")) {
                    shown.set("background", true);
                    shown.set("began", open.began);
                }
                self.set(shown);
            }
            None if open.is_some_and(|open| open.told) => self.events.push(Event::Gone(vec![items::id(id)])),
            None => {}
        }
    }

    /// An item of Codex's that begins.
    fn began(&mut self, item: J, turn: &str) {
        let id = item.str("id").unwrap_or_default().to_owned();
        if item.str("type") == Some("userMessage") {
            self.planned = false;
            return self.person(&item, turn);
        }
        self.planned = false;
        self.compacting |= item.str("type") == Some("contextCompaction");
        self.tell_turn(turn);
        let mut open = Open { turn: turn.to_owned(), began: item.num("startedAtMs").unwrap_or_else(js::now_ms), told: false, item };
        // Words are told once there are some.
        if let Some(shown) = items::item(&open.item, false, &self.folder).filter(|shown| shown.str("text") != Some("")) {
            open.told = true;
            self.set(shown.with("turn", named(turn)));
        }
        self.open.insert(id, open);
    }

    /// More of an item that goes on.
    fn grows(&mut self, id: &str, field: &'static str, more: &str) {
        if more.is_empty() {
            return;
        }
        if let Some(open) = self.open.get_mut(id).filter(|open| !open.told && field == "text") {
            open.told = true;
            let kind = if open.item.str("type") == Some("reasoning") { "thought" } else { "text" };
            let item = J::obj().with("id", items::id(id)).with("kind", kind).with("text", "").with("open", true).with("turn", named(&open.turn));
            self.set(item);
        }
        self.events.push(Event::Grow { id: items::id(id), field, text: more.to_owned() });
    }

    /// Commands of `turn` that run on when it ends do so in the background.
    fn behind(&mut self, turn: Option<&str>) {
        let mut on = Vec::new();
        for open in self.open.values_mut().filter(|open| turn.is_none_or(|turn| open.turn == turn) && open.item.str("type") == Some("commandExecution") && !open.item.flag("behind")) {
            open.item.set("behind", true);
            if let Some(step) = items::item(&open.item, false, &self.folder) {
                on.push(step.with("turn", named(&open.turn)).with("background", true).with("began", open.began));
            }
        }
        on.into_iter().for_each(|step| self.set(step));
    }

    /// A message of the server's: what goes on, a question, or an answer.
    fn hear(&mut self, message: &J) {
        let params = message.get("params").cloned().unwrap_or_default();
        match (message.get("id"), message.str("method")) {
            (id, Some(method)) => {
                // It tells of every conversation begun while this is here.
                let thread = params.str("threadId").unwrap_or_default().to_owned();
                if thread != self.told.session {
                    return self.beside(thread, id, method, params);
                }
                match id {
                    Some(id) => self.asked(id, method, params, None),
                    None => self.goes_on(method, &params),
                }
            }
            (Some(J::Num(id)), None) => self.answered(*id as u64, message),
            _ => {}
        }
    }

    fn goes_on(&mut self, method: &str, params: &J) {
        let turn = params.str("turnId").unwrap_or_default();
        let id = params.str("itemId").unwrap_or_default();
        let more = params.str("delta").unwrap_or_default();
        if self.trouble && (method.starts_with("item/") || method == "turn/completed") {
            self.trouble = false;
            self.events.push(Event::State(J::obj().with("doing", J::Null)));
        }
        match method {
            "thread/status/changed" => self.active = params.get("status").and_then(|s| s.str("type")) == Some("active"),
            "turn/started" => {
                let id = params.get("turn").and_then(|t| t.str("id")).unwrap_or_default();
                self.active = true;
                if self.turn.as_ref().is_none_or(|now| now.id != id) {
                    self.turn = Some(Turn { id: id.to_owned(), began: js::now_ms(), told: false, ended: None });
                }
                // Whatever was asked of the plan is answered by going on.
                self.put_away_plan();
            }
            "item/started" => self.began(params.get("item").cloned().unwrap_or_default(), turn),
            "item/completed" => self.done(&params.get("item").cloned().unwrap_or_default(), turn),
            "item/agentMessage/delta" | "item/plan/delta" | "item/reasoning/summaryTextDelta" | "item/reasoning/textDelta" => self.grows(id, "text", more),
            "item/reasoning/summaryPartAdded" if params.num("summaryIndex").is_some_and(|n| n > 0.0) && self.open.get(id).is_some_and(|open| open.told) => self.grows(id, "text", "\n\n"),
            "item/commandExecution/outputDelta" => self.grows(id, "out", more),
            "turn/plan/updated" => {
                let state = |step: &J| match step.str("status") {
                    Some("completed") => "done",
                    Some("inProgress" | "in_progress") => "doing",
                    _ => "next",
                };
                let steps: Vec<J> = params.arr("plan").iter().map(|step| J::obj().with("text", step.str("step").unwrap_or_default()).with("state", state(step))).collect();
                self.tell_turn(turn);
                self.set(J::obj().with("id", format!("plan-{}", items::id(turn))).with("kind", "plan").with("steps", J::Arr(steps)).with("turn", named(turn)));
            }
            "turn/completed" => self.completed(params.get("turn").cloned().unwrap_or_default()),
            "thread/tokenUsage/updated" => self.context = items::context(params).or(self.context.take()),
            "thread/settings/updated" => {
                let chosen = params.get("threadSettings").cloned().unwrap_or_default();
                self.chosen(&chosen, chosen.str("effort"));
                self.offer_plan();
            }
            "serverRequest/resolved" => self.resolved(params),
            // What ends the turn is told when it ends.
            "error" if params.flag("willRetry") => {
                let words = params.get("error").and_then(|e| e.str("message")).unwrap_or("Trying again").to_owned();
                self.trouble = true;
                self.events.push(Event::State(J::obj().with("doing", words)));
            }
            "thread/closed" => self.over = true,
            _ => {}
        }
    }

    /// Something that was asked waits no more.
    fn resolved(&mut self, params: &J) {
        let request = params.get("requestId");
        self.pending.retain(|_, what| !matches!(what, For::Whose(beside) if Some(&beside.request) == request));
        let asked = self.asks.iter().find(|(_, ask)| ask.request.is_some() && ask.request.as_ref() == request).map(|(id, _)| id.clone());
        if let Some(ask) = asked.and_then(|id| self.asks.remove(&id)) {
            // Not by this chat: that would have taken it out.
            self.set(ask.item.with("state", "answered").with("answer", J::obj().with("by", "Terminal")));
        }
    }

    /// What `thread` tells, another conversation of the server's: one of a
    /// sub-agent of this one's may ask, and that is told here.
    fn beside(&mut self, thread: String, request: Option<&J>, method: &str, params: J) {
        let edit = params.get("item").filter(|item| item.str("type") == Some("fileChange"));
        let name = edit.and_then(|item| item.str("id")).unwrap_or_default().to_owned();
        match (request, method) {
            (Some(request), _) if self.kin.contains_key(&thread) => {
                let name = self.kin.get(&thread).cloned();
                self.asked(request, method, params, name.as_deref());
            }
            (Some(request), _) => {
                let read = J::obj().with("threadId", thread.as_str());
                let beside = Beside { thread, name: None, request: request.clone(), method: method.to_owned(), params };
                self.call("thread/read", read, For::Whose(beside));
            }
            (None, "item/started") => self.edits.extend(edit.cloned().map(|edit| (name, edit))),
            (None, "item/completed") => drop(self.edits.remove(&name)),
            (None, "serverRequest/resolved") => self.resolved(&params),
            _ => {}
        }
    }

    /// A conversation that asks was read: it is a sub-agent's of this one if
    /// this one, or another sub-agent of it, began it.
    fn whose(&mut self, mut beside: Beside, read: &J) {
        let thread = read.get("thread").cloned().unwrap_or_default();
        let name = beside.name.get_or_insert_with(|| nick(&thread)).clone();
        let Some(of) = parent(&thread) else { return };
        if of == self.told.session || self.kin.contains_key(of) {
            self.kin.insert(beside.thread, name.clone());
            self.asked(&beside.request, &beside.method, beside.params, Some(&name));
        } else {
            self.call("thread/read", J::obj().with("threadId", of), For::Whose(beside));
        }
    }

    fn completed(&mut self, turn: J) {
        let id = turn.str("id").unwrap_or_default().to_owned();
        let (how, why) = items::ended(&turn);
        self.active = false;
        self.compacting = false;
        if self.turn.as_ref().is_none_or(|now| now.id != id) {
            return;
        }
        self.tell_turn(&id);
        // Words it began and left for what it was told meanwhile are not in
        // its conversation.
        let words = |open: &Open| matches!(open.item.str("type"), Some("agentMessage" | "reasoning" | "plan"));
        let left: Vec<String> = self.open.iter().filter(|(_, open)| open.turn == id && open.told && words(open) && how == "done").map(|(id, _)| items::id(id)).collect();
        if !left.is_empty() {
            self.events.push(Event::Gone(left));
        }
        self.behind(Some(&id));
        self.open.retain(|_, open| open.item.flag("behind"));
        if let Some(why) = why {
            self.note(&id, "bad", &why);
        }
        let now = self.turn.take();
        let began = now.map_or_else(js::now_ms, |now| now.began);
        let ms = turn.num("durationMs").unwrap_or_else(|| js::now_ms() - began);
        // Cards a stop closed were answered by nobody.
        if how != "done" {
            self.asks.retain(|_, ask| ask.request.is_none());
        }
        self.over_turns.insert(id.clone());
        self.set(J::obj().with("id", named(&id)).with("kind", "turn").with("began", began).with("end", how).with("ms", ms));
        if how == "done" {
            self.offer_plan();
        }
        self.give(Instant::now());
    }

    /// What Codex works with now, as its server tells it.
    fn chosen(&mut self, settings: &J, effort: Option<&str>) {
        self.model = settings.str("model").unwrap_or_default().to_owned();
        self.effort = effort.unwrap_or_default().to_owned();
        self.mode = settings.get("collaborationMode").and_then(|m| m.str("mode")).unwrap_or("default").to_owned();
        if self.mode != "plan" {
            self.base = effort.map_or(J::Null, J::from);
            self.put_away_plan();
        }
    }

    /// A mode as Codex takes it, with its own words for what that means: it
    /// thinks as much as it did, or in its default mode as much as before
    /// it left that. Without a word on it, Codex would forget the choice.
    fn mode_of(&self, mode: &str) -> J {
        let effort = if mode == "plan" && !self.effort.is_empty() { J::from(self.effort.as_str()) } else { self.base.clone() };
        J::obj().with("mode", mode).with("settings", J::obj().with("model", self.model.as_str()).with("reasoning_effort", effort).with("developer_instructions", J::Null))
    }

    /// Its Terminal asks something no card here is for, as for a sub-agent:
    /// one says where. It goes once the Terminal asks no more.
    fn asks_elsewhere(&mut self, asks: bool, now: Instant) {
        let shown = self.asks.values().any(|ask| ask.request.is_some());
        if !asks || shown || self.away.is_some() {
            if let Some((_, Some(card))) = self.elsewhere.take() {
                self.set(card.with("state", "gone"));
            }
            return;
        }
        let (since, card) = self.elsewhere.get_or_insert((now, None));
        if card.is_none() && now >= *since + ASKS {
            self.notes += 1;
            let item = ask_there(&format!("ask-there-{}-{}", self.notes, &crate::chat::journal_id()[..8]), "Codex asks something in the Terminal.");
            *card = Some(item.clone());
            self.set(item);
        }
    }

    /// Asks whether to start on the plan, as Codex's own program does, when
    /// that is the last thing that was said.
    fn offer_plan(&mut self) {
        let asks = self.asks.values().any(|ask| ask.request.is_none());
        if !self.planned || self.active || self.mode != "plan" || asks {
            return;
        }
        self.notes += 1;
        let item = J::obj()
            .with("id", format!("implement-{}-{}", self.notes, &crate::chat::journal_id()[..8]))
            .with("kind", "ask")
            .with("of", "allow")
            .with("title", "Implement this plan?")
            .with("choices", J::Arr(vec![J::obj().with("id", "implement").with("name", "Implement").with("main", true), J::obj().with("id", "keep").with("name", "Keep Planning").with("no", true)]))
            .with("state", "open");
        self.asks.insert(item.str("id").unwrap_or_default().to_owned(), Ask { request: None, method: String::new(), params: J::Null, item: item.clone() });
        self.set(item);
    }

    /// The card under a plan ends: the conversation went on without it.
    fn put_away_plan(&mut self) {
        let card = self.asks.iter().find(|(_, ask)| ask.request.is_none()).map(|(id, _)| id.clone());
        if let Some(ask) = card.and_then(|id| self.asks.remove(&id)) {
            self.set(ask.item.with("state", "gone"));
        }
    }

    /// Closes the same question of Codex's own program, if the Terminal
    /// shows it: a yes there later would start on the plan again.
    fn close_question(&mut self) {
        let shows = crate::screen_of(&self.watch.terminal.to_string()).is_ok_and(|screen| screen.rows().iter().any(|row| row.trim() == "Implement this plan?"));
        if shows {
            let session = self.told.session.clone();
            self.watch.write(b"\x1b", |told| told.session == session);
        }
    }

    /// Codex asks: a card, or word that its own program asks something this
    /// chat does not know. An answer goes to both, the first counts, so that
    /// nothing is answered here for a person. `kin` names the sub-agent that
    /// asks, if one does.
    fn asked(&mut self, request: &J, method: &str, params: J, kin: Option<&str>) {
        // Answered by the program that gave Codex the tool.
        if matches!(method, "item/tool/call" | "account/chatgptAuthTokens/refresh" | "attestation/generate" | "currentTime/read") {
            return;
        }
        let key = match request {
            J::Num(n) => format!("ask-{n}"),
            other => format!("ask-{}", items::id(other.as_str().unwrap_or_default())),
        };
        let change = params.str("itemId").and_then(|id| self.open.get(id).map(|open| &open.item).or_else(|| self.edits.get(id))).and_then(|item| items::item(item, false, &self.folder));
        let mut item = items::card(&key, method, &params, change.as_ref()).unwrap_or_else(|| {
            let what = params.arr("questions").first().and_then(|q| q.str("question")).or_else(|| params.str("message"));
            ask_there(&key, what.unwrap_or("Codex asks something in the Terminal."))
        });
        if let Some(name) = kin {
            // Its steps are not here. And Codex's own program keeps asking
            // what was answered elsewhere for a sub-agent: it is answered
            // there.
            item.remove("step");
            item.remove("questions");
            let why = item.str("why").map_or_else(String::new, |why| format!("\n{why}"));
            item.set("why", format!("For a sub-agent: {name}{why}"));
            item = only_there(item.with("of", "allow"));
        }
        self.asks.insert(key, Ask { request: Some(request.clone()), method: method.to_owned(), params, item: item.clone() });
        self.set(item);
    }

    fn answered(&mut self, id: u64, message: &J) {
        let error = message.get("error").map(|e| e.str("message").unwrap_or("It did not say why.").to_owned());
        match (self.pending.remove(&id), error) {
            (Some(For::Whose(beside)), None) => self.whose(beside, message.get("result").unwrap_or(&J::Null)),
            (Some(For::Models), None) => self.models = message.get("result").map(|r| r.arr("data").to_vec()).unwrap_or_default(),
            (Some(For::Message(uuid)), Some(why)) => self.fail(&uuid, &format!("Codex did not take it: {why}")),
            (Some(For::Choice), Some(why)) => {
                self.notes += 1;
                let id = format!("{}-{}", self.notes, &crate::chat::journal_id()[..8]);
                self.note(&id, "bad", &format!("Codex did not take it: {why}"));
            }
            _ => {}
        }
    }

    fn fail(&mut self, uuid: &str, why: &str) {
        if let Some(out) = self.out.remove(uuid).filter(|out| !out.there) {
            self.set(out.item.with("state", "failed").with("why", why));
        }
    }

    /// Gives the server what waits for it: a message read in a turn that
    /// runs, or beginning one.
    fn give(&mut self, now: Instant) {
        if self.away.is_some() || self.socket.is_none() {
            return;
        }
        let idle = self.turn.is_none();
        let mut go = Vec::new();
        for (uuid, out) in self.out.iter_mut().filter(|(_, out)| !out.given && (idle || !out.after)) {
            (out.given, out.since) = (true, now);
            let input = items::input(&out.text, out.item.arr("files"), false);
            let params = J::obj().with("threadId", self.told.session.as_str()).with("clientUserMessageId", uuid.as_str()).with("input", input);
            go.push((uuid.clone(), params, out.mode));
        }
        for (uuid, mut params, mode) in go {
            if let Some(mode) = mode {
                params.set("collaborationMode", self.mode_of(mode));
            }
            self.call("turn/start", params, For::Message(uuid));
        }
    }

    /// A message of the person's that this puts into the conversation.
    fn speak(&mut self, item: J, text: &str, after: bool, mode: Option<&'static str>) {
        let uuid = uuid_of(&crate::chat::journal_id());
        self.set(item.clone());
        self.out.insert(uuid, Out { item, text: text.to_owned(), since: Instant::now(), given: false, there: false, after, mode });
        self.give(Instant::now());
    }

    /// The server went: what it was given and did not say it has may have
    /// arrived, and it is looked for again.
    fn lost(&mut self, now: Instant) {
        self.socket = None;
        self.pending.clear();
        self.here = self.turn.take().filter(|turn| turn.told).map(|turn| turn.id).or(self.here.take());
        for out in self.out.values_mut().filter(|out| out.given && !out.there) {
            // It is `sent` once it is found in the conversation.
            let id = out.item.str("id").unwrap_or_default().to_owned();
            self.events.push(Event::Unsure(id));
        }
        for (_, ask) in self.asks.drain() {
            self.events.push(Event::Set(ask.item.with("state", "gone")));
        }
        self.away.get_or_insert((now, now));
        if let Some((_, next)) = self.away.as_mut() {
            *next = now + AGAIN;
        }
    }

    fn tell_state(&mut self) {
        let mut can = ["images", "queue", "steer"].map(J::from).to_vec();
        can.push(J::from(if self.active { "stop" } else { "compact" }));
        let phase = match self.active {
            true if self.compacting => "compacting",
            true => "working",
            false => "quiet",
        };
        let mut options = items::options(&self.models, &self.model, &self.effort);
        let choice = |id: &str, name: &str, about: &str| J::obj().with("id", id).with("name", name).with("about", about);
        let modes = vec![choice("default", "Default", "Does what you ask"), choice("plan", "Plan", "Plans first and changes nothing")];
        options.push(J::obj().with("id", "mode").with("name", "Mode").with("value", self.mode.as_str()).with("shown", if self.mode == "plan" { "Plan" } else { "Default" }).with("choices", J::Arr(modes)));
        let mut state = J::obj().with("follows", true).with("form", "chat").with("phase", phase).with("can", J::Arr(can)).with("options", J::Arr(options));
        if let Some(context) = &self.context {
            state.set("context", context.clone());
        }
        if state.text() != self.state.text() {
            self.state = state.clone();
            self.events.push(Event::State(state));
        }
    }
}

/// The conversation that began `thread`, a sub-agent's.
fn parent(thread: &J) -> Option<&str> {
    let spawned = || thread.get("source")?.get("subAgent")?.get("thread_spawn")?.str("parent_thread_id");
    thread.str("parentThreadId").or_else(spawned)
}

/// What a sub-agent is called.
fn nick(thread: &J) -> String {
    thread.str("agentNickname").or_else(|| thread.str("name")).unwrap_or("it has no name").to_owned()
}

/// The card of something Codex asks in its Terminal.
fn ask_there(id: &str, title: &str) -> J {
    only_there(J::obj().with("id", id).with("kind", "ask").with("state", "open").with("of", "allow").with("title", title))
}

/// A card that is answered in the Terminal only.
fn only_there(card: J) -> J {
    card.with("choices", J::Arr(Vec::new())).with("action", J::obj().with("id", "terminal").with("name", "Show Terminal"))
}

impl Driver for Joined {
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    fn serves(&mut self, session: &str) -> bool {
        session == self.told.session && !self.over
    }

    fn over(&self) -> bool {
        self.over
    }

    fn clients(&mut self, count: usize) {
        self.watch.clients(count);
    }

    fn blocked(&self) -> bool {
        false
    }

    fn fds(&self) -> Vec<std::os::fd::RawFd> {
        self.socket.iter().map(Socket::fd).collect()
    }

    fn ready(&mut self, _fd: std::os::fd::RawFd) {
        for message in self.heard() {
            self.hear(&message);
        }
        if self.socket.as_ref().is_some_and(Socket::gone) {
            self.lost(Instant::now());
        }
        self.tell_state();
    }

    fn wake(&self) -> Option<Instant> {
        let waits = self.out.values().filter(|out| !out.there).map(|out| out.since + HEARD).min();
        [Some(self.watch.wake()), self.away.map(|(_, next)| next), waits].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        if self.watch.left(now) && self.out.values().all(|out| out.there) {
            self.over = true;
            return;
        }
        if self.watch.due(now, false) {
            match self.watch.hear(now) {
                // Another conversation is another chat's.
                Some(Ok(told)) if (told.pid, &told.session) != (self.told.pid, &self.told.session) => self.over = true,
                Some(Ok(told)) => self.asks_elsewhere(told.status == "blocked", now),
                Some(Err(_)) => self.over = true,
                None => {}
            }
        }
        if let Some((since, next)) = self.away.filter(|_| !self.over) {
            if now >= since + AWAY {
                self.over = true;
            } else if now >= next && self.join().is_err() {
                self.lost(now);
            }
        }
        let late: Vec<(String, bool)> = self.out.iter().filter(|(_, out)| !out.there && now >= out.since + HEARD).map(|(uuid, out)| (uuid.clone(), out.given)).collect();
        for (uuid, given) in late {
            if !given {
                self.fail(&uuid, GONE);
            } else if let Some(out) = self.out.remove(&uuid) {
                self.events.push(Event::Unsure(out.item.str("id").unwrap_or_default().to_owned()));
            }
        }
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
            return Err(format!("Codex takes /{command} in the Terminal only."));
        }
        let item = J::obj().with("id", message.id).with("kind", "user").with("text", message.text).with("files", J::Arr(message.files.to_vec())).with("key", message.key);
        let out = Out { item, text: message.text.to_owned(), since: Instant::now(), given: false, there: false, after: false, mode: None };
        self.out.insert(uuid_of(message.key), out);
        self.give(Instant::now());
        // Its turn begins when Codex says so.
        Ok(false)
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let id = ask.str("id").unwrap_or_default();
        if self.away.is_some() {
            return Err(GONE.into());
        }
        let asked = self.asks.remove(id).ok_or("Codex no longer waits for this.")?;
        let words = answer.str("words").map(str::trim).filter(|words| !words.is_empty()).map(str::to_owned);
        let mut after = false;
        match &asked.request {
            Some(request) => {
                let told = items::reply(&asked.method, &asked.params, answer);
                // That ends the turn: the words begin the next.
                after = told.str("decision") == Some("cancel");
                self.say(&J::obj().with("id", request.clone()).with("result", told));
            }
            None => {
                self.planned = false;
                self.close_question();
                if answer.str("choice") == Some("implement") {
                    let item = said_with(ask, words.as_deref().unwrap_or(IMPLEMENT), "sending");
                    let text = words.map_or_else(|| IMPLEMENT.to_owned(), |words| format!("{IMPLEMENT}\n\n{words}"));
                    self.speak(item, &text, false, Some("default"));
                    return Ok(true);
                }
            }
        }
        if let Some(words) = words {
            self.speak(said_with(ask, &words, "sending"), &words, after, None);
        }
        Ok(true)
    }

    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        let turn = self.turn.as_ref().map(|turn| turn.id.clone()).ok_or("Codex has nothing to stop.")?;
        self.call("turn/interrupt", self.thread().with("turnId", turn), For::Choice);
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let value = value.as_str().ok_or("Choose one of the choices.")?;
        if self.away.is_some() {
            return Err(GONE.into());
        }
        let mut params = self.thread();
        match id {
            "model" => {
                params.set("model", value);
                // How much it thinks may be no choice of that model's.
                let model = self.models.iter().find(|m| m.str("id") == Some(value));
                let takes = |model: &J| model.arr("supportedReasoningEfforts").iter().any(|e| e.str("reasoningEffort") == Some(&self.effort));
                if let Some(effort) = model.filter(|model| !takes(model)).and_then(|model| model.str("defaultReasoningEffort")) {
                    params.set("effort", effort);
                }
            }
            "effort" => params.set("effort", value),
            "mode" => params.set("collaborationMode", self.mode_of(if value == "plan" { "plan" } else { "default" })),
            _ => return Err("Codex has no such option.".into()),
        }
        self.call("thread/settings/update", params, For::Choice);
        Ok(())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Codex has nothing to do about this here.".into())
    }

    fn commands(&mut self) -> J {
        J::Arr(vec![J::obj().with("name", "/compact").with("about", "Sum up the conversation so far, to make room").with("hint", "")])
    }

    fn control(&mut self, what: &str, _request: &J) -> Result<(), String> {
        match what {
            "compact" if self.active => Err("Compact once it is quiet.".into()),
            "compact" if self.away.is_some() => Err(GONE.into()),
            "compact" => {
                self.call("thread/compact/start", self.thread(), For::Choice);
                Ok(())
            }
            _ => Err("Do it in the Terminal.".into()),
        }
    }
}
