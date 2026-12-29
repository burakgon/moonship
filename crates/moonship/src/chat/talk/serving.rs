//! The servers a conversation started that listen now (0.53): those a
//! command of its agent's runs, and those whose command is over and that go on
//! by themselves. They are looked up beside the program's loop, and only while
//! somebody looks at the chat and something it ran may listen.

use super::{Driver, Duration, Instant, J, Talk};
use crate::core::SHELLS;
use crate::sys::{self, Pid, Process};
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// So long after a command began or ended, and so often while any listens or
/// a command runs.
const SOON: Duration = Duration::from_millis(1500);
const OFTEN: Duration = Duration::from_secs(5);
const MOST: usize = 20;
/// What a program takes for itself for a moment, and what a debugger waits at.
const FREE: u16 = 49_152;
const DEBUG: u16 = 9229;
/// A server may take so long to end before it is ended for good.
const GRACE: Duration = Duration::from_secs(5);
/// The conversation of Claude Code whose command a program is.
const SESSION: &str = "CLAUDE_CODE_SESSION_ID";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Server {
    port: u16,
    name: String,
    /// Its command is over.
    left: bool,
    step: Option<String>,
    /// What is ended with it, the listener first, each with when it began.
    ends: Vec<(Pid, u64)>,
}

#[derive(Debug, Default)]
pub(super) struct Serving {
    servers: Vec<Server>,
    looking: Option<Receiver<Vec<Server>>>,
    due: Option<Instant>,
    /// Somebody looks at the chat.
    here: bool,
}

/// Whose servers are looked for.
struct Whose {
    /// The agent's program, or this one, which started that.
    root: Pid,
    starts: bool,
    terminal: String,
    session: String,
    folder: String,
    /// Since when the conversation is, in microseconds since 1970.
    since: u64,
    /// The commands that run, and those that ran last, by their steps.
    steps: Vec<(String, String)>,
}

/// What is asked of the system about a process.
struct Asked<'a> {
    process: &'a dyn Fn(Pid) -> Option<Process>,
    arguments: &'a dyn Fn(Pid) -> Vec<String>,
    variable: &'a dyn Fn(Pid, &str) -> Option<String>,
    folder: &'a dyn Fn(Pid) -> Option<String>,
    /// Whether it has a session of its own, as an agent begins a command.
    leads: &'a dyn Fn(Pid) -> bool,
}

/// Those of the processes that listen which are `whose`, the newest first.
fn servers(listen: &[(Pid, u16)], whose: &Whose, asked: &Asked) -> Vec<Server> {
    let mut all: Vec<(u64, Server)> = Vec::new();
    for &(pid, port) in listen.iter().filter(|(_, port)| (1024..FREE).contains(port) && *port != DEBUG) {
        if all.iter().any(|(_, known)| known.port == port) {
            continue;
        }
        let Some(own) = (asked.process)(pid) else { continue };
        // From the server up to the agent.
        let mut chain = vec![(pid, own.clone())];
        while let Some((_, last)) = chain.last()
            && last.parent > 1
            && last.parent != whose.root
            && chain.len() < 32
            && let Some(above) = (asked.process)(last.parent)
        {
            chain.push((last.parent, above));
        }
        let shell = |process: &Process| SHELLS.contains(&process.name.trim_start_matches('-'));
        // Or what the shell made of itself, as with `exec npx vite` (0.55).
        let begun = |(at, process): &(Pid, Process)| shell(process) || (asked.leads)(*at);
        let under = chain.last().is_some_and(|(_, top)| top.parent == whose.root);
        let runs = |(at, process): &(Pid, Process)| if shell(process) { step_of(&(asked.arguments)(*at), whose) } else { None };
        if under && whose.starts {
            // Up to the shell of the agent's own: under this program is what
            // guards the agent, and the agent under that. An agent that is
            // begun by another program has the shell with the command.
            let agent = chain.iter().rposition(|(_, process)| !process.name.starts_with("moonship"));
            let below = agent.and_then(|agent| agent.checked_sub(1)).filter(|below| begun(&chain[*below]));
            let Some(top) = below.or_else(|| chain.iter().rposition(|one| runs(one).is_some())) else { continue };
            chain.truncate(top + 1);
        }
        let top = chain.last().unwrap();
        // A command of an agent's runs in a shell; a server of tools of its own
        // does not, and is none of the conversation's.
        if under && !begun(top) {
            continue;
        }
        if !under && !stays(&chain, whose, asked) {
            continue;
        }
        let step = match under {
            true if shell(&top.1) => runs(top),
            true => step_become(&(asked.arguments)(top.0), whose),
            false => None,
        };
        // What took it up as its command ended is none of it.
        let of_it = |at: Pid| under || marked(at, whose, asked);
        let ends = chain.iter().filter(|(at, process)| *at == pid || of_it(*at) && !shell(process)).map(|(at, process)| (*at, process.started));
        let name = called(&own.name, &(asked.arguments)(pid));
        all.push((own.started, Server { port, name, left: !under, step: step.cloned(), ends: ends.collect() }));
    }
    all.sort_by_key(|(started, server)| (std::cmp::Reverse(*started), server.port));
    all.into_iter().map(|(_, server)| server).take(MOST).collect()
}

