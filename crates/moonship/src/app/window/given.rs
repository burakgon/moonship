//! A folder given to the App from outside its window: by the Finder, the
//! Dock or a file manager. The page of new work comes in front with it
//! chosen. Its button adds it, and nothing is started in it before the
//! person asks there.
use super::*;
use crate::app::new_work::world::{Link, Spot};

/// Whoever waited longer is told so, and the page comes in front no more.
const PATIENCE: Duration = Duration::from_secs(10);

/// The page of the folder given last, until this computer is there to have
/// it: the App opens with it, or its Core is just being replaced.
struct Page {
    folder: String,
    name: String,
    since: Instant,
    /// What was typed since the folder was given: it is for that page, and
    /// not for what is still in front.
    held: Vec<Event>,
}

#[derive(Default)]
pub(super) struct Given {
    page: Option<Page>,
}

impl Given {
    /// Whether the page of a folder is on its way.
    pub(super) fn coming(&self) -> bool {
        self.page.is_some()
    }

    /// The person turned to something else: its page stays away.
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
        Some((if held { format!("What you typed goes to {}", page.name) } else { format!("Opening {}…", page.name) }, held))
    }

    /// Whether it is worth telling: mostly it is there in less time than it
    /// takes to read this.
    pub(super) fn slow(&self, after: Duration) -> bool {
        self.page.as_ref().is_none_or(|page| !page.held.is_empty() || page.since.elapsed() >= after)
    }
}

impl Viewer {
    /// The page for a folder given from outside, or for the folder of a file
    /// given: one of this computer, which comes in front for it where
    /// another is. Of several given at once it is that of the last.
    pub(super) fn open_folder(&mut self, view: View, path: &str) {
        if !self.main() {
            let path = path.to_owned();
            return self.have_main(view, false, move |main, view| main.open_folder(view, &path));
        }
        let path = Path::new(path);
        let Some(folder) = (if path.is_dir() { Some(path) } else { path.parent().filter(|_| path.exists()) }).filter(|folder| folder.is_dir()) else { return };
        let name = folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned();
        let folder = folder.to_string_lossy().into_owned();
        if self.connection.remote() && self.world().find("local").is_none_or(|here| here.link == Link::Off) {
            return self.go_to_computer(view, "local".into(), computers::Then::Given(folder));
        }
        // What was on its way before goes on without the window.
        self.stop_waiting(view);
        let held = self.given.page.take().map(|page| page.held).unwrap_or_default();
        self.given.page = Some(Page { folder, name, since: Instant::now(), held });
        for wait in [super::projects::SHOW_AFTER, PATIENCE] {
            view.waker().wake_after(wait + Duration::from_millis(1));
        }
        view.waker().wake();
    }

    /// The page comes once this computer told its projects: the folder may
    /// be one of them.
    pub(super) fn tend_given(&mut self, view: View) {
        if self.bar.is_none() || self.given.page.is_none() {
            return;
        }
        view.request_frame();
        let world = self.world();
        let there = world.find("local").filter(|here| here.link == Link::There);
        let Some(here) = there else {
            if self.given.page.as_ref().is_some_and(|page| page.since.elapsed() >= PATIENCE) {
                self.given_failed(view);
            }
            return;
        };
        let Some(page) = &self.given.page else { return };
        let row = match here.taken(&page.folder) {
            Some(Spot::Project(root)) => here.bar.projects.main(&root).map(|ws| (ws.id.clone(), root)),
            _ => None,
        };
        let Some(Page { folder, held, .. }) = self.given.page.take() else { return };
        // A project with a window of its own has its page there.
        if let Some((id, root)) = row
            && let Some(there) = self.window_of_page(&id)
        {
            return self.lead(view, there, "local", move |there, view| {
                there.new_workspace_of(view, &root);
                there.type_on_page(view, held);
            });
        }
        self.work_in_folder(view, "local", &folder);
        self.type_on_page(view, held);
    }

    /// The page does not come. What was typed for it is on that of the
    /// project in front, and in no shell.
    fn given_failed(&mut self, view: View) {
        let Some(page) = self.given.page.take() else { return };
        if !page.held.is_empty() && self.bar.as_ref().is_some_and(|bar| bar.creation_source().is_some()) {
            self.clear_front(view);
            self.new_selected_workspace(view);
            self.type_on_page(view, page.held);
        }
        let here = if cfg!(target_os = "macos") { "This Mac" } else { "This computer" };
        self.tell_failure(view, &format!("{here} does not answer. Open {} again once it does.", page.name));
    }

    fn type_on_page(&mut self, view: View, held: Vec<Event>) {
        for event in held {
            self.starting_input(view, &event);
        }
    }
}
