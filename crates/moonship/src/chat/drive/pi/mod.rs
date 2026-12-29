//! Pi as a chat: its own program in RPC mode (`pi --mode rpc`), one JSON
//! object a line both ways (Pi's docs/rpc.md, rpc-commands.md, json.md).
//! One process, one conversation: Pi's own session, named by Moonship
//! (`--session-id`), so that the same one goes on in a Terminal (`pi
//! --session-id`), after a rest, and from Resume a Conversation.
//!
//! A message is `prompt`, one while it works `steer`; a turn ends with
//! `agent_settled`. Stop takes back what waits in Pi's queue and aborts,
//! as Esc does in Pi. Its model and effort are this conversation's
//! (`set_model`, `set_thinking_level`: Pi's RPC keeps them for the
//! conversation alone, where its own `/model` may make one its default
//! too), its questions those its extensions ask
//! (`extension_ui_request`), its context what `get_session_stats` tells.
//! Pi keeps no Moonship trust card: in RPC mode it reads a project's own
//! files only where Pi itself was told to trust them.
//!
//! Going back stays in the one conversation, whose file keeps both ways, as
//! with Pi's own `/tree`. Pi writes down no going back in which nothing is
//! said, so it goes there as the next message does, by a command of an
//! extension it is started with for that alone (`back.mjs`).

pub mod copy;
pub mod file;
pub mod follow;
mod line;

use super::back::Fork;
use super::process::Process;
use super::{Driver, Event, Message, Withdrawn, offers};
use crate::agents::Agent;
use crate::agents::folders::Folders;
use crate::chat::failed::Failed;
use crate::chat::js::J;
use crate::chat::talk::Back;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long Pi may take to answer its first question.
const BOOT: Duration = Duration::from_secs(90);
/// The most read of a file to show an edit of it as the change it makes.
const READ_MOST: u64 = 4 << 20;
/// Of how many things its extensions say how they stand.
const SAYS: usize = 12;
/// The command of Moonship's own that has Pi go back (`back.mjs`).
const BACK: &str = "moonship-back";

/// A count of tokens as a person reads it: 120k, 950.
fn thousands(n: u64) -> String {
    if n >= 1000 { format!("{}k", (n + 500) / 1000) } else { n.to_string() }
}

/// What Pi's own prompt runs of a text it is given (interactive-mode.js,
/// `onSubmit`): trimmed, one that begins with `!!` runs what follows without
/// giving its output to the model, one that begins with `!` runs it with;
/// whether its output is kept from the model, and the command.
pub(super) fn runs(text: &str) -> Option<(bool, &str)> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (hidden, rest) = match text.strip_prefix("!!") {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('!')?),
    };
    let command = rest.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    (!command.is_empty()).then_some((hidden, command))
}

/// The line a `shell` request runs in a chat with Pi, on either road: what
/// followed the `!` the person typed into the chat's empty field, one line,
/// read as Pi's prompt reads `!` and it (`!!` keeps its output from the
/// model). The only way a chat with Pi runs a command: a message that
/// begins with `!` is words, as it is for every agent, so that a paste, a
/// draft taken up, words handed over and a message from the queue never run.
pub(super) fn shell_line(command: &str) -> Option<(bool, String)> {
    let command = command.trim();
    if command.contains(['\n', '\r']) {
        return None;
    }
    let line = format!("!{command}");
    runs(&line).map(|(hidden, command)| (hidden, command.to_owned()))
}

/// The name of a thinking level.
fn level_name(level: &str) -> String {
    match level {
        "off" => "Off".into(),
        "minimal" => "Minimal".into(),
        "low" => "Low".into(),
        "medium" => "Medium".into(),
        "high" => "High".into(),
        "xhigh" => "Extra high".into(),
        "max" => "Max".into(),
        other => other.to_owned(),
    }
}

/// The model as an option of the chat's, called `shown`.
fn model_option(value: &str, shown: &str, choices: Vec<J>) -> J {
    J::obj().with("id", "model").with("name", "Model").with("value", value).with("shown", shown).with("choices", J::Arr(choices))
}

/// How hard it thinks: none where its model does not, with one level alone.
fn effort_option(level: &str, levels: &[String]) -> Option<J> {
    let choices = || levels.iter().map(|l| J::obj().with("id", l.as_str()).with("name", level_name(l))).collect();
    (levels.len() > 1).then(|| J::obj().with("id", "effort").with("name", "Effort").with("value", level).with("shown", level_name(level)).with("choices", J::Arr(choices())))
}

/// Whether `model`, as Pi describes it, takes pictures.
fn takes_pictures(model: &J) -> bool {
    model.arr("input").iter().any(|kind| kind.as_str() == Some("image"))
}

/// What fills the context, of what Pi `counted`: known once it answered.
fn room(counted: &J) -> Option<J> {
    let usage = counted.get("contextUsage")?;
    let (used, of) = (usage.num("tokens")?, usage.num("contextWindow")?);
    (used >= 0.0 && of > 0.0).then(|| J::obj().with("used", used).with("of", of))
}

/// What the whole conversation took so far, as the panel beside it shows it:
/// input, cached, output and cost.
fn took(counted: &J) -> Option<J> {
    let tokens = counted.get("tokens")?;
    let count = |key: &str| tokens.num(key).filter(|n| *n >= 0.0 && *n < 1e13).unwrap_or(0.0);
    let usage = J::obj().with("input", count("input") + count("cacheWrite")).with("cached", count("cacheRead")).with("output", count("output"));
    Some(match counted.num("cost").filter(|c| *c >= 0.0 && *c < 1e9) {
        Some(cost) => usage.with("cost", cost),
        None => usage,
    })
}

/// A card Pi's extension waits on: Pi's id, the card, its question's
/// choices, and when Pi answers it by itself.
#[derive(Debug)]
struct Asked {
    id: String,
    method: String,
    card: J,
    options: Vec<String>,
    until: Option<Instant>,
    /// A confirm's title and message: what a yes for the chat is kept by.
    key: String,
}

/// A message given into a turn that Pi has not read yet: its item, its words
/// as Pi was told them, and what it was given with, as it is given again.
#[derive(Debug, Clone)]
struct Given {
    item: String,
    words: String,
    command: J,
}

#[derive(Debug)]
pub struct Pi {
    chat: String,
    folder: String,
    session: String,
    /// What the person chose, as "provider/id" and a thinking level.
    model: Option<String>,
    effort: Option<String>,
    process: Option<Process>,
    /// What the chat is called, until Pi has made the copy it begins as: it
    /// does as it starts (`copy`).
    fork: Option<String>,
    /// The message gone back to before, by its name in Pi's file, until
    /// something was said from there; and why Pi did not go.
    back: Option<String>,
    stays: Option<String>,
    /// The Terminal's Pi this chat came from: it goes first.
    after: Option<i32>,
    after_since: Option<Instant>,
    /// Pi told its state, and what was chosen is set.
    ready: bool,
    booted: Option<Instant>,
    /// What it was given of the person's MCP servers.
    servers: super::servers::Servers,
    next: u64,
    pending: HashMap<String, &'static str>,
    /// What waits for Pi to be ready.
    held: Vec<J>,
    events: Vec<Event>,
    /// A turn runs, Pi works, and whether it was stopped.
    turn: bool,
    working: bool,
    stopping: bool,
    /// How the turn ends, as its last answer said, and why where it failed:
    /// told once the turn ends so, since Pi may try again.
    end: Option<&'static str>,
    why: Option<Failed>,
    /// The message that began the turn, until Pi took it.
    first: Option<String>,
    /// Messages given while it worked that it has not read yet, in order.
    given: VecDeque<Given>,
    /// Those of them that are asked back: the others go to it again.
    back_asked: Vec<String>,
    /// Of those, the item each request of Pi's carries.
    steers: HashMap<String, String>,
    /// Pi has yet to tell the turn's own message back: the next one it
    /// tells is that, never one given while it works.
    opening: bool,
    /// The parts of the answer that streams: by their place in it, the
    /// item, its kind, and what came.
    parts: HashMap<u64, (String, &'static str, String)>,
    /// When each thought of it began: it tells how long it took, as every
    /// agent's does.
    thoughts: HashMap<String, Instant>,
    answers: u64,
    steps: HashMap<String, J>,
    asks: HashMap<String, Asked>,
    asked: u64,
    /// What its extensions say of themselves for now (0.53), by the names they
    /// give it, in the order they first said it.
    says: Vec<(String, String)>,
    /// The confirms said yes to for the rest of this chat, by their title
    /// and message (T3's `sessionApprovals`, provider-pi adapter.ts).
    allowed: HashSet<String>,
    /// The runs Pi began by itself, for their turns' ids.
    own: u64,
    /// A command of the person's (`!` or `!!` in Pi's prompt) that runs:
    /// the id of Pi's `bash` and its step.
    bash: Option<(String, J)>,
    /// What it offers: models, levels of thinking, commands; and the models
    /// asked for where it does not run.
    asks_for: offers::Asks,
    models: Vec<J>,
    levels: Vec<String>,
    commands: Vec<J>,
    /// Its model now, as "provider/id", and its level of thinking.
    current: Option<String>,
    thinking: Option<String>,
    title: Option<String>,
    /// Its file of the conversation, and where it stood when the Terminal
    /// took the conversation.
    file: Option<PathBuf>,
    handed: Option<(Option<PathBuf>, u64)>,
    compacting: bool,
    /// The project's repositories as Pi was told of them as it started, and
    /// those that the conversation has.
    told: Folders,
    had: super::joins::Had,
    /// This run's own mark in the ids it makes.
    nonce: String,
    notes: u64,
}

impl Pi {
    pub fn new(chat: &str, folder: &str, session: &str, model: Option<String>, effort: Option<String>) -> Pi {
        Pi {
            chat: chat.to_owned(),
            folder: folder.to_owned(),
            session: session.to_owned(),
            model,
            effort,
            process: None,
            fork: None,
            back: None,
            stays: None,
            after: None,
            after_since: None,
            ready: false,
            booted: None,
            servers: Default::default(),
            next: 0,
            pending: HashMap::new(),
            held: Vec::new(),
            events: Vec::new(),
            turn: false,
            working: false,
            stopping: false,
            end: None,
            why: None,
            first: None,
            given: VecDeque::new(),
            back_asked: Vec::new(),
            steers: HashMap::new(),
            opening: false,
            parts: HashMap::new(),
            thoughts: HashMap::new(),
            answers: 0,
            steps: HashMap::new(),
            asks: HashMap::new(),
            asked: 0,
            says: Vec::new(),
            allowed: HashSet::new(),
            own: 0,
            bash: None,
            asks_for: Default::default(),
            models: Vec::new(),
            levels: Vec::new(),
            commands: Vec::new(),
            current: None,
            thinking: None,
            title: None,
            file: None,
            handed: None,
            compacting: false,
            told: Folders::default(),
            had: super::joins::Had::new(&Folders::of(Path::new(folder))),
            nonce: crate::chat::journal_id().chars().take(8).collect(),
            notes: 0,
        }
    }