/// The step whose command a shell of these arguments runs.
fn step_of<'w>(arguments: &[String], whose: &'w Whose) -> Option<&'w String> {
    let line = arguments.join(" ");
    whose.steps.iter().find(|(_, command)| !command.is_empty() && line.contains(command.as_str())).map(|(id, _)| id)
}

/// The step whose command made this program of its shell: by what it was given,
/// as `npx` calls itself `npm exec`.
fn step_become<'w>(arguments: &[String], whose: &'w Whose) -> Option<&'w String> {
    let line = arguments.join(" ");
    let given = |command: &str| command.rsplit_once("exec ").and_then(|(_, became)| became.trim().split_once(' ')).is_some_and(|(_, given)| line.ends_with(given.trim()));
    whose.steps.iter().find(|(_, command)| given(command)).map(|(id, _)| id)
}

/// Whether what the agent does not run any more was started by a command of
/// this conversation: it runs in no Terminal any more, and has the
/// conversation's own marks and folder.
fn stays(chain: &[(Pid, Process)], whose: &Whose, asked: &Asked) -> bool {
    let (pid, own) = &chain[0];
    chain.last().is_some_and(|(_, top)| top.parent <= 1)
        && !chain.iter().any(|(_, process)| process.name.starts_with("moonship"))
        && own.started >= whose.since
        && marked(*pid, whose, asked)
        && (asked.variable)(*pid, SESSION).is_none_or(|session| session == whose.session)
        && (asked.folder)(*pid).is_some_and(|folder| std::path::Path::new(&folder).starts_with(&whose.folder))
}

/// Whether the process was given the conversation's Terminal.
fn marked(pid: Pid, whose: &Whose, asked: &Asked) -> bool {
    !whose.terminal.is_empty() && (asked.variable)(pid, "MOONSHIP_TERMINAL").as_deref() == Some(whose.terminal.as_str())
}

/// What a server is called: of an interpreter the script or the module it
/// runs, "vite" and not "node".
fn called(program: &str, arguments: &[String]) -> String {
    let program = crate::bridge::preview::shown_name(program);
    let base = program.to_lowercase();
    if !["node", "python", "ruby", "bun", "deno", "php"].iter().any(|one| base.starts_with(one)) {
        return program;
    }
    let mut rest = arguments.iter().skip(1);
    while let Some(word) = rest.next() {
        if word == "-m" {
            return rest.next().cloned().unwrap_or(program);
        }
        if !word.starts_with('-') {
            let file = word.rsplit('/').next().unwrap_or_default();
            let name = [".js", ".mjs", ".cjs", ".ts", ".py", ".rb"].iter().find_map(|end| file.strip_suffix(end)).unwrap_or(file);
            let plain = !name.is_empty() && name.len() <= 40 && !["index", "main", "cli", "run", "server"].contains(&name) && !name.contains(char::is_whitespace);
            return if plain { name.to_owned() } else { program };
        }
    }
    program
}

