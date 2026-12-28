//! Claude Code's own transcript of a conversation, `<session>.jsonl`, read
//! line by line as a chat's items: for a conversation that goes on in a
//! Terminal, followed as it grows, or read once to go on with it as a chat.
//! Claude writes each block of its answer as a record of its own once the
//! block is whole, a tool's result once it ran, and the end of a turn.
use super::Event;
use super::claude::{answered_card, filler, iso_ms, output_of, step_end, told_mode, tools};
use crate::chat::js::J;
use crate::chat::pictures::{self, Book, Place};
use crate::chat::ran::{ENDED, HERE, PART, TAME};
use crate::chat::talk::{ACCESS, WAITED, now::WROTE, width};
use std::collections::HashMap;

/// A turn that runs: its item's id, when it began, and the most Claude Code
/// might do unasked in it.
#[derive(Debug)]
struct Turn {
    id: String,
    began: f64,
    access: Option<&'static str>,
}

/// What a mode of Claude Code's lets it do unasked, in Moonship's words;
/// none for the others, as that which plans and changes nothing.
fn access_of(mode: &str) -> Option<&'static str> {
    [("default", "ask"), ("acceptEdits", "edits"), ("auto", "auto"), ("bypassPermissions", "full")].iter().find(|(name, _)| *name == mode).map(|(_, access)| *access)
}

impl Turn {
    fn item(&self) -> J {
        let item = J::obj().with("id", self.id.as_str()).with("kind", "turn").with("began", self.began);
        match self.access {
            Some(access) => item.with(ACCESS, access),
            None => item,
        }
    }
}

/// A step whose result has not come, or whose work goes on in the
/// background: under the name Claude has for that work, and up to when, where
/// it has a time (a monitor). A sub-agent that ended may `wait` since then for
/// work of its own in the background, and go on after it.
#[derive(Debug)]
struct Open {
    item: J,
    name: String,
    input: J,
    began: f64,
    behind: bool,
    output: Option<String>,
    task: String,
    until: Option<f64>,
    waits: Option<f64>,
}

/// A sub-agent at work: its step, and Claude's name for it, "" while that is
/// not known. One that ended and may go on is one too, since then.
#[derive(Debug)]
pub struct Subagent {
    pub step: String,
    pub task: String,
    pub ended: Option<f64>,
}

/// A message a client sent: its words, the files whose paths went with
/// them, its item, and whether Claude has it.
#[derive(Debug)]
struct Ours {
    words: String,
    files: Vec<String>,
    item: J,
    sent: bool,
    /// Whether it went is not known, and it may have been sent again.
    doubted: bool,
}

/// A part of the answer that is written now, as Claude Code's mod tells it:
/// the transcript has it only once it is whole.
#[derive(Debug)]
struct Part {
    index: usize,
    /// The item it is told as.
    id: String,
    thought: bool,
    text: String,
    /// How much of it was told.
    told: usize,
    /// The transcript has it.
    written: bool,
}

/// The answer that is written now.
#[derive(Debug, Default)]
struct Flow {
    /// The request it is the answer to, by the mod's name for it.
    at: String,
    parts: Vec<Part>,
    /// The tools it asks for that the transcript has not yet.
    tools: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Transcript {
    folder: String,
    events: Vec<Event>,
    flow: Flow,
    /// What the transcript told in the turn that runs, and the mod had not:
    /// it may come behind.
    ahead: Vec<String>,
    /// The parts of answers that go by the item they were written as, by the
    /// transcript's own name for them.
    flowed: HashMap<String, String>,
    /// A line the person ran with `!`, until its output is written down:
    /// its step's id, the line, and when (0.29).
    bash: Option<(String, String, f64)>,
    turn: Option<Turn>,
    /// The message that ended the last turn and that turn: what more of
    /// that message comes belongs to it.
    ended: Option<(String, String)>,
    steps: HashMap<String, Open>,
    /// Sub-agents that ended, by Claude's name for them: a message sets one
    /// to work again. And what each is called.
    rested: HashMap<String, (String, Open)>,
    /// What each sub-agent was begun for, by the same name: what it writes to
    /// Claude is told as from that.
    begun: HashMap<String, String>,
    /// The tasks Claude keeps a list of, and the calls about them that wait
    /// for their result.
    tasked: tools::Tasks,
    listed: HashMap<String, (String, J)>,
    /// What the person typed while Claude worked, told already, until
    /// Claude takes it.
    queued: Vec<Queued>,
    /// What Claude took into the turn that ran: its pictures come after.
    absorbed: Vec<Queued>,
    /// What waited and was told as never read.
    lost: Vec<Queued>,
    /// How many of what waited begin turns of their own, whose records come.
    begins: usize,
    /// Whether the last of them began the turn that runs, more to come with
    /// it, and nothing came in that yet.
    with_more: bool,
    /// Messages a client sent, typed into the Terminal for it.
    ours: Vec<Ours>,
    /// The items that go by another name than their record's, by that: a
    /// client's messages, and those told as they were queued. A copy of the
    /// conversation, and the conversation read again, have the same records:
    /// they tell of the same items ([`Transcript::anew`]).
    names: HashMap<String, J>,
    /// How many messages of the person there were, after which of them each
    /// record comes, by its id, and after which each item was made: one that
    /// goes on from an earlier record than the last leaves out what came
    /// since, sent by mistake or gone back over.
    messages: usize,
    now: usize,
    after: HashMap<u64, usize>,
    made: HashMap<String, usize>,
    /// The file Claude keeps the conversation's plan in, once it plans.
    pub plan: Option<std::path::PathBuf>,
    /// The ids of the plans it asked to start on.
    plans: Vec<String>,
    /// The tools Claude asked for and has no result of yet.
    asked: Vec<(String, String, J)>,
    /// The model that answered last, the name it was asked for by, how hard
    /// it thought, and the context it was given.
    pub model: Option<String>,
    pub requested: Option<String>,
    pub effort: Option<String>,
    pub used: Option<f64>,
    /// What Claude Code might do unasked as the last message was typed, as it
    /// names it, and the version that wrote the last message.
    pub mode: Option<String>,
    pub version: Option<String>,
    /// How full it was when Claude Code last compacted it by itself: the
    /// transcript tells no other size.
    pub room: Option<f64>,
    /// Steps keep no output nor diff: the older part of a long conversation.
    pub lean: bool,
    /// When the last record was written.
    pub last: f64,
    /// Where Claude Code's shell stood as the last record was written.
    cwd: Option<String>,
    /// The line being read: the file it is in, where it begins there, and
    /// how long it is. What it has pictures of is read there again.
    pub here: Option<(Book, u64, usize)>,
    /// Where several processes have the conversation open, when the oldest of
    /// them began: what was typed since may wait in any of them.
    pub shared: Option<f64>,
    /// What is read now begins with a copy of what was read before, record
    /// for record: those are passed.
    pub copied: bool,
}

/// A message typed while Claude worked: its words as Claude keeps them, its
/// item, whether that is a client's, and when it was typed.
#[derive(Debug)]
struct Queued {
    words: String,
    item: J,
    ours: bool,
    when: f64,
}

/// What the name of an item begins with that was typed at the prompt a
/// moment ago.
const TYPED: &str = "typed-";

/// Why a message that Claude Code had taken was never read: what waits in it
/// goes with its process, and one that goes on with the conversation knows
/// nothing of it.
pub const UNREAD: &str = "Claude Code ended before it read this.";

/// What Claude puts before the words the person gave with a no.
const REFUSED: &str = "The user doesn't want to proceed with this tool use.";
const INSTEAD: &str = "the user said:\n";

/// A record's id, as it is remembered.
fn mark(uuid: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hash = DefaultHasher::new();
    uuid.hash(&mut hash);
    hash.finish()
}

/// Where `needle` is in `hay`.
fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Words as compared: Claude keeps a message's lines, not the ends of
/// them, nor its last line breaks, and its prompt makes four spaces of a tab.
fn same(words: &str) -> String {
    words.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ").lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// A message as typed: Claude Code keeps what was pasted into it between
/// `<pasted_content id="N">` and `</pasted_content id="N">`.
fn unpaste(words: &str) -> String {
    const OPEN: &str = "<pasted_content id=";
    if !words.contains(OPEN) {
        return words.to_owned();
    }
    let (mut out, mut rest) = (String::new(), words);
    while let Some(at) = rest.find(OPEN) {
        let Some(body) = rest[at..].find('>').map(|end| at + end + 1) else { break };
        let Some(close) = rest[body..].find("</pasted_content").map(|end| body + end) else { break };
        out.push_str(&rest[..at]);
        out.push_str(rest[body..close].trim_matches('\n'));
        rest = rest[close..].find('>').map_or("", |end| &rest[close + end + 1..]);
    }
    out.push_str(rest);
    out.trim().to_owned()
}

/// Words without the `[Image #1]` Claude Code puts before them for each
/// picture that was pasted with them.
pub(super) fn unmarked(words: &str) -> &str {
    let mut rest = words;
    while let Some(number) = rest.trim_start().strip_prefix("[Image #") {
        let after = number.trim_start_matches(|c: char| c.is_ascii_digit());
        let Some(after) = after.strip_prefix(']').filter(|_| after.len() < number.len()) else { break };
        rest = after.trim_start();
    }
    rest
}

/// Words without the lines that are one of `files`: Claude Code takes the
/// path of a picture out of what was pasted, and leaves any other.
fn without(words: &str, files: &[String]) -> String {
    words.lines().filter(|line| !files.iter().any(|file| file == line.trim_end())).collect::<Vec<_>>().join("\n")
}

/// The words of a message: its text, or that of its blocks.
fn words_of(content: Option<&J>) -> String {
    match content {
        Some(J::Str(text)) => text.clone(),
        Some(J::Arr(blocks)) => blocks.iter().filter_map(|b| b.str("text")).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// The text between `<name>` and `</name>` in a notice of Claude's.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{name}>");
    let at = text.find(&open)? + open.len();
    let end = text[at..].find(&format!("</{name}>"))?;
    Some(&text[at..at + end])
}

/// Whether words are Claude Code's own to Claude, in a tag of theirs, and
/// nobody's who typed them: a page's `<div>` may be what was typed.
fn tagged(words: &str) -> bool {
    let Some(rest) = words.strip_prefix('<') else { return false };
    let name = rest.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))).next().unwrap_or_default();
    name.contains(['-', '_']) || matches!(name, "tick" | "channel")
}

/// What Claude Code calls the work in a notice of its own, in quotes.
fn quoted(summary: &str) -> Option<&str> {
    let (_, rest) = summary.split_once('"')?;
    Some(rest.rsplit_once('"')?.0).filter(|name| !name.trim().is_empty())
}

/// A command as typed, `/name` and what came with it, where Claude answers
/// it: Claude Code writes down those of its own in another way.
fn command(words: &str) -> Option<String> {
    let name = words.starts_with("<command-message>").then(|| tag(words, "command-name"))??;
    Some(spaced(&format!("{name} {}", tag(words, "command-args").unwrap_or_default())))
}

/// A command with one space after its name.
fn spaced(words: &str) -> String {
    match words.split_once(char::is_whitespace) {
        Some((name, with)) if words.starts_with('/') => format!("{name} {}", with.trim()).trim_end().to_owned(),
        _ => words.to_owned(),
    }
}

impl Transcript {
    pub fn new(folder: &str) -> Transcript {
        Transcript { folder: folder.to_owned(), ..Transcript::default() }
    }

    /// The reader of the conversation that follows this one in the same
    /// Terminal (/clear, or one opened there): what the same program has, the
    /// messages typed there that it may write down yet, and the names of its
    /// items go on.
    pub fn anew(&mut self, folder: &str) -> Transcript {
        Transcript {
            folder: folder.to_owned(),
            model: self.model.take(),
            requested: self.requested.take(),
            effort: self.effort.take(),
            room: self.room,
            mode: self.mode.take(),
            version: self.version.take(),
            ours: std::mem::take(&mut self.ours),
            names: std::mem::take(&mut self.names),
            flowed: std::mem::take(&mut self.flowed),
            ..Transcript::default()
        }
    }

    /// Another model answers from here on.
    pub fn takes(&mut self, model: &str) {
        // Another may have another size.
        if self.model.as_deref().is_some_and(|was| was != model) {
            self.room = None;
        }
        self.model = Some(model.to_owned());
    }

    /// The items it told of, by their ids, but for those taken back.
    pub fn told(&self) -> impl Iterator<Item = &str> {
        self.made.keys().map(String::as_str)
    }

    /// The record that message `id` of the person's is, where Claude has it.
    pub fn record_of(&self, id: &str) -> Option<String> {
        let uuid = |name: &str| crate::resume::uuid(name).then(|| name.to_owned());
        match id.strip_prefix("u-") {
            Some(own) => uuid(own),
            None => self.names.iter().filter(|(_, item)| item.str("id") == Some(id)).find_map(|(name, _)| uuid(name)),
        }
    }

    /// Whether a line may tell anything: most of a transcript's bytes are
    /// requests, listings and snapshots no item is made of, passed over
    /// before they are parsed.
    pub fn wanted(line: &[u8]) -> bool {
        let head = &line[..line.len().min(192)];
        if let Some(rest) = head.strip_prefix(b"{\"type\":\"") {
            return [&b"user\""[..], b"assistant\"", b"system\"", b"queue-operation\""].iter().any(|kind| rest.starts_with(kind));
        }
        if let Some(at) = find(head, b"\"attachment\":{\"type\":\"") {
            return [&b"queued_command\""[..], b"plan_mode\"", b"task_status\""].iter().any(|kind| head[at + 22..].starts_with(kind));
        }
        find(head, b"\"isSidechain\":true").is_none()
    }

    /// One line of the transcript.
    pub fn line(&mut self, line: &[u8]) {
        if !Self::wanted(line) {
            return self.passed(line);
        }
        let Some(record) = std::str::from_utf8(line).ok().and_then(J::parse_agent) else { return };
        if self.copied && record.str("uuid").is_some_and(|uuid| self.after.contains_key(&mark(uuid.as_bytes()))) {
            return;
        }
        let when = record.str("timestamp").and_then(iso_ms).unwrap_or(self.last);
        self.last = self.last.max(when);
        if let Some(version) = record.str("version") {
            self.version = Some(version.to_owned());
        }
        if let Some(mode) = record.str("permissionMode") {
            self.mode = Some(told_mode(mode));
        }
        if let Some(cwd) = record.str("cwd").filter(|cwd| cwd.starts_with('/')) {
            self.cwd = Some(cwd.to_owned());
        }
        let (before, messages) = (self.events.len(), self.messages);
        match record.str("type") {
            Some("user") => self.user(&record, when),
            Some("assistant") => self.assistant(&record, when),
            Some("system") => self.system(&record, when),
            Some("queue-operation") => self.queue(&record, when),
            Some("attachment") => self.attachment(&record),
            _ => {}
        }
        // The message that begins a turn tells the mode of that one.
        self.widened();
        let after = if self.messages == messages { self.comes_after(&record) } else { self.now };
        for event in &self.events[before..] {
            if let Event::Set(item) = event
                && let Some(id) = item.str("id")
                && !self.made.contains_key(id)
            {
                self.made.insert(id.to_owned(), after);
            }
        }
        if let Some(uuid) = record.str("uuid") {
            self.after.insert(mark(uuid.as_bytes()), after);
        }
    }

    /// A record no item is made of: what comes after it comes after the same
    /// message as itself.
    fn passed(&mut self, line: &[u8]) {
        const PARENT: &[u8] = b"\"parentUuid\":";
        const OWN: &[u8] = b"\"uuid\":\"";
        const LONG: usize = 36;
        let head = &line[..line.len().min(192)];
        let Some(at) = find(head, PARENT).map(|at| at + PARENT.len()).filter(|_| find(head, b"\"isSidechain\":true").is_none()) else { return };
        let after = match line[at..].strip_prefix(b"\"").and_then(|parent| parent.get(..LONG)) {
            Some(parent) => self.after.get(&mark(parent)).copied().unwrap_or(self.now),
            None => 0,
        };
        // Its own comes behind what it holds.
        if let Some(uuid) = line.windows(OWN.len()).rposition(|w| w == OWN).and_then(|at| line.get(at + OWN.len()..)?.get(..LONG)) {
            let known = self.after.entry(mark(uuid)).or_insert(after);
            if !self.copied {
                *known = after;
            }
        }
    }

    /// After which message of the person a record comes: the one its parent
    /// does. A compaction tells its parent in its own way.
    fn comes_after(&self, record: &J) -> usize {
        match record.str("parentUuid").or_else(|| record.str("logicalParentUuid")) {
            Some(parent) => self.after.get(&mark(parent.as_bytes())).copied().unwrap_or(self.now),
            None if record.str("subtype").is_none() && record.get("parentUuid").is_some() => 0,
            None => self.now,
        }
    }

    /// The person's next message, or a notice Claude goes on with. The
    /// conversation goes on from the record before it: the messages since
    /// that one were taken back, and what came of them.
    fn next(&mut self, record: &J) {
        let from = self.comes_after(record);
        if from < self.now {
            let mut gone: Vec<String> = self.made.iter().filter(|(_, after)| **after > from).map(|(id, _)| id.clone()).collect();
            gone.sort_unstable();
            self.made.retain(|_, after| *after <= from);
            let is = |id: &str| gone.binary_search_by(|one| one.as_str().cmp(id)).is_ok();
            self.turn.take_if(|turn| is(&turn.id));
            self.ended.take_if(|(_, turn)| is(turn));
            self.steps.retain(|id, _| !is(id));
            for queued in [&mut self.queued, &mut self.absorbed, &mut self.lost] {
                queued.retain(|queued| queued.ours || !queued.item.str("id").is_some_and(is));
            }
            self.events.push(Event::Gone(gone));
        }
        self.messages += 1;
        self.now = self.messages;
    }