    /// What the chat's `head` says of the project's repositories.
    pub fn knows(&mut self, head: &J) {
        self.had.knows(head);
    }

    /// Opened again, or taken up, Pi begins with the next message only: what it
    /// can is told before, and what there is to choose as it was told last.
    pub fn opened(&mut self) {
        if let Some((told, young)) = offers::had(Agent::Pi) {
            self.models = told.arr("models").to_vec();
            if young && !self.models.is_empty() {
                self.asks_for.need_not();
            }
        }
        // It goes on as it was, where nothing else was chosen.
        let [model, level] = file::file_of(&self.session, &self.folder).map(|file| file::worked_with(&file)).unwrap_or_default();
        self.current = self.model.clone().or(model);
        self.thinking = self.effort.clone().or(level);
        self.levels_of_before();
        self.events.push(Event::State(J::obj().with("can", self.can()).with("options", self.options())));
    }

    /// How hard the model can think that it goes on with, by Pi's own list of
    /// them: Pi says it itself once it runs.
    fn levels_of_before(&mut self) {
        let now = self.model_now().cloned();
        let model = now.and_then(|row| crate::models::of_pi(&J::obj().with("models", J::Arr(vec![row]))).pop());
        self.levels = model.map(|model| model.efforts).unwrap_or_default();
    }

    /// Somebody looks at a chat whose Pi begins with the next message: models
    /// that are none, or of long ago, are asked for.
    fn asks_before(&mut self) {
        if self.process.is_some() || !self.models.is_empty() && !self.asks_for.may_tell() {
            return;
        }
        let Some(program) = crate::profiles::program(Agent::Pi) else { return self.asks_for.need_not() };
        self.asks_for.ask(move || crate::models::raw_of(Agent::Pi.name(), &program));
    }

    fn told_before(&mut self) {
        let Some(models) = self.asks_for.told().filter(|models| !models.is_empty() && self.process.is_none()) else { return };
        offers::says(Agent::Pi, J::obj().with("models", J::Arr(models.clone())));
        self.models = models;
        self.levels_of_before();
        self.events.push(Event::State(J::obj().with("can", self.can()).with("options", self.options())));
    }

    /// Starts Pi only once process `pid`, the Terminal's, is gone.
    pub fn after(&mut self, pid: Option<i32>) {
        self.after = pid;
        self.after_since = pid.map(|_| Instant::now());
    }

    /// Begins as a copy of another conversation up to an answer of it, and
    /// goes on from before a message, as the chat's `head` says.
    pub fn forked(&mut self, head: &J) {
        self.fork = Fork::of(head.get("fork")).map(|_| head.str("title").unwrap_or_default().to_owned());
        self.back = head.str("before").map(str::to_owned);
    }

    /// The words that begin Pi in this conversation: with what it makes its
    /// copy of, where that is not made yet.
    fn words(&mut self) -> Vec<String> {
        let mut words = vec!["--session-id".to_owned(), self.session.clone()];
        if self.fork.is_none() || file::file_of(&self.session, &self.folder).is_some() {
            return words;
        }
        match copy::waiting(&self.chat) {
            Some(kept) => words.extend(["--fork".to_owned(), kept.display().to_string()]),
            None => {
                self.note("warn", "Pi has no record of this conversation on this computer: it goes on without what was said before.");
                self.copied();
            }
        }
        words
    }

    /// Pi has its copy, if it was to make one: what the chat is called then.
    fn copied(&mut self) -> Option<String> {
        let title = self.fork.take()?;
        copy::made(&self.chat);
        self.events.push(Event::Head(J::obj().with("fork", J::Null)));
        Some(title)
    }

    /// Starts `pi` in RPC mode, and asks it what it is and offers.
    pub fn start(&mut self) -> Result<(), String> {
        if self.process.is_some() {
            return Ok(());
        }
        // One conversation, at most one Pi: the Terminal's goes first.
        if let Some(pid) = self.after {
            if crate::sys::process(pid).is_some() {
                return Err("Pi still runs in the Terminal this chat came from.".into());
            }
            self.after = None;
        }
        let path = crate::profiles::program(Agent::Pi).ok_or("Pi is not installed on this computer.")?;
        let goes_back = self.back.as_ref().map(|_| crate::launch::adapter("pi-back", "mjs", include_str!("back.mjs"))).transpose()?;
        let mut command = crate::agents::command(&path);
        self.servers.none_yet();
        let servers = if self.servers_changed() { self.servers.give().clone() } else { J::Null };
        // What the profile adds comes first.
        command.args(crate::profiles::chat_words(Agent::Pi, &crate::profiles::told(Agent::Pi).words));
        self.told = Folders::of(Path::new(&self.folder));
        self.told.give(Agent::Pi, &mut command);
        command
            .args(servers.as_arr().iter().filter_map(J::as_str))
            .envs(servers.as_arr().last().and_then(J::as_str).map(|file| (crate::mcp_list::given::PIS_FILE, file)))
            .args(["--mode", "rpc"])
            .args(self.words())
            .args(goes_back.iter().flat_map(|file| ["--extension", file]))
            .current_dir(&self.folder)
            .env("PWD", &self.folder);
        self.process = Some(Process::start(command, &self.chat).map_err(|e| super::unstarted::said("Pi", &e)).inspect_err(|_| self.events.push(Event::State(J::obj().with("phase", J::Null))))?);
        self.ready = false;
        self.booted = Some(Instant::now());
        self.events.push(Event::State(J::obj().with("phase", "starting")));
        for (what, kind) in [("state", "get_state"), ("models", "get_available_models"), ("levels", "get_available_thinking_levels"), ("commands", "get_commands")] {
            self.call(J::obj().with("type", kind), what, true);
        }
        Ok(())
    }

    /// Whether the list gives it other MCP servers than it has. It loads them
    /// as it begins: a server that is slow or silent holds nothing up there.
    fn servers_changed(&mut self) -> bool {
        let folder = Path::new(&self.folder);
        self.servers.changed(|| crate::mcp_list::given::to_pis_chat(folder))
    }

    /// Sends a command to Pi: now, or once it is ready.
    fn call(&mut self, command: J, what: &'static str, now: bool) -> String {
        self.next += 1;
        let id = format!("m{}", self.next);
        self.pending.insert(id.clone(), what);
        let line = command.with("id", id.as_str());
        if now || self.ready {
            if let Some(p) = self.process.as_mut() {
                p.say(&line.text());
            }
        } else {
            self.held.push(line);
        }
        id
    }

    /// Gives it a message into the turn that runs.
    fn steers(&mut self, given: Given) {
        let id = self.call(given.command.clone(), "steer", false);
        self.steers.insert(id, given.item.clone());
        self.given.push_back(given);
    }

    fn say(&mut self, line: J) {
        if let Some(p) = self.process.as_mut() {
            p.say(&line.text());
        }
    }

    fn note(&mut self, tone: &str, text: &str) {
        self.notes += 1;
        let id = format!("note-{}-{}", self.nonce, self.notes);
        self.events.push(Event::Set(J::obj().with("id", id).with("kind", "note").with("tone", tone).with("text", text)));
    }

    fn options(&self) -> J {
        let mut options = Vec::new();
        let value = self.current.clone().or_else(|| self.model.clone()).unwrap_or_default();
        if !self.models.is_empty() || !value.is_empty() {
            let named = |m: &J| format!("{}/{}", m.str("provider").unwrap_or_default(), m.str("id").unwrap_or_default());
            let shown = self.models.iter().find(|m| named(m) == value).and_then(|m| m.str("name")).map_or_else(|| value.rsplit('/').next().unwrap_or_default().to_owned(), str::to_owned);
            let choices: Vec<J> = self
                .models
                .iter()
                .take(400)
                .map(|m| J::obj().with("id", named(m)).with("name", m.str("name").or_else(|| m.str("id")).unwrap_or_default()).with("about", m.str("provider").unwrap_or_default()))
                .collect();
            options.push(model_option(&value, &shown, choices));
        }
        let level = self.thinking.clone().or_else(|| self.effort.clone()).unwrap_or_default();
        options.extend(effort_option(&level, &self.levels));
        J::Arr(options)
    }

    /// The model it works with now, as Pi describes it.
    fn model_now(&self) -> Option<&J> {
        let current = self.current.as_deref()?;
        self.models.iter().find(|m| format!("{}/{}", m.str("provider").unwrap_or_default(), m.str("id").unwrap_or_default()) == current)
    }

    fn can(&self) -> J {
        let mut can = ["steer", "queue", "compact", "stop", "rewind", "midturn", "typed", "unsend", "fork", "side", "clear", "shell"].map(J::from).to_vec();
        // Pictures go where its model takes them.
        if self.model_now().is_none_or(takes_pictures) {
            can.insert(0, J::from("images"));
        }
        J::Arr(can)
    }

    fn line(&mut self, line: &str) {
        let Some(record) = J::parse_agent(line) else { return };
        match record.str("type").unwrap_or_default() {
            "response" => self.answered(&record),
            "extension_ui_request" => self.asked_by_extension(&record),
            kind => self.event(kind, &record),
        }
    }

