//! Resolve the caller from the socket. Only the program we started in
//! a Helper can collect its questions or publish its answers.
use super::*;
use crate::consult::{self, Call, Question, State, Turn};

impl Core {
    pub(super) fn live(&self, id: u32) -> bool {
        self.terminals.get(&id).is_some_and(|t| !t.ended && t.exit_status.is_none())
    }

    /// Whether the other end of `client` is the App: a person's process,
    /// as [`Self::who`] tells, of Moonship's own program, started as
    /// the window is, that follows this Core's list as the window does.
    /// Not a wall either: a program of the person's own account can start
    /// the App itself.
    pub(super) fn as_app(&self, client: RawFd) -> bool {
        let Some(pid) = sys::peer_pid(client) else { return false };
        let words = sys::arguments(pid as Pid);
        let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
        let started = matches!(words.as_slice(), [] | ["app", ..] | ["--on", _, "app", ..]);
        let follows = self.followers.keys().any(|&fd| sys::peer_pid(fd) == Some(pid));
        started && crate::chat::moonship_peer(Some(pid)) && follows && self.who(Some(pid)).person()
    }

    /// Whether the other end of `client` is this computer's Bridge, which
    /// another computer's window reaches it through: a person's process
    /// of Moonship's own program, started as `bridge serve`, as ssh starts
    /// it.
    pub(super) fn as_bridge(&self, client: RawFd) -> bool {
        let Some(pid) = sys::peer_pid(client) else { return false };
        let words = sys::arguments(pid as Pid);
        crate::chat::moonship_peer(Some(pid)) && matches!(words.get(1..3), Some([bridge, serve]) if bridge == "bridge" && serve == "serve") && self.who(Some(pid)).person()
    }

    /// Each Helper whose conversation the one chat shows, while its program
    /// runs, with the name the conversation is told by.
    pub(super) fn helper_chats(&self) -> Vec<(u32, String)> {
        let book = &self.layout.consultations;
        self.terminals.keys().filter(|id| self.live(**id)).filter_map(|&id| Some((id, book.session(id)?.to_owned()))).collect()
    }

    /// The program in Terminal `id` ended: with a Helper's, what was under
    /// way is over, and the list tells of no chat there any more.
    pub(super) fn helper_over(&mut self, id: u32) {
        self.layout.consultations.ended(id, false);
        self.layout_changed |= self.layout.consultations.latest(id).is_some();
    }

    /// What is told of a Helper's conversation to the program that shows it
    /// as a chat: where its record is, by the receipt of its latest turn as
    /// `message`, and in `reports` a number that changes with it. Only to a
    /// person's: what that program is told to say goes on as a person's.
    pub(super) fn helper_talk(&self, id: u32, client: RawFd) -> Option<Reply> {
        let book = &self.layout.consultations;
        let (session, latest) = (book.session(id)?, book.latest(id)?);
        if !self.live(id) || !self.who_asks(client).person() {
            return None;
        }
        Some(Reply::Talk {
            session: session.to_owned(),
            folder: latest.question.cwd.clone(),
            pid: self.terminals[&id].pid,
            status: String::new(),
            kind: String::new(),
            message: latest.id.clone(),
            reports: book.revision_of(id),
            agent: consult::HELPER.into(),
            keys: 0,
            cut: false,
        })
    }

    /// Unlike the CLI an MCP child can never stand in for a user, name
    /// another opener, or adopt another turn in a reused Helper.
    pub(super) fn tool_call(&mut self, fd: RawFd, terminal: u32, turn: &str, call: Call) -> Result<Option<Reply>, String> {
        let pid = sys::peer_pid(fd).ok_or("could not verify this caller")? as Pid;
        let book = &self.layout.consultations;
        if self.who_asks(fd).terminal() != Some(terminal) || !book.matches_turn(terminal, turn) {
            return Err("this agent’s turn ended. Start a new connection from the current turn".into());
        }
        let own = |id: &str| book.all().iter().any(|t| t.id == id && t.question.parent == terminal);
        let allowed = match &call {
            Call::Ask { question, .. } | Call::AskTab { question, .. } => question.parent == terminal,
            Call::Inbox { parent } => *parent == terminal,
            Call::Reply { parent, id, .. } | Call::Cancel { parent, id, .. } | Call::Resume { parent, id } => *parent == terminal && own(id),
            Call::Get { id, .. } | Call::Collected { id } => own(id),
            _ => false,
        };
        if !allowed { return Err("this operation is outside your conversation".into()); }
        self.consult_as(fd, call, pid, Some(terminal))
    }

