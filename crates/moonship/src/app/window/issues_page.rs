//! The Issues page in the window: the projects of the computer in front,
//! and where what is done on it goes.
use super::*;
use super::menu::{Menu, Offer};
use crate::app::issues_page::{IssuesPage, Outcome, Project, Which, Workspace};

impl Viewer {
    /// Opens the page on the project in front, or the first of the
    /// computer's that has a folder; asked again, it goes.
    pub(super) fn open_issues_page(&mut self, view: View, new: Option<(String, String)>) {
        view.request_frame();
        if let Some(page) = &mut self.issues_page {
            match new {
                Some((title, body)) => page.new_issue(&title, &body),
                None => self.close_issues_page(view),
            }
            return;
        }
        let Some((projects, workspaces, front)) = self.issues_projects() else { return };
        let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
        let computer = if self.connection.name() == "local" { here.to_owned() } else { self.connection.name().to_owned() };
        self.agent_picker = None;
        self.agents_card = None;
        self.tasks_page = None;
        self.pulls_page = None;
        self.finding = None;
        self.screen = None;
        let mut page = IssuesPage::new(self.connection.clone(), computer, projects, workspaces, front.as_deref());
        page.ask(&view.waker());
        if let Some((title, body)) = new {
            page.new_issue(&title, &body);
        }
        self.issues_page = Some(page);
        self.pressed = None;
        self.forget_pointer(view);
    }

    /// Opens the page on an issue: of the project in front, or of the one
    /// on the repository named.
    pub(super) fn open_issue(&mut self, view: View, repo: String, number: u64) {
        if self.issues_page.is_none() {
            self.open_issues_page(view, None);
        }
        if let Some(page) = &mut self.issues_page {
            page.show(&view.waker(), repo, number);
        }
        view.request_frame();
    }

    /// "Make an Issue of This…" of a message or a note: the form of a new
    /// issue with its words (`window/of_message.rs`).
    pub(super) fn make_issue_of(&mut self, view: View, title: String, body: String) {
        self.issues_page = None;
        self.open_issues_page(view, Some((title, body)));
    }

    /// The projects in Git among the computer's workspaces, its workspaces,
    /// and the project of the one in front, as the window knows them now.
    fn issues_projects(&self) -> Option<(Vec<Project>, Vec<Workspace>, Option<String>)> {
        let bar = self.bar.as_ref()?;
        let mut projects: Vec<Project> = Vec::new();
        for ws in bar.projects.workspaces.iter().filter(|ws| ws.git) {
            if !projects.iter().any(|p| p.root == ws.root) {
                projects.push(Project { root: ws.root.clone(), name: ws.project.clone() });
            }
        }
        let workspaces = bar.projects.workspaces.iter().map(|ws| Workspace { root: ws.root.clone(), name: ws.name.clone(), branch: ws.branch.clone(), terminal: ws.terminals.first().copied() }).collect();
        Some((projects, workspaces, bar.creation_source().map(|ws| ws.root.clone())))
    }

    pub(super) fn close_issues_page(&mut self, view: View) {
        self.issues_page = None;
        native::set_pointer(Pointer::Arrow);
        view.request_frame();
    }