    fn answered(&mut self, record: &J) {
        let id = record.str("id").unwrap_or_default().to_owned();
        let id = id.as_str();
        let what = self.pending.remove(id).unwrap_or("");
        let ok = record.flag("success");
        let error = record.str("error").unwrap_or("Pi refused it.").to_owned();
        let data = record.get("data").cloned().unwrap_or_default();
        match what {
            "state" => {
                if !ok {
                    return self.note("bad", &format!("Pi did not start: {error}"));
                }
                self.booted = None;
                let copy = self.copied();
                if let Some(session) = data.str("sessionId").filter(|s| !s.is_empty() && *s != self.session) {
                    self.session = session.to_owned();
                    self.events.push(Event::Session(self.session.clone()));
                }
                // Kept for a copy of this one: Pi's profile may keep it
                // elsewhere than the usual place.
                if let Some(file) = data.str("sessionFile").filter(|f| f.starts_with('/') && self.file.as_deref() != Some(std::path::Path::new(f))) {
                    self.file = Some(PathBuf::from(file));
                    self.events.push(Event::Head(J::obj().with("file", J::obj().with("session", self.session.as_str()).with("path", file))));
                }
                if let Some(model) = data.get("model") {
                    self.current = Some(format!("{}/{}", model.str("provider").unwrap_or_default(), model.str("id").unwrap_or_default()));
                    // No provider it can use: Orca's pi/rpc/rpc-session-startup.ts
                    // reads this as signed out.
                    // The bar says so; a message sent meanwhile tells Pi's own words.
                    let out = model.str("provider") == Some("unknown");
                    if out {
                        self.current = None;
                    }
                    self.events.push(Event::State(J::obj().with("signin", if out { J::from(true) } else { J::Null })));
                }
                self.thinking = data.str("thinkingLevel").map(str::to_owned);
                match (copy, data.str("sessionName")) {
                    // The name of what it is a copy of came along: it is
                    // called as this chat is.
                    (Some(title), Some(_)) if !title.is_empty() => {
                        self.call(J::obj().with("type", "set_session_name").with("name", title.as_str()), "name", true);
                        self.title = Some(title);
                    }
                    (_, name) => self.named(name),
                }
                // Back first: what is chosen is written where it stands then.
                if self.back.is_some() {
                    self.call(J::obj().with("type", "get_commands"), "ways", true);
                } else {
                    self.chosen();
                }
                self.events.push(Event::State(J::obj().with("options", self.options()).with("can", self.can())));
            }
            // A Pi that did not take the extension would read its command as
            // a message.
            "ways" => match &self.back {
                Some(row) if data.arr("commands").iter().any(|c| c.str("name") == Some(BACK)) => {
                    let command = J::obj().with("type", "prompt").with("message", format!("/{BACK} {row}"));
                    self.call(command, "back", true);
                }
                _ => self.not_back("it did not take Moonship’s extension for that."),
            },
            "back" => match self.stays.take().or((!ok).then_some(error)) {
                Some(why) => self.not_back(&why),
                None => self.chosen(),
            },
            "model" | "effort" => {
                if !ok {
                    self.note("warn", &error);
                    // It goes on with what it has.
                    if what == "model" {
                        self.model = None;
                    } else {
                        self.effort = None;
                    }
                } else if what == "model" {
                    self.current = Some(format!("{}/{}", data.str("provider").unwrap_or_default(), data.str("id").unwrap_or_default()));
                    // Its levels are the model's.
                    self.call(J::obj().with("type", "get_available_thinking_levels"), "levels", true);
                } else if let Some(effort) = &self.effort {
                    self.thinking = Some(effort.clone());
                }
                if !self.ready && !self.pending.values().any(|w| matches!(*w, "model" | "effort")) && self.booted.is_none() {
                    self.ready_now();
                }
                self.events.push(Event::State(J::obj().with("options", self.options()).with("can", self.can())));
            }
            "models" if ok => {
                self.models = data.arr("models").iter().take(400).cloned().collect();
                self.asks_for.need_not();
                let kept = crate::models::kept_of_pi(&self.models);
                if !kept.is_empty() {
                    offers::says(Agent::Pi, J::obj().with("models", J::Arr(kept)));
                }
                self.events.push(Event::State(J::obj().with("options", self.options()).with("can", self.can())));
            }
            "levels" if ok => {
                self.levels = data.arr("levels").iter().filter_map(J::as_str).map(str::to_owned).take(20).collect();
                self.events.push(Event::State(J::obj().with("options", self.options())));
            }
            "commands" if ok => self.commands = data.arr("commands").iter().filter(|c| c.str("name") != Some(BACK)).take(200).cloned().collect(),
            "stats" if ok => {
                for (what, told) in [("context", room(&data)), ("usage", took(&data))] {
                    if let Some(told) = told {
                        self.events.push(Event::State(J::obj().with(what, told)));
                    }
                }
            }
            // A command of the person's ended: its whole output, its exit.
            "bash" => {
                let Some((_, mut step)) = self.bash.take() else { return };
                if ok {
                    let out = data.str("output").unwrap_or_default();
                    file::output(&mut step, out);
                    if let Some(exit) = data.num("exitCode").filter(|n| n.fract() == 0.0 && n.abs() < 1e9) {
                        step.set("exit", exit);
                    }
                }
                let stopped = data.flag("cancelled");
                let failed = !ok || data.num("exitCode").is_some_and(|n| n != 0.0);
                step.set("title", if step.flag("unread") { file::UNREAD.1 } else { "Ran" });
                step.set("state", if failed || stopped { "failed" } else { "done" });
                if !ok {
                    step.set("out", error.as_str());
                }
                self.events.push(Event::Set(step));
                if ok {
                    self.went_on();
                }
                self.finish(if stopped { "stopped" } else { "done" });
                self.call(J::obj().with("type", "get_session_stats"), "stats", true);
            }
            "prompt" => {
                let item = self.first.clone();
                if !ok {
                    // Pi began compacting just before: it goes once that is
                    // done (T3 provider-pi adapter.ts, PI_COMPACTING_PROMPT_REJECTION).
                    if error.starts_with("Cannot submit a prompt while compaction is in progress") {
                        if let Some(item) = item {
                            self.first = None;
                            self.events.push(Event::Unread(item));
                        }
                        self.finish("stopped");
                        return;
                    }
                    // Not taken: nothing of it was read.
                    if let Some(item) = item {
                        self.first = None;
                        self.events.push(Event::NotSent(item));
                    }
                    let provider = self.current.as_deref().and_then(|current| current.split_once('/')).map(|(provider, _)| provider.to_owned());
                    self.why = Some(file::failed(&error, provider.as_deref()));
                    if file::signed_out(&error) {
                        self.events.push(Event::State(J::obj().with("signin", true)));
                    }
                    self.finish("failed");
                    return;
                }
                if let Some(item) = item {
                    self.first = None;
                    self.events.push(Event::Sent(item));
                }
                // Taken by a command of its own: no run follows.
                if data.str("disposition") == Some("handled") && !self.working {
                    self.finish("done");
                }
            }
            "steer" => {
                let item = self.steers.remove(id);
                if let Some(item) = item {
                    if !ok {
                        self.given.retain(|given| given.item != item);
                        self.events.push(Event::NotSent(item));
                    } else if self.given.iter().any(|given| given.item == item) {
                        self.events.push(Event::Waits(item, true));
                    }
                }
            }
            // What waited in its queue comes back to the chat's.
            "clear" => {
                let back: Vec<String> = data.arr("steering").iter().chain(data.arr("followUp").iter()).filter_map(J::as_str).map(str::to_owned).collect();
                let asked = std::mem::take(&mut self.back_asked);
                // One asked for alone: the others are given again, but where a
                // stop has it all come back.
                let alone = !asked.is_empty() && !self.stopping;
                let mut again = Vec::new();
                for words in back {
                    let Some(given) = self.given.iter().position(|given| given.words.trim() == words.trim()).and_then(|at| self.given.remove(at)) else { continue };
                    if alone && !asked.contains(&given.item) {
                        again.push(given);
                    } else {
                        self.events.push(Event::Unread(given.item));
                    }
                }
                // One that did not come back was read just now, or is about
                // to be; one that was told so needs no word more.
                let kept: Vec<String> = asked.into_iter().filter(|id| self.given.iter().any(|given| given.item == *id)).collect();
                for given in again {
                    self.steers(given);
                }
                self.events.extend(kept.into_iter().map(Event::Kept));
            }
            "compact" => {
                self.compacting = false;
                self.events.push(Event::State(J::obj().with("phase", J::Null)));
                if ok {
                    self.went_on();
                } else {
                    self.note("bad", &format!("It could not compact the conversation: {error}"));
                }
                self.finish(if ok { "done" } else { "failed" });
                self.call(J::obj().with("type", "get_session_stats"), "stats", true);
            }
            _ => {}
        }
    }

    /// What the person chose, where Pi has another, is set before anything
    /// is said.
    fn chosen(&mut self) {
        let mut sets = false;
        if let Some(model) = self.model.clone().filter(|m| Some(m) != self.current.as_ref())
            && let Some((provider, id)) = model.split_once('/')
        {
            self.call(J::obj().with("type", "set_model").with("provider", provider).with("modelId", id), "model", true);
            sets = true;
        }
        if let Some(level) = self.effort.clone().filter(|e| Some(e) != self.thinking.as_ref()) {
            self.call(J::obj().with("type", "set_thinking_level").with("level", level), "effort", true);
            sets = true;
        }
        if !sets {
            self.ready_now();
        }
    }

    /// Pi did not go back: nothing is said into what the person went back
    /// from. It tries again with the next message.
    fn not_back(&mut self, why: &str) {
        self.note("bad", &format!("Pi did not go back: {why}"));
        self.held.clear();
        // Nor in what it does by itself, where that is why.
        (self.working, self.compacting) = (false, false);
        for item in self.first.take().into_iter().chain(std::mem::take(&mut self.given).into_iter().map(|given| given.item)) {
            self.events.push(Event::NotSent(item));
        }
        self.finish("failed");
        self.rest();
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }

    /// Something was said from where it went back to: it stands there by
    /// itself now, and nothing of it is undone any more.
    fn went_on(&mut self) {
        if self.ready && self.back.take().is_some() {
            self.events.push(Event::Head(J::obj().with("before", J::Null)));
        }
    }

    /// Pi has what was chosen: what waited goes.
    fn ready_now(&mut self) {
        self.ready = true;
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
        for line in std::mem::take(&mut self.held) {
            self.say(line);
        }
        self.call(J::obj().with("type", "get_session_stats"), "stats", true);
    }

    fn named(&mut self, name: Option<&str>) {
        let name = name.map(str::trim).filter(|n| !n.is_empty()).map(str::to_owned);
        if name.is_some() && name != self.title {
            self.title.clone_from(&name);
            if let Some(title) = name.as_deref().and_then(crate::conversations::titled) {
                self.events.push(super::called(&title, true));
            }
        }
    }

