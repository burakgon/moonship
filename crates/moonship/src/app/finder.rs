//! Search: one field for where to go, which file to open and what to do.
//! What can be found is read once as it opens, so that no row moves under a
//! hand. Nothing typed here is sent anywhere.
use super::{
    connection::Connection,
    files::{Recent, Search, parse},
    icons::Icon,
    menus::{self, Command},
    picker::{Face, Item, Pick, Picker},
    renderer::Mark,
    search::{fold, score},
    sidebar::{Action, Bar, Rect},
    theme::Theme,
};
use super::conversations::{Conversation, Conversations};
use super::servers::Servers;
use crate::bridge::preview::Server;
use crate::review::files::{self, Answer, Call, Catalog, Issue};
use desktop::window::{Event, KeyKind, MouseKind, View};
use std::sync::{Arc, mpsc};

/// Where a row leads.
/// What Search offers to start: an agent, or one of its profiles.
pub struct Starts {
    pub title: String,
    pub agent: crate::agents::Agent,
    /// Whether it can be a chat there.
    pub chat: bool,
    pub profile: Option<String>,
}

#[derive(Clone)]
pub enum Goal {
    /// What a press on its row in the list does.
    Row(Action),
    /// A tab, by its computer and Terminal.
    Tab(String, u32),
    File(String, Option<usize>),
    Command(Command),
    /// One that listens on the computer it was found on.
    Server(Connection, Server),
    /// An agent to start in the workspace in front: as a chat, or in a
    /// Terminal.
    Agent(crate::agents::Agent, bool),
    /// The same of a profile, by its id, where the computer has profiles.
    Profile(String, bool),
    /// A conversation of an agent on the computer it was found on, to go on
    /// with: as a chat, in a Terminal, or as agents open.
    Resume(Connection, Conversation, Option<bool>),
    /// A project's action to run in a workspace, by their ids.
    Action(String, String),
    /// The page of a workspace's pull request, by its number and address.
    Pull(String, u64, String),
}

/// An action Search offers to run: "Run Test in orbit".
pub struct Run {
    pub workspace: String,
    /// The workspace's name.
    pub place: String,
    pub id: String,
    pub name: String,
    pub icon: Icon,
    /// Of the workspace in front: found by its name alone.
    pub front: bool,
}

/// What is looked through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Everything,
    Commands,
    Servers,
    Conversations,
    /// The pull requests of the workspaces of the computer in front.
    PullRequests,
}

/// Where the conversations of the computer in front belong: the folders of
/// the project in front, and the project of each folder a workspace has.
#[derive(Default, PartialEq)]
pub struct Belongs {
    pub here: Vec<String>,
    pub projects: Vec<(String, String)>,
    /// The profiles of that computer by their ids, each with its title: a
    /// conversation another account keeps is named by it.
    pub profiles: Vec<(String, String)>,
}

impl Belongs {
    fn here(&self, folder: &str) -> bool {
        self.here.iter().any(|here| folder == here || folder.strip_prefix(here.as_str()).is_some_and(|rest| rest.starts_with('/')))
    }

    /// Its project's name: a workspace's there, else its folder's own.
    fn project<'a>(&'a self, folder: &'a str) -> &'a str {
        let named = self.projects.iter().find(|(there, _)| there == folder).map(|(_, project)| project.as_str());
        named.unwrap_or_else(|| folder.rsplit('/').find(|name| !name.is_empty()).unwrap_or(folder))
    }
}

/// A workspace, a tab or a command, with the words it is found by.
struct Entry {
    goal: Goal,
    face: Face,
    name: String,
    aside: String,
    end: String,
    state: super::sidebar::State,
    inferred: bool,
    /// The name, what it belongs to, and the rest.
    words: [String; 3],
    /// Found by its name alone: its workspace is found by the rest.
    tab: bool,
}

impl Entry {
    /// How well it answers all of the words: the less, the better.
    fn grade(&self, words: &[String]) -> Option<usize> {
        let [name, place, more] = &self.words;
        let found = words.iter().map(|word| {
            let near = score(word, name, place, "");
            if self.tab {
                // Its number finds it whole: #1 is not #12.
                return if word.starts_with('#') { (place == word).then_some(0) } else { near.filter(|grade| *grade <= 2) };
            }
            let near = near.filter(|grade| !matches!(self.goal, Goal::Command(_)) || *grade <= 3);
            // A conversation's words are found as they were said, not
            // letter by letter.
            let near = near.filter(|grade| !matches!(self.goal, Goal::Resume(..)) || *grade <= 4);
            // A command's other words are not in sight: one is found where
            // what was typed begins it, as "pref" does "preferences" and
            // "ren" does not.
            let hidden = match self.goal {
                Goal::Command(_) => more.split_whitespace().any(|said| said.starts_with(word.as_str())),
                _ => more.contains(word.as_str()),
            };
            near.or_else(|| hidden.then_some(4))
        });
        found.sum()
    }
}

