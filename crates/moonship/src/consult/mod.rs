//! A conversation has a stable address (the Helper) and an independent
//! receipt for every turn. Its record travels with the live layout only.
mod command;
mod console;
pub(crate) mod provider;
pub use command::run;
pub(crate) use command::{ToolClient, clean, json};
pub use console::helper;

use crate::wire::{Reader, Writer};

pub const QUESTION: usize = 16 << 10;
pub const ANSWER: usize = 64 << 10;
const RETAIN: usize = 64;

/// The bytes that one of them takes at least: its numbers, and the lengths of
/// its words.
const LEAST: usize = 56;
pub const ACTIVE: usize = 12;
pub const DEPTH: u32 = 4;
/// The agent of a conversation that is a Helper's, whichever agent it runs.
pub const HELPER: &str = "helper";
/// What a program is told that writes to a Helper as to a Terminal.
pub const BY_COMMAND: &str = "send a follow-up with moonship ask or assign";
/// What a message taken out of the queue ended with: it never began.
pub const REMOVED: &str = "removed before starting";

/// The composer can be in a different mode from the turn still running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ask,
    Task,
    Reply,
    ReplyTask,
}

impl Mode {
    pub fn suffix(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Task => "Task",
            Self::Reply => "Reply",
            Self::ReplyTask => "Reply to Task",
        }
    }

    pub fn split(title: &str) -> Option<(&str, Self)> {
        let (title, tag) = title.rsplit_once(" · ")?;
        [Self::Ask, Self::Task, Self::Reply, Self::ReplyTask].into_iter().find(|m| m.suffix() == tag).map(|m| (title, m))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Running,
    Answered,
    Failed,
    Cancelled,
    Queued,
    NeedsInput,
    Paused,
    Clarified,
    Stopping,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Answered => "answered",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Queued => "queued",
            Self::NeedsInput => "needs_input",
            Self::Paused => "paused",
            Self::Clarified => "clarified",
            Self::Stopping => "stopping",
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
    /// The profile it names its agent through, as `claude@work` does: the
    /// computer that opens the Helper knows whether there is one.
    pub fn profile(&self) -> Option<&str> {
        crate::profiles::named(&self.agent).filter(|(_, slug)| !slug.is_empty()).map(|_| self.agent.as_str())
    }

    pub fn target(&self) -> Result<Target<'_>, String> {
        match self.agent.strip_prefix('@') {
            Some(number) => crate::terminal_id(number).map(Target::Helper),
            None if crate::directory::valid_name(&self.agent) || self.profile().is_some() => Ok(Target::Program(&self.agent)),
            None => Err("choose an agent from moonship agents".into()),
        }
    }

    fn write(&self, w: &mut Writer) {
        w.u32(self.parent).str(&self.agent).str(&self.model).u32(self.task.into()).str(&self.text).str(&self.key).str(&self.cwd);
    }

    fn read(r: &mut Reader) -> Option<Self> {
        Some(Self { parent: r.u32()?, agent: r.str()?, model: r.str()?, task: r.u32()? != 0, text: r.str()?, key: r.str()?, cwd: r.str()? })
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
    /// The opening agent has not yet collected the result. Never inferred
    /// from whether the user happened to open the card.
    pub unread: bool,
    /// A provider process was started. Withdrawing a queued task must
    /// never put its instructions in the conversation sent to the model.
    pub ran: bool,
    /// Computed for the running turn when preparing its context.
    pub history_shortened: bool,
    /// The number of the turn whose question this one answers, 0 where it
    /// answers none: a question can be asked before messages of a lower
    /// number ran, so the numbers alone do not tell.
    pub answers: u32,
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
    /// A Helper from 0.1.14 can outlive a Handoff. It reads the full
    /// flag word as a boolean and knows only the first five states.
    pub fn for_previous_version(&mut self) {
        self.unread = false;
        self.ran = false;
        self.history_shortened = false;
        self.answers = 0;
        self.state = match self.state {
            State::Stopping => State::Running,
            State::Paused | State::NeedsInput => {
                if self.answer.is_empty() {
                    self.answer = "Queue paused. Open the Helper to continue.".into();
                }
                State::Failed
            }
            State::Clarified => State::Answered,
            state => state,
        };
    }

    pub fn write_all(w: &mut Writer, turns: &[Self]) {
        w.u32(turns.len() as u32);
        for t in turns {
            // A reader that knows no `answers` leaves the bits above alone.
            let flags = t.user as u32 | (t.unread as u32) << 1 | (t.ran as u32) << 2 | (t.history_shortened as u32) << 3 | t.answers.min(0xff_ffff) << 8;
            w.str(&t.id).u32(t.terminal).u32(t.number).u32(t.depth).u32(flags);
            t.question.write(w);
            w.u32(t.state as u32).str(&t.answer);
        }
    }

    pub fn read_all(r: &mut Reader) -> Option<Vec<Self>> {
        let n = r.count(LEAST)?;
        let mut turns = Vec::new();
        for _ in 0..n {
            let (id, terminal, number, depth, flags) = (r.str()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?);
            let (user, unread) = (flags & 1 != 0, flags & 2 != 0);
            let (ran, history_shortened, answers) = (flags & 4 != 0, flags & 8 != 0, flags >> 8);
            let question = Question::read(r)?;
            let state = match r.u32()? {
                0 => State::Running,
                1 => State::Answered,
                2 => State::Failed,
                3 => State::Cancelled,
                4 => State::Queued,
                5 => State::NeedsInput,
                6 => State::Paused,
                7 => State::Clarified,
                8 => State::Stopping,
                // One of a later version: what became of it is not known here.
                _ => State::Failed,
            };
            let answer = r.str()?;
            turns.push(Self { id, terminal, number, depth, user, unread, ran, history_shortened, answers, question, state, answer });
        }
        turns.drain(..turns.len().saturating_sub(RETAIN));
        Some(turns)
    }

    pub fn pending(&self) -> bool {
        matches!(self.state, State::Running | State::Queued | State::Stopping)
    }

    pub fn open(&self) -> bool {
        self.pending() || matches!(self.state, State::Paused | State::NeedsInput)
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

    pub fn pending_for(&self, terminal: u32) -> impl Iterator<Item = &Turn> + Clone {
        self.0.iter().filter(move |t| t.terminal == terminal && t.open())
    }

    pub fn paused(&self, terminal: u32) -> impl Iterator<Item = &Turn> {
        self.pending_for(terminal).filter(|t| t.state == State::Paused)
    }

    /// A short answer to a clarification ("Tablet") is not a new subject.
    /// Walk the execution order, not receipt numbers. A clarification can
    /// run ahead of already queued messages, and only follows Clarified.
    /// This is solely a display preview. Never substitute it in a turn,
    /// the provider's context or the opening agent's inbox.
    fn subject(&self, index: usize) -> &str {
        let t = &self.0[index];
        let mut subject = &t.question.text;
        for previous in self.0[..index].iter().rev().filter(|p| p.terminal == t.terminal) {
            if previous.state != State::Clarified || previous.number >= t.number
                || previous.question.parent != t.question.parent
                || previous.question.task != t.question.task {
                break;
            }
            subject = &previous.question.text;
        }
        subject
    }

    /// Overview for a human using the App. A helper's terminal can close
    /// before its result is reviewed. Keep every open or uncollected turn
    /// and the latest result per helper, without transferring large prompts,
    /// keys or answers on every update. Get reads the original by receipt.
    pub fn overview(&self) -> Vec<Turn> {
        fn preview(text: &str) -> String {
            let mut chars = text.chars();
            let mut short: String = chars.by_ref().take(256).collect();
            if chars.next().is_some() {
                short.push('…');
            }
            short
        }
        // Inbox clients use the opener's live number to verify each reply.
        // The Ask of a bot from before 0.17 has no opener.
        self.0.iter().enumerate().rev().filter(|(_, t)| t.question.parent != 0).filter(|(_, t)| {
            t.open() || t.unread || self.latest(t.terminal).is_some_and(|last| last.id == t.id)
        }).map(|(index, t)| {
            let mut row = t.clone();
            row.question.text = preview(self.subject(index));
            row.question.key.clear();
            row.answer = preview(&t.answer);
            row
        }).collect()
    }

    /// Whether Terminal `id` has a conversation that an inbox can show.
    pub fn in_inbox(&self, id: u32) -> bool {
        self.latest(id).is_some_and(|turn| turn.question.parent != 0)
    }

    /// A Sidebar subscriber only needs a new Overview when a turn is
    /// added, delivered or changes state. Content never rides the Sidebar.
    pub fn revision(&self) -> u64 {
        if self.0.iter().all(|t| t.question.parent == 0) { return 0; }
        Self::mark(&self.0)
    }

    /// The same of the turns of `terminal` alone, for who shows them.
    pub fn revision_of(&self, terminal: u32) -> u64 {
        Self::mark(self.0.iter().filter(|t| t.terminal == terminal))
    }

    fn mark<'a>(turns: impl IntoIterator<Item = &'a Turn>) -> u64 {
        let mut bytes = Vec::new();
        for turn in turns {
            bytes.extend_from_slice(turn.id.as_bytes());
            bytes.extend([0, turn.state as u8, turn.unread.into(), turn.ran.into()]);
        }
        u64::from_le_bytes(*crate::sys::sha256(&bytes).first_chunk().unwrap()).max(1)
    }

    /// What the conversation in `terminal` is told by for as long as it
    /// lasts: the receipt of its first turn, which of a live Helper's is the
    /// last one forgotten. A Terminal's number is used again, this never.
    /// None for one an inbox cannot show.
    pub fn session(&self, terminal: u32) -> Option<&str> {
        self.in_inbox(terminal).then(|| self.0.iter().filter(|t| t.terminal == terminal).min_by_key(|t| t.number))?.map(|t| t.id.as_str())
    }

    pub fn inbox(&self, parent: u32) -> Vec<Turn> {
        self.0
            .iter()
            .filter(|t| t.question.parent == parent && (t.unread && !t.pending() || !t.user && t.state == State::NeedsInput))
            .cloned()
            .collect()
    }

    /// A program may inherit a Helper's Terminal across several turns.
    /// Recheck the launching turn at dispatch time, including on retries.
    pub fn matches_turn(&self, terminal: u32, turn: &str) -> bool {
        match self.current(terminal) {
            Some(t) => t.state == State::Running && t.id == turn && !turn.is_empty(),
            None => turn.is_empty() && self.latest(terminal).is_none(),
        }
    }

    pub fn authorize(&self, parent: u32, task: bool, cwd: &str) -> Result<(), String> {
        if self.latest(parent).is_none() {
            return Ok(());
        }
        let current = self.current(parent).ok_or("this Helper has no active turn")?;
        if current.state == State::Stopping {
            return Err("the current turn was stopped".into());
        }
        if (task && !current.question.task) || current.question.cwd != cwd {
            return Err("an Agent may only pass on work in its own assigned folder".into());
        }
        Ok(())
    }

    pub fn latest(&self, terminal: u32) -> Option<&Turn> {
        self.0.iter().filter(|t| t.terminal == terminal).max_by_key(|t| t.number)
    }

    pub fn current(&self, terminal: u32) -> Option<&Turn> {
        self.0.iter().find(|t| t.terminal == terminal && matches!(t.state, State::Running | State::Stopping))
    }

    pub fn next(&self, terminal: u32) -> Vec<Turn> {
        let turns = self.0.iter().filter(|t| t.terminal == terminal);
        let mut history: Vec<_> = turns.clone().filter(|t| !t.open()).cloned().collect();
        if let Some(mut current) = self.current(terminal).cloned() {
            // A later clarification can run before a lower-numbered
            // paused turn. Only an actual eviction counts as missing.
            current.history_shortened = self.latest(terminal).is_some_and(|last| last.number as usize > turns.count());
            history.push(current);
        }
        history
    }

    pub fn waiting(&self, terminal: u32) -> Option<&Turn> {
        self.0.iter().find(|t| t.terminal == terminal && t.state == State::NeedsInput)
    }

    pub fn resume(&mut self, id: &str, terminal: u32) -> Result<Turn, String> {
        if self.current(terminal).is_some() || self.waiting(terminal).is_some() {
            return Err("answer the current question or finish the running turn first".into());
        }
        let mut paused = self.0.iter_mut().filter(|t| t.terminal == terminal && t.state == State::Paused);
        let first = paused.next().filter(|t| t.id == id).ok_or("choose the first paused message")?;
        first.state = State::Running;
        for t in paused {
            t.state = State::Queued;
        }
        Ok(first.clone())
    }

    pub fn history(&self, terminal: u32) -> Vec<Turn> {
        let mut turns: Vec<_> = self.0.iter().filter(|t| t.terminal == terminal).cloned().collect();
        turns.sort_by_key(|t| t.number);
        turns
    }

    pub fn collected(&mut self, id: &str) {
        if let Some(t) = self.0.iter_mut().find(|t| t.id == id && !t.open()) {
            t.unread = false;
        }
    }

    pub fn stop(&mut self, id: &str, queued_only: bool, changed: &mut Vec<u32>) -> Result<Turn, String> {
        let t = self.0.iter_mut().find(|t| t.id == id).ok_or("unknown receipt")?;
        let delegated = matches!(t.state, State::Running | State::Stopping | State::NeedsInput);
        match t.state {
            State::Queued | State::Paused => {
                t.state = State::Cancelled;
                t.answer = REMOVED.into();
            }
            State::Cancelled if !queued_only => (),
            _ if queued_only => return Err("this message is no longer queued".into()),
            State::NeedsInput => {
                t.state = State::Cancelled;
                t.answer = "question dismissed".into();
            }
            State::Running => t.state = State::Stopping,
            State::Stopping => (),
            _ => return Err("that turn has already ended".into()),
        }
        let result = t.clone();
        changed.push(result.terminal);
        if delegated {
            // Interrupt only the work spawned by this turn, never an independent
            // conversation which happens to share its parent.
            let prefix = format!("{id}-");
            let children: Vec<_> = self
                .0
                .iter()
                .filter(|child| child.open() && child.question.parent == result.terminal && child.question.key.starts_with(&prefix))
                .map(|child| child.id.clone())
                .collect();
            for child in children {
                self.stop(&child, false, changed)?;
            }
        }
        Ok(result)
    }

    /// Never forget the address of a live Helper, or evict an unfinished turn.
    pub fn expired(&self, target: u32, live: impl Fn(u32) -> bool) -> Result<Option<usize>, String> {
        if self.0.len() < RETAIN {
            return Ok(None);
        }
        // Keep one fixed memory budget. Prefer closed conversations, then
        // the oldest interior exchange in the largest live conversation.
        let mut counts = std::collections::BTreeMap::new();
        for t in &self.0 {
            *counts.entry(t.terminal).or_insert(0usize) += 1;
        }
        self.0
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                !t.open()
                    && (!t.unread || !live(t.question.parent))
                    && (t.terminal == target || !live(t.terminal) || self.latest(t.terminal).is_some_and(|last| last.id != t.id))
            })
            .min_by_key(|(index, t)| (live(t.terminal), t.number == 1, RETAIN - counts[&t.terminal], *index))
            .map(|(i, _)| Some(i))
            .ok_or_else(|| "collect results with moonship inbox and answer, or close an unused Helper".into())
    }

    pub fn push(&mut self, turn: Turn, expired: Option<usize>) {
        if let Some(i) = expired {
            self.0.remove(i);
        }
        if turn.state == State::Running {
            for prev in self.0.iter_mut().filter(|t| t.terminal == turn.terminal && t.state == State::NeedsInput) {
                prev.state = State::Clarified;
                prev.unread = false;
            }
            // The provider must see the clarification before any work it
            // unblocks, even on later turns. Receipt numbers stay stable.
            if let Some(i) = self.0.iter().position(|t| t.terminal == turn.terminal && t.state == State::Paused) {
                self.0.insert(i, turn);
                return;
            }
        }
        self.0.push(turn);
    }

    pub fn finish(&mut self, id: &str, state: State, answer: String, ran: bool) -> Result<Vec<Turn>, String> {
        let turn = self.0.iter_mut().find(|t| t.id == id).ok_or("unknown receipt")?;
        if !matches!(turn.state, State::Running | State::Stopping) {
            if (turn.state == state && turn.answer == answer) || turn.state == State::Cancelled {
                return Ok(vec![turn.clone()]);
            }
            return Err("that turn has already ended".into());
        }
        if answer.len() > ANSWER || answer.trim().is_empty() {
            return Err(format!("send a non-empty answer up to {ANSWER} bytes"));
        }
        let (state, answer) = if turn.state == State::Stopping { (State::Cancelled, "Stopped by request".into()) } else { (state, answer) };
        turn.state = state;
        turn.answer = answer;
        turn.ran = ran;
        let terminal = turn.terminal;
        let result = vec![turn.clone()];
        for next in self.0.iter_mut().filter(|t| t.terminal == terminal && t.state == State::Queued) {
            if state == State::Answered {
                next.state = State::Running;
                break;
            }
            next.state = State::Paused;
        }
        Ok(result)
    }

    pub fn ended(&mut self, terminal: u32, closed: bool) {
        for turn in self.0.iter_mut().filter(|t| t.terminal == terminal && t.open()) {
            if closed || turn.state != State::Running {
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
    AskTab { question: Question, env: Vec<String> },
    StartTab { question: Question, env: Vec<String> },
    /// Desktop task bound to the folder shown while writing. The host treats
    /// cwd exclusively as a precondition, never as a directory to choose.
    StartIn { question: Question, env: Vec<String>, tab:bool },
    Start { question: Question, env: Vec<String> },
    Get { id: String, history: bool },
    Next,
    Report { id: String, state: State, answer: String, ran: bool },
    Say { task: bool, text: String, key: String },
    Reply { parent: u32, id: String, text: String, key: String },
    HumanReply { parent: u32, id: String, text: String, key: String },
    /// Send the next user message, conditional on the last receipt shown.
    Continue { parent: u32, id: String, task: bool, text: String, key: String },
    Resume { parent: u32, id: String },
    Cancel { parent: u32, id: String, queued_only: bool },
    Pending,
    Inbox { parent: u32 },
    WaitInbox { parent: u32, millis: u32 },
    Overview,
    Collected { id: String },
    Watch { seen: Vec<String> },
    /// What the person does in the chat that shows the Helper in `terminal`:
    /// one of `Say`, `Reply`, `Cancel` and `Resume`, as in its own Terminal.
    InChat { terminal: u32, call: Box<Call> },
}

impl Call {
    pub fn write(&self, w: &mut Writer) {
        match self {
            Self::Ask { question, env } | Self::Start { question, env } | Self::AskTab { question, env } | Self::StartTab { question, env } => {
                w.u32(match self {
                    Self::Ask { .. } => 1,
                    Self::Start { .. } => 6,
                    Self::AskTab { .. } => 15,
                    Self::StartTab { .. } => 17,
                    _ => unreachable!(),
                });
                question.write(w);
                w.strs(env);
            }
            Self::StartIn {question,env,tab}=>{
                w.u32(19).u32((*tab).into());
                question.write(w);
                w.strs(env);
            }
            Self::Get { id, history } => {
                w.u32(2).str(id).u32((*history).into());
            }
            Self::Next => {
                w.u32(3);
            }
            Self::Report { id, state, answer, ran } => {
                w.u32(4)
                    .str(id)
                    .u32(match state {
                        State::Answered => 0,
                        State::NeedsInput => 2,
                        _ => 1,
                    })
                    .str(answer)
                    .u32((*ran).into());
            }
            Self::Say { task, text, key } => {
                w.u32(5).u32((*task).into()).str(text).str(key);
            }
            Self::Reply { parent, id, text, key } | Self::HumanReply { parent, id, text, key } => {
                w.u32(if matches!(self, Self::HumanReply { .. }) { 18 } else { 7 }).u32(*parent).str(id).str(text).str(key);
            }
            Self::Continue { parent, id, task, text, key } => {
                w.u32(20).u32(*parent).str(id).u32((*task).into()).str(text).str(key);
            }
            Self::Resume { parent, id } => {
                w.u32(8).u32(*parent).str(id);
            }
            Self::Cancel { parent, id, queued_only } => {
                w.u32(9).u32(*parent).str(id).u32((*queued_only).into());
            }
            Self::Pending => {
                w.u32(10);
            }
            Self::Overview => {
                w.u32(14);
            }
            Self::WaitInbox { parent, millis } => {
                w.u32(16).u32(*parent).u32(*millis);
            }
            Self::Inbox { parent } => {
                w.u32(11).u32(*parent);
            }
            Self::Collected { id } => {
                w.u32(12).str(id);
            }
            Self::Watch { seen } => {
                w.u32(13).strs(seen);
            }
            Self::InChat { terminal, call } => {
                w.u32(21).u32(*terminal);
                call.write(w);
            }
        }
    }

    pub fn read(r: &mut Reader) -> Option<Self> {
        Some(match r.u32()? {
            1 => Self::Ask { question: Question::read(r)?, env: r.strs()? },
            6 => Self::Start { question: Question::read(r)?, env: r.strs()? },
            2 => Self::Get { id: r.str()?, history: r.u32()? != 0 },
            3 => Self::Next,
            4 => Self::Report {
                id: r.str()?,
                state: match r.u32()? {
                    0 => State::Answered,
                    1 => State::Failed,
                    2 => State::NeedsInput,
                    _ => return None,
                },
                answer: r.str()?,
                // Reports sent by a 0.1.14 Helper end with the answer.
                ran: r.u32().is_some_and(|n| n != 0),
            },
            5 => Self::Say { task: r.u32()? != 0, text: r.str()?, key: r.str()? },
            7 => Self::Reply { parent: r.u32()?, id: r.str()?, text: r.str()?, key: r.str()? },
            8 => Self::Resume { parent: r.u32()?, id: r.str()? },
            9 => Self::Cancel { parent: r.u32()?, id: r.str()?, queued_only: r.u32()? != 0 },
            10 => Self::Pending,
            11 => Self::Inbox { parent: r.u32()? },
            12 => Self::Collected { id: r.str()? },
            13 => Self::Watch { seen: r.strs()? },
            14 => Self::Overview,
            15 => Self::AskTab { question: Question::read(r)?, env: r.strs()? },
            16 => Self::WaitInbox { parent: r.u32()?, millis: r.u32()? },
            17 => Self::StartTab { question: Question::read(r)?, env: r.strs()? },
            18 => Self::HumanReply { parent: r.u32()?, id: r.str()?, text: r.str()?, key: r.str()? },
            19 => Self::StartIn { tab:match r.u32()? { 0=>false,1=>true,_=>return None }, question:Question::read(r)?,env:r.strs()? },
            20 => Self::Continue {
                parent: r.u32()?, id: r.str()?,
                task: match r.u32()? { 0 => false, 1 => true, _ => return None },
                text: r.str()?, key: r.str()?,
            },
            21 => {
                let terminal = r.u32()?;
                // One within another is no request, however many there are.
                if r.0.get(..4)? == 21u32.to_le_bytes() {
                    return None;
                }
                Self::InChat { terminal, call: Box::new(Self::read(r)?) }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn what_is_done_in_a_helpers_chat_is_one_request_and_never_holds_another_of_its_kind() {
        let said = Call::InChat { terminal: 7, call: Box::new(Call::Say { task: true, text: "Fix it".into(), key: "k1".into() }) };
        let bytes = |call: &Call| {
            let mut w = Writer::default();
            call.write(w.tag(40));
            w.finish()[5..].to_vec()
        };
        assert_eq!(Call::read(&mut Reader(&bytes(&said))), Some(said));
        // Nested as deep as a message is long, it is refused at the second.
        let nested: Vec<u8> = (0..1 << 20).flat_map(|n: u32| (if n.is_multiple_of(2) { 21 } else { 7u32 }).to_le_bytes()).collect();
        assert_eq!(Call::read(&mut Reader(&nested)), None);
    }

    #[test]
    fn a_reply_names_the_question_it_answers_and_a_reader_of_before_reads_the_same_flags() {
        let mut reply = message(2, 5, "Tablet", State::Running);
        (reply.user, reply.unread, reply.ran, reply.answers) = (true, false, true, 3);
        let mut w = Writer::default();
        Turn::write_all(w.tag(1), std::slice::from_ref(&reply));
        let bytes = w.finish();
        assert_eq!(Turn::read_all(&mut Reader(&bytes[5..])), Some(vec![reply.clone()]));
        // After the count, the receipt and three numbers: the user's, and
        // it ran, as they stood.
        let at = 5 + 4 + 4 + reply.id.len() + 3 * 4;
        assert_eq!(u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) & 0xff, 0b101);
        // The first Helpers took the whole word for one answer.
        reply.user = false;
        reply.for_previous_version();
        let mut w = Writer::default();
        Turn::write_all(w.tag(1), &[reply]);
        assert_eq!(w.finish()[at..at + 4], [0; 4]);
    }

    #[test]
    fn a_conversation_keeps_its_name_while_it_goes_on_and_a_change_of_it_is_seen_in_it_alone() {
        let mut book = Book::default();
        book.push(message(2, 1, "Check the layout", State::Running), None);
        book.push(message(3, 1, "Another", State::Running), None);
        let (own, other) = (book.revision_of(2), book.revision_of(3));
        book.finish("2-1", State::Answered, "Done".into(), true).unwrap();
        book.push(message(2, 2, "And the phone", State::Running), None);
        assert_eq!((book.session(2), book.session(3), book.session(4)), (Some("2-1"), Some("3-1"), None));
        assert!(book.revision_of(2) != own && book.revision_of(3) == other);
    }

    fn message(terminal: u32, number: u32, text: &str, state: State) -> Turn {
        Turn {
            id: format!("{terminal}-{number}"), terminal, number,
            depth: 1, user: false, unread: true, ran: false, history_shortened: false, answers: 0,
            question: Question { parent: 42, text: text.into(), key: "sensitive".into(), ..Default::default() },
            state, answer: String::new(),
        }
    }

    #[test]
    fn clarification_titles_follow_execution_without_rewriting_input_or_another_task() {
        let mut book=Book::default();
        book.push(message(2, 1, "Check the layout", State::NeedsInput), None);
        book.push(message(3, 1, "Other terminal", State::Answered), None);
        book.push(message(2, 2, "Run tests", State::Paused), None);
        book.push(message(2, 3, "Phone", State::Running), None);
        book.finish("2-3", State::NeedsInput, "Which view?".into(),true).unwrap();
        book.push(message(2, 4, "Settings", State::Running), None);
        let before = book.clone();
        let rows = book.overview();
        assert_eq!(book,before);
        assert!(rows.iter().all(|t| t.question.key.is_empty()));
        let subject = |id:&str| rows.iter().find(|r|r.id==id).unwrap().question.text.as_str();
        assert_eq!(subject("2-4"),"Check the layout");
        assert_eq!(subject("3-1"),"Other terminal");
        assert_eq!(subject("2-2"),"Run tests");
        assert_eq!(book.current(2).unwrap().question.text, "Settings");
        assert_eq!(book.history(2)[2].question.text, "Phone");
    }
}
