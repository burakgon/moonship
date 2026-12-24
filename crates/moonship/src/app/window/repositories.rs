//! A Git repository added to a project. The project's menu, its page in
//! Settings, the menu bar, Search and the page of new work offer the same:
//! the projects of that computer it does not have yet, and a folder chosen
//! there. A piece of work can get one more of those its project has. The
//! computer of the project does it, off the window's thread, and says in its
//! own words what it does not take.
use super::menu::{Menu, Offer};
use super::tidying::Back;
use super::*;
use crate::agents::{Agent, folders};
use crate::app::folders::Folders;
use crate::app::icons::Icon;
use crate::app::projects::{Workspace, way};
use crate::app::projects_page::Pick;
use crate::app::sidebar::Goes;
use crate::chat::js::J;

/// How many projects are offered by name: any other has its folder.
const OFFERED: usize = 8;
/// What takes longer than this is said while it goes on.
const SOON: Duration = Duration::from_millis(500);

/// What is asked of a project's computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum What {
    /// The repository in `folder` goes into the project at `root`.
    Add { root: String, folder: String },
    /// The one of this id leaves it. Nothing on the disk changes.
    Remove { root: String, id: String, folder: String },
    /// The project's repository of this id gets a worktree of its own in the
    /// piece of work of `row`, on the branch that has.
    Join { row: String, id: String, name: String },
}

impl What {
    fn words(&self) -> Vec<&str> {
        match self {
            What::Add { root, folder } => vec!["repositories", root, "add", folder],
            What::Remove { root, id, .. } => vec!["repositories", root, "remove", id],
            What::Join { row, id, .. } => vec!["join", row, id],
        }
    }

    /// What it is called before its computer says so.
    fn named(&self) -> &str {
        match self {
            What::Add { folder, .. } | What::Remove { folder, .. } => folder.trim_end_matches('/').rsplit('/').next().unwrap_or(folder),
            What::Join { name, .. } => name,
        }
    }

    fn goes_on(&self) -> String {
        format!("{} {}…", if matches!(self, What::Remove { .. }) { "Taking out" } else { "Adding" }, self.named())
    }
}

struct Asked {
    route: Connection,
    what: What,
    /// Its folder was chosen in the list of that computer's folders, which
    /// waits for the answer.
    chosen: bool,
    /// It takes back what was just done, which says nothing of it.
    back: bool,
    since: Instant,
    /// The line that says it goes on, once it takes longer than a press
    /// should.
    says: Option<u32>,
    answer: mpsc::Receiver<Result<String, String>>,
}

#[derive(Default)]
pub(super) struct Repositories {
    /// A folder is being chosen for the project at this one, on which
    /// computer.
    wanted: Option<(Connection, String)>,
    asked: Vec<Asked>,
}

/// What goes to another window as this one closes: what computers have not
/// answered yet, for it to be said there.
pub(super) struct Part(Vec<Asked>);

impl Repositories {
    pub(super) fn part(&mut self, goes: &Goes) -> Part {
        Part(if goes.all() { std::mem::take(&mut self.asked) } else { Vec::new() })
    }

    pub(super) fn join(&mut self, Part(asked): Part) {
        // Each says anew that it goes on: that stood in the other window. The
        // list of folders one was chosen in is gone with that.
        self.asked.extend(asked.into_iter().map(|asked| Asked { says: None, chosen: false, ..asked }));
    }
}

/// Behind "server was added.": what gives the folder to the agents that run
/// in a Terminal where it was. Nobody tells those by themselves, as a chat
/// does, and one that takes no folders is told where it is. `way` leads there
/// from the folder they work in, and one that lies in that is at hand already.
fn gives(agents: &[Agent], way: &str) -> String {
    if !way.starts_with("..") {
        return String::new();
    }
    let (takes, told): (Vec<Agent>, Vec<Agent>) = agents.iter().copied().partition(|&agent| folders::takes(agent));
    let tell = match told[..] {
        [] => String::new(),
        [_, _, ..] if takes.is_empty() => format!(" Tell its agents where it is: {way}."),
        _ => format!(" Tell {} where it is: {way}.", crate::chat::several::named(told.iter().map(|agent| agent.title()))),
    };
    let start = match takes[..] {
        [] => String::new(),
        [agent @ (Agent::Claude | Agent::Antigravity)] if told.is_empty() => format!(" Start {} again to give it the folder, or type /add-dir {way}.", agent.title()),
        [Agent::Codex] if told.is_empty() => " Send its next message from the chat, or start Codex again, to give it the folder.".to_owned(),
        [agent] => format!(" Start {} again to give it the folder.", agent.title()),
        _ if told.is_empty() => " Start its agents again to give them the folder.".to_owned(),
        _ => " Start its other agents again to give them the folder.".to_owned(),
    };
    tell + &start
}

