//! Workspaces on their way: each was asked for on the card, and is made by a
//! worker while the user goes on. The list shows it from the first moment,
//! under the name it will have.
use super::{
    attached::File,
    connection::Connection,
    new_workspace::{self, Order, Place},
    projects::{self, Projects},
};
use crate::{
    models::Choice,
    projects::{NAME_USED, first_line},
    review::workspaces::Issue,
    wire::{self, Reply, Request},
};
use desktop::window::View;
use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

/// What the computer answered: the first Terminal, and what it wants the
/// user to know.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub terminal: u32,
    pub warning: Option<String>,
    /// Its chat never got the first message: the words and the files go into
    /// its field.
    pub unsent: bool,
}

enum State {
    Underway(mpsc::Receiver<Result<Made, String>>),
    /// Until the list has it.
    Made(u32),
    Failed(String),
}

pub struct Start {
    pub id: u64,
    pub connection: Connection,
    pub order: Order,
    state: State,
    /// What the list had of this project before.
    before: HashSet<String>,
}

/// How the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    pub root: String,
    pub project: String,
    pub name: String,
    /// The folder it goes into, where that is there already, and who is
    /// started: both empty where there is none.
    pub folder: String,
    pub agent: String,
    /// Why it was not made.
    pub failed: Option<String>,
}

/// An agent that was started with something to do and does not say yet that
/// it is at work: its Terminal, the folder it is in and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub terminal: u32,
    pub folder: String,
    pub agent: String,
}

/// The number of the next one: no other has it in any window.
pub fn number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// What became of one since the last look.
pub enum News {
    Made(u64, Made),
    Failed(u64),
}

impl Start {
    pub fn new(view: View, id: u64, connection: Connection, projects: &Projects, order: Order) -> Self {
        let (tx, rx) = mpsc::channel();
        let used: Vec<_> = projects.saved().filter(|ws| ws.root == order.source.root).collect();
        let names: HashSet<String> = used.iter().map(|ws| ws.name.to_lowercase()).collect();
        let before = used.iter().map(|ws| ws.id.clone()).collect();
        let (route, job, waker) = (connection.clone(), order.clone(), view.waker());
        let (latest, named) = (projects.tasks, projects.named_workspaces);
        let working = std::thread::Builder::new().name("new-workspace".into()).spawn(move || {
            if tx.send(make(&route, &job, (latest, named), &names)).is_ok() {
                waker.wake();
            }
        });
        Self {
            id,
            connection,
            order,
            state: match working {
                Ok(_) => State::Underway(rx),
                Err(_) => State::Failed("This computer has no room for another task right now.".into()),
            },
            before,
        }
    }

