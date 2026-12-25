//! The Phones block of Settings › Computers and Phones, as the window keeps
//! it: read while it shows, and Remove… asked about before it is done.
use super::*;
use crate::app::question::{Question, Tone, Words};
use crate::network::{
    self,
    picture::{self, Id, Stands},
};

impl Viewer {
    /// Before each frame: the phones read again while the list shows, and a
    /// failure to take one's access back said.
    pub(super) fn tend_phones(&mut self, view: View) {
        let Some(card) = &mut self.computers else { return };
        if let Some(why) = card.tend_phones(view) {
            self.toast_failed(view, why);
        }
    }

    /// Remove… on a phone's row: asked first, with what the phone reaches
    /// now and would not any more.
    pub(super) fn ask_to_remove_phone(&mut self, view: View, id: Id) {
        let Some(known) = self.computers.as_ref().and_then(|card| card.known()) else { return };
        let Some(phone) = known.device(&id) else { return };
        let through: Vec<&str> = known.with(&id).into_iter().filter(|device| device.id != Id::Here).map(|device| device.name.as_str()).collect();
        let here = picture::this();
        let reaches = match through.as_slice() {
            [] => format!("It can no longer work on {here}."),
            [_, _, _, _, ..] => format!("It can no longer work on {here}, nor on the {} other computers it reaches through it.", through.len()),
            few => format!("It can no longer work on {here}, nor reach {} through it.", picture::joined(few)),
        };
        let mut lines = vec![(Tone::Plain, reaches)];
        if phone.stands == Stands::Present {
            lines.push((Tone::Busy, "It is here now, and is disconnected.".to_owned()));
        }
        lines.push((Tone::Plain, "To use it here again, connect it again.".to_owned()));
        if phone.ssh {
            lines.push((Tone::Busy, picture::STILL_SIGNS_IN.to_owned()));
        }
        let words = Words { card: "remove-phone card", cancel: "cancel", accept: "remove" };
        let which = if phone.older { "this phone" } else { &phone.name };
        let question = Question::new(words, format!("Remove {which}?"), lines, "Remove");
        self.ask(view, confirm::Matter::RemovePhone(id), question);
    }

    /// The person said so.
    pub(super) fn remove_phone(&mut self, view: View, id: Id) {
        if let Some(card) = &mut self.computers {
            card.remove_phone(view, id);
        } else {
            // Settings went while the question stood: done all the same.
            let _ = std::thread::Builder::new().name("phones".into()).spawn(move || network::change(network::Change::Remove(id)));
        }
        view.request_frame();
    }
}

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
