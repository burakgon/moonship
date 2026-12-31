//! A conversation of Codex's at the server in the background that every
//! Codex of a user speaks with (ADR 0023), joined as one more client: what
//! is said and done comes to all as it happens, and what a person says,
//! answers or chooses in the chat is so for the others, too. It is the one
//! a Codex in a Terminal has, shown as a chat without stopping it, or a
//! chat's own (`own`), which Codex's own program joins in the Terminal when
//! the person wants it there. Nothing is typed into a Terminal but the
//! command by which Codex's own program opens another conversation
//! ([`opening`]).

mod helpers;
mod opening;
mod parity;
mod workspace;

pub use opening::{field_begins, field_typed, field_words, unsent};

use super::items;
use super::own::{self, Chosen, Own};
use crate::chat::drive::claude::uuid_of;
use crate::chat::drive::follow::said_with;
use crate::chat::drive::join::{AGAIN, AWAY, Elsewhere, JOIN, NEWEST, Outbox, Reads, ask_there, only_there, there};
use crate::chat::drive::socket::Socket;
use crate::chat::drive::watch::{Told, Watch};
use crate::chat::drive::{Driver, Event, Message, Withdrawn, open};
use crate::chat::failed::{self, Limit};
use crate::chat::form;
use crate::chat::js::{self, J};
use crate::chat::talk::Back;
use crate::codex::apart::Apart;
use crate::codex::parent;
use crate::sys;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How many turns and items the server tells of at once, at most.
const PAGE: usize = 100;
/// How many of the server's other conversations are looked through for
/// sub-agents of this one.
const KIN: usize = 64;

const GONE: &str = "Codex’s server does not answer.";
/// A turn its server ended by going: Codex calls it interrupted, with no
/// end (0.178).
const CUT: &str = "Codex’s server stopped in the middle of this turn.";
const ASKS: &str = "Codex asks something in the Terminal.";
/// Where Codex left the answer it was giving for a message read into its
/// turn, and gave it anew (0.29): what it had said is not in its
/// conversation.
const BEGAN_AGAIN: &str = "Codex began its answer again after the message you sent.";
/// One that was started to run without the server, where another runs.
const ALONE: &str = "This Codex runs by itself, so its conversation is in the Terminal only.";
const OLD: &str = "This version of Codex shows its conversation in the Terminal only. Update Codex to see it here.";
/// How often a server that went is looked for once it was away long: less
/// and less, as each look runs a program of Codex's. A message looks at once.
const SLOWER: Duration = Duration::from_secs(5);
const SLOWEST: Duration = Duration::from_secs(60);
/// How soon Codex's own program, put in a chat's Terminal before it has a
/// conversation, begins one there.
const THERE: Duration = Duration::from_secs(10);
/// How long Codex's server may take to hear that the tab was closed: the
/// Keeper ends what is left there after a second.
const CLOSING: Duration = Duration::from_millis(500);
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
    /// A model, how much it thinks or how fast it answers: told the same, and
    /// those they had before hold again.
    Model([String; 3]),
    /// A mode they chose, planning first or not: told if it was not taken,
    /// and then no longer what decides what a turn may do.
    Mode,
    Models,
    /// The newest turn Codex keeps after some were taken back.
    Kept,
    /// Whether another conversation that asks is a sub-agent's of this one.
    Whose(Beside),
    Rest,
    /// A request of the chat's panels (0.29): its key, and what it was.
    Look(String, &'static str),
    /// What still runs in a conversation that was left.
    Runs(String),
    /// How a sub-agent does.
    Helper(helpers::Asked),
    /// A copy that was given up before it was made.
    Unused,
    /// The conversation gone back to: told if it was not opened.
    Joined,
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
    /// What Codex might do unasked as it began, in a Terminal: a change goes
    /// with the next one. The program of a chat of its own knows it.
    access: String,
}