/// Whether the folder a computer's shells start in is the one at `root`.
fn home(bar: &Bar, root: &str) -> bool {
    bar.called(root, "") == "Home"
}

/// Whether the project at `root` can have another repository: not on a
/// computer that keeps one for each, and not what is no project, the home
/// folder or a temp project.
fn takes_more(bar: &Bar, root: &str) -> bool {
    bar.projects.ready && bar.projects.several && bar.projects.saved().any(|ws| ws.root == root) && !home(bar, root)
}

impl Viewer {
    fn bar_named(&self, computer: &str) -> Option<&Bar> {
        if computer == self.connection.name() {
            return self.bar.as_ref();
        }
        self.fleet.ready_bars().find(|(name, _)| *name == computer).map(|(_, bar)| bar)
    }

    /// The projects the one at `root` could have as repositories, those used
    /// last first, and a folder to choose after them; empty where there is
    /// none. Nothing where its computer has no more than one for a project.
    fn repositories_menu(&self, computer: &str, root: &str) -> Option<Menu> {
        let bar = self.bar_named(computer).filter(|bar| takes_more(bar, root))?;
        let projects = &bar.projects;
        let own = projects.own_folder(root).or_else(|| projects.main(root))?;
        let has = |folder: &str| folder == root || own.repositories.iter().any(|one| one.source == folder);
        let used = |ws: &&Workspace| projects.saved().filter(|row| row.root == ws.root).map(|row| projects.used(row)).max();
        let could = |ws: &&Workspace| ws.git && !has(&ws.root) && !projects.missing.contains(&ws.root) && !home(bar, &ws.root);
        let mut all: Vec<_> = projects.mains().filter(could).collect();
        all.sort_by_key(|ws| std::cmp::Reverse(used(ws)));
        all.truncate(OFFERED);
        let mut menu = Menu::new();
        for ws in &all {
            let name = bar.called(&ws.root, &ws.project);
            menu.add(name.clone(), Offer::AddRepository(computer.to_owned(), root.to_owned(), Some(ws.root.clone())));
            menu.tile(bar.tile(&ws.root, &ws.project));
            // Two of one name are told apart by where they are.
            if all.iter().filter(|other| bar.called(&other.root, &other.project) == name).count() > 1 {
                menu.line(&bar.abbreviate(&ws.root));
            }
        }
        if !all.is_empty() {
            menu.rule();
            menu.add("Choose Folder…", Offer::AddRepository(computer.to_owned(), root.to_owned(), None));
            menu.icon(Icon::Folder);
        }
        Some(menu)
    }

    /// "Add Repository ▸" in the menu of a project. With no other project
    /// that could be one, it asks for a folder at once.
    pub(super) fn add_repository_item(&self, menu: &mut Menu, computer: &str, root: &str) {
        let Some(sub) = self.repositories_menu(computer, root) else { return };
        if sub.is_empty() {
            menu.add("Add Repository…", Offer::AddRepository(computer.to_owned(), root.to_owned(), None));
        } else {
            menu.sub("Add Repository", sub);
        }
    }

    /// The same under a button that says "Add Repository…".
    pub(super) fn offer_repositories(&mut self, view: View, computer: &str, root: &str, under: Rect) {
        let Some(menu) = self.repositories_menu(computer, root) else { return };
        if menu.is_empty() {
            self.add_repository(view, computer, root, None);
        } else {
            self.offer_at(view, menu, Some(under));
        }
    }