    fn event(&mut self, kind: &str, record: &J) {
        match kind {
            "agent_start" => {
                self.working = true;
                // Pi works by itself: a background subagent of an
                // extension ended, and woke it (T3 adapter.ts, "wake").
                if !self.turn && self.ready {
                    self.own += 1;
                    self.begins();
                    if let Some(p) = self.process.as_mut() {
                        p.turn(true);
                    }
                    let turn = format!("t-{}-own-{}", self.nonce, self.own);
                    self.events.push(Event::Set(J::obj().with("id", turn).with("kind", "turn").with("began", crate::chat::js::now_ms())));
                }
            }
            "agent_settled" => {
                self.working = false;
                let how = if record.flag("aborted") || self.stopping { "stopped" } else { self.end.unwrap_or("done") };
                self.finish(how);
                self.call(J::obj().with("type", "get_session_stats"), "stats", true);
            }
            "message_start" => {
                let message = record.get("message").cloned().unwrap_or_default();
                match message.str("role") {
                    // A message given while it worked is read now.
                    Some("user") if self.opening => self.opening = false,
                    Some("user") => {
                        let words = file::words(message.get("content"));
                        let at = self.given.iter().position(|given| given.words.trim() == words.trim()).or((!self.given.is_empty()).then_some(0));
                        if let Some(given) = at.and_then(|at| self.given.remove(at)) {
                            self.events.push(Event::Sent(given.item));
                        }
                    }
                    Some("assistant") => {
                        // What it answers is written by now.
                        self.went_on();
                        self.answers += 1;
                        self.parts.clear();
                        self.thoughts.clear();
                    }
                    _ => {}
                }
            }
            "message_update" => {
                let Some(event) = record.get("assistantMessageEvent") else { return };
                let at = event.num("contentIndex").filter(|n| *n >= 0.0 && *n < 1e6).map_or(0, |n| n as u64);
                match event.str("type").unwrap_or_default() {
                    "text_start" | "thinking_start" => self.part(at, kind_of(event)),
                    "text_delta" | "thinking_delta" => {
                        let delta = event.str("delta").unwrap_or_default().to_owned();
                        if !self.parts.contains_key(&at) {
                            self.part(at, kind_of(event));
                        }
                        if let Some((id, _, all)) = self.parts.get_mut(&at)
                            && !delta.is_empty()
                        {
                            all.push_str(&delta);
                            let id = id.clone();
                            self.events.push(Event::Grow { id, field: "text", text: delta });
                        }
                    }
                    "text_end" | "thinking_end" => {
                        let whole = event.str("content").map(str::to_owned);
                        if let Some((id, kind, all)) = self.parts.remove(&at) {
                            let text = whole.unwrap_or(all);
                            if text.trim().is_empty() {
                                self.thoughts.remove(&id);
                                self.events.push(Event::Gone(vec![id]));
                            } else {
                                let item = self.whole(id, kind, text);
                                self.events.push(Event::Set(item));
                            }
                        }
                    }
                    "toolcall_end" => {
                        let Some(call) = event.get("toolCall") else { return };
                        self.step_begins(call.str("id").unwrap_or_default(), call.str("name").unwrap_or_default(), call.get("arguments").cloned().unwrap_or_default());
                    }
                    _ => {}
                }
            }
            "message_end" => {
                let message = record.get("message").cloned().unwrap_or_default();
                // What an extension says in Pi's own interface.
                if message.str("role") == Some("custom") && message.flag("display") {
                    let text = file::words(message.get("content"));
                    if !text.trim().is_empty() {
                        self.note("plain", text.trim());
                    }
                    return;
                }
                if message.str("role") != Some("assistant") {
                    return;
                }
                // What streamed is whole.
                for (_, (id, kind, all)) in std::mem::take(&mut self.parts) {
                    let item = self.whole(id, kind, all);
                    self.events.push(Event::Set(item));
                }
                // Only now is it known what of it was no thought.
                for (at, part) in message.arr("content").iter().enumerate().filter(|(_, part)| file::narrates(part)) {
                    let id = format!("th-{}-{}-{at}", self.nonce, self.answers);
                    if let Some(words) = part.str("thinking").filter(|words| !words.trim().is_empty()) {
                        self.events.push(Event::Set(J::obj().with("id", id).with("kind", "text").with("text", words)));
                    }
                }
                if let (Some(provider), Some(model)) = (message.str("provider"), message.str("model")) {
                    self.current = Some(format!("{provider}/{model}"));
                }
                match message.str("stopReason").unwrap_or_default() {
                    "error" => {
                        let said = message.str("errorMessage").unwrap_or("The turn failed.");
                        let signin = file::signed_out(said);
                        self.why = Some(file::failed(said, message.str("provider")));
                        if signin {
                            self.events.push(Event::State(J::obj().with("signin", true)));
                        }
                        self.end = Some("failed");
                    }
                    "aborted" => self.end = Some("stopped"),
                    "length" => {
                        self.note("warn", "It ran out of room for its answer.");
                        self.end = Some("done");
                    }
                    "toolUse" => {}
                    _ => {
                        self.end = Some("done");
                        self.events.push(Event::State(J::obj().with("signin", J::Null)));
                    }
                }
            }
            "tool_execution_start" => {
                let call = record.str("toolCallId").unwrap_or_default();
                if !self.steps.contains_key(call) {
                    self.step_begins(call, record.str("toolName").unwrap_or_default(), record.get("args").cloned().unwrap_or_default());
                }
            }
            "tool_execution_update" => {
                let call = record.str("toolCallId").unwrap_or_default();
                let out = file::words(record.get("partialResult").and_then(|r| r.get("content")));
                if let Some(step) = self.steps.get_mut(call)
                    && !out.is_empty()
                {
                    file::output(step, &out);
                    let step = step.clone();
                    self.events.push(Event::Set(step));
                }
            }
            "tool_execution_end" => {
                let call = record.str("toolCallId").unwrap_or_default().to_owned();
                let Some(step) = self.steps.remove(&call) else { return };
                let tool = record.str("toolName").unwrap_or_default();
                let content = record.get("result").and_then(|r| r.get("content"));
                let details = record.get("result").and_then(|r| r.get("details"));
                let mut step = file::ended(step, tool, content, details, record.flag("isError"), &self.folder);
                if let Some(ms) = record.num("durationMs").filter(|ms| *ms >= 0.0) {
                    step.set("ms", ms);
                }
                crate::chat::pictures::give(&mut step, content, None);
                self.events.push(Event::Set(step));
            }
            "bash_execution_update" => {
                let Some((id, step)) = self.bash.as_mut() else { return };
                if record.str("id") != Some(id.as_str()) {
                    return;
                }
                file::prints(step, record.str("delta").unwrap_or_default());
                let step = step.clone();
                self.events.push(Event::Set(step));
            }
            "session_info_changed" => {
                let name = record.str("name").map(str::to_owned);
                self.named(name.as_deref());
            }
            "thinking_level_changed" => {
                self.thinking = record.str("level").map(str::to_owned);
                self.events.push(Event::State(J::obj().with("options", self.options())));
            }
            "compaction_start" => {
                self.compacting = true;
                self.events.push(Event::State(J::obj().with("phase", "compacting")));
            }
            "compaction_end" => {
                self.compacting = false;
                self.events.push(Event::State(J::obj().with("phase", J::Null)));
                if let Some(result) = record.get("result").filter(|r| matches!(r, J::Obj(_))) {
                    let tokens = |n: Option<f64>| n.filter(|n| *n >= 0.0 && *n < 1e12).map(|n| n as u64);
                    let (before, after) = (tokens(result.num("tokensBefore")), tokens(result.num("estimatedTokensAfter")));
                    let said = match (before, after) {
                        (Some(before), Some(after)) => format!("The conversation was compacted, from {} to about {} tokens.", thousands(before), thousands(after)),
                        _ => "The conversation was compacted.".to_owned(),
                    };
                    // Marked as the read part's notes of a compaction are.
                    self.notes += 1;
                    let mut note = J::obj().with("id", format!("note-{}-{}", self.nonce, self.notes)).with("kind", "note").with("tone", "plain").with("text", said).with("of", "compact");
                    // By the names every drive gives them.
                    if let (Some(before), Some(after)) = (before, after) {
                        note.set("before", before as f64);
                        note.set("after", after as f64);
                    }
                    self.events.push(Event::Set(note));
                } else if record.flag("aborted") {
                    // Stopped by the person: nothing more to say.
                } else if let Some(error) = record.str("errorMessage").filter(|_| record.str("reason") != Some("manual")) {
                    // One asked for is told by Pi's answer to it.
                    let error = error.strip_prefix("Compaction failed: ").unwrap_or(error);
                    self.note("bad", &format!("It could not compact the conversation: {error}"));
                }
                self.call(J::obj().with("type", "get_session_stats"), "stats", true);
            }
            "auto_retry_start" => {
                let said = record.str("errorMessage").unwrap_or_default();
                let tries = match (record.num("attempt"), record.num("maxAttempts")) {
                    (Some(n), Some(of)) => format!(" ({n} of {of})"),
                    _ => String::new(),
                };
                let provider = self.current.as_deref().and_then(|current| current.split_once('/')).map(|(provider, _)| provider.to_owned());
                self.why = None;
                self.note("plain", &format!("It tries again{tries}: {}", file::sentence(said, provider.as_deref())));
            }
            "auto_retry_end" if !record.flag("success") => {
                let said = record.str("finalError").unwrap_or("It gave up trying again.");
                let provider = self.current.as_deref().and_then(|current| current.split_once('/')).map(|(provider, _)| provider.to_owned());
                self.why = Some(file::failed(said, provider.as_deref()));
            }
            "extension_error" => {
                let error = record.str("error").unwrap_or_default();
                if record.str("extensionPath").and_then(|of| of.strip_prefix("command:")) == Some(BACK) {
                    self.stays = Some(error.to_owned());
                } else {
                    self.note("warn", &format!("An extension of Pi's failed: {error}"));
                }
            }
            _ => {}
        }
    }

