//! The Helper is a real, scrollable Terminal. Keep a single input line
//! below the transcript, even when a reply arrives halfway through typing.
use super::{
    Call, State, Turn,
    command::{clean, exchange, one},
    provider, receipt,
};
use crate::{agents::Agent, directory, sys};
use std::io::{self, Read, Write};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
struct Draft {
    working: bool,
    text: Vec<u8>,
    task: bool,
    paste: bool,
    escape: Vec<u8>,
    overflow: bool,
}

impl Draft {
    fn draw(&self) {
        let (color, label) = if self.task { (33, "Task") } else { (36, "Ask") };
        let prefix = if self.working { "\x1b[2mWorking…   \x1b[0m" } else { "" };
        let mut room = sys::window_size(1).map_or(80, |s| s.ws_col as usize).saturating_sub(if self.working { 21 } else { 10 });
        let text = clean(&String::from_utf8_lossy(&self.text)).replace('\n', "↵").replace('\t', " ");
        let mut at = text.len();
        for cluster in vt::graphemes(&text).collect::<Vec<_>>().into_iter().rev() {
            let Some(left) = room.checked_sub(vt::cluster_width(cluster)) else { break };
            room = left;
            at -= cluster.len();
        }
        print!("\r\x1b[2K{prefix}\x1b[1;{color}m{label} ›\x1b[0m {}{}", if at > 0 { "…" } else { "" }, &text[at..]);
        let _ = io::stdout().flush();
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
                b'\t' if !self.paste => self.task = !self.task,
                8 | 127 if !self.paste => {
                    let end = String::from_utf8_lossy(&self.text);
                    let last = vt::graphemes(&end).last().map_or(0, str::len);
                    self.text.truncate(self.text.len().saturating_sub(last));
                }
                21 if !self.paste => self.clear(), // Ctrl-U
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
        *self = Self { working: self.working, ..Self::default() };
    }

    fn send(&mut self) {
        let text = String::from_utf8_lossy(&self.text);
        let text = text.trim();
        let task = self.task;
        if self.overflow {
            println!("\r\x1b[2KMessage too long · Not sent");
            self.clear();
        } else if !text.is_empty() {
            match receipt().and_then(|key| one(Call::Say { task, text: text.into(), key })) {
                Err(e) => println!("\r\x1b[2K{}", clean(&e)),
                Ok(turn) => {
                    if turn.state == State::Queued {
                        println!("\r\x1b[2K\x1b[2mQueued · Turn {}\x1b[0m", turn.number);
                    }
                    self.clear();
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
    let draft = DRAFT.lock().unwrap();
    println!("\r\x1b[2K{line}");
    draft.draw();
}

fn status(t: &Turn, state: &str) {
    DRAFT.lock().unwrap().working = state == "working";
    let activity = if t.question.task { "Task" } else { "Chat" };
    let label = match state {
        "working" => "Working",
        "done" if t.question.task => "Done",
        "done" => "Replied",
        _ => "Failed",
    };
    let detail = format!("{activity} · {label} · Turn {}", t.number);
    let msg = crate::resume::encoded(detail.as_bytes());
    print!("\x1b]7501;state={state}:app={}:msg={msg}\x1b\\", t.question.agent);
    let _ = io::stdout().flush();
}

fn name(agent: &str) -> &str {
    Agent::named(agent).map_or(agent, |a| a.title())
}

pub fn helper() -> Result<(), String> {
    let _mode = sys::RawMode::editor(0).map_err(|e| e.to_string())?;
    let mut sender = String::new();
    loop {
        let turns = exchange(Call::Next)?;
        let turn = turns.last().ok_or("no question")?;
        let q = &turn.question;
        let agent = name(&q.agent);
        if sender.is_empty() {
            sender = directory::live()
                .unwrap_or_default()
                .into_iter()
                .find(|entry| entry.terminal == q.parent && directory::valid_name(&entry.app))
                .map_or_else(|| format!("Terminal @{}", q.parent), |entry| format!("{} @{}", name(&entry.app), q.parent));
            print!("\x1b[?2004h\x1b]2;{agent}\x1b\\");
            println!("\x1b[1m{sender}  →  {agent} @{}\x1b[0m", turn.terminal);
            println!("\x1b[2mTab  Ask / Task (edits)    Return  Send    Ctrl-U  Clear\x1b[0m");
            std::thread::spawn(input);
        }
        let from = if turn.user { "You" } else { &sender };
        let (color, kind) = if q.task { (33, "Task") } else { (36, "Ask") };
        let started = Instant::now();
        status(turn, "working");
        note(&format!("\n\x1b[1;{color}m{from}\x1b[0m   {kind}  \x1b[2m·  Turn {}\x1b[0m\n{}", turn.number, clean(&q.text)));
        let result = provider::run(&turns);
        let failed = result.is_err();
        let answer = clean(&result.unwrap_or_else(|e| e));
        let label = if failed { "\x1b[31mFailed" } else { "\x1b[32mReplied" };
        let elapsed = match started.elapsed().as_secs() {
            0 => "<1s".into(),
            n => format!("{n}s"),
        };
        status(turn, if failed { "error" } else { "done" });
        note(&format!("\n\x1b[1m{agent}\x1b[0m   {label}\x1b[0m  \x1b[2m·  {elapsed}\x1b[0m\n{answer}\n"));
        let finished = exchange(Call::Report { id: turn.id.clone(), failed, answer })?;
        if finished.len() > 1 {
            let count = finished.len() - 1;
            let turns = finished[1..].iter().map(|t| t.number.to_string()).collect::<Vec<_>>().join(", ");
            let unit = if count == 1 { "message" } else { "messages" };
            note(&format!("\x1b[33m{count} queued {unit} cancelled · Turn {turns}\x1b[0m"));
        }
    }
}