impl Turn {
    fn item(&self) -> J {
        let mut item = J::obj().with("id", named(&self.id)).with("kind", "turn").with("began", self.began);
        if !self.access.is_empty() {
            item.set(crate::chat::talk::ACCESS, self.access.as_str());
        }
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

/// Who holds the conversation: Codex's own program in a Terminal, which
/// this follows, or this chat.
#[derive(Debug)]
enum Holder {
    Terminal { watch: Box<Watch>, pid: i32 },
    Chat(Box<Own>),
}

#[derive(Debug)]
pub struct Joined {
    holder: Holder,
    /// Codex's id of the conversation; none before a chat's own begins.
    session: String,
    /// What the cards of this connection are told by: the server's numbers
    /// for what it asks begin again when it does.
    tag: String,
    /// Before a chat's own has a conversation: the one its Terminal's
    /// program began, looked for until the instant, and whether something
    /// was said in it, which makes it the chat's.
    there: Option<(Option<String>, Instant, bool)>,
    folder: String,
    /// The chat was taken to that folder, whichever the server has its
    /// conversation in; and that this is another still: the next turn takes
    /// it there.
    placed: bool,
    lags: bool,
    socket: Option<Socket>,
    /// Since when the server is away, and when it is looked for next.
    away: Option<(Instant, Instant)>,
    next: u64,
    pending: HashMap<u64, For>,
    /// What came while something else was waited for.
    early: Vec<J>,
    /// How many bytes came, and how much is read as it is joined.
    read: usize,
    reads: Reads,
    events: Vec<Event>,
    turn: Option<Turn>,
    /// The turn that ran when the server went.
    here: Option<String>,
    /// Turns that ended.
    over_turns: HashSet<String>,
    /// The person's message each turn began with, by the turn: it goes
    /// with the turn when that is taken back.
    opened: HashMap<String, String>,
    /// The turn that runs, once a message was read into it: what Codex
    /// said in it until then and did not finish, it left for the message.
    steered: Option<String>,
    active: bool,
    compacting: bool,
    /// It said why it goes slower: shown until the next thing it does.
    trouble: bool,
    open: HashMap<String, Open>,
    /// The last plan, if nothing came after it.
    planned: bool,
    /// Its id in the chat.
    plan: String,
    /// What Codex's reviewer said of each step it judged, by the step,
    /// until the step's end.
    reviews: HashMap<String, J>,
    /// The patches the model asked to write, by its call, until answered.
    patches: HashMap<String, String>,
    /// A turn of Plan First was begun where nothing can be written, which
    /// the thread keeps until it is told what the person chose again.
    planning: bool,
    /// The mode the person chose last, "plan" or "default", until Codex
    /// tells the same: what a turn may do follows it from the moment it is
    /// chosen, however soon a message follows and whatever Codex told by
    /// then.
    wanted: Option<String>,
    /// Changes of mode sent and not yet answered.
    changing: usize,
    /// What the person chose last that it may do, as the chat kept it.
    kept: Option<String>,
    /// What the thread was told it may do last, other than in Plan First:
    /// its approval policy, reviewer and sandbox, as Codex said them.
    told: Option<(J, J, J)>,
    asks: HashMap<String, Ask>,
    /// The conversations of its sub-agents, with the name of each.
    kin: HashMap<String, String>,
    /// What its sub-agents work on, each by its conversation.
    helping: HashMap<String, helpers::Helper>,
    /// The edits they make, while they do.
    edits: HashMap<String, J>,
    /// What a person said here, with the mode it begins its turn in.
    out: Outbox<Option<&'static str>>,
    models: Vec<J>,
    model: String,
    effort: String,
    /// How fast it answers, as Codex calls it: "" where it does not say.
    tier: String,
    mode: String,
    /// What it may do unasked, in Moonship's words ("ask", "edits", "auto",
    /// "full"; "" for a mix of Codex's own), and what was chosen for the
    /// next turn, which begins with it (0.29).
    access: String,
    access_next: Option<String>,
    /// What its profile has a conversation begin with, while nothing else is
    /// chosen for it. One that Codex has already keeps what it had there.
    begins: Option<&'static str>,
    /// How much it thinks in its default mode, which another keeps to itself.
    base: J,
    elsewhere: Elsewhere,
    context: Option<J>,
    /// The tokens the whole conversation used, as Codex counts them.
    usage: Option<J>,
    state: J,
    over: bool,
    notes: u64,
    /// The conversation a chat's own begins as a copy of, up to a turn:
    /// Codex makes it as the next message is taken. A side question's is
    /// not kept in Codex's list.
    fork: Option<crate::chat::drive::back::Fork>,
    /// The conversation that goes on as that one after a going back: none of
    /// a chat that is a fork of another.
    was: Option<String>,
    side: bool,
    /// Its plan used up, and until when where Codex told it, as last told
    /// the chat.
    limit: Option<J>,
    /// What the program in the Terminal is asked to show, until it does.
    shows: Option<opening::Shows>,
    /// Whether anything was said in the conversation, where the program
    /// began it.
    fresh: opening::Fresh,
    /// The conversations the program was had to leave, the last one last,
    /// and when it came to this one; whether what is here is of the one
    /// before still, until this one is read.
    earlier: Vec<String>,
    came: Option<Instant>,
    other: bool,
    /// Those of them this stays on, each with when it is asked what runs in
    /// it.
    holds: HashMap<String, Instant>,
    /// What the commands of a chat's own conversation find in their
    /// environment, as Codex's settings say it; nothing where the server
    /// does not take that. And what keeps the variables of another project
    /// from those of Codex's own program, in words for its command line:
    /// none where the server has no such.
    env: J,
    others: Vec<String>,
    /// The sign-in to one of its servers that a panel began.
    sign_in: parity::SignIn,
    /// The folders it works in, and what its sandbox has of the person's.
    workspace: workspace::Workspace,
}

impl Joined {
    /// Joins the conversation the Core `told` of, and `reads` what was said.
    pub fn open(watch: Watch, told: Told, reads: Reads) -> Result<Joined, String> {
        let mut joined = Joined::with(Holder::Terminal { watch: Box::new(watch), pid: told.pid }, &told.session, &told.folder);
        joined.reads = reads;
        joined.knows(&J::Null);
        joined.join()?;
        Ok(joined)
    }

    /// A chat's own conversation in `folder`: `session`, else one that
    /// begins with its first message, as `chosen`. `known` is what the
    /// journal has of it, its messages and turns: what the server tells of
    /// them again is not new. Nothing happens before `start`.
    pub fn own(chat: &str, folder: &str, session: &str, chosen: Chosen, known: &[J]) -> Joined {
        let mut joined = Joined::with(Holder::Chat(Box::new(Own::new(chat, folder, chosen))), session, folder);
        joined.begins = crate::profiles::access::begins(crate::agents::Agent::Codex).filter(|access| policy_of(access).is_some());
        joined.knows(&J::Null);
        let mut before: Option<&J> = None;
        for item in known {
            if let (Some("turn"), Some(turn), Some(user)) = (item.str("kind"), item.str("id").and_then(|id| id.strip_prefix("t-")), before.filter(|b| b.str("kind") == Some("user") && b.get("turn").is_none()).and_then(|b| b.str("id"))) {
                joined.opened.insert(turn.to_owned(), user.to_owned());
            }
            before = Some(item);
            match (item.str("kind"), item.str("id")) {
                (Some("user"), _) => {
                    let Some(key) = item.str("key") else { continue };
                    let unsure = !matches!(item.str("state"), Some("sent"));
                    if matches!(item.str("state"), Some("sent" | "sending" | "unsure")) {
                        joined.out.went(uuid_of(key), item.clone(), unsure, None);
                    }
                }
                (Some("turn"), Some(id)) if !matches!(item.str("end"), None | Some("unknown")) => {
                    joined.over_turns.extend(id.strip_prefix("t-").map(str::to_owned));
                }
                _ => {}
            }
        }
        joined
    }

    /// Asks about the folder where it must, else finds the server: what
    /// was said comes, and what can be chosen.
    pub fn start(&mut self) {
        let Holder::Chat(own) = &mut self.holder else { return };
        if let Some(card) = own.gate.ask() {
            self.events.push(Event::Set(card));
        }
        if own.gate.open() && self.socket.is_none() {
            own.find();
        }
    }

    fn with(holder: Holder, session: &str, folder: &str) -> Joined {
        Joined {
            holder,
            session: session.to_owned(),
            tag: String::new(),
            there: None,
            folder: folder.to_owned(),
            placed: false,
            lags: false,
            socket: None,
            away: None,
            next: 0,
            pending: HashMap::new(),
            early: Vec::new(),
            read: 0,
            reads: NEWEST,
            events: Vec::new(),
            turn: None,
            here: None,
            over_turns: HashSet::new(),
            opened: HashMap::new(),
            steered: None,
            active: false,
            compacting: false,
            trouble: false,
            open: HashMap::new(),
            planned: false,
            plan: String::new(),
            reviews: HashMap::new(),
            patches: HashMap::new(),
            planning: false,
            wanted: None,
            changing: 0,
            kept: None,
            told: None,
            asks: HashMap::new(),
            kin: HashMap::new(),
            helping: HashMap::new(),
            edits: HashMap::new(),
            out: Outbox::new(),
            models: Vec::new(),
            model: String::new(),
            effort: String::new(),
            tier: String::new(),
            mode: String::new(),
            access: String::new(),
            access_next: None,
            begins: None,
            base: J::Null,
            elsewhere: Elsewhere::default(),
            context: None,
            usage: None,
            state: J::obj(),
            over: false,
            notes: 0,
            fork: None,
            was: None,
            side: false,
            limit: None,
            shows: None,
            fresh: opening::Fresh::No,
            earlier: Vec::new(),
            came: None,
            other: false,
            holds: HashMap::new(),
            env: J::Null,
            others: Vec::new(),
            sign_in: parity::SignIn::default(),
            workspace: workspace::Workspace::default(),
        }
    }

    /// Begins as a copy of another conversation up to a turn, as the head
    /// says; a side question's, not kept in Codex's list.
    /// What the person chose last that it may do, as the chat kept it.
    pub fn kept(&mut self, access: Option<String>) {
        self.kept = access.filter(|access| policy_of(access).is_some());
    }

    /// The chat goes on in its folder whichever Codex has the conversation
    /// in, as its head says of one that was taken to another.
    pub fn placed(&mut self, placed: bool) {
        self.placed = placed;
    }

    /// The server has the conversation in folder `cwd`: that is where the chat
    /// is, unless it was taken elsewhere.
    fn stands_in(&mut self, cwd: Option<&str>) {
        let Some(cwd) = cwd else { return };
        if self.placed {
            self.lags = !crate::chat::drive::same_folder(cwd, &self.folder);
        } else {
            cwd.clone_into(&mut self.folder);
        }
    }

    pub fn forked(&mut self, fork: Option<crate::chat::drive::back::Fork>, side: bool) {
        self.fork = fork;
        self.side = side;
    }

    fn own_mut(&mut self) -> Option<&mut Own> {
        match &mut self.holder {
            Holder::Chat(own) => Some(own),
            Holder::Terminal { .. } => None,
        }
    }

    fn own_ref(&self) -> Option<&Own> {
        match &self.holder {
            Holder::Chat(own) => Some(own),
            Holder::Terminal { .. } => None,
        }
    }

    /// Whether what a sub-agent asks is answered in the Terminal: Codex's
    /// own program there keeps asking what was answered elsewhere.
    fn answered_there(&self) -> bool {
        self.own_ref().is_none_or(|own| own.beside)
    }

    pub fn folder(&self) -> &str {
        &self.folder
    }

    /// Joins the conversation at the server, also again: what it was not
    /// told yet comes first, then what goes on.
    fn join(&mut self) -> Result<(), String> {
        let begun = Instant::now();
        let until = begun + self.reads.join;
        let path = match &self.holder {
            Holder::Terminal { pid, .. } => crate::codex::server(*pid),
            Holder::Chat(own) => own.path.clone(),
        };
        self.socket = Some(Socket::connect(&path.ok_or(GONE)?).map_err(|_| GONE)?);
        (self.pending, self.early, self.changing) = (HashMap::new(), Vec::new(), 0);
        self.roots_unanswered();
        self.tag = crate::chat::journal_id()[..8].to_owned();
        let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", env!("CARGO_PKG_VERSION"));
        self.exchange("initialize", J::obj().with("clientInfo", info).with("capabilities", J::obj().with("experimentalApi", true)), until)?;
        self.say(&J::obj().with("method", "initialized"));
        if self.own_ref().is_some() {
            self.signed_in(until)?;
        }
        let open = self.exchange("thread/loaded/list", J::obj(), until)?;
        // One the server does not have open goes on elsewhere: opened here,
        // two would write it. A chat's own is opened from Codex's record.
        if self.own_ref().is_none() && !open.arr("data").iter().any(|id| id.as_str() == Some(&self.session)) {
            return Err(ALONE.into());
        }
        if self.session.is_empty() {
            return self.ready(until);
        }
        // A chat's own is given what its commands find in their environment,
        // where the server opens it anew.
        let apart = self.own_ref().map(|_| own::apart(&self.folder, self.server())).unwrap_or_default();
        let config = if apart.is_empty() { J::Null } else { self.exchange("config/read", J::obj().with("cwd", self.folder.as_str()), until)? };
        self.finds(&apart, config.get("config").unwrap_or(&J::Null));
        let joined = match self.exchange_with_env("thread/resume", self.thread().with("excludeTurns", true), until) {
            Ok(joined) => joined,
            // Codex no longer has it: the next message begins another.
            Err(why) if self.own_ref().is_some() && why.contains("no rollout found") => {
                self.session.clear();
                self.events.push(Event::Session(String::new()));
                self.notes += 1;
                let id = format!("lost-{}-{}", self.notes, self.tag);
                self.note(&id, "bad", own::LOST);
                return self.ready(until);
            }
            // Begun from its chat, and nothing was said in it yet.
            Err(why) if self.own_ref().is_none() && why.contains("no rollout found") => {
                self.fresh = opening::Fresh::Empty;
                return self.ready(until);
            }
            Err(why) => return Err(why),
        };
        self.taken_up(&joined, until)?;
        // What runs in those that were left is kept by whoever is on them.
        for thread in self.holds.keys().cloned().collect::<Vec<_>>() {
            let _ = self.exchange("thread/resume", J::obj().with("threadId", thread).with("excludeTurns", true), until);
        }
        self.read_in(begun, until)?;
        self.call("model/list", J::obj(), For::Models);
        self.join_kin(open.arr("data"), until);
        self.back();
        self.hear_early();
        self.offer_plan();
        self.give(Instant::now());
        self.tell_state();
        Ok(())
    }

    /// What the server told as this came to be on the conversation: what
    /// Codex works with there, and whether it works.
    fn taken_up(&mut self, joined: &J, until: Instant) -> Result<(), String> {
        let thread = joined.get("thread").cloned().unwrap_or_default();
        self.called(thread.str("name"));
        self.stands_in(thread.str("cwd"));
        self.active = thread.get("status").and_then(|s| s.str("type")) == Some("active");
        self.chosen(joined, joined.str("reasoningEffort"));
        if !self.knows_sandbox()
            && let Ok(config) = self.exchange("config/read", J::obj().with("cwd", self.folder.as_str()), until)
        {
            self.workspace_set(config.get("config").unwrap_or(&J::Null));
        }
        // Plan First's own settings, left by a chat that ended in its turn:
        // what the person chose before holds again, and the thread takes it
        // back as the turn's end would have given it.
        let sandbox = joined.get("sandboxPolicy").or_else(|| joined.get("sandbox")).cloned().unwrap_or_default();
        let left = joined.str("approvalPolicy") == Some(PLANNING.0) && matches!(sandbox.str("type").or_else(|| sandbox.as_str()), Some("readOnly" | "read-only"));
        let kept = self.kept.clone().or_else(|| own::kept_access(&self.session).filter(|kept| policy_of(kept).is_some()));
        if let Some(kept) = kept.filter(|_| left && self.access.is_empty()) {
            self.access = kept;
            self.planning = true;
            if !self.active {
                let mut params = self.thread();
                self.chosen_again(&mut params);
                self.call("thread/settings/update", params, For::Choice);
            }
        }
        if self.mode == "plan" && self.base == J::Null {
            let config = self.exchange("config/read", J::obj().with("cwd", self.folder.as_str()), until)?;
            self.base = config.get("config").and_then(|config| config.get("model_reasoning_effort")).cloned().unwrap_or_default();
        }
        Ok(())
    }

    /// A page of what the server lists of the conversation, from its end.
    fn newest(&self, cursor: J) -> J {
        self.thread().with("limit", PAGE).with("sortDirection", "desc").with("cursor", cursor)
    }

    /// Reads what was said in the conversation, as far as it is not here
    /// yet, and says what is here and not in it.
    fn read_in(&mut self, begun: Instant, until: Instant) -> Result<(), String> {
        let (mut items, mut cursor, before) = (Vec::new(), J::Null, self.read);
        let again = !self.over_turns.is_empty() || self.here.is_some();
        loop {
            let page = self.exchange("thread/items/list", self.newest(cursor), until).map_err(|why| if why == GONE { why } else { OLD.into() })?;
            // Joined again, what comes before the turns that had ended is here.
            let known = again && page.arr("data").iter().any(|entry| entry.str("turnId").is_some_and(|turn| self.over_turns.contains(turn)));
            items.extend(page.arr("data").iter().cloned());
            cursor = page.get("nextCursor").cloned().unwrap_or_default();
            if cursor == J::Null || known || items.len() >= self.reads.items || self.read - before >= self.reads.bytes || begun.elapsed() >= self.reads.read {
                break;
            }
        }
        let whole = cursor == J::Null;
        if !whole && !again {
            self.note("earlier", "plain", "What was said before this is in the Terminal.");
        }
        // Their turns: how each ended.
        let first = items.last().and_then(|entry| entry.str("turnId")).map(str::to_owned);
        let (mut turns, mut cursor) = (Vec::new(), J::Null);
        loop {
            let page = self.exchange("thread/turns/list", self.newest(cursor).with("itemsView", "notLoaded"), until)?;
            turns.extend(page.arr("data").iter().cloned());
            cursor = page.get("nextCursor").cloned().unwrap_or_default();
            if cursor == J::Null || page.arr("data").iter().any(|turn| turn.str("id") == first.as_deref()) {
                break;
            }
        }
        if again {
            self.not_in_it(&turns, whole || self.other);
        }
        self.history(&turns, items);
        (self.here, self.other) = (None, false);
        Ok(())
    }

    /// Turns told here that the conversation has not, whose newest `turns`
    /// are, go: those that came after the last it shares with what is here,
    /// or all where it shares none and that is `certain`.
    fn not_in_it(&mut self, turns: &[J], certain: bool) {
        let ids: HashSet<&str> = turns.iter().filter_map(|turn| turn.str("id")).collect();
        let shared = turns.iter().filter_map(|turn| turn.str("id")).find(|id| self.over_turns.contains(*id)).map(str::to_owned);
        if shared.is_none() && !certain {
            return;
        }
        let gone = self.over_turns.iter().filter(|id| !ids.contains(id.as_str()) && shared.as_ref().is_none_or(|shared| *id > shared)).cloned().collect();
        self.taken_back(gone);
    }

    /// A chat's own, before its conversation begins: what Codex would
    /// begin it with, unless the person chose otherwise.
    fn ready(&mut self, until: Instant) -> Result<(), String> {
        let config = self.exchange("config/read", J::obj().with("cwd", self.folder.as_str()), until)?;
        let config = config.get("config").cloned().unwrap_or_default();
        self.finds(&own::apart(&self.folder, self.server()), &config);
        self.workspace_set(&config);
        let chosen = |own: &Own| (own.chosen.model.clone(), own.chosen.effort.clone(), own.chosen.mode.clone());
        let (model, effort, mode) = self.own_ref().map(chosen).unwrap_or_default();
        self.model = model.or_else(|| config.str("model").map(str::to_owned)).unwrap_or_default();
        self.effort = effort.or_else(|| config.str("model_reasoning_effort").map(str::to_owned)).unwrap_or_default();
        self.base = config.get("model_reasoning_effort").cloned().unwrap_or_default();
        self.mode = if mode.as_deref() == Some("plan") { "plan" } else { "default" }.to_owned();
        // Chosen for its start: it holds until Codex tells it, also for a
        // first message that goes before.
        if mode.is_some() {
            self.wanted = Some(self.mode.clone());
        }
        self.call("model/list", J::obj(), For::Models);
        self.helpers_there();
        self.back();
        for message in std::mem::take(&mut self.early) {
            self.hear(&message);
        }
        self.give(Instant::now());
        self.tell_state();
        Ok(())
    }

    /// The server is there again: what said it was away goes.
    fn back(&mut self) {
        self.away = None;
        if let Some(note) = self.own_mut().and_then(|own| own.away.take()) {
            self.events.push(Event::Gone(vec![note]));
        }
    }

    /// Whether the person's Codex is signed in, as its server says without
    /// a word of the account: told in the state, which a window shows with
    /// the way to sign in.
    fn signed_in(&mut self, until: Instant) -> Result<bool, String> {
        let auth = self.exchange("getAuthStatus", J::obj().with("includeToken", false).with("refreshToken", false), until)?;
        let out = auth.get("authMethod").is_none_or(|m| *m == J::Null) && auth.flag("requiresOpenaiAuth");
        let Some(own) = self.own_mut() else { return Ok(true) };
        if own.signin != out {
            own.signin = out;
            self.events.push(Event::State(J::obj().with("signin", if out { J::from(true) } else { J::Null })));
        }
        if !out && let Some(note) = self.own_mut().and_then(|own| own.signs.take()) {
            self.events.push(Event::Gone(vec![note]));
        }
        Ok(!out)
    }

    /// Nobody is signed in: what waits came to nothing, and a note under it
    /// says why and what helps, once.
    fn signed_out(&mut self) {
        let mut refused = self.out.refuse(own::SIGNIN);
        if refused.is_empty() {
            return;
        }
        for event in &mut refused {
            if let Event::Set(message) = event {
                message.remove("why");
                message.set(failed::REFUSED, failed::Kind::SignIn.word());
            }
        }
        self.events.extend(refused);
        self.notes += 1;
        let id = format!("note-signin-{}-{}", self.notes, &crate::chat::journal_id()[..8]);
        if let Some(before) = self.own_mut().and_then(|own| own.signs.replace(id.clone())) {
            self.events.push(Event::Gone(vec![before]));
        }
        self.set(failed::signed_out(crate::agents::Agent::Codex).on(J::obj().with("id", id)));
    }

    /// The process of the server this speaks with.
    fn server(&self) -> Option<sys::Pid> {
        self.socket.as_ref().and_then(|socket| sys::peer_pid(socket.fd())).map(|pid| pid as sys::Pid)
    }

    /// Says what the commands of a chat's own conversation find in their
    /// environment otherwise than its server has it, as far as the person's
    /// `config` lets it.
    fn finds(&mut self, apart: &Apart, config: &J) {
        self.env = apart.settings(config);
        self.others = if apart.others() { apart.words(config) } else { Vec::new() };
    }

    fn with_env(&self, params: J) -> J {
        if self.env.members().is_empty() { params } else { params.with("config", self.env.clone()) }
    }

    /// Asks the server to begin or to open a chat's own conversation, with
    /// what its commands are given. One that does not take that is asked
    /// again without: the conversation goes before its ports. But not where
    /// its commands would then have another project's variables.
    fn exchange_with_env(&mut self, method: &str, params: J, until: Instant) -> Result<J, String> {
        match self.exchange(method, self.with_env(params.clone()), until) {
            Err(why) if why != GONE && !self.env.members().is_empty() => {
                if !self.others.is_empty() {
                    return Err(crate::codex::apart::unsaid(&self.env, &why));
                }
                self.env = J::Null;
                self.exchange(method, params, until)
            }
            answer => answer,
        }
    }

    /// Begins a chat's own conversation at the server, with what the person
    /// chose for it; the rest is Codex's own settings (rule 7).
    fn begin(&mut self, now: Instant) -> bool {
        let until = now + JOIN;
        let mut params = J::obj().with("cwd", self.folder.as_str());
        if let Some(model) = self.own_ref().and_then(|own| own.chosen.model.clone()) {
            params.set("model", model);
        }
        // A copy of another up to a turn; one up to before the first turn
        // begins anew.
        let fork = self.fork.clone().filter(|fork| fork.at.is_some());
        if let Some(fork) = &fork {
            params.set("threadId", fork.from.as_str());
            params.set("lastTurnId", fork.at.as_deref().unwrap_or_default());
            params.set("excludeTurns", true);
        }
        if self.side {
            params.set("ephemeral", true);
        }
        // The model's own calls, for a write Codex refuses before it begins:
        // its server tells no item of that. Only a start can ask for them.
        if fork.is_none() {
            params.set("experimentalRawEvents", true);
        }
        let how = if fork.is_some() { "thread/fork" } else { "thread/start" };
        let started = match self.exchange_with_env(how, self.with_roots(params.clone()), until) {
            Err(why) if self.refuses_roots(&why) => self.exchange_with_env(how, params, until),
            answer => answer,
        };
        let started = match started {
            Ok(started) => started,
            Err(why) => {
                if why == GONE {
                    self.lost(now);
                } else {
                    let why = format!("Codex did not take it: {why}");
                    self.events.extend(self.out.refuse(&why));
                }
                return false;
            }
        };
        let thread = started.get("thread").cloned().unwrap_or_default();
        self.access_next = self.access_due().map(str::to_owned);
        self.session = thread.str("id").unwrap_or_default().to_owned();
        if let Some(was) = self.was.take() {
            crate::chat::left::note("codex", &was, &self.session);
        }
        self.stands_in(thread.str("cwd"));
        self.events.push(Event::Session(self.session.clone()));
        // The access chosen before it began, for a chat that opens it again.
        if let Some(access) = self.access_next.clone().or_else(|| self.kept.clone()).filter(|access| policy_of(access).is_some()) {
            own::keep_access(&self.session, &access);
        }
        if self.fork.take().is_some() {
            self.events.push(Event::Head(J::obj().with("fork", J::Null)));
        }
        self.chosen(&started, started.str("reasoningEffort"));
        let Some(own) = self.own_mut() else { return true };
        let (effort, plan) = (own.chosen.effort.take(), own.chosen.mode.take().is_some_and(|mode| mode == "plan"));
        let tier = own.chosen.tier.take();
        own.chosen = Chosen::default();
        own.unnamed = true;
        let mut settings = self.thread();
        if let Some(effort) = effort {
            settings.set("effort", effort.as_str());
            self.base = J::from(effort.as_str());
            self.effort = effort;
        }
        if let Some(tier) = tier {
            settings.set("serviceTier", tier.as_str());
            self.tier = tier;
        }
        if plan {
            settings.set("collaborationMode", self.mode_of("plan"));
        }
        // Taken before the first turn, which begins with them.
        if settings.members().len() > 1
            && let Err(why) = self.exchange("thread/settings/update", settings, until)
        {
            // The mode it was started in, not taken: no word goes in another.
            if plan {
                self.events.extend(self.out.refuse(&format!("Codex did not take the mode it was started in: {why}")));
                return false;
            }
            self.notes += 1;
            let id = format!("{}-{}", self.notes, self.tag);
            self.note(&id, "bad", &format!("Codex did not take it: {why}"));
        }
        true
    }

    /// Joins the sub-agents that are at work already, of the conversations
    /// the server has `open`: what they ask is asked here, too. Those begun
    /// later tell by themselves.
    fn join_kin(&mut self, open: &[J], until: Instant) {
        // Those that worked here first, whatever is not told of the rest.
        self.helpers_there();
        let mut others = Vec::new();
        for id in open.iter().filter_map(J::as_str).take(KIN) {
            if id == self.session {
                continue;
            }
            match self.exchange("thread/read", J::obj().with("threadId", id), until) {
                Ok(read) => others.extend(read.get("thread").cloned()),
                Err(why) if why == GONE => break,
                // It is no reason to pass over the others.
                Err(_) => {}
            }
        }
        while let Some(at) = others.iter().position(|thread| parent(thread).is_some_and(|of| of == self.session || self.kin.contains_key(of))) {
            let thread = others.swap_remove(at);
            let id = thread.str("id").unwrap_or_default().to_owned();
            if thread.get("status").and_then(|s| s.str("type")) == Some("active") {
                self.helper_found(&id);
            }
            self.kin.insert(id, nick(&thread));
        }
    }

    fn thread(&self) -> J {
        J::obj().with("threadId", self.session.as_str())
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
        let note = J::obj().with("id", format!("note-{id}")).with("kind", "note").with("tone", tone).with("text", text);
        // One in the secondary ink stands in sight after its turn rather than
        // in its fold, which keeps only what failed.
        self.set(if tone == "plain" { note.with("turn", J::Null) } else { note });
    }

    /// Why turn `id` failed, of what Codex told of it. A plan used up stands
    /// in sight after its turn: it waits for the reset, and has not failed.
    fn failure(&self, id: &str, turn: &J) -> J {
        let limit = crate::usage::codex::stopped_by_plan(turn).then(|| {
            let told = |key: &str| self.limit.as_ref().and_then(|limit| limit.num(key));
            Limit { until: told("until"), span: told("span"), ..Limit::default() }
        });
        let note = failed::codex(turn.get("error").unwrap_or(&J::Null), limit.as_ref()).on(J::obj().with("id", format!("note-{id}")));
        if limit.is_some() { note.with("turn", J::Null) } else { note }
    }

    fn set(&mut self, item: J) {
        self.events.push(Event::Set(item));
    }

    /// Tells what was said until now, from its `entries`, the last first.
    fn history(&mut self, turns: &[J], entries: Vec<J>) {
        let turns: HashMap<&str, &J> = turns.iter().filter_map(|turn| Some((turn.str("id")?, turn))).collect();
        let mut failed: Option<J> = None;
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
                let (known, runs) = (item.str("id").is_some_and(|id| self.open.contains_key(id)), item.str("status") == Some("inProgress"));
                if known && !runs {
                    self.done(&item.clone(), id, entry.num("completedAtMs"));
                } else if !known && item.str("id").is_some_and(|i| behind.iter().any(|b| b == i)) {
                    self.began(item.clone(), id);
                    self.behind(Some(id));
                }
                self.gave_before(item, id);
                continue;
            }
            if self.turn.as_ref().is_none_or(|turn| turn.id != id) {
                if let Some(why) = failed.take() {
                    self.set(why);
                }
                let turn = turns.get(id).copied().cloned().unwrap_or_default();
                let runs = self.active && turn.str("status") == Some("inProgress");
                let began = item.num("startedAtMs").or_else(|| entry.num("startedAtMs")).or_else(|| Some(turn.num("startedAt")? * 1000.0)).unwrap_or_else(js::now_ms);
                let mut how = None;
                if !runs {
                    let end = match items::ended(&turn) {
                        _ if turn.str("status").is_none_or(|s| s == "inProgress") => "unknown",
                        // Nobody stopped one that ran when the server went:
                        // Codex keeps no end for it.
                        "stopped" if turn.num("completedAt").is_none() => {
                            failed = Some(J::obj().with("id", format!("note-{id}")).with("kind", "note").with("tone", "bad").with("text", CUT));
                            "failed"
                        }
                        "failed" => {
                            failed = Some(self.failure(id, &turn));
                            "failed"
                        }
                        end => end,
                    };
                    // Codex does not time one cut short: it lasted until the server went.
                    let went = self.away.map(|(since, _)| js::now_ms() - since.elapsed().as_millis() as f64);
                    let cut = went.filter(|_| self.here.as_deref() == Some(id)).map(|went| (went - began).max(0.0));
                    how = Some((end, turn.num("durationMs").or(cut).unwrap_or(0.0)));
                    self.over_turns.insert(id.to_owned());
                }
                // Joined again, a turn that was here goes on from what is.
                let now = Turn { id: id.to_owned(), began, told: self.here.as_deref() == Some(id), ended: how, access: String::new() };
                let ended = (now.told && now.ended.is_some()).then(|| now.item());
                self.events.extend(std::mem::replace(&mut closes, ended).map(Event::Set));
                self.turn = Some(now);
            }
            let goes_on = item.str("status") == Some("inProgress");
            let (before, wrote) = (self.events.len(), entry.num("completedAtMs").or_else(|| item.num("startedAtMs")).or_else(|| entry.num("startedAtMs")));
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
                self.done(&item, id, entry.num("completedAtMs"));
            }
            for event in &mut self.events[before..] {
                if let (Event::Set(item), Some(wrote)) = (event, wrote) {
                    item.set(crate::chat::talk::now::WROTE, wrote);
                }
            }
        }
        if let Some(why) = failed {
            self.set(why);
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
    /// is new. A chat's own was said in its Terminal only while that shows
    /// it; of the rest, where is not known.
    fn person(&mut self, item: &J, turn: &str) {
        if self.own_mut().is_some_and(|own| std::mem::take(&mut own.unnamed)) {
            let to_be = self.own_mut().and_then(|own| own.to_be.take());
            if let Some(name) = to_be.or_else(|| items::user(item).str("text").and_then(crate::conversations::titled)) {
                self.call("thread/name/set", self.thread().with("name", name.as_str()), For::Rest);
                if let Some(own) = self.own_mut() {
                    own.given = Some(name);
                }
            }
        }
        let opens = self.turn.as_ref().is_some_and(|now| now.id == turn && !now.told);
        // Another than the one that opened the turn, read into it as it
        // runs: what Codex left unfinished for it goes when it goes on.
        let said = item.str("clientId").and_then(|uuid| self.out.id(uuid)).unwrap_or_else(|| items::id(item.str("id").unwrap_or_default()));
        if !opens && self.turn.as_ref().is_some_and(|now| now.id == turn) && self.opened.get(turn) != Some(&said) {
            self.steered = Some(turn.to_owned());
        }
        if let Some(told) = item.str("clientId").and_then(|uuid| self.out.found(uuid)) {
            // In a turn that comes back it went with that: it comes whole.
            match item.str("clientId").filter(|_| self.other).and_then(|uuid| self.out.whole(uuid)) {
                Some(whole) => self.set(if opens { whole } else { whole.with("turn", named(turn)) }),
                None => self.events.extend(told),
            }
            if let Some(id) = item.str("clientId").and_then(|uuid| self.out.id(uuid)).filter(|_| opens) {
                self.opened.insert(turn.to_owned(), id);
            }
        } else {
            let mut user = items::user(item);
            if user.str("text").is_none_or(str::is_empty) && user.arr("files").is_empty() {
                return;
            }
            let id = items::id(item.str("id").unwrap_or_default());
            user.set("id", id.as_str());
            if self.answered_there() {
                user.set("by", "Terminal");
            }
            // The message that opened the turn stays before it as it is
            // told again, once done: only one said in it is in it.
            if opens {
                self.opened.insert(turn.to_owned(), id);
            } else if self.opened.get(turn) != Some(&id) {
                user.set("turn", named(turn));
            }
            self.set(user);
        }
        self.tell_turn(turn);
    }

    /// An item of Codex's that is done, since `ended` where that is told.
    fn done(&mut self, item: &J, turn: &str, ended: Option<f64>) {
        let id = item.str("id").unwrap_or_default();
        let open = self.open.remove(id);
        if item.str("type") == Some("userMessage") {
            self.planned = false;
            return self.person(item, turn);
        }
        match item.str("type") {
            Some("plan") => (self.planned, self.plan) = (true, items::id(id)),
            // The words around a plan and the plan are one message, which
            // ends after it: those that come later begin first.
            Some("agentMessage") => {}
            _ => self.planned = false,
        }
        self.compacting &= item.str("type") != Some("contextCompaction");
        let mut shown = items::item(item, true, &self.folder);
        if let (Some(shown), Some(review)) = (shown.as_mut(), self.reviews.remove(id)) {
            items::reviewed(shown, &review);
        }
        self.tell_turn(turn);
        match shown {
            Some(mut shown) => {
                shown.set("turn", in_turn(&shown, turn));
                // A thought says how long it took, as every agent's does: one
                // of a moment folds away with the words it led to.
                if let Some(open) = open.as_ref().filter(|_| shown.str("kind") == Some("thought")) {
                    shown.set("ms", (js::now_ms() - open.began).max(0.));
                }
                // A command that went on past its turn.
                if let Some(open) = open.filter(|open| open.item.flag("behind")) {
                    shown.set("background", true);
                    shown.set("began", open.began);
                }
                if let Some(ended) = ended.filter(|_| shown.str("kind") == Some("step")) {
                    shown.set(crate::chat::ran::ENDED, ended);
                }
                self.set(shown.clone());
                self.gave(item, &shown);
                let app = (item.str("type") == Some("mcpToolCall") && shown.str("state") == Some("done")).then(|| crate::chat::visuals::apps::Call::of_codex(item)).flatten();
                self.events.extend(app.zip(shown.str("id")).map(|(call, step)| Event::App { step: step.to_owned(), call }));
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
        self.again(turn);
        let mut open = Open { turn: turn.to_owned(), began: item.num("startedAtMs").unwrap_or_else(js::now_ms), told: false, item };
        // Words are told once there are some.
        if let Some(shown) = items::item(&open.item, false, &self.folder).filter(|shown| shown.str("text") != Some("")) {
            open.told = true;
            let turn = in_turn(&shown, turn);
            self.set(shown.with("turn", turn));
        }
        self.open.insert(id, open);
    }

    /// Something begins in a turn a message was read into: the words Codex
    /// began before it and left unfinished, it left for the message, and
    /// they go; the turn says that it began its answer again there.
    fn again(&mut self, turn: &str) {
        if self.steered.as_deref() != Some(turn) {
            return;
        }
        self.steered = None;
        let mut left: Vec<(f64, String)> = self.open.iter().filter(|(_, open)| open.turn == turn && open.told && matches!(open.item.str("type"), Some("agentMessage" | "reasoning" | "plan"))).map(|(id, open)| (open.began, id.clone())).collect();
        left.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ids: Vec<String> = left.iter().map(|(_, id)| items::id(id)).collect();
        let Some(first) = ids.first().cloned() else { return };
        for (_, id) in &left {
            self.open.remove(id);
        }
        let note = J::obj().with("id", format!("again-{first}")).with("kind", "note").with("tone", "plain").with("of", "again").with("turn", named(turn)).with("text", BEGAN_AGAIN);
        self.events.push(Event::Gone(ids));
        self.set(note);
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
            // The account's limits name no conversation: they are every
            // one's of it.
            (None, Some(method @ "account/rateLimits/updated")) => self.goes_on(method, &params),
            // It may have begun before the conversation did.
            (None, Some("mcpServer/oauthLogin/completed")) => self.sign_in_ended(&params),
            (id, Some(method)) => {
                // It tells of every conversation begun while this is here.
                let thread = params.str("threadId").unwrap_or_default().to_owned();
                if self.of_what_shows(&thread, method, &params, message) {
                    return;
                }
                // What a conversation that was left started goes on, and is
                // here still.
                let item = params.str("itemId").or_else(|| params.get("item").and_then(|item| item.str("id")));
                if matches!(method, "item/completed" | "item/commandExecution/outputDelta") && self.holds.contains_key(&thread) && item.is_some_and(|item| self.open.contains_key(item)) {
                    // It may have been the last that ran there.
                    if method == "item/completed" {
                        self.holds.insert(thread, Instant::now());
                    }
                    return self.goes_on(method, &params);
                }
                if thread != self.session || thread.is_empty() {
                    self.began_there(method, &params);
                    return self.beside(thread, id, method, params);
                }
                if self.fresh != opening::Fresh::No {
                    return self.of_fresh(method, &params);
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
                    let access = if self.own_ref().is_none() && self.mode != "plan" { self.access.clone() } else { String::new() };
                    self.turn = Some(Turn { id: id.to_owned(), began: js::now_ms(), told: false, ended: None, access });
                }
                // Whatever was asked of the plan is answered by going on.
                self.put_away_plan();
            }
            // A message was taken back in the Terminal, and all that came
            // after it: the next one here reads what is left. A chat's own
            // asks what is left, and goes on.
            "thread/reverted" if self.own_ref().is_some() => {
                self.call("thread/turns/list", self.thread().with("limit", 1.0).with("itemsView", "notLoaded").with("sortDirection", "desc"), For::Kept);
            }
            "thread/reverted" => self.over = true,
            "item/started" => self.began(params.get("item").cloned().unwrap_or_default(), turn),
            "item/completed" => self.done(&params.get("item").cloned().unwrap_or_default(), turn, params.num("completedAtMs")),
            // A write the model asked for, and what it was answered: one Codex
            // refused before it began is a step of its own.
            "rawResponseItem/completed" => {
                let item = params.get("item").cloned().unwrap_or_default();
                let call = item.str("call_id").unwrap_or_default().to_owned();
                match item.str("type") {
                    Some("custom_tool_call" | "function_call") if item.str("name") == Some("apply_patch") && !call.is_empty() => {
                        let patch = item.str("input").map(str::to_owned).or_else(|| item.str("arguments").and_then(J::parse).and_then(|a| a.str("input").map(str::to_owned)));
                        self.patches.insert(call, patch.unwrap_or_default());
                    }
                    Some("custom_tool_call_output" | "function_call_output") => {
                        let Some(patch) = self.patches.remove(&call) else { return };
                        let output = item.get("output");
                        // Its words bare, or as parts of text.
                        let parts = |o: &J| o.as_arr().iter().filter_map(|p| p.str("text")).collect::<Vec<_>>().join("\n");
                        let words = output.and_then(J::as_str).map(str::to_owned).or_else(|| output.and_then(|o| o.str("content")).map(str::to_owned)).or_else(|| output.map(parts)).unwrap_or_default();
                        if words.trim_start().starts_with("patch rejected:") {
                            let mut step = items::refused_patch(&call, &patch, &words, &self.folder);
                            step.set("id", items::id(&format!("patch-{call}")));
                            self.tell_turn(turn);
                            step.set("turn", in_turn(&step, turn));
                            self.set(step);
                        }
                    }
                    _ => {}
                }
            }
            // Codex's reviewer judged a step: told before the step's end.
            "item/autoApprovalReview/completed" => {
                if let (Some(target), Some(review)) = (params.str("targetItemId"), params.get("review")) {
                    self.reviews.insert(target.to_owned(), review.clone());
                }
            }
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
            "account/rateLimits/updated" => self.tell_limit(crate::usage::codex::used_up(params)),
            "thread/tokenUsage/updated" => {
                self.context = items::context(params).or(self.context.take());
                self.usage = items::usage(params).or(self.usage.take());
            }
            "thread/name/updated" => self.called(params.str("threadName")),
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
            // A chat's own opens it again.
            "thread/closed" if self.own_ref().is_some() => self.lost(Instant::now()),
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

    /// The name Codex or a person gave a chat's own conversation.
    fn called(&mut self, name: Option<&str>) {
        if let Some(own) = self.own_ref()
            && let Some(name) = name.and_then(crate::conversations::titled)
        {
            // Codex makes none itself: what was not given here is a person's.
            let by_person = own.given.as_ref() != Some(&name);
            self.events.push(super::super::called(&name, by_person));
        }
    }

    /// What `thread` tells, another conversation of the server's: one of a
    /// sub-agent of this one's may ask, and that is told here.
    fn beside(&mut self, thread: String, request: Option<&J>, method: &str, params: J) {
        if request.is_none() {
            self.of_helper(&thread, method, &params);
        }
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
        if of == self.session || self.kin.contains_key(of) {
            self.kin.insert(beside.thread, name.clone());
            self.asked(&beside.request, &beside.method, beside.params, Some(&name));
        } else {
            self.call("thread/read", J::obj().with("threadId", of), For::Whose(beside));
        }
    }

    fn completed(&mut self, turn: J) {
        let id = turn.str("id").unwrap_or_default().to_owned();
        let how = items::ended(&turn);
        self.active = false;
        self.steered = None;
        self.compacting = false;
        if self.turn.as_ref().is_none_or(|now| now.id != id) {
            return;
        }
        self.tell_turn(&id);
        // Planned where nothing could be written: the thread takes back
        // what the person chose, for a Codex in a Terminal that shares it.
        // A message that waits begins the next turn with what it may do
        // itself: nothing is given back in between.
        if self.planning && self.socket.is_some() && !self.out.waits() {
            let mut params = self.thread();
            self.chosen_again(&mut params);
            self.call("thread/settings/update", params, For::Choice);
        }
        // Words it began and left for what it was told meanwhile are not in
        // its conversation.
        let words = |open: &Open| matches!(open.item.str("type"), Some("agentMessage" | "reasoning" | "plan"));
        let left: Vec<String> = self.open.iter().filter(|(_, open)| open.turn == id && open.told && words(open) && how == "done").map(|(id, _)| items::id(id)).collect();
        if !left.is_empty() {
            self.events.push(Event::Gone(left));
        }
        // Stopped in an answer: Codex keeps none of it (it writes an answer
        // down only once it is whole, `turn.rs`), and the chat keeps what it
        // drew, as Codex's own screen does, saying so under the turn.
        if how == "stopped" && self.open.values().any(|open| open.turn == id && open.told && open.item.str("type") == Some("agentMessage")) {
            let turn = named(&id);
            self.set(J::obj().with("id", format!("kept-{turn}")).with("kind", "note").with("turn", turn.as_str()).with("tone", "plain").with("of", "cut").with("text", UNKEPT));
        }
        self.behind(Some(&id));
        self.open.retain(|_, open| open.item.flag("behind"));
        // What was sent into it and not read goes with it (`clear_pending`,
        // `tasks/mod.rs`).
        if how == "stopped" {
            self.events.extend(self.out.forgotten());
        }
        let by_plan = crate::usage::codex::stopped_by_plan(&turn);
        if by_plan {
            // Its plan stops this turn: the chat may go on at the reset.
            self.events.push(Event::State(J::obj().with("usedUp", true)));
            self.tell_limit(self.limit.clone().or_else(|| Some(J::obj())));
        } else if how == "done" {
            self.tell_limit(None);
        }
        if how == "failed" {
            let why = self.failure(&id, &turn);
            self.set(why);
        }
        let now = self.turn.take();
        let began = now.map_or_else(js::now_ms, |now| now.began);
        let ms = turn.num("durationMs").unwrap_or_else(|| js::now_ms() - began);
        // Cards a stop closed were answered by nobody. What a sub-agent at
        // work asks waits on.
        if how != "done" {
            self.asks.retain(|_, ask| ask.request.is_none() || ask.item.get("in").is_some());
        }
        self.over_turns.insert(id.clone());
        self.set(J::obj().with("id", named(&id)).with("kind", "turn").with("began", began).with("end", how).with("ms", ms));
        if how == "done" {
            self.offer_plan();
        }
        self.give(Instant::now());
    }

    /// Its plan used up, and until when, or not: told the chat when it
    /// changed.
    fn tell_limit(&mut self, limit: Option<J>) {
        if limit != self.limit {
            self.events.push(Event::State(J::obj().with("limit", limit.clone().unwrap_or(J::Null))));
            self.limit = limit;
        }
    }

    /// What Codex works with now, as its server tells it.
    fn chosen(&mut self, settings: &J, effort: Option<&str>) {
        self.workspace_told(settings);
        self.model = settings.str("model").unwrap_or_default().to_owned();
        self.effort = effort.unwrap_or_default().to_owned();
        if let Some(tier) = settings.get("serviceTier") {
            self.tier = tier.as_str().unwrap_or_default().to_owned();
        }
        // A mode is Codex's where it tells one: a start's answer tells none,
        // and the mode chosen for it stays.
        if let Some(mode) = settings.get("collaborationMode").and_then(|m| m.str("mode")) {
            self.mode = mode.to_owned();
        }
        if self.wanted.as_deref() == Some(self.mode.as_str()) {
            self.wanted = None;
        }
        if let Some(approval) = settings.get("approvalPolicy") {
            let sandbox = settings.get("sandboxPolicy").or_else(|| settings.get("sandbox")).cloned().unwrap_or_default();
            // Plan First's own, which Moonship set: the person's choice stays.
            let planning = self.planning && approval.as_str() == Some(PLANNING.0) && matches!(sandbox.str("type").or_else(|| sandbox.as_str()), Some("readOnly" | "read-only"));
            if !planning {
                self.access = access_of(approval, settings.str("approvalsReviewer"), &sandbox).to_owned();
                self.told = Some((approval.clone(), settings.get("approvalsReviewer").cloned().unwrap_or(J::Null), sandbox));
                if self.access_next.as_deref() == Some(self.access.as_str()) {
                    self.access_next = None;
                }
            }
        }
        if self.mode != "plan" {
            self.base = effort.map_or(J::Null, J::from);
            self.put_away_plan();
        }
    }

    /// How fast it answers with Fast Mode "on" or "off", as Codex calls it.
    fn tier_for(&self, switched: &str) -> String {
        let fast = items::fast_tier(&self.models, &self.model).filter(|_| switched == "on");
        fast.unwrap_or(items::USUAL).to_owned()
    }

    /// A mode as Codex takes it, with its own words for what that means: it
    /// thinks as much as it did, or in its default mode as much as before
    /// it left that. Without a word on it, Codex would forget the choice.
    fn mode_of(&self, mode: &str) -> J {
        let effort = if mode == "plan" && !self.effort.is_empty() { J::from(self.effort.as_str()) } else { self.base.clone() };
        J::obj().with("mode", mode).with("settings", J::obj().with("model", self.model.as_str()).with("reasoning_effort", effort).with("developer_instructions", J::Null))
    }

    /// Whether Plan First holds: as the person chose it last, else as Codex
    /// told it.
    fn planning_now(&self) -> bool {
        self.wanted.as_deref().unwrap_or(self.mode.as_str()) == "plan"
    }

    /// Asks whether to start on the plan, as Codex's own program does, when
    /// that is the last thing that was said.
    fn offer_plan(&mut self) {
        let asks = self.asks.values().any(|ask| ask.request.is_none());
        if !self.planned || self.active || !self.planning_now() || asks {
            return;
        }
        self.notes += 1;
        let item = J::obj()
            .with("id", format!("implement-{}-{}", self.notes, &crate::chat::journal_id()[..8]))
            .with("kind", "ask")
            .with("of", "allow")
            .with("title", "Implement this plan?")
            .with("plan", self.plan.as_str())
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
        let Holder::Terminal { watch, .. } = &mut self.holder else { return };
        let shows = crate::screen_of(&watch.terminal.to_string()).is_ok_and(|screen| screen.rows().iter().any(|row| row.trim() == "Implement this plan?"));
        if shows {
            let session = self.session.clone();
            watch.write(b"\x1b", |told| told.session == session);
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
            J::Num(n) => format!("ask-{}-{n}", self.tag),
            other => format!("ask-{}-{}", self.tag, items::id(other.as_str().unwrap_or_default())),
        };
        let change = params.str("itemId").and_then(|id| self.open.get(id).map(|open| &open.item).or_else(|| self.edits.get(id))).and_then(|item| items::item(item, false, &self.folder));
        let card = items::card(&key, method, &params, change.as_ref());
        // What a chat cannot show of a server's nobody else would answer.
        if card.is_none() && method == items::SERVER_ASKS && !self.answered_there() {
            self.say(&J::obj().with("id", request.clone()).with("result", J::obj().with("action", "decline")));
            self.notes += 1;
            let id = format!("{}-{}", self.notes, &crate::chat::journal_id()[..8]);
            return self.note(&id, "warn", &form::declined(&params));
        }
        let mut item = card.unwrap_or_else(|| {
            let what = params.arr("questions").first().and_then(|q| q.str("question")).or_else(|| params.str("message"));
            ask_there(&key, what.unwrap_or(ASKS))
        });
        if form::is(&item) && self.answered_there() {
            item.set("action", there());
        }
        if let Some(name) = kin {
            // Its steps are not here. And Codex's own program keeps asking
            // what was answered elsewhere for a sub-agent: where it shows
            // the conversation, it is answered there.
            item.remove("step");
            let why = item.str("why").map_or_else(String::new, |why| format!("\n{why}"));
            item.set("why", format!("For a sub-agent: {name}{why}"));
            if self.answered_there() {
                if form::is(&item) {
                    item.remove("what");
                }
                for part in ["questions", "fields", "url"] {
                    item.remove(part);
                }
                item = only_there(item.with("of", "allow"));
            }
            if let Some(step) = params.str("threadId").and_then(|thread| self.helper_step(thread)) {
                item.set("in", step);
            }
        }
        self.asks.insert(key, Ask { request: Some(request.clone()), method: method.to_owned(), params, item: item.clone() });
        self.set(item);
    }

    fn answered(&mut self, id: u64, message: &J) {
        let error = message.get("error").map(|e| e.str("message").unwrap_or("It did not say why.").to_owned());
        match (self.pending.remove(&id), error) {
            (Some(For::Look(key, what)), error) => self.answered_for_panel(key, what, error.map_or_else(|| Ok(message.get("result").cloned().unwrap_or_default()), Err)),
            (Some(For::Whose(beside)), None) => self.whose(beside, message.get("result").unwrap_or(&J::Null)),
            (Some(For::Models), None) => self.models = message.get("result").map(|r| r.arr("data").to_vec()).unwrap_or_default(),
            (Some(For::Kept), None) => self.reverted(message.get("result").unwrap_or(&J::Null)),
            (Some(For::Runs(thread)), _) => self.runs(&thread, message.get("result")),
            (Some(For::Helper(asked)), error) => self.helper_answered(asked, error.map_or_else(|| Ok(message.get("result").cloned().unwrap_or_default()), Err)),
            (Some(For::Unused), None) => {
                let copy = message.get("result").and_then(|made| made.get("thread")).and_then(|thread| thread.str("id")).map(str::to_owned);
                if let Some(copy) = copy.filter(|copy| *copy != self.session) {
                    self.put_away(&copy);
                }
            }
            (Some(For::Message(uuid)), None) => {
                self.answered_roots(id, true);
                self.lags = false;
                self.events.extend(self.out.taken(&uuid));
                self.events.extend(self.out.read_later(&uuid).filter(|_| self.turn.is_some()));
                // A mode that went with it and changed nothing is never told.
                if self.changing == 0 && self.wanted.as_deref() == Some(self.mode.as_str()) {
                    self.wanted = None;
                }
            }
            (Some(For::Message(uuid)), Some(why)) => {
                self.answered_roots(id, false);
                if self.refuses_roots(&why) {
                    self.out.again(&uuid);
                    return self.give(Instant::now());
                }
                self.events.extend(self.out.failed(&uuid, &format!("Codex did not take it: {why}")));
            }
            // Taken: once nothing else is on its way and Codex told it, what
            // it tells decides again; a change that changed nothing is
            // never told.
            (Some(For::Mode), None) => {
                self.changing = self.changing.saturating_sub(1);
                if self.changing == 0 && self.wanted.as_deref() == Some(self.mode.as_str()) {
                    self.wanted = None;
                }
            }
            (Some(For::Mode), Some(why)) => {
                // Not taken: unless another is on its way, what Codex has
                // holds, and is shown.
                self.changing = self.changing.saturating_sub(1);
                if self.changing == 0 {
                    self.wanted = None;
                }
                self.tell_state();
                self.notes += 1;
                let id = format!("{}-{}", self.notes, &crate::chat::journal_id()[..8]);
                self.note(&id, "bad", &format!("Codex did not take it: {why}"));
            }
            (Some(For::Joined), None) => self.workspace_told(message.get("result").unwrap_or(&J::Null)),
            (Some(what @ (For::Choice | For::Model(_) | For::Joined)), Some(why)) => {
                if let For::Model(had) = what {
                    [self.model, self.effort, self.tier] = had;
                    self.tell_state();
                }
                self.notes += 1;
                let id = format!("{}-{}", self.notes, &crate::chat::journal_id()[..8]);
                self.note(&id, "bad", &format!("Codex did not take it: {why}"));
            }
            _ => {}
        }
    }

    /// Before a chat's own has a conversation, what its Terminal's program
    /// begins: the one begun in the chat's folder as that program started,
    /// once something is said in it.
    fn began_there(&mut self, method: &str, params: &J) {
        let folder = std::fs::canonicalize(&self.folder).ok().filter(|_| self.session.is_empty());
        let Some((thread, until, said)) = self.there.as_mut().filter(|_| folder.is_some()) else { return };
        match (method, thread.as_deref()) {
            ("thread/started", None) if Instant::now() < *until => {
                let begun = params.get("thread").cloned().unwrap_or_default();
                let cwd = begun.str("cwd").and_then(|cwd| std::fs::canonicalize(cwd).ok());
                if !begun.flag("ephemeral") && begun.str("parentThreadId").is_none() && cwd == folder {
                    *thread = begun.str("id").map(str::to_owned);
                }
            }
            // All that a client not in it hears of a turn begun there.
            ("thread/status/changed", Some(id)) if params.str("threadId") == Some(id) && params.get("status").and_then(|s| s.str("type")) == Some("active") => *said = true,
            _ => {}
        }
    }

    /// Turns newer than the newest Codex keeps were taken back, with the
    /// message each began with and all that came in them. A turn's id
    /// begins with when it began.
    fn reverted(&mut self, kept: &J) {
        let newest = kept.arr("data").first().and_then(|turn| turn.str("id")).unwrap_or_default().to_owned();
        let gone = self.over_turns.iter().chain(self.turn.iter().map(|turn| &turn.id)).filter(|id| id.as_str() > newest.as_str()).cloned().collect();
        self.taken_back(gone);
    }

    /// The turns `gone` are not in the conversation any more, each with the
    /// message it began with and all that came in it.
    fn taken_back(&mut self, gone: Vec<String>) {
        self.open.retain(|_, open| !gone.contains(&open.turn));
        let mut ids = Vec::new();
        for turn in &gone {
            self.over_turns.remove(turn);
            ids.push(named(turn));
            ids.extend(self.opened.remove(turn));
            self.not_given(turn);
        }
        self.turn.take_if(|turn| gone.contains(&turn.id));
        if !ids.is_empty() {
            self.events.push(Event::Gone(ids));
        }
    }

    /// Gives the server what waits for it: a message read in a turn that
    /// runs, or beginning one.
    fn give(&mut self, now: Instant) {
        if self.own_ref().is_some() && self.out.waits() && !self.beginning(now) {
            return;
        }
        if self.away.is_some() || self.socket.is_none() {
            return;
        }
        for going in self.out.next(self.turn.is_none(), now) {
            if self.turn.is_none() {
                self.of_repositories(&going.uuid);
            }
            let mut params = self.thread().with("clientUserMessageId", going.uuid.as_str()).with("input", items::input(&going.text, &going.files, false));
            // A mode chosen that Codex has not told back goes with the turn
            // too, which it keeps for those after.
            if let Some(mode) = going.with.map(str::to_owned).or_else(|| self.wanted.clone()) {
                params.set("collaborationMode", self.mode_of(&mode));
                self.wanted = Some(mode);
            }
            if going.with.map_or_else(|| self.planning_now(), |mode| mode == "plan") {
                // Plan First holds whatever the model does.
                let (approval, reviewer, sandbox) = PLANNING;
                params.set("approvalPolicy", approval);
                params.set("approvalsReviewer", reviewer);
                params.set("sandboxPolicy", J::obj().with("type", sandbox));
                self.planning = true;
            } else if self.access_next.is_some() || self.planning {
                // What it may do unasked, chosen since or before planning:
                // from this turn on.
                self.chosen_again(&mut params);
            }
            // The folder it was taken to: for this turn and all that follow.
            if self.lags && self.turn.is_none() {
                params.set("cwd", self.folder.as_str());
            }
            let roots = self.give_roots(&mut params);
            let request = self.call("turn/start", params, For::Message(going.uuid));
            if let Some(roots) = roots {
                self.gave_roots(request, roots);
            }
        }
    }

    /// What it may do unasked from its next turn on, where Codex does not have
    /// it so yet: chosen here, or what its profile has a new one begin with. A
    /// copy has what the conversation had that it is of, but for one of what
    /// was before its first turn, which begins anew.
    fn access_due(&self) -> Option<&str> {
        let anew = self.session.is_empty() && self.fork.as_ref().is_none_or(|fork| fork.at.is_none());
        let begins = self.begins.filter(|_| anew);
        self.access_next.as_deref().or(begins)
    }

    /// Tells `params` what the person chose Codex may do unasked, or what
    /// the thread had before Plan First where that was Codex's own.
    fn chosen_again(&mut self, params: &mut J) {
        self.planning = false;
        if let Some((approval, reviewer, sandbox)) = policy_of(self.access_next.as_deref().unwrap_or(&self.access)) {
            params.set("approvalPolicy", approval);
            params.set("approvalsReviewer", reviewer);
            params.set("sandboxPolicy", self.sandbox(sandbox));
        } else if let Some((approval, reviewer, sandbox)) = self.told.clone() {
            let sandbox = match sandbox.as_str().or_else(|| sandbox.str("type")) {
                Some("read-only") => self.sandbox("readOnly"),
                Some("workspace-write" | "workspaceWrite") => self.sandbox("workspaceWrite"),
                Some("danger-full-access") => self.sandbox("dangerFullAccess"),
                _ => sandbox,
            };
            params.set("approvalPolicy", approval);
            if !matches!(reviewer, J::Null) {
                params.set("approvalsReviewer", reviewer);
            }
            params.set("sandboxPolicy", sandbox);
        }
    }

    /// Whether a chat's own conversation is there for what waits: else the
    /// server is looked for, or why it cannot be is told.
    fn beginning(&mut self, now: Instant) -> bool {
        let Some(signin) = self.own_ref().map(|own| own.signin) else { return true };
        // The one begun in its Terminal is joined first.
        if matches!(self.there, Some((Some(_), _, true))) {
            return false;
        }
        if self.socket.is_none() {
            // Looked for anew: Codex may have been installed or updated
            // since.
            if self.away.is_none()
                && let Some(own) = self.own_mut()
            {
                own.find();
            }
            return false;
        }
        if signin && !self.signed_in(now + JOIN).unwrap_or(false) {
            self.signed_out();
            return false;
        }
        !self.session.is_empty() || self.begin(now)
    }

    /// The server was looked for: joined, or what waits fails for why not.
    fn found(&mut self, now: Instant) {
        let Some(found) = self.own_mut().and_then(Own::found) else { return };
        let away = self.away.is_some();
        let none = match found.and_then(|_| self.join()) {
            Ok(()) => None,
            Err(_) if away => {
                self.lost(now);
                Some(GONE.to_owned())
            }
            Err(why) => {
                self.socket = None;
                let why = if why == GONE { own::DOWN.to_owned() } else { why };
                self.events.extend(self.out.refuse(&why));
                Some(why)
            }
        };
        for (key, what, request) in self.own_mut().map(|own| std::mem::take(&mut own.asked)).unwrap_or_default() {
            let answer = none.clone().map_or_else(|| self.panel_asks(&key, &what, &request), Err);
            if let Some(answer) = answer.transpose() {
                self.events.push(Event::Answer(key, answer.map_err(Into::into)));
            }
        }
    }

    /// A message of the person's that this puts into the conversation.
    fn speak(&mut self, item: J, text: &str, after: bool, mode: Option<&'static str>) {
        self.set(item.clone());
        self.out.put(uuid_of(&crate::chat::journal_id()), item, text, after, mode);
        self.give(Instant::now());
    }

    /// The server went: what it was given and did not say it has may have
    /// arrived, and it is looked for again.
    fn lost(&mut self, now: Instant) {
        self.not_shown(GONE.into(), false);
        self.socket = None;
        self.pending.clear();
        self.early.clear();
        self.changing = 0;
        self.here = self.turn.take().filter(|turn| turn.told).map(|turn| turn.id).or(self.here.take());
        self.events.extend(self.out.lost());
        for (_, ask) in self.asks.drain() {
            self.events.push(Event::Set(ask.item.with("state", "gone")));
        }
        self.away.get_or_insert((now, now));
        let own = self.own_ref().is_some();
        if let Some((since, next)) = self.away.as_mut() {
            let away = now.saturating_duration_since(*since);
            *next = now + if own && away >= AWAY { (away / 4).clamp(SLOWER, SLOWEST) } else { AGAIN };
        }
    }

    /// Asks the Core what the Terminal shows: another conversation is another
    /// chat's.
    fn look(&mut self, now: Instant) {
        let Holder::Terminal { watch, pid } = &mut self.holder else { return };
        let pid = *pid;
        match watch.hear(now) {
            Some(Ok(told)) if (told.pid, &told.session) == (pid, &self.session) => {
                // As for a sub-agent.
                let asks = told.status == "blocked" && self.asks.values().all(|ask| ask.request.is_none()) && self.away.is_none();
                self.events.extend(self.elsewhere.tell(asks, ASKS, now));
            }
            Some(told) => self.over |= !self.catches_up(&told, now),
            None => {}
        }
    }

    fn tell_state(&mut self) {
        let mut can = ["images", "queue", "steer"].map(J::from).to_vec();
        // A chat's own goes on in its Terminal at any time, a turn and all.
        let own = self.own_ref().is_some();
        if own {
            can.extend(["terminal", "typed"].map(J::from));
        }
        can.push(J::from("unsend"));
        can.extend([if own { "rewind" } else { open::BACK }, "fork", "side"].map(J::from));
        // What its panels ask of Codex's server (0.29).
        can.extend(["mcp", "shell", "review"].map(J::from));
        let said = !self.session.is_empty() && self.fresh == opening::Fresh::No;
        if !self.active && said {
            can.push(J::from("clear"));
        }
        if self.active {
            can.push(J::from("stop"));
        } else if said {
            can.push(J::from("compact"));
        }
        let phase = match self.active {
            true if self.compacting => "compacting",
            true => "working",
            false => "quiet",
        };
        let mut options = items::options(&self.models, &self.model, &self.effort);
        // Beside them, a switch, where the model has it (0.51).
        let fast = items::fast_tier(&self.models, &self.model).map(|fast| crate::chat::drive::fast_mode(self.tier == fast));
        // What Codex may do unasked, in the words every agent's are said in,
        // and planning first, a switch beside them (0.29). As T3 Code's
        // `CodexAdapter.ts` and Orca's `codex-permission-policy.ts` map them.
        let access = self.access_due().unwrap_or(&self.access).to_owned();
        let mut modes: Vec<J> = ACCESS.iter().map(|(id, _, about)| crate::chat::drive::access_choice(id, id, about)).collect();
        modes.push(crate::chat::drive::plan_choice("plan", "Plans first and changes nothing"));
        let held = if access.is_empty() { "default".to_owned() } else { access.clone() };
        if access.is_empty() {
            modes.push(J::obj().with("id", "default").with("name", "Codex’s Settings").with("about", "As Codex's own settings say"));
        }
        let planning = self.planning_now();
        let shown = if planning { "Plan First".to_owned() } else { ACCESS.iter().find(|(id, ..)| *id == held).map_or("Codex’s Settings", |(_, name, _)| name).to_owned() };
        let mut mode = J::obj().with("id", "mode").with("name", "Mode").with("value", if planning { "plan" } else { held.as_str() }).with("shown", shown).with("choices", J::Arr(modes));
        if planning {
            mode.set("before", held.as_str());
        }
        options.push(mode);
        options.extend(fast);
        // The form of a chat's own is its program's to tell.
        let mut state = J::obj().with("phase", phase).with("can", J::Arr(can)).with("options", J::Arr(options));
        state.set("background", Some(self.helpers_at_work()).filter(|count| *count > 0).map_or(J::Null, J::from));
        if !own {
            state.set("follows", true);
            state.set("form", "chat");
        }
        if let Holder::Terminal { watch, .. } = &self.holder {
            state.set("cut", watch.cut_off());
        }
        if let Some(context) = &self.context {
            state.set("context", context.clone());
        }
        if let Some(usage) = &self.usage {
            state.set("usage", usage.clone());
        }
        if state.text() != self.state.text() {
            self.state = state.clone();
            self.events.push(Event::State(state));
        }
    }
}

/// What a sub-agent is called.
fn nick(thread: &J) -> String {
    thread.str("agentNickname").or_else(|| thread.str("name")).unwrap_or("it has no name").to_owned()
}

impl Driver for Joined {
    fn goes_by(&mut self, name: &str) {
        if self.session.is_empty() && let Some(own) = self.own_mut() {
            own.to_be = Some(name.to_owned());
        }
    }
    /// Codex's own program joins a chat's own conversation, whatever it
    /// does: the chat stays joined meanwhile.
    fn terminal(&mut self) -> Result<std::process::Command, String> {
        if self.fork.is_some() {
            return Err("Codex goes on from there with the next message: send it, then show the Terminal.".into());
        }
        let (folder, session, others) = (self.folder.clone(), self.session.clone(), self.others.clone());
        let own = self.own_mut().ok_or("It goes on in its Terminal already.")?;
        let command = own.terminal(&folder, &session, &others)?;
        own.beside = true;
        if session.is_empty() {
            self.there = Some((None, Instant::now() + THERE, false));
        }
        Ok(command)
    }

    /// Back from the Terminal: what was said there came as it was said.
    /// The person may have signed in there.
    fn reader(&mut self, _after: Option<&str>) -> Box<dyn FnOnce() -> Vec<J> + Send> {
        let signin = self.own_mut().is_some_and(|own| {
            own.beside = false;
            own.signin
        });
        self.there.take_if(|(_, _, said)| !*said);
        if signin && self.socket.is_some() {
            let _ = self.signed_in(Instant::now() + JOIN);
        }
        Box::new(Vec::new)
    }

    fn keeps(&self) -> bool {
        self.own_ref().is_some()
    }

    fn tells(&self) -> Option<&'static str> {
        self.own_ref().map(|_| "codex")
    }

    /// The conversation its own program in the Terminal holds since the
    /// person began it there (parity): joined anew and read from its start,
    /// or, where nothing was said in it yet, begun with the next message.
    fn take_up(&mut self, session: &str) -> Result<(), String> {
        if self.own_ref().is_none() {
            return Err("It goes on in the Terminal already.".into());
        }
        // A turn of the conversation before is followed to its end first.
        if self.active || self.turn.is_some() {
            return Err("Codex is working: stop it first.".into());
        }
        self.there = None;
        self.session = session.to_owned();
        self.context = None;
        self.usage = None;
        self.events.push(Event::Session(session.to_owned()));
        if !session.is_empty() {
            self.lost(Instant::now());
        }
        // Nothing of the conversation before goes on in this one.
        (self.turn, self.here) = (None, None);
        self.over_turns.clear();
        self.opened.clear();
        self.open.clear();
        self.helping.clear();
        self.planned = false;
        self.tell_state();
        Ok(())
    }

    /// In a Terminal what a sub-agent does goes on by itself, whatever the
    /// program there shows.
    fn busy(&self) -> bool {
        self.active || self.own_ref().is_some() && self.helped()
    }

    fn can_go_back(&self) -> bool {
        self.own_ref().is_some_and(|own| !own.beside)
    }

    fn knows_typed(&self) -> bool {
        true
    }

    fn withdraw(&mut self, id: &str) -> Withdrawn {
        self.out.withdraw(id, Withdrawn::Not("Codex has it already and gives it back only when it is stopped: press Stop."))
    }

    fn go_back(&mut self, back: &Back) -> Result<J, String> {
        if self.active || self.turn.is_some() {
            return Err("Codex is working: stop it first.".into());
        }
        if !self.can_go_back() {
            return Err("It goes on in the Terminal now: bring the chat back first.".into());
        }
        // A copy not made yet is cut in the conversation it copies.
        let from = match &self.fork {
            Some(fork) if self.session.is_empty() => fork.from.clone(),
            _ => self.session.clone(),
        };
        let at = back.previous.as_deref().and_then(|turn| turn.strip_prefix("t-")).map(str::to_owned);
        let fork = crate::chat::drive::back::Fork { from, at, whole: false };
        if !self.session.is_empty() {
            self.was = Some(self.session.clone());
        }
        self.session.clear();
        self.events.push(Event::Session(String::new()));
        self.events.push(Event::Head(J::obj().with("fork", fork.json())));
        self.fork = Some(fork);
        self.tell_state();
        Ok(J::Null)
    }

    fn undo_back(&mut self, was: &J) -> Result<(), String> {
        if self.active || self.turn.is_some() {
            return Err("Codex is working: stop it first.".into());
        }
        self.session = was.str("session").unwrap_or_default().to_owned();
        self.was = None;
        self.fork = crate::chat::drive::back::Fork::of(was.get("fork"));
        // Joined again, so that the server has it loaded.
        if !self.session.is_empty() && self.socket.is_some() {
            self.call("thread/resume", self.with_env(self.thread().with("excludeTurns", true)), For::Joined);
        }
        self.tell_state();
        Ok(())
    }

    fn follows(&self) -> bool {
        self.own_ref().is_none()
    }

    fn opens(&self) -> bool {
        self.own_ref().is_none()
    }

    fn conversation(&self) -> Option<String> {
        self.own_ref().is_none().then(|| self.session.clone())
    }

    fn home(&self) -> Option<PathBuf> {
        match self.holder {
            Holder::Terminal { pid, .. } => crate::codex::home(pid),
            Holder::Chat(_) => None,
        }
    }

    fn may_open(&mut self, what: &open::Open) -> Result<(), open::Refusal> {
        self.may_show(what)
    }

    fn open(&mut self, what: open::Open) -> Result<(), open::Refusal> {
        self.show(&what)
    }

    /// What its Terminal shows now, not a moment ago; also what it showed
    /// before this had it show another.
    fn serves(&mut self, session: &str) -> bool {
        if self.own_ref().is_some() {
            return true;
        }
        self.look(Instant::now());
        !self.over && (session == self.session || self.earlier.iter().any(|earlier| earlier == session))
    }

    fn over(&self) -> bool {
        self.over
    }

    fn clients(&mut self, count: usize) {
        if let Holder::Terminal { watch, .. } = &mut self.holder {
            watch.clients(count);
        }
    }

    /// It leaves the server, which else would keep the conversation open for
    /// it.
    fn slept(&mut self) -> Option<(Watch, Told)> {
        let Holder::Terminal { watch, .. } = &mut self.holder else { return None };
        let slept = watch.slept()?;
        self.lost(Instant::now());
        self.events.extend(self.out.give_back());
        Some(slept)
    }

    /// Joined again as after a server that went: only what is new is told.
    fn woke(&mut self, watch: &mut Watch, told: &Told) -> Result<(), String> {
        if let Holder::Terminal { pid, .. } = &mut self.holder {
            *pid = told.pid;
        }
        self.join().inspect_err(|_| self.socket = None)?;
        if let Holder::Terminal { watch: ours, .. } = &mut self.holder {
            std::mem::swap(&mut **ours, watch);
        }
        Ok(())
    }

    /// A chat's own does not begin in a folder the person has not trusted.
    fn blocked(&self) -> bool {
        self.own_ref().is_some_and(|own| !own.gate.open())
    }

    fn waits_for_person(&self) -> bool {
        self.blocked()
    }

    fn waiting(&mut self) {
        if let Some(card) = self.own_mut().and_then(|own| own.gate.ask()) {
            self.events.push(Event::Set(card));
        }
    }

    fn stays(&mut self, ordered: bool) {
        if let Holder::Terminal { watch, .. } = &mut self.holder {
            watch.stays(ordered);
        }
    }

    fn minds(&mut self, at_work: bool) {
        if let Holder::Terminal { watch, .. } = &mut self.holder {
            watch.minds(at_work);
        }
    }

    /// Before a message goes: the server reads the folder as its
    /// conversation begins, and a repository that joined the project since
    /// comes with the next turn.
    fn about(&mut self) {
        if let Some(own) = self.own_mut() {
            own.gate.look();
        }
    }

    fn fds(&self) -> Vec<std::os::fd::RawFd> {
        self.socket.iter().map(Socket::fd).collect()
    }

    fn ready(&mut self, _fd: std::os::fd::RawFd) {
        self.hear_early();
        for message in self.heard() {
            self.hear(&message);
        }
        if self.socket.as_ref().is_some_and(Socket::gone) {
            self.lost(Instant::now());
        }
        self.tell_state();
    }

    fn wake(&self) -> Option<Instant> {
        let held = self.holds.values().min().copied().filter(|_| self.away.is_none());
        let watched = match &self.holder {
            // Nobody is there, and it stays for what runs.
            Holder::Terminal { watch, .. } if held.is_some() && watch.left(Instant::now()) => None,
            Holder::Terminal { watch, .. } => Some(watch.wake()),
            // While the server is looked for.
            Holder::Chat(own) => own.finding().then(|| Instant::now() + Duration::from_millis(20)),
        };
        let begins = match self.fresh {
            opening::Fresh::Begins(at, _) if self.away.is_none() => Some(at),
            _ => None,
        };
        [watched, held, begins, self.shows.as_ref().map(opening::Shows::wake), self.away.map(|(_, next)| next), self.out.wake(), self.sign_in.wake()].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        // Also what came as a conversation was begun, or could not be opened.
        self.hear_early();
        self.hear_opened();
        if let Holder::Terminal { watch, .. } = &mut self.holder {
            if watch.left(now) && !self.out.under_way() && self.holds.is_empty() && self.shows.is_none() {
                self.over = true;
                return;
            }
            if watch.due(now, false) {
                self.look(now);
            }
            self.go_on_showing(now);
            self.join_begun(now);
            self.ask_what_runs(now);
            if let Some((since, next)) = self.away.filter(|_| !self.over) {
                if now >= since + AWAY {
                    self.over = true;
                } else if now >= next && self.join().is_err() {
                    self.lost(now);
                }
            }
        } else {
            // What was said in its Terminal began its conversation: joined
            // as one found again.
            if self.session.is_empty()
                && matches!(self.there, Some((Some(_), _, true)))
                && let Some((Some(thread), ..)) = self.there.take()
            {
                self.session = thread.clone();
                self.events.push(Event::Session(thread));
                self.lost(now);
            }
            // A chat's own never ends with the server: it is looked for
            // again, slower once it was away long, which is said.
            if let Some((since, next)) = self.away {
                let say = now >= since + AWAY && self.own_ref().is_some_and(|own| own.away.is_none());
                if let Some(own) = self.own_mut().filter(|_| now >= next) {
                    own.find();
                    // Looked for now: what it finds tells when next.
                    self.away = Some((since, now + AGAIN));
                }
                if say {
                    self.helpers_cut();
                    self.notes += 1;
                    let id = format!("away-{}-{}", self.notes, &crate::chat::journal_id()[..8]);
                    self.note(&id, "bad", GONE);
                    if let Some(own) = self.own_mut() {
                        own.away = Some(format!("note-{id}"));
                    }
                }
            }
            self.found(now);
        }
        self.events.extend(self.out.late(GONE, now));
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
        // `/init` with Codex's own words; the conversation shows `/init`.
        if command == Some("init") && message.text.trim() == "/init" {
            let words = self.init()?;
            let item = J::obj().with("id", message.id).with("kind", "user").with("text", "/init").with("files", J::Arr(Vec::new())).with("key", message.key);
            self.out.put(uuid_of(message.key), item, words, false, None);
            self.give(Instant::now());
            return Ok(false);
        }
        if let Some(command) = command.filter(|command| COMMANDS.contains(command)) {
            return Err(format!("Codex takes /{command} in the Terminal only."));
        }
        let item = J::obj().with("id", message.id).with("kind", "user").with("text", message.text).with("files", J::Arr(message.files.to_vec())).with("key", message.key);
        self.out.put(uuid_of(message.key), item, message.text, false, None);
        if let Some((_, next)) = self.away.as_mut() {
            *next = Instant::now();
        }
        self.give(Instant::now());
        // Its turn begins when Codex says so.
        Ok(false)
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let id = ask.str("id").unwrap_or_default();
        let choice = answer.str("choice").unwrap_or_default();
        let (there, goes_on) = (self.socket.is_some(), !self.session.is_empty());
        if let Some(own) = self.own_mut()
            && let Some(yes) = own.gate.answer(id, choice)
        {
            if yes && own.gate.open() {
                if !there {
                    own.find();
                }
            } else if yes {
                self.waiting();
            } else {
                let refused = own.gate.refused(goes_on);
                self.events.push(Event::Set(refused));
                self.events.push(Event::NotStarted);
            }
            return Ok(false);
        }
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

    fn closed(&mut self) {
        // The server would go on, seen by nobody. Codex's own program leaves
        // it so; who closes a chat that works has been asked, and means it.
        if self.own_ref().is_none() || self.session.is_empty() {
            return;
        }
        let own = (self.session.clone(), self.turn.as_ref().map(|turn| turn.id.clone()));
        let until = Instant::now() + CLOSING;
        let helping = std::mem::take(&mut self.helping).into_iter().filter_map(|(thread, helper)| Some((thread, helper.left()?)));
        for (thread, turn) in std::iter::once(own).chain(helping) {
            let thread = J::obj().with("threadId", thread);
            if let Some(turn) = turn {
                let _ = self.exchange("turn/interrupt", thread.clone().with("turnId", turn), until);
            }
            // What its commands left running.
            let _ = self.exchange("thread/backgroundTerminals/clean", thread, until);
        }
    }

    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        let turn = self.turn.as_ref().map(|turn| turn.id.clone()).ok_or("Codex has nothing to stop.")?;
        self.call("turn/interrupt", self.thread().with("turnId", turn), For::Choice);
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let value = value.as_str().ok_or("Choose one of the choices.")?;
        // Before a chat's own conversation begins: kept for its start.
        if self.session.is_empty()
            && let Some(own) = self.own_mut()
        {
            let kept = Some(value.to_owned());
            let access = policy_of(value).is_some();
            match id {
                "model" => own.chosen.model = kept,
                "effort" => own.chosen.effort = kept,
                "fast" => {}
                // Choosing what it may do leaves planning, as with Claude.
                "mode" if access => own.chosen.mode = None,
                "mode" => own.chosen.mode = kept,
                _ => return Err("Codex has no such option.".into()),
            }
            match id {
                "model" => self.model = value.to_owned(),
                "effort" => self.effort = value.to_owned(),
                "fast" => {
                    self.tier = self.tier_for(value);
                    let tier = Some(self.tier.clone());
                    if let Some(own) = self.own_mut() {
                        own.chosen.tier = tier;
                    }
                }
                _ if access => {
                    self.mode = "default".to_owned();
                    self.wanted = Some("default".to_owned());
                    self.access_next = Some(value.to_owned());
                    self.events.push(Event::Chosen("access", value.to_owned()));
                }
                _ => {
                    self.mode = if value == "plan" { "plan" } else { "default" }.to_owned();
                    self.wanted = Some(self.mode.clone());
                }
            }
            self.tell_state();
            return Ok(());
        }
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
                // Nor may it have another speed.
                if !matches!(self.tier.as_str(), "" | items::USUAL) && items::fast_tier(&self.models, value) != Some(&self.tier) {
                    params.set("serviceTier", items::USUAL);
                }
            }
            "effort" => params.set("effort", value),
            "fast" => params.set("serviceTier", self.tier_for(value)),
            // What it may do unasked goes with the next turn, which Codex
            // keeps for those after; planning, if on, ends.
            "mode" if policy_of(value).is_some() => {
                self.access_next = (value != self.access).then(|| value.to_owned());
                self.events.push(Event::Chosen("access", value.to_owned()));
                // For a chat that opens this conversation again.
                own::keep_access(&self.session, value);
                if !self.planning_now() {
                    self.tell_state();
                    return Ok(());
                }
                params.set("collaborationMode", self.mode_of("default"));
                self.wanted = Some("default".to_owned());
            }
            "mode" => {
                let mode = if value == "plan" { "plan" } else { "default" };
                params.set("collaborationMode", self.mode_of(mode));
                self.wanted = Some(mode.to_owned());
            }
            _ => return Err("Codex has no such option.".into()),
        }
        // What was chosen holds from now: a mode names the model with how much
        // it thinks, and one chosen before Codex told of these would take them
        // back. Of a conversation that nothing was said in it tells nothing.
        let had = For::Model([self.model.clone(), self.effort.clone(), self.tier.clone()]);
        for (what, kept) in [("model", &mut self.model), ("effort", &mut self.effort), ("serviceTier", &mut self.tier)] {
            if let Some(chosen) = params.str(what) {
                *kept = chosen.to_owned();
            }
        }
        self.tell_state();
        // So does a mode, for the next message too.
        let mode = id == "mode";
        self.call("thread/settings/update", params, if mode { For::Mode } else { had });
        if mode {
            self.changing += 1;
            self.tell_state();
        }
        Ok(())
    }

    fn act(&mut self, item: &J, action: &str) -> Result<(), String> {
        match action {
            "stop" => self.stop_helper(item.str("id").unwrap_or_default()),
            _ => Err("Codex has nothing to do about this here.".into()),
        }
    }

    fn asks(&mut self, key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        self.panel_asks(key, what, request)
    }

    fn commands(&mut self) -> J {
        J::Arr(vec![
            J::obj().with("name", "/compact").with("about", "Sum up the conversation so far, to make room").with("hint", "").with("from", "agent"),
            J::obj().with("name", "/init").with("about", "Write an AGENTS.md with what Codex should know of this project").with("hint", "").with("from", "agent"),
        ])
    }

    fn control(&mut self, what: &str, _request: &J) -> Result<(), String> {
        match what {
            "compact" if self.active => Err("Compact once it is quiet.".into()),
            "compact" if self.away.is_some() => Err(GONE.into()),
            "compact" => {
                self.call("thread/compact/start", self.thread(), For::Choice);
                Ok(())
            }
            // A chat's own begins another conversation at Codex's (0.29),
            // as `/new` does there; what was said stays in sight. One in a
            // Terminal does so there (`open`).
            "clear" if self.own_ref().is_none() => Err(open::in_the_terminal().why),
            "clear" if self.active => Err("Begin anew once it is quiet.".into()),
            "clear" => {
                // The chat goes on with what it may do now.
                if self.access_next.is_none() && policy_of(&self.access).is_some() {
                    self.access_next = Some(self.access.clone());
                }
                self.session.clear();
                self.context = None;
                self.events.push(Event::Session(String::new()));
                // The copy it was to go on in after a going back is not of
                // this one.
                self.was = None;
                if self.fork.take().is_some() {
                    self.events.push(Event::Head(J::obj().with("fork", J::Null)));
                }
                self.notes += 1;
                let id = format!("anew-{}-{}", self.notes, self.tag);
                self.note(&id, "plain", &crate::chat::talk::anew("Codex"));
                self.tell_state();
                Ok(())
            }
            _ => Err("Do it in the Terminal.".into()),
        }
    }
}

/// The turn an item is shown in: none for a command the person ran with
/// `!`, which stands on its own line as the person's, as in a Pi chat.
fn in_turn(shown: &J, turn: &str) -> J {
    if shown.str("by") == Some("you") { J::Null } else { J::from(named(turn).as_str()) }
}

/// Moonship's words for what Codex may do unasked, with what each means
/// for Codex (0.29), as its sandbox and approval policy for each do it
/// (`exec_policy.rs`: in a sandbox, a command runs unasked and one it stops
/// fails, unless Codex asks to go further).
const ACCESS: [(&str, &str, &str); 4] = [
    ("ask", "Ask Before Edits", "Reads and runs commands where they can change nothing; asks you before an edit, and when Codex wants a command to go further"),
    ("edits", "Accept Edits", "Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network"),
    ("auto", "Auto", "Works in the workspace and the temporary folders; Codex’s reviewer allows or refuses the rest, without asking you"),
    ("full", "Full Access", "Edits any file, runs anything and uses the network without asking"),
];

/// Under a turn stopped in an answer, whose words Codex did not keep.
const UNKEPT: &str = "Codex kept none of this answer, and will not know these words.";

/// What Codex may do in a turn of Plan First, whatever the model does: it
/// reads, and nothing can be written, nor is anyone asked to allow more.
/// Codex's own Plan mode is words to the model alone: it sets no sandbox
/// (`collaboration_mode_presets.rs`, `templates/plan.md`), and a write in it
/// went through where the person had chosen Accept Edits.
const PLANNING: (&str, &str, &str) = ("never", "user", "readOnly");

/// How Codex is told a choice: its approval policy, who reviews what it
/// asks, and its sandbox, as T3 Code's `codexRuntimeModeTurnDefaults` and
/// Orca's `codexStructuredPermissionPolicy` give them.
fn policy_of(access: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match access {
        "ask" => ("on-request", "user", "readOnly"),
        "edits" => ("on-request", "user", "workspaceWrite"),
        "auto" => ("on-request", "auto_review", "workspaceWrite"),
        "full" => ("never", "user", "dangerFullAccess"),
        _ => return None,
    })
}

/// Which of Moonship's words a thread's approval policy, reviewer and
/// sandbox are; "" where they are a mix of Codex's own.
fn access_of(approval: &J, reviewer: Option<&str>, sandbox: &J) -> &'static str {
    let sandbox = sandbox.str("type").or_else(|| sandbox.as_str()).unwrap_or_default();
    approval.as_str().and_then(|approval| crate::profiles::access::of_codex(approval, reviewer, sandbox)).unwrap_or_default()
}
