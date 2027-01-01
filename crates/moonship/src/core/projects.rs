//! Bind project actions to this Core and its live layout.
use super::*;
use crate::projects::{Call, Catalog};
use crate::review::workspaces::Issue;

/// What a workspace starts with: its command and environment.
type Startup = (Vec<String>, Vec<String>);

/// How long a conversation that was resumed may take until its agent tells
/// that it has it.
const COMES: Duration = Duration::from_secs(30);

/// The profile a new workspace's agent word names; empty for a Terminal
/// only, none for a program that is no agent's.
pub(super) fn started(agent: &str) -> Option<String> {
    if agent.is_empty() { Some(String::new()) } else { crate::projects::started::word(agent) }
}

/// The worker that asks found this agent as well. Start no other.
pub(super) fn startup(agent: &str, executable: &str, task: Option<&str>, choice: &crate::models::Choice) -> Result<Startup, String> {
    let program = crate::review::workspaces::program(agent, task, choice).map_err(Issue::message)?;
    if !agent.is_empty() && program.0[0] != executable {
        return Err(Issue::Unavailable.message().into());
    }
    Ok(program)
}

/// The name of a row that is another's now stays with its first Terminal, as
/// the row stood for the conversation in it, unless a person named that.
pub(super) fn keep_names(projects: &mut crate::projects::Catalog, layout: &mut Layout) {
    for id in layout.terminals() {
        if layout.name(id).is_empty()
            && let Some(name) = layout.workspaces.get(&id).and_then(|row| projects.take_name(row))
        {
            let _ = layout.rename(id, &name.chars().take(crate::layout::NAME_MAX).collect::<String>());
        }
    }
}

/// The rows that somebody comes back to though nothing is open in them: those
/// of the tabs that wait beside the file at `path`, of sessions before that of
/// the Keeper `mine`, and those that the runs of scheduled tasks were in, which
/// each task lists. None where one of these cannot be read now.
fn awaited(path: Option<&Path>, mine: restore::Owner) -> Option<BTreeSet<String>> {
    let mut rows = crate::tasks::store::all_were_in()?;
    if let Some(path) = path {
        let waits = restore::waits::waits(path, mine, &BTreeMap::new());
        if !waits.unread.is_empty() {
            return None;
        }
        rows.extend(waits.sessions.into_iter().flat_map(|session| session.saved.layout.workspaces.into_values()));
    }
    Some(rows)
}

/// The timer that asks again for a list that is not there, or does not read.
pub(super) const TIMER: usize = (1 << 39) + 6;

/// How a conversation is opened again.
#[derive(Default)]
pub(super) struct Again<'a> {
    pub chat: bool,
    /// The profile whose own folder keeps it, where one does.
    pub through: Option<&'a str>,
    /// The Terminal of the conversation it is a copy of, and how it goes on.
    pub beside: Option<u32>,
    pub how: crate::chat::CarriedAs,
    /// The row it is opened in, and what its Terminal is called, of one that
    /// comes from another computer.
    pub within: Option<&'a str>,
    pub name: Option<&'a str>,
}