/// The files of the workspace in front.
struct Names {
    connection: Connection,
    terminal: u32,
    folder: String,
    catalog: Option<Arc<Catalog>>,
    reading: Option<mpsc::Receiver<files::Result<Catalog>>>,
    search: Option<Search>,
    recents: Vec<usize>,
    found: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Head(&'static str),
    Place(usize),
    File(usize),
    Command(usize),
    Server(usize),
    Conversation(usize),
}

pub enum Outcome {
    Stay,
    Close,
    Go(Goal),
    /// What else can be done with it, under its row.
    Menu(Goal, Rect),
}

pub struct Finder {
    list: Picker,
    places: Vec<Entry>,
    commands: Vec<Entry>,
    names: Option<Names>,
    servers: Option<Servers>,
    /// Those of the computer in front, once asked for, where it has them;
    /// the rows of the project in front first.
    conversations: Option<Conversations>,
    talks: Vec<Entry>,
    /// How many of them are of the project in front.
    talks_here: usize,
    belongs: Belongs,
    rows: Vec<Row>,
    pub scope: Scope,
}

/// As many of each kind as leave the others in sight.
const FEW: usize = 6;
const MANY: usize = 100;

impl Finder {
    /// `bars` are the computers that answer, the one in front first.
    pub fn open<'a>(bars: impl Iterator<Item = (&'a str, &'a Bar)>, scope: Scope, remote: bool) -> Self {
        let mut places = Vec::new();
        if scope == Scope::Everything {
            let bars: Vec<_> = bars.collect();
            let several = bars.len() > 1;
            for (at, (computer, bar)) in bars.into_iter().enumerate() {
                places.extend(found_on(computer, bar, several, at == 0));
            }
        } else if scope == Scope::PullRequests {
            places.extend(bars.take(1).flat_map(|(_, bar)| pulls_of(bar, false)));
        }
        let commands = if matches!(scope, Scope::Servers | Scope::Conversations | Scope::PullRequests) { vec![] } else { commands(remote) };
        let mut this = Self {
            list: Picker::default(),
            places,
            commands,
            names: None,
            servers: None,
            conversations: None,
            talks: vec![],
            talks_here: 0,
            belongs: Belongs::default(),
            rows: vec![],
            scope,
        };
        this.find();
        this
    }

    /// The actions of the workspaces of the computer in front.
    pub fn with_actions(mut self, runs: Vec<Run>) -> Self {
        if matches!(self.scope, Scope::Servers | Scope::Conversations) {
            return self;
        }
        for Run { workspace, place, id, name, icon, front } in runs {
            let title = format!("Run {name} in {place}");
            let words = [fold(&title), fold(if front { "action run script" } else { "action run script workspace" }), fold(&format!("{name} {place} dev test lint build"))];
            self.commands.push(Entry {
                goal: Goal::Action(workspace, id),
                face: Face::Icon(icon),
                name: title,
                aside: String::new(),
                end: String::new(),
                state: Default::default(),
                inferred: false,
                words,
                tab: false,
            });
        }
        self.find();
        self
    }

    /// The agents of the computer in front, or its profiles where it has
    /// them, each in its two forms where it can be a chat there, by its
    /// title: "Claude Code · Work as a chat", "Claude Code · Work in a
    /// Terminal".
    pub fn with_agents(mut self, agents: &[Starts]) -> Self {
        if matches!(self.scope, Scope::Servers | Scope::Conversations) {
            return self;
        }
        for Starts { title, agent, chat, profile } in agents {
            let agent = *agent;
            for as_chat in [true, false] {
                if as_chat && !chat {
                    continue;
                }
                let name = if as_chat { format!("{title} as a chat") } else { format!("{title} in a Terminal") };
                let words = [fold(&name), fold("agent start new tab profile"), fold(if as_chat { "chat conversation sohbet" } else { "terminal tui" })];
                self.commands.push(Entry {
                    goal: match profile {
                        Some(id) => Goal::Profile(id.clone(), as_chat),
                        None => Goal::Agent(agent, as_chat),
                    },
                    face: Face::Icon(Icon::agent(agent.name())),
                    name,
                    aside: String::new(),
                    end: String::new(),
                    state: Default::default(),
                    inferred: false,
                    words,
                    tab: false,
                });
            }
        }
        self.find();
        self
    }

    /// The files of a folder are found too: those that are known already, or
    /// once its computer told them.
    pub fn with_files(mut self, view: View, connection: &Connection, terminal: u32, folder: &str, known: Option<Arc<Catalog>>, recent: &Recent) -> Self {
        if self.scope != Scope::Everything || folder.is_empty() {
            return self;
        }
        let mut names = Names {
            connection: connection.clone(),
            terminal,
            folder: folder.to_owned(),
            catalog: None,
            reading: None,
            search: None,
            recents: vec![],
            found: vec![],
        };
        match known {
            Some(catalog) => names.take(view, catalog, recent),
            None => names.read(view),
        }
        self.names = Some(names);
        self
    }

    pub fn with_servers(mut self, servers: Servers) -> Self {
        self.servers = Some(servers);
        self.find();
        self
    }

    /// Where conversations belong, as the computer's list of projects says
    /// now: it can come, or change, after the conversations did. Whether
    /// they stand otherwise for it.
    pub fn belong(&mut self, belongs: Belongs) -> bool {
        if self.belongs == belongs {
            return false;
        }
        self.belongs = belongs;
        if self.talks.is_empty() {
            return false;
        }
        // Their places change, so the one the user went to is known by what
        // it resumes.
        let resumes = |finder: &Self, at: usize| match &finder.talks[at].goal {
            Goal::Resume(_, conversation, _) => Some((conversation.agent.clone(), conversation.id.clone())),
            _ => None,
        };
        let chosen = self.chosen();
        let went_to = chosen.and_then(|row| if let Row::Conversation(at) = row { resumes(self, at) } else { None });
        self.take_talks();
        self.find();
        self.choose(match went_to {
            Some(talk) => (0..self.talks.len()).find(|&at| resumes(self, at).as_ref() == Some(&talk)).map(Row::Conversation),
            None => chosen,
        });
        true
    }

    pub fn with_conversations(mut self, conversations: Conversations) -> Self {
        self.conversations = Some(conversations);
        self.take_talks();
        self.find();
        self
    }

    /// Whether what is typed may be a conversation's, and they were not
    /// asked for yet.
    pub fn wants_conversations(&self) -> bool {
        self.scope == Scope::Everything && self.conversations.is_none() && !self.typed().is_empty()
    }

