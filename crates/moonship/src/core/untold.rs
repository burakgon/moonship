//! Claude Code tells how it is resumed only where Moonship was set up in it.
//! One that does not writes down which conversation it has all the same, and
//! that is looked up here, so that its tab comes back after a restart of the
//! computer with what was said in it. Nothing else is made of it: what a chat or
//! a phone shows of an agent needs to be told what it asks.

use super::*;

/// A Claude Code that tells nobody, in the Terminal it is of.
#[derive(Clone, PartialEq)]
pub(super) struct Found {
    pid: Pid,
    started: u64,
    /// Where it keeps its own.
    home: PathBuf,
    session: String,
    folder: String,
    /// Claude Code keeps it by now: from its first message on, or since a person
    /// named it. Before that there is nothing to come back to.
    pub(super) kept: bool,
}

impl Found {
    fn lives(&self) -> bool {
        sys::process(self.pid).is_some_and(|process| process.started == self.started)
    }
}

impl Core {
    /// Finds which conversation the Claude Code in Terminal `id` has, where
    /// that does not tell.
    pub(super) fn find_claude(&mut self, id: u32) {
        let found = self.claude_there(id);
        if self.claudes.get(&id) == found.as_ref() {
            return;
        }
        match found {
            // It ended since.
            Some(found) if !self.hear_end(found.pid) => return,
            Some(found) => drop(self.claudes.insert(id, found)),
            None => drop(self.claudes.remove(&id)),
        }
        self.restore_changed = true;
    }

    fn claude_there(&self, id: u32) -> Option<Found> {
        let (known, t) = (self.claudes.get(&id), self.terminals.get(&id)?);
        let lives = known.filter(|known| known.lives());
        let runs = !t.ended && t.exit_status.is_none() && t.asleep().is_none() && (t.typed.agent == Some(Agent::Claude) || self.layout.program(id) == Agent::Claude.name());
        // Of two it is the one in front, where Ctrl-Z stopped the other. With both
        // of them stopped it is the one before, and so is one that ended, for its
        // grace, should the computer go down.
        let before = lives.map(|known| known.pid);
        let front = || runs.then(|| Self::front_of(t.pid).and_then(claude::in_front)).flatten().filter(|pid| before.is_none() || has_terminal(*pid));
        let Some(pid) = before.filter(|pid| has_terminal(*pid)).or_else(front).or(before) else { return known.cloned() };
        // One that tells by itself knows best.
        if self.layout.resume(id, pid).is_some() {
            return None;
        }
        let same = lives.filter(|known| known.pid == pid);
        let home = same.map(|known| known.home.clone()).or_else(|| claude::home_of(pid))?;
        // One that left its own to the background, or wrote nothing down yet.
        let Some(session) = claude::own_session(pid, &home).filter(|session| !session.background && !session.left()) else { return known.cloned() };
        let kept = same.is_some_and(|known| known.kept && known.session == session.id) || crate::chat::claude_record(&home, &session.id).is_some();
        // Where nothing was said in it yet, the other is what there is to come
        // back to.
        if !kept && same.is_none() && lives.is_some_and(|known| known.kept) {
            return known.cloned();
        }
        Some(Found { pid, started: sys::process(pid)?.started, home, session: session.id, folder: session.folder, kept })
    }

    /// Process `pid` is gone, or is the one that began at `running`: what was
    /// found of it is over with it.
    pub(super) fn claude_gone(&mut self, pid: Pid, running: Option<u64>) {
        let before = self.claudes.len();
        self.claudes.retain(|_, found| found.pid != pid || Some(found.started) == running);
        self.restore_changed |= self.claudes.len() != before;
    }

    /// How those that were found are resumed, each in its Terminal.
    pub(super) fn claudes_kept(&self) -> impl Iterator<Item = (u32, Pid, Resume)> {
        self.claudes.iter().filter(|(_, found)| found.kept).filter_map(|(&id, found)| {
            let depth = depth_below(found.pid, self.terminals.get(&id)?.pid);
            let argv = crate::conversations::command("claude", &found.session)?;
            Some((id, found.pid, Resume { started: found.started, depth, uid: sys::uid(), time: 0, argv, cwd: String::new(), folder: found.folder.clone() }))
        })
    }
}
