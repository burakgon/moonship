//! A project operation stays on its original connection. If the user
//! switches jobs in the meantime, a late reply must not steal focus.
use super::*;
mod opening;
use opening::Opening;
pub(super) use opening::Shortcut;
use crate::app::sidebar::ProjectTarget;

#[derive(Default)]
pub(super) struct ProjectActions {
    pub(super) startup: Option<Connection>,
    pub(super) pressed: Option<(Connection, ProjectTarget)>,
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

    pub(super) fn project_input(&mut self, view: View, event: &Event) -> bool {
        let state = &mut self.project_actions;
        if matches!(event, Event::Focus(false) | Event::Command(_) | Event::Resized { .. }) {
            state.pressed = None;
        }
        let Event::Mouse(m) = event else { return false };
        if self.blocking_dialog()
            || self.inbox.as_ref().is_some_and(|i| i.visible) {
            return false;
        }
        let Some(bar) = &mut self.bar else { return false };
        let target = bar.project_target(m.x, m.y);
        match m.kind {
            MouseKind::Down if m.button == 0 && target.is_some() => {
                self.project_actions.pressed = target.map(|t| (self.connection.clone(), t));
                true
            }
            MouseKind::Up if let Some((route, action)) = self.project_actions.pressed.take() => {
                if m.button == 0 && m.clicks == 1 && Some(&action) == target.as_ref() && route.same(&self.connection) {
                    match action {
                        ProjectTarget::Fold(root) => {
                            if !bar.projects.folded.remove(&root) {
                                bar.projects.folded.insert(root);
                            }
                            bar.lay_out(self.size, self.glyphs.scale);
                            view.request_frame();
                        }
                        ProjectTarget::Pinned(id) => self.select(view, id, false),
                        ProjectTarget::NewInProject(root) => self.new_project_workspace(view, root),
                        ProjectTarget::NewWorkspace(id) => self.new_workspace(view, id),
                        ProjectTarget::ToggleTabs(id) => {
                            if !bar.projects.collapsed_tabs.remove(&id) {
                                bar.projects.collapsed_tabs.insert(id);
                            }
                            bar.lay_out(self.size, self.glyphs.scale);
                            view.request_frame();
                        }
                        ProjectTarget::Resume(id) => self.resume_workspace(view, &id),
                        ProjectTarget::AddTab(id) => self.open_workspace_tab(view, id),
                    }
                }
                true
            }
            _ => false,
        }
    }
}