    pub fn poll(&mut self) -> Option<News> {
        let State::Underway(answer) = &self.state else { return None };
        let answer = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            // It may have been made all the same.
            Err(mpsc::TryRecvError::Disconnected) => Err(Issue::Check.message().to_owned()),
            Ok(answer) => answer,
        };
        Some(match answer {
            Ok(made) => {
                self.state = State::Made(made.terminal);
                News::Made(self.id, made)
            }
            Err(reason) => {
                self.state = State::Failed(reason);
                News::Failed(self.id)
            }
        })
    }

    pub fn underway(&self) -> bool {
        matches!(self.state, State::Underway(_))
    }

    /// Whether nothing is there of it: what it was made of is all there is.
    pub fn unmade(&self) -> bool {
        !matches!(self.state, State::Made(_))
    }

    pub fn failed(&self) -> Option<&str> {
        match &self.state {
            State::Failed(reason) => Some(reason),
            _ => None,
        }
    }

    /// What it is called before the computer says so: the same rule names
    /// it there.
    pub fn name(&self) -> String {
        if !self.order.name.trim().is_empty() {
            return self.order.name.trim().to_owned();
        }
        if self.order.words.trim().is_empty() { "Workspace".into() } else { first_line(&self.order.words) }
    }

    /// Whether the list has it by itself now.
    pub fn listed(&self, projects: &Projects) -> bool {
        match self.state {
            State::Made(terminal) => projects.workspace(terminal).is_some(),
            State::Failed(_) => false,
            // The list can be faster than the answer.
            State::Underway(_) => {
                let name = self.name();
                let mut rows = projects.saved().filter(|ws| ws.root == self.order.source.root);
                rows.any(|ws| !self.before.contains(&ws.id) && ws.name.starts_with(&name))
            }
        }
    }

    /// Whether it is over and the list tells the rest.
    pub fn settled(&self, projects: &Projects) -> bool {
        matches!(self.state, State::Made(_)) && self.listed(projects)
    }

    /// The agent it starts, by name: empty for a Terminal only.
    fn agent(&self) -> String {
        agent_of(&self.order.agent).to_owned()
    }

    pub fn row(&self) -> Row {
        Row {
            id: self.id,
            root: self.order.source.root.clone(),
            project: self.order.source.project.clone(),
            name: self.name(),
            folder: self.order.folder().to_owned(),
            agent: self.agent(),
            failed: self.failed().map(str::to_owned),
        }
    }

    /// The agent it put to work in a folder that was there already, in this
    /// Terminal: none for a new branch, whose folder is its own.
    pub fn landed(&self, terminal: u32) -> Option<Landed> {
        let (folder, agent) = (self.order.folder().to_owned(), self.agent());
        (self.order.task && !folder.is_empty() && !agent.is_empty()).then_some(Landed { terminal, folder, agent })
    }
}

/// What the agent is called that a start's first word opens, in a Terminal
/// or as a chat, under whichever profile: empty for a Terminal only.
fn agent_of(word: &str) -> &'static str {
    let word = word.strip_prefix("chat:").or_else(|| word.strip_prefix("agent:")).unwrap_or(word);
    new_workspace::agent_title(word.split('@').next().unwrap_or_default()).unwrap_or_default()
}

/// The names to try for a workspace the computer does not name itself.
fn names(words: &str, used: &HashSet<String>) -> impl Iterator<Item = String> {
    let (base, first) = if words.trim().is_empty() { ("Workspace".to_owned(), 1) } else { (first_line(words), 0) };
    let free = move |name: &String| !used.contains(&name.to_lowercase());
    // The list here may be older than the computer's.
    (first..first + 200)
        .map(move |n| match n {
            0 => base.clone(),
            1 if first == 0 => format!("{base} 2"),
            n if first == 0 => format!("{base} {}", n + 1),
            n => format!("{base} {n}"),
        })
        .filter(free)
        .take(20)
}

