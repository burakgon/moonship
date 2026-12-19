//! Resolve the caller from the socket. Only the program we started in
//! a Helper can collect its questions or publish its answers.
use super::*;
use crate::consult::{self, Call, Question, State, Turn};

impl Core {
    pub(super) fn live(&self, id: u32) -> bool {
        self.terminals.get(&id).is_some_and(|t| !t.ended && t.exit_status.is_none())
    }

    /// The Terminal process `pid` works for: the one it runs in, or, for
    /// what an agent runs outside its Terminal, the one that shows the
    /// conversation it is run for. A session Claude Code took to the
    /// background runs its own; Codex's are run by the server all of a
    /// person's Codex share, and name their conversation.
    pub(super) fn owner_of(&self, pid: Pid) -> Option<u32> {
        // The Keeper started this Core, as it starts each Terminal's program.
        let keeper = std::os::unix::process::parent_id() as Pid;
        // A program the Keeper started that no Terminal is known by yet.
        let mut unheard = false;
        let mut at = pid;
        for _ in 0..64 {
            if at <= 1 {
                break;
            }
            let here = |id: u32, t: &Terminal| !t.ended && t.exit_status.is_none() && (t.pid == at || self.layout.shown_from_background(id) == Some(at));
            if let Some((&id, _)) = self.terminals.iter().find(|(id, t)| here(**id, t)) {
                return Some(id);
            }
            // A parent that cannot be read, as root's under `hidepid`: what
            // is left to place it by is its session and its terminal.
            let Some(process) = sys::process(at) else { break };
            let parent = process.parent;
            unheard |= parent == keeper && at != std::process::id() as Pid;
            at = parent;
        }
        // Gone to the background from a Terminal, as `( command & )` goes:
        // its parent is launchd, but it is in the Terminal's session still,
        // or on its terminal.
        if let Some(id) = self.terminal_of_session(pid) {
            return Some(id);
        }
        // Its Terminal was opened a moment ago and the Keeper's word of its
        // program is still on its way: a command its shell runs at once is
        // that Terminal's, where it is the one such Terminal.
        if unheard {
            let mut opening = self.terminals.iter().filter(|(_, t)| t.pid == 0 && !t.ended && t.exit_status.is_none());
            if let (Some((&id, _)), None) = (opening.next(), opening.next()) {
                return Some(id);
            }
        }
        let thread = codex::runs(pid)?;
        let shows = |id: &u32| self.layout.conversation(*id).is_some_and(|shown| shown.agent == "codex" && shown.session == thread);
        let chats = || self.layout.chats().into_iter().map(|(id, _)| id).find(|&id| self.live(id) && crate::chat::session_of(id).as_deref() == Some(&thread));
        self.terminals.keys().copied().find(|id| self.live(*id) && shows(id)).or_else(chats)
    }

    /// The live Terminal whose session process `pid` is in, or whose
    /// terminal is its controlling one.
    fn terminal_of_session(&self, pid: Pid) -> Option<u32> {
        let session = sys::session(pid);
        let tty = sys::process(pid).and_then(|process| process.tty);
        let live = self.terminals.iter().filter(|(id, _)| self.live(**id));
        live.into_iter()
            .find(|(_, t)| session == Some(t.pid) || tty.is_some() && sys::process(t.pid).and_then(|process| process.tty) == tty)
            .map(|(&id, _)| id)
    }