    /// The rows of the conversations that came: those of the project in
    /// front first, each group newest first, as the computer tells them.
    fn take_talks(&mut self) {
        let Some(conversations) = &self.conversations else { return };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (here, elsewhere): (Vec<&Conversation>, Vec<&Conversation>) = conversations.rows.iter().partition(|c| self.belongs.here(&c.folder));
        self.talks_here = here.len();
        let belongs = &self.belongs;
        let entry = |c: &Conversation, other: bool| {
            let agent = belongs.profiles.iter().find(|(id, _)| *id == c.profile).map_or(crate::conversations::title(&c.agent), |(_, title)| title.as_str());
            let project = belongs.project(&c.folder);
            let end = match (c.terminal, c.elsewhere()) {
                (Some(_), _) => "Open".to_owned(),
                (None, true) => "Running".to_owned(),
                (None, false) => super::shipping::age(now, c.used / 1000),
            };
            Entry {
                goal: Goal::Resume(conversations.route.clone(), c.clone(), None),
                face: Face::Icon(Icon::agent(&c.agent)),
                name: c.title.clone(),
                aside: if other { format!("{agent} · {project}") } else { agent.to_owned() },
                end,
                state: Default::default(),
                inferred: false,
                words: [fold(&c.title), fold(&format!("{agent} {project}")), fold(&c.folder)],
                tab: false,
            }
        };
        let talks: Vec<Entry> = here.iter().map(|c| entry(c, false)).chain(elsewhere.iter().map(|c| entry(c, true))).collect();
        self.talks = talks;
    }

    /// Whether what is typed asks for a server, and none were read yet:
    /// looking for them is work for the computer.
    pub fn wants_servers(&self) -> bool {
        let typed = self.typed();
        let port = typed.trim_start_matches("localhost").trim_start_matches(':');
        self.scope == Scope::Everything
            && self.servers.is_none()
            && (typed.len() >= 5 && "localhost".starts_with(typed) || typed != port && !typed.is_empty() || port.len() >= 4 && port.bytes().all(|b| b.is_ascii_digit()))
    }