    /// A part of the answer begins: words, or a thought.
    fn part(&mut self, at: u64, kind: &'static str) {
        let id = format!("{}-{}-{}-{at}", if kind == "thought" { "th" } else { "tx" }, self.nonce, self.answers);
        self.events.push(Event::Set(J::obj().with("id", id.as_str()).with("kind", kind).with("text", "").with("open", true)));
        if kind == "thought" {
            self.thoughts.insert(id.clone(), Instant::now());
        }
        self.parts.insert(at, (id, kind, String::new()));
    }

    /// A part of the answer, whole: a thought with how long it took.
    fn whole(&mut self, id: String, kind: &'static str, text: String) -> J {
        let ms = self.thoughts.remove(&id).map(|began| began.elapsed().as_millis() as f64);
        let item = J::obj().with("id", id).with("kind", kind).with("text", text);
        match ms {
            Some(ms) => item.with("ms", ms),
            None => item,
        }
    }

    /// A step begins: an edit shows the change it makes to the file as it
    /// is now, before it runs.
    fn step_begins(&mut self, call: &str, tool: &str, args: J) {
        if call.is_empty() {
            return;
        }
        let mut step = file::step(call, tool, &args, &self.folder);
        if matches!(tool, "edit" | "write") {
            let path = args.str("path").map(|p| if p.starts_with('/') { PathBuf::from(p) } else { PathBuf::from(&self.folder).join(p) });
            let now = path.filter(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= READ_MOST)).and_then(|p| std::fs::read_to_string(p).ok());
            if let Some(diff) = file::change(tool, &args, &self.folder, now.as_deref()) {
                file::counted(&mut step, &diff);
            }
        }
        self.steps.insert(call.to_owned(), step.clone());
        self.events.push(Event::Set(step));
    }

    /// What an extension of Pi's says of itself for now, in its line of state
    /// or a small text beside the prompt: none takes it away. What it draws
    /// itself, and what is written for programs, is not told.
    fn says_of_itself(&mut self, record: &J) {
        let (kind, name, words) = match record.str("method") {
            Some("setStatus") => ("status", record.str("statusKey"), record.str("statusText").map(str::to_owned)),
            Some("setWidget") => {
                let lines = record.get("widgetLines").map(|_| record.arr("widgetLines").iter().filter_map(J::as_str).collect::<Vec<_>>().join(" "));
                ("widget", record.str("widgetKey"), lines)
            }
            _ => return,
        };
        let name = format!("{kind}:{}", name.unwrap_or_default());
        let words = words.map(|words| crate::chat::printed::words(&words)).filter(|words| !words.trim().is_empty() && !matches!(words.trim_start().as_bytes()[0], b'{' | b'['));
        let at = self.says.iter().position(|(known, _)| *known == name);
        match (words, at) {
            (Some(words), Some(at)) if self.says[at].1 != words => self.says[at].1 = words,
            (Some(words), None) if self.says.len() < SAYS => self.says.push((name, words)),
            (None, Some(at)) => drop(self.says.remove(at)),
            _ => return,
        }
        self.tell_says();
    }

    fn tell_says(&mut self) {
        let says = super::states(self.says.iter().map(|(name, words)| (name.as_str(), words.as_str())));
        self.events.push(Event::State(J::obj().with("status", says)));
    }

    /// Its process is gone, and its extensions with it.
    fn says_nothing(&mut self) {
        if !std::mem::take(&mut self.says).is_empty() {
            self.tell_says();
        }
    }

    /// What an extension of Pi's asks the person, as a card; what it only
    /// tells, as a note.
    fn asked_by_extension(&mut self, record: &J) {
        if matches!(record.str("method"), Some("setStatus" | "setWidget")) {
            return self.says_of_itself(record);
        }
        let Some(id) = record.str("id").filter(|id| !id.is_empty()).map(str::to_owned) else { return };
        let method = record.str("method").unwrap_or_default().to_owned();
        let title = record.str("title").map(str::trim).filter(|t| !t.is_empty());
        self.asked += 1;
        let key = format!("ask-{}-{}", self.nonce, self.asked);
        let mut options = Vec::new();
        let card = match method.as_str() {
            "notify" => {
                let tone = match record.str("notifyType") {
                    Some("error") => "bad",
                    Some("warning") => "warn",
                    _ => "plain",
                };
                let text = record.str("message").unwrap_or_default().to_owned();
                if !text.trim().is_empty() {
                    self.note(tone, &text);
                }
                return;
            }
            "confirm" => {
                let asked = format!("{}\n{}", title.unwrap_or_default(), record.str("message").unwrap_or_default());
                if self.allowed.contains(&asked) {
                    self.say(J::obj().with("type", "extension_ui_response").with("id", id.as_str()).with("confirmed", true));
                    return;
                }
                let mut card = J::obj().with("id", key.as_str()).with("kind", "ask").with("of", "allow").with("state", "open").with("title", title.unwrap_or("Pi asks you to confirm."));
                if let Some(message) = record.str("message").filter(|m| !m.trim().is_empty()) {
                    card.set("why", message);
                }
                card.with(
                    "choices",
                    J::Arr(vec![
                        J::obj().with("id", "yes").with("name", "Yes").with("main", true),
                        J::obj().with("id", "always").with("name", "Yes, for the rest of this chat").with("standing", true),
                        J::obj().with("id", "no").with("name", "No").with("no", true),
                    ]),
                )
            }
            "select" => {
                options = record.arr("options").iter().filter_map(J::as_str).map(str::to_owned).take(50).collect();
                let choices: Vec<J> = options.iter().enumerate().map(|(n, o)| J::obj().with("id", format!("c{n}")).with("name", o.as_str())).collect();
                let question = J::obj().with("id", "q").with("title", title.unwrap_or("Pi asks you to choose.")).with("choices", J::Arr(choices));
                J::obj().with("id", key.as_str()).with("kind", "ask").with("of", "choose").with("state", "open").with("title", title.unwrap_or("Pi asks you to choose.")).with("questions", J::Arr(vec![question]))
            }
            "input" | "editor" => {
                let question = J::obj().with("id", "q").with("title", title.unwrap_or("Pi asks you to write something.")).with("own", true).with("choices", J::Arr(Vec::new()));
                let mut card = J::obj().with("id", key.as_str()).with("kind", "ask").with("of", "choose").with("state", "open").with("title", title.unwrap_or("Pi asks you to write something.")).with("questions", J::Arr(vec![question]));
                if let Some(prefill) = record.str("prefill").or_else(|| record.str("placeholder")).filter(|p| !p.trim().is_empty()) {
                    card.set("code", prefill);
                }
                card
            }
            // What it shows in its own interface alone.
            _ => return,
        };
        let until = record.num("timeout").filter(|ms| *ms > 0.0 && *ms < 86_400_000.0).map(|ms| Instant::now() + Duration::from_millis(ms as u64));
        let kept = format!("{}\n{}", title.unwrap_or_default(), record.str("message").unwrap_or_default());
        self.asks.insert(key, Asked { id, method, card: card.clone(), options, until, key: kept });
        self.events.push(Event::Set(card));
    }

    /// A turn begins: how one before it ended, or what failed between the two,
    /// is not its.
    fn begins(&mut self) {
        self.turn = true;
        self.end = None;
        self.why = None;
    }

    /// Ends the turn as `how`: what was open in it ends with it.
    fn finish(&mut self, how: &'static str) {
        if !self.turn {
            return;
        }
        self.turn = false;
        self.stopping = false;
        self.opening = false;
        self.end = None;
        if let Some(p) = self.process.as_mut() {
            p.turn(false);
        }
        for (_, (id, kind, all)) in std::mem::take(&mut self.parts) {
            let item = self.whole(id, kind, all);
            self.events.push(Event::Set(item));
        }
        if let Some((_, step)) = self.bash.take() {
            self.events.push(Event::Set(step.with("title", "Ran").with("state", "stopped")));
        }
        for (_, step) in std::mem::take(&mut self.steps) {
            self.events.push(Event::Set(step.with("state", "stopped")));
        }
        for (_, asked) in std::mem::take(&mut self.asks) {
            let line = J::obj().with("type", "extension_ui_response").with("id", asked.id.as_str()).with("cancelled", true);
            self.say(line);
            self.events.push(Event::Set(asked.card.with("state", "gone")));
        }
        // What it was given and did not read stays unsure.
        for given in std::mem::take(&mut self.given) {
            self.events.push(Event::Unsure(given.item));
        }
        if let Some(why) = self.why.take().filter(|_| how == "failed") {
            self.notes += 1;
            let id = format!("note-{}-{}", self.nonce, self.notes);
            self.events.push(Event::Set(why.on(J::obj().with("id", id))));
        }
        self.events.push(Event::Ended(how));
    }

    /// The process is gone.
    fn lost(&mut self) {
        let Some(process) = self.process.take() else { return };
        self.says_nothing();
        self.ready = false;
        self.booted = None;
        self.working = false;
        self.compacting = false;
        self.pending.clear();
        let held = std::mem::take(&mut self.held);
        let said = String::from_utf8_lossy(&process.said).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim().to_owned();
        if self.turn {
            if let Some(item) = self.first.take() {
                // Held back, it never went; else it may have.
                if held.iter().any(|line| line.str("type") == Some("prompt")) {
                    self.events.push(Event::NotSent(item));
                } else {
                    self.events.push(Event::Unsure(item));
                }
            }
            if !self.stopping {
                let words = if said.is_empty() { format!("Pi ended unexpectedly ({}).", process.exit_words()) } else { format!("Pi ended unexpectedly ({}). It said: {said}", process.exit_words()) };
                self.note("bad", &words);
            }
            let how = if self.stopping { "stopped" } else { "failed" };
            self.finish(how);
        } else if !said.is_empty() {
            self.note("bad", &format!("Pi ended. It said: {said}"));
        }
        self.events.push(Event::State(J::obj().with("phase", J::Null)));
    }
}

fn kind_of(event: &J) -> &'static str {
    if event.str("type").is_some_and(|t| t.starts_with("thinking")) { "thought" } else { "text" }
}

/// What Pi's file of conversation `session` in `folder` says, as items:
/// for a conversation taken up as a chat.
pub fn said(session: &str, folder: &str) -> Vec<J> {
    file::file_of(session, folder).map(|path| file::said_from(&path, 0, folder)).unwrap_or_default()
}

impl Driver for Pi {
    fn busy(&self) -> bool {
        self.turn || self.working || self.compacting || (self.process.is_some() && !self.ready)
    }