    /// Who process `pid` is: a person's, as the App's is, when it is in
    /// none of the Terminals, by its parents, its session or its controlling
    /// terminal, nor run for a conversation of one, nor inside tmux or
    /// screen, whose panes have sessions and terminals of their own. What
    /// cannot be placed counts as a program's. A guard against an agent's
    /// own commands, not a wall: a program of the person's own account can
    /// write the files they guard itself.
    pub(super) fn requester(&self, pid: Pid) -> Requester {
        // Up to launchd or init, through root's processes too, as `login`
        // and `sshd` are: a Terminal of this Core on the way is its.
        let terminal = |at: Pid| self.terminals.iter().any(|(&id, t)| self.live(id) && (t.pid == at || self.layout.shown_from_background(id) == Some(at)));
        let names = |at: Pid| {
            let name = sys::process(at).map(|process| process.name);
            let path = sys::program_path(at).and_then(|path| Some(path.file_name()?.to_str()?.to_owned()));
            name.into_iter().chain(path).collect()
        };
        match way_up(pid, terminal, sys::parent, names) {
            Way::Terminal | Way::Long => return Requester::Program,
            Way::Multiplexer => return Requester::Multiplexed,
            // Not even its own process reads: not one of the person's.
            Way::Unread(at) if at == pid => return Requester::Program,
            // A parent that cannot be read, as root's `sshd` is to a Bridge
            // where `/proc` hides others' processes: told by its session
            // and its terminal below.
            Way::Top | Way::Unread(_) => {}
        }
        // A session outlives its leader: one a Terminal began whose program
        // ended is still that Terminal's, where no process took its number.
        let Some(session) = sys::session(pid) else { return Requester::Program };
        let ended = |t: &Terminal| t.pid == session && sys::parent(session).is_none();
        if self.terminals.values().any(ended) || self.terminal_of_session(pid).is_some() || self.owner_of(pid).is_some() {
            return Requester::Program;
        }
        Requester::Person
    }

    /// Whether process `pid`, the one at the other end of a request, asks
    /// as a person; else the words that refuse it: a program in a Terminal
    /// cannot do what `cannot` says, and `then` says what a person does.
    pub(super) fn as_person(&self, pid: Option<u32>, cannot: &str, then: &str) -> Result<(), String> {
        match pid.map(|pid| self.requester(pid as Pid)) {
            Some(Requester::Person) => Ok(()),
            Some(Requester::Multiplexed) => Err(format!("A program cannot {cannot}. {INSIDE}")),
            _ => Err(format!("A program in a Terminal cannot {cannot}. {then}")),
        }
    }

    /// Whether the other end of `client` is the App: a person's process,
    /// as [`Self::requester`] tells, of Moonship's own program, started as
    /// the window is, that follows this Core's list as the window does.
    /// Not a wall either: a program of the person's own account can start
    /// the App itself.
    pub(super) fn as_app(&self, client: RawFd) -> bool {
        let Some(pid) = sys::peer_pid(client) else { return false };
        let words = sys::arguments(pid as Pid);
        let words: Vec<&str> = words.iter().skip(1).map(String::as_str).collect();
        let started = matches!(words.as_slice(), [] | ["app", ..] | ["--on", _, "app", ..]);
        let program = sys::program_path(pid as Pid).is_some_and(|path| path.file_name().is_some_and(|name| name == "moonship"));
        let follows = self.followers.keys().any(|&fd| sys::peer_pid(fd) == Some(pid));
        started && program && follows && matches!(self.requester(pid as Pid), Requester::Person)
    }

    /// Whether the other end of `client` is this computer's Bridge, which
    /// another computer's window reaches it through: a person's process
    /// of Moonship's own program, started as `bridge serve`, as ssh starts
    /// it.
    pub(super) fn as_bridge(&self, client: RawFd) -> bool {
        let Some(pid) = sys::peer_pid(client) else { return false };
        let words = sys::arguments(pid as Pid);
        let program = sys::program_path(pid as Pid).is_some_and(|path| path.file_name().is_some_and(|name| name == "moonship"));
        program && matches!(words.get(1..3), Some([bridge, serve]) if bridge == "bridge" && serve == "serve") && matches!(self.requester(pid as Pid), Requester::Person)
    }