/// Asks the computer for it. Only a name that is taken is tried again with
/// another: nothing was made then. An earlier Moonship does not fetch the
/// `latest` commit, nor is a workspace `named` there.
fn make(connection: &Connection, order: &Order, (latest, named): (bool, bool), used: &HashSet<String>) -> Result<Made, String> {
    // Of several repositories each says for itself where it starts.
    let takes = new_workspace::takes_of(connection, order)?;
    let from = new_workspace::starts_from(connection, &takes)?;
    let ids = takes.iter().map(|one| one.id.as_str()).collect::<Vec<_>>().join(",");
    let key = match &order.place {
        Place::Folder | Place::Work(_) | Place::Commit(..) => None,
        _ if !takes.is_empty() => None,
        // One that tells a project's repositories starts each from its usual
        // branch by itself.
        Place::Fresh if !order.source.each.is_empty() => None,
        place => {
            let project = new_workspace::project_of(connection, &order.source, named)?;
            let Some(base) = place.find(&project) else {
                return Err("That branch is gone. Choose another one to start from.".into());
            };
            Some(new_workspace::said_key(base))
        }
    };
    // A chat gets pictures and files with its first message, once it is
    // there, as its composer sends them; an agent in a Terminal gets their
    // paths behind the words. The words alone name it then.
    let chat = order.agent.starts_with("chat:");
    let by_line = chat && !order.files.is_empty();
    // Of a picture no model is shown as it is, an agent in a Terminal gets
    // the JPEG (0.48).
    let shown: Vec<String> = order.files.iter().filter(|_| order.task && !chat).map(|path| File::to_go(path).map_or_else(|| path.clone(), |file| file.path.display().to_string())).collect();
    // On another computer the files go over first, and their paths there
    // are written: nothing is made if one does not get there.
    let over;
    let files = if connection.remote() && !shown.is_empty() {
        over = super::sending::over(connection, &shown, &|_, _| {}).map_err(|why| if why == crate::projects::UNKNOWN { super::projects::older(connection) } else { format!("{why} Press Start to send it again.") })?;
        &over
    } else {
        &shown
    };
    let task = match order.task {
        false => None,
        true if by_line => None,
        true if chat || files.is_empty() => Some(order.words.clone()),
        true => Some(behind(&order.words, files)),
    };
    let first_message = |made: &mut Made| {
        if by_line && let Err(why) = super::first_message::send(connection, made.terminal, &order.words, &order.files) {
            (made.warning, made.unsent) = (Some(format!("The first message did not reach the chat: {why} It waits in the chat’s field.")), true);
        }
    };
    if order.source.temp {
        let mut made = Made { terminal: tab(connection, order, task)?, ..Made::default() };
        first_message(&mut made);
        return Ok(made);
    }
    // A name written under Options is the name, never another (0.31).
    let names: Vec<_> = if !order.name.trim().is_empty() {
        vec![order.name.trim().to_owned()]
    } else if task.is_some() && order.files.is_empty() {
        vec![String::new()]
    } else {
        names(&order.words, used).collect()
    };
    let mut reason = NAME_USED.to_owned();
    for name in names {
        let mut args = match (&key, &order.place) {
            (Some(key), _) => vec!["create", &order.source.id, &name, if latest { "--latest" } else { "--base" }, key],
            (None, place) if !takes.is_empty() || *place == Place::Fresh => vec!["create", &order.source.id, &name],
            // From a commit by its hash (0.31).
            (None, Place::Commit(hash, _)) => vec!["create", &order.source.id, &name, "--commit", hash],
            // In the folder of a piece of work, on the branch it has.
            (None, Place::Work(work)) => vec!["share", &work.id, &name],
            (None, _) => vec!["share", order.source.own().0, &name],
        };
        // The branch's whole name, as written.
        if let Some(branch) = order.branch.as_deref().filter(|_| order.place.branches()) {
            args.extend(["--branch", branch]);
        }
        // The repositories that get it, and where each starts that does not
        // start from its usual branch.
        if order.names_takes && !takes.is_empty() {
            args.extend(["--repositories", &ids]);
        }
        args.extend(from.iter().map(String::as_str));
        if !order.agent.is_empty() {
            args.extend(["--agent", &order.agent]);
        }
        if !order.choice.model.is_empty() {
            args.extend(["--model", &order.choice.model]);
            if !order.choice.effort.is_empty() {
                args.extend(["--effort", &order.choice.effort]);
            }
        } else if order.default {
            // The agent's default where the profile names a model.
            args.extend(["--model", ""]);
        }
        if let Some(task) = &task {
            args.extend(["--task", task]);
        }
        match projects::request(connection, &args) {
            Ok(body) => {
                let mut made = read(&body).ok_or_else(|| Issue::Check.message().to_owned())?;
                first_message(&mut made);
                return Ok(made);
            }
            Err(why) if why == NAME_USED || why == Issue::Conflict.message() || order.branch.is_none() && crate::projects::is_taken(&why) => reason = why,
            Err(why) => return Err(why),
        }
    }
    Err(reason)
}