    /// Takes what came in. Whether other rows are found by it.
    pub fn wake(&mut self, view: View, recent: &Recent) -> bool {
        if self.servers.as_mut().is_some_and(Servers::poll) {
            self.find_again();
            return true;
        }
        if self.conversations.as_mut().is_some_and(Conversations::poll) {
            self.take_talks();
            self.find_again();
            return true;
        }
        let Some(names) = &mut self.names else { return false };
        if let Some(reading) = &names.reading {
            match reading.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {}
                Ok(Ok(catalog)) => {
                    names.reading = None;
                    names.take(view, Arc::new(catalog), recent);
                    names.ask(&self.list.text.value);
                }
                _ => names.reading = None,
            }
        }
        let Some(found) = names.search.as_mut().and_then(Search::ready) else { return false };
        names.found = found;
        self.find_again();
        true
    }

    /// With what came in late. The row the user went to stays chosen,
    /// wherever it is now: Return must lead where it led a moment ago.
    fn find_again(&mut self) {
        let chosen = self.chosen();
        self.find();
        self.choose(chosen);
    }

    /// The row the user went to, if it was not chosen as it came.
    fn chosen(&self) -> Option<Row> {
        self.list.went_to().and_then(|at| self.rows.get(at).copied())
    }

    fn choose(&mut self, row: Option<Row>) {
        if let Some(at) = row.and_then(|row| self.rows.iter().position(|other| *other == row)) {
            self.list.follow(at);
        }
    }

    pub fn terminal(&self) -> Option<u32> {
        self.names.as_ref().map(|names| names.terminal)
    }

    fn typed(&self) -> &str {
        self.list.text.value.trim()
    }

    fn find(&mut self) {
        let typed = self.typed().to_owned();
        let words: Vec<String> = fold(&typed).split_whitespace().map(str::to_owned).collect();
        self.rows.clear();
        if self.scope == Scope::Conversations {
            let found: Vec<usize> = (0..self.talks.len()).filter(|&at| words.is_empty() || self.talks[at].grade(&words).is_some()).collect();
            let here = found.iter().filter(|&&at| at < self.talks_here).count();
            // A head only where there are both.
            for (at, &row) in found.iter().enumerate() {
                if at == here && here > 0 {
                    self.rows.push(Row::Head("Other projects"));
                }
                self.rows.push(Row::Conversation(row));
            }
            return;
        }
        if words.is_empty() {
            self.rows = match self.scope {
                Scope::Commands => (0..self.commands.len()).map(Row::Command).collect(),
                Scope::Servers => self.servers.iter().flat_map(|servers| servers.matches("")).map(Row::Server).collect(),
                Scope::Everything => self.places.iter().enumerate().filter(|(_, place)| !place.tab).map(|(at, _)| Row::Place(at)).collect(),
                Scope::PullRequests => (0..self.places.len()).map(Row::Place).collect(),
                Scope::Conversations => vec![],
            };
            return;
        }
        let servers: Vec<_> = self.servers.iter().flat_map(|servers| servers.matches(&typed)).map(Row::Server).collect();
        let ranked = |entries: &[Entry]| {
            let mut found: Vec<_> = entries.iter().enumerate().filter_map(|(at, entry)| Some((entry.grade(&words)?, at))).collect();
            found.sort_by_key(|&(grade, _)| grade);
            found
        };
        let (places, commands, talks) = (ranked(&self.places), ranked(&self.commands), ranked(&self.talks));
        // The file search has its own order: how good its first is, is
        // judged by the same rule.
        let files: Vec<usize> = self.names.as_ref().map(|names| names.found.clone()).unwrap_or_default();
        let best = self.names.as_ref().and_then(|names| {
            let path = fold(names.catalog.as_ref()?.paths.get(*files.first()?)?);
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
            let query = fold(parse(&typed).0);
            Some(score(&query, name, folder, "").unwrap_or(5))
        });
        let mut kinds = vec![
            (places.first().map(|found| found.0), "Workspaces", places.iter().map(|&(_, at)| Row::Place(at)).collect::<Vec<_>>()),
            (best, "Files", files.into_iter().map(Row::File).collect()),
            (commands.first().map(|found| found.0), "Commands", commands.iter().map(|&(_, at)| Row::Command(at)).collect()),
            ((!servers.is_empty()).then_some(0), "Servers", servers),
            (talks.first().map(|found| found.0), "Conversations", talks.iter().map(|&(_, at)| Row::Conversation(at)).collect()),
        ];
        kinds.retain(|(grade, ..)| grade.is_some());
        // What answers best comes first.
        kinds.sort_by_key(|(grade, ..)| grade.map(|grade| grade / words.len().max(1)));
        let most = if kinds.len() > 1 { FEW } else { MANY };
        for (_, name, rows) in kinds {
            if self.scope == Scope::Everything {
                self.rows.push(Row::Head(name));
            }
            self.rows.extend(rows.into_iter().take(most));
        }
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> super::picker::Layout {
        let heads = self.rows.iter().enumerate().filter(|(_, row)| matches!(row, Row::Head(_))).map(|(at, _)| at).collect();
        self.list.lay_out(size, scale, (self.rows.len(), usize::MAX), None).with_heads(heads)
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let layout = self.lay_out(size, scale);
        // A server can be opened in more than one way.
        let asked = match event {
            Event::Mouse(mouse) if mouse.kind == MouseKind::Down && mouse.button == 1 => layout.row_at(mouse.x, mouse.y),
            Event::Key(key) if key.kind == Some(KeyKind::Down) && key.code == 0x7c && self.list.text.value.len() == self.list.text.cursor => self.list.chosen(&layout),
            _ => None,
        };
        if let Some(at) = asked
            && let Some(Row::Server(server)) = self.rows.get(at)
            && let (Some(goal), Some(rect)) = (self.server(*server), layout.rect(at))
        {
            return Outcome::Menu(goal, rect);
        }
        // So can a conversation that is not open or running.
        if let Some(at) = asked
            && let Some(Row::Conversation(talk)) = self.rows.get(at)
            && let Goal::Resume(_, conversation, _) = &self.talks[*talk].goal
            && conversation.terminal.is_none()
            && !conversation.elsewhere()
            && let Some(rect) = layout.rect(at)
        {
            return Outcome::Menu(self.talks[*talk].goal.clone(), rect);
        }
        match self.list.input(view, event, &layout) {
            Pick::Stay | Pick::Done => Outcome::Stay,
            Pick::Typed => {
                if let Some(names) = &mut self.names {
                    names.ask(&self.list.text.value);
                }
                self.find();
                Outcome::Stay
            }
            // Only Escape leaves from here. One Backspace too many would
            // delete in the prompt behind it.
            Pick::Back if !matches!(event, Event::Key(key) if key.code == 0x35) => Outcome::Stay,
            Pick::Close | Pick::Back => Outcome::Close,
            Pick::Take(at) => match self.rows.get(at) {
                Some(Row::Place(at)) => Outcome::Go(self.places[*at].goal.clone()),
                Some(Row::Command(at)) => Outcome::Go(self.commands[*at].goal.clone()),
                Some(Row::Conversation(at)) => Outcome::Go(self.talks[*at].goal.clone()),
                Some(Row::Server(at)) => self.server(*at).map_or(Outcome::Stay, Outcome::Go),
                Some(Row::File(at)) => {
                    let path = self.names.as_ref().and_then(|names| names.catalog.as_ref()?.paths.get(*at).cloned());
                    path.map_or(Outcome::Stay, |path| Outcome::Go(Goal::File(path, parse(self.typed()).1)))
                }
                _ => Outcome::Stay,
            },
        }
    }

    fn server(&self, at: usize) -> Option<Goal> {
        let servers = self.servers.as_ref()?;
        Some(Goal::Server(servers.route.clone(), *servers.row(at)?))
    }

    pub fn select_all(&mut self) {
        self.list.text.select_all();
    }

    fn item<'a>(&'a self, at: usize, theme: Option<(&Theme, u8)>) -> Item<'a> {
        let entry = |entry: &'a Entry| Item {
            face: match &entry.face {
                Face::Icon(icon) => Face::Icon(*icon),
                Face::Tile(letters, hue) => Face::Tile(letters.clone(), *hue),
                Face::None => Face::None,
            },
            name: entry.name.as_str().into(),
            aside: entry.aside.as_str().into(),
            end: entry.end.as_str().into(),
            ink: None,
            state: theme.and_then(|(theme, step)| entry.state.icon(entry.inferred, step, theme)),
        };
        match self.rows[at] {
            Row::Head(name) => Item { face: Face::None, name: name.into(), aside: "".into(), end: "".into(), ink: None, state: None },
            Row::Place(at) => entry(&self.places[at]),
            Row::Command(at) => entry(&self.commands[at]),
            Row::Conversation(at) => entry(&self.talks[at]),
            Row::Server(at) => {
                let servers = self.servers.as_ref().and_then(|servers| Some((servers.row(at)?, servers.route.name())));
                let (name, aside, end) = servers.map_or_else(Default::default, |(server, computer)| {
                    let end = if computer == "local" { String::new() } else { computer.to_owned() };
                    (format!("localhost:{}", server.port), server.runtime, end)
                });
                Item { face: Face::Icon(Icon::Server), name: name.into(), aside: aside.into(), end: end.into(), ink: None, state: None }
            }
            Row::File(at) => {
                let path = self.names.as_ref().and_then(|names| names.catalog.as_ref()?.paths.get(at)).map_or("", String::as_str);
                let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
                Item { face: Face::Icon(Icon::File), name: name.into(), aside: folder.into(), end: "".into(), ink: None, state: None }
            }
        }
    }

    fn hint(&self) -> &'static str {
        match self.scope {
            Scope::Everything => "Search workspaces, files and commands",
            Scope::Commands => "Run a command",
            Scope::Servers => "Find a development server by name or port",
            Scope::Conversations => "Find a conversation to resume",
            Scope::PullRequests => "Find a pull request by its number or title",
        }
    }

    fn note(&self) -> &str {
        if let (Scope::Servers, Some(servers)) = (self.scope, &self.servers) {
            servers.empty()
        } else if let (Scope::Conversations, Some(conversations)) = (self.scope, &self.conversations) {
            match &conversations.error {
                Some(reason) => reason,
                None if conversations.waits() => "Looking…",
                None if self.typed().is_empty() => "No conversations to resume here yet",
                None => "Nothing found",
            }
        } else if self.scope == Scope::PullRequests && self.places.is_empty() {
            "No workspace here has a pull request Moonship has seen yet"
        } else if self.names.as_ref().is_some_and(|names| names.reading.is_some() || names.search.as_ref().is_some_and(|search| search.waiting)) {
            "Looking…"
        } else {
            "Nothing found"
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, step: u8, marks: &mut Vec<Mark<'_>>) -> Rect {
        super::picker::behind(size, theme, marks);
        self.list.draw(&self.lay_out(size, scale), theme, self.hint(), self.note(), None, |at| self.item(at, Some((theme, step))), marks)
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let layout = self.lay_out(size, scale);
        let mode = match self.scope {
            Scope::Everything => "everything",
            Scope::Commands => "commands",
            Scope::Servers => "servers",
            Scope::Conversations => "conversations",
            Scope::PullRequests => "pull-requests",
        };
        let note = if self.rows.is_empty() { format!("search-note 0 0 0 0 {}\n", self.note()) } else { String::new() };
        format!("search {mode} {}\n{note}{}", layout.card, self.list.describe(&layout, |at| self.item(at, None)))
    }
}

