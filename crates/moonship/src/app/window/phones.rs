//! What pages of Settings hand to the window: the menu of a project's
//! page, and the actions of a project.
use super::*;

impl Viewer {
    /// A choice of the "…" of a project's page.
    pub(super) fn project_more(&mut self, view: View, word: &'static str) {
        let Some(page) = &mut self.projects_page else { return };
        match page.more_chosen(word, &view.waker()) {
            crate::app::projects_page::Outcome::Reveal(folder) => self.reveal(&folder),
            crate::app::projects_page::Outcome::Remove(tab, root) => self.remove_shown_project(view, tab, &root),
            _ => {}
        }
        view.request_frame();
    }

    /// Edit… and + Add Action on a project's page: the Edit Actions sheet
    /// of that project, on the action or on a new one. From Settings it
    /// stands over Settings, which is there again as it was once it closes.
    pub(super) fn edit_actions_of(&mut self, view: View, root: String, project: String, chosen: crate::app::actions::page::Chosen) {
        if self.screen.is_none() {
            self.close_projects_page(view);
        }
        self.open_over_settings(setting_card::Over::Actions);
        self.show_actions_page(view, root, project, Some(chosen));
    }
}