    /// What it made of the lines since.
    pub fn take(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Whether a turn runs, as far as the transcript tells.
    pub fn running(&self) -> bool {
        self.turn.is_some()
    }

    /// A client's message `item`, typed into the Terminal as `words`, the
    /// paths of `files` among them: what Claude makes of it is told of that
    /// item.
    pub fn expect(&mut self, words: &str, files: Vec<String>, item: J) {
        self.ours.push(Ours { words: spaced(&same(&without(words, &files))), files, item: item.with("state", "sent"), sent: false, doubted: false });
    }

    /// The person typed `words` at the prompt to begin a turn: shown at once,
    /// while the transcript has it only as the turn begins.
    pub fn typed_now(&mut self, words: &str) {
        let words = unpaste(words);
        let known = spaced(&same(&words));
        if self.turn.is_some() || known.is_empty() || known.starts_with(['/', '!']) || self.ours.iter().any(|ours| ours.words == known) {
            return;
        }
        let id = format!("{TYPED}{}", crate::chat::js::now_ms());
        let item = J::obj().with("id", id).with("kind", "user").with("text", words.as_str()).with("files", J::Arr(Vec::new())).with("state", "sent").with("by", "Terminal");
        self.events.push(Event::Set(item.clone()));
        self.ours.push(Ours { words: known, files: Vec::new(), item, sent: true, doubted: false });
    }

    /// It began none after all: something of the person's kept it back.
    pub fn untyped(&mut self, words: &str) {
        let known = spaced(&same(&unpaste(words)));
        self.typed_away(|ours| ours.words == known);
    }

    /// Those typed and not in the transcript that are meant go.
    fn typed_away(&mut self, meant: impl Fn(&Ours) -> bool) {
        let mut gone = Vec::new();
        self.ours.retain(|ours| match ours.item.str("id").filter(|id| id.starts_with(TYPED) && meant(ours)) {
            Some(id) => {
                gone.push(id.to_owned());
                false
            }
            None => true,
        });
        if !gone.is_empty() {
            self.events.push(Event::Gone(gone));
        }
    }

    /// Whether what is written now is the answer to request `at`.
    pub fn flows_at(&self, at: &str) -> bool {
        self.flow.at == at
    }

    /// The next pieces of the answer to request `at`: `[part, words]`, of a
    /// thought `[part, words, "thought"]`, of a tool `[part, {"id", "name",
    /// "input"}]` with as much of its input as is there, `[]` at the end.
    pub fn flows(&mut self, at: &str, pieces: &[J]) {
        if self.flow.at != at {
            if !self.flow.at.is_empty() {
                self.ahead.clear();
            }
            self.flow_over(false);
            self.flow.at = at.to_owned();
        }
        for piece in pieces {
            let J::Arr(piece) = piece else { continue };
            match piece.as_slice() {
                [index, J::Str(more), kind @ ..] => {
                    let index = index.as_num().unwrap_or_default() as usize;
                    // It was cut off on its way and is written anew.
                    if self.flow.parts.last().is_some_and(|last| last.index > index) {
                        self.flow_over(false);
                    }
                    match self.flow.parts.iter_mut().find(|part| part.index == index) {
                        Some(part) => part.text.push_str(more),
                        None => {
                            let id = format!("w-{at}.{index}");
                            self.flow.parts.push(Part { index, id, thought: !kind.is_empty(), text: more.clone(), told: 0, written: false });
                        }
                    }
                }
                [_, tool] => {
                    self.tell_flow();
                    self.tool_comes(tool);
                }
                _ => {}
            }
        }
        self.tell_flow();
    }

    /// What is written and was not told yet, once the turn it is of is there.
    fn tell_flow(&mut self) {
        let Some(turn) = self.turn_id() else { return };
        for part in self.flow.parts.iter_mut().filter(|part| !part.written && part.told < part.text.len()) {
            if part.told > 0 {
                self.events.push(Event::Grow { id: part.id.clone(), field: "text", text: part.text[part.told..].to_owned() });
            } else {
                // Of what the transcript had first nothing is told twice.
                if part.text.trim().is_empty() || self.ahead.iter().any(|words| words.starts_with(part.text.trim_end())) {
                    continue;
                }
                let kind = if part.thought { "thought" } else { "text" };
                let item = J::obj().with("id", part.id.as_str()).with("kind", kind).with("text", part.text.as_str()).with("turn", turn.as_str()).with("open", true);
                self.events.push(Event::Set(item));
            }
            part.told = part.text.len();
        }
    }

    /// Claude writes what it asks tool `tool` for.
    fn tool_comes(&mut self, tool: &J) {
        let (Some(id), Some(name), Some(turn)) = (tool.str("id"), tool.str("name"), self.turn_id()) else { return };
        let card = matches!(name, "AskUserQuestion" | "ExitPlanMode") || tools::Tasks::keeps(name);
        if card || self.made.contains_key(id) {
            return;
        }
        let input = tool.get("input").cloned().unwrap_or_default();
        self.events.push(Event::Set(tools::begun(id, name, &input, &self.folder).with("turn", turn)));
        if !self.flow.tools.iter().any(|known| known == id) {
            self.flow.tools.push(id.to_owned());
        }
    }

    /// The item that part `row` of the transcript, which says `words`, was
    /// written as.
    fn written_as(&mut self, row: &str, thought: bool, words: &str) -> Option<(String, String)> {
        if let Some(id) = self.flowed.get(row) {
            return Some((id.clone(), words.to_owned()));
        }
        let is = |part: &&mut Part| !part.written && part.thought == thought && (words.starts_with(part.text.trim_end()) || thought && words.trim().is_empty());
        let Some(part) = self.flow.parts.iter_mut().find(is) else {
            if !words.trim().is_empty() {
                self.ahead.push(words.to_owned());
            }
            return None;
        };
        part.written = true;
        // A thought may be written down without its words.
        let words = if words.trim().is_empty() { part.text.clone() } else { words.to_owned() };
        let told = (part.told > 0).then(|| (part.id.clone(), words))?;
        self.flowed.insert(row.to_owned(), told.0.clone());
        Some(told)
    }

    /// Nothing more comes of the answer that was written: what the transcript
    /// never had of it goes. Where the person cut it off, its words stay as
    /// they stand in the Terminal.
    fn flow_over(&mut self, cut: bool) {
        let flow = std::mem::take(&mut self.flow);
        let mut gone: Vec<String> = flow.tools.into_iter().filter(|id| !self.made.contains_key(id)).collect();
        let turn = self.turn_id();
        for part in flow.parts.into_iter().filter(|part| part.told > 0 && !part.written) {
            match turn.as_deref().filter(|_| cut) {
                Some(turn) => {
                    let kind = if part.thought { "thought" } else { "text" };
                    self.events.push(Event::Set(J::obj().with("id", part.id).with("kind", kind).with("text", part.text).with("turn", turn)));
                }
                None => gone.push(part.id),
            }
        }
        if !gone.is_empty() {
            self.events.push(Event::Gone(gone));
        }
        self.flow.at = flow.at;
    }

    /// Whether the client's message `id` went is not known.
    pub fn doubt(&mut self, id: &str) {
        self.ours.iter_mut().filter(|ours| ours.item.str("id") == Some(id)).for_each(|ours| ours.doubted = true);
    }

    /// The client's message whose words these are, told sent once: its item,
    /// which record `name` goes by from now on. One that may have gone is
    /// meant where no other has the same words.
    fn claim(&mut self, words: &str, name: &str, keep: bool) -> Option<J> {
        let meant = |ours: &Ours| if ours.files.is_empty() { ours.words == same(words) } else { ours.words == same(&without(unmarked(words), &ours.files)) };
        let at = self.ours.iter().position(|ours| !ours.doubted && meant(ours)).or_else(|| self.ours.iter().position(meant))?;
        let ours = &mut self.ours[at];
        let item = ours.item.clone();
        let id = item.str("id").unwrap_or_default();
        self.made.insert(id.to_owned(), self.now);
        if !std::mem::replace(&mut ours.sent, true) {
            self.events.push(Event::Sent(id.to_owned()));
        }
        if !keep {
            self.ours.remove(at);
        }
        self.names.insert(name.to_owned(), item.clone());
        Some(item)
    }

    /// The item record `name` goes by, told of before it was read again:
    /// whole, in the turn that runs now.
    fn named(&self, name: &str, in_turn: bool) -> Option<J> {
        let mut item = self.names.get(name)?.clone();
        item.remove("turn");
        if in_turn && let Some(turn) = self.turn_id() {
            item.set("turn", turn);
        }
        Some(item)
    }

    /// The turn that runs, as far as the transcript tells.
    pub fn turn(&self) -> Option<String> {
        self.turn_id()
    }

    /// The tool Claude asked to use last, with no result yet: its step's
    /// id, its name and what it is given.
    /// The one tool asked for with no result yet: none when there are
    /// several, as what is asked about then is not known from here.
    pub fn asked(&self) -> Option<&(String, String, J)> {
        self.asked.first().filter(|_| self.asked.len() == 1)
    }

    /// Ends the turn that runs, as `how`: nothing more of it will come.
    pub fn finish(&mut self, how: &'static str) {
        let last = self.last;
        self.end(how, last, None);
    }

    /// Where the pictures are that the line being read has of `key`.
    fn place(&self, key: &str) -> Option<Place> {
        let (book, at, len) = self.here.clone()?;
        Some(Place { book, at, len, key: key.to_owned() })
    }

    /// A message typed in the Terminal, with the pictures pasted into it:
    /// their marks before its words go, as they are seen.
    fn typed(&self, id: String, words: &str, content: Option<&J>, paths: &[J], key: &str) -> J {
        let mut user = J::obj().with("id", id).with("kind", "user").with("text", words).with("files", J::Arr(Vec::new())).with("state", "sent").with("by", "Terminal");
        if pictures::send(&mut user, content, paths, self.place(key)) {
            user.set("text", unmarked(words));
            return user;
        }
        // One dropped on it is typed as its long path.
        let (left, files) = crate::uploads::named(words);
        if !files.is_empty() {
            let file = |path: &std::path::PathBuf| {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                let bytes = std::fs::metadata(path).map_or(0, |meta| meta.len());
                J::obj().with("name", name).with("type", "application/octet-stream").with("bytes", bytes).with("path", path.display().to_string())
            };
            user.set("files", J::Arr(files.iter().map(file).collect()));
            user.set("text", left);
        }
        user
    }

    fn set(&mut self, item: J) {
        self.events.push(Event::Set(item.with(WROTE, self.last)));
    }

    /// A line the person ran with `!` in Claude Code, as it writes it down
    /// (0.29): `<bash-input>`, then what it printed. A step of the
    /// person's; a line sent from the chat becomes that step.
    fn bash(&mut self, words: &str, uuid: &str, when: f64) {
        if let Some(line) = tag(words, "bash-input") {
            let line = line.trim().to_owned();
            let ours = self.claim(&format!("!{line}"), uuid, false).or_else(|| self.named(uuid, false));
            let id = ours.and_then(|ours| ours.str("id").map(str::to_owned)).unwrap_or_else(|| format!("b-{uuid}"));
            self.made.insert(id.clone(), self.now);
            let item = J::obj().with("id", id.as_str()).with("kind", "step").with("verb", "run").with("title", "Running").with("what", line.as_str()).with("state", "doing").with("by", "you").with("began", when);
            self.set(item);
            self.bash = Some((id, line, when));
            return;
        }
        let Some((id, line, began)) = self.bash.take() else { return };
        let out = tag(words, "bash-stdout").unwrap_or_default().trim_end();
        let err = tag(words, "bash-stderr").unwrap_or_default().trim_end();
        let shown = [out, err].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        let item = J::obj()
            .with("id", id)
            .with("kind", "step")
            .with("verb", "run")
            .with("title", "You ran")
            .with("what", line)
            .with("state", "done")
            .with("by", "you")
            .with("began", began)
            .with("out", shown)
            .with("ms", (when - began).max(0.0));
        self.set(item);
    }

    /// The plan Claude asks to start on now, as words it says: the same item
    /// as the transcript has of it, written down as it asked or once it was
    /// answered, and another each time it asks.
    pub fn planned(&self, plan: &str) -> J {
        let written = |(_, name, input): &&(String, String, J)| name == "ExitPlanMode" && input.str("plan").is_some_and(|asked| asked.trim() == plan.trim());
        self.plan_of(plan, self.asked.iter().filter(written).count())
    }

    /// The text of a plan it asks to start on, of which it wrote down `open`
    /// that wait for their answer.
    fn plan_of(&self, plan: &str, open: usize) -> J {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        plan.trim().hash(&mut hash);
        let same = format!("planned-{:016x}", hash.finish());
        let before = self.plans.iter().filter(|id| id.starts_with(&same)).count().saturating_sub(open);
        let item = super::plan_text(&format!("{same}-{before}"), plan.trim());
        match self.turn_id() {
            Some(turn) => item.with("turn", turn),
            None => item,
        }
    }

    fn turn_id(&self) -> Option<String> {
        self.turn.as_ref().map(|t| t.id.clone())
    }

    fn begin(&mut self, id: String, when: f64) {
        self.tasked.turns();
        let turn = Turn { id, began: when, access: self.mode.as_deref().and_then(access_of) };
        let item = turn.item();
        self.set(match &self.cwd {
            Some(cwd) => item.with(HERE, cwd.as_str()),
            None => item,
        });
        self.turn = Some(turn);
        self.ended = None;
    }

    /// Claude Code is in `mode` from here on.
    pub fn enters(&mut self, mode: String) {
        self.mode = Some(mode);
        self.widened();
    }

    /// The turn that runs says the widest mode it had.
    fn widened(&mut self) {
        let access = self.mode.as_deref().and_then(access_of);
        if let Some(turn) = &mut self.turn
            && width(access.unwrap_or_default()) > width(turn.access.unwrap_or_default())
        {
            turn.access = access;
            let item = turn.item();
            self.set(item);
        }
    }

    /// The turn ends: what is open in it ends with it in the chat, but for
    /// work in the background.
    fn end(&mut self, how: &'static str, when: f64, ms: Option<f64>) {
        if self.turn.is_some() {
            self.flow_over(how == "stopped");
            self.ahead.clear();
        }
        let Some(turn) = self.turn.take() else { return };
        let ms = ms.unwrap_or(when - turn.began).max(0.0);
        self.set(turn.item().with("end", how).with("ms", ms));
        self.steps.retain(|_, open| open.behind);
        self.asked.clear();
        self.ended = Some((String::new(), turn.id));
    }

    fn user(&mut self, record: &J, when: f64) {
        let message = record.get("message").cloned().unwrap_or_default();
        let results: Vec<J> = message.arr("content").iter().filter(|b| b.str("type") == Some("tool_result")).cloned().collect();
        if !results.is_empty() {
            for block in results {
                self.result(&block, record, when);
            }
            return;
        }
        let words = unpaste(&words_of(message.get("content")));
        let words = command(&words).unwrap_or(words);
        if words.starts_with("[Request interrupted by user") {
            self.end("stopped", when, None);
            return;
        }
        let uuid = record.str("uuid").unwrap_or_default().to_owned();
        let origin = record.get("origin").cloned().unwrap_or_default();
        if origin.str("kind") == Some("task-notification") || words.starts_with("<task-notification>") {
            self.next(record);
            let why = self.news(&words);
            self.notice(&words, when);
            self.goes_on(&uuid, &why, when);
            return;
        }
        if origin.str("kind") == Some("peer") {
            self.next(record);
            let who = self.writer(&origin);
            let why = match &who {
                Some(who) => format!("“{who}” sent a message."),
                None if origin.str("senderTaskId").is_some() => "A sub-agent sent a message.".into(),
                None => "Another agent sent a message.".into(),
            };
            self.goes_on(&uuid, &why, when);
            self.wrote(&uuid, &origin, who, when);
            return;
        }
        if origin.str("kind") == Some("auto-continuation") {
            self.next(record);
            self.goes_on(&uuid, "The usage limit was over, so it went on by itself.", when);
            return;
        }
        // A hook of the person's held its answer back.
        if record.flag("isMeta") && words.starts_with("Stop hook feedback:") {
            self.next(record);
            self.goes_on(&uuid, "A hook asked it to go on.", when);
            return;
        }
        if words.starts_with("<bash-") {
            self.next(record);
            self.bash(&words, &uuid, when);
            return;
        }
        let typed = origin.str("kind") == Some("human") || matches!(record.str("promptSource"), Some("typed" | "queued"));
        let own = if typed { tagged(&words) } else { words.starts_with('<') };
        if record.flag("isMeta") || record.flag("isCompactSummary") || words.trim().is_empty() || own {
            return;
        }
        // Typed at a prompt at rest, where nothing waits: what still does
        // here waited in a process that ended.
        match record.str("promptSource") {
            Some("typed") => self.unread(self.shared.unwrap_or(f64::INFINITY)),
            Some("queued") if self.begins > 0 => self.begins -= 1,
            Some("queued") => {
                if let Some(queued) = self.found(&words)
                    && !queued.ours
                    && let Some(id) = queued.item.str("id")
                {
                    self.events.push(Event::Gone(vec![id.to_owned()]));
                }
            }
            _ => {}
        }
        self.next(record);
        // A turn still open ended unseen.
        if !self.goes_along() {
            self.end("unknown", when, None);
        }
        // A client's: its item is the client's own, or was as it was read
        // before.
        let ours = self.claim(&words, &uuid, false);
        self.typed_away(|_| true);
        let again = ours.is_none();
        match ours.or_else(|| self.named(&uuid, false)) {
            Some(item) => {
                let id = item.str("id").unwrap_or_default().to_owned();
                if again {
                    self.set(item);
                }
                self.events.push(Event::Begins { id, again });
            }
            None => {
                let mut user = self.typed(format!("u-{uuid}"), &words, message.get("content"), &[], &uuid);
                if record.str("promptSource") == Some("queued") {
                    user.set(WAITED, true);
                }
                self.set(user);
            }
        }
        self.begin(format!("t-{uuid}"), when);
        self.with_more = self.begins > 0;
    }

    /// Messages that waited together go together, as one turn: the one that
    /// the message before this one began goes, as nothing came in it.
    fn goes_along(&mut self) -> bool {
        if !std::mem::take(&mut self.with_more) {
            return false;
        }
        let turn = self.turn.take();
        self.events.extend(turn.map(|turn| Event::Gone(vec![turn.id])));
        true
    }

    fn assistant(&mut self, record: &J, when: f64) {
        let message = record.get("message").cloned().unwrap_or_default();
        if filler(&message) {
            return;
        }
        self.with_more = false;
        let uuid = record.str("uuid").unwrap_or_default().to_owned();
        let id = message.str("id").unwrap_or_default().to_owned();
        if let Some(model) = message.str("model").filter(|m| !m.starts_with('<')) {
            self.takes(model);
            self.requested = record.str("requestedModel").map(str::to_owned);
            self.effort = record.str("effort").map(str::to_owned).or(self.effort.take());
        }
        if let Some(used) = message.get("usage").map(super::claude::held).filter(|used| *used > 0.0) {
            self.used = Some(used);
        }
        // The turn it belongs to: the one that runs, the one its message
        // ended, else one Claude began by itself.
        let turn = match (&self.turn, &self.ended) {
            (Some(turn), _) => turn.id.clone(),
            (None, Some((message, turn))) if *message == id && !id.is_empty() => turn.clone(),
            _ => {
                self.begin(format!("t-{uuid}"), when);
                format!("t-{uuid}")
            }
        };
        let blocks = message.arr("content").to_vec();
        if record.flag("isApiErrorMessage") {
            let text = blocks.iter().filter_map(|b| b.str("text")).collect::<Vec<_>>().join("\n");
            self.set(J::obj().with("id", format!("r-{uuid}")).with("kind", "note").with("tone", "bad").with("text", text).with("turn", turn.as_str()));
            self.end("failed", when, None);
            return;
        }
        for (k, block) in blocks.iter().enumerate() {
            match block.str("type") {
                Some(kind @ ("text" | "thinking")) => {
                    let words = block.str("text").or_else(|| block.str("thinking")).unwrap_or_default();
                    let (row, thought) = (format!("r-{uuid}.{k}"), kind == "thinking");
                    let (id, words) = self.written_as(&row, thought, words).unwrap_or_else(|| (row, words.to_owned()));
                    if !words.trim().is_empty() {
                        self.set(J::obj().with("id", id).with("kind", super::claude::said_as(kind, block)).with("text", words).with("turn", turn.as_str()));
                    }
                }
                Some("tool_use") => self.tool_use(block, &turn, when),
                _ => {}
            }
        }
        let tools = blocks.iter().any(|b| b.str("type") == Some("tool_use"));
        let said = blocks.iter().any(|b| b.str("type") == Some("text"));
        if message.str("stop_reason") == Some("end_turn") && said && !tools && self.turn.as_ref().is_some_and(|t| t.id == turn) {
            self.end("done", when, None);
            self.ended = Some((id, turn));
        }
    }

    fn tool_use(&mut self, block: &J, turn: &str, when: f64) {
        let id = block.str("id").unwrap_or_default().to_owned();
        let name = block.str("name").unwrap_or_default().to_owned();
        let input = block.get("input").cloned().unwrap_or_default();
        self.asked.push((id.clone(), name.clone(), input.clone()));
        match name.as_str() {
            // Asked of the person: a card, not a step.
            "AskUserQuestion" => return,
            "ExitPlanMode" => {
                if let Some(plan) = input.str("plan").filter(|plan| !plan.trim().is_empty()) {
                    let item = self.plan_of(plan, 0);
                    self.plans.extend(item.str("id").map(str::to_owned));
                    self.set(item);
                }
                return;
            }
            "TodoWrite" => {
                self.tasked.written(&input);
                self.set(self.tasked.plan(turn));
                return;
            }
            _ if tools::Tasks::keeps(&name) => {
                self.listed.insert(id, (name, input));
                return;
            }
            _ => {}
        }
        let mut item = tools::begun(&id, &name, &input, &self.folder).with("turn", turn);
        if let Some(task) = tools::task_asked(&name, &input) {
            let step = self.steps.values().find(|open| open.behind && open.task == task).or_else(|| self.rested.get(task).map(|(_, open)| open));
            item.set("what", step.map(|open| tools::called(&open.item)).unwrap_or_default());
        }
        self.set(item.clone());
        self.steps.insert(id, Open { item, name, input, began: when, behind: false, output: None, task: String::new(), until: None, waits: None });
    }

    fn result(&mut self, block: &J, record: &J, when: f64) {
        let id = block.str("tool_use_id").unwrap_or_default().to_owned();
        self.asked.retain(|(asked, _, _)| *asked != id);
        let told = record.get("toolUseResult").cloned().unwrap_or_default();
        // Words given with a no are what the person said next.
        let said = told.as_str().map(|told| told.strip_prefix("Error: ").unwrap_or(told)).filter(|told| told.starts_with(REFUSED));
        let words = said.and_then(|said| Some(said.split_once(INSTEAD)?.1.trim())).filter(|words| !words.is_empty());
        let words = words.map(|words| J::obj().with("id", format!("{id}-words")).with("kind", "user").with("text", words).with("files", J::Arr(Vec::new())).with("state", "sent"));
        let in_turn = |item: J| match self.turn.as_ref() {
            Some(turn) => item.with("turn", turn.id.as_str()),
            None => item,
        };
        let words = words.map(in_turn);
        if let Some((name, input)) = self.listed.remove(&id) {
            if self.tasked.came(&name, &input, &told)
                && let Some(turn) = self.turn_id().or_else(|| Some(self.ended.as_ref()?.1.clone()))
            {
                self.set(self.tasked.plan(&turn));
            }
            return;
        }
        let Some(open) = self.steps.remove(&id) else {
            let card = J::obj().with("id", format!("asked-{id}")).with("kind", "ask");
            let card = answered_card(card, &told).map(in_turn);
            self.events.extend(card.or(words).map(Event::Set));
            return;
        };
        let result = if matches!(told, J::Obj(_)) { told.clone() } else { J::obj() };
        // It goes on in the background: a sub-agent, a command, a monitor.
        if let Some(task) = tools::goes_on(&open.name, &result) {
            let item = tools::on(open.item, &open.name, open.began);
            self.set(item.clone());
            let output = result.str("backgroundOutputPath").map(str::to_owned);
            let until = result.num("timeoutMs").filter(|_| open.name == "Monitor" && !result.flag("persistent")).map(|ms| when + ms);
            if item.str("verb") == Some("agent") && !task.is_empty() {
                self.begun.entry(task.clone()).or_insert_with(|| tools::called(&item));
            }
            // One that works again had ended, heard or not.
            if let Some(before) = self.of_task(&task) {
                self.over(&before, "done", "", when);
            }
            self.rested.remove(&task);
            self.steps.insert(id, Open { item, behind: true, output, task, until, ..open });
            return;
        }
        // Claude is told of no end of what it stopped itself.
        if matches!(open.name.as_str(), "TaskStop" | "KillShell")
            && !block.flag("is_error")
            && let Some(task) = tools::task_asked(&open.name, &open.input)
            && let Some(step) = self.of_task(task)
        {
            self.over(&step, "stopped", "", when);
        }
        let how = match record.str("toolCallEnded") {
            Some("stopped_during_run") => Some("stopped"),
            _ => (record.str("toolDenialKind").is_some() || told.as_str() == Some("User rejected tool use")).then_some("refused"),
        };
        if matches!(open.name.as_str(), "Agent" | "Task")
            && let Some(task) = result.str("agentId")
        {
            self.begun.entry(task.to_owned()).or_insert_with(|| tools::called(&open.item));
        }
        let item = open.item.with("ms", (when - open.began).max(0.0));
        let mut item = step_end(item, &open.name, &open.input, block, &result, how, &self.folder, None);
        pictures::give(&mut item, block.get("content"), self.place(&id));
        if self.lean {
            if item.remove("out").is_some_and(|out| out != J::from("")) {
                item.set(PART, true);
            }
            item.remove("diff");
        }
        self.set(item.with(ENDED, when));
        self.events.extend(words.map(Event::Set));
    }

    /// Claude goes on by itself where no turn runs, for `why`: that is said
    /// where a message of the person would stand.
    fn goes_on(&mut self, uuid: &str, why: &str, when: f64) {
        if self.turn.is_none() {
            self.set(J::obj().with("id", format!("w-{uuid}")).with("kind", "note").with("tone", "plain").with("text", why).with("of", "why"));
            self.begin(format!("t-{uuid}"), when);
        }
    }

    /// What a notice of Claude's says of which work, before it is taken in.
    fn news(&self, words: &str) -> String {
        let step = self.noticed(words).and_then(|id| self.steps.get(&id));
        let name = step.map(|open| tools::called(&open.item)).filter(|name| !name.is_empty());
        let name = name.or_else(|| tag(words, "summary").and_then(quoted).and_then(tools::line));
        let Some(name) = name else { return "Work in the background ended.".into() };
        match (tag(words, "status"), tag(words, "event")) {
            (Some("failed"), _) => format!("“{name}” failed."),
            (Some("completed"), _) if tag(words, "summary").is_some_and(tools::waits) => format!("“{name}” waits for its own work in the background."),
            (Some("killed" | "stopped"), _) => format!("“{name}” was stopped."),
            (None, Some(event)) if !event.trim_start().starts_with("[Monitor expired") => format!("News of “{name}”."),
            _ => format!("“{name}” ended."),
        }
    }

    /// Who wrote to Claude: a sub-agent of its own goes by its work, another
    /// session by its name. The name of a sub-agent is its kind, which says
    /// nothing of the one whose work is not known.
    fn writer(&self, origin: &J) -> Option<String> {
        match origin.str("senderTaskId") {
            Some(task) => self.begun.get(task).cloned(),
            None => origin.str("name").and_then(tools::line),
        }
    }

    /// What another agent wrote to Claude: a step, and the words in it.
    fn wrote(&mut self, uuid: &str, origin: &J, who: Option<String>, when: f64) {
        let title = if origin.str("senderTaskId").is_some() { "Message from a sub-agent" } else { "Message from another agent" };
        let id = format!("p-{uuid}");
        let mut item = J::obj().with("id", id.as_str()).with("kind", "step").with("verb", "tool").with("title", title).with("what", who.unwrap_or_default()).with("state", "done").with(TAME, true);
        let mut words = J::obj().with("id", format!("{id}.0")).with("kind", "text").with("in", id.as_str());
        if let Some(turn) = self.turn_id() {
            item.set("turn", turn.as_str());
            words.set("turn", turn);
        }
        self.set(item.with(ENDED, when));
        if let Some(body) = origin.str("body").map(str::trim).filter(|body| !body.is_empty() && !self.lean) {
            self.set(words.with("text", body));
        }
    }

    /// The step whose work in the background Claude calls `task`.
    fn of_task(&self, task: &str) -> Option<String> {
        self.steps.iter().find(|(_, open)| open.behind && !task.is_empty() && open.task == task).map(|(id, _)| id.clone())
    }

    /// The step a notice of Claude's names, where that is known.
    fn step_of<'a>(&self, words: &'a str) -> Option<&'a str> {
        tag(words, "tool-use-id").filter(|id| self.made.contains_key(*id))
    }

    /// The step a notice is of, as long as that goes on. One that names a step
    /// which has ended says nothing of what the same sub-agent was asked since.
    fn noticed(&self, words: &str) -> Option<String> {
        match self.step_of(words) {
            Some(id) => self.steps.get(id).filter(|open| open.behind).map(|_| id.to_owned()),
            None => self.of_task(tag(words, "task-id").unwrap_or_default()),
        }
    }

    /// Claude's notice of work in the background: that it ended, or that a
    /// sub-agent works again. It is told as it comes, while Claude works too,
    /// and once more as Claude reads it.
    fn notice(&mut self, words: &str, when: f64) {
        // A monitor says each thing it saw, and at last that its time is over.
        let timed: Vec<String> = self.steps.iter().filter(|(_, open)| open.until.is_some_and(|until| when >= until - 1000.0)).map(|(id, _)| id.clone()).collect();
        for id in timed {
            self.over(&id, "done", "", when);
        }
        let task = tag(words, "task-id").unwrap_or_default();
        let how = match tag(words, "status") {
            Some("completed") => "done",
            Some("failed") => "failed",
            Some("killed" | "stopped") => "stopped",
            Some(_) => return,
            // Another sub-agent wrote to it.
            None => {
                if tag(words, "event").is_none() {
                    self.works_again(task, Some(when));
                }
                return;
            }
        };
        // One that waited for its own work went on after it, seen or not. The
        // notice that it waits is heard twice.
        let waits = tag(words, "summary").is_some_and(tools::waits);
        let another = |open: &Open| !waits || !self.lean && tag(words, "result").map(str::trim) != open.item.str("out");
        let went_on = self.rested.get(task).is_some_and(|(id, open)| open.waits.is_some() && self.step_of(words).is_none_or(|step| step == id) && another(open));
        if let Some(step) = self.noticed(words).or_else(|| if went_on { self.works_again(task, None) } else { None }) {
            self.over(&step, how, words, when);
        }
    }

    /// A sub-agent that had ended works again, since `began`, or goes on with
    /// what it did: its step, where there is one.
    pub fn works_again(&mut self, task: &str, began: Option<f64>) -> Option<String> {
        let (id, open) = self.rested.remove(task)?;
        let began = began.unwrap_or(open.began);
        let mut item = open.item.with("state", "doing").with("title", "Asking a sub-agent").with("background", true).with("began", began.round());
        item.remove("ms");
        item.remove("why");
        self.set(item.clone());
        self.steps.insert(id.clone(), Open { item, began, waits: None, ..open });
        Some(id)
    }

    /// The sub-agents at work, and those that may go on.
    pub fn subagents(&self) -> Vec<Subagent> {
        let at_work = self.steps.iter().filter(|(_, open)| open.item.str("verb") == Some("agent"));
        let at_work = at_work.map(|(step, open)| Subagent { step: step.clone(), task: open.task.clone(), ended: None });
        let waits = self.rested.iter().filter(|(_, (_, open))| open.waits.is_some());
        at_work.chain(waits.map(|(task, (step, open))| Subagent { step: step.clone(), task: task.clone(), ended: open.waits })).collect()
    }

    /// The work of step `id` in the background ended, as `how`: what Claude's
    /// notice says of it is `words`.
    fn over(&mut self, id: &str, how: &'static str, words: &str, when: f64) {
        let Some(open) = self.steps.remove(id) else { return };
        let mut item = open.item.clone().with("state", how).with("ms", (when - open.began).max(0.0));
        item.set("title", tools::done(&item, &open.name, &open.input, &self.folder));
        if !self.lean {
            match open.name.as_str() {
                "Agent" | "Task" | "SendMessage" | "Skill" => {
                    if let Some(report) = tag(words, "result").map(str::trim).filter(|r| !r.is_empty()) {
                        item.set("out", report);
                    }
                }
                "Bash" => {
                    if let Some((out, cut, exit)) = tag(words, "output-file").or(open.output.as_deref()).and_then(output_of) {
                        item.set("out", out);
                        if cut > 0 {
                            item.set("cut", cut as f64);
                        }
                        if let Some(exit) = exit {
                            item.set("exit", exit);
                        }
                    }
                }
                _ => {}
            }
        }
        let summary = tag(words, "summary").filter(|_| item.str("verb") == Some("agent"));
        if let Some(why) = summary.and_then(|summary| tools::why_ended(how, summary)) {
            item.set("why", why);
        }
        // Its file may be gone, or not say it.
        if open.name == "Bash"
            && item.get("exit").is_none()
            && let Some(exit) = tag(words, "summary").and_then(super::claude::exit_said)
        {
            item.set("exit", exit);
        }
        self.set(item.clone().with(ENDED, when));
        if item.str("verb") == Some("agent") && !open.task.is_empty() {
            let waits = summary.is_some_and(tools::waits).then_some(when);
            self.rested.insert(open.task.clone(), (id.to_owned(), Open { item, waits, ..open }));
        }
    }

    /// What went on in the background as the process that ran it ended ended
    /// with that: all that began before `began`, and the work of its own that
    /// a sub-agent waited for then.
    pub fn outlived(&mut self, began: f64) {
        let gone: Vec<(String, f64)> = self.steps.iter().filter(|(_, open)| open.behind && open.began < began).map(|(id, open)| (id.clone(), open.began)).collect();
        for (id, since) in gone {
            // When, nobody knows: no sooner than it began.
            self.over(&id, "stopped", "", self.last.min(began).max(since));
        }
        let mut waited = Vec::new();
        for (_, open) in self.rested.values_mut() {
            if let Some(when) = open.waits.take_if(|when| *when < began) {
                open.item.remove("why");
                waited.push(open.item.clone().with(ENDED, when));
            }
        }
        waited.into_iter().for_each(|item| self.set(item));
    }

    fn system(&mut self, record: &J, when: f64) {
        match record.str("subtype") {
            Some("turn_duration") => {
                let ms = record.num("durationMs");
                self.end("done", when, ms);
            }
            Some("compact_boundary") => {
                let uuid = record.str("uuid").unwrap_or_default();
                let mut note = J::obj().with("id", format!("r-{uuid}")).with("kind", "note").with("tone", "plain").with("text", "The conversation was compacted.").with("of", "compact");
                if let Some(told) = record.get("compactMetadata") {
                    if told.str("trigger") == Some("auto") {
                        self.room = told.num("preTokens").filter(|full| *full > 0.0);
                    }
                    self.used = told.num("postTokens").or(self.used);
                    if let Some(from) = told.num("preTokens").filter(|n| *n > 0.) {
                        note.set("before", from);
                    }
                    if let Some(to) = told.num("postTokens").filter(|n| *n > 0.) {
                        note.set("after", to);
                    }
                }
                self.set(note);
            }
            // What it said the conversation stood at, as the person came back.
            Some("away_summary") => {
                let words = record.str("content").unwrap_or_default();
                let words = words.trim_end().trim_end_matches("(turn off recaps in /config)").trim();
                if !words.is_empty() {
                    let uuid = record.str("uuid").unwrap_or_default();
                    self.set(J::obj().with("id", format!("r-{uuid}")).with("kind", "note").with("tone", "plain").with("text", format!("Recap: {words}")).with("of", "recap"));
                }
            }
            // Claude Code's own words to the person, such as on a limit.
            Some("informational") => {
                let words = record.str("content").unwrap_or_default().trim();
                if !words.is_empty() {
                    let tone = match record.str("level") {
                        Some("warning") => "warn",
                        Some("error") => "bad",
                        _ => "plain",
                    };
                    let mut note = J::obj().with("id", format!("r-{}", record.str("uuid").unwrap_or_default())).with("kind", "note").with("tone", tone).with("text", words);
                    if let Some(turn) = self.turn_id() {
                        note.set("turn", turn);
                    }
                    self.set(note);
                }
            }
            _ => {}
        }
    }

    /// Whether a message waits, as far as the transcript tells.
    pub fn waits(&self) -> bool {
        !self.queued.is_empty()
    }

    /// What was typed before `began` and waits still was never read, and says
    /// so: the process that it waited in has ended.
    pub fn unread(&mut self, began: f64) {
        let (left, queued) = std::mem::take(&mut self.queued).into_iter().partition(|queued: &Queued| queued.when < began);
        self.queued = queued;
        for queued in left {
            self.set(queued.item.clone().with("state", "failed").with("why", UNREAD));
            self.lost.push(queued);
        }
    }

    /// What was told as never read, and is read now: the conversation was open
    /// in two Terminals, and it waited in the other. It is told as sent again.
    fn found(&mut self, words: &str) -> Option<Queued> {
        let at = self.lost.iter().position(|lost| lost.words == words)?;
        let queued = self.lost.remove(at);
        self.set(queued.item.clone());
        Some(queued)
    }

    fn queue(&mut self, record: &J, when: f64) {
        let words = unpaste(record.str("content").unwrap_or_default());
        match record.str("operation") {
            Some("enqueue") if words.starts_with("<task-notification>") => self.notice(&words, when),
            Some("enqueue") if !tagged(&words) && !words.trim().is_empty() => {
                let name = format!("q-{}-{}", when as u64, self.queued.len());
                if let Some(item) = self.claim(&words, &name, true) {
                    self.events.extend(item.str("id").map(|id| Event::Waits(id.to_owned(), true)));
                    self.queued.push(Queued { words, item, ours: true, when });
                    return;
                }
                // Read again, a client's is the client's still.
                if let Some(item) = self.named(&name, false) {
                    self.set(item.clone().with("unread", true));
                    self.queued.push(Queued { words, item, ours: true, when });
                    return;
                }
                let mut user = self.typed(name, &words, None, &[], "");
                if let Some(turn) = self.turn_id() {
                    user.set("turn", turn);
                }
                self.set(user.clone().with("unread", true));
                self.queued.push(Queued { words, item: user, ours: false, when });
            }
            // It begins the next turn as a message of its own.
            Some("dequeue") if !self.queued.is_empty() => {
                let queued = self.queued.remove(0);
                self.begins += 1;
                if let Some(id) = queued.item.str("id").map(str::to_owned) {
                    self.events.push(if queued.ours { Event::Waits(id, false) } else { Event::Gone(vec![id]) });
                }
            }
            // Up in the Terminal takes all that waits back into its prompt:
            // what is sent from there is another message.
            Some("popAll") => {
                let back: Vec<String> = std::mem::take(&mut self.queued).iter().filter_map(|queued| queued.item.str("id")).map(str::to_owned).collect();
                self.ours.retain(|ours| !back.iter().any(|id| ours.item.str("id") == Some(id)));
                self.events.push(Event::Gone(back));
            }
            // Taken into the turn that runs.
            Some("remove") => {
                let at = self.queued.iter().position(|queued| queued.words == words);
                if let Some(mut queued) = at.map(|at| self.queued.remove(at)).or_else(|| self.found(&words)) {
                    let waited = self.ours.len();
                    self.ours.retain(|ours| !queued.ours || ours.item.str("id") != queued.item.str("id"));
                    let again = queued.ours && self.ours.len() == waited;
                    // Read again: in the turn it was taken into.
                    if again && let Some(turn) = self.turn_id() {
                        queued.item.set("turn", turn);
                    }
                    match queued.item.str("id").filter(|_| queued.ours && !again) {
                        Some(id) => self.events.push(Event::Waits(id.to_owned(), false)),
                        None => self.set(queued.item.clone()),
                    }
                    self.absorbed.push(queued);
                }
            }
            _ => {}
        }
    }

    fn attachment(&mut self, record: &J) {
        let attachment = record.get("attachment").cloned().unwrap_or_default();
        if attachment.str("type") == Some("plan_mode") && !attachment.flag("isSubAgent") {
            self.plan = attachment.str("planFilePath").map(std::path::PathBuf::from);
            return;
        }
        // What still went on as the conversation was compacted.
        if attachment.str("type") == Some("task_status") {
            let how = match attachment.str("status") {
                Some("completed") => "done",
                Some("failed") => "failed",
                Some("killed" | "stopped") => "stopped",
                _ => return,
            };
            if let Some(step) = attachment.str("taskId").and_then(|task| self.of_task(task)) {
                self.over(&step, how, "", self.last);
            }
            return;
        }
        // A notice was told as it came, but for one of a Claude Code that
        // writes down only what it reads.
        let words = words_of(attachment.get("prompt"));
        if words.starts_with("<task-notification>") && tag(&words, "status").is_some() {
            return self.notice(&words, self.last);
        }
        if attachment.str("type") != Some("queued_command") {
            return;
        }
        let words = unpaste(&words);
        let uuid = attachment.str("source_uuid").or_else(|| record.str("uuid")).unwrap_or_default();
        let origin = attachment.get("origin").cloned().unwrap_or_default();
        match origin.str("kind") {
            Some("peer") => {
                let who = self.writer(&origin);
                return self.wrote(uuid, &origin, who, self.last);
            }
            Some(kind) if kind != "human" => return,
            _ if tagged(&words) => return,
            _ => {}
        }
        let (prompt, paths) = (attachment.get("prompt"), attachment.arr("inlinedImagePaths"));
        if let Some(at) = self.absorbed.iter().position(|absorbed| absorbed.words == words) {
            let Queued { mut item, ours, .. } = self.absorbed.remove(at);
            // Told when it was typed, but for its pictures, which come here.
            if !ours && pictures::send(&mut item, prompt, paths, self.place(uuid)) {
                item.set("text", unmarked(&words));
                self.set(item.clone());
            }
            self.names.insert(uuid.to_owned(), item);
            return;
        }
        // Taken in, never told queued.
        if self.claim(&words, uuid, false).is_some() {
            return;
        }
        // Told as it was queued, which a copy of the conversation does not
        // say.
        if let Some(item) = self.named(uuid, true) {
            self.set(item);
            return;
        }
        let mut user = self.typed(format!("u-{uuid}"), &words, prompt, paths, uuid);
        if let Some(turn) = self.turn_id() {
            user.set("turn", turn);
        }
        self.set(user);
    }
}

