//! The Helper is a real, scrollable Terminal. Keep a single input line
//! below the transcript, even when a reply arrives halfway through typing.
use super::{
    Call, Mode, State, Turn,
    command::{clean, exchange, one},
    provider, receipt,
};
use crate::{agents::Agent, directory, sys};
use std::io::{self, Read, Write};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
struct Draft {
    title: String,
    mode: Option<Mode>,
    folder: String,
    custom: bool,
    running: Option<String>,
    started: Option<Instant>,
    number: u32,
    waiting: Option<String>,
    saved: Vec<(Vec<u8>, bool, bool)>,
    queue: Vec<Turn>,
    selected: usize,
    drawn: usize,
    seconds: u64,
    text: Vec<u8>,
    task: bool,
    paste: bool,
    escape: Vec<u8>,
    overflow: bool,
}

fn clip(s: &str, width: usize) -> String {
    let mut space = width;
    let mut out = String::new();
    for cluster in vt::graphemes(s) {
        let cells = vt::cluster_width(cluster);
        if cells > space {
            if width == 0 {
                break;
            }
            if space == 0
                && let Some(last) = vt::graphemes(&out).last()
            {
                out.truncate(out.len() - last.len());
            }
            if let Some(i) = out.rfind(char::is_whitespace)
                && i > out.len() / 2
            {
                out.truncate(i);
            }
            out.push('…');
            break;
        }
        out.push_str(cluster);
        space -= cells;
    }
    out
}

fn line(text: &str) -> String {
    clean(text).replace('\n', "↵").replace('\t', " ")
}

fn columns() -> usize {
    sys::window_size(1).map_or(80, |size| usize::from(size.ws_col)).max(1)
}

/// Break prose at spaces in the card alone. Preserve indented lines,
/// fenced code and tables. Collected answers always keep the original text.
fn prose(text: &str) -> String {
    let width = columns();
    let mut out = String::with_capacity(text.len());
    let mut code = false;
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        let fence = line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~");
        if fence {
            code = !code;
        }
        if fence || code || line.starts_with([' ', '|']) || line.contains('\t') || line.contains("  ") {
            out.push_str(line);
            continue;
        }
        let mut used = 0;
        for word in line.split(' ') {
            let cells: usize = vt::graphemes(word).map(vt::cluster_width).sum();
            if used > 0 {
                if used + 1 + cells > width {
                    out.push('\n');
                    used = 0;
                } else {
                    out.push(' ');
                    used += 1;
                }
            }
            out.push_str(word);
            used += cells;
        }
    }
    out
}

impl Draft {
    // Reserve rows only for the live queue. Clear those rows before
    // appending to the scrollable transcript, keeping the draft in place.
    fn erase(&mut self) {
        if self.drawn > 0 {
            print!("\r\x1b[{}A", self.drawn);
            self.drawn = 0;
        }
        print!("\r\x1b[J");
    }

    fn draw(&mut self) {
        self.erase();
        let (cols, rows) = sys::window_size(1).map_or((80, 24), |s| (s.ws_col as usize, s.ws_row as usize));
        let width = cols.saturating_sub(1);
        let max = rows.saturating_sub(1);
        let mut drawn = 0;
        let mut row = |color, text: &str| {
            if drawn < max {
                println!("\x1b[{color}m{}\x1b[0m", clip(text, width));
                drawn += 1;
            }
        };
        if let Some(start) = self.started {
            self.seconds = start.elapsed().as_secs();
            row(36, &format!("Working · Turn {} · {}s     Ctrl-C Stop", self.number, self.seconds));
        }
        let capacity = rows.saturating_sub(4).clamp(1, 4);
        let offset = self.selected.saturating_sub(capacity - 1);
        for (index, turn) in self.queue.iter().enumerate().skip(offset).take(capacity) {
            let marker = if index == self.selected { "›" } else { " " };
            let state = if turn.state == State::Paused { "Paused" } else { "Queued" };
            let from = if turn.user { "You".into() } else { format!("@{}", turn.question.parent) };
            let (color, mode) = if turn.question.task { (33, "Task · Edits allowed") } else { (36, "Ask") };
            let preview = line(&turn.question.text);
            row(color, &format!("{marker} {state} · Turn {} · {mode} · {from}   {preview}", turn.number));
        }
        if !self.queue.is_empty() {
            let resume = if self.waiting.is_none() && self.running.is_none() { "Ctrl-R Resume   " } else { "" };
            let edit = if self.waiting.is_none() && self.saved.is_empty() { "Ctrl-E Edit   " } else { "" };
            row(0, &format!("{resume}Ctrl-X Remove   {edit}Ctrl-N Next   {}/{}", self.selected + 1, self.queue.len()));
        }
        let (mode, label) = match (self.waiting.is_some(), self.task) {
            (true, true) => {
                row(33, &format!("Continue Task · Edits allowed · Ctrl-C Dismiss · {}", self.folder));
                (Mode::ReplyTask, "Reply")
            }
            (true, false) => {
                row(36, "Reply to Ask · Advice only · Ctrl-C Dismiss");
                (Mode::Reply, "Reply")
            }
            (false, true) => {
                row(33, &format!("Edits allowed · {}", self.folder));
                (Mode::Task, "Task")
            }
            _ => (Mode::Ask, "Ask"),
        };
        if self.custom {
            row(33, "Custom agent · Runs with your account permissions");
        }
        self.drawn = drawn;
        let color = if self.task { 33 } else { 36 };
        if Some(mode) != self.mode {
            self.mode = Some(mode);
            print!("\x1b]2;{} · {}\x1b\\", self.title, mode.suffix());
        }
        let mut room = width.saturating_sub(9);
        let text = line(&String::from_utf8_lossy(&self.text));
        let mut at = text.len();
        for cluster in vt::graphemes(&text).collect::<Vec<_>>().into_iter().rev() {
            let Some(left) = room.checked_sub(vt::cluster_width(cluster)) else { break };
            room = left;
            at -= cluster.len();
        }
        print!("\r\x1b[1;{color}m{label} ›\x1b[0m {}{}", if at > 0 { "…" } else { "" }, &text[at..]);
        let _ = io::stdout().flush();
    }