/// Work in a temp project is a tab of it: nothing shares its folder before
/// it is kept, so there is no row to make for it. Words that nobody is told
/// name the tab.
fn tab(connection: &Connection, order: &Order, task: Option<String>) -> Result<u32, String> {
    let (_, folder, _) = order.source.own();
    let (shell, _, env) = connection.shell(&crate::settings::current());
    let argv = if order.agent.is_empty() { shell } else { told(order, task) };
    let mut core = connection.stream(false).map_err(|_| connection.unreachable())?;
    core.set_read_timeout(Some(OPENING)).map_err(|_| connection.unreachable())?;
    let mut ask = |request: Request| {
        wire::send(&mut core, &request.encode()).ok()?;
        Reply::decode(&wire::receive(&mut core, wire::MAX_FRAME).ok()?)
    };
    match ask(Request::WorkspaceProgram { workspace: order.source.id.clone(), argv, cwd: folder.to_owned(), env }) {
        Some(Reply::Opened { id }) => {
            if !order.task && !order.words.trim().is_empty() {
                let _ = ask(Request::Rename { id, name: first_line(&order.words) });
            }
            Ok(id)
        }
        Some(Reply::Failed { reason }) => Err(reason),
        _ => Err(Issue::Check.message().to_owned()),
    }
}

/// How long the Core may take to open a Terminal.
const OPENING: Duration = Duration::from_secs(30);

/// The words that open an agent with what it is to do: the profile's or the
/// chat's own, the model and effort chosen for this start, and the first
/// message.
fn told(order: &Order, task: Option<String>) -> Vec<String> {
    let none = order.default && order.choice.model.is_empty();
    let mut argv = vec![order.agent.clone()];
    argv.extend(crate::chat::told(&Choice { none, ..order.choice.clone() }));
    argv.extend(task.into_iter().flat_map(|task| ["--first".to_owned(), task]));
    argv
}

/// The words, and behind them the files' paths as a drop into a Terminal
/// writes them.
pub fn behind(words: &str, files: &[String]) -> String {
    let paths: Vec<String> = files.iter().map(|path| super::window::shell_escaped(path)).collect();
    let words = words.trim_end();
    if words.is_empty() { paths.join(" ") } else { format!("{words} {}", paths.join(" ")) }
}

fn read(body: &str) -> Option<Made> {
    let answer = projects::read(body)?;
    let terminal = projects::number(body, answer.get("terminal")?).filter(|id| *id != 0)?;
    Some(Made { terminal, warning: projects::text(&answer, "warning"), unsent: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_with_nothing_to_say_gets_the_next_free_number() {
        let used = ["workspace 1", "workspace 2", "login"].map(str::to_owned).into();
        assert_eq!(names("", &used).next().unwrap(), "Workspace 3");
        assert_eq!(names("Login", &used).next().unwrap(), "Login 2");
        assert_eq!(names("Search", &used).take(3).collect::<Vec<_>>(), ["Search", "Search 2", "Search 3"]);
        assert_eq!(names("Search", &used).count(), 20, "it gives up in the end");
    }

    #[test]
    fn a_start_names_its_agent_under_every_profile_and_a_terminal_only_names_none() {
        for word in ["agent:claude", "agent:claude@work", "chat:claude", "chat:claude@work", "claude"] {
            assert_eq!(agent_of(word), "Claude Code", "{word}");
        }
        assert_eq!((agent_of("agent:codex"), agent_of("chat:antigravity@x"), agent_of("agy")), ("Codex", "Antigravity", "Antigravity"));
        assert_eq!((agent_of(""), agent_of("zsh")), ("", ""));
    }

    #[test]
    fn an_answer_tells_the_terminal_and_what_went_wrong_on_the_way() {
        let made = read(r#"{"version":1,"terminal":7,"name":"Search","head":"12","baseStatus":"cached","warning":"Some files stayed."}"#);
        assert_eq!(made, Some(Made { terminal: 7, warning: Some("Some files stayed.".into()), unsent: false }));
        assert_eq!(read(r#"{"version":1,"terminal":8}"#), Some(Made { terminal: 8, ..Made::default() }));
        for wrong in ["", "{}", r#"{"version":1}"#, r#"{"version":1,"terminal":0}"#, r#"{"version":2,"terminal":8}"#] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
