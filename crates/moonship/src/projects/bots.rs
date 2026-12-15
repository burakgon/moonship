//! A Bot is a saved Ask configuration. A user can choose only programs
//! discovered by Moonship on the computer that owns the workspace.
use crate::consult::Turn;
use crate::directory;
use crate::json::quoted;
use crate::wire::{Reader, Writer};
use std::os::unix::fs::MetadataExt;

pub(super) const MAX_BOTS: usize = 64;
pub(super) const MISSING: &str = "This bot is no longer saved. Refresh Bots.";

#[derive(Clone, Default, PartialEq)]
pub(crate) struct Bot {
    pub id: String,
    // A fresh seed per bot per Core. No instructions, messages or hashes
    // of them are part of the optimistic concurrency check.
    revision: u128,
    pub workspace: String,
    pub name: String,
    pub agent: String,
    /// An old Terminal can stay open after an agent change. Its future
    /// replies belong to that conversation even if the bot switches back.
    session: u32,
    pub instructions: String,
    pub minutes: u32,
    pub next: u64,
    approved: [u8; 32],
    /// Only the current Keeper can establish a live association.
    pub terminal: u32,
    pub turn: String,
    pub status: String,
}

fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && super::valid_label(name, 128)
}

fn valid_instructions(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= 4096 && !s.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}

impl Bot {
    fn initial_revision() -> Option<u128> {
        let mut bytes = [0; 16];
        crate::sys::random(&mut bytes).ok()?;
        Some(u128::from_be_bytes(bytes))
    }

    pub(super) fn changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn revision(&self) -> String {
        format!("{:032x}", self.revision)
    }

    pub(super) fn new(workspace: &str, name: &str, agent: &str, instructions: &str) -> Result<Self, String> {
        let mut bot = Self {
            id: crate::consult::receipt().map_err(|_| "Cannot create this bot.")?,
            revision: Self::initial_revision().ok_or("Cannot create this bot.")?,
            workspace: workspace.into(),
            ..Self::default()
        };
        bot.configure(name, agent, instructions)?;
        Ok(bot)
    }

    pub(super) fn configure(&mut self, name: &str, agent: &str, instructions: &str) -> Result<(), String> {
        if !valid_name(name) {
            return Err("Give this bot a one-line name up to 128 bytes.".into());
        }
        if !valid_instructions(instructions) {
            return Err("Enter instructions up to 4 KB.".into());
        }
        if !directory::valid_name(agent) || directory::program(agent).is_none() {
            return Err("Choose an installed Ask agent on this computer.".into());
        }
        if !self.agent.is_empty() && self.agent != agent {
            self.session = self.session.checked_add(1).ok_or("Create a new bot to change agents.")?;
            self.terminal = 0;
            self.status.clear();
        }
        self.pause();
        self.name = name.trim().into();
        self.agent = agent.into();
        self.instructions = instructions.into();
        Ok(())
    }

    pub(super) fn read(r: &mut Reader<'_>) -> Option<Self> {
        let id = r.str()?;
        let workspace = r.str()?;
        let name = r.str()?;
        let agent = r.str()?;
        let instructions = r.str()?;
        if !super::valid_id(&id)
            || !valid_name(&name)
            || !valid_instructions(&instructions)
            || !directory::valid_name(&agent)
        {
            return None;
        }
        let (session, minutes, next) = (r.u32()?, r.u32()?, r.u64()?);
        if !matches!(minutes, 0 | 60 | 1440 | 10080) || (minutes == 0) != (next == 0) {
            return None;
        }
        let approved = r.bytes()?.try_into().ok()?;
        let revision = Self::initial_revision()?;
        Some(Self {
            id,
            revision,
            workspace,
            name,
            agent,
            session,
            instructions,
            minutes,
            next,
            approved,
            ..Self::default()
        })
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.str(&self.id)
            .str(&self.workspace)
            .str(&self.name)
            .str(&self.agent)
            .str(&self.instructions)
            .u32(self.session)
            .u32(self.minutes)
            .u64(self.next)
            .bytes(&self.approved);
    }