impl Names {
    fn read(&mut self, view: View) {
        let (tx, rx) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let call = Call::list(self.terminal, &self.folder);
        let reading = std::thread::Builder::new().name("file-names".into()).spawn(move || {
            let names = connection.stream(false).map_err(|_| Issue::Offline).and_then(|stream| files::run(stream, connection.remote(), call));
            let names = names.and_then(|answer| if let Answer::List(catalog) = answer { Ok(catalog) } else { Err(Issue::Changed) });
            if tx.send(names).is_ok() {
                waker.wake();
            }
        });
        self.reading = reading.is_ok().then_some(rx);
    }

    fn take(&mut self, view: View, catalog: Arc<Catalog>, recent: &Recent) {
        self.recents = recent.in_project(&catalog);
        self.search = Search::new(view, catalog.clone());
        self.catalog = Some(catalog);
    }

    fn ask(&mut self, typed: &str) {
        if typed.trim().is_empty() {
            self.found.clear();
        } else if let Some(search) = &mut self.search {
            search.filter(typed, &self.recents);
        }
    }
}

/// The workspaces of a computer and their tabs. Of the one in front those
/// used last come first and the one the user is in comes last: there is no
/// need to go there.
fn found_on(computer: &str, bar: &Bar, several: bool, front: bool) -> Vec<Entry> {
    let place = match computer {
        "local" if cfg!(target_os = "macos") => "This Mac",
        "local" => "This computer",
        name => name,
    };
    let end = if several { place.to_owned() } else { String::new() };
    let here = bar.focus().and_then(|id| bar.projects.workspace(bar.root(id))).map(|ws| ws.id.clone());
    let mut rows: Vec<_> = bar.entries().into_iter().filter(|row| row.start.is_none()).collect();
    if front {
        let used = |id: &str| bar.projects.workspaces.iter().find(|ws| ws.id == id).map_or(0, |ws| bar.projects.used(ws));
        rows.sort_by_key(|row| (here.as_ref() == Some(&row.workspace), std::cmp::Reverse(used(&row.workspace))));
    }
    let mut found = Vec::new();
    for row in rows {
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == row.workspace) else { continue };
        let tabs: Vec<_> = ws.terminals.iter().copied().filter(|&id| bar.has_terminal(id)).collect();
        // A page is found as a tab of its workspace.
        let pages = bar.browsers.keys().filter(|&key| bar.workspace_id(key) == Some(ws.id.as_str()));
        // Its pull request finds it too, by "#128" and by its title.
        let pull = bar.pulls.get(&ws.id).map(|mark| format!("#{} {}", mark.number, mark.title)).unwrap_or_default();
        let more = [&ws.project, &ws.branch, &ws.name, &row.line().to_owned(), &place.to_owned(), &row.state.words().to_owned(), &ws.folder, &pull];
        let (letters, hue) = bar.tile(&ws.root, &ws.project);
        found.push(Entry {
            goal: Goal::Row(Action::Open { computer: computer.to_owned(), workspace: ws.id.clone(), terminal: row.terminal }),
            face: Face::Tile(letters, hue),
            words: [fold(&row.name), fold(row.aside()), fold(&more.map(String::as_str).join(" "))],
            name: row.name.clone(),
            aside: row.aside().to_owned(),
            end: end.clone(),
            state: row.state,
            inferred: row.guessed(),
            tab: false,
        });
        for id in tabs.iter().flat_map(|&id| std::iter::once(id).chain(bar.helpers_of(id))).chain(pages) {
            let name = bar.name(id).into_owned();
            if fold(&name) == fold(&row.name) {
                continue;
            }
            found.push(Entry {
                goal: Goal::Tab(computer.to_owned(), id),
                face: Face::Icon(bar.kind(id)),
                words: [fold(&name), format!("#{id}"), String::new()],
                name,
                aside: row.name.clone(),
                end: end.clone(),
                state: bar.state(id),
                inferred: bar.guessed(id),
                tab: true,
            });
        }
    }
    if front {
        found.extend(pulls_of(bar, true));
    }
    found
}

