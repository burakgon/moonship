//! Resolve the caller from the socket. Only the program we started in
//! a Helper can collect its questions or publish its answers.
use super::*;
use crate::consult::{self, Call, Question, Turn};

impl Core {
    pub(super) fn live(&self, id: u32) -> bool {
        self.terminals.get(&id).is_some_and(|t| !t.ended && t.exit_status.is_none())
    }

    pub(super) fn owner_of(&self, mut pid: Pid) -> Option<u32> {
        for _ in 0..64 {
            if pid <= 1 {
                break;
            }
            if let Some((&id, _)) = self.terminals.iter().find(|(_, t)| !t.ended && t.exit_status.is_none() && t.pid == pid) {
                return Some(id);
            }
            pid = sys::process(pid)?.parent;
        }
        None
    }

    pub(super) fn consult(&mut self, fd: RawFd, call: Call) -> Result<Option<Reply>, String> {
        let pid = sys::peer_pid(fd).ok_or("could not verify this caller")? as Pid;
        let owner = self.owner_of(pid);
        let helper = || {
            let id = owner.ok_or("no live Terminal owns that process")?;
            if self.terminals[&id].pid != pid {
                return Err("only the Helper can report its own answer");
            }
            let book = &self.layout.consultations;
            book.current(id).or_else(|| book.latest(id)).ok_or("no conversation for this Helper")
        };
        let reply = match call {
            Call::Start { mut question, env } => {
                // Explicit user action in the App. Open in the same folder
                // as a regular Helper and show the conversation immediately.
                if owner.is_some() || !self.live(question.parent) || !crate::directory::valid_name(&question.agent) {
                    return Err("choose a running Terminal in the App".into());
                }
                if let Some(folder) = sys::folder(self.terminals[&question.parent].pid) {
                    question.cwd = folder;
                }
                let Reply::Turns(turns) = self.begin_turn(question, env, true)? else { unreachable!() };
                Reply::Opened { id: turns[0].terminal }
            }
            Call::Ask { mut question, env } => {
                // Tools run outside the parent process tree in some CLIs.
                // They must name the opener. A real descendant cannot pick another.
                if let Some(id) = owner {
                    if question.parent != 0 && question.parent != id {
                        return Err(format!("this command belongs to Terminal {id}"));
                    }
                    question.parent = id;
                } else if question.parent == 0 {
                    return Err("run in a Moonship Terminal or specify --parent with its known id".into());
                }
                if !self.live(question.parent) {
                    return Err("the opening Terminal is no longer running".into());
                }
                if question.cwd.is_empty() {
                    question.cwd = sys::folder(self.terminals[&question.parent].pid)
                        .ok_or("cannot determine the opening Terminal's folder")?;
                }
                self.begin_turn(question, env, false)?
            }
            Call::Get { id, history } => {
                let book = &self.layout.consultations;
                let turn = book.all().iter().find(|t| t.id == id).ok_or("unknown or expired receipt")?;
                if owner.is_some_and(|o| o != turn.question.parent && o != turn.terminal) {
                    return Err("this receipt belongs to another Terminal".into());
                }
                Reply::Turns(if history { book.history(turn.terminal) } else { vec![turn.clone()] })
            }
            Call::Next => {
                let turn = helper()?;
                if !turn.pending() {
                    if let Some(old) = self.listening.insert(turn.terminal, fd) {
                        self.send(old, &Reply::Done);
                    }
                    return Ok(None);
                }
                Reply::Turns(self.layout.consultations.next(turn.terminal))
            }
            Call::Say { task, text, key } => {
                let turn = helper()?;
                let question = Question { agent: format!("@{}", turn.terminal), task, text, key, ..turn.question.clone() };
                self.begin_turn(question, Vec::new(), true)?
            }
            Call::Report { id, failed, answer } => {
                let turn = helper()?;
                if turn.id != id
                    && !self.layout.consultations.all().iter().any(|t| t.terminal == turn.terminal && t.id == id && !t.pending())
                {
                    return Err("the Helper has moved on to another turn".into());
                }
                let state = if failed { consult::State::Failed } else { consult::State::Answered };
                let finished = self.layout.consultations.finish(&id, state, answer)?;
                self.changed.insert(finished[0].terminal);
                self.keep_layout_now();
                Reply::Turns(finished)
            }
        };
        Ok(Some(reply))
    }

    fn begin_turn(&mut self, mut question: Question, env: Vec<String>, user: bool) -> Result<Reply, String> {
        question.check()?;
        let parent = question.parent;
        let book = &self.layout.consultations;
        let follow = match question.target()? {
            consult::Target::Helper(id) => Some(id),
            consult::Target::Program(_) => None,
        };
        let (terminal, number, depth) = if let Some(id) = follow {
            let previous = book.latest(id).ok_or("that Terminal is not accepting questions")?;
            if previous.question.parent != parent {
                return Err("that Helper belongs to another Terminal".into());
            }
            if !question.model.is_empty() && previous.question.model != question.model {
                return Err("choose the model when opening a Helper".into());
            }
            question.agent.clone_from(&previous.question.agent);
            question.model.clone_from(&previous.question.model);
            question.cwd.clone_from(&previous.question.cwd);
            (id, previous.number.saturating_add(1), previous.depth)
        } else {
            let depth = book.current(parent).or_else(|| book.latest(parent)).map_or(1, |t| t.depth.saturating_add(1));
            (self.next_id, 1, depth)
        };
        if let Some(t) = book.all().iter().find(|t| t.question.parent == parent && t.question.key == question.key) {
            if t.question == question && t.user == user && follow == (t.number > 1).then_some(t.terminal) {
                return Ok(Reply::Turns(vec![t.clone()]));
            }
            return Err("request key already used for a different turn".into());
        }
        if depth > consult::DEPTH {
            return Err("this branch has reached its limit of four nested consultations".into());
        }
        if !user && book.latest(parent).is_some() {
            let current = book.current(parent).ok_or("this Helper has no active turn")?;
            if (question.task && !current.question.task) || current.question.cwd != question.cwd {
                return Err("an Agent may only pass on work in its own assigned folder".into());
            }
        }
        let expired = book.expired(terminal, |id| self.live(id))?;
        if book.all().iter().filter(|t| t.pending()).count() >= consult::ACTIVE {
            return Err("too many concurrent tasks, wait for a reply".into());
        }
        let id = consult::receipt()?;
        let mut state = consult::State::Running;
        if follow.is_some() {
            if !self.live(terminal) {
                return Err("the Helper is closed".into());
            }
            if book.latest(terminal).is_some_and(Turn::pending) {
                state = consult::State::Queued;
            }
        } else {
            if env.is_empty() || env.iter().map(String::len).sum::<usize>() > 256 << 10 {
                return Err("invalid Helper environment".into());
            }
            let argv = [self.exe.display().to_string(), "consult-helper".into()];
            self.open(&argv, &question.cwd, &env, Some(parent)).map_err(|e| e.to_string())?;
        }
        let turn = Turn { id, terminal, number, depth, user, question, state, answer: String::new() };
        self.layout.consultations.push(turn.clone(), expired);
        self.changed.insert(terminal);
        self.keep_layout_now();
        if let Some(listener) = self.listening.remove(&terminal) {
            self.send(listener, &Reply::Turns(self.layout.consultations.next(terminal)));
        }
        Ok(Reply::Turns(vec![turn]))
    }
}
