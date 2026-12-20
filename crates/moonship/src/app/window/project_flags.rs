//! A project pinned first in the list, or archived out of it, from its row's
//! menu (0.31): asked of its computer off the window's thread, as its page's
//! "…" does, and the list read again once it is kept.
use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// A change was kept: every list is read again.
static KEPT: AtomicBool = AtomicBool::new(false);
/// Why its computer refused one: an older Moonship says it in words.
static REFUSED: Mutex<Option<String>> = Mutex::new(None);

impl Viewer {
    pub(super) fn project_flag(&mut self, view: View, computer: &str, root: &str, key: &'static str, on: bool) {
        let route = if computer == self.connection.name() { Some(self.connection.clone()) } else { self.fleet.routes().into_iter().find(|route| route.name() == computer) };
        let Some(route) = route else { return };
        let (root, waker) = (root.to_owned(), view.waker());
        let _ = std::thread::Builder::new().name("project-flag".into()).spawn(move || {
            match crate::app::projects::request(&route, &["settings", &root, key, if on { "on" } else { "off" }]) {
                Ok(_) => KEPT.store(true, Ordering::Relaxed),
                Err(why) => {
                    let why = if why.starts_with("Use projects settings") || why == crate::projects::UNKNOWN { format!("Update Moonship on {} to pin or archive a project.", route.name()) } else { why };
                    if let Ok(mut refused) = REFUSED.lock() {
                        *refused = Some(why);
                    }
                }
            }
            waker.wake();
        });
    }

    /// Reads the lists again where a change was kept.
    pub(super) fn tend_project_flags(&mut self, view: View) {
        if let Some(why) = REFUSED.lock().ok().and_then(|mut refused| refused.take()) {
            self.opening_failed(view, &why);
        }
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
