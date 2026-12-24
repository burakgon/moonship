//! What is written for a commit, or for a pull request that is not open yet,
//! outlives the window: a file for each workspace, which the next one takes
//! up.
use super::{Form, Work};
use crate::app::{kept, multiline::Editor, pull_request::Draft};
use crate::chat::js::J;
use std::path::PathBuf;

pub const KIND: &str = "commits";

impl Work {
    fn words_kept(&self) -> Option<PathBuf> {
        kept::path(KIND, &[self.connection.name(), &self.id])
    }

    /// With the words the window before left there.
    pub(super) fn with_kept_words(mut self) -> Self {
        let bytes = self.words_kept().and_then(|file| kept::get(&file)).unwrap_or_default();
        if let Some(words) = std::str::from_utf8(&bytes).ok().and_then(J::parse) {
            self.draft = words.str("message").map(|message| Editor::commit(message.to_owned()));
            if words.get("own").is_some() {
                self.given = words.str("message").map(|message| message.trim().to_owned());
                self.own = words.arr("own").iter().filter_map(J::as_str).map(|own| Editor::commit(own.to_owned())).collect();
            }
            self.request = words.get("request").and_then(Draft::of);
        }
        self
    }

    /// Keeps them for the next window as they are now, and lets go of those
    /// that were used. A file that cannot be read stays as it is.
    pub(super) fn keep_words(&self) {
        let Some(file) = self.words_kept().filter(|file| kept::read(file).is_ok()) else { return };
        let message = self.form.as_ref().and_then(Form::words).or(self.draft.as_ref()).map(|editor| editor.field.value.as_str());
        let mut words = J::obj();
        if let Some(message) = message {
            words.set("message", message);
        }
        // That message is of a commit in several repositories, and under it is
        // what was typed for this one alone.
        if !self.own.is_empty() || message.is_some() && self.given.is_some() {
            words.set("own", self.own.iter().map(|own| own.field.value.as_str().into()).collect::<Vec<J>>());
        }
        if let Some(request) = &self.request {
            words.set("request", request.json());
        }
        let text = if words.members().is_empty() { String::new() } else { words.text() };
        if let Err(e) = kept::put(&file, text.as_bytes()) {
            eprintln!("moonship: what was written for a commit cannot be kept: {e}");
        }
    }
}
