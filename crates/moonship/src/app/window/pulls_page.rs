//! The page of pull requests in the window: the projects of the connected
//! computers it reads, the Sidebar's count, and the page of one it opens,
//! with its computer in front.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::new_tab::start_word;
use crate::app::projects::Workspace;
use crate::app::pulls_page::{Begin, Outcome, Place, Project, PullsPage, Reads, Row};
use std::sync::mpsc::{Receiver, TryRecvError};

/// How often the lists of all computers are gone through for theirs, while
/// no page shows them.
const LOOK: Duration = Duration::from_millis(500);

/// A workspace being started on a pull request's branch.
pub(super) struct Begun {
    /// Its Terminal, or why there is none.
    made: Receiver<Result<u32, String>>,
    /// The computer it is made on.
    route: Connection,
    begin: Begin,
    /// What it says once it is there, where a used-up account's fallback
    /// starts in it.
    fall: Option<String>,
}

impl Begun {
    /// Whether its project goes to another window.
    pub(super) fn goes(&self, route: &Connection, goes: &sidebar::Goes) -> bool {
        self.route.same(route) && goes.project(&self.begin.row.place.root)
    }
}

/// The repositories on GitHub of a computer: one each, with the workspace of
/// its own folder whose page of a pull request opens. Of a project with
/// several each goes by its own name. None from a computer that has not told
/// its projects, or tells no pull requests.
fn projects_of(computer: &str, bar: &Bar) -> Option<Vec<Project>> {
    if !bar.projects.ready || !bar.projects.pulls {
        return None;
    }
    // The row of a project's own folder comes first, and the project that
    // is the repository itself before another that has it too.
    let rank = |ws: &Workspace, id: &str| match ws.own && ws.folder == ws.root {
        true if ws.id == id || !ws.several() => 0,
        true => 1,
        false => 2,
    };
    let mut projects: Vec<(u8, Project)> = Vec::new();
    for ws in bar.projects.saved().filter(|ws| ws.has_git() && !crate::app::projects::Projects::stands_in(&ws.id)) {
        for (id, root, _) in ws.branches() {
            let (rank, name) = (rank(ws, id), ws.name_of(id).unwrap_or(&ws.project));
            let project = || Project { place: Place { computer: computer.to_owned(), root: root.to_owned() }, name: name.to_owned(), workspace: id.to_owned() };
            match projects.iter_mut().find(|(_, had)| had.place.root == root) {
                Some(had) if rank < 2 && rank <= had.0 => *had = (rank, project()),
                Some(_) => {}
                None => projects.push((rank, project())),
            }
        }
    }
    Some(projects.into_iter().map(|(_, project)| project).collect())
}

/// The workspaces on branches: (the repository's folder in the project,
/// branch, name).
fn on_branches(computer: &str, bar: &Bar) -> Vec<(Place, String, String)> {
    let place = |root: &str| Place { computer: computer.to_owned(), root: root.to_owned() };
    let of = |ws: &Workspace| ws.branches().filter(|(.., branch)| !branch.is_empty()).map(|(_, root, branch)| (place(root), branch.to_owned(), ws.name.clone())).collect::<Vec<_>>();
    bar.projects.workspaces.iter().flat_map(of).collect()
}

impl Viewer {
    /// The list of each connected computer, the one in front first.
    pub(super) fn pull_bars(&self) -> impl Iterator<Item = (&Connection, &Bar, bool)> {
        let front = self.bar.as_ref().map(|bar| (&self.connection, bar, !self.connection.stale()));
        front.into_iter().chain(self.fleet.every_bar().map(|(_, route, bar, answers)| (route, bar, answers)))
    }

    /// The connected computers whose pull requests the list reads.
    fn pulls_read(&self) -> Vec<Reads> {
        let of = |(route, bar, answers): (&Connection, &Bar, bool)| {
            let projects = projects_of(route.name(), bar)?;
            Some(Reads { route: route.clone(), answers, projects, workspaces: on_branches(route.name(), bar) })
        };
        self.pull_bars().filter_map(of).collect()
    }

