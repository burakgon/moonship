//! The Projects page in the window: the computers it shows, where what is
//! chosen on it goes, and the cleanup a project's rule lets go by itself.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::projects::Workspace;
use crate::app::projects_page::{Its, Listed, Outcome, Pick, ProjectsPage, Section, title_of};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// When the window next asks each computer to delete what its projects'
/// rules let go by themselves: a while after it starts, then every hour.
static NEXT_CLEANUP: Mutex<Option<Instant>> = Mutex::new(None);
const FIRST_CLEANUP: Duration = Duration::from_secs(120);
const EVERY_CLEANUP: Duration = Duration::from_secs(3600);

impl Viewer {
    /// Opens the page on `pick`, on the computer named, or the one in
    /// front: a tab for each computer that answers, the one in front
    /// first. Open, it goes there.
    pub(super) fn open_projects(&mut self, view: View, pick: Pick, computer: Option<String>) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_projects(view, pick, computer));
        }
        view.request_frame();
        // Since 0.30 a section of Settings.
        if self.settings_page().is_none_or(|(section, _)| section != crate::app::settings_screen::Section::Projects) {
            self.settings_section(view, "projects");
        }
        let waker = view.waker();
        let paste = matches!(pick, Pick::Add).then(|| pasted_address(view)).flatten();
        if let Some(page) = &mut self.projects_page {
            if let Some(at) = computer.as_ref().and_then(|name| page.sections.iter().position(|section| section.computer == *name)) {
                page.go_to_tab(at, &waker);
            }
            if paste.is_some() {
                page.adding.paste = paste;
            }
            page.choose(pick, &waker);
            return;
        }
        let mut sections = vec![section(&self.connection, self.bar.as_ref(), true)];
        let routes = self.fleet.routes();
        let mut others: Vec<Section> = Vec::new();
        for (name, bar) in self.fleet.ready_bars() {
            if name == self.connection.name() {
                continue;
            }
            if let Some(route) = routes.iter().find(|route| route.name() == name) {
                others.push(section(route, Some(bar), false));
            }
        }
        others.sort_by_key(|section| section.computer != "local");
        sections.extend(others);
        self.agent_picker = None;
        self.finding = None;
        let mut page = ProjectsPage::new(sections, Pick::All);
        if let Some(at) = computer.as_ref().and_then(|name| page.sections.iter().position(|section| section.computer == *name)) {
            page.tab = at;
        }
        page.adding.paste = paste;
        page.choose(pick, &waker);
        self.projects_page = Some(page);
        self.pressed = None;
        self.forget_pointer(view);
        self.tend_settings_pages(view);
    }

    /// A menu of the Projects page under `under`: its words, and a rule
    /// where a word is empty.
    fn project_menu(&mut self, view: View, under: Rect, items: Vec<(String, &'static str)>) {
        let mut menu = Menu::new();
        let shown = self.shown_project();
        for (title, word) in items {
            if word.is_empty() {
                menu.rule();
            } else if let ("add-repository", Some((computer, root))) = (word, &shown) {
                // As the project's own menu in the list has it.
                self.add_repository_item(&mut menu, computer, root);
            } else {
                menu.choose(title, false, Offer::ProjectMore(word));
            }
        }
        self.offer_at(view, menu, Some(under));
    }

    /// The project whose page shows, by its computer and its folder.
    pub(super) fn shown_project(&self) -> Option<(String, String)> {
        let page = self.projects_page.as_ref()?;
        Some((page.section()?.computer.clone(), page.root()?.to_owned()))
    }

    /// Opens a project's page at the tab that `key` names, as a link to it
    /// asks.
    pub(super) fn open_project_tab(&mut self, view: View, root: String, computer: String, key: &'static str) {
        if !self.main() {
            return self.have_main(view, true, move |main, view| main.open_project_tab(view, root, computer, key));
        }
        self.open_projects(view, Pick::Project(root), Some(computer));
        self.show_project_tab(view, key);
    }

    /// The tab of the page that shows, or of the project chosen on it next.
    pub(super) fn show_project_tab(&mut self, view: View, key: &str) {
        if let Some(page) = &mut self.projects_page {
            page.show_named(key, &view.waker());
        }
    }

    /// Remove from Moonship…, asked over the page.
    pub(super) fn remove_shown_project(&mut self, view: View, tab: usize, root: &str) {
        let connection = self.projects_page.as_ref().and_then(|page| page.sections.get(tab)).map(|section| section.connection.clone());
        if let Some(connection) = connection {
            self.remove_project(view, &connection, root);
        }
    }

    /// Deletes what is ticked on the list of what can go. What was written
    /// in the chats there and not sent goes into their project's drafts
    /// first; where it cannot, all of them stay.
    fn delete_ticked(&mut self, view: View) {
        let Some((route, ids)) = self.projects_page.as_ref().and_then(ProjectsPage::ticked) else { return };
        let written = self.bar_at(&route).map(|bar| {
            let closing: Vec<u32> = ids.iter().filter_map(|id| bar.projects.find(id)).flat_map(|ws| ws.terminals.iter().copied()).collect();
            self.talks.written(&route, bar, &closing, |id| bar.drafts_go_to(id, &closing))
        });
        let mut written = written.unwrap_or_default();
        let put = crate::app::talk::put_aside(&mut written);
        let Some(page) = &mut self.projects_page else { return };
        match put {
            Ok(()) => page.delete_ticked(!written.is_empty(), &view.waker()),
            Err(why) => page.cannot_delete(&why),
        }
    }

    /// Opens the page on the project of a workspace of the list.
    pub(super) fn open_project_of(&mut self, view: View, workspace: &str) {
        let root = self.bar.as_ref().and_then(|bar| bar.projects.find(workspace)).map(|ws| ws.root.clone());
        match root {
            Some(root) => self.open_projects(view, Pick::Project(root), None),
            None => self.open_projects(view, Pick::All, None),
        }
    }

    /// The cleanup of the project of a workspace of the list.
    pub(super) fn clean_up_project_of(&mut self, view: View, workspace: &str) {
        let root = self.bar.as_ref().and_then(|bar| bar.projects.find(workspace)).map(|ws| ws.root.clone());
        self.open_projects(view, Pick::Cleanup(root), None);
    }

    pub(super) fn close_projects_page(&mut self, view: View) {
        // In Settings it goes with Settings.
        if self.projects_page.as_ref().is_some_and(|page| page.inside.is_some()) {
            self.close_settings(view, false);
        }
        self.projects_page = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    pub(super) fn projects_input(&mut self, view: View, event: &Event) -> bool {
        self.projects_event(view, event, false)
    }

    /// An event for the page: in Settings, Settings gives it what is
    /// pressed in its place and the keys (`given`).
    pub(super) fn projects_event(&mut self, view: View, event: &Event, given: bool) -> bool {
        if matches!(event, Event::Frame) {
            self.tend_projects(view);
            return false;
        }
        let Some(page) = &mut self.projects_page else { return false };
        let inside = page.inside.is_some();
        if inside && !given && matches!(event, Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left | Event::Command(_)) {
            return false;
        }
        match event {
            Event::Wake => {
                if page.poll(&view.waker()) {
                    view.request_frame();
                }
                // What was refused of something the page shows no more.
                for why in page.unsaid() {
                    self.toast_failed(view, why);
                }
                return false;
            }
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::SelectAll) => {
                    page.select_all();
                    view.request_frame();
                    return true;
                }
                Some(Command::CloseTerminal) => {
                    self.close_projects_page(view);
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::AddProject | Command::AddRepository | Command::Projects | Command::CleanUpWorkspaces) | None => return false,
                Some(_) if inside => return false,
                Some(_) => {
                    self.close_projects_page(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            // Import .env…'s file, chosen.
            Event::Files(paths) if page.importing => {
                page.importing = false;
                if let Some(path) = paths.first() {
                    page.import_env_file(path.clone(), &view.waker());
                }
                view.request_frame();
                return true;
            }
            _ => return false,
        }
        let outcome = page.input(view, event, self.size, self.glyphs.scale);
        self.copy_told(view, event);
        let Some(page) = &mut self.projects_page else { return true };
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_projects_page(view),
            Outcome::Start(under, folder) => {
                let Some(section) = page.sections.get(page.tab) else { return true };
                let told = section.told.get(&folder).map(|told| told.start.clone()).unwrap_or_default();
                let (default, branches) = match section.about.get(&folder) {
                    Some(Ok(about)) => (about.default.clone(), about.branches.clone()),
                    _ => (String::new(), Vec::new()),
                };
                let mut menu = Menu::new();
                let first = if default.is_empty() { "Its default branch".to_owned() } else { format!("{default} (its default)") };
                menu.choose(first, told.is_empty(), Offer::ProjectStart(page.tab, folder.clone(), String::new()));
                menu.rule();
                for branch in branches.into_iter().filter(|branch| *branch != default).take(40) {
                    let holds = branch == told;
                    menu.choose(branch.clone(), holds, Offer::ProjectStart(page.tab, folder.clone(), branch));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::AddRepository(root, folder) => {
                let computer = self.shown_project().map(|(computer, _)| computer).unwrap_or_default();
                self.add_repository(view, &computer, &root, Some(folder));
            }
            Outcome::OfferRepositories(root, under) => {
                let computer = self.shown_project().map(|(computer, _)| computer).unwrap_or_default();
                self.offer_repositories(view, &computer, &root, under);
            }
            Outcome::TakeOut(root, Its { id, folder, .. }) => {
                let computer = self.shown_project().map(|(computer, _)| computer).unwrap_or_default();
                self.remove_repository(view, &computer, root, id, folder);
            }
            // What new work starts with or where it goes, for all projects
            // or this one: the same choices Settings had in New Work. A
            // project's are of its computer, and kept there.
            Outcome::Default(under, key, root) => {
                let part = if key == "agent" { crate::app::settings_screen::Part::NewAgent } else { crate::app::settings_screen::Part::NewPlace };
                let mut menu = Menu::new();
                let work = match (&root, page.section()) {
                    (Some(root), Some(section)) => crate::app::settings_screen::Work { scope: Some(root.clone()), ..crate::app::projects_page::work_of(section) },
                    _ => crate::app::settings_screen::work(),
                };
                for (title, holds, name, value) in work.menu(part, &self.settings) {
                    let offer = match &root {
                        Some(root) => Offer::ProjectDefault(page.tab, root.clone(), key, value),
                        None => Offer::Setting(name, value),
                    };
                    menu.choose(title, holds, offer);
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::ResetDefault(key, root) => {
                let tab = page.tab;
                self.project_default(view, tab, &root, key, "none");
            }
            Outcome::Reveal(folder) => self.reveal(&folder),
            Outcome::SignIn => self.github_sign_in(view),
            Outcome::More(under) => {
                let items = page.more_menu();
                self.project_menu(view, under, items);
                self.menu_to_end(under);
            }
            Outcome::Folded(under, items) => {
                // The head's "…" is at its end; the tabs' is after them.
                let at_end = items.iter().any(|(_, word)| *word == "add");
                self.project_menu(view, under, items);
                if at_end {
                    self.menu_to_end(under);
                }
            }
            Outcome::Remove(tab, root) => self.remove_shown_project(view, tab, &root),
            Outcome::DeleteTicked => self.delete_ticked(view),
            Outcome::Actions(root, project, id) => self.edit_actions_of(view, root, project, id),
            Outcome::ImportEnv => {
                if let Some(page) = &mut self.projects_page {
                    page.importing = true;
                }
                if self.control {
                    // The seam gives the file as the panel would: `agents-program PATH`.
                } else if let Err(reason) = view.choose_files("Choose a .env file to import", "Import") {
                    if let Some(page) = &mut self.projects_page {
                        page.importing = false;
                    }
                    self.tell_failure(view, &format!("Cannot ask for a file: {reason}"));
                }
            }
            Outcome::OpenFolder => {
                let computer = page.sections.get(page.tab).map(|section| section.computer.clone()).unwrap_or_default();
                self.close_projects_page(view);
                if computer == self.connection.name() {
                    self.want_folder(view);
                } else {
                    self.list_action(view, crate::app::sidebar::Action::Folder(computer));
                }
            }
        }
        true
    }

    /// The branch new work starts from in the repository in `folder`, as its
    /// menu chose it.
    pub(super) fn project_start(&mut self, view: View, section: usize, folder: &str, branch: String) {
        if let Some(page) = &mut self.projects_page {
            page.set_start(section, folder, branch, &view.waker());
            view.request_frame();
        }
    }

    /// What new work of the project at `root` starts with, or where it
    /// goes, as chosen on its page: its own computer keeps it.
    pub(super) fn project_default(&mut self, view: View, section: usize, root: &str, key: &str, value: &str) {
        let Some(connection) = self.projects_page.as_ref().and_then(|page| page.sections.get(section)).map(|section| section.connection.clone()) else { return };
        if key == "agent" {
            self.set_always(view, &connection, root, Some(value).filter(|id| *id != "none"));
        } else {
            self.set_always_place(view, &connection, root, value);
        }
    }

    /// Tells the page each computer's projects as its list has them now,
    /// and asks each computer, now and then, to delete what its projects'
    /// rules let go by themselves.
    fn tend_projects(&mut self, view: View) {
        // A project pinned or archived: every list is read again (0.31).
        if self.projects_page.as_mut().is_some_and(|page| page.take_relist()) {
            if let Some(bar) = &mut self.bar {
                bar.projects.refresh();
            }
            for route in self.fleet.routes() {
                if let Some(bar) = self.fleet.bar_mut(&route) {
                    bar.projects.refresh();
                }
            }
        }
        if let Some(page) = &mut self.projects_page {
            let here = self.connection.name().to_owned();
            let waker = view.waker();
            if let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready) {
                page.listed(&here, listed(bar), bar.projects.several, works(bar), &waker);
                page.starts(&here, starts(bar));
            }
            for (name, bar) in self.fleet.ready_bars() {
                if name != here && bar.projects.ready {
                    page.listed(name, listed(bar), bar.projects.several, works(bar), &waker);
                    page.starts(name, starts(bar));
                }
            }
        }
        if let Some(id) = self.projects_page.as_ref().and_then(|page| page.asks_to_take_out()).map(str::to_owned)
            && let Some((computer, _)) = self.shown_project()
        {
            let there = self.unsaved_there(view, &computer, &id);
            if let Some(page) = &mut self.projects_page {
                page.tell_unsaved(there);
            }
        }
        // The menu of Add Repository…, asked for from elsewhere, opens under
        // its button.
        let offer = self.projects_page.as_mut().and_then(|page| page.take_offer(self.size, self.glyphs.scale));
        if let Some((root, under)) = offer
            && let Some((computer, _)) = self.shown_project()
        {
            self.offer_repositories(view, &computer, &root, under);
        }
        if !self.main() {
            return;
        }
        let now = Instant::now();
        let Ok(mut next) = NEXT_CLEANUP.lock() else { return };
        match *next {
            None => *next = Some(now + FIRST_CLEANUP),
            Some(at) if at <= now => {
                *next = Some(now + EVERY_CLEANUP);
                let mut routes = vec![self.connection.clone()];
                routes.extend(self.fleet.routes().into_iter().filter(|route| route.name() != self.connection.name()));
                let waker = view.waker();
                let _ = std::thread::Builder::new().name("projects-cleanup-auto".into()).spawn(move || {
                    let mut any = false;
                    for route in routes {
                        // A computer of before 0.29 does not know it, and
                        // one whose rules let nothing go answers at once.
                        if let Ok(said) = crate::app::projects::request(&route, &["cleanup-auto"]) {
                            any |= !said.contains(r#""deleted":[]"#);
                        }
                    }
                    if any {
                        waker.wake();
                    }
                });
            }
            Some(_) => {}
        }
    }

    pub(super) fn draw_projects_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.projects_page {
            let at = page.draw(self.size, self.glyphs.scale, &self.theme, over);
            view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
        }
    }

    pub(super) fn describe_projects_page(&self) -> String {
        self.projects_page.as_ref().map(|page| page.describe(self.size, self.glyphs.scale)).unwrap_or_default()
    }
}

/// The tab of the computer of `connection`, whose list is `bar`.
fn section(connection: &Connection, bar: Option<&Bar>, here: bool) -> Section {
    let mut section = Section::new(connection.name().to_owned(), title_of(connection), connection.clone(), here);
    if let Some(bar) = bar.filter(|bar| bar.projects.ready) {
        section.projects = listed(bar);
        (section.several, section.works) = (bar.projects.several, works(bar));
        section.unread = false;
    }
    section
}

/// The workspaces of a computer that have more than one repository, by id.
fn works(bar: &Bar) -> HashSet<String> {
    bar.projects.saved().filter(|ws| ws.several()).map(|ws| ws.id.clone()).collect()
}

/// The repositories of a project as its own folder has them.
fn repositories(bar: &Bar, ws: &Workspace) -> Vec<Its> {
    let own = bar.projects.own_folder(&ws.root).unwrap_or(ws);
    own.repositories.iter().map(|one| Its { id: one.id.clone(), name: one.name.clone(), folder: one.source.clone(), missing: one.missing }).collect()
}

/// A computer's projects, as its list has them: each project once, by its
/// own folder, the computer's home left out.
fn listed(bar: &Bar) -> Vec<Listed> {
    bar.projects
        .mains()
        .filter(|ws| bar.called(&ws.root, &ws.project) != "Home")
        .map(|ws| {
            let (letters, hue) = bar.tile(&ws.root, &ws.project);
            let last = bar.projects.last_start.as_ref().filter(|last| last.carries);
            let always = last.and_then(|last| last.always(&ws.root)).map(str::to_owned);
            let goes = last.and_then(|last| last.always_in_folder(&ws.root));
            let workspaces = bar.projects.saved().filter(|other| other.root == ws.root).count();
            Listed { root: ws.root.clone(), name: ws.project.clone(), workspace: ws.id.clone(), letters, hue, missing: bar.projects.missing.contains(&ws.root), git: ws.git, repositories: repositories(bar, ws), always, goes, workspaces, pinned: bar.projects.pinned(&ws.root), archived: bar.projects.archived(&ws.root) }
        })
        .collect()
}

/// The profiles a computer starts, as the picker names them, where it
/// keeps what a project always starts with: never one hidden from pickers.
fn starts(bar: &Bar) -> Option<Vec<(String, String)>> {
    bar.projects.last_start.as_ref().filter(|last| last.carries)?;
    let profiles = bar.projects.profiles.as_ref()?;
    Some(profiles.iter().filter(|profile| !profile.hidden).map(|profile| (profile.id.clone(), profile.title.clone())).collect())
}

/// An address of a repository on the pasteboard, to offer in Add Project.
fn pasted_address(view: View) -> Option<String> {
    let text = view.pasteboard_text()?;
    let text = text.trim();
    if text.is_empty() || text.len() > 512 || text.contains(char::is_whitespace) {
        return None;
    }
    let address = crate::projects::address::read(text, crate::projects::address::Protocol::Https).ok()?;
    // A folder of this computer is no address to clone from.
    (!address.local).then(|| text.to_owned())
}
