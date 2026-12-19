//! The page of pull requests in the window: the projects of the computer
//! in front it reads, the Sidebar's count, and the page of one it opens.
use super::*;
use crate::app::pulls_page::{Outcome, Project, PullsPage, Row};

impl Viewer {
    /// The projects on GitHub the list reads: one each, with the workspace
    /// of its own folder whose page of a pull request opens.
    fn pulls_projects(&self) -> Option<Vec<Project>> {
        let bar = self.bar.as_ref()?;
        if !bar.projects.ready || !bar.projects.pulls {
            return None;
        }
        let mut projects: Vec<Project> = Vec::new();
        for ws in bar.projects.workspaces.iter().filter(|ws| ws.git && !crate::app::projects::Projects::stands_in(&ws.id)) {
            match projects.iter_mut().find(|p| p.root == ws.root) {
                Some(p) if ws.own && ws.folder == ws.root => p.workspace = ws.id.clone(),
                Some(_) => {}
                None => projects.push(Project { root: ws.root.clone(), name: ws.project.clone(), workspace: ws.id.clone() }),
            }
        }
        Some(projects)
    }

    /// Reads the list now and then, and takes what came.
    pub(super) fn tend_pulls(&mut self, view: View) {
        if self.pulls.wake() {
            view.request_frame();
        }
        if let Some(projects) = self.pulls_projects() {
            let connection = self.connection.clone();
            let free = self.key && self.pulls_row_shown();
            self.pulls.tend(&view.waker(), &connection, projects, free);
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

    /// Whether the Sidebar shows its row of pull requests, as "Sidebar
    /// rows" in Settings › General says.
    fn pulls_row_shown(&self) -> bool {
        self.bar.as_ref().is_none_or(|bar| bar.named.shown[crate::app::sidebar::named::Page::PullRequests as usize])
    }

    /// What the Sidebar's row of pull requests says of them: "2 need you",
    /// else how many are open, nothing while nothing is known.
    pub(super) fn pull_requests_count(&self) -> Option<String> {
        self.pulls.connection.as_ref().filter(|c| c.same(&self.connection))?;
        self.pulls.count()
    }

    /// Opens the page of pull requests; asked again, it goes.
    pub(super) fn open_pulls_page(&mut self, view: View) {
        view.request_frame();
        if self.pulls_page.take().is_some() {
            native::set_pointer(Pointer::Arrow);
            return;
        }
        let Some(projects) = self.pulls_projects() else {
            return self.opening_failed(view, "Update Moonship on this computer to see its pull requests here.");
        };
        let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
        let computer = if self.connection.name() == "local" { here.to_owned() } else { self.connection.name().to_owned() };
        self.agent_picker = None;
        self.agents_card = None;
        self.tasks_page = None;
        self.issues_page = None;
        self.finding = None;
        self.screen = None;
        let connection = self.connection.clone();
        self.pulls.tend(&view.waker(), &connection, projects, false);
        if PullsPage::stale(&self.pulls) {
            self.pulls.ask(&view.waker());
        }
        self.pulls_page = Some(PullsPage::new(computer));
        self.pressed = None;
        self.forget_pointer(view);
    }

    pub(super) fn close_pulls_page(&mut self, view: View) {
        self.pulls_page = None;
        native::set_pointer(Pointer::Arrow);
        view.tool_tip(None);
        view.request_frame();
    }

    /// The page of one: of the workspace on its branch where there is one,
    /// else of its project's own folder. The list waits behind it.
    fn open_pull_of(&mut self, view: View, row: Row) {
        let Some(bar) = &self.bar else { return };
        let on_branch = (!row.fork).then(|| bar.projects.workspaces.iter().find(|ws| ws.root == row.root && ws.branch == row.branch)).flatten();
        let id = on_branch.map(|ws| ws.id.clone()).or_else(|| self.pulls_projects().and_then(|projects| projects.into_iter().find(|p| p.root == row.root)).map(|p| p.workspace));
        let Some(id) = id else { return };
        self.pulls_behind = self.pulls_page.take();
        self.open_pull_page_of(view, id, row.number, row.url);
    }

    /// The list again, where the page of one it opened closes.
    pub(super) fn back_to_pulls(&mut self) {
        if self.pull_page.is_none() && self.pulls_page.is_none() {
            self.pulls_page = self.pulls_behind.take();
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
                Some(Command::CloseTerminal) => {
                    self.close_pulls_page(view);
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::PullRequests) | None => return false,
                Some(_) => {
                    self.close_pulls_page(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        if !mine {
            return false;
        }
        match page.input(view, &mut self.pulls, event, room, self.glyphs.scale) {
            Outcome::Stay => {}
            Outcome::Close => self.close_pulls_page(view),
            Outcome::Open(row) => self.open_pull_of(view, *row),
        }
        true
    }

    pub(super) fn draw_pulls_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.pulls_page {
            if let Some(at) = page.draw(&self.pulls, self.middle_room(), self.glyphs.scale, &self.theme, over) {
                view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
            }
            if PullsPage::turns(&self.pulls) {
                view.waker().wake_after(std::time::Duration::from_millis(400));
            }
        }
    }

    pub(super) fn describe_pulls_page(&self) -> String {
        self.pulls_page.as_ref().map(|page| page.describe(&self.pulls, self.middle_room(), self.glyphs.scale)).unwrap_or_default()
    }
}