    /// Whether a computer has its projects still to tell.
    fn pulls_untold(&self) -> bool {
        self.pull_bars().any(|(_, bar, _)| bar.projects.untold())
    }

    /// Reads the list now and then, and takes what came.
    pub(super) fn tend_pulls(&mut self, view: View) {
        if self.pulls.wake() {
            view.request_frame();
        }
        self.tend_pull_begun(view);
        let open = self.pulls_page.is_some();
        if open || self.pulls.looked.is_none_or(|at| at.elapsed() >= LOOK) {
            self.pulls.looked = Some(Instant::now());
            self.look_at_pulls(view, open);
        }
        // The Sidebar's row says what it read: "1 needs you" in the waiting
        // colour, else how many are open; nothing while nothing is known.
        let words = self.pull_requests_count().unwrap_or_default();
        let waits = words.contains("need");
        if let Some(bar) = &mut self.bar
            && bar.named.tell(crate::app::sidebar::named::Page::PullRequests, words, waits)
        {
            view.request_frame();
        }
    }

    /// The list learns what the computers have by now, and is read where it
    /// is due.
    fn look_at_pulls(&mut self, view: View, open: bool) {
        let told = self.pulls_read();
        if !told.is_empty() {
            let free = self.keeps_up(view) && self.pulls_row_stands();
            self.pulls.tend(&view.waker(), told, free, open);
            // The page waited for them.
            if self.pulls_page.as_mut().is_some_and(|page| std::mem::take(&mut page.waits)) {
                if PullsPage::stale(&self.pulls) {
                    self.pulls.ask(&view.waker());
                }
                view.request_frame();
            }
        } else if self.pulls_page.as_ref().is_some_and(|page| page.waits)
            && !self.pulls_untold()
            && let Some(bar) = &self.bar
        {
            // They could not be told, or it is of before.
            let why = bar.projects.no_pulls();
            self.close_pulls_page(view);
            self.opening_failed(view, &why);
        }
    }

    /// Whether the Sidebar has its row of pull requests: GitHub is asked for
    /// the list only for a row that stands, or for the page.
    fn pulls_row_stands(&self) -> bool {
        self.bar.as_ref().is_none_or(|bar| bar.named.stands(crate::app::sidebar::named::Page::PullRequests))
    }

    /// What the Sidebar's row of pull requests says of them: "2 need you",
    /// else how many are open, nothing while nothing is known.
    pub(super) fn pull_requests_count(&self) -> Option<String> {
        self.pulls.count()
    }

    /// Opens the page of pull requests; asked again, it goes.
    pub(super) fn open_pulls_page(&mut self, view: View) {
        view.request_frame();
        if self.pulls_page.is_some() {
            return self.close_pulls_page(view);
        }
        let told = self.pulls_read();
        // The projects are still to be told: the page opens and says so,
        // and reads the list once they are (`tend_pulls`).
        let waits = told.is_empty() && self.pulls_untold();
        if told.is_empty() && !waits {
            let why = self.bar.as_ref().map(|bar| bar.projects.no_pulls()).unwrap_or_default();
            return self.opening_failed(view, &why);
        }
        self.agent_picker = None;
        self.agents_card = None;
        self.tasks_page = None;
        self.plugin_screen = super::plugin_screen::ScreenCard::default();
        self.finding = None;
        self.screen = None;
        if !waits {
            let stale = PullsPage::stale(&self.pulls);
            self.pulls.tend(&view.waker(), told, false, !stale);
            if stale {
                self.pulls.ask(&view.waker());
            }
        }
        let mut page = PullsPage::new();
        page.waits = waits;
        self.pulls_page = Some(page);
        self.pressed = None;
        self.forget_pointer(view);
    }

