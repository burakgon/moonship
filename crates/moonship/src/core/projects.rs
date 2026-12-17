//! Bind project actions to this Core and its live layout.
use super::*;
use crate::projects::Call;
use crate::review::workspaces::Issue;

/// What a workspace starts with: its command and environment.
type Startup = (Vec<String>, Vec<String>);

/// The worker that asks found this agent as well. Start no other.
fn startup(agent: &str, executable: &str, task: Option<&str>, choice: &crate::models::Choice) -> Result<Startup, String> {
    let program = crate::review::workspaces::program(agent, task, choice).map_err(Issue::message)?;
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
            ["with-titles" | "with-tasks", rest @ ..] => (true, rest),
            args => (false, args),
        };
        if let Err(reason) = crate::projects::check_removed(args) {
            return Reply::Failed { reason };
        }
        let result = match args {
            ["ship-name", id] => self.projects.workspace_title(id).map(|text| Reply::Text { text }),
            ["ship-access"] => Ok(Reply::Text { text: String::new() }),
            // A project's setup runs in every new workspace: only a person
            // sets or ticks it, never a program in one of the Terminals.
            ["setup-access"] => match sys::peer_pid(client) {
                Some(pid) if self.owner_of(pid as Pid).is_none() => Ok(Reply::Text { text: String::new() }),
                _ => Err("A program in a Terminal cannot change a project's setup. Change it in the App.".into()),
            },
            // Files go to another computer from a person, as setups change.
            ["upload-access"] => match sys::peer_pid(client) {
                Some(pid) if self.owner_of(pid as Pid).is_none() => Ok(Reply::Text { text: String::new() }),
                _ => Err("A program in a Terminal cannot send files to another computer. Drop them in the App.".into()),
            },
            ["folder", id] => self.projects.folder(id).map(|text| Reply::Text { text }),
            // A worker from before 0.17 says a link after the folder.
            ["creation-slot", source, folder, _, args @ ..] => match args {
                [] | [_] => Ok(()),
                [_, agent, executable] => startup(agent, executable, None, &Default::default()).map(drop),
                _ => Err("Invalid launch.".into()),
            }.and_then(|()| self.projects.creation_slot(
                source, folder, args.first().copied().unwrap_or(""), (args.len() == 3).then_some(client),
            ))
                .map(|free| Reply::Text { text: if free { "ready" } else { "used" }.into() }),
            ["deletion", id] => self.may_leave(client, id).map(|facts| Reply::Text { text: facts.text() }),
            ["deleting", id, fate, terminals] => self.leave(client, id, *fate == "deleted", terminals),
            ["deleted", id] => self.projects.deleted(id, client).map(|()| Reply::Text { text: String::new() }),
            ["open", id] => startup("", "", None, &Default::default()).and_then(|program| self.open_workspace(id, program, None)).map(|terminal| Reply::Text {
                text: format!(r#"{{"version":1,"terminal":{terminal}}}"#),
            }),
            ["open", id, "--cwd", cwd] => startup("", "", None, &Default::default()).and_then(|program| self.open_workspace(id, program, Some(cwd))).map(|terminal| Reply::Text {
                text: format!(r#"{{"version":1,"terminal":{terminal}}}"#),
            }),
            ["session"] => self.open_session(None),
            ["session", "--cwd", cwd] => self.open_session(Some(cwd)),
            ["share", source, title, agent, executable, after @ ..] if crate::projects::first_after(after).is_some() => {
                let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                self.share_folder(source, title, None, agent, executable, task, &choice)
            }
            ["share-cwd", source, title, cwd, agent, executable, after @ ..] if crate::projects::first_after(after).is_some() => {
                let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                self.share_folder(source, title, Some(cwd), agent, executable, task, &choice)
            }
            ["open-created", source, folder, _, agent, executable, title, after @ ..] if crate::projects::first_after(after).is_some() => {
                let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                self.projects.remember_created(source, folder, title).map(|id| {
                    // The card survives a missing or changed startup program.
                    let terminal = startup(agent, executable, task, &choice).and_then(|program| self.open_new_workspace(&id, program, title)).unwrap_or(0);
                    Reply::Text { text: terminal.to_string() }
                })
            }
            // An earlier worker may send no title.
            ["open-created", source, folder, _, agent, executable] => self.projects.remember_created(source, folder, "").map(|id| {
                let terminal = startup(agent, executable, None, &Default::default()).and_then(|program| self.open_new_workspace(&id, program, "")).unwrap_or(0);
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
            Ok(Reply::ProjectSnapshot(snapshot)) => Reply::ProjectSnapshot(snapshot.folded()),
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

    /// A workspace of its own in a folder another one has. Nothing is saved
    /// for an agent that this computer cannot start.
    #[allow(clippy::too_many_arguments)]
    fn share_folder(&mut self, source: &str, title: &str, cwd: Option<&str>, agent: &str, executable: &str, task: Option<&str>, choice: &crate::models::Choice) -> Result<Reply, String> {
        let program = startup(agent, executable, task, choice)?;
        let (id, title) = self.projects.share(source, title, task)?;
        let terminal = self
            .open_workspace(&id, program, cwd)
            .map_err(|_| "Workspace saved. Open it from Projects to retry the terminal.")?;
        let name = task.map(|_| format!(r#","name":{}"#, crate::json::quoted(title.trim()))).unwrap_or_default();
        Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}{name}}}"#) })
    }

    /// Starts a new numbered Session anchored to the host's canonical home
    /// folder, launching its first shell in `cwd`, else `settings.folder`, else
    /// home.
    fn open_session(&mut self, cwd: Option<&str>) -> Result<Reply, String> {
        let home = crate::review::workspaces::home()
            .and_then(|p| p.to_str().map(str::to_owned))
            .ok_or("Cannot find the home folder on this computer.")?;
        let program = startup("", "", None, &Default::default())?;
        let default_dir = crate::settings::current()
            .start_folder()
            .and_then(|p| p.to_str().map(str::to_owned))
            .unwrap_or_else(|| home.clone());
        let dir = resolve_cwd(cwd, &default_dir);
        let (id, name) = self.projects.create_session(&home)?;
        let terminal = match self.open_in(&program.0, &dir, &program.1, None, Some(&id)) {
            Ok(terminal) => terminal,
            Err(_) => {
                self.projects.rollback(&id);
                return Err("Cannot start the shell. Check the settings on this computer.".into());
            }
        };
        self.keep_layout_now();
        Ok(Reply::Text {
            text: format!(
                r#"{{"version":1,"terminal":{terminal},"workspace":{},"name":{}}}"#,
                crate::json::quoted(&id),
                crate::json::quoted(&name),
            ),
        })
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

    /// A workspace just made: its project's setup runs first, where a
    /// person saved and ticked one, then its program, in one Terminal.
    fn open_new_workspace(&mut self, id: &str, program: Startup, title: &str) -> Result<u32, String> {
        let folder = self.projects.folder(id)?;
        let setup = crate::projects::setup::root_of(&folder)
            .filter(|root| *root != folder)
            .and_then(|root| crate::projects::setup::runs(&root).map(|command| (command, root)));
        let Some((command, root)) = setup else { return self.open_workspace(id, program, None) };
        let name = if title.is_empty() { Path::new(&folder).file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned() } else { title.to_owned() };
        self.begin = Some([command, root, folder, name]);
        let opened = self.open_workspace(id, program, None);
        self.begin = None;
        opened
    }

    fn open_workspace(&mut self, id: &str, (argv, env): Startup, cwd: Option<&str>) -> Result<u32, String> {
        let saved = self.projects.folder(id)?;
        let folder = resolve_cwd(cwd, &saved);
        let terminal = self
            .open_in(&argv, &folder, &env, None, Some(id))
            .map_err(|_| "Cannot start the shell. Check the settings on this computer.")?;
        self.keep_layout_now();
        Ok(terminal)
    }
}

/// Resolves an optional caller-supplied working directory on this host,
/// expanding a leading `~` and falling back when empty, malformed or missing.
fn resolve_cwd(cwd: Option<&str>, fallback: &str) -> String {
    let Some(raw) = cwd.filter(|s| {
        !s.is_empty()
            && s.len() <= 4096
            && !s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    }) else {
        return fallback.to_owned();
    };
    let expanded = if raw == "~" || raw.starts_with("~/") {
        let Some(home) = crate::review::workspaces::home()
            .and_then(|p| p.to_str().map(str::to_owned))
            .or_else(|| std::env::var("HOME").ok().filter(|h| h.starts_with('/')))
        else {
            return fallback.to_owned();
        };
        format!("{home}{}", &raw[1..])
    } else {
        raw.to_owned()
    };
    let path = Path::new(&expanded);
    if path.is_absolute() && path.is_dir() { expanded } else { fallback.to_owned() }
}