    /// Project tools do not accept a path or trust MOONSHIP_TERMINAL.
    /// Bind them to the process that owns this socket and its live turn.
    /// Never substitute the foreground selection or a folder from OSC 7.
    pub(super) fn tool_folder(&mut self, fd: RawFd, terminal: u32, turn: &str) -> Result<String, &'static str> {
        sys::peer_pid(fd).ok_or("cannot verify the calling process")?;
        if self.who_asks(fd).terminal() != Some(terminal) || !self.live(terminal) || !self.layout.consultations.matches_turn(terminal, turn) {
            return Err("open the review from your own active Terminal");
        }
        // A shell is followed as it writes, a moment later: an agent that it
        // starts right after `cd` would find no project, and look no more.
        if SHELLS.contains(&self.layout.program(terminal)) {
            self.follow_folder(terminal);
        }
        let changed = "the project folder changed. Start the review again from the current project";
        let folder = sys::folder(self.terminals[&terminal].pid).ok_or(changed)?;
        if !folder.starts_with('/') || folder.len() > 16_384 || folder.chars().any(char::is_control)
            || self.layout.folder(terminal) != Some(folder.as_str())
            || self.layout.consultations.current(terminal).is_some_and(|t| t.question.cwd != folder) {
            return Err(changed);
        }
        Ok(folder)
    }

    pub(super) fn consult(&mut self, fd: RawFd, call: Call) -> Result<Option<Reply>, String> {
        if let Call::InChat { terminal, call } = call {
            return self.in_chat(fd, terminal, *call);
        }
        let pid = sys::peer_pid(fd).ok_or("could not verify this caller")? as Pid;
        let owner = self.who_asks(fd).terminal();
        self.consult_as(fd, call, pid, owner)
    }

    /// What the person does with a Helper in the chat that shows it counts
    /// as done in its own Terminal: it needs no opener that still runs, and
    /// waits, pauses and goes on as there. The table beside `who` refused a
    /// program before this.
    pub(super) fn in_chat(&mut self, fd: RawFd, terminal: u32, call: Call) -> Result<Option<Reply>, String> {
        let book = &self.layout.consultations;
        if !self.live(terminal) || !book.in_inbox(terminal) {
            return Err("the Helper is closed".into());
        }
        let own = |id: &str| book.all().iter().any(|t| t.id == id && t.terminal == terminal);
        let allowed = match &call {
            Call::Say { .. } => true,
            Call::Reply { id, .. } | Call::Cancel { id, .. } | Call::Resume { id, .. } => own(id),
            _ => false,
        };
        if !allowed { return Err("this operation is outside this conversation".into()); }
        let pid = self.terminals[&terminal].pid;
        self.consult_as(fd, call, pid, Some(terminal))
    }

    fn consult_as(&mut self, fd: RawFd, call: Call, pid: Pid, owner: Option<u32>) -> Result<Option<Reply>, String> {
        let helper = || {
            let id = owner.ok_or("no live Terminal owns that process")?;
            // On a busy computer it asks before the Keeper's word of its
            // number has come: until then it is known as that one's child.
            let its = self.terminals[&id].pid;
            let begun = its == 0 && sys::parent(pid) == Some(std::os::unix::process::parent_id() as Pid);
            if its != pid && !begun {
                return Err("only the Helper can report its own answer");
            }
            let book = &self.layout.consultations;
            book.current(id).or_else(|| book.latest(id)).ok_or("no conversation for this Helper")
        };
        let lookup = |id: &str| {
            let turn = self.layout.consultations.all().iter().find(|t| t.id == id).ok_or("unknown or expired receipt")?;
            if owner.is_some_and(|o| o != turn.question.parent && o != turn.terminal) {
                return Err("this receipt belongs to another Terminal");
            }
            Ok(turn)
        };
        // A receipt locates a result. To change a conversation from outside
        // its process tree, name its opener just as when sending an Ask.
        let control = |id: &str, parent: u32| -> Result<_, String> {
            let turn = lookup(id)?;
            let user = owner == Some(turn.terminal) && helper()?.terminal == turn.terminal;
            if !user && (owner.unwrap_or(parent) != turn.question.parent || (parent != 0 && parent != turn.question.parent)) {
                return Err("run in the opening Terminal or specify its known --parent id".into());
            }
            if !user && !self.live(turn.question.parent) {
                return Err("the opening Terminal is no longer running".into());
            }
            Ok((turn, user))
        };
        let tab = matches!(call, Call::AskTab { .. } | Call::StartTab { .. } | Call::StartIn {tab:true,..});
        let bound = matches!(call,Call::StartIn{..});
        // Only a person answers for the person and starts a Helper: the
        // table beside `who` refused a program before this.
        let human = matches!(call, Call::HumanReply { .. } | Call::Continue { .. });
        let reply = match call {
            Call::Start { mut question, env } | Call::StartTab { mut question, env }
            | Call::StartIn { mut question,env,.. } => {
                // Explicit user action in the App. Open in the same folder
                // as a regular Helper and show the conversation immediately.
                if !self.live(question.parent) || !crate::directory::valid_name(&question.agent) {
                    return Err("choose a running Terminal in the App".into());
                }
                let current=sys::folder(self.terminals[&question.parent].pid);
                if bound && current.as_deref()!=Some(&question.cwd) {
                    return Err("The project folder changed. Start a new task from the current folder.".into());
                }
                if let Some(folder)=current { question.cwd=folder; }
                let Reply::Turns(turns) = self.begin_turn(question, env, true, None, tab)? else { unreachable!() };
                Reply::Opened { id: turns[0].terminal }
            }
            Call::Ask { mut question, env } | Call::AskTab { mut question, env } => {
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
                    question.cwd =
                        sys::folder(self.terminals[&question.parent].pid).ok_or("cannot determine the opening Terminal's folder")?;
                }
                self.begin_turn(question, env, false, None, tab)?
            }
            Call::Get { id, history } => {
                let book = &self.layout.consultations;
                let turn = lookup(&id)?;
                Reply::Turns(if history { book.history(turn.terminal) } else { vec![turn.clone()] })
            }
            Call::Reply { parent, id, text, key } | Call::HumanReply { parent, id, text, key } => {
                let (turn, user) = control(&id, parent)?;
                // A clarification stays within the interrupted Ask or Task.
                // begin_turn rechecks the sender's current authority too.
                let question = Question { agent: format!("@{}", turn.terminal), text, key, ..turn.question.clone() };
                self.begin_turn(question, Vec::new(), user || human, Some(&id), false)?
            }
            Call::Continue { parent, id, task, text, key } => {
                let (turn, _) = control(&id, parent)?;
                let book = &self.layout.consultations;
                // Allow a lost acknowledgement to be recovered without
                // running twice. begin_turn verifies every field of a retry.
                let retry = book.all().iter().any(|t| t.question.parent == parent && t.question.key == key);
                if !retry && (book.latest(turn.terminal).is_none_or(|last| last.id != id)
                    || book.waiting(turn.terminal).is_some()
                    || book.paused(turn.terminal).next().is_some())
                {
                    return Err("the conversation has changed".into());
                }
                let question = Question { agent: format!("@{}", turn.terminal), task, text, key, ..turn.question.clone() };
                self.begin_turn(question, Vec::new(), true, None, false)?
            }
            Call::Overview => {
                if owner.is_some() {
                    return Err("a Terminal can only read its own inbox".into());
                }
                Reply::Turns(self.layout.consultations.overview())
            }
            Call::Inbox { parent } | Call::WaitInbox { parent, .. } => {
                if owner.is_some_and(|id| parent != 0 && parent != id) {
                    return Err("you can only read your own inbox".into());
                }
                let parent = owner.unwrap_or(parent);
                if !self.live(parent) {
                    return Err("use the opening Terminal or specify its known --parent id".into());
                }
                let ready = self.layout.consultations.inbox(parent);
                if let Call::WaitInbox { millis, .. } = call
                    && ready.is_empty() && millis > 0
                {
                    if millis > 86_400_000 || self.inboxes.contains_key(&fd) {
                        return Err("invalid inbox wait".into());
                    }
                    self.inboxes.insert(fd, (parent, Instant::now() + Duration::from_millis(millis.into())));
                    return Ok(None);
                }
                Reply::Turns(ready)
            }
            Call::Collected { id } => {
                let turn = lookup(&id)?;
                if owner.is_some_and(|o| o != turn.question.parent) {
                    return Err("only the opener collects a result".into());
                }
                if turn.unread && !turn.open() {
                    self.layout.consultations.collected(&id);
                    self.keep_layout_now();
                }
                Reply::Turns(Vec::new())
            }
            Call::Pending => {
                let terminal = helper()?.terminal;
                Reply::Turns(self.layout.consultations.pending_for(terminal).cloned().collect())
            }
            Call::Cancel { parent, id, queued_only } => {
                control(&id, parent)?;
                Reply::Turns(vec![self.stop_turn(&id, queued_only)?])
            }
            Call::Resume { parent, id } => {
                let (turn, user) = control(&id, parent)?;
                let terminal = turn.terminal;
                if !user {
                    let book = &self.layout.consultations;
                    for paused in book.paused(terminal) {
                        book.authorize(turn.question.parent, paused.question.task, &paused.question.cwd)?;
                    }
                }
                if !self.live(terminal) {
                    return Err("the Helper is closed".into());
                }
                let turn = self.layout.consultations.resume(&id, terminal)?;
                self.wake_helper(terminal);
                Reply::Turns(vec![turn])
            }
            Call::Next | Call::Watch { .. } => {
                let turn = helper()?;
                if !matches!(turn.state, State::Running | State::Stopping) {
                    if let Call::Watch { seen } = call {
                        let open = self.layout.consultations.pending_for(turn.terminal);
                        if open.clone().map(|t| &t.id).ne(&seen) {
                            return Ok(Some(Reply::Turns(open.cloned().collect())));
                        }
                    }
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
                self.begin_turn(question, Vec::new(), true, None, false)?
            }
            Call::Report { id, state, answer, ran } => {
                let turn = helper()?;
                if turn.id != id
                    && !self.layout.consultations.all().iter().any(|t| t.terminal == turn.terminal && t.id == id && !t.pending())
                {
                    return Err("the Helper has moved on to another turn".into());
                }
                let finished = self.layout.consultations.finish(&id, state, answer, ran)?;
                self.changed.insert(finished[0].terminal);
                self.keep_layout_now();
                Reply::Turns(finished)
            }
            // Taken apart before this, and never within another.
            Call::InChat { .. } => return Err("this operation is outside this conversation".into()),
        };
        Ok(Some(reply))
    }

    /// A layout change can finish a turn or close its opener. Recheck
    /// immediately on either event, otherwise sleep until the first deadline.
    pub(super) fn deliver_inboxes(&mut self) -> Option<Duration> {
        if self.inboxes.is_empty() {
            return None;
        }
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        let mut ready = Vec::new();
        for (&fd, &(parent, until)) in &self.inboxes {
            if !self.live(parent) {
                ready.push((fd, Reply::Failed { reason: "the opening Terminal is no longer running".into() }));
                continue;
            }
            if self.layout_changed || !self.changed.is_empty() || now >= until {
                let turns = self.layout.consultations.inbox(parent);
                if !turns.is_empty() || now >= until {
                    ready.push((fd, Reply::Turns(turns)));
                    continue;
                }
            }
            next = Some(next.map_or(until, |n| n.min(until)));
        }
        for (fd, reply) in ready {
            self.inboxes.remove(&fd);
            self.send(fd, &reply);
        }
        next.map(|until| until.saturating_duration_since(Instant::now()))
    }

    pub(super) fn begin_turn(&mut self, mut question: Question, env: Vec<String>, user: bool, reply_to: Option<&str>, tab: bool) -> Result<Reply, String> {
        question.check()?;
        // An agent named through a profile, as `claude@work` is: the turn
        // is its agent's, and the profile that of the Helper it opens.
        let named = question.profile().map(str::to_owned);
        if let Some(id) = &named {
            let (agent, _) = crate::profiles::named(id).ok_or("choose an agent from moonship agents")?;
            let profiles = crate::profiles::read();
            let profile = profiles.of(id).ok_or_else(|| format!("There is no profile called {id} on this computer."))?;
            profile.whole()?;
            if profile.runs().or_else(|| agent.program()).is_none() {
                return Err(format!("{} is not installed on this computer.", agent.title()));
            }
            question.agent = agent.name().to_owned();
        }
        let parent = question.parent;
        let book = &self.layout.consultations;
        let follow = match question.target()? {
            consult::Target::Helper(id) => Some(id),
            consult::Target::Program(_) => None,
        };
        let (terminal, number, depth) = if let Some(id) = follow {
            if tab {
                return Err("--tab opens a new conversation, choose a program instead of @id".into());
            }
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
        if !user {
            book.authorize(parent, question.task, &question.cwd)?;
        }
        let expired = book.expired(terminal, |id| self.live(id))?;
        if reply_to.is_none() && book.all().iter().filter(|t| t.open()).count() >= consult::ACTIVE {
            return Err("too many concurrent tasks, wait for a reply".into());
        }
        let id = consult::receipt()?;
        // A user answering on the card continues the opener's request. Carry
        // its delivery address over to the new receipt, regardless of sender.
        let unread = depth == 1 && (!user || (reply_to.is_some() && book.waiting(terminal).is_some_and(|t| t.unread)));
        let mut state = consult::State::Running;
        let answers = reply_to.and_then(|_| book.waiting(terminal)).map_or(0, |asked| asked.number);
        if follow.is_some() {
            if !self.live(terminal) {
                return Err("the Helper is closed".into());
            }
            if let Some(id) = reply_to {
                if book.waiting(terminal).is_none_or(|t| t.id != id) {
                    return Err("that question is no longer waiting for input".into());
                }
            } else if book.waiting(terminal).is_some() || book.paused(terminal).next().is_some() {
                state = State::Paused;
            } else if book.current(terminal).is_some() {
                state = consult::State::Queued;
            }
        } else {
            if env.is_empty() || env.iter().map(String::len).sum::<usize>() > 256 << 10 {
                return Err("invalid Helper environment".into());
            }
            let argv = [self.exe.display().to_string(), "consult-helper".into()];
            // A conversation can be a separate tab and still belong to its
            // opener's workspace, whatever folder an agent asked from.
            let workspace = match tab {
                true if user => self.layout.workspaces.get(&parent).cloned(),
                true => self.workspace_beside(parent, &question.cwd),
                false => None,
            };
            // Asked through a profile, it answers from that one's home.
            // Else an agent asked by one of its own kind answers from the
            // same home; any other from its own, as it was set up.
            let through = match named.is_none().then(|| Agent::offered(&question.agent)).flatten() {
                Some(agent) => crate::profiles::read().alone(agent, self.layout.profile(parent))?.map(crate::profiles::Profile::id),
                None => named,
            };
            self.open_in(&argv, &question.cwd, &env, (!tab).then_some(parent), workspace.as_deref(), through.as_deref().map(crate::profiles::Through::plain)).map_err(|e| e.to_string())?;
        }
        let turn = Turn {
            id,
            terminal,
            number,
            depth,
            user,
            unread,
            ran: false,
            history_shortened: false,
            answers,
            question,
            state,
            answer: String::new(),
        };
        self.layout.consultations.push(turn.clone(), expired);
        if user {
            self.wrote(terminal, seconds());
        }
        self.wake_helper(terminal);
        Ok(Reply::Turns(vec![turn]))
    }

    pub(super) fn stop_turn(&mut self, id: &str, queued_only: bool) -> Result<Turn, String> {
        let mut changed = Vec::new();
        let stopped = self.layout.consultations.stop(id, queued_only, &mut changed)?;
        for terminal in changed {
            self.wake_helper(terminal);
        }
        Ok(stopped)
    }

    fn wake_helper(&mut self, terminal: u32) {
        self.changed.insert(terminal);
        self.keep_layout_now();
        if let Some(listener) = self.listening.remove(&terminal) {
            // The Helper reissues its own version of Next or Watch. This
            // also refreshes a paused queue without starting a provider.
            self.send(listener, &Reply::Done);
        }
    }
}
