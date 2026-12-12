//! A conversation has a stable address (the Helper) and an independent
//! receipt for every turn. Its record travels with the live layout only.
mod command;
mod console;
mod provider;
pub use command::run;
pub use console::helper;

use crate::wire::{Reader, Writer};

pub const QUESTION: usize = 16 << 10;
pub const ANSWER: usize = 64 << 10;
const RETAIN: usize = 64;
pub const ACTIVE: usize = 12;
pub const DEPTH: u32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Answered,
    Failed,
    Cancelled,
    Queued,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Answered => "answered",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Queued => "queued",
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Question {
    pub parent: u32,
    pub agent: String,
    pub model: String,
    pub task: bool,
    pub text: String,
    pub key: String,
    pub cwd: String,
}

impl std::fmt::Debug for Question {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Question").field("parent", &self.parent).field("agent", &self.agent).finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum Target<'a> {
    Program(&'a str),
    Helper(u32),
}

impl Question {
    pub fn target(&self) -> Result<Target<'_>, String> {
        match self.agent.strip_prefix('@') {
            Some(number) => crate::terminal_id(number).map(Target::Helper),
            None if crate::directory::valid_name(&self.agent) => Ok(Target::Program(&self.agent)),
            None => Err("choose an agent from moonship agents".into()),
        }
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.parent).str(&self.agent).str(&self.model).u32(self.task.into()).str(&self.text).str(&self.key).str(&self.cwd);
    }

    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self {
            parent: r.u32()?,
            agent: r.str()?,
            model: r.str()?,
            task: r.u32()? != 0,
            text: r.str()?,
            key: r.str()?,
            cwd: r.str()?,
        })
    }

    pub fn check(&self) -> Result<(), String> {
        if self.text.trim().is_empty() || self.text.len() > QUESTION {
            return Err(format!("send a non-empty message up to {QUESTION} bytes"));
        }
        if self.model.len() > 192 || self.model.starts_with('-') || self.model.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return Err("invalid model name".into());
        }
        if self.key.is_empty() || self.key.len() > 96 || !self.key.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)) {
            return Err("a request key takes 1–96 letters, numbers, dots, underscores or hyphens".into());
        }
        if !self.cwd.starts_with('/') || self.cwd.len() > 4096 {
            return Err("invalid working folder".into());
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Turn {
    pub id: String,
    pub terminal: u32,
    pub number: u32,
    pub depth: u32,
    pub user: bool,
    pub question: Question,
    pub state: State,
    pub answer: String,
}

impl std::fmt::Debug for Turn {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_struct("Turn").field("terminal", &self.terminal).field("state", &self.state).finish_non_exhaustive()
    }
}

impl Turn {
    pub fn write_all(w: &mut Writer, turns: &[Self]) {
        w.u32(turns.len() as u32);
        for t in turns {
            w.str(&t.id).u32(t.terminal).u32(t.number).u32(t.depth).u32(t.user.into());
            t.question.write(w);
            w.u32(t.state as u32).str(&t.answer);
        }
    }

    pub fn read_all(r: &mut Reader) -> Option<Vec<Self>> {
        let n = r.u32()? as usize;
        if n > RETAIN {
            return None;
        }
        let mut turns = Vec::new();
        for _ in 0..n {
            let (id, terminal, number, depth, user) = (r.str()?, r.u32()?, r.u32()?, r.u32()?, r.u32()? != 0);
            let question = Question::read(r)?;
            let state = match r.u32()? {
                0 => State::Running,
                1 => State::Answered,
                2 => State::Failed,
                3 => State::Cancelled,
                4 => State::Queued,
                _ => return None,
            };
            let answer = r.str()?;
            turns.push(Self { id, terminal, number, depth, user, question, state, answer });
        }
        Some(turns)
    }

