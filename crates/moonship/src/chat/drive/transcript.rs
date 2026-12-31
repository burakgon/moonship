//! Claude Code's own transcript of a conversation, `<session>.jsonl`, read
//! line by line as a chat's items: for a conversation that goes on in a
//! Terminal, followed as it grows, or read once to go on with it as a chat.
//! Claude writes each block of its answer as a record of its own once the
//! block is whole, a tool's result once it ran, and the end of a turn.
use super::Event;
use super::goal;
use super::claude::{answered_card, filler, iso_ms, output_of, says, step_end, told_mode, tools};
use super::live::Runs;
use crate::chat::failed::Kind;
use crate::chat::given::GIVEN;
use crate::chat::js::J;
use crate::chat::pictures::{self, Book, Place};
use crate::chat::ran::{ENDED, HERE, PART, TAME};
use crate::chat::visuals::apps::Call;
use crate::chat::talk::{ACCESS, AHEAD_OF, READ, RECORD, WAITED, now::WROTE, width};
use std::collections::HashMap;

mod called;
mod flow;
mod typed;
mod lost;
use flow::{Flow, Row};
use typed::{Said, Typed};
pub use typed::STOPPED;

/// A turn that runs: its item's id, when it began, the most Claude Code
/// might do unasked in it, and the record it begins with, where its id does
/// not tell that.
#[derive(Debug)]
struct Turn {
    id: String,
    began: f64,
    access: Option<&'static str>,
    record: Option<String>,
}

/// What a mode of Claude Code's lets it do unasked, in Moonship's words;
/// none for the others, as that which plans and changes nothing.
fn access_of(mode: &str) -> Option<&'static str> {
    [("default", "ask"), ("acceptEdits", "edits"), ("auto", "auto"), ("bypassPermissions", "full")].iter().find(|(name, _)| *name == mode).map(|(_, access)| *access)
}

