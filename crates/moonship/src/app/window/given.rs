//! A folder given to the App from outside its window: by the Finder, the
//! Dock or a file manager. The page of new work comes in front with it
//! chosen. Its button adds it, and nothing is started in it before the
//! person asks there. Of several given at once the last one has the page, and
//! those before it are projects right away: nothing else would tell of them.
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

/// What became of a folder that is added without a page: why it was not.
type Added = mpsc::Receiver<Option<String>>;

#[derive(Default)]
pub(super) struct Given {
    page: Option<Page>,
    adding: Vec<(Connection, Added)>,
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

/// A folder that may have been given by way of a link, as its computer names
/// it: one's home as that tells it, and any other as the disk does, as the
/// projects are kept.
fn named(folder: &str, home: Option<String>) -> String {
    let disk = |path: &str| Path::new(path).canonicalize().unwrap_or_else(|_| path.into());
    let there = disk(folder);
    home.filter(|home| disk(home) == there).unwrap_or_else(|| there.to_string_lossy().into_owned())
}

impl Viewer {
    /// The page for a folder given from outside, or for the folder of a file
    /// given: one of this computer, which comes in front for it where
    /// another is. Of several given at once it is that of the last.
    pub(super) fn open_folder(&mut self, view: View, path: &str) {
        if crate::app::new_workspace::linked::ours(path) {
            return self.open_ours(view, path);
        }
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
        let held = match self.given.page.take() {
            Some(before) => {
                if before.folder != folder {
                    self.add_given(view, before.folder);
                }
                before.held
            }
            None => Vec::new(),
        };
        self.given.page = Some(Page { folder, name, since: Instant::now(), held });
        for wait in [super::projects::SHOW_AFTER, PATIENCE] {
            view.waker().wake_after(wait + Duration::from_millis(1));
        }
        view.waker().wake();
    }

    /// Adds a folder that another one was given right behind.
    fn add_given(&mut self, view: View, folder: String) {
        // One's home is no project.
        let home = self.world().find("local").and_then(|here| here.home());
        if home.is_some() && home == Some(named(&folder, home.clone())) {
            return;
        }
        let here = Some(&self.connection).filter(|front| !front.remote()).cloned();
        let Some(route) = here.or_else(|| self.fleet.routes().into_iter().find(|route| !route.remote())) else { return };
        let (tx, answer) = mpsc::channel();
        let (asked, waker) = (route.clone(), view.waker());
        let adding = std::thread::Builder::new().name("add-given".into()).spawn(move || {
            // The App opens with it, or its Core is just being replaced.
            let until = Instant::now() + PATIENCE;
            while asked.stale() && !asked.retired() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
            if tx.send(crate::app::projects::add(&asked, &folder).err()).is_ok() {
                waker.wake();
            }
        });
        match adding {
            Ok(_) => self.given.adding.push((route, answer)),
            Err(_) => self.toast_failed(view, super::turning::NO_ROOM),
        }
    }

    /// The page comes once this computer told its projects: the folder may
    /// be one of them.
    pub(super) fn tend_given(&mut self, view: View) {
        let mut added = Vec::new();
        self.given.adding.retain(|(route, answer)| match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            told => {
                added.push((route.clone(), told.ok().flatten()));
                false
            }
        });
        for (route, trouble) in added {
            if let Some(bar) = self.bar_of(&route) {
                bar.projects.refresh();
                bar.word = trouble.or(bar.word.take());
            }
        }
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
        let folder = named(&page.folder, here.home());
        let row = match here.taken(&folder) {
            Some(Spot::Project(root)) => here.bar.projects.main(&root).map(|ws| (ws.id.clone(), root)),
            _ => None,
        };
        let Some(Page { held, .. }) = self.given.page.take() else { return };
        // A project with a window of its own has its page there.
        if let Some((id, root)) = row
            && let Some(there) = self.window_of_page(&id)
        {
            return self.lead(view, there, "local", move |there, view| {
                there.new_workspace_of(view, &root);
                there.type_on_page(view, held);
            });
        }
        // Settings, or whatever else stands over the page, makes room for it.
        self.clear_front(view);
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

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// A project is known by way of a link to it, and so is one's home, which
    /// is none, whichever of the two is the link.
    #[test]
    fn a_folder_given_by_way_of_a_link_is_the_one_that_its_computer_knows() {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("moonship-given-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("disk/ada/orbit")).unwrap();
        std::os::unix::fs::symlink(dir.join("disk/ada"), dir.join("ada")).unwrap();
        std::os::unix::fs::symlink(dir.join("disk/ada/orbit"), dir.join("orbit")).unwrap();
        let at = |path: &str| dir.join(path).to_str().unwrap().to_owned();
        for home in ["ada", "disk/ada"] {
            for folder in ["orbit", "ada/orbit", "disk/ada/orbit"] {
                assert_eq!(named(&at(folder), Some(at(home))), at("disk/ada/orbit"), "{folder}");
            }
            for folder in ["ada", "disk/ada", "ada/"] {
                assert_eq!(named(&at(folder), Some(at(home))), at(home), "{folder}");
            }
        }
        // One that is not there any more, and no home told.
        assert_eq!((named(&at("gone"), Some(at("ada"))), named(&at("orbit"), None)), (at("gone"), at("disk/ada/orbit")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