    fn update(&mut self, turns: Vec<Turn>) {
        let queue: Vec<_> = turns.into_iter().filter(|t| matches!(t.state, State::Queued | State::Paused)).collect();
        let elapsed = self.started.map_or(0, |start| start.elapsed().as_secs());
        if queue == self.queue && elapsed == self.seconds {
            return;
        }
        self.selected = self.queue.get(self.selected).and_then(|was| queue.iter().position(|now| now.id == was.id)).unwrap_or(0);
        self.queue = queue;
        self.draw();
    }

    fn error(&mut self, message: &str) {
        self.erase();
        println!("{}", clean(message));
    }

    fn control(&mut self, key: u8) {
        let call = match key {
            3 if let Some(id) = self.running.clone().or_else(|| self.waiting.clone()) => Call::Cancel { parent: 0, id, queued_only: false },
            5 if self.waiting.is_none()
                && self.saved.is_empty()
                && let Some(selected) = self.queue.get(self.selected) =>
            {
                Call::Cancel { parent: 0, id: selected.id.clone(), queued_only: true }
            }
            14 if !self.queue.is_empty() => {
                self.selected = (self.selected + 1) % self.queue.len();
                return;
            }
            18 if let Some(first) = self.queue.first() => Call::Resume { parent: 0, id: first.id.clone() },
            24 if let Some(selected) = self.queue.get(self.selected) => {
                Call::Cancel { parent: 0, id: selected.id.clone(), queued_only: true }
            }
            _ => return,
        };
        match one(call) {
            Err(reason) => self.error(&reason),
            Ok(turn) => {
                if key == 5 {
                    self.save();
                    self.text = turn.question.text.into_bytes();
                    self.task = turn.question.task;
                    self.erase();
                    println!("Recalled Turn {} · Return sends a new message", turn.number);
                } else if key == 24 {
                    self.erase();
                    println!("Removed Turn {} · Not sent", turn.number);
                }
                if self.waiting.as_ref() == Some(&turn.id) {
                    self.restore();
                }
                if let Ok(pending) = exchange(Call::Pending) {
                    self.update(pending);
                }
            }
        }
    }