    pub(super) fn json(&self) -> String {
        let receipt = if self.turn.is_empty() { String::new() } else { format!(r#","turn":{}"#, quoted(&self.turn)) };
        format!(
            r#"{{"id":{},"name":{},"workspace":{},"agent":{},"instructions":{},"minutes":{},"next":{},"terminal":{},"status":{}{receipt},"revision":"{}"}}"#,
            quoted(&self.id),
            quoted(&self.name),
            quoted(&self.workspace),
            quoted(&self.agent),
            quoted(&self.instructions),
            self.minutes,
            self.next,
            self.terminal,
            quoted(&self.status),
            self.revision()
        )
    }
}

pub(super) fn history(turns: &[Turn]) -> String {
    let mut messages = Vec::new();
    for turn in turns {
        messages.push(format!(r#"{{"role":"user","text":{}}}"#, quoted(&turn.question.text)));
        if !turn.answer.is_empty() {
            messages.push(format!(r#"{{"role":"assistant","text":{}}}"#, quoted(&turn.answer)));
        }
    }
    format!(r#"{{"version":1,"messages":[{}]}}"#, messages.join(","))
}

impl Bot {
    pub(super) fn owns(&self, question: &crate::consult::Question) -> bool {
        question.agent == self.agent && target(question) == Some((&self.id, self.session))
    }

    pub fn question(&self, cwd: String, message: &str) -> Result<crate::consult::Question, String> {
        if message.len() > 8192 || message.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
            return Err("Send a bot message up to 8 KB.".into());
        }
        if directory::program(&self.agent).is_none() {
            return Err("This bot’s agent is no longer installed. Edit the bot and choose an installed agent.".into());
        }
        let key = format!("bot.{}.{}.{}", self.id, self.session, crate::consult::receipt()?);
        let text = if message.trim().is_empty() { self.instructions.clone() } else { message.into() };
        Ok(crate::consult::Question { agent: self.agent.clone(), text, key, cwd, ..Default::default() })
    }
}

pub(super) fn target(question: &crate::consult::Question) -> Option<(&str, u32)> {
    if question.parent != 0 || question.task {
        return None;
    }
    let (id, rest) = question.key.strip_prefix("bot.")?.split_once('.')?;
    let (session, _) = rest.split_once('.')?;
    Some((id, session.parse().ok()?))
}

/// A reply typed directly in the Terminal gets a fresh request key from
/// the console. Preserve the association on that turn as well.
pub(crate) fn continue_ask(
    previous: &crate::consult::Question,
    next: &mut crate::consult::Question,
) -> Result<(), String> {
    if let Some((id, session)) = target(previous) {
        match target(next) {
            Some(chosen) if chosen != (id, session) => return Err("This conversation belongs to another bot.".into()),
            None => next.key = format!("bot.{id}.{session}.{}", next.key),
            Some(_) => {}
        }
        next.check()?;
    }
    Ok(())
}

pub(super) fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}

impl Bot {
    /// A recurring Ask is permission for these instructions, this interval
    /// and this workspace. Replacing the folder or program pauses it.
    fn binding(&self, folder: &str) -> Option<[u8; 32]> {
        let dir = std::fs::metadata(folder).ok()?;
        let path = directory::program(&self.agent)?.canonicalize().ok()?;
        let exe = std::fs::metadata(&path).ok()?;
        let mut w = Writer::default();
        w.tag(1)
            .str(&self.id)
            .u32(self.minutes)
            .str(&self.workspace)
            .str(&self.instructions)
            .str(folder)
            .u64(dir.dev())
            .u64(dir.ino())
            .str(&self.agent)
            .bytes(path.as_os_str().as_encoded_bytes())
            .u64(exe.dev())
            .u64(exe.ino())
            .u64(exe.size())
            .u64(exe.mtime() as u64)
            .u64(exe.mtime_nsec() as u64)
            // An installer can overwrite the same file and preserve mtime.
            .u64(exe.ctime() as u64)
            .u64(exe.ctime_nsec() as u64);
        Some(crate::sys::sha256(&w.finish()))
    }

    pub(super) fn pause(&mut self) {
        self.minutes = 0;
        self.next = 0;
        self.approved = [0; 32];
    }

    pub(super) fn schedule(&mut self, interval: &str, folder: &str) -> Result<(), String> {
        self.minutes = match interval {
            "60" => 60,
            "1440" => 1440,
            "10080" => 10080,
            _ => return Err("Choose hourly, daily, weekly or pause.".into()),
        };
        self.approved =
            self.binding(folder).ok_or("Check the workspace and installed agent before scheduling this bot.")?;
        self.next = now() + u64::from(self.minutes) * 60;
        Ok(())
    }

    pub(super) fn advance(&mut self, now: u64, folder: Option<&str>) -> bool {
        if folder.and_then(|f| self.binding(f)) != Some(self.approved) {
            self.pause();
            // A missed interval cannot replace a live turn. Its question
            // or stop control must remain usable while scheduling is off.
            if self.turn.is_empty() {
                self.status = "failed".into();
            }
            return false;
        }
        self.next = now.saturating_add(u64::from(self.minutes) * 60);
        true
    }
}