    pub fn pending(&self) -> bool {
        matches!(self.state, State::Running | State::Queued)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Book(Vec<Turn>);

impl Book {
    pub fn write(&self, w: &mut Writer) {
        Turn::write_all(w, &self.0);
    }

    pub fn read(r: &mut Reader) -> Option<Self> {
        Turn::read_all(r).map(Self)
    }

    pub fn all(&self) -> &[Turn] {
        &self.0
    }

    pub fn latest(&self, terminal: u32) -> Option<&Turn> {
        self.0.iter().rev().find(|t| t.terminal == terminal)
    }

    pub fn current(&self, terminal: u32) -> Option<&Turn> {
        self.0.iter().find(|t| t.terminal == terminal && t.state == State::Running)
    }

    pub fn next(&self, terminal: u32) -> Vec<Turn> {
        self.0.iter().filter(|t| t.terminal == terminal && t.state != State::Queued).cloned().collect()
    }

    pub fn history(&self, terminal: u32) -> Vec<Turn> {
        self.0.iter().filter(|t| t.terminal == terminal).cloned().collect()
    }

    /// Never forget the address of a live Helper, or evict an unfinished turn.
    pub fn expired(&self, target: u32, live: impl Fn(u32) -> bool) -> Result<Option<usize>, String> {
        if self.0.len() < RETAIN {
            return Ok(None);
        }
        self.0
            .iter()
            .enumerate()
            .position(|(i, t)| {
                !t.pending()
                    && (t.terminal == target || !live(t.terminal) || self.0[i + 1..].iter().any(|later| later.terminal == t.terminal))
            })
            .map(Some)
            .ok_or_else(|| "close an unused Helper before opening another".into())
    }

    pub fn push(&mut self, turn: Turn, expired: Option<usize>) {
        if let Some(i) = expired {
            self.0.remove(i);
        }
        self.0.push(turn);
    }

    pub fn finish(&mut self, id: &str, state: State, answer: String) -> Result<Vec<Turn>, String> {
        let turn = self.0.iter_mut().find(|t| t.id == id).ok_or("unknown receipt")?;
        if !turn.pending() {
            if turn.state == state && turn.answer == answer {
                return Ok(vec![turn.clone()]);
            }
            return Err("that turn has already ended".into());
        }
        if answer.len() > ANSWER || answer.trim().is_empty() {
            return Err(format!("send a non-empty answer up to {ANSWER} bytes"));
        }
        turn.state = state;
        turn.answer = answer;
        let terminal = turn.terminal;
        let mut result = vec![turn.clone()];
        for next in self.0.iter_mut().filter(|t| t.terminal == terminal && t.state == State::Queued) {
            if state == State::Answered {
                next.state = State::Running;
                break;
            }
            next.state = State::Cancelled;
            next.answer = "not sent because the previous turn did not finish successfully".into();
            result.push(next.clone());
        }
        Ok(result)
    }

    pub fn ended(&mut self, terminal: u32, closed: bool) {
        for turn in self.0.iter_mut().filter(|t| t.terminal == terminal && t.pending()) {
            if closed || turn.state == State::Queued {
                turn.state = State::Cancelled;
                turn.answer = "the Helper closed before this turn finished".into();
            } else {
                turn.state = State::Failed;
                turn.answer = "the Helper ended before it answered".into();
            }
        }
    }
}

pub fn receipt() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    crate::sys::random(&mut bytes).map_err(|e| e.to_string())?;
    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}

#[derive(Debug, PartialEq)]
pub enum Call {
    Ask { question: Question, env: Vec<String> },
    Start { question: Question, env: Vec<String> },
    Get { id: String, history: bool },
    Next,
    Report { id: String, failed: bool, answer: String },
    Say { task: bool, text: String, key: String },
}

impl Call {
    pub fn write(&self, w: &mut Writer) {
        match self {
            Self::Ask { question, env } | Self::Start { question, env } => {
                w.u32(if matches!(self, Self::Start { .. }) { 6 } else { 1 });
                question.write(w);
                w.strs(env);
            }
            Self::Get { id, history } => {
                w.u32(2).str(id).u32((*history).into());
            }
            Self::Next => {
                w.u32(3);
            }
            Self::Report { id, failed, answer } => {
                w.u32(4).str(id).u32((*failed).into()).str(answer);
            }
            Self::Say { task, text, key } => {
                w.u32(5).u32((*task).into()).str(text).str(key);
            }
        }
    }

    pub fn read(r: &mut Reader) -> Option<Self> {
        Some(match r.u32()? {
            1 => Self::Ask { question: Question::read(r)?, env: r.strs()? },
            6 => Self::Start { question: Question::read(r)?, env: r.strs()? },
            2 => Self::Get { id: r.str()?, history: r.u32()? != 0 },
            3 => Self::Next,
            4 => Self::Report { id: r.str()?, failed: r.u32()? != 0, answer: r.str()? },
            5 => Self::Say { task: r.u32()? != 0, text: r.str()?, key: r.str()? },
            _ => return None,
        })
    }
}