    // A bracketed paste can contain newlines. Only an actual Return sends.
    fn key(&mut self, byte: u8) -> bool {
        if byte == 27 {
            self.escape = vec![byte];
        } else if !self.escape.is_empty() {
            self.escape.push(byte);
            if self.escape.len() >= 24
                || (self.escape.len() == 2 && !matches!(byte, b'[' | b'O'))
                || (self.escape.len() > 2 && (0x40..=0x7e).contains(&byte))
            {
                match self.escape.as_slice() {
                    b"\x1b[200~" => self.paste = true,
                    b"\x1b[201~" => self.paste = false,
                    _ => (),
                }
                self.escape.clear();
            }
        } else {
            match byte {
                b'\r' | b'\n' if !self.paste => return true,
                3 | 5 | 14 | 18 | 24 if !self.paste => self.control(byte),
                b'\t' if !self.paste && self.waiting.is_none() => self.task = !self.task,
                8 | 127 if !self.paste => {
                    let end = String::from_utf8_lossy(&self.text);
                    let last = vt::graphemes(&end).last().map_or(0, str::len);
                    self.text.truncate(self.text.len().saturating_sub(last));
                }
                21 if !self.paste && self.waiting.is_none() => self.restore(), // Ctrl-U also returns to a saved draft
                21 if !self.paste => self.clear(),
                b'\r' | b'\n' | b'\t' | 32..=126 | 128..=255 => {
                    if self.text.len() < super::QUESTION {
                        self.text.push(if byte == b'\r' { b'\n' } else { byte });
                    } else {
                        self.overflow = true;
                    }
                }
                _ => (),
            }
        }
        false
    }

    fn clear(&mut self) {
        self.text.clear();
        self.overflow = false;
        if self.waiting.is_none() {
            self.task = false;
        }
    }

    fn save(&mut self) {
        self.saved.push((std::mem::take(&mut self.text), self.task, self.overflow));
        self.clear();
    }

    fn restore(&mut self) {
        self.waiting = None;
        self.clear();
        if let Some((text, task, overflow)) = self.saved.pop() {
            (self.text, self.task, self.overflow) = (text, task, overflow);
        }
    }

    fn send(&mut self) {
        if self.overflow {
            self.error("Message too long · Not sent");
            self.clear();
            return;
        }
        let input = String::from_utf8_lossy(&self.text);
        let text = input.trim();
        if text.is_empty() {
            return;
        }
        match receipt().and_then(|key| {
            one(match &self.waiting {
                Some(id) => Call::Reply { parent: 0, id: id.clone(), text: text.into(), key },
                None => Call::Say { task: self.task, text: text.into(), key },
            })
        }) {
            Err(e) => self.error(&e),
            Ok(turn) => {
                self.restore();
                if matches!(turn.state, State::Queued | State::Paused)
                    && let Ok(turns) = exchange(Call::Pending)
                {
                    self.update(turns);
                }
            }
        }
    }
}

static DRAFT: std::sync::LazyLock<Mutex<Draft>> = std::sync::LazyLock::new(|| Mutex::new(Draft::default()));

fn input() {
    let mut input = io::stdin().lock();
    let mut bytes = [0; 4096];
    while let Ok(n) = input.read(&mut bytes) {
        if n == 0 {
            break;
        }
        let mut draft = DRAFT.lock().unwrap();
        for &byte in &bytes[..n] {
            if draft.key(byte) {
                draft.send();
            }
        }
        draft.draw();
    }
}

pub(super) fn note(line: &str) {
    let mut draft = DRAFT.lock().unwrap();
    draft.erase();
    println!("{line}");
    draft.draw();
}

pub(super) fn stopping(t: &Turn) -> bool {
    let Ok(turns) = exchange(Call::Pending) else { return false };
    let stopping = !turns.iter().any(|x| x.id == t.id && x.state == State::Running);
    DRAFT.lock().unwrap().update(turns);
    stopping
}

/// The first line of what is asked or answered, without the marks of its
/// Markdown.
fn gist(text: &str) -> String {
    let line = |line: &str| line.trim().trim_start_matches(['#', '>', '-', '*', ' ']).replace("**", "").replace('`', "");
    clean(text).lines().map(line).find(|line| !line.is_empty()).unwrap_or_default().chars().take(200).collect()
}

/// Reports what goes on, with `says` for the lists that show it: what it
/// works on, what it asks or what it came to.
fn status(t: &Turn, state: &str, says: &str) {
    let mut draft = DRAFT.lock().unwrap();
    draft.running = (state == "working").then(|| t.id.clone());
    draft.started = draft.running.as_ref().map(|_| Instant::now());
    draft.number = t.number;
    draft.queue.retain(|x| x.id != t.id);
    draft.selected = 0;
    if state == "blocked" {
        draft.save();
        draft.task = t.question.task;
        draft.waiting = Some(t.id.clone());
    } else if draft.waiting.take().is_some() {
        // Another sender answered or dismissed the question. Never replace a
        // partial reply with a saved Task under the user's fingers.
        if draft.text.is_empty() {
            draft.restore();
        } else {
            draft.task = false;
            draft.error("Question closed · Kept as Ask · Ctrl-U restores your previous draft");
        }
    }
    let says = Some(gist(says)).filter(|says| !says.is_empty() && state != "idle").unwrap_or_else(|| {
        let word = match state {
            "working" => "Working",
            "blocked" => "Needs your answer",
            "idle" => "Stopped",
            "done" => "Done",
            _ => "Failed",
        };
        word.into()
    });
    let msg = crate::resume::encoded(says.as_bytes());
    print!("\x1b]7501;state={state}:app={}:msg={msg}\x1b\\", t.question.agent);
    let _ = io::stdout().flush();
}