impl Core {
    pub(super) fn project_request(&mut self, client: RawFd, call: Call) -> Reply {
        // A provider's own Ask is never permission to read or administer
        // Projects. Use the socket's process tree, as for the inbox.
        if !self.layout.consultations.all().is_empty()
            && {
                let who = self.who_asks(client);
                who == crate::who::Who::Unseen || who.terminal().is_some_and(|id| self.layout.consultations.latest(id).is_some())
            }
        {
            return Reply::Failed { reason: "Open Projects in the App or a shell.".into() };
        }
        let args: Vec<_> = call.0.iter().map(String::as_str).collect();
        // What the worker that asks can read of a list: the names people
        // gave, and what is without a project.
        let (titles, temps, args) = match args.as_slice() {
            ["with-temps", rest @ ..] => (true, true, rest),
            ["with-titles" | "with-tasks", rest @ ..] => (true, false, rest),
            args => (false, false, args),
        };
        if let Err(reason) = crate::projects::check_removed(args) {
            return Reply::Failed { reason };
        }
        self.look_for_projects();
        let result = match args {
            ["ship-name", id] => self.projects.workspace_title(id).map(|text| Reply::Text { text }),
            ["ship-access"] => Ok(Reply::Text { text: String::new() }),
            // A project's setup runs in every new workspace, its actions by
            // themselves, its settings and variables in every Terminal of
            // it, and files go to another computer: only a person's, by the
            // table beside `who`, which refused a program before this.
            ["setup-access" | "upload-access" | "settings-access" | "actions-access" | "pull-access" | "publish-access" | "git-access" | "turn-access" | "conversation-access" | "carry-access"] => Ok(Reply::Text { text: String::new() }),
            // Since 0.29 what a repository's own Git programs may run is
            // changed in the window alone: the App on this computer, or
            // another computer's App through this one's Bridge.
            ["app-access"] => if self.as_app(client) { Ok(Reply::Text { text: String::new() }) } else { Err(crate::projects::WINDOW_ONLY.into()) },
            ["bridge-access"] => if self.as_bridge(client) { Ok(Reply::Text { text: String::new() }) } else { Err(crate::projects::WINDOW_ONLY.into()) },
            // Who makes or changes a scheduled task: a person, or a program
            // in one of the Terminals, which may give it less.
            // Told as the shared check tells a person from a program (0.29):
            // one inside tmux or screen, or one it cannot place, is a
            // program's.
            ["tasks-access"] => Ok(Reply::Text {
                text: match self.who_asks(client) {
                    crate::who::Who::Person => r#"{"person":true}"#.into(),
                    // The agent at work there, by the name a person knows it by.
                    who => match who.terminal() {
                        Some(terminal) => {
                            let app = self.terminals.get(&terminal).map(|t| facts(terminal, t, &self.layout).app).unwrap_or_default();
                            let agent = Agent::offered(&app).map_or_else(String::new, |agent| format!(r#","agent":"{}""#, agent.title()));
                            format!(r#"{{"terminal":{terminal}{agent}}}"#)
                        }
                        None => r#"{"terminal":0}"#.into(),
                    },
                },
            }),
            // A run takes the token its clock gave it, once: never a program
            // in one of the Terminals.
            ["tasks-take", task, token] => match self.who_asks(client) {
                crate::who::Who::Person => crate::tasks::clock::take(task, token)
                    .map(|(slot, how)| {
                        self.know_run(client);
                        Reply::Text { text: format!("{slot} {how}") }
                    })
                    .ok_or_else(|| crate::tasks::run::ONLY_THE_CLOCK.to_owned()),
                _ => Err(crate::tasks::run::ONLY_THE_CLOCK.into()),
            },
            // Whether this Core runs the scheduled tasks, and why not.
            ["tasks-clock"] => Ok(Reply::Text { text: crate::tasks::clock::told() }),
            ["sleep-look", id] | ["sleep-look", id, "knowing", _] => self.sleep_look(id, false).map(|text| Reply::Text { text }),
            ["sleep-look", id, "hard"] => self.sleep_look(id, true).map(|text| Reply::Text { text }),
            ["sleep-now", id, looked] => self.sleep_now(id, looked, false).map(|text| Reply::Text { text }),
            ["sleep-hard", id, looked] => self.sleep_now(id, looked, true).map(|text| Reply::Text { text }),
            ["wake-now", id] => self.wake_now(id).map(|text| Reply::Text { text }),
            ["woke", id] => self.woke(id).map(|text| Reply::Text { text }),
            ["folder", id] => self.projects.work_folder(id).map(|text| Reply::Text { text }),
            ["place", id] => self.projects.place(id).map(|text| Reply::Text { text }),
            ["repositories-of", id] => self.projects.kept_row(id).map(|row| Reply::Text { text: row.lines() }),
            ["repository-add", root, folder] => self.projects.add_repository(root, folder).map(|text| Reply::Text { text }),
            ["repository-remove", root, id] => self.projects.remove_repository(root, id).map(|()| Reply::Text { text: String::new() }),
            ["repositories-found", root, folders @ ..] => self.projects.found_repositories(root, folders).map(|count| Reply::Text { text: count.to_string() }),
            // What the worker saw that looks at every row after a start.
            ["rows-seen", rows @ ..] if rows.len() % 3 == 0 => {
                self.projects.seen(rows.as_chunks::<3>().0);
                // Which projects are gone is known only now.
                self.forget_gone();
                Ok(Reply::Text { text: String::new() })
            }
            ["repositories-gone", root, folders @ ..] => {
                self.projects.repositories_gone(root, folders);
                Ok(Reply::Text { text: String::new() })
            }
            // The first of the ten ports a workspace has; none is nothing.
            ["ports-of", id] => self.projects.folder(id).map(|_| Reply::Text { text: self.projects.ports_of(id).map(|first| first.to_string()).unwrap_or_default() }),
            // What is said of PORT to an agent of a Terminal, or in a folder,
            // whose commands find `found`.
            ["ports-in", terminal, folder, found] => {
                let terminal = terminal.parse().unwrap_or_default();
                let first = match self.layout.workspaces.get(&terminal) {
                    Some(id) => self.projects.ports_of(id),
                    None => self.projects.ports_at(folder),
                };
                let profile = crate::profiles::read().of(self.layout.profile(terminal)).map(crate::profiles::Profile::variables).unwrap_or_default();
                let here = crate::projects::ports::Here::of(first, &profile, folder, found);
                Ok(Reply::Text { text: here.map(crate::projects::ports::Here::word).unwrap_or_default() })
            }
            ["ports-other", id] => self.projects.other_ports(id).map(|first| Reply::Text { text: first.to_string() }),
            // A worker from before 0.17 says a link after the folder.
            ["creation-slot", source, folder, _, args @ ..] => match args {
                [] | [_] => Ok(()),
                [_, agent, executable] => startup(agent, executable, None, &Default::default()).map(drop),
                _ => Err("Invalid launch.".into()),
            }.and_then(|()| self.with_room(&[source], |projects, opened| projects.creation_slot(
                source, folder, args.first().copied().unwrap_or(""), (args.len() == 3).then_some(client), opened,
            )))
                .map(|free| Reply::Text { text: if free { "ready" } else { "used" }.into() }),
            ["deletion", id] => self.may_leave(client, id).map(|facts| Reply::Text { text: facts.text() }),
            ["deleting", id, fate, terminals] => self.leave(client, id, *fate == "deleted", terminals),
            // A project that leaves: each row and its Terminals, all or none.
            ["leaving", rows @ ..] if !rows.is_empty() && rows.len() % 2 == 0 => self.leave_together(client, rows),
            ["deleted", ids @ ..] if !ids.is_empty() => self.projects.deleted(ids, client).map(|()| Reply::Text { text: String::new() }),
            // A project's folder moved, or its worker changed what the list
            // shows of it: every window and phone reads the list again.
            ["moved", from, to] => {
                self.projects.moved(from, to);
                self.list.rows.moved(from, to);
                Ok(Reply::Text { text: String::new() })
            }
            // The same with all of its rows at once: its own one is told.
            ["relocated", from, to] => self.projects.relocate(from, to).map(|text| {
                self.list.rows.moved(from, to);
                Reply::Text { text }
            }),
            // What a person can do where the list does not read, and does.
            ["recover"] => self.projects.recovers().map(|text| Reply::Text { text }),
            ["recover", way @ ("copy" | "new")] => self.projects.recover(*way == "new").map(|text| {
                self.look_for_projects();
                Reply::Text { text }
            }),
            ["list-changed"] => {
                self.projects.changed();
                // It may be that an agent asks a person for something.
                crate::network::asks::keeps_time();
                Ok(Reply::Text { text: String::new() })
            }
            ["open", id] => startup("", "", None, &Default::default()).and_then(|program| self.open_workspace(client, id, program)).map(|terminal| Reply::Text {
                text: format!(r#"{{"version":1,"terminal":{terminal}}}"#),
            }),
            ["holding"] => Ok(Reply::Text { text: self.holding() }),
            ["resumed", agent, id, folder, how @ ..] if matches!(how, [] | ["chat"] | ["through", _] | ["chat", "through", _]) => {
                let through = how.last().filter(|_| how.len() >= 2).copied();
                self.resume_conversation(agent, id, folder, &Again { chat: how.first() == Some(&"chat"), through, ..Again::default() })
            }
            // The copy of a conversation in Terminal `beside`, which goes on
            // through another profile as it did there (0.52).
            ["carried", agent, id, folder, form @ ("chat" | "terminal"), profile, beside, model, effort, mode, first] => {
                let of = |word: &&str| (*word).to_owned();
                let how = crate::chat::CarriedAs { model: of(model), effort: of(effort), mode: of(mode), first: of(first) };
                self.carry_conversation(agent, id, folder, &Again { chat: *form == "chat", through: Some(profile), beside: beside.parse().ok(), how, ..Again::default() })
            }
            // Between the program of a conversation that goes to another
            // computer, or the worker that takes one in, and this Core (0.52).
            ["leaves", terminal] => self.leaves(terminal),
            ["at-work", folder] => Ok(self.works_in(folder)),
            ["came", told] => self.came(told),
            ["resumed", agent, chat, folder, "journal", through @ ..] if matches!(through, [] | ["through", _]) => self.open_chat_again(agent, chat, folder, through.last().copied()),
            ["temp", folder] => startup("", "", None, &Default::default()).and_then(|program| self.temp_project(client, folder, program)),
            ["temp", folder, agent, executable, after @ ..] if crate::projects::first_after(after).is_some() => {
                let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                startup(agent, executable, task, &choice).and_then(|program| self.temp_project(client, folder, program))
            }
            // Between the worker that has a conversation go to a project, or
            // the chat that goes, and this Core.
            ["turn-stands" | "turn-begins" | "turn-moves" | "turn-wakes" | "turn-waits" | "turn-back" | "turn-warned" | "turn-settled" | "turn-made", ..] => self.turn_request(client, args),
            ["agent-now" | "agent-there" | "agent-over", ..] => self.agent_request(client, args),
            ["share", source, title, agent, executable, after @ ..] if crate::projects::first_after(after).is_some() => {
                let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                // Nothing is saved for an agent that this computer cannot
                // start.
                startup(agent, executable, task, &choice).and_then(|program| self.share_folder(client, source, title, task, program, started(agent)))
            }
            ["open-created", source, folder, _, agent, executable, title, after @ ..] if crate::projects::first_after(after).is_some() => {
                let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                self.with_room(&[source], |projects, _| projects.remember_created(source, folder, title)).map(|id| {
                    self.projects.began_as(&id, title, task);
                    // The card survives a missing or changed startup program.
                    let terminal = startup(agent, executable, task, &choice).and_then(|program| self.open_new_workspace(client, &id, program, title)).unwrap_or(0);
                    if terminal != 0 && !self.is_run(client) {
                        self.note_start(folder, started(agent), Some(crate::projects::started::BRANCH));
                    }
                    Reply::Text { text: terminal.to_string() }
                })
            }
            // An earlier worker may send no title.
            ["open-created", source, folder, _, agent, executable] => self.with_room(&[source], |projects, _| projects.remember_created(source, folder, "")).map(|id| {
                let terminal = startup(agent, executable, None, &Default::default()).and_then(|program| self.open_new_workspace(client, &id, program, "")).unwrap_or(0);
                if terminal != 0 && !self.is_run(client) {
                    self.note_start(folder, started(agent), Some(crate::projects::started::BRANCH));
                }
                Reply::Text { text: terminal.to_string() }
            }),
            // Asked before the first worktree of several is made, or one
            // more: a Core of before knows neither.
            ["open-created-with"] | ["repository-join"] => Ok(Reply::Text { text: String::new() }),
            ["open-created-with", source, start, place, count, rest @ ..] => {
                let parts = count.parse().ok().and_then(|count: usize| rest.split_at_checked(count.checked_mul(2)?));
                match parts {
                    Some((parts, [agent, executable, title, after @ ..])) if crate::projects::first_after(after).is_some() => {
                        let (task, choice) = crate::projects::first_after(after).unwrap_or_default();
                        self.with_room(&[source], |projects, _| projects.remember_work(source, [start, place], parts.as_chunks::<2>().0, title)).map(|(id, parts)| {
                            self.projects.began_as(&id, title, task);
                            // The row survives a missing or changed startup
                            // program.
                            let terminal = startup(agent, executable, task, &choice).and_then(|program| self.open_new_workspace(client, &id, program, title)).unwrap_or(0);
                            if terminal != 0 && !self.is_run(client) {
                                self.note_start(start, started(agent), Some(crate::projects::started::BRANCH));
                            }
                            // The Terminal, the row, then each of the parts.
                            let ids: String = parts.iter().map(|id| format!("\n{id}")).collect();
                            Reply::Text { text: format!("{terminal}\n{id}{ids}") }
                        })
                    }
                    _ => Err(crate::projects::UNKNOWN.into()),
                }
            }
            // What a scheduled task's run chose is no choice of the person's.
            ["repositories-ticked", root, ids @ ..] => if self.is_run(client) { Ok(()) } else { self.projects.tick(root, ids) }.map(|()| Reply::Text { text: String::new() }),
            ["repository-join", row, id, folder] => self.join_repository(row, id, folder),
            _ => match self.begin_request(client, args) {
                Some(answer) => answer,
                None => self.with_room(args, |projects, opened| projects.apply(args, opened)).map(Reply::ProjectSnapshot),
            },
        };
        // One without a project kept as one: its Terminals come back after a
        // reboot from now, so what comes back is written at once, not with
        // the next change of the layout.
        if let (["keep", id], Ok(Reply::ProjectSnapshot(_))) = (args, &result) {
            self.restore_changed = true;
            self.wrote_as(id);
        }
        match result {
            Ok(Reply::ProjectSnapshot(mut snapshot)) if titles => {
                snapshot.titles = true;
                snapshot.temps = temps;
                Reply::ProjectSnapshot(if temps { snapshot } else { snapshot.without_temps() })
            }
            // A window from before an update, still open.
            Ok(Reply::ProjectSnapshot(snapshot)) => Reply::ProjectSnapshot(snapshot.folded()),
            Ok(reply) => reply,
            Err(reason) => Reply::Failed { reason },
        }
    }

    /// Looks whether another list of projects is there than this Core has, and
    /// later again where there is none or it does not read. Once one is there
    /// each Terminal is in the row that it has in that one, as where a Core
    /// begins.
    pub(super) fn look_for_projects(&mut self) {
        if self.projects.look_again() {
            keep_names(&mut self.projects, &mut self.layout);
            let ids: Vec<u32> = self.terminals.keys().copied().filter(|&id| !self.aside(id)).collect();
            for id in ids {
                match self.layout.workspaces.get(&id).and_then(|row| self.row_now(row)) {
                    Some(row) => drop(self.layout.workspaces.insert(id, row)),
                    None => {
                        let folder = self.layout.folder(id).map(String::from);
                        folder.iter().for_each(|folder| self.remember_workspace(id, self.layout.opener(id), folder));
                    }
                }
            }
            self.keep_layout();
        }
        self.tell_mended();
        if let Some(wait) = self.projects.looks_in() {
            let _ = self.kq.after(TIMER, wait);
        }
    }

    /// Has the list do what may need a place in it. Where it is full, work in a
    /// project's own folder gives way of which nothing is open and that nobody
    /// comes back to: none that is `named` in what is asked.
    pub(super) fn with_room<T>(&mut self, named: &[&str], add: impl FnMut(&mut Catalog, &BTreeMap<u32, String>) -> Result<T, String>) -> Result<T, String> {
        let (restore, mine) = (self.restore_path.as_deref(), self.owner);
        // Where this Core began without the layout, what is open in which row
        // is in what it left out, until it has come up.
        let knows = self.back.left_out.is_none();
        self.projects.with_room(&self.layout.workspaces, named, || awaited(restore, mine).filter(|_| knows), add)
    }

    /// Work without a project in `folder` as it is, begun with `program`: one
    /// more tab where something is there already. Nothing of it is in the
    /// catalog, and what cannot start is not left standing.
    fn temp_project(&mut self, client: RawFd, folder: &str, program: Startup) -> Result<Reply, String> {
        let id = self.projects.temp(folder)?;
        let terminal = self.open_workspace(client, &id, program).inspect_err(|_| self.leave_empty())?;
        Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal},"id":{}}}"#, crate::json::quoted(&id)) })
    }

    /// Work without a project goes with its last Terminal. None does until a
    /// Core that began without the layout has come up: what is in which of them
    /// is in that.
    pub(super) fn leave_empty(&mut self) {
        if self.back.left_out.is_none() {
            self.projects.sweep(&self.layout.workspaces);
        }
    }

    /// The process behind `client` is a scheduled task's run, which took
    /// its turn: it keeps its process to its end.
    fn know_run(&mut self, client: RawFd) {
        let started = |pid: Pid| sys::process(pid).map(|process| process.started);
        self.runs.retain(|pid, since| started(*pid) == Some(*since));
        if let Some(pid) = sys::peer_pid(client).map(|pid| pid as Pid)
            && let Some(since) = started(pid)
        {
            self.runs.insert(pid, since);
        }
    }

    /// Whether a scheduled task's run asks: what it starts is no start of
    /// the person's, and the next one opens on nothing of it.
    pub(super) fn is_run(&self, client: RawFd) -> bool {
        let Some(pid) = sys::peer_pid(client).map(|pid| pid as Pid) else { return false };
        self.runs.get(&pid).is_some_and(|since| sys::process(pid).is_some_and(|process| process.started == *since))
    }

    /// A start a person made in `folder`: noted for its project, of
    /// `profile` where it is said, at `place` where it was a new workspace.
    /// What windows and phones list says it from then on.
    pub(super) fn note_start(&mut self, folder: &str, profile: Option<String>, place: Option<&str>) {
        if profile.is_none() && place.is_none() {
            return;
        }
        let root = crate::projects::setup::root_of(folder).unwrap_or_else(|| folder.to_owned());
        if crate::projects::started::note(&root, profile.as_deref(), place).is_ok() {
            self.projects.changed();
        }
    }

    /// A tab a person opened that runs an agent: its profile is noted for
    /// the project of its workspace. A shell or another program, nothing.
    pub(super) fn note_tab(&mut self, id: u32, profile: Option<String>) {
        // What starts without a project is noted for none.
        let Some(folder) = self.layout.workspaces.get(&id).filter(|workspace| !self.projects.is_temp(workspace)).and_then(|workspace| self.projects.folder(workspace).ok()) else { return };
        if profile.is_some() {
            self.note_start(&folder, profile, None);
        }
    }

    pub(super) fn remember_workspace(&mut self, id: u32, parent: Option<u32>, folder: &str) {
        if let Some(workspace) = self.workspace_for(parent, folder) {
            self.layout.workspaces.insert(id, workspace);
        }
    }

    /// The workspace a Terminal opened in `folder` is of: that of `parent`,
    /// or the folder's own, saved now where it was not, unless the folder is
    /// one for files of all kinds.
    pub(super) fn workspace_for(&mut self, parent: Option<u32>, folder: &str) -> Option<String> {
        parent.and_then(|p| self.layout.workspaces.get(&p)).cloned().or_else(|| self.with_room(&[], |projects, _| projects.remember(folder)).ok())
    }

    /// The workspace of a tab that the agent in Terminal `opener` opens in
    /// `folder`: its own, unless the folder is of something else the user has
    /// in the list. An agent's shell stands in scratch folders and clones too,
    /// and nobody asked for a project there.
    pub(super) fn workspace_beside(&mut self, opener: u32, folder: &str) -> Option<String> {
        let Some(own) = self.layout.workspaces.get(&opener).cloned() else { return self.with_room(&[], |projects, _| projects.at(folder)).ok() };
        // Another repository of its project is its own, and so is another row
        // of the folder it is in.
        if self.projects.project_for(&own, folder).is_some() {
            return Some(own);
        }
        let there = self.with_room(&[], |projects, _| projects.known_at(folder)).ok().flatten();
        there.filter(|there| self.projects.folder(there) != self.projects.folder(&own)).or(Some(own))
    }

    /// The Terminal of the agent that asks on `client`, where one does: none
    /// for a person, at a shell of a Terminal too.
    pub(super) fn agent_asks(&self, client: RawFd) -> Option<u32> {
        let id = self.who_asks(client).terminal()?;
        let t = self.terminals.get(&id)?;
        (t.typed.agent.is_some() || agent(id, t, &self.layout).is_some()).then_some(id)
    }

    /// A workspace of its own in a folder another one has, begun with
    /// `program` of `profile`. With nothing open in it no list shows it, so
    /// what cannot start leaves none.
    fn share_folder(&mut self, client: RawFd, source: &str, title: &str, task: Option<&str>, program: Startup, profile: Option<String>) -> Result<Reply, String> {
        let (id, title) = self.with_room(&[source], |projects, opened| projects.share(source, title, task, opened))?;
        self.projects.began_as(&id, &title, task);
        let terminal = self.open_workspace(client, &id, program).inspect_err(|_| drop(self.projects.apply(&["forget", &id], &self.layout.workspaces)))?;
        if !self.is_run(client)
            && let Ok(folder) = self.projects.folder(&id)
        {
            self.note_start(&folder, profile, Some(crate::projects::started::FOLDER));
        }
        let name = task.map(|_| format!(r#","name":{}"#, crate::json::quoted(title.trim()))).unwrap_or_default();
        Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}{name}}}"#) })
    }