    /// Unlike the CLI an MCP child can never stand in for a user, name
    /// another opener, or adopt another turn in a reused Helper.
    pub(super) fn tool_call(&mut self, fd: RawFd, terminal: u32, turn: &str, call: Call) -> Result<Option<Reply>, String> {
        let pid = sys::peer_pid(fd).ok_or("could not verify this caller")? as Pid;
        let book = &self.layout.consultations;
        if self.owner_of(pid) != Some(terminal) || !book.matches_turn(terminal, turn) {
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
    pub(super) fn tool_folder(&self, fd: RawFd, terminal: u32, turn: &str) -> Result<String, &'static str> {
        let pid = sys::peer_pid(fd).ok_or("cannot verify the calling process")? as Pid;
        let book = &self.layout.consultations;
        if self.owner_of(pid) != Some(terminal) || !self.live(terminal) || !book.matches_turn(terminal, turn) {
            return Err("open the review from your own active Terminal");
        }
        let changed = "the project folder changed. Start the review again from the current project";
        let folder = sys::folder(self.terminals[&terminal].pid).ok_or(changed)?;
        if !folder.starts_with('/') || folder.len() > 16_384 || folder.chars().any(char::is_control)
            || self.layout.folder(terminal) != Some(folder.as_str())
            || book.current(terminal).is_some_and(|t| t.question.cwd != folder) {
            return Err(changed);
        }
        Ok(folder)
    }

    pub(super) fn consult(&mut self, fd: RawFd, call: Call) -> Result<Option<Reply>, String> {
        let pid = sys::peer_pid(fd).ok_or("could not verify this caller")? as Pid;
        let owner = self.owner_of(pid);
        self.consult_as(fd, call, pid, owner)
    }

    fn consult_as(&mut self, fd: RawFd, call: Call, pid: Pid, owner: Option<u32>) -> Result<Option<Reply>, String> {
        let helper = || {
            let id = owner.ok_or("no live Terminal owns that process")?;
            if self.terminals[&id].pid != pid {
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
        let human = matches!(call, Call::HumanReply { .. } | Call::Continue { .. });
        if human && owner.is_some() {
            return Err("reply as yourself from the App".into());
        }
        let reply = match call {
            Call::Start { mut question, env } | Call::StartTab { mut question, env }
            | Call::StartIn { mut question,env,.. } => {
                // Explicit user action in the App. Open in the same folder
                // as a regular Helper and show the conversation immediately.
                if owner.is_some() || !self.live(question.parent) || !crate::directory::valid_name(&question.agent) {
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
            // A conversation can be a separate tab and still belong to
            // its opener's workspace. Preserve explicitly different CLI
            // directories.
            let workspace = if tab && (user || self.layout.folder(parent) == Some(question.cwd.as_str())) {
                self.layout.workspaces.get(&parent).cloned()
            } else {
                None
            };
            // Asked through a profile, it answers from that one's home.
            // Else an agent asked by one of its own kind answers from the
            // same home; any other from its own, as it was set up.
            let through = named.or_else(|| {
                Agent::offered(&question.agent).and_then(|agent| crate::profiles::read().alone(agent, self.layout.profile(parent)).map(crate::profiles::Profile::id))
            });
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
            question,
            state,
            answer: String::new(),
        };
        self.layout.consultations.push(turn.clone(), expired);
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

/// What the person is told where a request came from inside tmux or screen.
pub(super) const INSIDE: &str = "A shell inside tmux or screen counts as a program here. Use the App, or a shell outside it.";

/// Who asks: a person, a program, or one inside a server of terminals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Requester {
    Person,
    Program,
    Multiplexed,
}

/// What the way up from a process meets first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Way {
    /// A Terminal's process.
    Terminal,
    /// A server of terminals, as tmux and screen are, which leaves the
    /// Terminal's session and gives each pane a terminal of its own.
    Multiplexer,
    /// launchd or init.
    Top,
    /// A process whose parent cannot be read.
    Unread(Pid),
    /// More than any real way up: a loop.
    Long,
}

/// The way up from process `pid`, as `parent` tells each one's parent:
/// whether it meets a Terminal's process, as `terminal` knows them, or a
/// server of terminals, by the names `names` gives each, before the top.
pub(super) fn way_up(pid: Pid, terminal: impl Fn(Pid) -> bool, parent: impl Fn(Pid) -> Option<Pid>, names: impl Fn(Pid) -> Vec<String>) -> Way {
    let mut at = pid;
    for _ in 0..64 {
        if at <= 1 {
            return Way::Top;
        }
        if terminal(at) {
            return Way::Terminal;
        }
        if names(at).iter().any(|name| multiplexer(name)) {
            return Way::Multiplexer;
        }
        match parent(at) {
            Some(up) => at = up,
            None => return Way::Unread(at),
        }
    }
    Way::Long
}

/// Whether a process or program of this name serves terminals of its own:
/// tmux, tmate, screen, zellij, dtach, abduco or WezTerm's mux server, by
/// any version or title, as `tmux: server`, `SCREEN` or `screen-5.0.1` are.
fn multiplexer(name: &str) -> bool {
    let name = name.rsplit('/').next().unwrap_or(name);
    let name = name.split([' ', ':']).next().unwrap_or(name).to_ascii_lowercase();
    // A version after a dash, as Homebrew names screen's program.
    let name = match name.split_once('-') {
        Some((base, version)) if version.starts_with(|c: char| c.is_ascii_digit()) => base,
        _ => &name,
    };
    matches!(name, "tmux" | "tmate" | "screen" | "zellij" | "dtach" | "abduco" | "wezterm-mux-server")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up machine: each process's parent and names.
    fn way(pid: Pid, terminals: &[Pid], chain: &[(Pid, Option<Pid>, &str)]) -> Way {
        let parent = |at: Pid| chain.iter().find(|(p, ..)| *p == at).and_then(|(_, up, _)| *up);
        let names = |at: Pid| chain.iter().filter(|(p, ..)| *p == at).map(|(.., name)| (*name).to_owned()).collect();
        way_up(pid, |at| terminals.contains(&at), parent, names)
    }

    #[test]
    fn a_process_below_tmux_or_screen_is_a_program_wherever_that_server_began() {
        // An agent's shell in a tmux pane: the server left the Terminal's
        // session, and its parent is launchd.
        let tmux = [(900, Some(800), "moonship"), (800, Some(700), "zsh"), (700, Some(1), "tmux: server"), (600, Some(500), "tmux")];
        assert_eq!(way(900, &[500], &tmux), Way::Multiplexer);
        // Run in the foreground of a Terminal: the server is met first.
        let below = [(900, Some(800), "moonship"), (800, Some(700), "zsh"), (700, Some(500), "/usr/bin/tmux"), (500, Some(400), "zsh")];
        assert_eq!(way(900, &[500], &below), Way::Multiplexer);
        // Begun from another app's terminal, no Terminal of Moonship near.
        for server in ["SCREEN", "screen", "/opt/homebrew/Cellar/screen/5.0.1/bin/screen-5.0.1", "zellij", "dtach", "abduco", "tmux", "tmate", "/Applications/WezTerm.app/Contents/MacOS/wezterm-mux-server"] {
            let chain = [(900, Some(800), "moonship"), (800, Some(700), "bash"), (700, Some(1), server)];
            assert_eq!(way(900, &[], &chain), Way::Multiplexer, "{server}");
        }
        // Names that only begin as one does are not one.
        for other in ["screencapture", "screen-recorder", "tmuxinator-helper", "zsh", "wezterm-gui", "wezterm"] {
            let chain = [(900, Some(800), "moonship"), (800, Some(700), "bash"), (700, Some(1), other)];
            assert_eq!(way(900, &[], &chain), Way::Top, "{other}");
        }
        // A person's shell in another app, through root's login.
        let login = [(900, Some(800), "moonship"), (800, Some(300), "-zsh"), (300, Some(200), "login"), (200, Some(1), "Terminal")];
        assert_eq!(way(900, &[], &login), Way::Top);
        // In a Terminal: a program.
        let terminal = [(900, Some(800), "moonship"), (800, Some(500), "node"), (500, Some(400), "zsh")];
        assert_eq!(way(900, &[500], &terminal), Way::Terminal);
        // A parent that does not read stops the way there.
        let hidden = [(900, Some(800), "moonship"), (800, Some(42), "sshd-session"), (42, None, "")];
        assert_eq!(way(900, &[], &hidden), Way::Unread(42));
        // A loop is no way up.
        let round = [(900, Some(800), "a"), (800, Some(900), "b")];
        assert_eq!(way(900, &[], &round), Way::Long);
    }
}