    pub(super) fn close_pulls_page(&mut self, view: View) {
        self.pulls_page = None;
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    /// The page of one, with its Review card where `review`: of the
    /// workspace on its branch where there is one, else of its project's own
    /// folder, with their computer in front.
    pub(super) fn open_pull_of(&mut self, view: View, row: Row, review: bool) {
        if row.place.computer != self.connection.name() {
            return self.go_to_computer(view, row.place.computer.clone(), computers::Then::Pull(Box::new(row), review));
        }
        let Some(bar) = &self.bar else { return };
        let on_branch = bar.projects.saved().filter(|_| !row.fork).flat_map(Workspace::branches).find(|(_, root, branch)| *root == row.place.root && *branch == row.branch).map(|(id, ..)| id.to_owned());
        let id = on_branch.or_else(|| self.pulls.workspace_of(&row.place));
        let Some(id) = id else { return };
        // The list leaves the middle: the pull request opens as a tab of
        // its workspace (0.31). In another window the two stand beside each
        // other.
        if self.window_of(self.connection.name(), &id).is_none() {
            self.close_middle(view);
        }
        self.open_pull_page_of(view, id, row.number, row.url);
        if review && let Some(page) = &mut self.pull_page {
            page.open_review();
        }
    }

    pub(super) fn pulls_input(&mut self, view: View, event: &Event) -> bool {
        // A press beside the page, on the sidebar or the bar, is theirs.
        let (mine, room) = (self.for_middle(event), self.middle_room());
        let Some(page) = &mut self.pulls_page else { return false };
        match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    page.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::Find) => {
                    page.find(&self.pulls, room, self.glyphs.scale);
                    view.request_frame();
                    return true;
                }
                // The page is no place gone to: Back leads from it to where
                // the person was.
                Some(Command::CloseTerminal | Command::NavigateBack) => {
                    self.close_pulls_page(view);
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::PullRequests | Command::ToggleSidebar) | None => return false,
                Some(_) => {
                    self.close_pulls_page(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        // A tip of the page goes when the pointer leaves it.
        if page.tipped && (matches!(event, Event::Mouse(_)) && !mine || matches!(event, Event::Left)) {
            page.tipped = false;
            view.tool_tip(None);
        }
        if !mine {
            return false;
        }
        let outcome = page.input(view, &mut self.pulls, event, room, self.glyphs.scale);
        // The tip of what is under the pointer: ×, a saved view, the keys.
        if let Event::Mouse(mouse) = event
            && mouse.kind == MouseKind::Moved
            && let Some(page) = &mut self.pulls_page
        {
            let tip = page.tip(&self.pulls, room, self.glyphs.scale, mouse.x, mouse.y);
            if tip.is_some() || page.tipped {
                view.tool_tip(tip.as_deref());
            }
            page.tipped = tip.is_some();
        }
        self.copy_told(view, event);
        self.pulls_outcome(view, outcome);
        true
    }

    /// Does what the page asked, of a press, a key or a choice in a menu.
    fn pulls_outcome(&mut self, view: View, outcome: Outcome) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_pulls_page(view),
            Outcome::Open(row, review) => self.open_pull_of(view, *row, review),
            Outcome::Start(row) => {
                let (accounts, usual) = self.start_accounts(&row.place);
                if let Some(page) = &mut self.pulls_page {
                    page.open_start(*row, accounts, usual);
                }
            }
            Outcome::Begin(begin) => self.begin_pull_workspace(view, *begin),
            Outcome::Url(url) => self.open_link(view, None, &url),
            Outcome::Copy(words) => self.copy_and_say(view, &words),
            Outcome::Menu(under, items) => {
                let mut menu = Menu::new();
                for item in items {
                    match item {
                        Some((title, _, word)) if word.is_empty() => menu.heading(title),
                        Some((title, ticked, word)) => {
                            let deletes = word.starts_with("view-delete:");
                            menu.choose(title, ticked, Offer::Pull(format!("list:{word}")));
                            if deletes {
                                menu.danger();
                            }
                        }
                        None => menu.rule(),
                    }
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::SignIn(place) if place.computer != self.connection.name() => self.go_to_computer(view, place.computer, computers::Then::SignIn(place.root)),
            Outcome::SignIn(place) => self.sign_in_to_github(view, &place.root),
            Outcome::Changes => {
                self.close_pulls_page(view);
                self.show_panel(view, sidebar::Panel::Changes);
            }
        }
    }

    /// What a menu of the page of pull requests picked.
    pub(super) fn pulls_pick(&mut self, view: View, word: &str) {
        let Some(page) = &mut self.pulls_page else { return };
        let outcome = page.pick(&view.waker(), &mut self.pulls, word);
        view.request_frame();
        self.pulls_outcome(view, outcome);
    }

    /// `gh auth login` in a Terminal of the project's folder, for the
    /// person to sign in with GitHub's own program.
    pub(super) fn sign_in_to_github(&mut self, view: View, root: &str) {
        let (mut argv, _, env) = self.connection.shell(&self.settings);
        argv.extend(["-c".to_owned(), "gh auth login --hostname github.com; exec \"${SHELL:-/bin/sh}\" -l".to_owned()]);
        self.close_pulls_page(view);
        self.start_terminal(view, Request::Open { argv, cwd: root.to_owned(), env }, None);
    }

    /// The accounts a start on a pull request's branch is offered in the
    /// project at `place`, each by the word that starts it and its title:
    /// those pickers show. And the word of the one new work opens on there,
    /// empty for a Terminal only. A computer that tells no profiles offers
    /// its agents.
    fn start_accounts(&self, place: &Place) -> (Vec<(String, String)>, String) {
        let Some(projects) = self.list_named(&place.computer).map(|bar| &bar.projects) else { return Default::default() };
        let root = &place.root;
        let Some(profiles) = &projects.profiles else {
            let title = |name: &str| crate::agents::Agent::offered(name).map_or(name, |agent| agent.title()).to_owned();
            return (projects.agents.iter().map(|name| (name.clone(), title(name))).collect(), projects.agents.first().cloned().unwrap_or_default());
        };
        let shown = || profiles.iter().filter(|profile| !profile.hidden && projects.agents.iter().any(|name| name == profile.agent.name()));
        let project = projects.saved().find(|ws| ws.root == *root).or_else(|| projects.saved().find(|ws| ws.branches().any(|(_, of, _)| of == root)));
        let usual = projects.opens_on(project);
        let chosen = shown().find(|profile| usual.as_ref().is_some_and(|id| *id == profile.id)).map(|profile| start_word(profile, false));
        (shown().map(|profile| (start_word(profile, false), profile.title.clone())).collect(), chosen.unwrap_or_default())
    }

    /// Makes the workspace the sheet asked for, off the window's thread:
    /// its project's branches read anew from GitHub, the pull request's
    /// branch found among them, a workspace of its own from it with its
    /// agent; then the pull request goes into the agent's field where the
    /// sheet says so.
    fn begin_pull_workspace(&mut self, view: View, mut begin: Begin) {
        let place = &begin.row.place;
        let (Some(connection), Some(id)) = (self.route_of(&place.computer), self.pulls.workspace_of(place)) else {
            if let Some(page) = &mut self.pulls_page {
                page.start_failed(&begin.row, "This project is not there any more.");
            }
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let waker = view.waker();
        let route = connection.clone();
        let chosen = self.listed_profiles(&route).into_iter().find(|profile| start_word(profile, false) == begin.agent);
        let fall = chosen.and_then(|profile| self.falls(&route, &profile.id)).map(|(to, words)| {
            begin.agent = start_word(&to, false);
            words
        });
        let branch = begin.row.branch.clone();
        let (name, agent) = (begin.name.clone(), begin.agent.clone());
        // The pull request as the agent's first message, where asked.
        let row = &begin.row;
        let task = (begin.tell && !agent.is_empty()).then(|| format!("Look at pull request #{} of {}, \"{}\": {} into {}. {}", row.number, row.project, row.title, row.branch, row.base, row.url));
        let row = self.list_named(&place.computer).and_then(|bar| bar.projects.row_of(&id)).filter(|ws| ws.by_repository()).map(|ws| ws.id.clone());
        let _ = std::thread::Builder::new().name("pull-start".into()).spawn(move || {
            let made = (|| -> Result<u32, String> {
                // The remote's branches as they are now: the pull
                // request's among them.
                let _ = crate::app::projects::request(&connection, &["fetch", &id]);
                let bases = crate::app::projects::request(&connection, &["bases", &id])?;
                let bases = crate::chat::js::J::parse(&bases).ok_or("The computer's answer could not be read.")?;
                let key = bases
                    .arr("bases")
                    .iter()
                    .find(|b| crate::app::new_workspace::is_pull_base(b.str("name").unwrap_or_default(), b.str("detail").unwrap_or_default(), &branch))
                    .and_then(|b| b.str("key"))
                    .ok_or_else(|| format!("{branch} is not among the project's branches on GitHub. Refresh, and try again."))?
                    .to_owned();
                // Of several repositories this one starts there, and the
                // others as in any new work of the project.
                let with = match &row {
                    None => None,
                    Some(row) => crate::app::new_workspace::named_beside(&crate::app::projects::request(&connection, &["bases", row])?, &id),
                };
                let mut args = match &row {
                    None => vec!["create", id.as_str(), name.as_str(), "--latest", key.as_str()],
                    Some(row) => vec!["create", row.as_str(), name.as_str(), "--from", id.as_str(), key.as_str()],
                };
                if let Some(with) = &with {
                    args.extend(["--repositories", with.as_str()]);
                }
                if !agent.is_empty() {
                    args.extend(["--agent", agent.as_str()]);
                }
                if let Some(task) = &task {
                    args.extend(["--task", task.as_str()]);
                }
                let told = crate::app::projects::request(&connection, &args)?;
                let told = crate::chat::js::J::parse(&told).ok_or("The computer's answer could not be read.")?;
                told.num("terminal").filter(|n| *n >= 1. && *n < 4e9).map(|n| n as u32).ok_or_else(|| "The workspace was made, but its Terminal did not open. Open it from the list.".into())
            })();
            if tx.send(made).is_ok() {
                waker.wake();
            }
        });
        self.pulls_begun.push(Begun { made: rx, route, begin, fall });
    }

    /// What came of the workspaces started on pull requests' branches. The
    /// Terminal of one comes in front, as soon as its computer lists it,
    /// where its sheet is still open: else the person went on, perhaps to
    /// another computer, and finds it in the Sidebar. Why one was not made
    /// is said wherever they are.
    pub(super) fn tend_pull_begun(&mut self, view: View) {
        let mut ended = Vec::new();
        self.pulls_begun.retain_mut(|Begun { made, route, begin, fall }| {
            let made = match made.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => Err("It stopped before it was answered.".into()),
                Ok(made) => made,
            };
            ended.push((made, route.clone(), begin.row.clone(), begin.name.clone(), fall.take()));
            false
        });
        for (made, route, row, name, fall) in ended {
            if let (Ok(terminal), Some(words)) = (&made, fall) {
                self.say_fall(&route, *terminal, words);
            }
            let page = self.pulls_page.as_mut();
            match made {
                Ok(terminal) => {
                    if page.is_some_and(|page| page.starts(&row)) {
                        self.close_pulls_page(view);
                        let label = format!("{} · {name}", row.project);
                        match self.connection.same(&route) {
                            true => self.go_to_opened(view, label, terminal),
                            false => self.go_to_computer(view, row.place.computer, computers::Then::Opened { label, id: terminal }),
                        }
                    }
                }
                Err(why) => {
                    if !page.is_some_and(|page| page.start_failed(&row, &why)) {
                        self.tell_failure(view, &format!("#{} of {}: {why}", row.number, row.project));
                    }
                }
            }
            view.request_frame();
        }
    }

    pub(super) fn draw_pulls_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.pulls_page {
            if let Some(at) = page.draw(&self.pulls, self.middle_room(), self.glyphs.scale, &self.theme, over) {
                view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
            }
            if PullsPage::turns(&self.pulls) {
                self.wake_for_signs(view, std::time::Duration::from_millis(400));
            }
        }
    }

    pub(super) fn describe_pulls_page(&self) -> String {
        self.pulls_page.as_ref().map(|page| page.describe(&self.pulls, self.middle_room(), self.glyphs.scale)).unwrap_or_default()
    }
}
