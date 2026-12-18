//! A project operation stays on its original connection. If the user
//! switches jobs in the meantime, a late reply must not steal focus.
use super::*;
mod opening;
use opening::Opening;
pub(super) use opening::Shortcut;

#[derive(Default)]
pub(super) struct ProjectActions {
    pub(super) startup: Option<Connection>,
    pub(super) pressed_launch: Option<Opening>,
    opening: Option<Opening>,
    failure: Option<String>,
    /// The workspace a start the "+" card waits for opens in.
    card_into: Option<String>,
}

impl Viewer {
    /// Only an empty, new library needs a first shell. A relaunch after
    /// closing all terminals must preserve the saved projects as they are.
    pub(super) fn settle_startup(&mut self, view: View) {
        let Some(original) = self.project_actions.startup.as_ref() else {
            return;
        };
        let Some(bar) = &self.bar else { return };
        if !original.same(&self.connection)
            || original.retired()
            || original.stale()
            || bar.focus().is_some()
            || self.project_actions.opening.is_some()
        {
            self.project_actions.startup = None;
        } else if !bar.projects.busy() {
            self.project_actions.startup = None;
            if bar.projects.workspaces.is_empty() && bar.ids().is_empty() {
                self.new_terminal(view);
            }
        }
    }
}