    pub(super) fn issues_input(&mut self, view: View, event: &Event) -> bool {
        if self.issues_page.is_none() {
            return false;
        }
        // A workspace the Core tells of after the page opened, or that is
        // found in Git only then, is the page's too.
        if matches!(event, Event::Frame | Event::Wake)
            && let Some((projects, workspaces, front)) = self.issues_projects()
            && let Some(page) = &mut self.issues_page
        {
            page.found(&view.waker(), projects, workspaces, front.as_deref());
        }
        // Its button names the agent words would go to.
        if matches!(event, Event::Frame) {
            let agent = self.agent_here();
            if let Some(page) = &mut self.issues_page {
                page.agent = agent;
            }
        }
        let Some(page) = &mut self.issues_page else { return false };
        match event {
            Event::Frame => return false,
            Event::Wake => {
                page.wake(view);
                if let Some((root, words, files)) = page.take_start() {
                    self.close_issues_page(view);
                    self.new_workspace_with(view, &root, words, files);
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
                    self.close_issues_page(view);
                    return true;
                }
                Some(Command::NewIssue) => {
                    page.new_issue("", "");
                    view.request_frame();
                    return true;
                }
                Some(Command::ClearScrollback) => return true,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize | Command::Issues) | None => return false,
                Some(_) => {
                    self.close_issues_page(view);
                    return false;
                }
            },
            Event::Mouse(_) | Event::Key(_) | Event::Paste(_) | Event::Text(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Copy | Event::Left => {}
            Event::Drop { .. } => return true,
            _ => return false,
        }
        let room = issues_room(self.size, self.glyphs.scale);
        match page.input(view, event, room, self.glyphs.scale) {
            Outcome::Stay => {}
            Outcome::Close => self.close_issues_page(view),
            Outcome::Menu(which, under) => {
                let mut menu = Menu::new();
                let choices = page.choices(which);
                if choices.is_empty() {
                    menu.heading(if which == Which::Labels || which == Which::Label { "The repository has no labels" } else { "Nothing to choose" });
                }
                for (words, value, holds) in choices {
                    menu.choose(words, holds, Offer::IssueChoice(which, value));
                }
                self.offer_at(view, menu, Some(under));
            }
            Outcome::Start { root, words, files } => {
                self.close_issues_page(view);
                self.new_workspace_with(view, &root, words, files);
            }
            // Words about the issue for the agent of the workspace in front,
            // in its field: Return stays the person's.
            Outcome::Ask(words) => {
                let front = self.bar.as_ref().and_then(|bar| bar.focus());
                match front {
                    Some(id) => {
                        self.close_issues_page(view);
                        self.ask_agent(view, id, super::handing::Words { text: words, notes: None, files: None });
                    }
                    None => self.opening_failed(view, "Open a workspace with an agent first: its agent is asked."),
                }
            }
            Outcome::Open(url) => self.open(&url),
            Outcome::Visit(terminal) => {
                self.close_issues_page(view);
                let route = self.connection.clone();
                self.visit_terminal(view, &route, terminal);
            }
        }
        true
    }

    pub(super) fn issue_choice(&mut self, view: View, which: Which, value: &str) {
        if let Some(page) = &mut self.issues_page {
            page.pick(&view.waker(), which, value);
            view.request_frame();
        }
    }

    pub(super) fn draw_issues_page(&self, view: View, over: &mut Vec<Mark<'_>>) {
        if let Some(page) = &self.issues_page {
            if let Some(at) = page.draw(issues_room(self.size, self.glyphs.scale), self.glyphs.scale, &self.theme, over, &view.waker()) {
                view.set_text_cursor(at.x.max(0) as usize, at.y.max(0) as usize, at.width.max(1) as usize, at.height.max(1) as usize);
            }
            if page.turns() {
                view.waker().wake_after(std::time::Duration::from_millis(400));
            }
        }
    }

    pub(super) fn describe_issues_page(&self) -> String {
        self.issues_page.as_ref().map(|page| page.describe(issues_room(self.size, self.glyphs.scale), self.glyphs.scale)).unwrap_or_default()
    }
}

/// Where the page stands until the window's middle holds it: a card in the
/// middle of the window, as 0.30 had it. The frame's room replaces it.
fn issues_room(size: (usize, usize), scale: f64) -> Rect {
    let p = |n: f64| (n * scale).round() as i32;
    let (w, h) = (size.0 as i32, size.1 as i32);
    let sheet_w = (w - 2 * p(24.)).min(p(1100.)).max(p(320.));
    let sheet_h = (h - 2 * p(24.)).min(p(760.)).max(p(300.));
    Rect { x: (w - sheet_w) / 2, y: (h - sheet_h) / 2, width: sheet_w, height: sheet_h }
}
