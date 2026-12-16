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

    /// The form for a new workspace, for the project in front or the one
    /// used last.
    pub(super) fn new_selected_workspace(&mut self, view: View) {
        let Some(bar) = &self.bar else { return };
        let id = bar.focus().unwrap_or(0);
        if let Some(ws) = bar.creation_source() {
            self.compose_workspace(view, ws.id.clone(), false);
        } else if bar.projects.ready || bar.projects.error.is_some() {
            // No project yet, or a computer that does not keep any: there
            // the branches of the folder in front have a list.
            self.open_workspaces(view, id, bar.projects.ready || id == 0);
        }
    }

    /// From a row: a checkout of its own goes on from its branch. The
    /// project's own folder starts where the project does.
    pub(super) fn new_workspace(&mut self, view: View, id: String) {
        let Some(bar) = &self.bar else { return };
        let here = bar.projects.workspaces.iter().any(|ws| ws.id == id && ws.linked());
        self.compose_workspace(view, id, here);
    }

    fn compose_workspace(&mut self, view: View, id: String, here: bool) {
        let Some(bar) = &self.bar else { return };
        if self.connection.stale() || self.connection.retired() || !bar.projects.ready {
            return;
        }
        let Some(ws) = bar.projects.workspaces.iter().find(|ws| ws.id == id) else { return };
        if let Some(w) = &mut self.workspaces
            && w.connection.same(&self.connection) && w.making().is_some()
        {
            w.visible = true;
        } else {
            self.workspaces = Some(Workspaces::create(view, bar, ws, self.connection.clone(), None, here));
        }
        self.pressed = None;
        view.request_frame();
    }
}