/// Ends it: asked to, and after a while for good.
fn end(server: &Server) -> Result<J, String> {
    let still = |(pid, started): &(Pid, u64)| sys::process(*pid).is_some_and(|process| process.started == *started);
    let tell = |signal| server.ends.iter().filter(|one| still(one)).for_each(|(pid, _)| drop(sys::signal_process(*pid, signal)));
    tell(sys::SIGTERM);
    for (patience, hard) in [(GRACE, true), (Duration::from_secs(1), false)] {
        let until = Instant::now() + patience;
        while Instant::now() < until {
            if !server.ends.iter().any(still) {
                return Ok(J::obj());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if hard {
            tell(sys::SIGKILL);
        }
    }
    Err(format!("The server at port {} did not end.", server.port))
}

impl Talk {
    /// A command began or ended: something may listen since, or no more.
    pub(super) fn serving_note(&mut self, item: &J) {
        if item.str("kind") == Some("step") && item.str("verb") == Some("run") {
            let soon = Instant::now() + SOON;
            self.serving.due = Some(self.serving.due.map_or(soon, |due| due.min(soon)));
        }
    }

    /// So many clients look at the chat.
    pub fn serving_for(&mut self, clients: usize) {
        if !std::mem::replace(&mut self.serving.here, clients > 0) && clients > 0 {
            self.serving.due = Some(Instant::now());
        }
    }

    /// Looks them up where it is time to, and takes in what was found.
    pub fn serve(&mut self, driver: &dyn Driver) {
        if let Some(looking) = &self.serving.looking {
            match looking.try_recv() {
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {}
                Ok(servers) => {
                    let again = !servers.is_empty() || self.commands().any(|item| item.str("state") == Some("doing"));
                    self.serving.servers = servers;
                    if again && self.serving.due.is_none() {
                        self.serving.due = Some(Instant::now() + OFTEN);
                    }
                }
            }
            self.serving.looking = None;
        }
        // What a test has runs nothing.
        if self.helper || !self.serving.here || cfg!(test) || !self.serving.due.is_some_and(|due| Instant::now() >= due) {
            return;
        }
        self.serving.due = None;
        if self.serving.servers.is_empty() && self.commands().next().is_none() {
            return;
        }
        let whose = self.whose(driver);
        let (tell, looking) = mpsc::channel();
        let look = move || {
            let listen = crate::bridge::preview::ports().unwrap_or_default();
            let variable = |pid: Pid, name: &str| sys::variable(pid, name).and_then(|value| value.into_string().ok());
            let leads = |pid: Pid| sys::session(pid) == Some(pid);
            let _ = tell.send(servers(&listen, &whose, &Asked { process: &sys::process, arguments: &sys::arguments, variable: &variable, folder: &sys::folder, leads: &leads }));
        };
        if std::thread::Builder::new().name("chat-servers".into()).spawn(look).is_ok() {
            self.serving.looking = Some(looking);
        }
    }

    pub(super) fn serving_wake(&self) -> Option<Instant> {
        let looking = self.serving.looking.as_ref().map(|_| Instant::now() + Duration::from_millis(50));
        looking.or(self.serving.due.filter(|_| self.serving.here && !self.helper))
    }

    /// The commands it ran, the last first.
    fn commands(&self) -> impl Iterator<Item = &J> {
        self.entries.iter().rev().filter(|entry| entry.kind == "step").filter_map(|entry| entry.item.as_ref()).filter(|item| item.str("verb") == Some("run"))
    }

    fn whose(&self, driver: &dyn Driver) -> Whose {
        let command = |item: &J| Some((item.str("id")?.to_owned(), item.str("what")?.lines().next()?.trim().to_owned()));
        let (runs, ran): (Vec<&J>, Vec<&J>) = self.commands().take(60).partition(|item| item.str("state") == Some("doing"));
        // Of an agent in a Terminal its program is known; every other one was
        // started by this program.
        let follows = driver.given().pid.filter(|_| self.told.flag("follows"));
        Whose {
            root: follows.unwrap_or_else(|| std::process::id() as Pid),
            starts: follows.is_none(),
            terminal: self.secrets.terminal.trim_start_matches("Terminal ").to_owned(),
            session: self.head.str("session").unwrap_or_default().to_owned(),
            folder: std::fs::canonicalize(self.head.str("folder").unwrap_or_default()).map(|folder| folder.to_string_lossy().into_owned()).unwrap_or_default(),
            since: (self.entries.first().map_or(0.0, |entry| entry.at) * 1000.0) as u64,
            steps: runs.into_iter().chain(ran).filter_map(command).collect(),
        }
    }

    pub(super) fn tell_serving(&self, state: &mut J) {
        if self.serving.servers.is_empty() {
            return;
        }
        let told = self.serving.servers.iter().map(|server| {
            let secure = server.step.as_deref().and_then(|step| self.memory(step)).and_then(|step| step.str("out")).is_some_and(|out| out.contains(&format!("https://localhost:{}", server.port)));
            let told = J::obj().with("port", f64::from(server.port)).with("url", format!("{}://localhost:{}", if secure { "https" } else { "http" }, server.port));
            let told = if server.name.is_empty() { told } else { told.with("name", server.name.as_str()) };
            let told = told.with("by", if server.left { "left" } else { "agent" });
            server.step.iter().fold(told, |told, step| told.with("step", step.as_str()))
        });
        state.set("servers", J::Arr(told.collect()));
    }

    /// `{"do":"end-server","port":5173}`: answered once it is gone.
    pub(super) fn end_server(&mut self, key: &str, request: &J) -> Option<Result<J, String>> {
        let port = request.num("port").unwrap_or_default();
        let Some(server) = self.serving.servers.iter().find(|server| f64::from(server.port) == port).cloned() else {
            return Some(Err("That server is not there any more.".into()));
        };
        self.later.long("end-server", key, GRACE * 2, move || end(&server));
        self.serving.due = Some(Instant::now() + Duration::from_millis(200));
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A process, by its number: its name, what started it, its arguments, its
    /// Terminal and conversation, and its folder.
    type Row = (Pid, &'static str, Pid, &'static str, Option<(&'static str, &'static str)>, &'static str);

    fn found(rows: &[Row], listen: &[(Pid, u16)]) -> Vec<Server> {
        found_under(10, false, rows, listen)
    }

    fn found_under(root: Pid, starts: bool, rows: &[Row], listen: &[(Pid, u16)]) -> Vec<Server> {
        found_of(root, starts, &[], rows, listen)
    }

    /// The same, where `leads` have a session of their own.
    fn found_of(root: Pid, starts: bool, leads: &[Pid], rows: &[Row], listen: &[(Pid, u16)]) -> Vec<Server> {
        let all: HashMap<Pid, &Row> = rows.iter().map(|row| (row.0, row)).collect();
        let process = |pid: Pid| {
            all.get(&pid).map(|row| Process { name: row.1.into(), parent: row.2, foreground: 0, started: 1000 + pid as u64, tty: None, group: pid, stopped: false })
        };
        let arguments = |pid: Pid| all.get(&pid).map(|row| row.3.split('|').map(str::to_owned).collect()).unwrap_or_default();
        let variable = |pid: Pid, name: &str| all.get(&pid).and_then(|row| row.4).map(|(terminal, session)| if name == SESSION { session } else { terminal }).map(str::to_owned);
        let folder = |pid: Pid| all.get(&pid).map(|row| row.5.to_owned());
        let steps = vec![("c1".into(), "npm run dev".into()), ("c2".into(), "cd web && exec npx vite preview --port 4173".into())];
        let whose = Whose { root, starts, terminal: "7".into(), session: "s1".into(), folder: "/work/orbit".into(), since: 1000, steps };
        servers(listen, &whose, &Asked { process: &process, arguments: &arguments, variable: &variable, folder: &folder, leads: &|pid| leads.contains(&pid) })
    }

    const HERE: &str = "/work/orbit/web";

    #[test]
    fn the_servers_of_a_conversation_are_those_its_commands_started_and_no_other() {
        let rows: Vec<Row> = vec![
            (10, "claude", 5, "claude", None, HERE),
            (20, "zsh", 10, "zsh|-c|eval 'npm run dev'", None, HERE),
            (21, "npm", 20, "npm|run|dev", None, HERE),
            (22, "node", 21, "node|/work/orbit/node_modules/.bin/vite", None, HERE),
            // A server of tools of the agent's own.
            (30, "node", 10, "node|tools.js", None, HERE),
            // Its command is over.
            (2, "systemd", 1, "systemd|--user", None, "/"),
            (40, "Python", 2, "python3|-m|http.server|8000", Some(("7", "s1")), HERE),
            // Those of another Terminal, another conversation, another folder,
            // and one a person runs in a shell.
            (50, "node", 1, "node|a.js", Some(("8", "s1")), HERE),
            (51, "node", 1, "node|a.js", Some(("7", "s2")), HERE),
            (52, "node", 1, "node|a.js", Some(("7", "s1")), "/work/notes"),
            (53, "node", 60, "node|a.js", Some(("7", "s1")), HERE),
            (60, "zsh", 61, "zsh", None, HERE),
            (61, "moonship", 1, "moonship", None, HERE),
        ];
        let listen = [(22, 5173), (22, 9229), (22, 51_000), (30, 4000), (40, 8000), (50, 5001), (51, 5002), (52, 5003), (53, 5004), (22, 80)];
        let found = found(&rows, &listen);
        let told: Vec<_> = found.iter().map(|server| (server.port, server.name.as_str(), server.left, server.step.as_deref())).collect();
        assert_eq!(told, [(8000, "http.server", true, None), (5173, "vite", false, Some("c1"))]);
        // The server is ended with what would begin it again, and never the
        // agent or the shell its other commands run in.
        assert_eq!(found[1].ends, [(22, 1022), (21, 1021)]);
        assert_eq!(found[0].ends, [(40, 1040)]);
    }

    /// In a chat of its own this program started the agent, by its guard or
    /// not, and the same servers are the conversation's.
    #[test]
    fn so_are_those_of_an_agent_that_this_program_started() {
        let rows: Vec<Row> = vec![
            (5, "moonship", 1, "moonship|chat", None, HERE),
            (9, "moonship", 5, "moonship|guard", None, HERE),
            (10, "claude", 9, "claude|-p", None, HERE),
            (20, "zsh", 10, "zsh|-c|eval 'npm run dev'", None, HERE),
            (21, "npm", 20, "npm|run|dev", None, HERE),
            (22, "node", 21, "node|/work/orbit/node_modules/.bin/vite", None, HERE),
            (30, "node", 10, "node|tools.js", None, HERE),
            // Tools that a program of the shell's begins.
            (31, "npm", 10, "npm|exec|tools", None, HERE),
            (32, "sh", 31, "sh|-c|tools", None, HERE),
            (33, "node", 32, "node|tools", None, HERE),
            // An agent that another program begins, and its command.
            (40, "node", 5, "node|agent.js", None, HERE),
            (41, "agent", 40, "agent", None, HERE),
            (42, "bash", 41, "bash|-lc|npm run dev", None, HERE),
            (43, "node", 42, "node|b.js", None, HERE),
        ];
        let found = found_under(5, true, &rows, &[(22, 5173), (30, 4000), (33, 4001), (43, 5174)]);
        let told: Vec<_> = found.iter().map(|server| (server.port, server.step.as_deref(), server.ends.clone())).collect();
        assert_eq!(told, [(5174, Some("c1"), vec![(43, 1043)]), (5173, Some("c1"), vec![(22, 1022), (21, 1021)])]);
    }

    /// A command that puts its program in the place of its shell is one all the
    /// same, and is ended whole. What a server of tools begins in a session of
    /// its own, as a browser, is none.
    #[test]
    fn so_is_one_whose_shell_became_it() {
        let rows: Vec<Row> = vec![
            (5, "moonship", 1, "moonship|chat", None, HERE),
            (10, "claude", 5, "claude|-p", None, HERE),
            (20, "node", 10, "npm|exec|vite|preview|--port|4173", None, HERE),
            (21, "sh", 20, "sh|-c|vite preview --port 4173", None, HERE),
            (22, "node", 21, "node|/work/orbit/node_modules/.bin/vite|preview", None, HERE),
            (30, "node", 10, "node|tools.js", None, HERE),
            (31, "Chrome", 30, "Chrome|--remote-debugging-port=0", None, HERE),
        ];
        for (root, starts) in [(5, true), (10, false)] {
            let found = found_of(root, starts, &[5, 20, 31], &rows, &[(22, 4173), (31, 4001)]);
            let told: Vec<_> = found.iter().map(|server| (server.port, server.name.as_str(), server.step.as_deref(), server.ends.clone())).collect();
            assert_eq!(told, [(4173, "vite", Some("c2"), vec![(22, 1022), (20, 1020)])], "{starts}");
        }
    }

    #[test]
    fn a_server_that_is_ended_is_gone_also_where_it_does_not_listen_to_that() {
        use std::os::unix::process::CommandExt;
        for script in ["sleep 60", "trap '' TERM; while :; do sleep 0.1; done"] {
            let mut child = std::process::Command::new("/bin/sh").args(["-c", script]).process_group(0).spawn().unwrap();
            std::thread::sleep(Duration::from_millis(200));
            let pid = child.id() as Pid;
            let server = Server { port: 5173, name: "vite".into(), left: true, step: None, ends: vec![(pid, sys::process(pid).unwrap().started)] };
            let waits = std::thread::spawn(move || child.wait());
            assert!(end(&server).is_ok(), "{script}");
            let _ = waits.join();
            let _ = sys::signal_group(pid, sys::SIGKILL);
        }
    }
}