    fn rest(&mut self) -> bool {
        if self.turn || self.working || self.compacting {
            return false;
        }
        let Some(mut process) = self.process.take() else { return false };
        process.rest();
        self.says_nothing();
        self.ready = false;
        self.booted = None;
        self.pending.clear();
        true
    }

    /// Pi hears of the project's repositories as it starts: where there are
    /// others now, it begins anew for the message about to go.
    fn about(&mut self) {
        if self.process.is_some() && !self.busy() && Folders::of(Path::new(&self.folder)) != self.told {
            self.rest();
        }
    }

    fn can_go_back(&self) -> bool {
        true
    }

    fn knows_typed(&self) -> bool {
        true
    }

    fn goes_into_turns(&self) -> bool {
        true
    }

    /// It is asked for all that waits in its queue: the others are given to
    /// it again.
    fn withdraw(&mut self, id: &str) -> Withdrawn {
        let Some(at) = self.given.iter().position(|given| given.item == id).filter(|_| self.process.is_some()) else { return Withdrawn::No };
        // Held until Pi is ready, it never went.
        let held = self.steers.iter().find(|(_, item)| *item == id).map(|(request, _)| request.clone());
        if let Some(line) = held.as_deref().and_then(|request| self.held.iter().position(|line| line.str("id") == Some(request))) {
            self.held.remove(line);
            self.given.remove(at);
            held.iter().for_each(|request| {
                self.pending.remove(request);
                self.steers.remove(request);
            });
            return Withdrawn::Done;
        }
        if self.back_asked.is_empty() {
            self.call(J::obj().with("type", "clear_queue"), "clear", true);
        }
        self.back_asked.push(id.to_owned());
        Withdrawn::Asked
    }

    fn go_back(&mut self, back: &Back) -> Result<J, String> {
        if self.busy() {
            return Err("Pi is working: stop it first.".into());
        }
        let row = copy::message(&self.chat, &self.session, back)?;
        // One at rest goes: the next is started with what goes back.
        self.rest();
        self.events.push(Event::Head(J::obj().with("before", row.as_str())));
        self.back = Some(row);
        Ok(J::Null)
    }

    fn undo_back(&mut self, was: &J) -> Result<(), String> {
        if self.busy() {
            return Err("Pi is working: stop it first.".into());
        }
        self.rest();
        self.back = was.str("before").map(str::to_owned);
        Ok(())
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        if self.turn || self.working {
            return Err("Pi is working: stop it first.".into());
        }
        if self.fork.is_some() || self.back.is_some() {
            return Err("Pi goes on from there with the next message: send it, then show the Terminal.".into());
        }
        // Only once this Pi is proven gone does the other start.
        if let Some(mut process) = self.process.take() {
            process.rest();
        }
        self.says_nothing();
        self.ready = false;
        self.booted = None;
        self.pending.clear();
        let path = crate::profiles::program(Agent::Pi).ok_or("Pi is not installed on this computer.")?;
        // Where its file stood: what is said there from now on comes back.
        let file = self.file.clone().filter(|f| f.is_file()).or_else(|| file::file_of(&self.session, &self.folder));
        let length = file.as_ref().and_then(|f| std::fs::metadata(f).ok()).map_or(0, |m| m.len());
        self.handed = Some((file, length));
        let mut command = crate::agents::command(&path);
        let words = crate::profiles::chat_words(Agent::Pi, &crate::profiles::told(Agent::Pi).words);
        // The person's MCP servers.
        let given = crate::mcp_list::given::to_a_terminal(&mut command, Agent::Pi, Path::new(&self.folder), &words, None).unwrap_or_default();
        command.args(given).args(words);
        Folders::of(Path::new(&self.folder)).give(Agent::Pi, &mut command);
        command
            .args(["--session-id", &self.session])
            .current_dir(&self.folder)
            .env("PWD", &self.folder)
            .env(super::process::MARK, format!("{}/terminal", self.chat));
        // It tells which conversation it holds (OSC 7577): the Core keeps
        // that for the chat alone (parity).
        Ok(command)
    }