    /// "Add Repository ▸" of a piece of work: those of its project it has no
    /// worktree of. Left out where it has them all.
    pub(super) fn join_repository_item(&self, menu: &mut Menu, ws: &Workspace) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready && bar.projects.several && ws.linked()) else { return };
        let Some(project) = bar.projects.own_folder(&ws.root) else { return };
        // A row with one tells none, and has the project's own.
        let has = |source: &str| if ws.repositories.is_empty() { source == ws.root } else { ws.repositories.iter().any(|one| one.source == source) };
        let mut sub = Menu::new();
        for one in project.repositories.iter().filter(|one| !one.missing && !has(&one.source)) {
            sub.add(one.name.clone(), Offer::JoinRepository(ws.id.clone(), one.id.clone(), one.name.clone()));
        }
        if !sub.is_empty() {
            menu.sub("Add Repository", sub);
        }
    }

    /// Puts the repository in `folder` into a project, or one whose folder
    /// is asked for first.
    pub(super) fn add_repository(&mut self, view: View, computer: &str, root: &str, folder: Option<String>) {
        let Some(route) = self.route_of(computer) else { return };
        match folder {
            Some(folder) => self.ask_repository(view, route, What::Add { root: root.to_owned(), folder }, false, false),
            None => self.want_repository(view, route, root.to_owned()),
        }
    }

    /// The project in front, by its folder and what it is called, where it
    /// can have another repository.
    fn takes_repositories(&self) -> Option<(String, String)> {
        let bar = self.bar.as_ref()?;
        let ws = bar.workspace_in_front().filter(|ws| !ws.temp && takes_more(bar, &ws.root))?;
        Some((ws.root.clone(), bar.called(&ws.root, &ws.project)))
    }

    /// What Search has beside "Add Repository to".
    pub(super) fn repositories_go_to(&self) -> Option<String> {
        self.takes_repositories().map(|(_, name)| name)
    }

    /// "Add Repository…" of the menu bar and of Search: the page of the
    /// project in front, at its repositories, with the menu open under the
    /// button there. With none in front the list of projects shows, to choose
    /// one.
    pub(super) fn add_repository_in_front(&mut self, view: View) {
        let front = || self.takes_repositories().map(|(root, _)| (self.connection.name().to_owned(), root));
        let project = self.shown_project().or_else(front);
        self.offer_repositories_of(view, project);
    }

    fn offer_repositories_of(&mut self, view: View, project: Option<(String, String)>) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.offer_repositories_of(view, project));
        }
        let Some((computer, root)) = project else {
            self.open_projects(view, Pick::All, None);
            return self.show_project_tab(view, "repositories");
        };
        self.open_project_tab(view, root, computer, "repositories");
        if let Some(page) = &mut self.projects_page {
            page.offer_repositories();
        }
    }

    /// × of a repository on the project's page, pressed twice.
    pub(super) fn remove_repository(&mut self, view: View, computer: &str, root: String, id: String, folder: String) {
        let Some(route) = self.route_of(computer) else { return };
        self.ask_repository(view, route, What::Remove { root, id, folder }, false, false);
    }

    pub(super) fn join_repository(&mut self, view: View, row: String, id: String, name: String) {
        self.ask_repository(view, self.connection.clone(), What::Join { row, id, name }, false, false);
    }

    /// Undo, pressed on what said that one was added or taken out.
    pub(super) fn repository_back(&mut self, view: View, computer: &str, what: What) {
        let Some(route) = self.route_of(computer) else { return };
        self.ask_repository(view, route, what, false, true);
    }

    fn want_repository(&mut self, view: View, route: Connection, root: String) {
        if route.remote() || self.control {
            self.starting.choose_in(Folders::of_repositories(view, route.clone()));
        } else if let Err(reason) = view.choose_folder("Choose the folder of a Git repository", "Add") {
            return self.tell_failure(view, &format!("Cannot ask for a folder: {reason}"));
        }
        self.repositories.wanted = Some((route, root));
        view.request_frame();
    }

    /// Another folder is asked for in the place of a repository's, or none
    /// any more.
    pub(super) fn no_repository(&mut self) {
        self.repositories.wanted = None;
    }

    /// Takes the folder that was chosen, or none, where it was asked for a
    /// repository: whether it was.
    pub(super) fn repository_chosen(&mut self, view: View, folder: Option<&str>) -> bool {
        let Some((route, root)) = self.repositories.wanted.take() else { return false };
        if let Some(folder) = folder {
            self.ask_repository(view, route, What::Add { root, folder: folder.to_owned() }, true, false);
        }
        true
    }

    fn ask_repository(&mut self, view: View, route: Connection, what: What, chosen: bool, back: bool) {
        // Pressed again while it is on its way there.
        if self.repositories.asked.iter().any(|asked| asked.what == what && asked.route.same(&route)) {
            return;
        }
        let (tx, answer) = mpsc::channel();
        let (there, words, waker) = (route.clone(), what.clone(), view.waker());
        let started = std::thread::Builder::new().name("repository".into()).spawn(move || {
            if tx.send(crate::app::projects::request(&there, &words.words())).is_ok() {
                waker.wake();
            }
        });
        if started.is_ok() {
            view.waker().wake_after(SOON);
            self.repositories.asked.push(Asked { route, what, chosen, back, since: Instant::now(), says: None, answer });
        }
    }

    /// Takes what the computers answered, and says it.
    pub(super) fn tend_repositories(&mut self, view: View) {
        for mut asked in std::mem::take(&mut self.repositories.asked) {
            match asked.answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    if asked.says.is_none() && asked.since.elapsed() >= SOON {
                        asked.says = Some(self.toast_meanwhile(view, None, asked.what.goes_on()));
                    }
                    self.repositories.asked.push(asked);
                }
                Err(_) => self.repository_answered(view, &asked, Err("Could not confirm it. Look at the list before trying again.".into())),
                Ok(answer) => self.repository_answered(view, &asked, answer),
            }
        }
    }

    fn repository_answered(&mut self, view: View, asked: &Asked, answer: Result<String, String>) {
        if let Some(says) = asked.says {
            self.meanwhile_over(says);
        }
        let body = match answer {
            Ok(body) => body,
            Err(why) => {
                // The list of folders stays, for another one.
                if asked.chosen && let What::Add { root, .. } = &asked.what && let Some(folders) = self.starting.chooser() {
                    folders.failed(why);
                    self.repositories.wanted = Some((asked.route.clone(), root.clone()));
                    return view.request_frame();
                }
                return self.tell_failure(view, &why);
            }
        };
        if asked.chosen {
            self.starting.chosen();
        }
        let computer = asked.route.name().to_owned();
        if let What::Add { root, folder } | What::Remove { root, folder, .. } = &asked.what {
            if let Some(page) = &mut self.projects_page {
                page.holds(&computer, root, &body);
            }
            // One that was put in and then taken out has one way back.
            let same = |of: &str| of.trim_end_matches('/') == folder.trim_end_matches('/');
            self.withdraw_back(|back| matches!(back, Back::Repository(on, What::Add { folder, .. } | What::Remove { folder, .. }) if *on == computer && same(folder)));
        }
        let body = J::parse(&body).unwrap_or_else(J::obj);
        let Some(bar) = self.bar_of(&asked.route) else { return };
        bar.projects.refresh();
        view.request_frame();
        if asked.back {
            return;
        }
        let Some(bar) = self.bar_at(&asked.route) else { return };
        match &asked.what {
            What::Add { root, folder } => {
                let id = body.str("added").unwrap_or_default().to_owned();
                let one = body.arr("repositories").iter().find(|one| one.str("id") == Some(&id));
                let (name, at) = one.map_or((asked.what.named(), ""), |one| (one.str("name").unwrap_or_default(), one.str("at").unwrap_or_default()));
                let agents = bar.projects.own_folder(root).map(|ws| bar.agents_in_terminals(ws)).unwrap_or_default();
                let next = gives(&agents, at);
                self.tell_done(view, format!("{name} was added.{next}"), Back::Repository(computer, What::Remove { root: root.clone(), id, folder: folder.clone() }));
                if !next.is_empty() {
                    self.toast_says_next();
                }
            }
            What::Remove { root, folder, .. } => {
                let words = format!("{} was taken out. Nothing was deleted.", asked.what.named());
                self.tell_done(view, words, Back::Repository(computer, What::Add { root: root.clone(), folder: folder.clone() }));
            }
            What::Join { row, name, .. } => {
                let ws = bar.projects.find(row);
                let way = ws.zip(body.str("folder")).map(|(ws, folder)| way(&ws.folder, folder)).unwrap_or_default();
                let agents = ws.map(|ws| bar.agents_in_terminals(ws)).unwrap_or_default();
                let next = gives(&agents, &way);
                self.toast(view, None, format!("{} was added.{next}", body.str("name").unwrap_or(name)), None);
                if !next.is_empty() {
                    self.toast_says_next();
                }
                // What a person should look at goes by itself.
                if let Some(warning) = body.str("warning").filter(|words| !words.is_empty()) {
                    self.tell_failure(view, warning);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chat gives its agent the folder by itself; one in a Terminal has to
    /// be told, each in its own way.
    #[test]
    fn what_gives_an_agent_in_a_terminal_the_folder_is_said_with_it() {
        let says = |agents: &[Agent]| gives(agents, "../server");
        assert_eq!(says(&[]), "");
        assert_eq!(says(&[Agent::Claude]), " Start Claude Code again to give it the folder, or type /add-dir ../server.");
        assert_eq!(says(&[Agent::Antigravity]), " Start Antigravity again to give it the folder, or type /add-dir ../server.");
        assert_eq!(says(&[Agent::Codex]), " Send its next message from the chat, or start Codex again, to give it the folder.");
        assert_eq!(says(&[Agent::Pi]), " Start Pi again to give it the folder.");
        assert_eq!(says(&[Agent::Claude, Agent::Codex]), " Start its agents again to give them the folder.");
        // One that takes none is told of it, before what gives it to others.
        let [kimi, gemini] = ["kimi", "gemini"].map(|name| Agent::offered(name).unwrap());
        assert_eq!(says(&[gemini]), " Start Gemini CLI again to give it the folder.");
        assert_eq!(says(&[kimi]), " Tell Kimi where it is: ../server.");
        assert_eq!(says(&[Agent::OpenCode, kimi]), " Tell its agents where it is: ../server.");
        assert_eq!(says(&[Agent::Claude, kimi]), " Tell Kimi where it is: ../server. Start Claude Code again to give it the folder.");
        assert_eq!(says(&[Agent::Claude, Agent::OpenCode, Agent::Codex, kimi]), " Tell OpenCode and Kimi where it is: ../server. Start its other agents again to give them the folder.");
        // In the folder they work in they have it.
        assert_eq!([gives(&[Agent::Claude], "vendor/server"), gives(&[kimi, Agent::Pi], "server")], ["", ""]);
    }

    /// Another repository goes into a project of a computer that keeps several
    /// for one, and not into the home folder, nor into a temp project.
    #[test]
    fn a_project_takes_more_where_its_computer_keeps_several() {
        let mut bar = Bar::new(Default::default());
        (bar.projects.workspaces, bar.projects.several) = (crate::app::projects::told::rows("beside"), true);
        assert!(!takes_more(&bar, "/home/dev/web"), "before the list was read");
        bar.projects.ready = true;
        assert!(takes_more(&bar, "/home/dev/web") && !takes_more(&bar, "/home/dev/other"));
        bar.projects.several = false;
        assert!(!takes_more(&bar, "/home/dev/web"));
        bar.projects.several = true;
        bar.projects.workspaces.iter_mut().for_each(|ws| ws.temp = true);
        assert!(!takes_more(&bar, "/home/dev/web"));
    }

    #[test]
    fn what_goes_on_is_said_by_the_repositorys_name() {
        let add = What::Add { root: "/w/web".into(), folder: "/w/server/".into() };
        let join = What::Join { row: "7f".into(), id: "9c".into(), name: "acme/server".into() };
        assert_eq!((add.goes_on().as_str(), join.goes_on().as_str()), ("Adding server…", "Adding acme/server…"));
        assert_eq!(join.words(), ["join", "7f", "9c"]);
    }
}
