//! A project pinned first in the list, or archived out of it, from its row's
//! menu (0.31): asked of its computer off the window's thread, as its page's
//! "…" does, and the list read again once it is kept. One that left the list
//! is said, with Undo, as an archived workspace is.
use super::tidying::Back;
use super::*;
use crate::app::projects::Projects;
use crate::app::windows::Each;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// A change was kept: every list is read again.
static KEPT: AtomicBool = AtomicBool::new(false);
/// Why its computer refused one that was asked for in this window: an older
/// Moonship says it in words.
static REFUSED: Each<Arc<Mutex<Option<String>>>> = Each::new();
/// The projects archived from this window since it looked last: the computer
/// of each and its folder.
type Left = Mutex<Vec<(String, String)>>;
static LEFT: Each<Arc<Left>> = Each::new();

impl Viewer {
    /// The projects of a computer whose list is here.
    pub(super) fn projects_of(&self, computer: &str) -> Option<&Projects> {
        if computer == self.connection.name() {
            return self.bar.as_ref().map(|bar| &bar.projects);
        }
        self.fleet.ready_bars().find(|(name, _)| *name == computer).map(|(_, bar)| &bar.projects)
    }

    pub(super) fn project_flag(&mut self, view: View, computer: &str, root: &str, key: &'static str, on: bool) {
        let route = if computer == self.connection.name() { Some(self.connection.clone()) } else { self.fleet.routes().into_iter().find(|route| route.name() == computer) };
        let Some(route) = route else { return };
        let (root, waker) = (root.to_owned(), view.waker());
        let (refused, left) = (REFUSED.with(Arc::clone), LEFT.with(Arc::clone));
        let _ = std::thread::Builder::new().name("project-flag".into()).spawn(move || {
            match crate::app::projects::request(&route, &["settings", &root, key, if on { "on" } else { "off" }]) {
                Ok(_) => {
                    if key == "archived"
                        && on
                        && let Ok(mut left) = left.lock()
                    {
                        left.push((route.name().to_owned(), root));
                    }
                    KEPT.store(true, Ordering::Relaxed);
                }
                Err(why) => {
                    let why = if why.starts_with("Use projects settings") || why == crate::projects::UNKNOWN { format!("Update Moonship on {} to pin or archive a project.", route.name()) } else { why };
                    if let Ok(mut refused) = refused.lock() {
                        *refused = Some(why);
                    }
                }
            }
            waker.wake();
        });
    }

    /// Reads the lists again where a change was kept.
    pub(super) fn tend_project_flags(&mut self, view: View) {
        if let Some(why) = REFUSED.with(|refused| refused.lock().ok().and_then(|mut refused| refused.take())) {
            self.tell_failure(view, &why);
        }
        if !KEPT.swap(false, Ordering::Relaxed) {
            return;
        }
        for (computer, root) in LEFT.with(|left| left.lock().map(|mut left| std::mem::take(&mut *left)).unwrap_or_default()) {
            let name = self.projects_of(&computer).and_then(|projects| projects.saved().find(|ws| ws.root == root)).map(|ws| ws.project.clone());
            let name = name.unwrap_or_else(|| root.rsplit('/').next().unwrap_or_default().to_owned());
            self.tell_done(view, format!("Archived {name}. Nothing was deleted."), Back::Project(computer, root));
        }
        if let Some(bar) = &mut self.bar {
            bar.projects.refresh();
        }
        for route in self.fleet.routes() {
            if let Some(bar) = self.fleet.bar_mut(&route) {
                bar.projects.refresh();
            }
        }
    }
}