impl Turn {
    fn item(&self) -> J {
        let mut item = J::obj().with("id", self.id.as_str()).with("kind", "turn").with("began", self.began);
        if let Some(access) = self.access {
            item.set(ACCESS, access);
        }
        if let Some(record) = &self.record {
            item.set(RECORD, record.as_str());
        }
        item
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

#[derive(Debug, Default)]
pub struct Transcript {
    folder: String,
    events: Vec<Event>,
    /// What Claude Code's mod tells of the turn that runs before the
    /// transcript has it.
    flow: Flow,
    /// The parts of answers that go by the item they were written as, by the
    /// transcript's own name for them.
    flowed: HashMap<String, String>,
    /// A line the person ran with `!`, until its output is written down:
    /// its step's id, the line, and when (0.29).
    bash: Option<(String, String, f64)>,
    turn: Option<Turn>,
    /// The message typed last and its turn, while the transcript has neither;
    /// and the one that has told last.
    coming: Option<Typed>,
    said: Option<Said>,
    /// The message that ended the last turn and that turn: what more of
    /// that message comes belongs to it.
    ended: Option<(String, String)>,
    steps: HashMap<String, Open>,
    /// The commands that began: with Moonship's mod in it, Claude Code writes
    /// down the call of one some three seconds after that alone.
    started: HashMap<String, Runs>,
    /// Sub-agents that ended, by Claude's name for them: a message sets one
    /// to work again. And what each is called.
    rested: HashMap<String, (String, Open)>,
    /// What Claude Code said of to have stopped it, by the same name, each as
    /// it is in `lost::Work`: all that it stops as it ends itself is among them.
    stopped: HashMap<String, lost::Work>,
    /// The note of what ended with Claude Code's program, and all it names,
    /// until a turn begins.
    losing: Option<(String, Vec<lost::Work>)>,
    /// What each sub-agent was begun for, by the same name: what it writes to
    /// Claude is told as from that.
    begun: HashMap<String, String>,
    /// What is told of each on its steps, and these with when each began: one
    /// that was set to work again has several.
    known: HashMap<String, (J, Vec<(String, f64)>)>,
    /// This is the record of a sub-agent, which nobody typed anything into: all
    /// lines of it are its own.
    pub side: bool,
    /// Which model answered last.
    answers: says::Answers,
    /// Its last line said that it failed.
    broke: bool,
    /// The last line could not be read.
    torn: bool,
    /// The tasks Claude keeps a list of, and the calls about them that wait
    /// for their result.
    tasked: tools::Tasks,
    listed: HashMap<String, (String, J)>,
    /// What the person typed while Claude worked, told already, until
    /// Claude takes it.
    queued: Vec<Queued>,
    /// It is all taken back from the chat (0.55): what a client sent waits
    /// there again.
    pub recalls: bool,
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
    /// they tell of the same items ([`Transcript::anew`]). So do the turns
    /// told as their messages were typed, by the name they would have.
    names: HashMap<String, J>,
    /// How many messages of the person there were, after which of them each
    /// record comes, by its id, and after which each item was made: one that
    /// goes on from an earlier record than the last leaves out what came
    /// since, sent by mistake or gone back over.
    messages: usize,
    now: usize,
    after: HashMap<u64, usize>,
    made: HashMap<String, usize>,
    /// The lines read, which each record is of them by its id, and at which of
    /// them each item was made: where the conversation was gone back in by its
    /// own program (`rewound`), all goes that was made since the record it goes
    /// on from, also within a turn.
    lines: usize,
    rows: HashMap<u64, usize>,
    made_at: HashMap<String, usize>,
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
    /// What the conversation is called.
    pub called: called::Called,
    /// The goal it works for (0.53).
    pub goal: Option<goal::Goal>,
    /// When it was told last that compacting came to nothing: heard of it in
    /// two ways it is said once.
    uncompacted: Option<f64>,
    /// How full it was when Claude Code last compacted it by itself: the
    /// transcript tells no other size.
    pub room: Option<f64>,
    /// Steps keep no output nor diff: the older part of a long conversation.
    pub lean: bool,
    /// When the last record was written.
    pub last: f64,
    /// When the last was written of what Claude works on: none of what Claude
    /// Code writes by itself as it opens a conversation again.
    pub worked: f64,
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

/// What stands where a part of the record is no whole one.
const TORN: &str = "A part of this conversation could not be read.";
/// What begins the lines Claude Code writes down of what Moonship's mod did
/// ("moonship: cleared the conversation"): its name.
const OUR_MOD: &str = "moonship: ";
/// How a line begins that says that a command began.
const STARTED: &[u8] = b"{\"type\":\"call-started\"";
/// And one that names the last message, which may say that the conversation was
/// gone back in.
const WENT_BACK: &[u8] = b"{\"type\":\"last-prompt\"";

/// Why a message that Claude Code had taken was never read: what waits in it
/// goes with its process, and one that goes on with the conversation knows
/// nothing of it.
pub const UNREAD: &str = "Claude Code ended before it read this.";

/// What Claude puts before the words the person gave with a no.
const REFUSED: &str = "The user doesn't want to proceed with this tool use.";
const INSTEAD: &str = "the user said:\n";

/// What Claude reads of a tool it was not let use, with the `words` that the
/// person said to do instead: as Claude Code says it of those given at its
/// dialog, so that its record tells whose they are.
pub(super) fn instead(words: &str) -> String {
    format!("{REFUSED} To tell you how to proceed, {INSTEAD}{words}")
}

/// Whether a tool's result says that nobody knows of its end: the program that
/// ran it ended first, and the next one to open the conversation gives it this
/// one by itself (2.1.358).
fn cut_off(record: &J) -> bool {
    record.str("toolCallEnded") == Some("end_unknown")
}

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

/// A command as typed, `/name` and what came with it, and whether Claude
/// answers it: Claude Code writes down those of its own in another way, but
/// for `/goal`, which begins a turn as well.
fn command(words: &str) -> Option<(String, bool)> {
    let name = words.starts_with("<command-").then(|| tag(words, "command-name"))??;
    let typed = spaced(&format!("{name} {}", tag(words, "command-args").unwrap_or_default()));
    let answers = words.starts_with("<command-message>") || typed.starts_with("/goal ");
    Some((typed, answers))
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
        // What was typed last is not in this one: it goes on to the next, with
        // what is told of its turn.
        let gone = if self.coming.is_some() { Vec::new() } else { self.flow.forgotten() };
        let mut next = Transcript {
            coming: self.coming.take(),
            flow: std::mem::take(&mut self.flow),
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
        };
        next.goes(gone);
        next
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
    /// before they are parsed. The lines of a sub-agent are none of the
    /// conversation's, but of its own record (`side`) they are all.
    pub fn wanted(line: &[u8], side: bool) -> bool {
        let head = &line[..line.len().min(192)];
        if let Some(rest) = head.strip_prefix(b"{\"type\":\"") {
            return [&b"user\""[..], b"assistant\"", b"system\"", b"queue-operation\""].iter().any(|kind| rest.starts_with(kind));
        }
        if let Some(at) = find(head, b"\"attachment\":{\"type\":\"") {
            return [&b"queued_command\""[..], b"plan_mode\"", b"task_status\"", b"goal_status\""].iter().any(|kind| head[at + 22..].starts_with(kind));
        }
        side || find(head, b"\"isSidechain\":true").is_none()
    }

    /// One line of the transcript.
    pub fn line(&mut self, line: &[u8]) {
        self.lines += 1;
        if !Self::wanted(line, self.side) {
            self.called.line(line);
            if line.starts_with(WENT_BACK) {
                return self.went_back(line);
            }
            if !self.lean && line.starts_with(STARTED) {
                self.starts(line);
            }
            return self.passed(line);
        }
        let Some(record) = std::str::from_utf8(line).ok().and_then(J::parse_agent) else { return self.torn_here(line) };
        self.torn = false;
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
            Some("attachment") => self.attachment(&record, when),
            _ => {}
        }
        // The message that begins a turn tells the mode of that one.
        self.widened();
        let after = if self.messages == messages { self.comes_after(&record) } else { self.now };
        for event in &mut self.events[before..] {
            if let Event::Set(item) = event
                && let Some(id) = item.str("id").map(str::to_owned)
                && !self.made.contains_key(&id)
            {
                self.flow.followed(&id);
                // A message of the person's stays where they wrote it, under
                // the words that were being written then.
                let first = if item.str("kind") == Some("user") { self.coming.as_ref().filter(|typed| when < typed.when).map(|typed| typed.id.as_str()) } else { self.flow.before(when) };
                if let Some(first) = first {
                    item.set(AHEAD_OF, first);
                }
                self.made_at.insert(id.clone(), self.lines);
                self.made.insert(id, after);
            }
        }
        if let Some(uuid) = record.str("uuid") {
            self.after.insert(mark(uuid.as_bytes()), after);
            self.rows.insert(mark(uuid.as_bytes()), self.lines);
        }
        self.tell_flow();
    }

    /// A line that names the last message, as each prompt leaves one. Where the
    /// conversation was gone back in inside the program that has it (0.55), it
    /// says so, and the record it goes on from: what came after that is not in it
    /// any more, though it stands in the file.
    fn went_back(&mut self, line: &[u8]) {
        let Some(record) = std::str::from_utf8(line).ok().and_then(J::parse_agent).filter(|record| record.flag("rewound")) else { return };
        let (row, from) = match record.str("leafUuid").map(|leaf| mark(leaf.as_bytes())) {
            Some(leaf) => match (self.rows.get(&leaf), self.after.get(&leaf)) {
                (Some(row), Some(from)) => (*row, *from),
                // Of what this reader has not read.
                _ => return,
            },
            None => (0, 0),
        };
        let gone = self.made.keys().filter(|id| self.made_at.get(*id).is_none_or(|at| *at > row) && (from == 0 || self.made[*id] >= from)).cloned().collect();
        self.goes_from_here(gone);
        self.now = from;
    }

    /// The items `gone` are not in the conversation any more.
    fn goes_from_here(&mut self, mut gone: Vec<String>) {
        if gone.is_empty() {
            return;
        }
        gone.sort_unstable();
        let is = |id: &str| gone.binary_search_by(|one| one.as_str().cmp(id)).is_ok();
        self.made.retain(|id, _| !is(id));
        self.made_at.retain(|id, _| !is(id));
        self.turn.take_if(|turn| is(&turn.id));
        self.ended.take_if(|(_, turn)| is(turn));
        self.steps.retain(|id, _| !is(id));
        for queued in [&mut self.queued, &mut self.absorbed, &mut self.lost] {
            queued.retain(|queued| queued.ours || !queued.item.str("id").is_some_and(is));
        }
        self.events.push(Event::Gone(gone));
    }

    /// A command began that Claude called.
    fn starts(&mut self, line: &[u8]) {
        let Some(began) = std::str::from_utf8(line).ok().and_then(J::parse_agent) else { return };
        let command = began.get("input").and_then(|input| input.str("command")).filter(|_| began.str("name") == Some("Bash"));
        if let (Some(step), Some(command)) = (began.str("toolUseId").filter(|step| !self.steps.contains_key(*step)), command) {
            let at = began.str("timestamp").and_then(iso_ms).unwrap_or(self.last);
            self.started.insert(step.to_owned(), Runs { step: step.to_owned(), command: command.to_owned(), began: at, file: None });
        }
    }

    /// A line of the conversation that is no whole record, as where the disk was
    /// full or the computer lost its power: that something is missing is said in
    /// its place (0.52), once for all that stand together. What Claude Code wrote
    /// behind it, begun again, stands in the same line and is read.
    fn torn_here(&mut self, line: &[u8]) {
        if !std::mem::replace(&mut self.torn, true) {
            let id = format!("torn-{:x}", mark(line));
            self.made.insert(id.clone(), self.now);
            let note = J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("text", TORN).with("of", "torn");
            self.set(match self.turn_id() {
                Some(turn) => note.with("turn", turn),
                None => note,
            });
        }
        let (begins, mut from) = (b"{\"parentUuid\":", 1);
        while let Some(at) = line.get(from..).and_then(|rest| find(rest, begins)) {
            from += at;
            if std::str::from_utf8(&line[from..]).ok().and_then(J::parse_agent).is_some() {
                return self.line(&line[from..]);
            }
            from += 1;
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
            self.rows.insert(mark(uuid), self.lines);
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
            let gone = self.made.iter().filter(|(_, after)| **after > from).map(|(id, _)| id.clone()).collect();
            self.goes_from_here(gone);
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

    /// Whether the model is what the turn waits for: no tool runs in it.
    pub fn waits_for_answer(&self) -> bool {
        self.steps.values().all(|step| step.behind) && self.asked.is_empty()
    }

    /// A client's message `item`, typed into the Terminal as `words`, the
    /// paths of `files` among them: what Claude makes of it is told of that
    /// item.
    pub fn expect(&mut self, words: &str, files: Vec<String>, item: J) {
        self.ours.push(Ours { words: spaced(&same(&without(words, &files))), files, item: item.with("state", "sent"), sent: false, doubted: false });
    }

    /// Whether what is written now is the answer to request `at`.
    pub fn flows_at(&self, at: &str) -> bool {
        self.flow.at() == at
    }

    /// The answer to request `at` is what is written from here on: it began
    /// at `began`.
    pub fn answers(&mut self, at: &str, began: f64) {
        self.flow.begins(at, Some(began));
        self.tell_flow();
    }

    /// The next pieces of the answer to request `at`, heard at `now`: `[part,
    /// words]`, of a thought `[part, words, "thought"]`, of a tool `[part,
    /// {"id", "name", "input"}]` with as much of its input as is there, `[]`
    /// at the end.
    pub fn flows(&mut self, at: &str, pieces: &[J], now: f64) {
        let gone = self.flow.takes(at, pieces, now);
        self.goes(gone);
        self.tell_flow();
    }

    /// What is written and was not told yet, once the turn it is of is there.
    fn tell_flow(&mut self) {
        let turn = self.turn.as_ref().map(|turn| turn.id.as_str());
        let ahead = self.coming.as_ref().map(|typed| (typed.when, typed.turn.id.as_str()));
        let told = self.flow.tell(turn, ahead, &self.folder, |id| self.made.contains_key(id));
        self.events.extend(told);
    }

    /// What was told and does not stand goes.
    fn goes(&mut self, gone: Vec<String>) {
        if !gone.is_empty() {
            self.events.push(Event::Gone(gone));
        }
    }

    /// The chat has item `id` since `now`, which the transcript does not
    /// tell, or not yet: what that wrote down before stands before it, also
    /// where it is read only later.
    pub fn stands(&mut self, id: &str, now: f64) {
        self.flow.stands(id, now);
    }

    /// Whether the client's message `id` went is not known.
    pub fn doubt(&mut self, id: &str) {
        self.ours.iter_mut().filter(|ours| ours.item.str("id") == Some(id)).for_each(|ours| ours.doubted = true);
    }

    /// The client's message whose words these are, told sent once: its item,
    /// which record `name` goes by from now on. One that may have gone is
    /// meant where no other has the same words.
    fn claim(&mut self, words: &str, name: &str, keep: bool) -> Option<J> {
        let at = self.meant(words)?;
        Some(self.claimed(at, name, keep))
    }

    /// Where the client's message is whose words these are.
    fn meant(&self, words: &str) -> Option<usize> {
        self.ours.iter().position(|ours| !ours.doubted && ours.is(words)).or_else(|| self.ours.iter().position(|ours| ours.is(words)))
    }

    /// The client's message `at` there is what record `name` tells of.
    fn claimed(&mut self, at: usize, name: &str, keep: bool) -> J {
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
        item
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

    /// The turn that runs: the one whose message was typed last, or as far as
    /// the transcript tells.
    pub fn turn(&self) -> Option<String> {
        self.coming.as_ref().map(|typed| typed.turn.id.clone()).or_else(|| self.turn_id())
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
        // What is written now is of the turn that is over, but where the next
        // was begun.
        if self.coming.is_none() {
            self.flow.rests();
        }
        self.tell_flow();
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
        match self.turn() {
            Some(turn) => item.with("turn", turn),
            None => item,
        }
    }

    fn turn_id(&self) -> Option<String> {
        self.turn.as_ref().map(|t| t.id.clone())
    }

    /// A turn begins with the record that `id` names: the one that was told as
    /// its message was typed, where one was.
    fn begin(&mut self, id: String, when: f64) {
        self.tasked.turns();
        let told = self.names.get(&id).and_then(|turn| turn.str("id")).map(str::to_owned);
        let record = told.as_ref().and_then(|_| id.strip_prefix("t-")).map(str::to_owned);
        let turn = Turn { id: told.unwrap_or(id), began: when, access: self.mode.as_deref().and_then(access_of), record };
        self.worked = self.worked.max(when);
        self.set(self.stood(turn.item()));
        self.turn = Some(turn);
        (self.ended, self.losing) = (None, None);
        self.goal = self.goal.take().filter(|goal| !goal.is_met());
        self.flow.starts(when);
    }

    /// The item of a turn, with where Claude Code's shell stands.
    fn stood(&self, item: J) -> J {
        match &self.cwd {
            Some(cwd) => item.with(HERE, cwd.as_str()),
            None => item,
        }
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
        self.ends(how, None, when, ms);
    }

    /// The same, with what ended it, where that is told.
    fn ends(&mut self, how: &'static str, by: Option<&str>, when: f64, ms: Option<f64>) {
        let Some(turn) = self.turn.take() else { return };
        self.events.extend(self.flow.over(how == "stopped", &turn.id, when));
        // One that was cut off ran for as long as something was written of it:
        // the conversation may be opened again hours later.
        let until = if how == "unknown" { self.worked } else { when };
        let ms = ms.unwrap_or(until - turn.began).max(0.0);
        let item = turn.item().with("end", how).with("ms", ms);
        self.set(if let Some(by) = by { item.with("by", by) } else { item });
        self.steps.retain(|_, open| open.behind);
        self.started.clear();
        self.asked.clear();
        self.ended = Some((String::new(), turn.id));
    }

    fn user(&mut self, record: &J, when: f64) {
        let message = record.get("message").cloned().unwrap_or_default();
        let results: Vec<J> = message.arr("content").iter().filter(|b| b.str("type") == Some("tool_result")).cloned().collect();
        if !results.is_empty() {
            if !cut_off(record) {
                self.worked = self.worked.max(when);
            }
            for block in results {
                self.result(&block, record, when);
            }
            return;
        }
        let words = unpaste(&words_of(message.get("content")));
        let words = match command(&words) {
            // One that was typed to begin a turn did, whatever came of it.
            Some((typed, answers)) if answers || self.comes(&typed) => typed,
            _ => words,
        };
        if words.starts_with("[Request interrupted by user") {
            self.end("stopped", when, None);
            return;
        }
        let uuid = record.str("uuid").unwrap_or_default().to_owned();
        let origin = record.get("origin").cloned().unwrap_or_default();
        if origin.str("kind") == Some("task-notification") || words.starts_with("<task-notification>") {
            self.next(record);
            let (why, step) = (self.news(&words), self.told_of(&words));
            self.notice(&words, when);
            // One that is only written down begins no turn.
            if !record.flag("queueTranscriptOnly") && !lost::unfinished(&words) {
                self.goes_on(&uuid, &why, step, when);
            }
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
            let step = origin.str("senderTaskId").and_then(|task| self.of_task(task));
            self.goes_on(&uuid, &why, step, when);
            self.wrote(&uuid, &origin, who, when);
            return;
        }
        if self.side {
            return self.given(&uuid, &words, record, origin.str("kind") == Some("coordinator"));
        }
        if origin.str("kind") == Some("auto-continuation") {
            self.next(record);
            self.goes_on(&uuid, "The usage limit was over, so it went on by itself.", None, when);
            return;
        }
        // A hook of the person's held its answer back.
        if record.flag("isMeta")
            && let Some(said) = says::feedback(&words)
        {
            self.next(record);
            match self.goal.as_ref().filter(|goal| !goal.is_met()).and_then(|goal| goal.not_yet(&words)) {
                Some(goal) => self.goes_on(&uuid, &goal, None, when),
                None => self.sent_back(&uuid, &said, when),
            }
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
        let came = self.came(&words, when);
        self.never(None);
        // A turn still open ended unseen, but for one that was seen over as
        // this message was typed.
        if !self.goes_along() {
            self.end(if came.is_some() { "done" } else { "unknown" }, when, None);
        }
        // A client's: its item is the client's own, or was as it was read
        // before.
        let at = came.as_ref().map_or_else(|| self.meant(&words), |typed| self.ours.iter().position(|ours| ours.item.str("id") == Some(typed.id.as_str())));
        let ours = at.map(|at| self.claimed(at, &uuid, false));
        let again = ours.is_none();
        let id = match ours.or_else(|| self.named(&uuid, false)) {
            Some(item) => {
                let id = item.str("id").unwrap_or_default().to_owned();
                if again {
                    self.set(item);
                } else {
                    self.written(&item, &words, message.get("content"), &uuid);
                }
                // One that was told as it was typed begins its turn already.
                if came.is_none() {
                    self.events.push(Event::Begins { id: id.clone(), again });
                }
                id
            }
            None => {
                let mut user = self.typed(format!("u-{uuid}"), &words, message.get("content"), &[], &uuid);
                if record.str("promptSource") == Some("queued") {
                    user.set(WAITED, true);
                }
                self.set(user);
                format!("u-{uuid}")
            }
        };
        if let Some(typed) = came {
            self.names.insert(format!("t-{uuid}"), J::obj().with("id", typed.turn.id));
        }
        self.begin(format!("t-{uuid}"), when);
        self.said = self.turn_id().map(|turn| Said { when, words: spaced(&same(&words)), id, turn });
        self.with_more = self.begins > 0;
    }

    /// What a sub-agent was given, in its own record: what it was begun for,
    /// and what the agent that began it told it `later`, in Claude Code's own
    /// words around that.
    fn given(&mut self, uuid: &str, words: &str, record: &J, later: bool) {
        const TOLD: &str = "The coordinator sent a message while you were working:\n";
        const THEN: &str = "\n\nAddress this before completing your current task.";
        if words.trim().is_empty() || record.flag("isMeta") && !later || record.flag("isCompactSummary") {
            return;
        }
        let words = words.strip_prefix(TOLD).map_or(words, |words| words.strip_suffix(THEN).unwrap_or(words));
        self.set(J::obj().with("id", format!("u-{uuid}")).with("kind", "user").with("text", words).with("files", J::Arr(Vec::new())).with("state", "sent").with("by", "Claude"));
    }

    /// Messages that waited together go together, as one turn: the one that
    /// the message before this one began goes, as nothing came in it.
    fn goes_along(&mut self) -> bool {
        if !std::mem::take(&mut self.with_more) {
            return false;
        }
        let gone = self.turn.take().map(|turn| turn.id).into_iter().chain(self.flow.anew()).collect();
        self.goes(gone);
        true
    }

    fn assistant(&mut self, record: &J, when: f64) {
        let message = record.get("message").cloned().unwrap_or_default();
        if filler(&message) {
            return;
        }
        self.worked = self.worked.max(when);
        self.with_more = false;
        let uuid = record.str("uuid").unwrap_or_default().to_owned();
        let id = message.str("id").unwrap_or_default().to_owned();
        let mut answers = None;
        if let Some(model) = message.str("model").filter(|m| !m.starts_with('<')) {
            self.takes(model);
            self.requested = record.str("requestedModel").map(str::to_owned);
            self.effort = record.str("effort").map(str::to_owned).or(self.effort.take());
            answers = (!self.side).then(|| self.answers.now(format!("model-{uuid}"), model, record.str("effort"))).flatten();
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
        if let Some(note) = answers {
            self.set(note.with("turn", turn.as_str()));
        }
        let blocks = message.arr("content").to_vec();
        self.broke = record.flag("isApiErrorMessage");
        if self.broke {
            let failed = crate::chat::failed::claude(record);
            let note = J::obj().with("id", format!("r-{uuid}")).with("turn", turn.as_str());
            // A Claude Code of before does not say here whether its plan or
            // its service took no more: its own words do.
            let untold = failed.kind == Kind::Busy && record.get("apiErrorType").is_none() && record.str("error") == Some("rate_limit");
            if untold {
                let text = blocks.iter().filter_map(|b| b.str("text")).collect::<Vec<_>>().join("\n");
                self.set(note.with("kind", "note").with("tone", "bad").with("text", text));
            } else {
                self.set(failed.on(note));
            }
            // One its plan stopped has not failed: it waits for that.
            self.ends("failed", (failed.kind == Kind::Limit).then_some("plan"), when, None);
            return;
        }
        for (k, block) in blocks.iter().enumerate() {
            match block.str("type") {
                Some(kind @ ("text" | "thinking")) => {
                    let words = block.str("text").or_else(|| block.str("thinking")).unwrap_or_default();
                    let (own, said) = (format!("r-{uuid}.{k}"), super::claude::said_as(kind, block));
                    let id = match self.flowed.get(&own) {
                        Some(id) => id.clone(),
                        None => {
                            let index = record.num("apiBlockIndex").filter(|_| blocks.len() == 1).map(|index| index as usize);
                            let row = Row { when, index, thought: kind == "thinking", kind: said, words: words.to_owned(), turn: turn.clone(), next: None };
                            let (told, gone) = self.flow.writes(row);
                            self.goes(gone);
                            self.flowed.extend(told.clone().map(|told| (own.clone(), told)));
                            told.unwrap_or(own)
                        }
                    };
                    if !words.trim().is_empty() {
                        self.set(J::obj().with("id", id).with("kind", said).with("text", words).with("turn", turn.as_str()));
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
        let gone = self.flow.uses(&id, when);
        self.goes(gone);
        self.started.remove(&id);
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
            // Words to the person, by a tool of its own.
            says::TO_PERSON => {
                if let Some(said) = says::to_person(&id, &input) {
                    self.set(said.with("turn", turn));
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
        // It ends as one does of which nothing more is written: what Claude is
        // told of it is not for a person.
        if cut_off(record) {
            let mut item = open.item.with("state", "stopped");
            item.set("title", tools::done(&item, &open.name, &open.input, &self.folder));
            return self.set(item);
        }
        let result = if matches!(told, J::Obj(_)) { told.clone() } else { J::obj() };
        // It goes on in the background: a sub-agent, a command, a monitor.
        if let Some(task) = tools::goes_on(&open.name, &result) {
            let mut item = tools::on(open.item, &open.name, open.began);
            if open.name == "SendMessage" && let Some(name) = self.begun.get(&task) {
                tools::again(&mut item, name);
            }
            self.knows(&task, &mut item, &result, &open.input, open.began);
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
        let mut item = open.item.with("ms", (when - open.began).max(0.0));
        if let Some(task) = result.str("agentId") {
            self.knows(task, &mut item, &result, &open.input, open.began);
        }
        let mut item = step_end(item, &open.name, &open.input, block, &result, how, &self.folder, None);
        pictures::give(&mut item, block.get("content"), self.place(&id));
        if self.lean {
            if item.remove("out").is_some_and(|out| out != J::from("")) {
                item.set(PART, true);
            }
            item.remove("diff");
            if item.get(GIVEN).is_some() {
                item.set(GIVEN, true);
            }
        }
        let app = (how.is_none() && !block.flag("is_error") && !self.lean && !self.side).then(|| Call::of_claude(&open.name, &open.input, block.get("content"), record.get("mcpMeta"))).flatten();
        self.set(item.with(ENDED, when));
        self.events.extend(app.map(|call| Event::App { step: id, call }));
        self.events.extend(words.map(Event::Set));
    }

    /// The step `item`, begun with `input` at `began`, is work of the sub-agent
    /// Claude calls `task`: it says what its `result` tells of that one, and of
    /// one that had ended and works again what was known.
    fn knows(&mut self, task: &str, item: &mut J, result: &J, input: &J, began: f64) {
        if task.is_empty() || item.str("verb") != Some("agent") {
            return;
        }
        let (known, steps) = self.known.entry(task.to_owned()).or_insert_with(|| (J::obj(), Vec::new()));
        let mut more = known.clone();
        for (key, value) in tools::asked(input).members().iter().chain(tools::told_of(result).members()) {
            more.set(key, value.clone());
        }
        tools::learns(item, more);
        let agent = item.get(tools::AGENT).cloned().unwrap_or_default();
        *known = ["type", "model", "effort"].iter().filter_map(|key| Some((*key, agent.get(key)?))).fold(J::obj(), |known, (key, value)| known.with(key, value.clone()));
        if let Some(step) = item.str("id").filter(|step| !steps.iter().any(|(known, _)| known == step)) {
            steps.push((step.to_owned(), began));
        }
    }

    /// The sub-agent whose work step `step` is, by Claude's name for it, with
    /// all steps it worked for and when each began.
    pub fn sub_agent(&self, step: &str) -> Option<(&str, &[(String, f64)])> {
        self.known.iter().find(|(_, (_, steps))| steps.iter().any(|(known, _)| known == step)).map(|(task, (_, steps))| (task.as_str(), steps.as_slice()))
    }

    /// The steps each sub-agent of the conversation worked for, by Claude's
    /// names for them.
    pub fn sub_agents(&self) -> HashMap<String, Vec<(String, f64)>> {
        self.known.iter().map(|(task, (_, steps))| (task.clone(), steps.clone())).collect()
    }

    /// Claude goes on by itself where no turn runs, for `why`: that is said
    /// where a message of the person would stand, with the `step` whose work
    /// came back.
    fn goes_on(&mut self, uuid: &str, why: &str, step: Option<String>, when: f64) {
        if self.turn.is_none() {
            let note = J::obj().with("id", format!("w-{uuid}")).with("kind", "note").with("tone", "plain").with("text", why).with("of", "why");
            self.set(match step {
                Some(step) => note.with("step", step),
                None => note,
            });
            self.begin(format!("t-{uuid}"), when);
        }
    }

    /// A hook of the person's held its answer back, with what it said.
    fn sent_back(&mut self, uuid: &str, said: &str, when: f64) {
        if self.turn.is_none() {
            let note = J::obj().with("id", format!("w-{uuid}")).with("kind", "note").with("tone", "plain").with("text", says::HOOK).with("of", "why").with("by", "hook");
            self.set(if said.is_empty() { note } else { note.with("more", said) });
            self.begin(format!("t-{uuid}"), when);
        }
    }

    /// The turn the last answer stands in, where that was no failure.
    pub fn answers_in(&self) -> Option<String> {
        if self.broke { None } else { self.turn_id().or_else(|| self.ended.as_ref().map(|(_, turn)| turn.clone())) }
    }

    /// The step whose work a notice of Claude's says to be over.
    fn told_of(&self, words: &str) -> Option<String> {
        tag(words, "status")?;
        // It was heard to have ended as that was written down, and before
        // Claude read it.
        let rested = || self.rested.get(tag(words, "task-id")?).map(|(step, _)| step.clone());
        self.step_of(words).map(str::to_owned).or_else(|| self.noticed(words)).or_else(rested)
    }

    /// What a notice of Claude's says of which work, before it is taken in.
    fn news(&self, words: &str) -> String {
        let step = self.noticed(words).and_then(|id| self.steps.get(&id));
        let name = step.map(|open| tools::called(&open.item)).filter(|name| !name.is_empty());
        let name = name.or_else(|| tag(words, "summary").and_then(quoted).and_then(tools::line));
        let name = name.unwrap_or_default();
        match (tag(words, "status"), tag(words, "event")) {
            (Some("completed"), _) if !name.is_empty() && tag(words, "summary").is_some_and(tools::waits) => format!("“{name}” waits for its own work in the background."),
            (None, Some(event)) if !name.is_empty() && !event.trim_start().starts_with("[Monitor expired") => format!("News of “{name}”."),
            (how, _) => tools::ended(&name, how),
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

    /// Claude's name for the work of step `step`, while that goes on in the
    /// background.
    pub fn task_of(&self, step: &str) -> Option<&str> {
        self.steps.get(step).filter(|open| open.behind && !open.task.is_empty()).map(|open| open.task.as_str())
    }

    /// The steps whose work goes on in the background, each as it was told.
    pub fn behind(&self) -> Vec<J> {
        self.steps.values().filter(|open| open.behind).map(|open| open.item.clone()).collect()
    }

    /// The work of step `step` in the background was stopped at `when`, which
    /// is written down nowhere.
    pub fn stopped_one(&mut self, step: &str, when: f64) {
        self.over(step, "stopped", "", when);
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
        if lost::unfinished(words) {
            return self.loses(words);
        }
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

    /// The commands that run, as far as the chat has their steps.
    pub fn runs(&self) -> Vec<Runs> {
        let run = |(step, open): (&String, &Open)| {
            let command = open.input.str("command").filter(|_| open.name == "Bash")?;
            Some(Runs { step: step.clone(), command: command.to_owned(), began: open.began, file: open.output.clone().filter(|_| open.behind) })
        };
        let early = self.started.values().filter(|run| self.flow.shows(&run.step)).cloned();
        self.steps.iter().filter_map(run).chain(early).collect()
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
                "Agent" | "Task" | "Workflow" | "SendMessage" | "Skill" => {
                    if let Some(report) = tag(words, "result").map(str::trim).filter(|r| !r.is_empty()) {
                        item.set("out", report);
                    }
                }
                "Bash" => {
                    let file = tag(words, "output-file").or(open.output.as_deref());
                    if let Some((file, (out, cut, exit))) = file.and_then(|file| Some((file, output_of(file)?))) {
                        item.set("out", out);
                        if cut > 0 {
                            item.set("cut", cut as f64);
                            item.set("log", file);
                        }
                        if let Some(exit) = exit {
                            item.set("exit", exit);
                        }
                    }
                }
                _ => {}
            }
        }
        let count = |name: &str| tag(words, name).and_then(|count| count.trim().parse::<f64>().ok()).unwrap_or(0.0);
        tools::learns(&mut item, tools::used(Some(&J::obj().with("total_tokens", count("subagent_tokens").max(count("total_tokens"))).with("tool_uses", count("tool_uses")))));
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
        if how == "stopped" && !words.is_empty() && !open.task.is_empty() {
            self.stopped.insert(open.task.clone(), (open.began, id.to_owned(), item.clone()));
        }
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
            // A command of its own that came to nothing.
            Some("local_command") => {
                let command = record.get("commandRun").and_then(|run| run.str("command"));
                let failed = record.get("commandOutcome").and_then(|outcome| outcome.str("kind")) == Some("failed");
                if command == Some("compact") && failed {
                    let words = record.str("content").unwrap_or_default();
                    let words = tag(words, "local-command-stderr").or_else(|| tag(words, "local-command-stdout")).unwrap_or_default();
                    let id = format!("r-{}", record.str("uuid").unwrap_or_default());
                    self.is_not_compacted(words, &id, when);
                }
            }
            Some("peer_message_hold") => {
                if let Some(mut note) = says::held_back(record) {
                    if let Some(turn) = self.turn_id() {
                        note.set("turn", turn);
                    }
                    self.set(note);
                }
            }
            // Claude Code's own words to the person, such as on a limit. What
            // it says of Moonship's mod was asked for in the chat, which shows
            // what came of it.
            Some("informational") => {
                let ours = record.str("content").is_some_and(|words| words.trim_start().starts_with(OUR_MOD));
                if let Some(mut note) = says::informs(record, false).filter(|_| !ours) {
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

    /// Whether message `id`, a client's, waits in the queue there, and with
    /// nothing beside it that was typed in the Terminal: none where it does not
    /// wait.
    pub fn waits_alone(&self, id: &str) -> Option<bool> {
        self.queued.iter().any(|queued| queued.ours && queued.item.str("id") == Some(id)).then(|| self.queued.iter().all(|queued| queued.ours))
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
            // what is sent from there is another message. Taken back from the
            // chat, a client's waits there again, the last told first.
            Some("popAll") => {
                let recalled = std::mem::take(&mut self.recalls);
                let (back, gone): (Vec<Queued>, Vec<Queued>) = std::mem::take(&mut self.queued).into_iter().partition(|queued| recalled && queued.ours);
                let ids = |all: &[Queued]| all.iter().filter_map(|queued| queued.item.str("id").map(str::to_owned)).collect::<Vec<_>>();
                let (back, gone) = (ids(&back), ids(&gone));
                let stays = |id: &str| !back.iter().chain(&gone).any(|one| one == id);
                self.ours.retain(|ours| ours.item.str("id").is_none_or(stays));
                // Nothing came of the message before with them.
                self.made.retain(|id, _| stays(id));
                self.made_at.retain(|id, _| stays(id));
                self.events.extend(back.into_iter().rev().map(Event::Unread));
                if !gone.is_empty() {
                    self.events.push(Event::Gone(gone));
                }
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

    /// Claude Code could not compact: written down where it was asked in the
    /// Terminal, and told by Moonship's mod where from the chat.
    pub fn not_compacted(&mut self, words: &str, when: f64) {
        self.is_not_compacted(words, &format!("uncompacted-{when:.0}"), when);
    }

    fn is_not_compacted(&mut self, words: &str, id: &str, when: f64) {
        if self.uncompacted.replace(when).is_none_or(|before| (when - before).abs() > 10_000.) {
            self.set(crate::chat::failed::not_compacted("Claude Code", words, J::obj().with("id", id)));
        }
    }

    fn attachment(&mut self, record: &J, when: f64) {
        let attachment = record.get("attachment").cloned().unwrap_or_default();
        if goal::heard(&mut self.goal, &attachment, when) {
            return;
        }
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
            Some("coordinator") if self.side => return self.given(uuid, &words, record, true),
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

const WHEN: &str = "when";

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
                        // It came about when it was told first; a message,
                        // when it was read, after what Claude had done by then.
                        Some(&i) => {
                            let into = |other: &&J| other.str("kind").is_some_and(|kind| kind == "turn" || kind != "user" && other.str("turn").is_some());
                            let read = self.items[i].flag("unread") && !item.flag("unread") && item.str("turn").is_some();
                            let read = read.then(|| self.items.iter().rev().find(into)).flatten().and_then(|last| last.str("id").map(str::to_owned));
                            let item = read.into_iter().fold(item, |item, last| item.with(READ, last));
                            let when = [WHEN, WROTE].iter().find_map(|key| self.items[i].num(key)).filter(|when| *when > 0.0 && item.get(WHEN).is_none() && item.str("kind") != Some("user"));
                            self.items[i] = when.map(|when| item.clone().with(WHEN, when)).unwrap_or(item);
                        }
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
        assert!(!Transcript::wanted(br#"{"type":"api-request-blob","sessionId":"x","blob":"..."}"#, false));
        assert!(!Transcript::wanted(br#"{"parentUuid":null,"isSidechain":false,"attachment":{"type":"skill_listing","x":1}}"#, false));
        assert!(Transcript::wanted(br#"{"parentUuid":null,"isSidechain":false,"attachment":{"type":"queued_command","prompt":"a"}}"#, false));
        assert!(Transcript::wanted(br#"{"type":"queue-operation","operation":"enqueue"}"#, false));
        assert!(Transcript::wanted(br#"{"parentUuid":"a","isSidechain":false,"promptId":"p","type":"user"}"#, false));
        assert!(!Transcript::wanted(br#"{"parentUuid":"a","isSidechain":true,"type":"user"}"#, false));
        // Of a sub-agent's own record they are its lines.
        assert!(Transcript::wanted(br#"{"parentUuid":"a","isSidechain":true,"type":"user"}"#, true));
        assert!(!Transcript::wanted(br#"{"type":"api-request","isSidechain":true}"#, true));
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
    pub(super) fn came_of(reader: &mut Transcript) -> Vec<String> {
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

    pub(super) fn claude(uuid: &str, block: &str, stop: &str) -> String {
        format!(r#"{{"type":"assistant","uuid":"{uuid}","timestamp":"2026-12-26T19:00:05.000Z","message":{{"id":"m","content":[{block}],"stop_reason":{stop}}}}}"#)
    }

    const LOOKS: &str = r#"{"type":"text","text":"I look at it."}"#;

    #[test]
    fn a_part_that_cannot_be_read_says_so_once_where_it_is_missing() {
        let mut reader = Transcript::new("/w");
        let whole = claude("a1", LOOKS, "\"tool_use\"");
        let torn = |to: usize| whole.as_bytes()[..to].to_vec();
        reader.line(person("u1", "Go").as_bytes());
        assert_eq!(came_of(&mut reader), ["user u-u1 Go", "turn begins"]);
        // Two together, the second with the beginning of a letter alone; what
        // stands there of nothing that is told is passed by as ever.
        reader.line(&torn(90));
        reader.line(&[&torn(80)[..], &[0xc5]].concat());
        reader.line(br##"{"type":"api-request","torn"##);
        let told = reader.take();
        let [Event::Set(note)] = told.as_slice() else { panic!("{told:?}") };
        assert_eq!((note.str("kind"), note.str("tone"), note.str("text"), note.str("turn")), (Some("note"), Some("plain"), Some(TORN), Some("t-u1")));
        reader.line(whole.as_bytes());
        reader.line(&torn(70));
        let (all, first) = (reader.take(), note.str("id").unwrap().to_owned());
        assert!(matches!(&all[..], [.., Event::Set(text), Event::Set(note)] if text.str("kind") == Some("text") && note.str("text") == Some(TORN) && note.str("id") != Some(&first)), "{all:?}");
        // The next process of Claude Code wrote on right behind one.
        let behind = claude("a2", r#"{"type":"text","text":"Going on."}"#, "null").replacen('{', r#"{"parentUuid":"a1","#, 1);
        reader.line(&[torn(90), behind.into_bytes()].concat());
        let on = reader.take();
        assert!(on.iter().any(|event| matches!(event, Event::Set(text) if text.str("text") == Some("Going on."))), "{on:?}");
        // Read again it is the same one.
        let mut again = Transcript::new("/w");
        for line in [person("u1", "Go").into_bytes(), torn(90)] {
            again.line(&line);
        }
        assert!(again.take().iter().any(|event| matches!(event, Event::Set(note) if note.str("id") == Some(&first))));
    }

    /// Heard a second before the transcript has any of it.
    fn flows(reader: &mut Transcript, at: &str, pieces: &str) {
        reader.flows(at, J::parse(pieces).unwrap().as_arr(), iso_ms("2026-12-26T19:00:04.000Z").unwrap());
    }

    /// The call of it is there some seconds later, where the mod has told of
    /// it by then.
    #[test]
    fn a_command_runs_from_where_the_transcript_says_that_it_began() {
        let mut reader = Transcript::new("/tmp/orbit");
        let began = |id: &str, name: &str| format!(r#"{{"type":"call-started","toolUseId":"{id}","name":"{name}","input":{{"command":"make"}},"timestamp":"2026-12-26T19:00:05.000Z"}}"#);
        let runs = |reader: &Transcript| reader.runs().into_iter().map(|run| (run.step, run.command, run.began)).collect::<Vec<_>>();
        reader.line(began("toolu_1", "Bash").as_bytes());
        reader.line(began("toolu_2", "Write").as_bytes());
        reader.line(person("u1", "Build it").as_bytes());
        // Not before the chat has its step.
        assert_eq!(runs(&reader), []);
        flows(&mut reader, "t.0", r#"[[0,{"id":"toolu_1","name":"Bash","input":{"command":"make"}}],[1,{"id":"toolu_2","name":"Write","input":{}}]]"#);
        let at = iso_ms("2026-12-26T19:00:05.000Z").unwrap();
        assert_eq!(runs(&reader), [("toolu_1".to_owned(), "make".to_owned(), at)]);
        reader.line(claude("a1", r#"{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"make"}}"#, "null").as_bytes());
        assert_eq!((runs(&reader).len(), reader.started.len()), (1, 0));
        // Nothing runs on after its turn.
        reader.line(began("toolu_3", "Bash").as_bytes());
        flows(&mut reader, "t.1", r#"[[0,{"id":"toolu_3","name":"Bash","input":{"command":"make"}}]]"#);
        assert_eq!(runs(&reader).len(), 2);
        reader.finish("stopped");
        assert_eq!((runs(&reader), reader.started.len()), (vec![], 0));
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
        assert_eq!(came_of(&mut reader), ["gone w-t.1.0 toolu_2", "text r-a4.0 Done.", "turn done"]);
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
        // The next that begins with the same word is another.
        assert_eq!(came_of(&mut reader), ["user u-u1 Go", "turn begins", "~text w-t.0.0 I look", "text w-t.0.0 I look at it.", "text r-a2.0 Then I write.", "~text w-t.0.2 Then"]);
        flows(&mut reader, "t.0", r#"[[2," I rest."]]"#);
        assert_eq!(came_of(&mut reader), ["+w-t.0.2  I rest."]);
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

    /// What failed is told as in a chat that Moonship drives, and a turn that
    /// the plan stopped as one: it waits, as it does after it was copied to
    /// another account.
    #[test]
    fn a_turn_that_failed_says_why_as_a_driven_one_does_and_one_its_plan_stopped_is_no_failure() {
        let told = |failed: &str| {
            let failed = format!(r#"{{"type":"assistant","uuid":"a1","timestamp":"2026-12-16T23:13:24.000Z","isApiErrorMessage":true,{failed}}}"#);
            let items = read(&[r#"{"type":"user","uuid":"u1","timestamp":"2026-12-16T23:13:11.000Z","message":{"role":"user","content":"Mend it"}}"#, &failed]);
            let of = |kind: &str| items.iter().rfind(|item| item.str("kind") == Some(kind)).unwrap().clone();
            let (note, turn) = (of("note"), of("turn"));
            let word = |item: &J, key: &str| item.str(key).unwrap_or("-").to_owned();
            (word(&note, "text"), note.get("failure").map_or_else(|| "-".to_owned(), |failure| word(failure, "kind")), word(&turn, "end") + " " + &word(&turn, "by"))
        };
        let is = |text: &str, kind: &str, end: &str| (text.to_owned(), kind.to_owned(), end.to_owned());
        assert_eq!(
            told(r#""error":"rate_limit","apiError":"usage_limit_reached","apiErrorStatus":429,"apiErrorType":"rate_limit_error","apiErrorParams":{"rate_limit_info":{"status":"rejected","rateLimitType":"five_hour"}},"message":{"id":"m1","content":[{"type":"text","text":"You've hit your session limit"}]}"#),
            is("Your 5-hour limit is used up.", "limit", "failed plan")
        );
        assert_eq!(
            told(r#""error":"overloaded","apiErrorStatus":529,"apiErrorType":"overloaded_error","message":{"id":"m1","content":[{"type":"text","text":"API Error: 529 Overloaded"}]}"#),
            is("Claude is overloaded at the moment.", "busy", "failed -")
        );
        // Which of the two it was is not said there: its words are.
        assert_eq!(told(r#""error":"rate_limit","message":{"id":"m1","content":[{"type":"text","text":"You've hit your limit · resets 9pm"}]}"#), is("You've hit your limit · resets 9pm", "-", "failed -"));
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
            // Where it was sent before the step was done, it says what it was
            // read after; in the copy it stands behind that.
            let read = if lines.len() == whole.len() { r#","readAfter":"toolu_1""# } else { "" };
            assert_eq!(item("i4"), format!(r#"{{"id":"i4","kind":"user","text":"Sent as it worked","key":"k-i4","state":"sent","turn":"t-{}"{read}}}"#, id(1)));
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
        // One is stopped alone from the chat, which is written down nowhere.
        let mut reader = Transcript::new("/tmp/orbit");
        begun.iter().for_each(|line| reader.line(line.as_bytes()));
        reader.take();
        assert_eq!((["t1", "t2", "t9"].map(|step| reader.task_of(step).map(str::to_owned)), reader.behind().len()), ([Some("b1".to_owned()), Some("b2".to_owned()), None], 2));
        reader.stopped_one("t1", iso_ms(&at(9)).unwrap());
        assert_eq!((reader.task_of("t1"), reader.behind().len()), (None, 1));
        let mut ended = Ended::default();
        ended.take(reader.take());
        assert_eq!(steps(&ended.items()), ["t1|Ran|Build the whole thing|stopped|8"]);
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
            wrote("i3", 12, r#""type":"system","subtype":"informational","level":"notice","content":"moonship: cleared the conversation""#),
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
        // Whose work it goes on with, and that a hook held it back, is said by
        // more than words.
        let whose = |item: &J| Some(format!("{}: {} {}", item.str("id")?, item.str("step").unwrap_or("-"), item.str("by").unwrap_or("-")));
        let whose: Vec<String> = items.iter().filter(|item| item.str("of") == Some("why")).filter_map(whose).collect();
        assert_eq!(whose, ["w-p2: - -", "w-n1: t1 -", "w-n2: - -", "w-n3: - -", "w-n4: - hook", "w-p3: - -"]);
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
        assert_eq!(standing(&lines), ["t1|Asked a sub-agent|Rooms|done|10", "t2|Sent a message|Facts about the zone|done|1", "t3|Asking a sub-agent|Rooms · Build them|doing|-"]);
        lines.push(ended(50, "t3", "Built."));
        assert_eq!(standing(&lines)[2], "t3|Asked a sub-agent|Rooms · Build them|done|30");
        // Another sub-agent wrote to it, and that one's call is not here.
        lines.push(hears(60, "<task-id>helper</task-id>\\n<summary>Agent \\\"Rooms\\\" is working again: another agent sent it a message after it had stopped</summary>\\n<note>Nothing is needed from you.</note>"));
        assert_eq!(standing(&lines)[2], "t3|Asking a sub-agent|Rooms · Build them|doing|-");
        lines.push(ended(75, "elsewhere", "Mended."));
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(steps(&items)[2], "t3|Asked a sub-agent|Rooms · Build them|done|15");
        assert_eq!(items.iter().filter_map(|item| item.str("out")).collect::<Vec<_>>(), ["Two rooms.", "There is one.", "Mended."]);
    }

    #[test]
    fn a_sub_agents_step_says_what_is_known_of_that_and_so_does_the_one_that_set_it_to_work_again() {
        let agent = |lines: &[String], step: &str| {
            let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
            items.iter().find(|item| item.str("id") == Some(step)).unwrap().get(tools::AGENT).unwrap().text()
        };
        let mut lines = vec![ASKS.to_owned(), calls("t1", 1, "Agent", r#"{"description":"Rooms","prompt":"Look at the rooms.","subagent_type":"Explore","model":"haiku"}"#)];
        assert_eq!(agent(&lines, "t1"), r#"{"type":"Explore","model":"Haiku","task":"Look at the rooms."}"#);
        // Launched: with the model that really answers, and Claude's name for it.
        lines.push(came("t1", 2, r#"{"isAsync":true,"status":"async_launched","agentId":"helper","resolvedModel":"claude-haiku-5-5"}"#));
        assert_eq!(agent(&lines, "t1"), r#"{"type":"Explore","model":"Haiku 5.5","task":"Look at the rooms.","id":"helper","opens":true}"#);
        lines.push(hears(11, "<task-id>helper</task-id>\\n<tool-use-id>t1</tool-use-id>\\n<status>completed</status>\\n<summary>Agent finished</summary>\\n<usage><subagent_tokens>18200</subagent_tokens><tool_uses>4</tool_uses><duration_ms>9000</duration_ms></usage>"));
        assert_eq!(agent(&lines, "t1"), r#"{"type":"Explore","model":"Haiku 5.5","task":"Look at the rooms.","id":"helper","opens":true,"tokens":18200,"uses":4}"#);
        lines.extend([calls("t2", 20, "SendMessage", r#"{"to":"helper","summary":"Build them","message":"Now build."}"#), came("t2", 21, r#"{"success":true,"message":"Resuming agent helper","resumedAgentId":"helper"}"#)]);
        assert_eq!(agent(&lines, "t2"), r#"{"type":"Explore","model":"Haiku 5.5","task":"Now build.","id":"helper","opens":true}"#);
        // One that Claude waited for says it all with its end.
        lines.extend([calls("t3", 30, "Task", r#"{"description":"Halls","prompt":"Look"}"#), came("t3", 39, r#"{"status":"completed","agentId":"other","agentType":"general-purpose","resolvedModel":"claude-opus-5-6","totalTokens":5100,"totalToolUseCount":2,"content":[{"type":"text","text":"Two."}]}"#)]);
        assert_eq!(agent(&lines, "t3"), r#"{"task":"Look","id":"other","opens":true,"type":"general-purpose","model":"Opus 5.6","tokens":5100,"uses":2}"#);
        // Whose record is asked for by which steps, and when each began.
        let mut reader = Transcript::new("/w");
        lines.iter().for_each(|line| reader.line(line.as_bytes()));
        let known = |step: &str| reader.sub_agent(step).map(|(name, steps)| (name.to_owned(), steps.iter().map(|(step, began)| format!("{step} {}", began % 60_000.)).collect::<Vec<_>>()));
        assert_eq!((known("t2"), known("t3"), known("t9")), (Some(("helper".into(), vec!["t1 1000".into(), "t2 20000".into()])), Some(("other".into(), vec!["t3 30000".into()])), None));
        // No other step has any of it.
        lines.extend([calls("t4", 41, "Bash", r#"{"command":"ls","model":"haiku","prompt":"x"}"#), came("t4", 42, r#"{"stdout":""}"#)]);
        assert!(read(&lines.iter().map(String::as_str).collect::<Vec<_>>()).iter().find(|item| item.str("id") == Some("t4")).unwrap().get(tools::AGENT).is_none());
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
        assert_eq!(standing(&lines), ["t1|Asked a sub-agent|Rooms|done|10", "t2|Asking a sub-agent|Rooms · Build them|doing|-"]);
        // Nor does it end the wait of the later one.
        lines.extend([notice(32, "t2", waits, "One is built."), notice(33, "t1", "finished", "Two rooms.")]);
        assert_eq!(standing(&lines)[1], "t2|Asked a sub-agent|Rooms · Build them|done|20");
        lines.push(notice(52, "t2", "finished", "Both are built."));
        let items = read(&lines.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(steps(&items), ["t1|Asked a sub-agent|Rooms|done|10", "t2|Asked a sub-agent|Rooms · Build them|done|40"]);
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
