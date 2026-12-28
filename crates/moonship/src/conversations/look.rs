//! A look at a conversation before it goes on: its first message, the last
//! ones, which files were changed in it, since when it goes and how much was
//! said. Read as it is asked for, from what its agent keeps: the whole of a
//! file that is not very large, else its beginning and its end. Nothing of it
//! is kept.
use super::said::{self, READERS, Reader, Said, has};
use super::{Conversation, Elsewhere};
use crate::chat::journal::{self, Line};
use crate::chat::js::J;
use crate::json::quoted;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// How much of a file's beginning and of its end is read, in bytes: all of
/// one that is no larger than both.
const HEAD: u64 = 4 << 20;
const TAIL: u64 = 60 << 20;
/// The most bytes told of a message; how many messages, the last, and how
/// many files, those changed last, are told.
const SHOWN: usize = 6000;
const LAST: usize = 4;
const FILES: usize = 40;

/// What is told of one.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// The person's first message.
    pub first: String,
    /// The last messages, whoever said them, in their order.
    pub last: Vec<Said>,
    /// How many messages are the person's and how many the agent's: none
    /// where not all of its file was read.
    pub said: Option<(usize, usize)>,
    /// When it was begun, in milliseconds since 1970: 0 where nothing says.
    pub began: u64,
    /// The files that were changed in it, the last one first, within its
    /// folder as from there; and how many there are.
    pub files: Vec<String>,
    pub changed: usize,
}