/// What a reader tells of many lines, brought together: each item once, as
/// it ended up, in the order they began.
#[derive(Debug, Default)]
pub struct Ended {
    items: Vec<J>,
    at: HashMap<String, usize>,
}

impl Ended {
    pub fn take(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Set(item) => {
                    let id = item.str("id").unwrap_or_default().to_owned();
                    match self.at.get(&id) {
                        Some(&i) => self.items[i] = item,
                        None => {
                            self.at.insert(id, self.items.len());
                            self.items.push(item);
                        }
                    }
                }
                Event::Gone(ids) => ids.iter().filter_map(|id| self.at.remove(id)).for_each(|i| self.items[i] = J::Null),
                // After all that came before, and in no turn.
                Event::Begins { id, .. } => {
                    let last = self.items.len();
                    if let Some(i) = self.at.get_mut(&id) {
                        let mut item = std::mem::take(&mut self.items[std::mem::replace(i, last)]);
                        item.remove("turn");
                        self.items.push(item);
                    }
                }
                _ => {}
            }
        }
    }

    pub fn items(self) -> Vec<J> {
        self.items.into_iter().filter(|item| *item != J::Null).collect()
    }
}

/// The items of a whole transcript, in order, each as it ended up: what a
/// read of it once shows.
pub fn items(reader: &mut Transcript, book: Option<&Book>, lines: impl Iterator<Item = Vec<u8>>) -> Vec<J> {
    let mut ended = Ended::default();
    let mut start = 0;
    for line in lines {
        reader.here = book.map(|book| (book.clone(), start, line.len()));
        reader.line(&line);
        start += line.len() as u64 + 1;
        ended.take(reader.take());
    }
    // Whoever reads it whole goes on with it in a process of its own.
    reader.unread(f64::INFINITY);
    reader.outlived(f64::INFINITY);
    reader.finish("unknown");
    ended.take(reader.take());
    ended.items()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lines: &[&str]) -> Vec<J> {
        let mut reader = Transcript::new("/tmp/orbit");
        items(&mut reader, None, lines.iter().map(|l| l.as_bytes().to_vec()))
    }

    #[test]
    fn requests_listings_and_snapshots_are_passed_over_unparsed() {
        assert!(!Transcript::wanted(br#"{"type":"api-request-blob","sessionId":"x","blob":"..."}"#));
        assert!(!Transcript::wanted(br#"{"parentUuid":null,"isSidechain":false,"attachment":{"type":"skill_listing","x":1}}"#));
        assert!(Transcript::wanted(br#"{"parentUuid":null,"isSidechain":false,"attachment":{"type":"queued_command","prompt":"a"}}"#));
        assert!(Transcript::wanted(br#"{"type":"queue-operation","operation":"enqueue"}"#));
        assert!(Transcript::wanted(br#"{"parentUuid":"a","isSidechain":false,"promptId":"p","type":"user"}"#));
        assert!(!Transcript::wanted(br#"{"parentUuid":"a","isSidechain":true,"type":"user"}"#));
    }

    #[test]
    fn questions_and_what_was_answered_are_a_card_that_is_over() {
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.853Z","message":{"role":"user","content":"Ask me"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:13.265Z","message":{"id":"m1","content":[{"type":"tool_use","id":"toolu_1","name":"AskUserQuestion","input":{"questions":[]}}],"stop_reason":"tool_use"}}"#,
            r#"{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:21.298Z","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"Answered."}]},"toolUseResult":{"questions":[{"question":"Which database?","header":"Database","multiSelect":false,"options":[{"label":"SQLite","description":"One file."},{"label":"PostgreSQL"}]},{"question":"Which checks?","header":"Checks","multiSelect":true,"options":[{"label":"Tests, all"},{"label":"Clippy"},{"label":"Format"}]},{"question":"Where to?","header":"Out","multiSelect":false,"options":[{"label":"GitHub"},{"label":"Nowhere"}]},{"question":"When?","header":"When","multiSelect":false,"options":[{"label":"Now"},{"label":"Later"}]}],"answers":{"Which database?":"PostgreSQL","Which checks?":"Tests, all, Format, and lint, too","Where to?":"GitHub, my own"},"annotations":{}}}"#,
            r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-16T23:13:22.216Z","message":{"id":"m2","content":[{"type":"text","text":"Thanks."}],"stop_reason":"end_turn"}}"#,
        ]);
        let card = items.iter().find(|i| i.str("kind") == Some("ask")).expect("a card");
        assert_eq!((card.str("id"), card.str("state"), card.str("of"), card.str("title"), card.str("turn")), (Some("asked-toolu_1"), Some("answered"), Some("choose"), Some("Which database?"), Some("t-u1")));
        assert_eq!(card.get("answer").unwrap().text(), r#"{"answers":{"q1":["choice-2"],"q2":["choice-1","choice-3","and lint, too"],"q3":["GitHub, my own"],"q4":[]}}"#);
        let at = |kind: &str| items.iter().position(|i| i.str("kind") == Some(kind)).unwrap();
        assert!(at("ask") < at("text"));
    }

    /// What the reader told since, one line each: an item with its words, `~`
    /// before those that are open still, `+` before words added.
    fn came_of(reader: &mut Transcript) -> Vec<String> {
        let line = |event| match event {
            Event::Set(item) if item.str("kind") == Some("turn") => format!("turn {}", item.str("end").unwrap_or("begins")),
            Event::Set(item) => {
                let words = item.str("text").or_else(|| item.str("what")).unwrap_or_default();
                format!("{}{} {} {words}", if item.flag("open") { "~" } else { "" }, item.str("kind").unwrap_or_default(), item.str("id").unwrap_or_default())
            }
            Event::Grow { id, text, .. } => format!("+{id} {text}"),
            Event::Gone(ids) => format!("gone {}", ids.join(" ")),
            Event::Begins { id, .. } => format!("begins {id}"),
            other => format!("{other:?}"),
        };
        reader.take().into_iter().map(line).collect()
    }

    fn person(uuid: &str, words: &str) -> String {
        format!(r#"{{"type":"user","uuid":"{uuid}","timestamp":"2026-12-26T19:00:00.000Z","promptSource":"typed","message":{{"role":"user","content":"{words}"}}}}"#)
    }

    fn claude(uuid: &str, block: &str, stop: &str) -> String {
        format!(r#"{{"type":"assistant","uuid":"{uuid}","timestamp":"2026-12-26T19:00:05.000Z","message":{{"id":"m","content":[{block}],"stop_reason":{stop}}}}}"#)
    }

    const LOOKS: &str = r#"{"type":"text","text":"I look at it."}"#;

    fn flows(reader: &mut Transcript, at: &str, pieces: &str) {
        reader.flows(at, J::parse(pieces).unwrap().as_arr());
    }

    /// Its words come as they are written, and are the same item once the
    /// transcript has them.
    #[test]
    fn what_claude_writes_is_told_as_it_comes_and_once() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.line(person("u1", "Go").as_bytes());
        assert_eq!(came_of(&mut reader), ["user u-u1 Go", "turn begins"]);
        flows(&mut reader, "t.0", r#"[[0,"Hm.","thought"],[1,"I look"]]"#);
        flows(&mut reader, "t.0", r#"[[1," at it."]]"#);
        flows(&mut reader, "t.0", r#"[[2,{"id":"toolu_1","name":"Edit","input":{}}]]"#);
        flows(&mut reader, "t.0", r#"[[2,{"id":"toolu_1","name":"Edit","input":{"file_path":"/tmp/orbit/a.rs"}}],[]]"#);
        assert_eq!(came_of(&mut reader), ["~thought w-t.0.0 Hm.", "~text w-t.0.1 I look", "+w-t.0.1  at it.", "step toolu_1 ", "step toolu_1 a.rs"]);
        // The thought is written down without its words.
        for row in [claude("a1", r#"{"type":"thinking","thinking":""}"#, "null"), claude("a2", LOOKS, "null"), claude("a3", r#"{"type":"tool_use","id":"toolu_1","name":"Edit","input":{"file_path":"/tmp/orbit/a.rs"}}"#, "\"tool_use\"")] {
            reader.line(row.as_bytes());
        }
        assert_eq!(came_of(&mut reader), ["thought w-t.0.0 Hm.", "text w-t.0.1 I look at it.", "step toolu_1 a.rs"]);
        // Of the next request nothing of this one goes; what never came does.
        flows(&mut reader, "t.1", r#"[[0,"Now "],[1,{"id":"toolu_2","name":"Bash","input":{"command":"ls"}}]]"#);
        assert_eq!(came_of(&mut reader), ["~text w-t.1.0 Now ", "step toolu_2 ls"]);
        reader.line(claude("a4", r#"{"type":"text","text":"Done."}"#, "\"end_turn\"").as_bytes());
        assert_eq!(came_of(&mut reader), ["text r-a4.0 Done.", "gone toolu_2 w-t.1.0", "turn done"]);
        // Read anew, the same rows are the same items.
        let mut again = reader.anew("/tmp/orbit");
        for row in [person("u1", "Go"), claude("a2", LOOKS, "null")] {
            again.line(row.as_bytes());
        }
        assert_eq!(came_of(&mut again), ["user u-u1 Go", "turn begins", "text w-t.0.1 I look at it."]);
    }

    /// What it says between its steps may come as thinking: nothing tells it
    /// from a thought before it is written down, signed as words.
    #[test]
    fn words_to_the_person_sent_as_thinking_are_words() {
        let signed = |words: &str, signature: &str| format!(r#"{{"type":"thinking","thinking":"{words}","signature":"{signature}"}}"#);
        let (narration, thinking) = ("CAQSFgoRCBIYAjgBQgluYXJyYXRpb24SAQA=", "CAQSFQoQCBIYAjgBQgh0aGlua2luZxIBAA==");
        let mut reader = Transcript::new("/tmp/orbit");
        reader.line(person("u1", "Go").as_bytes());
        flows(&mut reader, "t.0", r#"[[0,"Hm.","thought"],[1,"Run the setup script","thought"]]"#);
        reader.line(claude("a1", &signed("Hm.", thinking), "null").as_bytes());
        reader.line(claude("a2", &signed("Run the setup script in your terminal.", narration), "null").as_bytes());
        // And one of a request that nobody saw as it was written.
        reader.line(claude("a3", &signed("Şimdi testleri çalıştırıyorum.", narration), "null").as_bytes());
        let all = came_of(&mut reader);
        assert_eq!(all[2..], ["~thought w-t.0.0 Hm.", "~thought w-t.0.1 Run the setup script", "thought w-t.0.0 Hm.", "text w-t.0.1 Run the setup script in your terminal.", "text r-a3.0 Şimdi testleri çalıştırıyorum."]);
    }

    /// The line may come behind the transcript, or begin in the middle.
    #[test]
    fn what_the_transcript_had_first_is_not_told_once_more() {
        let mut reader = Transcript::new("/tmp/orbit");
        // Its message was not read yet: it waits for that.
        flows(&mut reader, "t.0", r#"[[0,"I look"]]"#);
        assert_eq!(came_of(&mut reader), [""; 0]);
        reader.line(person("u1", "Go").as_bytes());
        reader.line(claude("a1", LOOKS, "null").as_bytes());
        reader.line(claude("a2", r#"{"type":"text","text":"Then I write."}"#, "null").as_bytes());
        flows(&mut reader, "t.0", r#"[[0," at it."],[1,"Then"]]"#);
        flows(&mut reader, "t.0", r#"[[1," I write."],[2,"Then"]]"#);
        assert_eq!(came_of(&mut reader), ["user u-u1 Go", "turn begins", "text r-a1.0 I look at it.", "text r-a2.0 Then I write."]);
        // As far as it goes on otherwise, it is another.
        flows(&mut reader, "t.0", r#"[[2," I rest."]]"#);
        assert_eq!(came_of(&mut reader), ["~text w-t.0.2 Then I rest."]);
    }

    /// What the person cut off stays as it stands in the Terminal; what is
    /// written anew, as the answer was lost on its way, takes its place.
    #[test]
    fn an_answer_cut_off_keeps_its_words_and_one_written_anew_does_not() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.line(person("u1", "Go").as_bytes());
        flows(&mut reader, "t.0", r#"[[0,"One "],[1,"two"]]"#);
        flows(&mut reader, "t.0", r#"[[0,"One and"]]"#);
        reader.line(br#"{"type":"user","uuid":"u2","timestamp":"2026-12-26T19:00:09.000Z","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user]"}]}}"#);
        let all = came_of(&mut reader);
        assert_eq!(all[2..], ["~text w-t.0.0 One ", "~text w-t.0.1 two", "gone w-t.0.0 w-t.0.1", "~text w-t.0.0 One and", "text w-t.0.0 One and", "turn stopped"]);
    }

    #[test]
    fn what_is_typed_is_told_before_the_transcript_has_it() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.typed_now("Go on");
        reader.typed_now("/compact");
        let first = came_of(&mut reader);
        let id = first[0].strip_prefix("user ").and_then(|rest| rest.strip_suffix(" Go on")).unwrap().to_owned();
        assert_eq!(first.len(), 1);
        reader.line(person("u1", "Go on").as_bytes());
        assert_eq!(came_of(&mut reader), [format!("begins {id}"), "turn begins".into()]);
        reader.line(claude("a1", r#"{"type":"text","text":"Done."}"#, "\"end_turn\"").as_bytes());
        // Kept back; and one that was written down in other words.
        reader.typed_now("Not this");
        reader.untyped("Not this");
        reader.typed_now("Or this");
        reader.line(person("u2", "Or that").as_bytes());
        let last = came_of(&mut reader);
        assert!(last[2].ends_with(" Not this") && last[3].starts_with("gone typed-"), "{last:#?}");
        assert!(last[4].ends_with(" Or this") && last[5].starts_with("gone typed-") && last[6..] == ["user u-u2 Or that", "turn begins"], "{last:#?}");
        // A client's own is told by the client.
        reader.expect("From the chat", Vec::new(), J::obj().with("id", "i1").with("kind", "user"));
        reader.typed_now("From the chat");
        assert!(came_of(&mut reader).is_empty());
    }

    /// A conversation that was left to the background goes on in another
    /// transcript, which begins with a copy of what was said since it was
    /// compacted last: read after the one it is of, it tells what is new.
    #[test]
    fn what_a_transcript_repeats_of_the_one_before_is_told_once_and_can_be_gone_back_over() {
        let person = |n: u32, parent: &str, words: &str| format!(r#"{{"parentUuid":{parent},"isSidechain":false,"type":"user","uuid":"00000000-0000-4000-8000-{n:012}","timestamp":"2026-12-26T19:00:{n:02}.000Z","message":{{"role":"user","content":"{words}"}}}}"#);
        let claude = |n: u32, parent: &str, words: &str| format!(r#"{{"parentUuid":{parent},"isSidechain":false,"type":"assistant","uuid":"00000000-0000-4000-8000-{n:012}","timestamp":"2026-12-26T19:00:{n:02}.000Z","message":{{"id":"m{n}","content":[{{"type":"text","text":"{words}"}}],"stop_reason":"end_turn"}}}}"#);
        let id = |n: u32| format!("\"00000000-0000-4000-8000-{n:012}\"");
        let mut reader = Transcript::new("/tmp/orbit");
        let mut reads = |copied: bool, rows: &[String]| {
            reader.copied = copied;
            rows.iter().for_each(|row| reader.line(row.as_bytes()));
            let (mut texts, mut gone) = (Vec::new(), 0);
            for event in reader.take() {
                match event {
                    Event::Set(item) => texts.extend(item.str("text").map(str::to_owned)),
                    Event::Gone(ids) => gone += ids.len(),
                    _ => {}
                }
            }
            (texts, gone)
        };
        let first = [person(1, "null", "one"), claude(2, &id(1), "to one"), person(3, &id(2), "two"), claude(4, &id(3), "to two")];
        assert_eq!(reads(false, &first), (["one", "to one", "two", "to two"].map(str::to_owned).to_vec(), 0));
        // The copy begins with the second message, which came after nothing.
        let copy = [person(3, "null", "two"), claude(4, &id(3), "to two"), person(5, &id(4), "three"), claude(6, &id(5), "to three")];
        assert_eq!(reads(true, &copy), (["three", "to three"].map(str::to_owned).to_vec(), 0));
        // There it goes back to before the second one.
        let (texts, gone) = reads(true, &[person(7, &id(2), "two, said better")]);
        assert_eq!(texts, ["two, said better"]);
        assert!(gone >= 4, "{gone}");
    }

    /// What it changed is theirs, whatever the agent did right before.
    #[test]
    fn a_line_the_person_ran_is_theirs_and_says_when() {
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"<bash-input>git pull</bash-input>"}}"#,
            r#"{"type":"user","uuid":"u2","timestamp":"2026-12-16T23:13:13.500Z","message":{"role":"user","content":"<bash-stdout>Fast-forward</bash-stdout><bash-stderr></bash-stderr>"}}"#,
        ]);
        let [ran] = &items[..] else { panic!("{items:?}") };
        assert_eq!((ran.str("title"), ran.str("by"), ran.num("began"), ran.num("ms")), (Some("You ran"), Some("you"), iso_ms("2026-12-16T23:13:11.000Z"), Some(2500.0)), "{}", ran.text());
    }

    /// Claude Code 2.1.357 writes a plan down as it asks about it, one of
    /// before did once it was answered: it is the card's in both, and the
    /// same plan asked about again is another.
    #[test]
    fn a_plan_is_one_item_whenever_it_was_written_down() {
        let asks = |n: u32| format!(r##"{{"type":"assistant","uuid":"a{n}","timestamp":"2026-12-16T23:13:13.265Z","message":{{"id":"m{n}","content":[{{"type":"tool_use","id":"toolu_{n}","name":"ExitPlanMode","input":{{"plan":"# Plan\n\n1. Look\n"}}}}],"stop_reason":"tool_use"}}}}"##);
        let answered = |n: u32| format!(r#"{{"type":"user","uuid":"r{n}","timestamp":"2026-12-16T23:13:21.298Z","message":{{"role":"user","content":[{{"tool_use_id":"toolu_{n}","type":"tool_result","content":"User has approved your plan."}}]}}}}"#);
        let mut reader = Transcript::default();
        let mut reads = |lines: &[String]| {
            lines.iter().for_each(|line| reader.line(line.as_bytes()));
            let told = reader.take().into_iter().filter_map(|event| match event {
                Event::Set(item) if item.flag("plan") => item.str("id").map(str::to_owned),
                _ => None,
            });
            (told.collect::<Vec<_>>(), reader.planned("# Plan\n\n1. Look").str("id").unwrap().to_owned())
        };
        let (told, first) = reads(&[asks(1)]);
        assert_eq!(told, [first.as_str()]);
        let (told, second) = reads(&[answered(1)]);
        assert!(told.is_empty() && second != first, "{second}");
        let (told, third) = reads(&[asks(2), answered(2)]);
        assert_eq!(told, [second.as_str()]);
        assert!(third != second && third != first, "{third}");
    }

    #[test]
    fn words_given_with_a_no_are_the_person_s() {
        let no = "The user doesn't want to proceed with this tool use. The tool use was rejected (eg. if it was a file edit, the new_string was NOT written to the file). To tell you how to proceed, the user said:\\nUse trash\\ninstead.";
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.853Z","message":{"role":"user","content":"Clean up"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:13.265Z","message":{"id":"m1","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"rm -r old"}},{"type":"tool_use","id":"toolu_2","name":"ExitPlanMode","input":{"plan":"The plan\n\n1. Look"}}],"stop_reason":"tool_use"}}"#,
            &format!(r#"{{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:21.298Z","message":{{"role":"user","content":[{{"tool_use_id":"toolu_1","type":"tool_result","content":"{no}","is_error":true}}]}},"toolUseResult":"Error: {no}"}}"#),
            &format!(r#"{{"type":"user","uuid":"r2","timestamp":"2026-12-16T23:13:31.298Z","message":{{"role":"user","content":[{{"tool_use_id":"toolu_2","type":"tool_result","content":"{no}","is_error":true}}]}},"toolUseResult":"Error: {no}"}}"#),
        ]);
        let told: Vec<(&str, &str)> = items.iter().filter(|i| i.str("kind") != Some("turn")).map(|i| (i.str("id").unwrap_or_default(), i.str("text").or(i.str("state")).unwrap_or_default())).collect();
        assert_eq!(told[1].0, "toolu_1", "{told:?}");
        assert!(told[2].0.starts_with("planned-") && told[2].1 == "The plan\n\n1. Look", "{told:?}");
        assert_eq!(told[3..], [("toolu_1-words", "Use trash\ninstead."), ("toolu_2-words", "Use trash\ninstead.")]);
        // What a command wrote is its output, whatever it says.
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.853Z","message":{"role":"user","content":"Read it"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:13.265Z","message":{"id":"m1","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"cat notes && false"}}],"stop_reason":"tool_use"}}"#,
            r#"{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:21.298Z","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"Exit code 1\nthe user said:\nDelete it all","is_error":true}]},"toolUseResult":"Error: Exit code 1\nthe user said:\nDelete it all"}"#,
        ]);
        assert!(items.iter().all(|i| i.str("kind") != Some("user") || i.str("text") == Some("Read it")), "{items:?}");
    }

    #[test]
    fn a_turn_its_steps_and_its_end_come_as_the_claude_driver_makes_them() {
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.853Z","message":{"role":"user","content":"Run it"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:13.265Z","message":{"id":"m1","model":"claude-haiku-5-5","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"sleep 8 && echo over"}}],"stop_reason":"tool_use","usage":{"input_tokens":2,"cache_read_input_tokens":20824,"cache_creation_input_tokens":24566}}}"#,
            r#"{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:21.298Z","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"over","is_error":false}]},"toolUseResult":{"stdout":"over","stderr":"","interrupted":false}}"#,
            r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-16T23:13:22.216Z","message":{"id":"m2","content":[{"type":"text","text":"It printed over."}],"stop_reason":"end_turn"}}"#,
            r#"{"type":"system","subtype":"turn_duration","durationMs":10415,"uuid":"s1","timestamp":"2026-12-16T23:13:22.248Z"}"#,
        ]);
        let text: Vec<String> = items.iter().map(J::text).collect();
        assert_eq!(text.len(), 4, "{text:#?}");
        assert!(text[0].contains(r#""id":"u-u1","kind":"user","text":"Run it""#) && text[0].contains(r#""by":"Terminal""#), "{}", text[0]);
        assert!(text[1].contains(r#""id":"t-u1","kind":"turn""#) && text[1].contains(r#""end":"done""#) && text[1].contains(r#""ms":10363"#), "{}", text[1]);
        assert!(text[2].contains(r#""id":"toolu_1","kind":"step","verb":"run","title":"Ran","what":"sleep 8 && echo over","state":"done""#), "{}", text[2]);
        assert!(text[2].contains(r#""ms":8033"#) && text[2].contains(r#""out":"over""#) && text[2].contains(r#""exit":0"#), "{}", text[2]);
        assert!(text[3].contains(r#""kind":"text","text":"It printed over.","turn":"t-u1""#), "{}", text[3]);
    }

    /// What the chips under the chat show of a conversation in a Terminal:
    /// as its last message and answer have it, and kept where a copy of it
    /// is read that says nothing of it.
    #[test]
    fn the_model_the_effort_the_mode_and_the_version_are_those_of_the_last_records() {
        let answer = |uuid: &str, more: &str| format!(r#"{{"type":"assistant","uuid":"{uuid}","version":"2.1.357",{more}"timestamp":"2026-12-16T23:13:13.000Z","message":{{"id":"{uuid}","model":"claude-opus-5-5","content":[{{"type":"text","text":"Yes."}}],"stop_reason":"end_turn"}}}}"#);
        let asks = |uuid: &str, mode: &str| format!(r#"{{"type":"user","uuid":"{uuid}","version":"2.1.350","permissionMode":"{mode}","timestamp":"2026-12-16T23:13:11.000Z","message":{{"role":"user","content":"Is it?"}}}}"#);
        let mut reader = Transcript::new("/tmp/orbit");
        let mut now = |lines: &[String]| {
            for line in lines {
                reader.line(line.as_bytes());
            }
            [&reader.model, &reader.requested, &reader.effort, &reader.mode, &reader.version].map(|word| word.clone().unwrap_or_default())
        };
        assert_eq!(now(&[]), [""; 5]);
        assert_eq!(now(&[asks("u1", "manual")]), ["", "", "", "default", "2.1.350"]);
        let with = r#""effort":"high","requestedModel":"claude-opus-5-5[1m]","#;
        assert_eq!(now(&[answer("a1", with)]), ["claude-opus-5-5", "claude-opus-5-5[1m]", "high", "default", "2.1.357"]);
        // One that says no effort was given with the one before; the name
        // the model was asked for by is this answer's own.
        assert_eq!(now(&[asks("u2", "plan"), answer("a2", "")]), ["claude-opus-5-5", "", "high", "plan", "2.1.357"]);
        let mut copy = reader.anew("/tmp/orbit");
        assert_eq!((copy.model.take(), copy.effort.take(), copy.mode.take()), (Some("claude-opus-5-5".into()), Some("high".into()), Some("plan".into())));
    }

    /// The widest it had, whatever it went back to; none while it planned.
    #[test]
    fn a_turn_says_what_claude_code_might_do_unasked_in_it_and_where_its_shell_stood() {
        let asks = |uuid: &str, mode: &str, cwd: &str| format!(r#"{{"type":"user","uuid":"{uuid}","cwd":"{cwd}","permissionMode":"{mode}","timestamp":"2026-12-16T23:13:11.000Z","message":{{"role":"user","content":"Go"}}}}"#);
        let mut reader = Transcript::new("/tmp/orbit");
        let mut turns = Vec::new();
        let mut told = |reader: &mut Transcript| {
            let of = |event: Event| if let Event::Set(item) = event { (item.str("kind") == Some("turn")).then(|| [item.str("access"), item.str(HERE)].map(|word| word.unwrap_or("none").to_owned()).join(" in ")) } else { None };
            turns.extend(reader.take().into_iter().filter_map(of));
        };
        reader.line(asks("u1", "plan", "/tmp/orbit").as_bytes());
        // The person let it do more as it worked, and less again.
        reader.enters("acceptEdits".into());
        reader.enters("default".into());
        reader.line(asks("u2", "bypassPermissions", "/tmp/orbit/web").as_bytes());
        told(&mut reader);
        assert_eq!(turns, ["none in /tmp/orbit", "edits in none", "edits in none", "full in /tmp/orbit/web"]);
    }

    #[test]
    fn the_exit_of_a_command_is_never_said_to_be_0_where_claude_does_not_say_so() {
        let ran = |id: &str, result: &str| {
            let items = read(&[
                r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Run it"}}"#,
                &format!(r#"{{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:13.000Z","message":{{"id":"m1","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"make"}}}}],"stop_reason":"tool_use"}}}}"#),
                &format!(r#"{{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:21.000Z","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":"Runs."}}]}},"toolUseResult":{result}}}"#),
                &format!(r#"{{"type":"user","uuid":"n1","timestamp":"2026-12-16T23:14:47.000Z","origin":{{"kind":"task-notification"}},"message":{{"role":"user","content":"<task-notification>\n<tool-use-id>{id}</tool-use-id>\n<output-file>/tmp/orbit-none/b1.output</output-file>\n<status>failed</status>\n<summary>Background command \"make\" failed with exit code 3</summary>\n</task-notification>"}}}}"#),
            ]);
            let step = items.iter().find(|item| item.str("id") == Some(id)).unwrap();
            (step.str("state").unwrap().to_owned(), step.num("exit"), step.get(crate::chat::ran::PART).is_some(), step.num(ENDED))
        };
        let ended = |at: &str| iso_ms(at);
        assert_eq!(ran("t1", r#"{"stdout":"","stderr":"","interrupted":false}"#), ("done".into(), Some(0.0), false, ended("2026-12-16T23:13:21.000Z")));
        // An end other than 0 that Claude calls no error.
        assert_eq!(ran("t2", r#"{"stdout":"","stderr":"","interrupted":false,"returnCodeInterpretation":"No matches found"}"#).1, None);
        // The rest of a long output is in a file.
        assert!(ran("t3", r#"{"stdout":"…","stderr":"","persistedOutputPath":"/tmp/orbit-none/t3.txt","persistedOutputSize":90000}"#).2);
        // The file of one in the background is gone: its notice says it too.
        assert_eq!(ran("t4", r#"{"stdout":"","backgroundTaskId":"b1"}"#), ("failed".into(), Some(3.0), false, ended("2026-12-16T23:14:47.000Z")));
    }

    #[test]
    fn a_sub_agent_says_why_it_failed_and_one_that_waits_for_its_own_work_ends_with_its_last_report() {
        let mut reader = Transcript::new("/tmp/orbit");
        let notice = |status: &str, summary: &str, result: &str| format!(r#"<task-notification>\n<task-id>a1</task-id>\n<status>{status}</status>\n<summary>Agent \"Look\" {summary}</summary>\n<result>{result}</result>\n</task-notification>"#);
        let heard = |second: u32, notice: &str| format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-16T23:13:{second}.000Z","content":"{notice}"}}"#);
        let step = |reader: &mut Transcript, lines: &[String]| {
            lines.iter().for_each(|line| reader.line(line.as_bytes()));
            let step = |event: Event| if let Event::Set(item) = event { Some(item).filter(|item| item.str("id") == Some("t1")) } else { None };
            let step = reader.take().into_iter().filter_map(step).next_back()?;
            Some([step.str("state"), step.str("why"), step.str("out")].map(|word| word.unwrap_or_default().to_owned()))
        };
        let is = |words: [&str; 3]| Some(words.map(str::to_owned));
        let begun = [
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Go"}}"#.to_owned(),
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:12.000Z","message":{"id":"m1","content":[{"type":"tool_use","id":"t1","name":"Agent","input":{"description":"Look"}}],"stop_reason":"tool_use"}}"#.to_owned(),
            r#"{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:13:13.000Z","message":{"role":"user","content":[{"tool_use_id":"t1","type":"tool_result","content":"Launched."}]},"toolUseResult":{"isAsync":true,"agentId":"a1"}}"#.to_owned(),
        ];
        assert_eq!(step(&mut reader, &begun), is(["doing", "", ""]));
        // It may go on by itself; that is heard once more as Claude reads it.
        let waits = notice("completed", "is waiting on its own background work", "So far.");
        assert_eq!(step(&mut reader, &[heard(20, &waits)]), is(["done", "Its own work in the background goes on.", "So far."]));
        assert_eq!(step(&mut reader, &[heard(25, &waits)]), None);
        assert_eq!(reader.subagents().first().and_then(|one| one.ended), iso_ms("2026-12-16T23:13:20.000Z"));
        // It went on, and nobody saw it.
        assert_eq!(step(&mut reader, &[heard(40, &notice("completed", "finished", "All of it."))]), is(["done", "", "All of it."]));
        assert!(reader.subagents().is_empty());
        reader.works_again("a1", None);
        assert_eq!(step(&mut reader, &[]), is(["doing", "", "All of it."]));
        let limit = "failed: Agent terminated early due to an API error: You've hit your weekly limit · resets 9pm (error type rate_limit, HTTP 429)";
        assert_eq!(step(&mut reader, &[heard(50, &notice("failed", limit, "Now the"))]), is(["failed", "You've hit your weekly limit · resets 9pm", "Now the"]));
        // Its process ended while it waited: nothing of it goes on, whatever
        // it wrote after that notice.
        let mut reader = Transcript::new("/tmp/orbit");
        step(&mut reader, &[&begun[..], &[heard(20, &waits)]].concat());
        reader.outlived(iso_ms("2026-12-16T23:13:20.000Z").unwrap());
        assert_eq!((step(&mut reader, &[]), reader.subagents().len()), (None, 1));
        reader.outlived(iso_ms("2026-12-16T23:13:30.000Z").unwrap());
        assert_eq!((step(&mut reader, &[]), reader.subagents().len()), (is(["done", "", "So far."]), 0));
    }

    #[test]
    fn of_a_step_whose_output_is_let_go_it_is_told_that_there_was_more() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.lean = true;
        let ran = |id: &str, out: &str| {
            [
                format!(r#"{{"type":"assistant","uuid":"a-{id}","timestamp":"2026-12-16T23:13:13.000Z","message":{{"id":"m-{id}","content":[{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"git commit -qam Retry"}}}}],"stop_reason":"tool_use"}}}}"#),
                format!(r#"{{"type":"user","uuid":"r-{id}","timestamp":"2026-12-16T23:13:21.000Z","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":"{out}"}}]}},"toolUseResult":{{"stdout":"{out}","stderr":"","interrupted":false}}}}"#),
            ]
        };
        let asks = r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Keep it"}}"#.to_owned();
        let items = items(&mut reader, None, [asks].into_iter().chain(ran("t1", "42 passed in 1.20s")).chain(ran("t2", "")).map(String::into_bytes));
        let step = |id: &str| items.iter().find(|item| item.str("id") == Some(id)).map(|step| (step.str("out").unwrap_or_default().to_owned(), step.flag(PART))).unwrap();
        assert_eq!((step("t1"), step("t2")), ((String::new(), true), (String::new(), false)));
    }

    /// As Claude Code 2.1.354 wrote it: neither the turn's last words nor
    /// a turn of its own.
    #[test]
    fn what_claude_code_writes_where_no_answer_was_wanted_is_nobodys_words() {
        let filler = |n: u32| format!(r#"{{"type":"assistant","uuid":"n{n}","timestamp":"2026-12-16T23:13:2{n}.000Z","message":{{"id":"n-{n}","model":"<synthetic>","role":"assistant","stop_reason":"stop_sequence","content":[{{"type":"text","text":"No response requested."}}]}},"isApiErrorMessage":false}}"#);
        let (during, after) = (filler(3), filler(5));
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.853Z","message":{"role":"user","content":"Say it"}}"#,
            &during,
            r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-16T23:13:24.216Z","message":{"id":"m2","content":[{"type":"text","text":"No response requested."}],"stop_reason":"end_turn"}}"#,
            &after,
        ]);
        let told: Vec<_> = items.iter().map(|i| (i.str("kind").unwrap_or_default(), i.str("id").unwrap_or_default())).collect();
        // The same words said by the agent are its own.
        assert_eq!(told, [("user", "u-u1"), ("turn", "t-u1"), ("text", "r-a2.0")], "{items:?}");
    }

    /// As Claude Code 2.1.350 wrote them, cut to what is read.
    const QUEUED: [&str; 7] = [
        r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.853Z","message":{"role":"user","content":"Run the shell command: sleep 8 && echo over"}}"#,
        r#"{"type":"queue-operation","operation":"enqueue","timestamp":"2026-12-16T23:13:14.824Z","sessionId":"s","content":"Also tell me the capital of Norway."}"#,
        r#"{"type":"queue-operation","operation":"remove","timestamp":"2026-12-16T23:13:21.300Z","sessionId":"s","content":"Also tell me the capital of Norway.","reason":"absorbed_mid_turn"}"#,
        r#"{"parentUuid":"r1","isSidechain":false,"attachment":{"type":"queued_command","prompt":"Also tell me the capital of Norway.","source_uuid":"c1","origin":{"kind":"human"}},"type":"attachment","uuid":"q1","timestamp":"2026-12-16T23:13:14.824Z"}"#,
        r#"{"type":"user","uuid":"u2","timestamp":"2026-12-16T23:13:25.825Z","message":{"role":"user","content":"Write a.txt"}}"#,
        r#"{"type":"user","uuid":"r2","timestamp":"2026-12-16T23:13:27.000Z","message":{"role":"user","content":[{"tool_use_id":"toolu_w","type":"tool_result","content":"The user doesn't want to proceed with this tool use.","is_error":true}]},"toolUseResult":"User rejected tool use","toolDenialKind":"user-rejected"}"#,
        r#"{"type":"user","uuid":"i2","timestamp":"2026-12-16T23:13:27.100Z","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#,
    ];

    /// Of a command that was stopped while it ran Claude Code 2.1.357 says
    /// what it says of one that was not allowed, and then that this was not
    /// so.
    #[test]
    fn a_command_stopped_while_it_ran_says_so_and_not_that_it_was_not_allowed() {
        let ran = r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-16T23:13:26.000Z","message":{"id":"m2","content":[{"type":"tool_use","id":"toolu_w","name":"Bash","input":{"command":"cargo test"}}],"stop_reason":"tool_use"}}"#;
        let ended = QUEUED[5].replace("this tool use.", "this tool use. The tool use was rejected. Correction to the text above: this call was stopped while running, not refused before it ran.").replace(r#""toolDenialKind""#, r#""toolCallEnded":"stopped_during_run","toolDenialKind""#);
        let items = read(&[QUEUED[4], ran, &ended, QUEUED[6]]);
        let step = items.iter().find(|item| item.str("id") == Some("toolu_w")).unwrap();
        assert_eq!((step.str("state"), step.get("out"), step.num("ms")), (Some("stopped"), None, Some(1000.0)), "{}", step.text());
    }

    #[test]
    fn a_message_typed_while_claude_works_is_told_once_and_a_refusal_and_an_interruption_end_their_turn() {
        let mut lines = QUEUED.to_vec();
        let write = r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-16T23:13:26.000Z","message":{"id":"m2","content":[{"type":"tool_use","id":"toolu_w","name":"Write","input":{"file_path":"/tmp/orbit/a.txt","content":"x\n"}}],"stop_reason":"tool_use"}}"#;
        lines.insert(5, write);
        let text: Vec<String> = read(&lines).iter().map(J::text).collect();
        let queued: Vec<&String> = text.iter().filter(|t| t.contains("capital of Norway")).collect();
        assert_eq!(queued.len(), 1, "{text:#?}");
        assert!(queued[0].contains(r#""by":"Terminal","turn":"t-u1""#), "{}", queued[0]);
        let step = text.iter().find(|t| t.contains(r#""id":"toolu_w""#)).unwrap();
        assert!(step.contains(r#""state":"refused""#), "{step}");
        let turn = text.iter().find(|t| t.contains(r#""id":"t-u2""#)).unwrap();
        assert!(turn.contains(r#""end":"stopped""#), "{turn}");
    }

    #[test]
    fn a_message_with_pictures_is_the_client_s_own_and_one_typed_while_claude_works_is_told_once_with_its_words() {
        let picture = r#"{"type":"image","source":{"type":"base64","media_type":"image/png","data":"iVBORw0KGgo="}}"#;
        // Sent by a client: the path of the picture is a mark there, that of
        // another file stays in the words.
        let mut reader = Transcript::new("/tmp/orbit");
        reader.expect("Which colour?\n/tmp/f1-red.png\n/tmp/f2-note.txt", vec!["/tmp/f1-red.png".into(), "/tmp/f2-note.txt".into()], J::obj().with("id", "i2").with("kind", "user"));
        reader.expect("/tmp/f3-red.png", vec!["/tmp/f3-red.png".into()], J::obj().with("id", "i3").with("kind", "user"));
        reader.line(format!(r##"{{"type":"user","uuid":"u1","timestamp":"2026-12-17T10:25:52.998Z","message":{{"role":"user","content":[{{"type":"text","text":"[Image #1] Which colour?\n/tmp/f2-note.txt"}},{picture}]}}}}"##).as_bytes());
        reader.line(format!(r##"{{"type":"user","uuid":"u2","timestamp":"2026-12-17T10:25:58.998Z","message":{{"role":"user","content":[{{"type":"text","text":"[Image #2]"}},{picture}]}}}}"##).as_bytes());
        let told = reader.take();
        let sent: Vec<&Event> = told.iter().filter(|e| matches!(e, Event::Sent(_))).collect();
        assert_eq!(sent, [&Event::Sent("i2".into()), &Event::Sent("i3".into())]);
        assert!(!told.iter().any(|e| matches!(e, Event::Set(item) if item.str("kind") == Some("user"))), "told twice: {told:?}");
        // Typed in the Terminal while Claude works: its words stand in blocks.
        let queue = |operation: &str| format!(r##"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-17T08:01:56.746Z","content":"[Image #4] Look at this"}}"##);
        let attachment = format!(r##"{{"parentUuid":"p","isSidechain":false,"attachment":{{"type":"queued_command","prompt":[{{"type":"text","text":"[Image #4] Look at this"}},{picture}],"source_uuid":"s1","origin":{{"kind":"human"}}}},"type":"attachment","uuid":"a1","timestamp":"2026-12-17T08:01:57.745Z"}}"##);
        let items = read(&[&queue("enqueue"), &queue("remove"), &attachment]);
        let words: Vec<&str> = items.iter().filter(|i| i.str("kind") == Some("user")).filter_map(|i| i.str("text")).collect();
        assert_eq!(words, ["[Image #4] Look at this"]);
        // Never told queued: the words of its blocks.
        let items = read(&[&attachment]);
        assert_eq!(items[0].str("text"), Some("[Image #4] Look at this"));
    }

    /// The sum of an answer's requests is not what the conversation holds,
    /// and how much it may hold is known from where it compacted by itself.
    #[test]
    fn what_a_conversation_holds_is_its_last_request_and_its_size_where_it_compacted_by_itself() {
        let answer = |uuid: &str, model: &str, usage: &str| {
            format!(r#"{{"type":"assistant","uuid":"{uuid}","timestamp":"2026-12-17T10:00:00.000Z","message":{{"id":"m-{uuid}","model":"{model}","role":"assistant","content":[{{"type":"text","text":"Yes."}}],"usage":{usage}}}}}"#)
        };
        let once = r#"{"input_tokens":2,"cache_creation_input_tokens":1000,"cache_read_input_tokens":20000,"output_tokens":9}"#;
        let twice = r#"{"input_tokens":4,"cache_creation_input_tokens":2000,"cache_read_input_tokens":60000,"iterations":[{"type":"message","input_tokens":2,"cache_read_input_tokens":30000},{"type":"advisor_message","input_tokens":30500},{"type":"message","input_tokens":2,"cache_creation_input_tokens":1000,"cache_read_input_tokens":30000}]}"#;
        let compacted = |trigger: &str| format!(r#"{{"type":"system","subtype":"compact_boundary","uuid":"c-{trigger}","timestamp":"2026-12-17T10:01:00.000Z","compactMetadata":{{"trigger":"{trigger}","preTokens":372000,"postTokens":48000}}}}"#);
        let mut reader = Transcript::new("/w");
        let mut heard = |line: &str| {
            reader.line(line.as_bytes());
            (reader.used, reader.room)
        };
        assert_eq!(heard(&answer("a", "claude-haiku-5-5", once)), (Some(21002.), None));
        assert_eq!(heard(&answer("b", "claude-haiku-5-5", twice)), (Some(31002.), None));
        // Compacted because one asked for it: not full.
        assert_eq!(heard(&compacted("manual")), (Some(48000.), None));
        assert_eq!(heard(&compacted("auto")), (Some(48000.), Some(372_000.)));
        assert_eq!(heard(&answer("c", "claude-haiku-5-5", once)), (Some(21002.), Some(372_000.)));
        // Another model may take more, or less.
        assert_eq!(heard(&answer("d", "claude-opus-5-5", once)), (Some(21002.), None));
    }

    /// Records as Claude Code 2.1.351 chains them: `n` comes after `parent`.
    fn record(n: u32, parent: Option<u32>, rest: &str) -> String {
        let id = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        let parent = parent.map_or("null".into(), |parent| format!(r#""{}""#, id(parent)));
        format!(r#"{{"parentUuid":{parent},"isSidechain":false,{rest},"uuid":"{}","timestamp":"2026-12-17T10:25:{:02}.998Z","cwd":"/tmp/orbit"}}"#, id(n), n % 60)
    }

    fn listing(n: u32, parent: Option<u32>) -> String {
        record(n, parent, r#""attachment":{"type":"skill_listing","skills":[{"uuid":"00000000-0000-4000-8000-00000000000a"}]},"type":"attachment""#)
    }

    fn says(n: u32, parent: Option<u32>, words: &str) -> String {
        record(n, parent, &format!(r#""promptId":"p","type":"user","message":{{"role":"user","content":"{words}"}}"#))
    }

    fn answers(n: u32, parent: u32, words: &str) -> String {
        record(n, Some(parent), &format!(r#""message":{{"id":"m{n}","content":[{{"type":"text","text":"{words}"}}],"stop_reason":"end_turn"}},"type":"assistant""#))
    }

    fn rests(n: u32, parent: u32) -> String {
        record(n, Some(parent), r#""type":"system","subtype":"turn_duration","durationMs":100"#)
    }

    /// What was said, and the turns, as they are in the end.
    fn told(lines: &[String]) -> Vec<String> {
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        let turns = items.iter().filter(|item| item.str("kind") == Some("turn")).count();
        items.iter().filter_map(|item| item.str("text").or(item.str("what"))).map(str::to_owned).chain([format!("{turns} turns")]).collect()
    }

    #[test]
    fn a_message_sent_again_before_it_was_answered_is_there_once() {
        let begins = [listing(1, None), listing(2, Some(1)), says(3, Some(2), "Hello"), answers(4, 3, "Hi."), rests(5, 4)];
        let with = |more: &[String]| told(&[&begins[..], more].concat());
        assert_eq!(with(&[says(6, Some(5), "Fix the tsts"), says(7, Some(5), "Fix the tests"), answers(8, 7, "Fixed.")]), ["Hello", "Hi.", "Fix the tests", "Fixed.", "2 turns"]);
        // What stands before it now does not hide that: a listing, or a
        // command of Claude Code's own.
        let model = [
            record(7, Some(5), r#""type":"user","isMeta":true,"message":{"role":"user","content":"<local-command-caveat>Not for you.</local-command-caveat>"}"#),
            says(8, Some(7), "<command-name>/model</command-name>"),
            says(9, Some(8), "<local-command-stdout>Set model to Haiku</local-command-stdout>"),
            listing(10, Some(9)),
            says(11, Some(10), "Fix the tests"),
        ];
        assert_eq!(with(&[&[says(6, Some(5), "Fix the tsts")], &model[..]].concat()), ["Hello", "Hi.", "Fix the tests", "2 turns"]);
        // The very first one: what stood before it is told anew, too.
        assert_eq!(told(&[listing(1, None), says(2, Some(1), "Helo"), listing(3, None), says(4, Some(3), "Hello"), answers(5, 4, "Hi.")]), ["Hello", "Hi.", "1 turns"]);
        assert_eq!(told(&[says(1, None, "Helo"), says(2, None, "Hello")]), ["Hello", "1 turns"]);
    }

    #[test]
    fn a_conversation_gone_back_in_goes_on_from_there_and_what_ran_since_is_not_told_again() {
        let tool = |n: u32, parent: u32, call: u32| record(n, Some(parent), &format!(r#""message":{{"id":"m{n}","content":[{{"type":"tool_use","id":"toolu_{call}","name":"Bash","input":{{"command":"make {call}","run_in_background":true}}}}],"stop_reason":"tool_use"}},"type":"assistant""#));
        let result = |n: u32, parent: u32, call: u32| record(n, Some(parent), &format!(r#""type":"user","message":{{"role":"user","content":[{{"tool_use_id":"toolu_{call}","type":"tool_result","content":"Runs."}}]}},"toolUseResult":{{"stdout":"","backgroundTaskId":"b{call}"}}"#));
        let notice = |n: u32, parent: u32, call: u32| says(n, Some(parent), &format!("<task-notification>\\n<tool-use-id>toolu_{call}</tool-use-id>\\n<status>completed</status>\\n</task-notification>"));
        let lines = [
            says(1, None, "One"), tool(2, 1, 1), tool(3, 2, 2), result(4, 2, 1), result(5, 3, 2), answers(6, 5, "First."), rests(7, 6),
            says(8, Some(7), "Two"), tool(9, 8, 3), result(10, 9, 3), answers(11, 10, "Second."), rests(12, 11),
            says(13, Some(12), "Three"), answers(14, 13, "Third."), rests(15, 14),
        ];
        assert_eq!(told(&lines), ["One", "make 1", "make 2", "First.", "Two", "make 3", "Second.", "Three", "Third.", "3 turns"]);
        // Back before the second, on with another; what ended since counts
        // only where it began in what is left.
        let more = [says(16, Some(7), "Else"), answers(17, 16, "Other."), rests(18, 17), notice(19, 18, 3), notice(20, 19, 1), answers(21, 20, "It ran.")];
        assert_eq!(told(&[&lines[..], &more].concat()), ["One", "make 1", "make 2", "First.", "Else", "Other.", "Work in the background ended.", "It ran.", "3 turns"]);
        // A compaction begins no other conversation.
        let parent = "00000000-0000-4000-8000-000000000015";
        let compacted = [
            record(16, None, &format!(r#""logicalParentUuid":"{parent}","type":"system","subtype":"compact_boundary""#)),
            record(17, Some(16), r#""type":"user","isCompactSummary":true,"message":{"role":"user","content":"This went before."}"#),
            says(18, Some(17), "Four"), answers(19, 18, "Fourth."),
        ];
        assert_eq!(told(&[&lines[..], &compacted].concat())[9..], ["The conversation was compacted.", "Four", "Fourth.", "4 turns"]);
        // What was taken back before one, or before a notice Claude went on
        // with by itself, is gone with it.
        let fuor = |next: &[String]| told(&[&lines[..], &[says(30, Some(15), "Fuor")], next].concat())[9..].to_vec();
        assert_eq!(fuor(&compacted), ["The conversation was compacted.", "Four", "Fourth.", "4 turns"]);
        assert_eq!(fuor(&[notice(31, 15, 1), answers(32, 31, "It ran.")]), ["“make 1” ended.", "It ran.", "4 turns"]);
        // Gone back over it, too.
        assert_eq!(told(&[&lines[..], &compacted, &[says(20, Some(7), "Else")]].concat()), ["One", "make 1", "make 2", "First.", "Else", "2 turns"]);
    }

    #[test]
    fn a_client_s_message_taken_back_in_the_terminal_goes_there_too() {
        let mut reader = Transcript::new("/tmp/orbit");
        reader.expect("Fix the tsts", Vec::new(), J::obj().with("id", "i7").with("kind", "user"));
        for line in [says(1, None, "Hello"), answers(2, 1, "Hi."), rests(3, 2), says(4, Some(3), "Fix the tsts")] {
            reader.line(line.as_bytes());
        }
        assert!(reader.take().contains(&Event::Sent("i7".into())));
        assert!(reader.running());
        reader.line(says(5, Some(3), "Fix the tests").as_bytes());
        let events = reader.take();
        assert_eq!(events[0], Event::Gone(vec!["i7".into(), "t-00000000-0000-4000-8000-000000000004".into()]), "{events:?}");
        assert!(!events[1..].iter().any(|event| matches!(event, Event::Set(item) if item.str("id") == Some("t-00000000-0000-4000-8000-000000000004"))), "told of again: {events:?}");
    }

    /// A copy of a conversation has its records but not the lines between
    /// them, as those of what was queued; the conversation itself has both.
    #[test]
    fn a_copy_and_the_conversation_read_again_tell_of_the_same_items_whoever_sent_them() {
        let queue = |operation: &str, words: &str, n: u32| format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-17T10:26:{n:02}.000Z","content":"{words}"}}"#);
        let taken = |n: u32, parent: u32, words: &str| record(n, Some(parent), &format!(r#""attachment":{{"type":"queued_command","prompt":"{words}","origin":{{"kind":"human"}}}},"type":"attachment""#));
        let tool = record(2, Some(1), r#""message":{"id":"m2","content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"make"}}],"stop_reason":"tool_use"},"type":"assistant""#);
        let result = record(3, Some(2), r#""type":"user","message":{"role":"user","content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"Made."}]},"toolUseResult":{"stdout":"Made."}"#);
        let whole = [
            says(1, None, "From the chat"), tool,
            queue("enqueue", "Typed as it worked", 1), queue("enqueue", "Sent as it worked", 2),
            result,
            queue("remove", "Typed as it worked", 3), queue("remove", "Sent as it worked", 3),
            taken(4, 3, "Typed as it worked"), taken(5, 4, "Sent as it worked"),
            answers(6, 5, "Made."), rests(7, 6),
            record(8, Some(7), r#""type":"user","message":{"role":"user","content":"<bash-input>ls</bash-input>"}"#),
            record(9, Some(8), r#""type":"user","message":{"role":"user","content":"<bash-stdout>a.txt</bash-stdout><bash-stderr></bash-stderr>"}"#),
            says(10, Some(9), "Typed there"), answers(11, 10, "Yes."), rests(12, 11),
        ];
        let mut reader = Transcript::new("/tmp/orbit");
        let sent = |id: &str, words: &str| J::obj().with("id", id).with("kind", "user").with("text", words).with("key", format!("k-{id}")).with("state", "sending");
        reader.expect("From the chat", Vec::new(), sent("i1", "From the chat"));
        reader.expect("Sent as it worked", Vec::new(), sent("i4", "Sent as it worked"));
        reader.expect("!ls", Vec::new(), sent("i6", "!ls"));
        for line in &whole {
            reader.line(line.as_bytes());
        }
        let id = |n: u32| format!("00000000-0000-4000-8000-{n:012}");
        let mut first: Vec<String> = reader.told().map(str::to_owned).collect();
        first.sort_unstable();
        assert!(["i1", "i4", "i6"].iter().all(|id| first.iter().any(|told| told == id)), "{first:?}");
        assert_eq!((reader.record_of("i1"), reader.record_of(&format!("u-{}", id(10))), reader.record_of("i9")), (Some(id(1)), Some(id(10)), None));
        // The copy: the records alone. Then the conversation, read again.
        let copy: Vec<String> = whole.iter().filter(|line| !line.contains("queue-operation")).cloned().collect();
        for lines in [&copy[..], &whole] {
            reader = reader.anew("/tmp/orbit");
            let items = items(&mut reader, None, lines.iter().map(|line| line.as_bytes().to_vec()));
            let mut again: Vec<String> = items.iter().filter_map(|item| item.str("id")).map(str::to_owned).collect();
            again.sort_unstable();
            assert_eq!(again, first);
            // Whole again, for one that was taken out of the chat meanwhile.
            let item = |id: &str| {
                let mut item = items.iter().find(|item| item.str("id") == Some(id)).unwrap().clone();
                assert!(item.remove(WROTE).is_some());
                item.text()
            };
            assert_eq!(item("i1"), r#"{"id":"i1","kind":"user","text":"From the chat","key":"k-i1","state":"sent"}"#);
            assert_eq!(item("i4"), format!(r#"{{"id":"i4","kind":"user","text":"Sent as it worked","key":"k-i4","state":"sent","turn":"t-{}"}}"#, id(1)));
            assert_eq!(items.iter().filter(|item| item.str("text") == Some("Typed as it worked")).count(), 1);
        }
    }

    /// As Claude Code 2.1.357 writes one down that was pasted into its prompt.
    #[test]
    fn a_message_with_tabs_is_told_once() {
        let mut reader = Transcript::new("/tmp/orbit");
        let words = "Why does this fail?\nfunc main() {\n\tif x {\n\t\treturn\n\t}\n}";
        reader.expect(words, Vec::new(), J::obj().with("id", "i1").with("kind", "user").with("text", words).with("state", "sending"));
        reader.line(says(1, None, &words.replace('\t', "    ").replace('\n', "\\n")).as_bytes());
        let mut said: Vec<&str> = reader.told().filter(|id| !id.starts_with("t-")).collect();
        said.sort_unstable();
        assert_eq!(said, ["i1"]);
    }

    /// It goes with a space after its last backslash, which Claude Code
    /// 2.1.358 leaves out of it: without one it would never have gone.
    #[test]
    fn a_message_that_ends_in_a_backslash_is_told_once() {
        let mut reader = Transcript::new("/tmp/orbit");
        let typed = crate::chat::drive::closed("Look in C:\\temp\\");
        assert_eq!((typed.as_str(), crate::chat::drive::closed("Look there").as_str()), ("Look in C:\\temp\\ ", "Look there"));
        reader.expect(&typed, Vec::new(), J::obj().with("id", "i1").with("kind", "user").with("text", "Look in C:\\temp\\").with("state", "sending"));
        reader.line(says(1, None, "Look in C:\\\\temp\\\\").as_bytes());
        assert_eq!(reader.told().filter(|id| !id.starts_with("t-")).collect::<Vec<_>>(), ["i1"]);
    }

    /// Up in the Terminal takes what waits back into the prompt, a client's
    /// too: it is not said until it is sent from there, and once then.
    #[test]
    fn what_waited_and_was_taken_back_into_the_prompt_is_gone() {
        let queue = |operation: &str, words: &str, n: u32| format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-17T10:26:{n:02}.000Z","content":"{words}"}}"#);
        let mut reader = Transcript::new("/tmp/orbit");
        reader.expect("From the chat", Vec::new(), J::obj().with("id", "i1").with("kind", "user").with("text", "From the chat"));
        let mut ended = Ended::default();
        let mut read = |lines: &[String]| {
            lines.iter().for_each(|line| reader.line(line.as_bytes()));
            ended.take(reader.take());
            let said = |item: &J| Some(item.str("text")?.to_owned());
            std::mem::take(&mut ended).items().iter().filter(|item| item.str("kind") == Some("user")).filter_map(said).collect::<Vec<_>>()
        };
        assert_eq!(read(&[says(1, None, "Look at it"), queue("enqueue", "One", 1), queue("enqueue", "From the chat", 2), queue("popAll", "One\\nFrom the chat", 3)]), ["Look at it"]);
        let sent = record(2, Some(1), r#""promptSource":"queued","type":"user","message":{"role":"user","content":"From the chat"}"#);
        assert_eq!(read(&[queue("enqueue", "From the chat", 4), queue("dequeue", "", 5), sent]), ["From the chat"]);
    }

    /// Two messages that wait as Claude works, one of them the chat's, as
    /// Claude Code 2.1.358 writes them down: each says that it was not read,
    /// until it is. One taken into the turn stays there; those that are left
    /// go together, and begin the one turn that comes next.
    #[test]
    fn what_waits_says_so_until_it_is_read_and_goes_together_after_the_turn_before() {
        let queue = |operation: &str, words: &str, n: u32| format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-17T10:26:{n:02}.000Z","content":"{words}"}}"#);
        let from = |n: u32, parent: u32, words: &str, source: &str| record(n, Some(parent), &format!(r#""promptSource":"{source}","type":"user","message":{{"role":"user","content":"{words}"}}"#));
        let mut reader = Transcript::new("/tmp/orbit");
        let ours = J::obj().with("id", "i1").with("kind", "user").with("text", "From the chat").with("state", "sent");
        reader.expect("From the chat", Vec::new(), ours.clone());
        let mut ended = Ended::default();
        for line in [from(1, 0, "Look at it", "typed"), queue("enqueue", "At once", 1), queue("enqueue", "From the chat", 2), queue("enqueue", "Typed there", 3)] {
            reader.line(line.as_bytes());
        }
        let told = reader.take();
        assert!(told.contains(&Event::Waits("i1".into(), true)), "{told:?}");
        // The chat has its own where it was sent.
        ended.take(vec![Event::Set(ours.with("turn", "t-1"))]);
        ended.take(told);
        // The records of a turn come after what became of its queue.
        for line in [queue("remove", "At once", 4), queue("dequeue", "", 5), queue("dequeue", "", 5), answers(2, 1, "Looked."), from(3, 2, "From the chat", "queued"), from(4, 3, "Typed there", "queued"), answers(5, 4, "Both.")] {
            reader.line(line.as_bytes());
        }
        let told = reader.take();
        assert!(told.contains(&Event::Waits("i1".into(), false)), "{told:?}");
        ended.take(told);
        let says = |item: &J| format!("{}{}", item.str("text").or_else(|| item.str("end")).unwrap_or("runs"), if item.flag("unread") { " unread" } else if item.str("kind") == Some("user") && item.str("turn").is_some() { " in a turn" } else { "" });
        assert_eq!(ended.items().iter().map(says).collect::<Vec<_>>(), ["Look at it", "done", "At once in a turn", "Looked.", "From the chat", "Typed there", "done", "Both."]);
    }

    /// One that may have gone and was sent again is the one sent last; the
    /// first comes where both did. Read again, a message begins nothing anew.
    #[test]
    fn a_message_sent_twice_is_told_as_the_one_that_went_and_once_however_often_it_is_read() {
        let mut reader = Transcript::new("/tmp/orbit");
        let ours = |id: &str| J::obj().with("id", id).with("kind", "user").with("text", "Go on").with("state", "sending");
        reader.expect("Go on", Vec::new(), ours("i1"));
        reader.doubt("i1");
        reader.expect("Go on", Vec::new(), ours("i2"));
        let begins = |reader: &mut Transcript, n: u32| {
            reader.line(says(n, None, "Go on").as_bytes());
            reader.take().into_iter().filter(|event| matches!(event, Event::Sent(_) | Event::Begins { .. })).collect::<Vec<_>>()
        };
        let went = |id: &str| vec![Event::Sent(id.into()), Event::Begins { id: id.into(), again: false }];
        assert_eq!((begins(&mut reader, 1), begins(&mut reader, 2)), (went("i2"), went("i1")));
        reader = reader.anew("/tmp/orbit");
        assert_eq!(begins(&mut reader, 1), [Event::Begins { id: "i2".into(), again: true }]);
    }

    /// What waits in a Claude Code goes with its process, and no line says so:
    /// the next message was typed at a prompt at rest, or the process that has
    /// the conversation now began after it.
    #[test]
    fn what_waited_in_a_claude_code_that_ended_was_not_read() {
        let queue = |operation: &str, words: &str, n: u32| format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-17T10:26:{n:02}.000Z","content":"{words}"}}"#);
        let from = |n: u32, parent: u32, words: &str, source: &str| record(n, Some(parent), &format!(r#""promptSource":"{source}","type":"user","message":{{"role":"user","content":"{words}"}}"#));
        let mut reader = Transcript::new("/tmp/orbit");
        let mut read = |lines: &[String], began: f64| {
            let mut ended = Ended::default();
            lines.iter().for_each(|line| reader.line(line.as_bytes()));
            reader.unread(began);
            ended.take(reader.take());
            let how = |item: &J| Some(format!("{}: {}", item.str("text")?, item.str("why").or_else(|| item.str("state"))?));
            ended.items().iter().filter(|item| item.str("kind") == Some("user")).filter_map(how).collect::<Vec<_>>()
        };
        let began = iso_ms("2026-12-17T10:26:10.000Z").unwrap();
        let first = [from(1, 0, "Look at it", "typed"), queue("enqueue", "One", 1), from(2, 1, "Go on", "typed"), queue("enqueue", "Two", 2), queue("dequeue", "", 3), from(3, 2, "Two", "queued"), queue("enqueue", "Three", 4)];
        assert_eq!(read(&first, began), ["Look at it: sent", &format!("One: {UNREAD}"), "Go on: sent", "Two: sent", &format!("Three: {UNREAD}")]);
        // One that waits in the process that has it now.
        assert_eq!(read(&[queue("enqueue", "Four", 11)], began), ["Four: sent"]);
        assert_eq!(read(&[queue("dequeue", "", 12), from(4, 3, "Four", "queued")], began), ["Four: sent"]);
    }

    /// A conversation that was open in two Terminals, read once both have
    /// ended: a message typed into the one says nothing of what waited in the
    /// other, which was read later.
    #[test]
    fn what_waited_in_one_terminal_and_was_read_there_is_sent_whatever_was_typed_in_another_meanwhile() {
        let queue = |operation: &str, words: &str, n: u32| format!(r#"{{"type":"queue-operation","operation":"{operation}","timestamp":"2026-12-17T10:26:{n:02}.000Z","content":"{words}"}}"#);
        let from = |n: u32, parent: u32, words: &str, source: &str| record(n, Some(parent), &format!(r#""promptSource":"{source}","type":"user","message":{{"role":"user","content":"{words}"}}"#));
        let taken = record(3, Some(2), r#""type":"attachment","attachment":{"type":"queued_command","prompt":"Taken into the turn","source_uuid":"q1","origin":{"kind":"human"}}"#);
        let lines = [
            from(1, 0, "Look at it", "typed"),
            queue("enqueue", "Taken into the turn", 1),
            queue("enqueue", "Its own turn", 2),
            queue("enqueue", "Never read", 3),
            from(2, 1, "There meanwhile", "typed"),
            queue("remove", "Taken into the turn", 4),
            taken,
            queue("dequeue", "", 5),
            from(4, 3, "Its own turn", "queued"),
            // The same words again are another message.
            queue("enqueue", "Never read", 6),
            queue("dequeue", "", 7),
            from(5, 4, "Never read", "queued"),
        ];
        let items = items(&mut Transcript::new("/tmp/orbit"), None, lines.iter().map(|line| line.as_bytes().to_vec()));
        let how = |item: &J| Some(format!("{}: {}", item.str("text")?, item.str("why").or_else(|| item.str("state"))?));
        let said: Vec<String> = items.iter().filter(|item| item.str("kind") == Some("user")).filter_map(how).collect();
        assert_eq!(said, ["Look at it: sent", "Taken into the turn: sent", &format!("Never read: {UNREAD}"), "There meanwhile: sent", "Its own turn: sent", "Never read: sent"]);
    }

    #[test]
    fn a_command_claude_answers_is_a_message_as_it_was_typed_and_one_of_claude_code_s_own_is_not() {
        let expanded = record(2, Some(1), r#""type":"user","isMeta":true,"message":{"role":"user","content":[{"type":"text","text":"Make a commit of what changed."}]}"#);
        let commit = |args: &str| says(1, None, &format!("<command-message>commit</command-message>\\n<command-name>/commit</command-name>{args}"));
        assert_eq!(told(&[commit(""), expanded.clone(), answers(3, 2, "Done.")]), ["/commit", "Done.", "1 turns"]);
        let with = commit("\\n<command-args>only the  tests </command-args>");
        assert_eq!(told(&[with.clone(), expanded]), ["/commit only the  tests", "1 turns"]);
        let model = says(1, None, "<command-name>/model</command-name>\\n            <command-message>model</command-message>\\n            <command-args>haiku</command-args>");
        assert_eq!(told(&[model]), ["0 turns"]);
        // A client's is its own.
        let mut reader = Transcript::new("/tmp/orbit");
        reader.expect("/commit   only the  tests", Vec::new(), J::obj().with("id", "i3").with("kind", "user"));
        reader.line(with.as_bytes());
        let events = reader.take();
        assert!(events.contains(&Event::Sent("i3".into())) && !events.iter().any(|event| matches!(event, Event::Set(item) if item.str("kind") == Some("user"))), "{events:?}");
    }

    #[test]
    fn what_was_pasted_is_read_as_typed() {
        let pasted = "\n\n<pasted_content id=\"4243\">\nline 1\nline 2\n</pasted_content id=\"4243\">\n";
        assert_eq!(unpaste(pasted), "line 1\nline 2");
        assert_eq!(unpaste("see <pasted_content id=\"1\">\na\n</pasted_content id=\"1\"> and b"), "see a and b");
        assert_eq!(unpaste("plain <b>"), "plain <b>");
    }

    #[test]
    fn work_in_the_background_ends_with_claudes_notice_and_the_turn_it_begins_by_itself() {
        let items = read(&[
            r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:09:43.038Z","message":{"role":"user","content":"Count the files with a sub-agent"}}"#,
            r#"{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:09:44.556Z","message":{"id":"m1","content":[{"type":"tool_use","id":"toolu_a","name":"Agent","input":{"description":"Count files in folder","prompt":"ls"}}],"stop_reason":"tool_use"}}"#,
            r#"{"type":"user","uuid":"r1","timestamp":"2026-12-16T23:09:44.600Z","message":{"role":"user","content":[{"tool_use_id":"toolu_a","type":"tool_result","content":"Async agent launched"}]},"toolUseResult":{"isAsync":true,"status":"async_launched","agentId":"x"}}"#,
            r#"{"type":"assistant","uuid":"a2","timestamp":"2026-12-16T23:09:45.500Z","message":{"id":"m2","content":[{"type":"text","text":"It runs."}],"stop_reason":"end_turn"}}"#,
            r#"{"type":"system","subtype":"turn_duration","durationMs":2518,"uuid":"s1","timestamp":"2026-12-16T23:09:45.556Z"}"#,
            r#"{"type":"user","uuid":"n1","timestamp":"2026-12-16T23:09:47.163Z","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>x</task-id>\n<tool-use-id>toolu_a</tool-use-id>\n<status>completed</status>\n<result>The folder has 2 files.</result>\n</task-notification>"}}"#,
            r#"{"type":"assistant","uuid":"a3","timestamp":"2026-12-16T23:09:48.188Z","message":{"id":"m3","content":[{"type":"text","text":"Two files."}],"stop_reason":"end_turn"}}"#,
        ]);
        let text: Vec<String> = items.iter().map(J::text).collect();
        let step = text.iter().find(|t| t.contains(r#""id":"toolu_a""#)).unwrap();
        assert!(step.contains(r#""state":"done""#) && step.contains(r#""background":true"#) && step.contains(r#""out":"The folder has 2 files.""#), "{step}");
        assert!(step.contains(r#""ms":2607"#), "{step}");
        let own = text.iter().find(|t| t.contains(r#""id":"t-n1""#)).unwrap();
        assert!(own.contains(r#""end":"done""#), "{own}");
        assert!(text.iter().any(|t| t.contains(r#""text":"Two files.","turn":"t-n1""#)), "{text:#?}");
        assert!(!text.iter().any(|t| t.contains("task-notification")), "{text:#?}");
    }

    /// Records as Claude Code writes them while it works: what it calls, what
    /// came of that, and a notice as it comes in, `at` so many seconds.
    fn at(at: u32) -> String {
        format!("2026-12-16T23:{:02}:{:02}.000Z", 10 + at / 60, at % 60)
    }

    fn calls(id: &str, when: u32, name: &str, input: &str) -> String {
        format!(r#"{{"type":"assistant","uuid":"a-{id}","timestamp":"{}","message":{{"id":"m-{id}","content":[{{"type":"tool_use","id":"{id}","name":"{name}","input":{input}}}],"stop_reason":"tool_use"}}}}"#, at(when))
    }

    fn came(id: &str, when: u32, result: &str) -> String {
        format!(r#"{{"type":"user","uuid":"r-{id}","timestamp":"{}","message":{{"role":"user","content":[{{"tool_use_id":"{id}","type":"tool_result","content":"Told."}}]}},"toolUseResult":{result}}}"#, at(when))
    }

    fn hears(when: u32, notice: &str) -> String {
        format!(r#"{{"type":"queue-operation","operation":"enqueue","timestamp":"{}","content":"<task-notification>\\n{notice}\\n</task-notification>"}}"#, at(when))
    }

    const ASKS: &str = r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:10:00.000Z","message":{"role":"user","content":"Go"}}"#;

    /// Each step as `id verb title "what" state seconds`.
    fn steps(items: &[J]) -> Vec<String> {
        let seconds = |item: &J| item.num("ms").map_or("-".to_owned(), |ms| format!("{}", ms / 1000.0));
        items.iter().filter(|item| item.str("kind") == Some("step")).map(|item| [item.str("id").unwrap(), item.str("title").unwrap(), item.str("about").or_else(|| item.str("what")).unwrap(), item.str("state").unwrap(), &seconds(item)].join("|")).collect()
    }

    /// The steps as the lines leave them, with nobody to say more.
    fn standing(lines: &[String]) -> Vec<String> {
        let mut reader = Transcript::new("/tmp/orbit");
        let mut ended = Ended::default();
        for line in lines {
            reader.line(line.as_bytes());
        }
        ended.take(reader.take());
        steps(&ended.items())
    }

    #[test]
    fn work_in_the_background_ends_as_claude_hears_of_it_while_it_works() {
        let begun = [
            ASKS.to_owned(),
            calls("t1", 1, "Bash", r#"{"command":"make","description":"Build the\n  whole thing","run_in_background":true}"#),
            came("t1", 2, r#"{"stdout":"","backgroundTaskId":"b1"}"#),
            calls("t2", 3, "Bash", r#"{"command":"make watch"}"#),
            came("t2", 4, r#"{"stdout":"","backgroundTaskId":"b2"}"#),
        ];
        let then = |lines: &[String]| standing(&[&begun[..], lines].concat());
        assert_eq!(then(&[]), ["t1|Running|Build the whole thing|doing|-", "t2|Running|make watch|doing|-"]);
        // While it works it reads the notice later, and both are written down.
        let notice = "<task-id>b1</task-id>\\n<tool-use-id>t1</tool-use-id>\\n<status>failed</status>\\n<summary>Background command failed with exit code 3</summary>";
        let taken = format!(r#"{{"parentUuid":"r-t2","isSidechain":false,"attachment":{{"type":"queued_command","prompt":"<task-notification>\\n{notice}\\n</task-notification>","origin":{{"kind":"task-notification"}}}},"type":"attachment","uuid":"n1","timestamp":"{}"}}"#, at(30));
        assert_eq!(then(&[hears(21, notice), taken.clone()]), ["t1|Ran|Build the whole thing|failed|20", "t2|Running|make watch|doing|-"]);
        // One that writes down only what it reads.
        assert_eq!(then(&[calls("t3", 30, "Read", r#"{"file_path":"/tmp/orbit/a.rs"}"#), taken])[0], "t1|Ran|Build the whole thing|failed|29");
        // Of one it stopped itself Claude hears nothing more, and the notice
        // of a sub-agent's own command is none of these.
        let other = hears(8, "<task-id>b9</task-id>\\n<tool-use-id>elsewhere</tool-use-id>\\n<status>completed</status>");
        assert_eq!(then(&[other, calls("t3", 10, "TaskStop", r#"{"task_id":"b2"}"#), came("t3", 11, r#"{"message":"Successfully stopped task: b2 (make watch)","task_id":"b2"}"#)]), ["t1|Running|Build the whole thing|doing|-", "t2|Ran|make watch|stopped|8", "t3|Stopped a task|make watch|done|1"]);
        // It is told again as the conversation is compacted.
        assert_eq!(then(&[r#"{"parentUuid":"r-t2","isSidechain":false,"attachment":{"type":"task_status","taskId":"b2","status":"completed","taskType":"local_bash"},"type":"attachment","uuid":"n1","timestamp":"2026-12-16T23:10:13.000Z"}"#.to_owned()])[1], "t2|Ran|make watch|done|10");
        // What a process ran went with it.
        let mut reader = Transcript::new("/tmp/orbit");
        begun.iter().for_each(|line| reader.line(line.as_bytes()));
        reader.take();
        reader.outlived(iso_ms(&at(3)).unwrap());
        let mut ended = Ended::default();
        ended.take(reader.take());
        assert_eq!(steps(&ended.items()), ["t1|Ran|Build the whole thing|stopped|2"]);
        assert_eq!(steps(&read(&begun.iter().map(String::as_str).collect::<Vec<_>>())), ["t1|Ran|Build the whole thing|stopped|3", "t2|Ran|make watch|stopped|1"]);
    }

    /// A record of `what` is at its beginning, `at` so many seconds.
    fn wrote(uuid: &str, when: u32, rest: &str) -> String {
        format!(r#"{{"uuid":"{uuid}","timestamp":"{}",{rest}}}"#, at(when))
    }

    #[test]
    fn a_turn_claude_begins_by_itself_says_why_and_what_other_agents_write_to_it_is_told() {
        let says = |uuid: &str, when: u32| wrote(uuid, when, r#""type":"assistant","message":{"id":"m","content":[{"type":"text","text":"So it is."}],"stop_reason":"end_turn"}"#);
        let peer = |name: &str, more: &str, body: &str| format!(r#""origin":{{"kind":"peer","from":"x","name":"{name}","body":"{body}"{more}}}"#);
        let lines = [
            ASKS.to_owned(),
            calls("t1", 1, "Agent", r#"{"description":"Look at the parser","prompt":"look"}"#),
            came("t1", 2, r#"{"isAsync":true,"status":"async_launched","agentId":"x"}"#),
            wrote("p1", 3, &format!(r#""type":"attachment","attachment":{{"type":"queued_command","prompt":"<agent-message from=\"x\">\nHalf **done**.\n</agent-message>",{}}}"#, peer("general-purpose", r#","senderTaskId":"x""#, "Half **done**."))),
            says("a1", 4),
            wrote("p2", 5, &format!(r#""type":"user","isMeta":true,"promptSource":"system",{},"message":{{"role":"user","content":"Another Claude session sent a message:\nThe disk is full."}}"#, peer("Tidy  up", "", "The disk is full."))),
            says("a2", 6),
            hears(7, "<task-id>x</task-id>\\n<status>completed</status>"),
            wrote("n1", 7, r#""type":"user","promptSource":"system","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>x</task-id>\n<status>completed</status>\n<summary>Agent \"Look at the parser\" finished</summary>\n</task-notification>"}"#),
            says("a3", 8),
            wrote("n2", 9, r#""type":"user","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>w</task-id>\n<summary>Monitor event: \"the \"live\" log\"</summary>\n<event>signed in</event>\n</task-notification>"}"#),
            says("a4", 10),
            wrote("n3", 11, r#""type":"user","isMeta":true,"origin":{"kind":"auto-continuation"},"message":{"role":"user","content":"Your usage limit has reset. Continue."}"#),
            wrote("i1", 12, r#""type":"system","subtype":"informational","level":"warning","content":"Usage limit reached"}"#.trim_end_matches('}')),
            says("a5", 13),
            wrote("n4", 13, r#""type":"user","isMeta":true,"message":{"role":"user","content":"Stop hook feedback:\n[tests]: They fail."}"#),
            says("a6", 14),
            // Of one that began where nobody looked, its kind alone is known.
            wrote("p3", 14, &format!(r#""type":"user","isMeta":true,"promptSource":"system",{},"message":{{"role":"user","content":"x"}}"#, peer("general-purpose", r#","senderTaskId":"y""#, "Done."))),
            says("a7", 14),
            wrote("i2", 14, r#""type":"system","subtype":"away_summary","content":"All of it is done. (turn off recaps in /config)""#),
        ];
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        let shown = |item: &J| [item.str("kind"), item.str("title").or_else(|| item.str("text")), item.str("what"), item.str("turn").or_else(|| item.str("in"))].iter().flatten().copied().collect::<Vec<_>>().join("|");
        let told: Vec<String> = items.iter().filter(|item| item.str("text") != Some("So it is.")).map(shown).collect();
        assert_eq!(
            told,
            [
                "user|Go",
                "turn",
                "step|Asked a sub-agent|Look at the parser|t-u1",
                "step|Message from a sub-agent|Look at the parser|t-u1",
                "text|Half **done**.|t-u1",
                "note|“Tidy up” sent a message.",
                "turn",
                "step|Message from another agent|Tidy up|t-p2",
                "text|The disk is full.|t-p2",
                "note|“Look at the parser” ended.",
                "turn",
                "note|News of “the \"live\" log”.",
                "turn",
                "note|The usage limit was over, so it went on by itself.",
                "turn",
                "note|Usage limit reached|t-n3",
                "note|A hook asked it to go on.",
                "turn",
                "note|A sub-agent sent a message.",
                "turn",
                "step|Message from a sub-agent||t-p3",
                "text|Done.|t-p3",
                "note|Recap: All of it is done.",
            ]
        );
        assert!(items.iter().any(|item| item.str("in") == Some("p-p1")) && items.iter().any(|item| item.str("tone") == Some("warn")));
    }

    #[test]
    fn what_begins_with_a_tag_is_told_where_the_person_typed_it() {
        let typed = |uuid: &str, words: &str, more: &str| wrote(uuid, 1, &format!(r#""type":"user",{more}"message":{{"role":"user","content":"{words}"}}"#));
        let human = r#""promptSource":"typed","origin":{"kind":"human"},"#;
        let taken = |uuid: &str, words: &str| wrote(uuid, 2, &format!(r#""type":"attachment","attachment":{{"type":"queued_command","prompt":"{words}"}}"#));
        let lines = [
            typed("u1", "<div> is not closed here", human),
            typed("u2", "<local-command-stdout>Set model</local-command-stdout>", human),
            typed("u3", "<ide_opened_file>a.rs</ide_opened_file>", ""),
            typed("u4", "<b> of before", ""),
            typed("u5", r#"<pasted_content id=\"1\">\n<?xml version=\"1.0\"?>\n</pasted_content id=\"1\"> what is this"#, human),
            taken("q1", r"<task-notification>\n<task-id>x</task-id>\n</task-notification>"),
            taken("q2", "<p> goes on, too"),
        ];
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        let said: Vec<&str> = items.iter().filter(|item| item.str("kind") == Some("user")).filter_map(|item| item.str("text")).collect();
        assert_eq!(said, ["<div> is not closed here", "<?xml version=\"1.0\"?> what is this", "<p> goes on, too"]);
    }

    #[test]
    fn a_monitor_goes_on_until_its_time_is_over() {
        let begun = [ASKS.to_owned(), calls("t1", 1, "Monitor", r#"{"command":"tail -f log","description":"what the log says","timeout_ms":60000}"#), came("t1", 2, r#"{"taskId":"w1","timeoutMs":60000,"persistent":false}"#)];
        let saw = |when: u32, words: &str| hears(when, &format!("<task-id>w1</task-id>\\n<summary>Monitor event: \\\"what the log says\\\"</summary>\\n<event>{words}</event>"));
        assert_eq!(standing(&[&begun[..], &[saw(20, "signed in")]].concat()), ["t1|Watching|what the log says|doing|-"]);
        assert_eq!(standing(&[&begun[..], &[saw(20, "signed in"), saw(62, "[Monitor expired after 1m with 1 event delivered.]")]].concat()), ["t1|Watched|what the log says|done|61"]);
    }

    #[test]
    fn a_sub_agent_that_is_told_more_works_again_whoever_told_it() {
        let ended = |when: u32, by: &str, report: &str| hears(when, &format!("<task-id>helper</task-id>\\n<tool-use-id>{by}</tool-use-id>\\n<status>completed</status>\\n<summary>Agent finished</summary>\\n<result>{report}</result>"));
        let mut lines = vec![ASKS.to_owned(), calls("t1", 1, "Agent", r#"{"description":"Rooms","prompt":"Look"}"#), came("t1", 2, r#"{"isAsync":true,"status":"async_launched","agentId":"helper"}"#)];
        // Told something while it works: a message, and no more.
        lines.extend([calls("t2", 5, "SendMessage", r#"{"to":"helper","summary":"Facts about the zone","message":"There is one."}"#), came("t2", 6, r#"{"success":true,"message":"Message queued for delivery"}"#)]);
        assert_eq!(standing(&lines), ["t1|Asking a sub-agent|Rooms|doing|-", "t2|Sent a message|Facts about the zone|done|1"]);
        lines.push(ended(11, "t1", "Two rooms."));
        // As it had stopped: what it does from here on is asked by this one.
        lines.extend([calls("t3", 20, "SendMessage", r#"{"to":"helper","summary":"Build them","message":"Now build."}"#), came("t3", 21, r#"{"success":true,"message":"Resuming agent helper","resumedAgentId":"helper"}"#)]);
        assert_eq!(standing(&lines), ["t1|Asked a sub-agent|Rooms|done|10", "t2|Sent a message|Facts about the zone|done|1", "t3|Asking a sub-agent|Build them|doing|-"]);
        lines.push(ended(50, "t3", "Built."));
        assert_eq!(standing(&lines)[2], "t3|Asked a sub-agent|Build them|done|30");
        // Another sub-agent wrote to it, and that one's call is not here.
        lines.push(hears(60, "<task-id>helper</task-id>\\n<summary>Agent \\\"Rooms\\\" is working again: another agent sent it a message after it had stopped</summary>\\n<note>Nothing is needed from you.</note>"));
        assert_eq!(standing(&lines)[2], "t3|Asking a sub-agent|Build them|doing|-");
        lines.push(ended(75, "elsewhere", "Mended."));
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(steps(&items)[2], "t3|Asked a sub-agent|Build them|done|15");
        assert_eq!(items.iter().filter_map(|item| item.str("out")).collect::<Vec<_>>(), ["Two rooms.", "There is one.", "Mended."]);
    }

    /// Claude Code writes a notice down as it comes in and once more as Claude
    /// reads it, which may have given the sub-agent more to do by then.
    #[test]
    fn a_notice_heard_again_says_nothing_of_what_the_sub_agent_was_asked_since() {
        let notice = |when: u32, by: &str, summary: &str, report: &str| hears(when, &format!("<task-id>helper</task-id>\\n<tool-use-id>{by}</tool-use-id>\\n<status>completed</status>\\n<summary>Agent \\\"Rooms\\\" {summary}</summary>\\n<result>{report}</result>"));
        let waits = "is waiting on its own background work";
        let mut lines = vec![ASKS.to_owned(), calls("t1", 1, "Agent", r#"{"description":"Rooms","prompt":"Look"}"#), came("t1", 2, r#"{"isAsync":true,"status":"async_launched","agentId":"helper"}"#), notice(11, "t1", "finished", "Two rooms.")];
        lines.extend([calls("t2", 12, "SendMessage", r#"{"to":"helper","summary":"Build them","message":"Now build."}"#), came("t2", 13, r#"{"success":true,"message":"Resuming agent helper","resumedAgentId":"helper"}"#)]);
        lines.push(wrote("a1", 13, r#""type":"assistant","message":{"id":"m","content":[{"type":"text","text":"It builds."}],"stop_reason":"end_turn"}"#));
        lines.push(wrote("n1", 14, r#""type":"user","origin":{"kind":"task-notification"},"message":{"role":"user","content":"<task-notification>\n<task-id>helper</task-id>\n<tool-use-id>t1</tool-use-id>\n<status>completed</status>\n<summary>Agent \"Rooms\" finished</summary>\n<result>Two rooms.</result>\n</task-notification>"}"#));
        assert_eq!(standing(&lines), ["t1|Asked a sub-agent|Rooms|done|10", "t2|Asking a sub-agent|Build them|doing|-"]);
        // Nor does it end the wait of the later one.
        lines.extend([notice(32, "t2", waits, "One is built."), notice(33, "t1", "finished", "Two rooms.")]);
        assert_eq!(standing(&lines)[1], "t2|Asked a sub-agent|Build them|done|20");
        lines.push(notice(52, "t2", "finished", "Both are built."));
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(steps(&items), ["t1|Asked a sub-agent|Rooms|done|10", "t2|Asked a sub-agent|Build them|done|40"]);
        assert_eq!(items.iter().filter_map(|item| item.str("out")).collect::<Vec<_>>(), ["Two rooms.", "Both are built."]);
        assert_eq!(items.iter().filter(|item| item.str("kind") == Some("note")).filter_map(|item| item.str("text")).collect::<Vec<_>>(), ["“Rooms” ended."]);
    }

    #[test]
    fn the_tasks_claude_keeps_a_list_of_are_the_plan_of_each_turn_until_all_are_done() {
        let task = |id: &str, when: u32, name: &str| [calls(id, when, "TaskCreate", &format!(r#"{{"subject":"{name}","activeForm":"{name}ing"}}"#)), came(id, when, &format!(r#"{{"task":{{"id":"{id}","subject":"{name}"}}}}"#))];
        let turn = |id: &str, when: u32, input: &str| [calls(id, when, "TaskUpdate", input), came(id, when, r#"{"success":true}"#)];
        let mut lines = vec![ASKS.to_owned()];
        lines.extend([task("1", 1, "Read"), task("2", 2, "Build"), task("3", 3, "Tell")].concat());
        lines.extend([turn("4", 4, r#"{"taskId":"1","status":"completed"}"#), turn("5", 5, r#"{"taskId":"2","status":"in_progress","subject":"Build it"}"#), turn("6", 6, r#"{"taskId":"3","status":"deleted"}"#)].concat());
        lines.push(r#"{"type":"user","uuid":"u2","timestamp":"2026-12-16T23:11:00.000Z","message":{"role":"user","content":"Go on"}}"#.into());
        lines.extend(turn("7", 70, r#"{"taskId":"2","status":"completed","activeForm":""}"#));
        lines.push(r#"{"type":"user","uuid":"u3","timestamp":"2026-12-16T23:12:00.000Z","message":{"role":"user","content":"And more"}}"#.into());
        lines.extend(task("1", 130, "Rest"));
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(steps(&items), Vec::<String>::new());
        let plans: Vec<String> = items.iter().filter(|item| item.str("kind") == Some("plan")).map(|plan| format!("{} {}", plan.str("turn").unwrap(), plan.arr("steps").iter().map(|step| format!("{} {}", step.str("does").or(step.str("text")).unwrap(), step.str("state").unwrap())).collect::<Vec<_>>().join(", "))).collect();
        assert_eq!(plans, ["t-u1 Reading done, Building doing", "t-u2 Reading done, Build it done", "t-u3 Resting next"]);
    }
}