    fn may_leave(&self, client: RawFd, id: &str) -> Result<crate::projects::Facts, String> {
        let terminals: Vec<u32> = self.layout.workspaces.iter().filter(|(_, w)| *w == id).map(|(&id, _)| id).collect();
        let asking = self.who_asks(client).terminal();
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

    /// Closes exactly the Terminals that the user has seen of several rows,
    /// each named before its Terminals; none where one of the rows changed.
    fn leave_together(&mut self, client: RawFd, rows: &[&str]) -> Result<Reply, String> {
        let rows = rows.as_chunks::<2>().0;
        for [id, terminals] in rows {
            if self.may_leave(client, id)?.terminals != *terminals {
                return Err(crate::review::workspaces::removal::CHANGED.into());
            }
        }
        for [id, terminals] in rows {
            self.leave(client, id, false, terminals)?;
        }
        Ok(Reply::Text { text: String::new() })
    }

    /// A workspace just made: the setup of each of its repositories runs
    /// first, where a person saved and ticked one, one after the other in
    /// its own folder, then its program, all in one Terminal.
    fn open_new_workspace(&mut self, client: RawFd, id: &str, program: Startup, title: &str) -> Result<u32, String> {
        let folder = self.sets_up(id, title)?;
        let opened = self.open_workspace(client, id, program);
        self.begin.clear();
        self.open_made_actions(id, &folder);
        opened
    }

    /// What the next Terminal that opens in the new row `id` runs first: the
    /// setups of its repositories. Its folder.
    pub(super) fn sets_up(&mut self, id: &str, title: &str) -> Result<String, String> {
        let folder = self.projects.folder(id)?;
        let name = if title.is_empty() { Path::new(&folder).file_name().and_then(|n| n.to_str()).unwrap_or("").to_owned() } else { title.to_owned() };
        let of = self.projects.repositories_of(id)?;
        let new = of.repositories.into_iter().filter(|one| one.source != one.folder);
        self.begin = new.filter_map(|one| Some([crate::projects::setup::runs(&one.source)?, one.source, one.folder, name.clone()])).collect();
        Ok(folder)
    }

    /// A repository joins a piece of work that is there. Its setup runs in a
    /// tab of its own there, which is told: the agents at work go on.
    fn join_repository(&mut self, row: &str, id: &str, folder: &str) -> Result<Reply, String> {
        let part = self.projects.join(row, id, folder)?;
        let one = self.projects.repositories_of(row)?.repositories.into_iter().find(|one| one.id == part);
        let setup = one.and_then(|one| Some((crate::projects::setup::runs(&one.source)?, one.source)));
        let terminal = setup.and_then(|(command, source)| {
            let (shell, env) = startup("", "", None, &Default::default()).ok()?;
            let name = self.projects.workspace_title(row).unwrap_or_default();
            self.begin = vec![[command, source, folder.to_owned(), name]];
            let opened = self.open_in(&shell, folder, &env, None, Some(row), None).ok();
            self.begin.clear();
            self.keep_layout_now();
            opened
        });
        Ok(Reply::Text { text: format!("{part}\n{}", terminal.unwrap_or(0)) })
    }

    /// The actions a person said run when a workspace is made, each in a
    /// tab of its own after the agent's, without waiting for its setup.
    pub(super) fn open_made_actions(&mut self, id: &str, folder: &str) {
        let actions = crate::projects::actions::made(folder);
        if actions.is_empty() {
            return;
        }
        let Ok((_, env)) = startup("", "", None, &Default::default()) else { return };
        // One that no longer runs by itself leaves the others to.
        for argv in actions {
            let _ = self.open_in(&argv, folder, &env, None, Some(id), None);
        }
        self.keep_layout_now();
    }

    /// Which conversation each Terminal holds: in an agent's own program,
    /// and in a chat, whose conversation its file tells. And whose it is, for
    /// two accounts may each have one by the same name: by the program that has
    /// it (`pid`), or by the folder its agent keeps its own in (`home`).
    fn holding(&mut self) -> String {
        let held = self.layout.held();
        let told: BTreeSet<u32> = held.iter().map(|(terminal, ..)| *terminal).collect();
        let terminals = &self.terminals;
        // Until its agent tells, and a short while at most: one that never
        // tells, or ends before it does, leaves only a shell in its tab.
        self.resuming.retain(|terminal, (.., since)| {
            !told.contains(terminal) && since.elapsed() < COMES && terminals.get(terminal).is_some_and(|t| t.exit_status.is_none())
        });
        let held = held.into_iter().map(|(terminal, agent, id, pid)| format!(r#"{{"terminal":{terminal},"agent":"{agent}","id":{},"pid":{pid}}}"#, crate::json::quoted(&id)));
        let home = |home: Option<PathBuf>| home.map_or_else(String::new, |home| format!(r#","home":{}"#, crate::json::quoted(&home.to_string_lossy())));
        let coming = self.resuming.iter().map(|(terminal, (agent, id, _))| format!(r#"{{"terminal":{terminal},"agent":"{agent}","id":{}{}}}"#, crate::json::quoted(id), home(self.opened_through(*terminal))));
        // One that sleeps has its conversation still, and is woken for it.
        let asleep = self.sleepers().map(|(terminal, sleeper)| format!(r#"{{"terminal":{terminal},"agent":"{}","id":{},"asleep":{}{}}}"#, sleeper.agent.chat_name(), crate::json::quoted(&sleeper.session), sleeper.sleeps(), home(sleeper.keeps())));
        let held = held.chain(coming).chain(asleep);
        let chats = self.layout.chats_by().into_iter().map(|(terminal, chat, pid)| format!(r#"{{"terminal":{terminal},"chat":{},"pid":{pid}}}"#, crate::json::quoted(&chat)));
        // Where the profiles have their agents keep their own: the worker
        // that reads conversations reads them there too, by this one file.
        let homes: Vec<String> = crate::profiles::read()
            .homes()
            .into_iter()
            .map(|(profile, agent, folder)| format!(r#"{{"profile":{},"agent":"{}","home":{}}}"#, crate::json::quoted(&profile), agent.chat_name(), crate::json::quoted(&folder.to_string_lossy())))
            .collect();
        let homes = if homes.is_empty() { String::new() } else { format!(r#","homes":[{}]"#, homes.join(",")) };
        format!(r#"{{"version":1,"held":[{}],"chats":[{}]{homes}}}"#, held.collect::<Vec<_>>().join(","), chats.collect::<Vec<_>>().join(","))
    }

    /// The folder that the agent of Terminal `id` keeps its own in, by the
    /// profile it was opened through: none where that leaves it as it is.
    fn opened_through(&self, id: u32) -> Option<PathBuf> {
        Some(self.layout.profile(id)).filter(|profile| !profile.is_empty()).and_then(crate::profiles::keeps)
    }

    /// The Terminal other than `id` that has the conversation `session` of
    /// `agent`, as `chatAgents` names it: in the agent's own program, told or
    /// on its way there, or in a chat. One asleep has it for itself. Kept in
    /// `home`, it is not the one that another account has by the same name.
    pub(super) fn open_elsewhere(&self, id: u32, agent: &str, session: &str, home: Option<&Path>) -> Option<u32> {
        let another = |theirs: Option<PathBuf>| home.zip(theirs.as_deref()).is_some_and(|(own, theirs)| crate::conversations::two_of_one_name(agent, session, own, theirs));
        let by = |pid| crate::agents::Agent::offered(agent).and_then(|agent| crate::profiles::kept_by_program(agent, pid));
        let held = self.layout.held().into_iter().find(|(there, a, s, pid)| *there != id && *a == agent && s == session && !another(by(*pid))).map(|(there, ..)| there);
        let coming = || self.resuming.iter().find(|(there, (a, s, since))| **there != id && *a == agent && s == session && since.elapsed() < COMES && self.live(**there) && !another(self.opened_through(**there))).map(|(there, _)| *there);
        let chat = || self.layout.chats_by().into_iter().find(|(there, chat, pid)| self.live(*there) && crate::chat::journal::session(chat).is_some_and(|(a, s)| a == agent && s == session) && !another(by(*pid))).map(|(there, ..)| there);
        held.or_else(coming).or_else(chat)
    }

    /// The copy of a conversation, which its own program made, opened beside
    /// that one. Asked twice, as where the answer was lost, it is the one
    /// Terminal.
    fn carry_conversation(&mut self, agent: &str, id: &str, folder: &str, again: &Again) -> Result<Reply, String> {
        let Some(beside) = again.beside.filter(|beside| self.live(*beside) && again.how.told()) else { return Err(crate::projects::UNKNOWN.into()) };
        // The Core alone knows it of an agent that sleeps.
        let own = Some(self.layout.profile(beside)).filter(|own| !own.is_empty()).map_or_else(|| agent.to_owned(), str::to_owned);
        if let Some(profile) = again.through.filter(|to| *to == own).and_then(|to| crate::profiles::read().known(to)) {
            return Err(crate::chat::carried_already(&profile));
        }
        if let Some(terminal) = self.open_elsewhere(0, agent, id, again.through.and_then(crate::profiles::keeps).as_deref()) {
            return Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}}}"#) });
        }
        self.resume_conversation(agent, id, folder, again)
    }

    /// A conversation the worker found closed, resumed in a new Terminal in
    /// its own folder, of the workspace there or without a project: by the
    /// command ADR 0006 knows, or as a chat.
    pub(super) fn resume_conversation(&mut self, agent: &str, id: &str, folder: &str, again: &Again) -> Result<Reply, String> {
        let &Again { chat, through, beside, ref how, within, name } = again;
        let (Some(trusted), Some(agent)) = (crate::conversations::command(agent, id), crate::conversations::named(agent)) else {
            return Err(crate::conversations::GONE.into());
        };
        if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
            return Err(crate::conversations::gone(folder));
        }
        let (shell, env) = startup("", "", None, &Default::default())?;
        // It goes on where it is kept: through the profile whose folder has
        // it, and else as the agent was set up, where that leaves it in its
        // usual folder. A chat is named so by its first word, with its
        // profile; the agent's own program is behind a shell's.
        let profiles = crate::profiles::read();
        let of = crate::agents::Agent::offered(agent);
        let profile = match through {
            Some(named) => Some(profiles.known(named).filter(|profile| Some(profile.agent) == of).ok_or_else(|| format!("There is no profile called {named} on this computer."))?),
            None => of.map(|agent| profiles.alone(agent, "")).transpose()?.flatten().filter(|profile| profile.keeps().is_none()).cloned(),
        };
        let theirs: Vec<String> = profile.iter().filter(|_| !chat).flat_map(crate::profiles::Profile::environment).map(|(name, _)| name).collect();
        let argv = match chat {
            true if crate::chat::resumes_as_chat(agent) => {
                let slug = profile.as_ref().filter(|_| through.is_some()).map(|profile| profile.slug.as_str()).filter(|slug| !slug.is_empty());
                let word = slug.map_or_else(|| format!("chat:{agent}"), |slug| format!("chat:{agent}@{slug}"));
                [vec![word], how.chat_words(id)].concat()
            }
            true => return Err(crate::conversations::not_as_chat(agent)),
            false => self.resumed([trusted, how.words()].concat(), &shell, &env, &theirs).ok_or("Cannot start the shell. Check the settings on this computer.")?,
        };
        let through = profile.filter(|_| !chat).map(|profile| profile.id());
        let workspace = match within.map(str::to_owned).or_else(|| beside.and_then(|beside| self.layout.workspaces.get(&beside)).cloned()) {
            Some(its) => its,
            None => self.with_room(&[], |projects, _| projects.at(folder))?,
        };
        let opened = self.open_in(&argv, folder, &env, None, Some(&workspace), through.as_deref().map(crate::profiles::Through::plain));
        let terminal = opened.inspect_err(|_| self.leave_empty()).map_err(|e| match e.kind() {
            std::io::ErrorKind::Other => e.to_string(),
            _ => "Cannot start the shell. Check the settings on this computer.".into(),
        })?;
        self.resuming.insert(terminal, (agent, id.to_owned(), Instant::now()));
        // The name of the lasting program, as for one brought back.
        if let Some(name) = shell.first().and_then(|s| Path::new(s).file_name()).filter(|_| !chat) {
            self.layout.set_program(terminal, name.to_string_lossy().into_owned());
        }
        // Whatever its person called it, it is called that there as well.
        if let Some(name) = name.map(str::to_owned).or_else(|| beside.map(|beside| self.layout.name(beside).to_owned())).filter(|name| !name.is_empty()) {
            let _ = self.layout.rename(terminal, &name);
        }
        self.keep_layout_now();
        Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}}}"#) })
    }

    /// A chat whose tab is gone, opened again from its journal in a new
    /// Terminal in its own folder. It starts no agent until it is told
    /// something: then it goes on where its agent can load it, through the
    /// profile it was had with (`through`), or as the agent is set up.
    fn open_chat_again(&mut self, agent: &str, chat: &str, folder: &str, through: Option<&str>) -> Result<Reply, String> {
        let agent = crate::conversations::named(agent).filter(|_| crate::chat::journal::valid(chat)).ok_or(crate::conversations::GONE)?;
        if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
            return Err(crate::conversations::gone(folder));
        }
        let (_, env) = startup("", "", None, &Default::default())?;
        let exe = self.exe.to_str().ok_or("Use a UTF-8 executable path")?.to_owned();
        let own = crate::agents::Agent::offered(agent).map_or(agent, crate::agents::Agent::name);
        let through = crate::profiles::Through::plain(through.unwrap_or(own));
        let workspace = self.with_room(&[], |projects, _| projects.at(folder))?;
        let opened = self.open_in(&[exe, "chat".into(), "--open".into(), chat.into()], folder, &env, None, Some(&workspace), Some(through));
        let terminal = opened
            .inspect_err(|_| self.leave_empty())
            .map_err(|e| if e.kind() == std::io::ErrorKind::Other { e.to_string() } else { "The chat could not be opened. Try again.".into() })?;
        self.resuming.insert(terminal, (agent, chat.to_owned(), Instant::now()));
        self.keep_layout_now();
        Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}}}"#) })
    }

    /// Opens row `id` with its program, asked by `client`: in a Terminal of its
    /// own, or in the one that a start waits in which this client places.
    pub(super) fn open_workspace(&mut self, client: RawFd, id: &str, (argv, env): Startup) -> Result<u32, String> {
        let folder = self.projects.folder(id)?;
        self.says = self.firsts.remove(&client).unwrap_or_default();
        let opened = self.stand_there(client, id, &folder, &argv, &env).unwrap_or_else(|| self.open_in(&argv, &folder, &env, None, Some(id), None));
        self.says.clear();
        let terminal = opened.map_err(|_| "Cannot start the shell. Check the settings on this computer.")?;
        self.keep_layout_now();
        Ok(terminal)
    }
}
