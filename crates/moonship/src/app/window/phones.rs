//! The Phones block of Settings › Computers and Phones, as the window keeps
//! it: read while it shows, and Revoke asked about before it is done.
use super::*;
use crate::app::question::{Question, Tone, Words};

impl Viewer {
    /// Before each frame: the paired phones read again while the list
    /// shows, and a failure to take one's access back said.
    pub(super) fn tend_phones(&mut self, view: View) {
        let Some(card) = &mut self.computers else { return };
        if let Some(why) = card.tend_phones(view) {
            self.opening_failed(view, &why);
        }
    }

    /// Revoke on a phone's row: asked first, as Direct's own window does.
    pub(super) fn ask_to_revoke(&mut self, view: View, phone: crate::phones::Paired) {
        let here = if cfg!(target_os = "linux") { "this computer" } else { "this Mac" };
        let lines = vec![
            (Tone::Plain, format!("The phone with the key {} can no longer open terminals or files on {here}.", phone.key())),
            (Tone::Plain, "If it is connected now, it is disconnected. To use it again, pair it again.".to_owned()),
        ];
        let words = Words { card: "revoke-phone card", cancel: "cancel", accept: "revoke" };
        let question = Question::new(words, "Revoke this phone's access?".to_owned(), lines, "Revoke");
        self.ask(view, confirm::Matter::RevokePhone(phone), question);
    }

    pub(super) fn phone_revoked(&mut self, view: View, phone: crate::phones::Paired) {
        if let Some(card) = &mut self.computers {
            card.revoke(view, phone);
        } else {
            // Settings went while the question stood: done all the same.
            let _ = std::thread::Builder::new().name("phones".into()).spawn(move || {
                if let Some(folder) = crate::phones::folder() {
                    let _ = crate::phones::revoke(&folder, &phone.pin);
                }
            });
        }
        view.request_frame();
    }
}

impl Viewer {
    /// Sign in with GitHub…, where a clone was refused: gh's own sign in,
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
            crate::app::projects_page::Outcome::Remove(tab, root) => self.ask_to_remove_project(view, tab, root),
            _ => {}
        }
        view.request_frame();
    }

    /// Edit… and + Add Action on a project's page: the Edit Actions sheet
    /// of that project, on the action or on a new one. From Settings it
    /// stands over Settings, which is there again as it was once it closes.
    pub(super) fn edit_actions_of(&mut self, view: View, root: String, project: String, workspace: String, chosen: crate::app::actions::page::Chosen) {
        if self.screen.is_none() {
            self.close_projects_page(view);
        }
        self.open_over_settings(setting_card::Over::Actions);
        if let Some(page) = self.desk.page.as_mut().filter(|page| page.root == root) {
            page.choose(Some(chosen));
            return self.page_asks(view, crate::app::actions::page::Outcome::Stay);
        }
        self.agents_card = None;
        self.usage_popover = None;
        self.finding = None;
        self.desk.page = Some(crate::app::actions::page::Page::new(root, project, workspace, Some(chosen)));
        self.pressed = None;
        self.forget_pointer(view);
        self.page_asks(view, crate::app::actions::page::Outcome::Ask(vec![vec![]]));
    }
}
