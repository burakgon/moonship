//! A commit while it is written: its message, and the files that go in it.
use super::state::{Preview, Row};
use crate::app::multiline::Editor;

#[derive(Debug)]
pub struct Form {
    pub text: Editor,
    /// Whether the user wrote any of it. Until then a proposal can come.
    written: bool,
    pub preview: Option<Preview>,
    pub problem: Option<String>,
    /// What a hook said when it refused this commit, for the agent.
    pub refused: Option<String>,
    /// It amends the last commit: its message comes along, and what is
    /// staged goes in with it.
    pub amend: bool,
    /// The commit an amend is of.
    pub of: String,
    /// It is pushed once it is made.
    pub push: bool,
}

impl Form {
    /// With what was written before, if anything was.
    pub fn open(draft: Option<Editor>) -> Self {
        Self {
            written: draft.is_some(),
            text: draft.unwrap_or_else(|| Editor::commit(String::new())),
            preview: None,
            problem: None,
            refused: None,
            amend: false,
            of: String::new(),
            push: false,
        }
    }

    /// For the last commit, `of`, which has words already.
    pub fn amending(of: String) -> Self {
        Self { amend: true, of, ..Self::open(None) }
    }

    /// Other words take the field, or none. What was written there, if
    /// anything was.
    pub fn put(&mut self, words: Option<Editor>) -> Option<Editor> {
        let typed = self.words().is_some();
        self.written = words.is_some();
        let before = std::mem::replace(&mut self.text, words.unwrap_or_else(|| Editor::commit(String::new())));
        typed.then_some(before)
    }

    /// The proposal is selected, so that typing takes its place.
    pub fn take(&mut self, preview: Preview) {
        // Nor is it put where one talks: it would take the place of that.
        let empty = self.text.field.value.is_empty() && self.text.field.composing.is_empty() && !crate::app::voice::fields::hears(&self.text);
        if !self.written && empty && !preview.message.is_empty() {
            self.text = Editor::commit(preview.message.clone());
            // The words of the last commit are corrected, not replaced.
            if !self.amend {
                self.text.select_all();
            }
        }
        self.preview = Some(preview);
    }

    pub fn edited(&mut self) {
        self.written = true;
        (self.problem, self.refused) = (None, None);
    }

    /// What is kept once the form is put away.
    pub fn draft(self) -> Option<Editor> {
        self.words().is_some().then_some(self.text)
    }

    /// What the user wrote for the next commit, if anything: not the words
    /// of an amend.
    pub fn words(&self) -> Option<&Editor> {
        (self.written && !self.text.field.value.trim().is_empty() && !self.amend).then_some(&self.text)
    }

    /// What the commit is of, since 0.31: what is staged, as the person
    /// staged it in the panel or with `git add`. The paths of the files the
    /// message is written for.
    pub fn named(&self, rows: &[Row]) -> Vec<String> {
        rows.iter().filter(|row| row.staged && row.status != 'U').flat_map(Row::paths).map(str::to_owned).collect()
    }

    pub fn count(&self, rows: &[Row]) -> usize {
        rows.iter().filter(|row| row.staged && row.status != 'U').count()
    }

    /// Whether the commit can go: something staged, or an amend's message,
    /// and no word still being composed. An empty message the agent writes.
    pub fn ready(&self, rows: &[Row]) -> bool {
        (self.amend || self.count(rows) > 0) && self.text.field.composing.is_empty()
    }
}
