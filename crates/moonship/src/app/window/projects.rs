//! A project operation stays on its original connection. If the user
//! switches jobs in the meantime, a late reply must not steal focus.
use super::*;
mod opening;
pub(super) use opening::{Opening, SHOW_AFTER, Shortcut};

#[derive(Default)]
pub(super) struct ProjectActions {
    pub(super) startup: Option<Connection>,
    pub(super) pressed_launch: Option<Opening>,
    opening: Option<Opening>,
    /// What was sent to agents that slept and goes on by itself, while the
    /// person does something else: into its field, once each has that.
    waiting: Vec<Opening>,
    failure: Option<String>,
    /// Where that is about a computer that was waited for: what it was waited
    /// for with, for the button that tries it again.
    pub(super) again: Option<(String, computers::Then)>,
}

impl Viewer {
    /// A new library opens no shell: the page new work starts on stands
    /// there, asking for a folder, and ⌘T opens one. Until the list is
    /// known, nothing is shown in its place.
    pub(super) fn settle_startup(&mut self, _view: View) {
        let Some(original) = self.project_actions.startup.as_ref() else {
            return;
        };
        let Some(bar) = &self.bar else { return };
        if !original.same(&self.connection)
            || original.retired()
            || original.stale()
            || bar.focus().is_some()
            || self.project_actions.opening.is_some()
            || !bar.projects.busy()
        {
            self.project_actions.startup = None;
        }
    }
}
