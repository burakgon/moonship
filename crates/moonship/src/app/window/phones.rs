//! What pages of Settings hand to the window: signing in to GitHub in a
//! Terminal, the menu of a project's page, and the actions of a project.
use super::*;

impl Viewer {
    /// Sign In to GitHub…, where a clone was refused: gh's own sign in,
    /// in a Terminal of the computer in front, where it asks its questions.
    pub(super) fn github_sign_in(&mut self, view: View) {
        let (_, start, env) = self.connection.shell(&self.settings);
        let argv = ["gh", "auth", "login", "--hostname", "github.com"].map(str::to_owned).to_vec();
        // Settings goes, so that the Terminal and its questions are seen.
        self.close_projects_page(view);
        self.close_settings(view, false);
        self.start_terminal(view, Request::Open { argv, cwd: start, env }, None);
    }
}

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
