//! Bind project actions to this Core and its live layout.
use super::*;
use crate::projects::Call;
use crate::review::workspaces::Issue;

/// What a workspace starts with: its command and environment.
type Startup = (Vec<String>, Vec<String>);

/// The worker that asks found this agent as well. Start no other.
fn startup(agent: &str, executable: &str) -> Result<Startup, String> {
    let program = crate::review::workspaces::program(agent).map_err(Issue::message)?;
    if !agent.is_empty() && program.0[0] != executable {
        return Err(Issue::Unavailable.message().into());
    }
    Ok(program)
}

impl Core {
    pub(super) fn project_request(&mut self, client: RawFd, call: Call) -> Reply {
        // A provider's own Ask is never permission to read or administer
        // Projects. Use the socket's process tree, as for the inbox.
        if !self.layout.consultations.all().is_empty()
            && sys::peer_pid(client).is_none_or(|pid| {
                self.owner_of(pid as Pid).is_some_and(|id| self.layout.consultations.latest(id).is_some())
            })
        {
            return Reply::Failed { reason: "Open Projects in the App or a shell.".into() };
        }
        let args: Vec<_> = call.0.iter().map(String::as_str).collect();
        let (titles, args) = match args.as_slice() {
            ["with-titles", rest @ ..] => (true, rest),
            args => (false, args),
        };
        // Check the user's snapshot and dispatch in the same Core turn.
        // A second client may already have answered a pending question.
        let args = match args {
            ["bot-run" | "bot-schedule", id, _, revision]
            | ["bot-edit", id, _, _, _, revision]
            | ["bot-remove", id, revision] => {
                if !self.projects.bot(id).is_ok_and(|b| b.revision() == *revision) {
                    return Reply::Failed {
                        reason: "This bot has changed. Refresh Bots and review it before trying again.".into(),
                    };
                }
                &args[..args.len() - 1]
            }
            args => args,
        };
        let result = match args {
            ["bot-run", id, message] => self.run_bot(id, message).map(|text| Reply::Text { text }),
            ["bot-stop", id, turn] => self.stop_bot(id, turn).map(Reply::ProjectSnapshot),
            ["bot-edit", id, ..] => self.edit_bot(id, args).map(Reply::ProjectSnapshot),
            ["bot-history", id] => self.projects.history(id).map(|text| Reply::Text { text }),
            ["folder", id] => self.projects.folder(id).map(|text| Reply::Text { text }),
            ["creation-slot", source, folder, link, title @ ..] if title.len() <= 1 => self.projects
                .creation_slot(source, folder, link, title.first().copied().unwrap_or(""))
                .map(|free| Reply::Text { text: if free { "ready" } else { "used" }.into() }),
            ["deletion", id] => self.may_leave(client, id).map(|facts| Reply::Text { text: facts.text() }),
            ["deleting", id, fate, terminals] => self.leave(client, id, *fate == "deleted", terminals),
            ["deleted", id] => self.projects.deleted(id, client).map(|()| Reply::Text { text: String::new() }),
            ["open", id] => startup("", "").and_then(|program| self.open_workspace(id, program)).map(|terminal| Reply::Text {
                text: format!(r#"{{"version":1,"terminal":{terminal}}}"#),
            }),
            ["share", source, title, agent, executable] => self.share_folder(source, title, agent, executable),
            ["open-created", source, folder, link, agent, executable, title @ ..] if title.len() <= 1 => self
                .projects
                .remember_created(source, folder, link, title.first().copied().unwrap_or(""))
                .map(|id| {
                    // The card survives a missing or changed startup program.
                    let terminal = startup(agent, executable).and_then(|program| self.open_workspace(&id, program)).unwrap_or(0);
                    Reply::Text { text: terminal.to_string() }
                }),
            _ => self.projects.apply(args, &self.layout.workspaces).map(Reply::ProjectSnapshot),
        };
        match result {
            Ok(Reply::ProjectSnapshot(mut snapshot)) if titles => {
                snapshot.titles = true;
                Reply::ProjectSnapshot(snapshot)
            }
            // A window from before an update, still open.
            Ok(Reply::ProjectSnapshot(snapshot)) => match snapshot.folded() {
                Some(snapshot) => Reply::ProjectSnapshot(snapshot),
                None => Reply::Failed { reason: "Could not list Projects. Restart Moonship.".into() },
            },
            Ok(reply) => reply,
            Err(reason) => Reply::Failed { reason },
        }
    }

    pub(super) fn remember_workspace(&mut self, id: u32, parent: Option<u32>, folder: &str) {
        let workspace = parent
            .and_then(|p| self.layout.workspaces.get(&p))
            .cloned()
            .or_else(|| self.projects.remember(folder).ok());
        if let Some(workspace) = workspace {
            self.layout.workspaces.insert(id, workspace);
        }
    }

    /// Piggyback on the Core's ordinary wait. With no scheduled Bots this
    /// reads no clock and installs no timer. Recheck after sleep or a clock
    /// change within a minute. A running or blocked Ask keeps the next slot.
    pub(super) fn bot_timeout(&mut self) -> Option<Duration> {
        let deadline = self.projects.next_run()?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        if now >= deadline
            && let Some(id) = self.projects.due(now)
        {
            let free = self
                .projects
                .bot(&id)
                .is_ok_and(|bot| self.layout.consultations.pending_for(bot.terminal).next().is_none());
            if free && self.run_bot(&id, "").is_err() {
                self.projects.launch_failed(&id);
            }
        }
        Some(Duration::from_secs(self.projects.next_run()?.saturating_sub(now).min(60)))
    }

    fn stop_bot(&mut self, id: &str, turn: &str) -> Result<crate::projects::Snapshot, String> {
        let bot = self.projects.bot(id)?;
        if turn.is_empty()
            || bot.turn != turn
            || !self.live(bot.terminal)
            || !self.layout.consultations.pending_for(bot.terminal).any(|t| t.id == turn)
        {
            return Err("This bot’s turn has changed. Refresh Bots.".into());
        }
        self.stop_turn(turn, false)?;
        self.projects.apply(&["list"], &self.layout.workspaces)
    }

    fn edit_bot(&mut self, id: &str, args: &[&str]) -> Result<crate::projects::Snapshot, String> {
        let old = self.projects.bot(id)?;
        let terminal = old.terminal;
        let follows_name = self.live(terminal) && self.layout.name(terminal) == old.name;
        let snapshot = self.projects.apply(args, &self.layout.workspaces)?;
        let bot = self.projects.bot(id)?;
        if follows_name && bot.terminal == terminal && self.layout.name(terminal) != bot.name {
            self.layout.rename(terminal, &bot.name)?;
            self.changed.insert(terminal);
            self.keep_layout_now();
        }
        Ok(snapshot)
    }

    fn run_bot(&mut self, id: &str, message: &str) -> Result<String, String> {
        let bot = self.projects.bot(id)?.clone();
        self.projects.check_history(id)?;
        let folder = self.projects.folder(&bot.workspace)?;
        let mut question = bot.question(folder, message)?;
        if self.live(bot.terminal) {
            question.agent = format!("@{}", bot.terminal);
            let reply = self.layout.consultations.waiting(bot.terminal).map(|t| t.id.clone());
            if reply.is_some() && message.trim().is_empty() {
                return Err("Reply to the bot’s question first.".into());
            }
            let Reply::Turns(turns) = self.begin_turn(question, Vec::new(), true, reply.as_deref(), false)? else {
                unreachable!()
            };
            let terminal = turns[0].terminal;
            return Ok(format!(r#"{{"version":1,"terminal":{terminal}}}"#));
        }
        let (_, _, mut env) = crate::cli::local_shell(&crate::settings::Settings::default());
        env.retain(|pair| !pair.starts_with("SSH_"));
        let Reply::Turns(turns) = self.begin_turn(question, env, true, None, true)? else { unreachable!() };
        let terminal = turns[0].terminal;
        self.layout.rename(terminal, &bot.name)?;
        self.keep_layout_now();
        Ok(format!(r#"{{"version":1,"terminal":{terminal}}}"#))
    }

    /// A workspace of its own in a folder another one has. Nothing is saved
    /// for an agent that this computer cannot start.
    fn share_folder(&mut self, source: &str, title: &str, agent: &str, executable: &str) -> Result<Reply, String> {
        let program = startup(agent, executable)?;
        let id = self.projects.share(source, title.trim())?;
        let terminal = self
            .open_workspace(&id, program)
            .map_err(|_| "Workspace saved. Open it from Projects to retry the terminal.")?;
        Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}}}"#) })
    }

    fn may_leave(&self, client: RawFd, id: &str) -> Result<crate::projects::Facts, String> {
        let terminals: Vec<u32> = self.layout.workspaces.iter().filter(|(_, w)| *w == id).map(|(&id, _)| id).collect();
        let asking = sys::peer_pid(client).and_then(|pid| self.owner_of(pid as Pid));
        if asking.is_some_and(|id| terminals.contains(&id)) {
            return Err("This shell closes with its workspace. Use another Terminal to delete it.".into());
        }
        self.projects.facts(id, &terminals)
    }

    /// Closes exactly the Terminals that the user has seen, and tells which
    /// process groups are then on their way out.
    fn leave(&mut self, client: RawFd, id: &str, folder: bool, terminals: &str) -> Result<Reply, String> {
        let facts = self.may_leave(client, id)?;
        if facts.terminals != terminals || folder && !facts.others.is_empty() {
            return Err(crate::review::workspaces::removal::CHANGED.into());
        }
        if !self.keeper_current {
            return Err("Restart Moonship before deleting a workspace.".into());
        }
        self.projects.leave(id, client);
        let mut groups = Vec::new();
        for id in terminals.split(',').filter_map(|id| id.parse().ok()) {
            if let Some(t) = self.terminals.get(&id).filter(|t| t.exit_status.is_none()) {
                groups.extend([Some(t.pid), sys::process(t.pid).map(|p| p.foreground)].into_iter().flatten());
            }
            self.close(id);
        }
        self.keep_layout_now();
        Ok(Reply::Text { text: groups.iter().map(Pid::to_string).collect::<Vec<_>>().join(" ") })
    }

    fn open_workspace(&mut self, id: &str, (argv, env): Startup) -> Result<u32, String> {
        let folder = self.projects.folder(id)?;
        let terminal = self
            .open_in(&argv, &folder, &env, None, Some(id))
            .map_err(|_| "Cannot start the shell. Check the settings on this computer.")?;
        self.keep_layout_now();
        Ok(terminal)
    }
}