impl Look {
    /// As `projects conversation` tells it, with the file its agent keeps it
    /// in and the command that resumes it.
    pub fn json(&self, c: &Conversation, others: &[Elsewhere]) -> String {
        let last: Vec<String> = self.last.iter().map(|said| format!(r#"{{"you":{},"text":{}}}"#, said.you, quoted(&said.text))).collect();
        let files: Vec<String> = self.files.iter().map(|file| quoted(file)).collect();
        let which = format!(r#""agent":"{}","id":{},"title":{}"#, c.agent, quoted(&c.id), quoted(&c.title));
        let mut text = format!(r#"{{"version":1,{which},"first":{},"last":[{}],"files":[{}],"changed":{}"#, quoted(&self.first), last.join(","), files.join(","), self.changed);
        if let Some((you, agent)) = self.said {
            text += &format!(r#","said":[{you},{agent}]"#);
        }
        if self.began > 0 {
            text += &format!(r#","began":{}"#, self.began);
        }
        if let Some(record) = record(c) {
            text += &format!(r#","record":{}"#, quoted(&record.to_string_lossy()));
        }
        if let Some(resume) = resume(c, others) {
            text += &format!(r#","resume":{}"#, quoted(&resume));
        }
        text + "}"
    }
}

/// The file that is this conversation's alone: none of an agent that keeps
/// all of them in one.
pub fn record(c: &Conversation) -> Option<&Path> {
    if c.only_here() {
        return c.journal.as_deref();
    }
    Some(c.file.as_path()).filter(|file| kept_apart(c.agent) && file.is_absolute())
}

/// Whether each conversation of this agent has a file of its own, which can be
/// named and deleted: that of its chat, where only that is known.
pub fn kept_apart(agent: &str) -> bool {
    super::agent(agent).is_none() || READERS.iter().any(|reader| reader.agent == agent && !reader.shared)
}

/// Whether a command resumes a conversation of this agent in any terminal.
pub fn by_command(agent: &str) -> bool {
    super::agent(agent).is_some()
}

/// The command a person types in any terminal of that computer to go on with
/// it: in its folder, where its agent looks for it, and with the folder of the
/// profile that keeps it, where that is not the usual one.
pub fn resume(c: &Conversation, others: &[Elsewhere]) -> Option<String> {
    if c.only_here() {
        return None;
    }
    let command: Vec<String> = super::command(c.agent, &c.id)?.iter().map(|word| shell(word)).collect();
    let mut line = format!("cd {} && ", shell(&c.folder));
    if !c.profile.is_empty() {
        let variable = match c.agent {
            "claude" => "CLAUDE_CONFIG_DIR",
            "codex" => "CODEX_HOME",
            "pi" => "PI_CODING_AGENT_DIR",
            _ => return None,
        };
        let kept = others.iter().find(|other| other.agent == c.agent && other.profile == c.profile)?;
        line += &format!("{variable}={} ", shell(kept.folder.to_str()?));
    }
    Some(line + &command.join(" "))
}

/// A word as a shell takes it for one.
pub(crate) fn shell(word: &str) -> String {
    let bare = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+' | b'=' | b':' | b'@' | b'%' | b',');
    if !word.is_empty() && word.bytes().all(bare) { word.to_owned() } else { format!("'{}'", word.replace('\'', r"'\''")) }
}

/// The look at `c`.
pub fn look(c: &Conversation) -> Look {
    let own = READERS.iter().find(|reader| reader.agent == c.agent && !reader.shared && !c.only_here());
    let mut pass = Pass::default();
    let whole = match own {
        Some(reader) => pass.file(reader, &c.file),
        None => {
            said::all(c).into_iter().for_each(|said| pass.say(said));
            true
        }
    };
    if let Some(journal) = c.journal.as_deref() {
        pass.journal(journal);
    }
    pass.told(&c.folder, whole)
}

#[derive(Default)]
struct Pass {
    first: Option<String>,
    last: VecDeque<Said>,
    you: usize,
    agent: usize,
    began: u64,
    /// The files changed, each with the call that changed it.
    files: Vec<(String, String)>,
}

impl Pass {
    /// Reads a file with a line for each message: whether all of it.
    fn file(&mut self, reader: &Reader, path: &Path) -> bool {
        let Ok(mut file) = File::open(path) else { return true };
        let len = file.metadata().map_or(0, |meta| meta.len());
        if len <= HEAD + TAIL {
            self.lines(reader, &mut BufReader::new(file));
            return true;
        }
        self.lines(reader, &mut BufReader::new((&mut file).take(HEAD)));
        if file.seek(SeekFrom::Start(len - TAIL)).is_ok() {
            let mut end = BufReader::new(file);
            // It begins within a line.
            let _ = end.skip_until(b'\n');
            self.lines(reader, &mut end);
        }
        false
    }

    fn lines(&mut self, reader: &Reader, lines: &mut impl BufRead) {
        let mut line = Vec::new();
        loop {
            line.clear();
            match lines.take(said::LINE).read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => return,
                // A tool's output, or a picture: the rest of it is passed.
                Ok(_) if line.last() != Some(&b'\n') && line.len() as u64 >= said::LINE => {
                    if lines.skip_until(b'\n').is_err() {
                        return;
                    }
                }
                Ok(_) => self.line(reader, &line),
            }
        }
    }

    fn line(&mut self, reader: &Reader, line: &[u8]) {
        if self.began == 0 && has(line, b"\"timestamp\":") {
            self.began = J::parse_agent(String::from_utf8_lossy(line).trim_end()).as_ref().and_then(began).unwrap_or_default();
        }
        let change = Change::may(reader.agent, line);
        // What a tool gave back holds no message.
        if !change && (!(reader.wanted)(line) || has(line, b"\"tool_result\"")) {
            return;
        }
        let Some(record) = std::str::from_utf8(line).ok().and_then(|line| J::parse_agent(line.trim_end())) else { return };
        // Codex tells a message both as an event and as what its model is sent,
        // one after the other: once is enough.
        if let Some(said) = (reader.said)(&record).filter(|said| reader.agent != "codex" || self.last.back() != Some(said)) {
            self.say(said);
        }
        for change in if change { Change::of(reader.agent, &record) } else { Vec::new() } {
            match change {
                Change::Made(call, path) => self.files.push((call, path)),
                Change::Refused(call) => self.files.retain(|(made, _)| *made != call),
            }
        }
    }

    fn say(&mut self, said: Said) {
        if said.you {
            self.you += 1;
            self.first.get_or_insert_with(|| cut(&said.text));
        } else {
            self.agent += 1;
        }
        self.last.push_back(said);
        if self.last.len() > LAST {
            self.last.pop_front();
        }
    }

    /// What the journal of its chat says of the files, and of when it was
    /// begun where nothing else does.
    fn journal(&mut self, path: &Path) {
        let home = std::env::var("HOME").unwrap_or_default();
        // One in the home folder is told from there.
        let whole = |path: &str| path.strip_prefix("~/").filter(|_| !home.is_empty()).map_or_else(|| path.to_owned(), |rest| format!("{home}/{rest}"));
        let _ = journal::walk(path, |line, text| {
            match line {
                Line::Head(head) if self.began == 0 => self.began = head.num("created").map_or(0, |at| at as u64),
                Line::Item { id, kind, .. } if kind == "step" || kind == "gone" => {
                    self.files.retain(|(step, _)| *step != id);
                    let step = J::parse(text).filter(|step| step.str("verb") == Some("edit") && step.str("state") == Some("done"));
                    let what = step.as_ref().and_then(|step| step.str("what")).unwrap_or_default();
                    self.files.extend(what.split(", ").map(|path| (id.clone(), whole(path))));
                }
                _ => {}
            }
            true
        });
    }

    fn told(self, folder: &str, whole: bool) -> Look {
        let mut files: Vec<String> = Vec::new();
        for (_, path) in self.files.iter().rev() {
            let path = path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')).unwrap_or(path);
            if !path.is_empty() && !path.chars().any(char::is_control) && !files.iter().any(|file| file == path) {
                files.push(path.to_owned());
            }
        }
        let changed = files.len();
        files.truncate(FILES);
        // A page an agent drew into an answer is told by its name.
        let words = |said: &Said| if said.you { cut(&said.text) } else { cut(&crate::chat::visuals::line::told(&said.text)) };
        let last = self.last.into_iter().map(|said| Said { text: words(&said), ..said }).collect();
        Look { first: self.first.unwrap_or_default(), last, said: whole.then_some((self.you, self.agent)), began: self.began, files, changed }
    }
}

/// When a record was written, in milliseconds since 1970.
fn began(record: &J) -> Option<u64> {
    match record.get("timestamp")? {
        J::Str(text) => crate::usage::rfc3339(text).map(|seconds| seconds * 1000),
        J::Num(n) if *n > 0.0 => Some(*n as u64),
        _ => None,
    }
}

/// `text` up to `SHOWN` bytes, cut at a character and marked where it was.
fn cut(text: &str) -> String {
    let text = text.trim();
    let mut end = text.len().min(SHOWN);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if end < text.len() { format!("{}…", text[..end].trim_end()) } else { text.to_owned() }
}

/// A change of a file as an agent writes it down, by the call that made it.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Made(String, String),
    /// It was asked for, and not made.
    Refused(String),
}

impl Change {
    /// Whether a line may tell of one, judged before it is parsed.
    fn may(agent: &str, line: &[u8]) -> bool {
        match agent {
            "claude" => has(line, b"\"tool_use\"") || has(line, b"\"is_error\":true"),
            "codex" => has(line, b"\"apply_patch\"") || has(&line[..line.len().min(200)], b"_tool_call_output\"") || has(line, b"\"function_call_output\""),
            "pi" => has(line, b"\"toolCall\"") || has(line, b"\"isError\":true"),
            _ => false,
        }
    }

    fn of(agent: &str, record: &J) -> Vec<Change> {
        let text = |of: &J, key: &str| of.str(key).unwrap_or_default().to_owned();
        let message = || record.get("message");
        match agent {
            "claude" => {
                if record.flag("isSidechain") {
                    return Vec::new();
                }
                let parts = message().map(|message| message.arr("content")).unwrap_or_default();
                let change = |part: &J| match (part.str("type")?, part.str("name")) {
                    ("tool_use", Some("Edit" | "MultiEdit" | "Write")) => Some(Change::Made(text(part, "id"), text(part.get("input")?, "file_path"))),
                    ("tool_use", Some("NotebookEdit")) => Some(Change::Made(text(part, "id"), text(part.get("input")?, "notebook_path"))),
                    ("tool_result", _) if part.flag("is_error") => Some(Change::Refused(text(part, "tool_use_id"))),
                    _ => None,
                };
                parts.iter().filter_map(change).collect()
            }
            "codex" => {
                let Some(payload) = record.get("payload") else { return Vec::new() };
                let call = text(payload, "call_id");
                match payload.str("type") {
                    Some("custom_tool_call" | "function_call") if payload.str("name") == Some("apply_patch") => {
                        let patch = payload.str("input").map(str::to_owned).or_else(|| payload.str("arguments").and_then(J::parse).map(|given| text(&given, "input"))).unwrap_or_default();
                        let named = |line: &str| ["*** Add File: ", "*** Update File: ", "*** Delete File: "].into_iter().find_map(|head| line.strip_prefix(head)).map(|path| path.trim().to_owned());
                        patch.lines().filter_map(named).map(|path| Change::Made(call.clone(), path)).collect()
                    }
                    Some("custom_tool_call_output" | "function_call_output") => {
                        let output = payload.get("output");
                        let parts = |output: &J| output.as_arr().iter().filter_map(|part| part.str("text")).collect::<Vec<_>>().join("\n");
                        let said = output.and_then(J::as_str).map(str::to_owned).or_else(|| output.and_then(|o| o.str("content")).map(str::to_owned)).or_else(|| output.map(parts)).unwrap_or_default();
                        // Of another tool it is no change that was made.
                        if said.contains("Success. Updated the following files") { Vec::new() } else { vec![Change::Refused(call)] }
                    }
                    _ => Vec::new(),
                }
            }
            "pi" => {
                let Some(message) = message() else { return Vec::new() };
                if message.str("role") == Some("toolResult") {
                    return if message.flag("isError") { vec![Change::Refused(text(message, "toolCallId"))] } else { Vec::new() };
                }
                let change = |part: &J| {
                    let made = part.str("type") == Some("toolCall") && matches!(part.str("name"), Some("edit" | "write"));
                    made.then(|| Some(Change::Made(text(part, "id"), text(part.get("arguments")?, "path")))).flatten()
                };
                message.arr("content").iter().filter_map(change).collect()
            }
            _ => Vec::new(),
        }
    }
}
