//! A project pinned first in the list, or archived out of it, from its row's
//! menu (0.31): asked of its computer off the window's thread, as its page's
//! "…" does, and the list read again once it is kept.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// A change was kept: every list is read again.
static KEPT: AtomicBool = AtomicBool::new(false);

impl Viewer {
    pub(super) fn project_flag(&mut self, view: View, computer: &str, root: &str, key: &'static str, on: bool) {
        let route = if computer == self.connection.name() { Some(self.connection.clone()) } else { self.fleet.routes().into_iter().find(|route| route.name() == computer) };
        let Some(route) = route else { return };
        let (root, waker) = (root.to_owned(), view.waker());
        let _ = std::thread::Builder::new().name("project-flag".into()).spawn(move || {
            if crate::app::projects::request(&route, &["settings", &root, key, if on { "on" } else { "off" }]).is_ok() {
                KEPT.store(true, Ordering::Relaxed);
                waker.wake();
            }
        });
    }

    /// Reads the lists again where a change was kept.
    pub(super) fn tend_project_flags(&mut self) {
        if !KEPT.swap(false, Ordering::Relaxed) {
            return;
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