fn name(agent: &str) -> &str {
    Agent::named(agent).map_or(agent, |a| a.title())
}

pub fn helper() -> Result<(), String> {
    sys::helper_hangup();
    let _mode = sys::RawMode::editor(0).map_err(|e| e.to_string())?;
    let mut sender = String::new();
    loop {
        let turns = exchange(Call::Next)?;
        let turn = turns.last().ok_or("no question")?;
        let q = &turn.question;
        let provider = directory::Provider { agent: q.agent.clone(), model: q.model.clone() };
        let agent = provider.title();
        if sender.is_empty() {
            sender = directory::live()
                .unwrap_or_default()
                .into_iter()
                .find(|entry| entry.terminal == q.parent && directory::valid_name(&entry.app))
                .map_or_else(|| format!("Terminal @{}", q.parent), |entry| format!("{} @{}", name(&entry.app), q.parent));
            {
                let mut draft = DRAFT.lock().unwrap();
                draft.title = format!("{agent} @{}", turn.terminal);
                draft.folder = std::env::var_os("HOME")
                    .and_then(|home| std::path::Path::new(&q.cwd).strip_prefix(home).ok())
                    .map_or_else(|| line(&q.cwd), |path| line(&format!("~/{}", path.display())));
                draft.custom = provider.custom();
            }
            print!("\x1b[?2004h");
            println!("\x1b[2m{sender}  →  {agent} @{}\x1b[0m", turn.terminal);
            std::thread::spawn(input);
        }
        let from = if turn.user { "You" } else { &sender };
        let (color, kind) = match (q.task, provider.custom()) {
            (true, true) => (33, "Task · Custom agent"),
            (false, true) => (36, "Ask · Custom agent"),
            (true, false) => (33, "Task · Edits allowed"),
            (false, false) => (36, "Ask · Advice only"),
        };
        let started = Instant::now();
        status(turn, "working", &q.text);
        note(&format!("\n\x1b[1;{color}m{from}\x1b[0m   {kind}  \x1b[2m·  Turn {}\x1b[0m\n{}", turn.number, prose(&clean(&q.text))));
        let mut ran = false;
        let (state, answer) = provider::run(&turns, &mut ran).unwrap_or_else(|e| (State::Failed, clean(&e)));
        let finished = exchange(Call::Report { id: turn.id.clone(), state, answer, ran })?;
        let state = finished[0].state;
        let answer = &finished[0].answer;
        let (signal, label) = match state {
            State::Cancelled => ("idle", "\x1b[33mStopped"),
            State::Failed => ("error", "\x1b[31mFailed"),
            State::NeedsInput => ("blocked", "\x1b[33mBlocked"),
            State::Answered if q.task => ("done", "\x1b[32mDone"),
            _ => ("done", "\x1b[32mReplied"),
        };
        let elapsed = match started.elapsed().as_secs() {
            0 => "<1s".into(),
            n => format!("{n}s"),
        };

        status(turn, signal, answer);
        let check = if q.task && state == State::Answered { " · Verify changes and tests" } else { "" };
        let display = prose(answer);
        let author = if q.agent == directory::ANTIGRAVITY { "Antigravity" } else { name(&q.agent) };
        note(&format!("\n\x1b[1m{author}\x1b[0m   {label} · Turn {}\x1b[0m  \x1b[2m·  {elapsed}{check}\x1b[0m\n\n{display}\n", turn.number));
        // While paused, receive queue changes even when the sender uses
        // the CLI. A quiet conversation keeps just one blocked connection.
        let mut pending = exchange(Call::Pending)?;
        let mut waiting = state == State::NeedsInput;
        loop {
            if pending.iter().any(|t| matches!(t.state, State::Running | State::Stopping)) {
                break;
            }
            if waiting && !pending.iter().any(|t| t.state == State::NeedsInput) {
                waiting = false;
                status(turn, "idle", "");
                note("Question dismissed");
            }
            let seen: Vec<_> = pending.iter().map(|t| t.id.clone()).collect();
            DRAFT.lock().unwrap().update(pending);
            if seen.is_empty() {
                break;
            }
            pending = exchange(Call::Watch { seen })?;
        }
    }
}
