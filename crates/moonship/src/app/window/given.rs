//! A folder given to the App from outside its window: by the Finder, the
//! Dock or a file manager. It joins this computer's projects, and its page
//! comes in front. Nothing is started in it before the person asks there.
use super::*;
use crate::app::projects::{self, Workspace};

/// Whoever waited longer is told so: the folder is in the list once it is
/// read, and its page comes in front no more.
const PATIENCE: Duration = Duration::from_secs(10);
const NOT_ADDED: &str = "The folder could not be added. Try again.";

/// A folder on its way to the projects of this computer.
struct Adding {
    connection: Connection,
    answer: mpsc::Receiver<Result<Workspace, String>>,
}

/// The page of the folder given last, until it is there.
struct Page {
    name: String,
    since: Instant,
    /// The workspace the folder became, on which computer.
    of: Option<(Connection, String)>,
    /// What was typed since the folder was given: it is for that page, and
    /// not for what is still in front.
    held: Vec<Event>,
}

#[derive(Default)]
pub(super) struct Given {
    adding: Vec<Adding>,
    page: Option<Page>,
}

impl Given {
    /// Whether the page of a folder is on its way.
    pub(super) fn coming(&self) -> bool {
        self.page.is_some()
    }

    /// The person turned to something else: the folder is added all the
    /// same, and its page stays away.
    pub(super) fn let_go(&mut self) {
        self.page = None;
    }

    /// Holds what is typed for the page on its way. Whether it is its.
    pub(super) fn hold(&mut self, event: &Event) -> bool {
        let Some(page) = &mut self.page else { return false };
        match event {
            // Releasing the keys of something before isn't typing.
            Event::Key(key) if page.held.is_empty() && key.kind != Some(KeyKind::Down) => true,
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Picture(_) | Event::Drop { .. } => {
                page.held.push(event.clone());
                true
            }
            _ => false,
        }
    }

    /// What is said while it is on its way, and whether something is held.
    pub(super) fn says(&self) -> Option<(String, bool)> {
        let page = self.page.as_ref()?;
        let held = !page.held.is_empty();
        Some((if held { format!("What you typed goes to {}", page.name) } else { format!("Adding {}…", page.name) }, held))
    }

    /// Whether it is worth telling: most folders are added in less time
    /// than it takes to read this.
    pub(super) fn slow(&self, after: Duration) -> bool {
        self.page.as_ref().is_none_or(|page| !page.held.is_empty() || page.since.elapsed() >= after)
    }
}

impl Viewer {
    /// Adds a folder given from outside, or the folder of a file given, and
    /// shows its page. It is a folder of this computer, which comes in front
    /// for it where another is.
    pub(super) fn open_folder(&mut self, view: View, path: &str) {
        if !self.main() {
            let path = path.to_owned();
            return self.have_main(view, false, move |main, view| main.open_folder(view, &path));
        }
        let path = Path::new(path);
        let Some(folder) = (if path.is_dir() { Some(path) } else { path.parent().filter(|_| path.exists()) }).filter(|folder| folder.is_dir()) else { return };
        let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
        let folder = folder.to_string_lossy().into_owned();
        if self.connection.remote() {
            return self.go_to_computer(view, "local".into(), computers::Then::Given(folder));
        }
        let (tx, answer) = mpsc::channel();
        let (connection, waker) = (self.connection.clone(), view.waker());
        let route = connection.clone();
        let adding = std::thread::Builder::new().name("add-given".into()).spawn(move || {
            // The App opens with it, or its Core is just being replaced.
            let until = Instant::now() + PATIENCE;
            while route.stale() && !route.retired() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
            if tx.send(projects::add(&route, &folder)).is_ok() {
                waker.wake();
            }
        });
        if adding.is_err() {
            return self.tell_failure(view, NOT_ADDED);
        }
        // What was on its way before goes on without the window.
        self.stop_waiting(view);
        self.given.adding.push(Adding { connection, answer });
        // Of several given at once, what is typed is for the last.
        let held = self.given.page.take().map(|page| page.held).unwrap_or_default();
        self.given.page = Some(Page { name, since: Instant::now(), of: None, held });
        for wait in [super::projects::SHOW_AFTER, PATIENCE] {
            view.waker().wake_after(wait + Duration::from_millis(1));
        }
    }

    /// Takes what became of the folders given, in their order: of several,
    /// the page is the last one's.
    pub(super) fn tend_given(&mut self, view: View) {
        if self.bar.is_none() {
            return;
        }
        while let Some(first) = self.given.adding.first() {
            let answer = match first.answer.try_recv() {
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => Err(NOT_ADDED.to_owned()),
                Ok(answer) => answer,
            };
            let connection = self.given.adding.remove(0).connection;
            match answer {
                Ok(ws) => {
                    if let Some(bar) = self.bar_of(&connection) {
                        bar.projects.refresh();
                    }
                    if let Some(page) = &mut self.given.page {
                        page.of = Some((connection, ws.id));
                    }
                }
                // Another one's page comes all the same: that says it at
                // the foot of the list.
                Err(reason) if !self.given.adding.is_empty() || self.given.page.as_ref().is_some_and(|page| page.of.is_some()) => {
                    if let Some(bar) = &mut self.bar {
                        bar.word = Some(reason);
                    }
                }
                Err(reason) => self.given_failed(view, &reason),
            }
            view.waker().wake();
        }
        let Some(page) = &self.given.page else { return };
        view.request_frame();
        let there = page.of.as_ref().filter(|(connection, id)| {
            let listed = |bar: &Bar| bar.projects.ready && bar.projects.workspaces.iter().any(|ws| ws.id == *id);
            self.given.adding.is_empty() && self.connection.same(connection) && self.bar.as_ref().is_some_and(listed)
        });
        if let Some((_, id)) = there.cloned() {
            let held = self.given.page.take().map(|page| page.held).unwrap_or_default();
            if let Some(there) = self.window_of_page(&id) {
                return self.lead(view, there, "local", move |there, view| {
                    there.workspace_page(view, &id);
                    there.type_on_page(view, held);
                });
            }
            self.clear_front(view);
            self.leave_pages(view);
            self.workspace_page(view, &id);
            self.type_on_page(view, held);
        } else if page.since.elapsed() >= PATIENCE {
            let reason = format!("{} takes long to add. It is in the list once it is read.", page.name);
            self.given_failed(view, &reason);
        }
    }

    /// The page does not come. What was typed for it is on that of the
    /// project in front, and in no shell.
    fn given_failed(&mut self, view: View, reason: &str) {
        let held = self.given.page.take().map(|page| page.held).unwrap_or_default();
        if !held.is_empty() && self.bar.as_ref().is_some_and(|bar| bar.creation_source().is_some()) {
            self.clear_front(view);
            self.new_selected_workspace(view);
            self.type_on_page(view, held);
        }
        self.tell_failure(view, reason);
    }

    fn type_on_page(&mut self, view: View, held: Vec<Event>) {
        for event in held {
            self.starting_input(view, &event);
        }
    }
}