/// The pull requests of the workspaces of a computer, each leading to its
/// page: found by their number whole, "#12" is not "#128", and by title.
/// Among the workspaces of Search they are found only by what is typed.
fn pulls_of(bar: &Bar, typed: bool) -> Vec<Entry> {
    let mut found: Vec<Entry> = bar
        .projects
        .workspaces
        .iter()
        .filter_map(|ws| {
            let mark = bar.pulls.get(&ws.id)?;
            let state = match (mark.state.as_str(), mark.checks.as_str()) {
                ("merged" | "closed", _) => super::sidebar::State::Quiet,
                _ if mark.conflict => super::sidebar::State::Failed,
                (_, "failing") => super::sidebar::State::Failed,
                (_, "running" | "waiting") => super::sidebar::State::Working,
                _ => super::sidebar::State::Quiet,
            };
            Some(Entry {
                goal: Goal::Pull(ws.id.clone(), mark.number, mark.url.clone()),
                face: Face::Icon(Icon::PullRequest),
                name: mark.title.clone(),
                aside: format!("#{} · {}", mark.number, if ws.main() || ws.name == ws.branch { &ws.project } else { &ws.name }),
                end: mark.words(),
                state,
                inferred: false,
                words: [fold(&mark.title), format!("#{}", mark.number), fold(&format!("{} {} {}", ws.name, ws.branch, mark.words()))],
                tab: typed,
            })
        })
        .collect();
    found.sort_by_key(|entry| match &entry.goal {
        Goal::Pull(_, number, _) => std::cmp::Reverse(*number),
        _ => std::cmp::Reverse(0),
    });
    found
}

/// What the menus can do, with their keys. A computer elsewhere has no
/// browser here.
fn commands(remote: bool) -> Vec<Entry> {
    let mut all: Vec<_> = menus::APP.into_iter().flat_map(|menu| menu.items.iter().map(move |item| (menu.title, item))).filter_map(|(menu, item)| {
        let &desktop::window::MenuItem::Command(mut title, tag, key, held) = item else { return None };
        let command = Command::numbered(tag)?;
        match command {
            Command::Commands | Command::GoToTerminal | Command::Quit | Command::ClearScrollback | Command::SecureKeyboardEntry => return None,
            command if command.browser() && (remote || !desktop::browser::available()) => return None,
            Command::ToggleSidebar => title = "Toggle Sidebar",
            _ => {}
        }
        let words = [fold(title), fold(menu), fold(aliases(command))];
        Some(Entry {
            goal: Goal::Command(command),
            face: Face::Icon(Icon::Right),
            name: title.trim_end_matches('…').to_owned(),
            aside: menu.to_owned(),
            end: shortcut(key, held),
            state: Default::default(),
            inferred: false,
            words,
            tab: false,
        })
    }).collect();
    all.sort_by_key(|entry| if let Goal::Command(command) = entry.goal { priority(command) } else { FIRST.len() });
    all
}

/// What is offered before anything is typed, and the order of commands that
/// match as well as each other.
const FIRST: [Command; 8] = [
    Command::NewWorkspace,
    Command::NewTerminal,
    Command::Browser,
    Command::NewPaneRight,
    Command::NewPaneBelow,
    Command::Review,
    Command::ShowWaitingAgent,
    Command::Settings,
];

fn priority(command: Command) -> usize {
    FIRST.iter().position(|&first| first == command).unwrap_or(FIRST.len())
}

/// Other words a command is looked for by.
fn aliases(command: Command) -> &'static str {
    match command {
        Command::Browser => "chromium chrome web page tab",
        Command::BrowserTab => "chromium web open link url",
        Command::ResumeConversation => "history earlier session conversation chat claude codex antigravity agent continue resume geçmiş önceki sohbet konuşma sürdür",
        Command::DevelopmentServers => "find local remote dev servers localhost port preview vite node python forwarded ports stop close ssh tunnel",
        Command::WhatsNew => "what's new whats new changelog release notes version updates yenilikler sürüm",
        Command::OpenFolder => "add project browse directory files open new terminal path git proje klasör",
        Command::NewWorkspace => "create start new task worktree branch project separate agent ajan görev yeni çalışma alanı dal",
        Command::Review => "git diff changes staged unstaged files patch review hunk history commit notes compare push pull request",
        Command::SwitchForm => "conversation claude code view form show sohbet",
        Command::PairPhone => "direct qr pair scan ios ipad iphone mobile device quic sharing access permissions devices settings wifi tailscale",
        Command::Computers => "bridge remote ssh connect network machines",
        Command::MarkupBrowser => "annotate feedback capture draw",
        Command::NewPaneBelow => "split bottom horizontal",
        Command::NewPaneRight => "split side vertical",
        Command::SetUpAgents => "skill install codex claude",
        Command::Settings => "preferences theme font",
        Command::AgentStatus => "/status /cost /usage chat agent version account model plan left durum",
        Command::AgentContext => "/context chat tokens room full compact bağlam",
        Command::McpServers => "/mcp chat tools servers sign in connect",
        Command::MemoryFiles => "/memory chat claude.md agents.md instructions remember hafıza",
        Command::AgentPermissions => "/permissions chat rules allow deny always allowed tools izinler",
        Command::SubAgents => "/agents chat subagents sub agents",
        Command::AgentTodos => "/todos chat tasks plan list yapılacaklar",
        Command::AgentReview => "/review codex chat diff branch commit inceleme",
        _ => "",
    }
}