    fn tells(&self) -> Option<&'static str> {
        Some("pi")
    }

    /// The conversation its own program in the Terminal holds since the
    /// person began it there (parity): read from its start, and the next
    /// message goes on in it.
    fn take_up(&mut self, session: &str) -> Result<(), String> {
        if self.turn || self.working || self.compacting {
            return Err("Pi is working: stop it first.".into());
        }
        // One at rest in the conversation before goes: the next message
        // starts it in this one.
        self.rest();
        self.session = if crate::resume::uuid(session) { session.to_owned() } else { super::claude::uuid_of(&crate::chat::journal_id()) };
        self.file = None;
        self.handed = Some((None, 0));
        self.events.push(Event::Session(self.session.clone()));
        Ok(())
    }

    fn reader(&mut self, _after: Option<&str>) -> Box<dyn FnOnce() -> Vec<J> + Send> {
        let (file, from) = self.handed.take().unwrap_or((None, 0));
        let (session, folder) = (self.session.clone(), self.folder.clone());
        // What was chosen there is Pi's own now.
        self.model = None;
        self.effort = None;
        Box::new(move || {
            let Some(path) = file.or_else(|| file::file_of(&session, &folder)) else { return Vec::new() };
            file::said_from(&path, from, &folder)
        })
    }

    fn blocked(&self) -> bool {
        // One conversation, at most one Pi: the Terminal's goes first, for
        // ten seconds at most; then the message is told why not.
        super::process::leaving() || self.after.is_some_and(|pid| crate::sys::process(pid).is_some() && self.after_since.is_none_or(|since| since.elapsed() < Duration::from_secs(10)))
    }

    fn outdated(&mut self) -> bool {
        self.process.is_some() && self.servers_changed()
    }

    fn given(&self) -> crate::chat::holds::servers::Given {
        crate::chat::holds::servers::Given { now: self.process.as_ref().map(|_| self.servers.given().clone()), ..Default::default() }
    }

    fn fds(&self) -> Vec<std::os::fd::RawFd> {
        self.process.as_ref().map(Process::fds).unwrap_or_default()
    }

    fn ready(&mut self, fd: std::os::fd::RawFd) {
        let Some(process) = self.process.as_mut() else { return };
        for line in process.read(fd) {
            self.line(&line);
        }
        self.tick(Instant::now());
    }

    fn wake(&self) -> Option<Instant> {
        let closed = self.process.as_ref().and_then(Process::closed).map(|_| Instant::now() + Duration::from_millis(20));
        let asks = self.asks.values().filter_map(|a| a.until).min();
        [closed, self.booted.map(|at| at + BOOT), asks, self.asks_for.wake()].into_iter().flatten().min()
    }

    fn clients(&mut self, count: usize) {
        if count > 0 {
            self.asks_before();
        }
    }

    fn tick(&mut self, now: Instant) {
        self.told_before();
        if self.process.as_mut().is_some_and(Process::gone) {
            self.lost();
        } else if self.booted.is_some_and(|at| now >= at + BOOT) {
            if let Some(process) = self.process.as_mut() {
                process.end();
            }
            self.lost();
        }
        // Pi answers a question by itself once its time is out.
        let over: Vec<String> = self.asks.iter().filter(|(_, a)| a.until.is_some_and(|until| now >= until)).map(|(key, _)| key.clone()).collect();
        for key in over {
            if let Some(asked) = self.asks.remove(&key) {
                self.events.push(Event::Set(asked.card.with("state", "gone")));
            }
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    fn send(&mut self, message: &Message) -> Result<bool, String> {
        // A message is words, one that begins with `!` too: a command runs
        // only through `shell` (`asks`).
        // Each picture is looked at before Pi is started for it; a model
        // that takes none gets every one by its path.
        let sees = self.model_now().is_none_or(|m| m.arr("input").iter().any(|i| i.as_str() == Some("image")));
        let (pictures, words) = super::given(message.files, sees);
        let images: Vec<J> = pictures.into_iter().map(|(kind, bytes)| J::obj().with("type", "image").with("data", crate::resume::encoded(&bytes)).with("mimeType", kind)).collect();
        let text = format!("{}{words}", message.text);
        self.start()?;
        let mut command = J::obj().with("type", "prompt").with("message", text.as_str());
        if !images.is_empty() {
            command.set("images", J::Arr(images));
        }
        // Into the turn that runs: read at its next step.
        if self.turn {
            command.set("streamingBehavior", "steer");
            self.steers(Given { item: message.id.to_owned(), words: text, command });
            return Ok(false);
        }
        self.call(command, "prompt", false);
        if let Some(news) = self.had.news(&self.told) {
            let says = news.joined.joined("Pi");
            self.events.extend(news.events(message.id, says, None));
        }
        self.begins();
        self.opening = true;
        self.first = Some(message.id.to_owned());
        if let Some(p) = self.process.as_mut() {
            p.turn(true);
        }
        Ok(true)
    }

    /// A line typed after a `!` into the chat's empty field runs as Pi's own
    /// prompt runs it (rpc-commands.md, bash), in sight as it runs and once
    /// done, not folded into a turn: the turn it begins, as Pi's own begins
    /// one, is there for Stop and holds what is sent meanwhile.
    fn asks(&mut self, _key: &str, what: &str, request: &J) -> Result<Option<J>, String> {
        if what == "name" {
            self.start()?;
            let name = request.str("text").unwrap_or_default();
            self.call(J::obj().with("type", "set_session_name").with("name", name), "name", false);
            self.title = Some(name.to_owned());
            return Ok(Some(J::obj()));
        }
        if what != "shell" {
            return Err(crate::chat::asked::NOT_HERE.into());
        }
        if request.flag("stop") {
            if self.bash.is_none() {
                return Err("Nothing runs.".into());
            }
            self.stop(false)?;
            return Ok(Some(J::obj()));
        }
        let (hidden, command) = shell_line(request.str("command").unwrap_or_default()).ok_or("Write the command after the !, on one line.")?;
        if self.turn {
            return Err("Pi runs a command once it is quiet. Run it again then.".into());
        }
        self.start()?;
        let mut step = file::step(&format!("bash-{}-{}", self.nonce, self.next + 1), "bash", &J::obj().with("command", command.as_str()), &self.folder).with("turn", J::Null).with("by", "you");
        // `!!`: its output is kept from Pi, and its line says so.
        if hidden {
            step.set("title", file::UNREAD.0);
            step.set("unread", true);
        }
        let id = self.call(J::obj().with("type", "bash").with("command", command.as_str()).with("excludeFromContext", hidden), "bash", false);
        let shown = step.str("id").unwrap_or_default().to_owned();
        self.own += 1;
        let turn = format!("t-{}-own-{}", self.nonce, self.own);
        self.events.push(Event::Set(J::obj().with("id", turn).with("kind", "turn").with("began", crate::chat::js::now_ms())));
        self.events.push(Event::Set(step.clone()));
        self.bash = Some((id, step));
        self.begins();
        if let Some(p) = self.process.as_mut() {
            p.turn(true);
        }
        Ok(Some(J::obj().with("id", shown)))
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let key = ask.str("id").unwrap_or_default();
        let asked = self.asks.remove(key).ok_or("It no longer waits for this.")?;
        let mut line = J::obj().with("type", "extension_ui_response").with("id", asked.id.as_str());
        let given = |answer: &J| -> Option<String> {
            match answer.get("answers")?.get("q")? {
                J::Arr(all) => all.first()?.as_str().map(str::to_owned),
                J::Str(words) => Some(words.clone()),
                _ => None,
            }
        };
        match asked.method.as_str() {
            "confirm" => {
                let choice = answer.str("choice").unwrap_or_default();
                if choice == "always" {
                    self.allowed.insert(asked.key.clone());
                }
                line.set("confirmed", matches!(choice, "yes" | "always"));
            }
            "select" => {
                let choice = given(answer).or_else(|| answer.str("choice").map(str::to_owned)).unwrap_or_default();
                match choice.strip_prefix('c').and_then(|n| n.parse::<usize>().ok()).and_then(|n| asked.options.get(n)) {
                    Some(option) => line.set("value", option.as_str()),
                    None => line.set("cancelled", true),
                }
            }
            _ => match given(answer) {
                Some(words) => line.set("value", words),
                None => line.set("cancelled", true),
            },
        }
        self.say(line);
        Ok(false)
    }

    fn stop(&mut self, hard: bool) -> Result<(), String> {
        if !self.turn {
            return Ok(());
        }
        self.stopping = true;
        if self.bash.is_some() && !hard {
            self.call(J::obj().with("type", "abort_bash"), "abort", true);
            return Ok(());
        }
        if hard {
            if let Some(process) = self.process.as_mut() {
                process.end();
            }
            self.lost();
            return Ok(());
        }
        for (_, asked) in std::mem::take(&mut self.asks) {
            let line = J::obj().with("type", "extension_ui_response").with("id", asked.id.as_str()).with("cancelled", true);
            self.say(line);
            self.events.push(Event::Set(asked.card.with("state", "gone")));
        }
        // As Esc in Pi: what waits in its queue first, then the run.
        self.call(J::obj().with("type", "clear_queue"), "clear", true);
        self.call(J::obj().with("type", "abort"), "abort", true);
        Ok(())
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        let value = value.as_str().ok_or("Choose one of the choices.")?.to_owned();
        match id {
            // For this conversation: a new chat begins on Pi's default.
            "model" => {
                let (provider, model) = value.split_once('/').ok_or("Choose one of the choices.")?;
                if self.ready {
                    self.call(J::obj().with("type", "set_model").with("provider", provider).with("modelId", model), "model", true);
                }
                self.model = Some(value);
            }
            "effort" => {
                if self.ready {
                    self.call(J::obj().with("type", "set_thinking_level").with("level", value.as_str()), "effort", true);
                }
                self.effort = Some(value);
            }
            _ => return Err("It has no such option.".into()),
        }
        // Pi says it itself where it runs; else it begins with that.
        if self.process.is_none() {
            if id == "model" {
                self.current.clone_from(&self.model);
                self.levels_of_before();
            } else {
                self.thinking.clone_from(&self.effort);
            }
            self.events.push(Event::State(J::obj().with("can", self.can()).with("options", self.options())));
        }
        Ok(())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Sign in with pi in a Terminal (/login), then send again.".into())
    }

    fn commands(&mut self) -> J {
        J::Arr(self.commands.iter().map(crate::chat::holds::of_pi).collect())
    }

    fn control(&mut self, what: &str, request: &J) -> Result<(), String> {
        match what {
            "compact" => {
                if self.turn || self.working || self.compacting {
                    return Err("Compact once it is quiet.".into());
                }
                self.start()?;
                let mut compact = J::obj().with("type", "compact");
                // What it is to keep, where the person said it.
                if let Some(words) = request.str("words").map(str::trim).filter(|words| !words.is_empty()) {
                    compact.set("customInstructions", words);
                }
                self.call(compact, "compact", false);
                self.compacting = true;
                self.begins();
                self.events.push(Event::Set(J::obj().with("id", format!("t-{}-compact-{}", self.nonce, self.next)).with("kind", "turn").with("began", crate::chat::js::now_ms())));
                self.events.push(Event::State(J::obj().with("phase", "compacting")));
                Ok(())
            }
            // As `/new` does in Pi: another conversation, under an id of its
            // own; what was said stays in sight.
            "clear" => {
                if self.turn || self.working || self.compacting {
                    return Err("Begin anew once it is quiet.".into());
                }
                self.rest();
                self.session = super::claude::uuid_of(&crate::chat::journal_id());
                (self.file, self.title) = (None, None);
                self.events.push(Event::Session(self.session.clone()));
                // What it was to go on from is not of this one.
                self.copied();
                if self.back.take().is_some() {
                    self.events.push(Event::Head(J::obj().with("before", J::Null)));
                }
                self.events.push(Event::State(J::obj().with("context", J::Null).with("usage", J::Null)));
                self.note("plain", &crate::chat::talk::anew("Pi"));
                Ok(())
            }
            _ => Err("Pi does not do that in a chat.".into()),
        }
    }

    fn end(&mut self) {
        if let Some(mut process) = self.process.take() {
            process.end();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pi() -> Pi {
        Pi::new("0123456789abcdef0123456789abcdef", "/tmp/orbit", "0197a4c2-1111-7000-8000-000000000001", None, None)
    }

    fn sets(events: &[Event]) -> Vec<J> {
        events.iter().filter_map(|e| if let Event::Set(item) = e { Some(item.clone()) } else { None }).collect()
    }

    #[test]
    fn whatever_pi_says_is_read_without_a_fall() {
        let mut p = pi();
        for line in [
            "",
            "{",
            "[1]",
            r#"{"type":"response"}"#,
            r#"{"type":"response","id":"m9","command":"get_state","success":true,"data":{"model":{"provider":7}}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":-3,"delta":"x"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":1e300,"delta":"ş€😀"}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"toolcall_end","toolCall":{"id":"","name":"bash"}}}"#,
            r#"{"type":"tool_execution_end","toolCallId":"nobody","result":7}"#,
            r#"{"type":"extension_ui_request","id":"u1","method":"select","options":[1,"Two",null],"timeout":-5}"#,
            r#"{"type":"extension_ui_request","method":"confirm"}"#,
            r#"{"type":"extension_ui_request","id":"u2","method":"notify","message":"Saved","notifyType":"warning"}"#,
            r#"{"type":"agent_settled","aborted":"yes"}"#,
        ] {
            p.line(line);
        }
        let events = p.events();
        let items = sets(&events);
        let card = items.iter().find(|i| i.str("kind") == Some("ask")).unwrap();
        assert_eq!(card.arr("questions").first().map(|q| q.arr("choices").len()), Some(1));
        assert!(items.iter().any(|i| i.str("tone") == Some("warn") && i.str("text") == Some("Saved")));
    }

    #[test]
    fn a_chat_offers_the_models_that_pi_told_last_before_pi_runs() {
        offers::tests::kept_for("pi-before");
        let offered = |pi: &mut Pi| {
            let told = pi.events().into_iter().rev().find_map(|event| if let Event::State(state) = event { state.get("options").cloned() } else { None });
            told.unwrap_or_default().as_arr().iter().map(|option| (option.str("value").unwrap().to_owned(), option.arr("choices").iter().filter_map(|choice| choice.str("id").map(str::to_owned)).collect::<Vec<_>>())).collect::<Vec<_>>()
        };
        let mut first = pi();
        first.opened();
        assert_eq!(offered(&mut first), []);
        first.pending.insert("m1".into(), "models");
        first.line(r#"{"type":"response","id":"m1","command":"get_available_models","success":true,"data":{"models":[{"provider":"stand","id":"neon","name":"Neon","reasoning":true,"input":["text"],"cost":{"input":1}},{"provider":"stand","id":"argon","name":"Argon","reasoning":true,"thinkingLevelMap":{"off":null,"xhigh":"x"},"input":["text","image"]}]}}"#);
        let mut next = pi();
        (next.model, next.effort) = (Some("stand/argon".into()), Some("high".into()));
        next.opened();
        let models = vec!["stand/neon".to_owned(), "stand/argon".to_owned()];
        let levels = |all: &[&str]| all.iter().map(|level| (*level).to_owned()).collect::<Vec<_>>();
        assert_eq!(offered(&mut next), [("stand/argon".to_owned(), models.clone()), ("high".to_owned(), levels(&["minimal", "low", "medium", "high", "xhigh"]))]);
        // Nobody need ask for what was told just now.
        next.clients(1);
        assert!(!next.asks_for.runs());
        // Another model has other levels, and holds for the Pi that begins.
        next.option("model", &"stand/neon".into()).unwrap();
        assert_eq!(offered(&mut next), [("stand/neon".to_owned(), models.clone()), ("high".to_owned(), levels(&["off", "minimal", "low", "medium", "high"]))]);
        next.option("effort", &"low".into()).unwrap();
        assert_eq!(offered(&mut next)[1].0, "low");
        assert_eq!((next.model.as_deref(), next.effort.as_deref()), (Some("stand/neon"), Some("low")));
    }

    /// What one of Claude's models says between its steps comes as thinking
    /// here too.
    #[test]
    fn words_to_the_person_sent_as_thinking_are_words_once_the_answer_is_whole() {
        let mut p = pi();
        for line in [
            r#"{"type":"message_start","message":{"role":"assistant","content":[]}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_start","contentIndex":0}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","contentIndex":0,"delta":"Hm."}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_end","contentIndex":0,"content":"Hm."}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_delta","contentIndex":1,"delta":"I run the tests."}}"#,
            r#"{"type":"message_update","assistantMessageEvent":{"type":"thinking_end","contentIndex":1,"content":"I run the tests."}}"#,
            r#"{"type":"message_end","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Hm.","thinkingSignature":"CAQSFQoQCBIYAjgBQgh0aGlua2luZxIBAA=="},{"type":"thinking","thinking":"I run the tests.","thinkingSignature":"CAQSFgoRCBIYAjgBQgluYXJyYXRpb24SAQA="},{"type":"thinking","thinking":" ","thinkingSignature":"CAQSFgoRCBIYAjgBQgluYXJyYXRpb24SAQA="}],"stopReason":"toolUse"}}"#,
        ] {
            p.line(line);
        }
        let told = sets(&p.events());
        // One without a word is none.
        assert!(told.iter().all(|item| item.str("kind") != Some("text") || item.str("text").is_some_and(|text| !text.trim().is_empty())), "{told:?}");
        let mut last: Vec<(String, String)> = Vec::new();
        for item in told.iter().filter(|item| item.str("text").is_some_and(|text| !text.is_empty())) {
            let (id, kind) = (item.str("id").unwrap().to_owned(), item.str("kind").unwrap().to_owned());
            last.retain(|(known, _)| *known != id);
            last.push((id, kind));
        }
        assert_eq!(last.iter().map(|(_, kind)| kind.as_str()).collect::<Vec<_>>(), ["thought", "text"], "{last:?}");
    }

    /// One short line for each name, in the order they first came: another
    /// word takes its place, none takes it away, and all go with the process.
    #[test]
    fn what_an_extension_says_of_itself_stands_until_it_takes_it_back() {
        let mut p = pi();
        let mut told = |line: &str| {
            p.line(line);
            let of = |event| if let Event::State(state) = event { state.get("status").map(J::text) } else { None };
            p.events().into_iter().filter_map(of).collect::<Vec<_>>()
        };
        let status = |key: &str, text: &str| format!(r#"{{"type":"extension_ui_request","id":"u","method":"setStatus","statusKey":"{key}"{text}}}"#);
        assert_eq!(told(&status("index", r#","statusText":"\u001b[33mindexing\u001b[0m""#)), [r#"[{"id":"status:index","text":"indexing"}]"#]);
        assert!(told(&status("index", r#","statusText":"indexing""#)).is_empty(), "the same again");
        // A widget has lines, and comes without an id where Pi awaits nothing.
        assert_eq!(told(r#"{"type":"extension_ui_request","method":"setWidget","widgetKey":"tests","widgetLines":["3 tests","left"]}"#), [r#"[{"id":"status:index","text":"indexing"},{"id":"widget:tests","text":"3 tests left"}]"#]);
        assert!(told(r#"{"type":"extension_ui_request","id":"u","method":"setWidget","widgetKey":"data","widgetLines":["{\"runs\":[]}"]}"#).is_empty(), "for programs");
        assert_eq!(told(&status("index", "")), [r#"[{"id":"widget:tests","text":"3 tests left"}]"#]);
        let long = told(&status("index", &format!(r#","statusText":"{}""#, "a".repeat(300))));
        assert!(long[0].contains(&format!("{}…", "a".repeat(199))) && !long[0].contains(&"a".repeat(200)));
        p.says_nothing();
        let last = p.events().pop();
        assert!(matches!(&last, Some(Event::State(state)) if state.get("status") == Some(&J::Null)), "{last:?}");
    }

    #[test]
    fn a_message_is_sent_once_pi_takes_it_and_what_waits_in_its_queue_comes_back_on_a_stop() {
        let mut p = pi();
        p.process = None;
        p.ready = true;
        // Given without a process: held, as the start failed here.
        p.turn = true;
        p.first = Some("i1".into());
        p.pending.insert("m1".into(), "prompt");
        p.line(r#"{"type":"response","id":"m1","command":"prompt","success":true,"data":{"disposition":"started"}}"#);
        p.given.push_back(gives("i2", "also this"));
        p.given.push_back(gives("i3", "and this"));
        p.line(r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"also this"}]}}"#);
        p.pending.insert("m2".into(), "clear");
        p.stopping = true;
        p.line(r#"{"type":"response","id":"m2","command":"clear_queue","success":true,"data":{"steering":["and this"],"followUp":[]}}"#);
        p.line(r#"{"type":"agent_settled","aborted":true}"#);
        let told: Vec<String> = p
            .events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Sent(id) => Some(format!("sent {id}")),
                Event::Unread(id) => Some(format!("unread {id}")),
                Event::Unsure(id) => Some(format!("unsure {id}")),
                Event::Ended(how) => Some(format!("ended {how}")),
                _ => None,
            })
            .collect();
        assert_eq!(told, ["sent i1", "sent i2", "unread i3", "ended stopped"]);
        assert!(!p.turn && p.given.is_empty());
    }

    fn gives(item: &str, words: &str) -> Given {
        Given { item: item.into(), words: words.into(), command: J::obj().with("type", "prompt").with("message", words).with("streamingBehavior", "steer") }
    }

    /// One alone is asked back: Pi gives all that waits in its queue, and has
    /// the others again.
    #[test]
    fn a_message_pi_has_not_read_comes_back_alone() {
        let mut p = pi();
        (p.ready, p.turn) = (true, true);
        p.given.extend([gives("i1", "one"), gives("i2", "two"), gives("i3", "three")]);
        p.pending.insert("m9".into(), "clear");
        p.back_asked = vec!["i2".into(), "i1".into()];
        // One was read just before.
        p.line(r#"{"type":"message_start","message":{"role":"user","content":[{"type":"text","text":"one"}]}}"#);
        p.line(r#"{"type":"response","id":"m9","command":"clear_queue","success":true,"data":{"steering":["two","three"],"followUp":[]}}"#);
        let told: Vec<String> = p.events().iter().filter_map(|event| match event {
            Event::Sent(id) => Some(format!("sent {id}")),
            Event::Unread(id) => Some(format!("unread {id}")),
            Event::Kept(id) => Some(format!("kept {id}")),
            _ => None,
        }).collect();
        assert_eq!(told, ["sent i1", "unread i2"]);
        assert_eq!(p.given.iter().map(|given| given.item.as_str()).collect::<Vec<_>>(), ["i3"]);
        assert_eq!(p.steers.values().collect::<Vec<_>>(), ["i3"], "given again");
        // It answers that it has none of what is asked for.
        p.back_asked = vec!["i3".into()];
        p.pending.insert("m10".into(), "clear");
        p.line(r#"{"type":"response","id":"m10","command":"clear_queue","success":true,"data":{"steering":[],"followUp":[]}}"#);
        assert!(matches!(&p.events()[..], [Event::Kept(id)] if id == "i3"));
        // Not ready yet, Pi never heard of it.
        (p.ready, p.given, p.steers) = (false, VecDeque::new(), HashMap::new());
        p.steers(gives("i4", "four"));
        p.process = Some(Process::start(std::process::Command::new("cat"), "test").unwrap());
        assert_eq!((p.withdraw("i4"), p.withdraw("i4")), (Withdrawn::Done, Withdrawn::No));
        assert!(p.held.is_empty() && p.given.is_empty() && p.steers.is_empty());
    }

    /// What failed while no turn ran is none of the next one's reasons.
    #[test]
    fn a_turn_that_fails_says_no_reason_of_before_it() {
        let mut p = pi();
        p.ready = true;
        let failed = |p: &mut Pi| {
            p.finish("failed");
            sets(&p.events()).iter().filter_map(|item| item.get("failure")?.str("kind").map(str::to_owned)).collect::<Vec<_>>()
        };
        let error = r#"{"type":"message_end","message":{"role":"assistant","content":[],"provider":"lab","stopReason":"error","errorMessage":"529 overloaded"}}"#;
        p.line(error);
        p.line(r#"{"type":"agent_start"}"#);
        assert_eq!(failed(&mut p), Vec::<String>::new());
        p.line(r#"{"type":"agent_start"}"#);
        p.line(error);
        assert_eq!(failed(&mut p).len(), 1);
    }

    #[test]
    fn a_compaction_tells_its_sizes_by_the_names_the_window_reads_and_one_pi_refused_is_said_once() {
        let mut p = pi();
        p.line(r#"{"type":"compaction_end","reason":"threshold","result":{"summary":"s","tokensBefore":152000,"estimatedTokensAfter":9800},"aborted":false,"willRetry":false}"#);
        let note = sets(&p.events()).pop().unwrap();
        assert_eq!((note.str("of"), note.num("before"), note.num("after")), (Some("compact"), Some(152000.), Some(9800.)));
        p.pending.insert("m7".into(), "compact");
        p.line(r#"{"type":"compaction_end","reason":"manual","aborted":false,"willRetry":false,"errorMessage":"Compaction failed: Nothing to compact (session too small)"}"#);
        p.line(r#"{"type":"response","id":"m7","command":"compact","success":false,"error":"Nothing to compact (session too small)"}"#);
        let said: Vec<String> = sets(&p.events()).iter().filter(|i| i.str("kind") == Some("note")).filter_map(|i| i.str("text").map(str::to_owned)).collect();
        assert_eq!(said, ["It could not compact the conversation: Nothing to compact (session too small)"]);
    }

    #[test]
    fn an_extensions_question_is_answered_with_what_was_chosen() {
        let mut p = pi();
        p.line(r#"{"type":"extension_ui_request","id":"u1","method":"select","title":"Which?","options":["Tea","Coffee"]}"#);
        let card = sets(&p.events()).pop().unwrap();
        assert_eq!(card.str("of"), Some("choose"));
        let answer = J::parse(r#"{"answers":{"q":["c1"]}}"#).unwrap();
        assert_eq!(p.answer(&card, &answer), Ok(false));
        assert!(p.answer(&card, &answer).is_err(), "answered once");
        // A confirmation said yes to for the rest of the chat is not asked again.
        let confirm = r#"{"type":"extension_ui_request","id":"u2","method":"confirm","title":"Run it?","message":"rm -rf target"}"#;
        p.line(confirm);
        let card = sets(&p.events()).pop().unwrap();
        assert_eq!(card.str("of"), Some("allow"));
        assert_eq!(p.answer(&card, &J::parse(r#"{"choice":"always"}"#).unwrap()), Ok(false));
        p.line(&confirm.replace("u2", "u3"));
        assert!(sets(&p.events()).is_empty() && p.asks.is_empty());
    }
}