#[cfg(target_os = "linux")]
pub(super) fn shortcut(key: &str, held: usize) -> String {
    desktop::window::shortcut_label(key, held)
}

#[cfg(target_os = "macos")]
pub(super) fn shortcut(key: &str, held: usize) -> String {
    use desktop::window::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};
    if key.is_empty() {
        return String::new();
    }
    let mut text: String = [(CONTROL, "⌃"), (OPTION, "⌥"), (SHIFT, "⇧"), (COMMAND, "⌘")].into_iter().filter(|(mask, _)| held & mask != 0).map(|(_, name)| name).collect();
    text.push_str(match key {
        "\t" | "\u{19}" => "⇥",
        "\r" => "↩",
        "\u{f702}" => "←",
        "\u{f703}" => "→",
        "\u{f700}" => "↑",
        "\u{f701}" => "↓",
        "\u{f729}" => "↖",
        "\u{f72b}" => "↘",
        "\u{f72c}" => "⇞",
        "\u{f72d}" => "⇟",
        key => key,
    });
    text.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, project: &str, more: &str) -> Entry {
        Entry {
            goal: Goal::Tab("local".into(), 1),
            face: Face::None,
            name: name.into(),
            aside: project.into(),
            end: String::new(),
            state: Default::default(),
            inferred: false,
            words: [fold(name), fold(project), fold(more)],
            tab: false,
        }
    }

    fn finder(typed: &str) -> Finder {
        let mut this = Finder {
            list: Picker::default(),
            places: vec![
                place("orbit", "main", "waiting for you"),
                place("Skip idle frames", "orbit", "working claude"),
                place("Settings page", "atlas", ""),
            ],
            commands: commands(false),
            names: None,
            servers: None,
            conversations: None,
            talks: vec![],
            talks_here: 0,
            belongs: Belongs::default(),
            rows: vec![],
            scope: Scope::Everything,
        };
        this.list.text = super::super::text_field::TextField::new(typed.into(), false);
        this.find();
        this
    }

    fn talk(title: &str, agent: &str, folder: &str, terminal: Option<u32>, running: bool) -> Conversation {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        Conversation { agent: agent.into(), id: title.into(), title: title.into(), folder: folder.into(), used: now - 3 * 3_600_000, chat: true, running, terminal, profile: String::new() }
    }

    /// The conversations of a computer, newest first, with the project
    /// Orbit in front: in Search's own scope or among the rest.
    fn talking(typed: &str, scope: Scope) -> Finder {
        let mut finder = finder("");
        finder.scope = scope;
        if scope == Scope::Conversations {
            finder.places.clear();
            finder.commands.clear();
        } else {
            finder.places.push(place("Picker notes", "orbit", ""));
        }
        let mut told = Conversations::default();
        told.rows = vec![
            talk("Flaky bridge test", "claude", "/w/orbit/crates", Some(4), false),
            talk("Picker drawing", "claude", "/w/atlas", None, false),
            talk("Rename the socket", "codex", "/w/orbit", None, true),
            talk("Smaller previews", "antigravity", "/w/orbits", None, false),
        ];
        told.rows.extend((1..=8).map(|n| talk(&format!("Picker step {n}"), "claude", "/w/atlas", None, false)));
        let belongs = Belongs { here: vec!["/w/orbit".into()], projects: vec![("/w/atlas".into(), "Atlas".into())], ..Default::default() };
        finder.belong(belongs);
        finder = finder.with_conversations(told);
        finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
        finder.find();
        finder
    }

    fn shown(finder: &Finder) -> Vec<String> {
        (0..finder.rows.len()).map(|at| {
            let item = finder.item(at, None);
            [item.name.as_ref(), item.aside.as_ref(), item.end.as_ref()].join(" | ")
        }).collect()
    }

    #[test]
    fn conversations_of_the_project_in_front_come_first_and_the_rest_under_a_head() {
        let found = shown(&talking("", Scope::Conversations));
        assert_eq!(found[..5], [
            "Flaky bridge test | Claude Code | Open",
            "Rename the socket | Codex | Running",
            "Other projects |  | ",
            "Picker drawing | Claude Code · Atlas | 3h",
            "Smaller previews | Antigravity · orbits | 3h",
        ]);
        assert_eq!(found.len(), 13);
        // One group alone has no head.
        assert_eq!(shown(&talking("socket", Scope::Conversations)), ["Rename the socket | Codex | Running"]);
        assert_eq!(shown(&talking("atlas drawing", Scope::Conversations)), ["Picker drawing | Claude Code · Atlas | 3h"]);
        assert!(shown(&talking("nothing like it", Scope::Conversations)).is_empty());
    }

    #[test]
    fn a_conversation_another_account_keeps_is_named_by_its_profile_and_found_by_it() {
        let listed = |typed: &str, profiles: Vec<(String, String)>| {
            let mut finder = finder("");
            finder.scope = Scope::Conversations;
            finder.places.clear();
            finder.commands.clear();
            let mut told = Conversations::default();
            told.rows = vec![talk("Mine", "claude", "/w/orbit", None, false), talk("Theirs", "claude", "/w/orbit", None, false), talk("Elsewhere", "claude", "/w/atlas", None, false)];
            told.rows[1].profile = "claude@work".into();
            told.rows[2].profile = "claude@work".into();
            finder.belong(Belongs { here: vec!["/w/orbit".into()], profiles, ..Default::default() });
            finder = finder.with_conversations(told);
            finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
            finder.find();
            shown(&finder)
        };
        let work = || vec![("claude@work".to_owned(), "Claude Code · Work".to_owned())];
        assert_eq!(listed("", work()), ["Mine | Claude Code | 3h", "Theirs | Claude Code · Work | 3h", "Other projects |  | ", "Elsewhere | Claude Code · Work · atlas | 3h"]);
        assert_eq!(listed("work", work()), ["Theirs | Claude Code · Work | 3h", "Other projects |  | ", "Elsewhere | Claude Code · Work · atlas | 3h"]);
        // A profile its computer does not list: by its agent's name.
        assert_eq!(listed("", vec![])[1], "Theirs | Claude Code | 3h");
    }

    #[test]
    fn a_list_of_projects_that_comes_late_puts_the_conversations_where_they_belong() {
        let mut finder = talking("", Scope::Conversations);
        // Nothing was known of the projects when they were read.
        assert!(finder.belong(Belongs::default()));
        let found = shown(&finder);
        assert_eq!(found[..2], ["Flaky bridge test | Claude Code · crates | Open", "Picker drawing | Claude Code · atlas | 3h"]);
        // The user went to the second one.
        finder.list.follow(1);
        let belongs = || Belongs { here: vec!["/w/orbit".into()], projects: vec![("/w/atlas".into(), "Atlas".into())], ..Default::default() };
        assert!(finder.belong(belongs()));
        assert_eq!(shown(&finder)[..4], shown(&talking("", Scope::Conversations))[..4]);
        assert_eq!(finder.item(finder.list.went_to().unwrap(), None).name, "Picker drawing");
        // The same again changes nothing.
        assert!(!finder.belong(belongs()));
        // Asked for as soon as something is typed, and once.
        let mut finder = super::tests::finder("");
        assert!(!finder.wants_conversations());
        finder.list.text = super::super::text_field::TextField::new("socket".into(), false);
        assert!(finder.wants_conversations());
        assert!(!finder.with_conversations(Conversations::default()).wants_conversations());
    }

    #[test]
    fn among_the_rest_conversations_are_a_kind_of_their_own_a_few_at_a_time() {
        let found = names(&talking("picker", Scope::Everything));
        let at = found.iter().position(|name| name == "Conversations").unwrap_or_else(|| panic!("{found:?}"));
        let talks: Vec<&String> = found[at + 1..].iter().take_while(|name| !["Workspaces", "Commands"].contains(&name.as_str())).collect();
        assert_eq!(talks.len(), FEW, "{found:?}");
        assert_eq!(talks[0], "Picker drawing");
        // Alone, all of them.
        assert_eq!(names(&talking("picker step", Scope::Everything)).len(), 9);
    }

    fn names(finder: &Finder) -> Vec<String> {
        (0..finder.rows.len()).map(|at| finder.item(at, None).name.into_owned()).collect()
    }

    #[test]
    fn nothing_typed_lists_the_workspaces_alone() {
        assert_eq!(names(&finder("")), ["orbit", "Skip idle frames", "Settings page"]);
    }

    #[test]
    fn what_answers_best_comes_first_whatever_it_is() {
        let found = names(&finder("settings"));
        assert_eq!(found[..2], ["Workspaces", "Settings page"]);
        assert_eq!(found[2..4], ["Commands", "Settings"]);
        let found = names(&finder("split right"));
        assert_eq!(found[..2], ["Commands", "Split Right"]);
        // A name in another language, and a state.
        assert!(names(&finder("çalışma alanı")).contains(&"New Workspace".to_owned()));
        assert!(names(&finder("waiting")).contains(&"orbit".to_owned()));
    }

    #[test]
    fn a_tab_is_found_by_its_whole_number() {
        let mut finder = finder("");
        for (name, number) in [("zsh", "#1"), ("zsh", "#12")] {
            finder.places.push(Entry { tab: true, ..place(name, number, "") });
        }
        let found = |finder: &mut Finder, typed: &str| {
            finder.list.text = super::super::text_field::TextField::new(typed.into(), false);
            finder.find();
            finder.rows.iter().filter_map(|row| if let Row::Place(at) = row { Some(finder.places[*at].words[1].clone()) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(found(&mut finder, "#1"), ["#1"]);
        assert_eq!(found(&mut finder, "zsh #12"), ["#12"]);
        assert_eq!(found(&mut finder, "zsh"), ["#1", "#12"]);
    }

    #[test]
    fn every_word_has_to_be_found() {
        assert_eq!(names(&finder("idle orbit")), ["Workspaces", "Skip idle frames"]);
        assert!(names(&finder("idle atlas")).is_empty());
    }

    #[test]
    fn a_word_a_command_is_found_by_and_does_not_show_counts_from_where_a_word_of_it_begins() {
        let has = |typed: &str, name: &str| names(&finder(typed)).contains(&name.to_owned());
        assert!(has("pref", "Settings") && has("font", "Settings"));
        assert!(!has("ren", "Settings"), "{:?}", names(&finder("ren")));
        assert!(!has("eferences", "Settings"));
        // Each of its words, as they are written: "notes" of "release
        // notes", and "what's" with the quote a keyboard types.
        assert!(has("notes", "What’s New") && !has("otes", "What’s New"));
        assert!(has("what's", "What’s New"));
        // What the row shows is found as before: "ttings" stands in its name.
        assert!(has("ttings", "Settings"));
    }

    #[test]
    fn a_command_shows_the_keys_the_menu_has() {
        let found = finder("split down");
        let item = found.item(1, None);
        assert_eq!(item.name, "Split Down");
        assert_eq!(item.end, if cfg!(target_os = "linux") { "Ctrl+Alt+Shift+D" } else { "⇧⌘D" });
        for (words, name) in [("rename tab", "Rename Tab"), ("skill", "Set Up Agents"), ("preferences", "Settings"), ("add project", "Open Folder")] {
            assert!(names(&finder(words)).contains(&name.to_owned()), "{words}: {:?}", names(&finder(words)));
        }
        assert!(!names(&finder("quit")).iter().any(|name| name.starts_with("Quit")));
    }
}
