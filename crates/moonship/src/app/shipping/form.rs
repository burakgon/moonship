//! A commit while it is written: its message, and the files that go in it.
use super::state::{Preview, Row};
use crate::app::multiline::Editor;
use std::collections::HashSet;

#[derive(Debug)]
pub struct Form {
    pub text: Editor,
    /// Whether the user wrote any of it. Until then a proposal can come.
    written: bool,
    /// Something is staged and something is not: whoever staged it meant
    /// just that, down to single lines.
    staged: bool,
    /// The files whose box the user turned from how it was at first.
    turned: HashSet<String>,
    pub preview: Option<Preview>,
    pub problem: Option<String>,
    /// What a hook said when it refused this commit, for the agent.
    pub refused: Option<String>,
    /// It amends the last commit: its message comes along, and only what
    /// is ticked goes in, staged files ticked at first.
    pub amend: bool,
    /// It is pushed once it is made.
    pub push: bool,
}

impl Form {
    /// With what was written before, if anything was.
    pub fn open(rows: &[Row], draft: Option<Editor>) -> Self {
        Self {
            written: draft.is_some(),
            text: draft.unwrap_or_else(|| Editor::commit(String::new())),
            staged: rows.iter().any(|row| row.staged) && rows.iter().any(|row| row.unstaged),
            turned: HashSet::new(),
            preview: None,
            problem: None,
            refused: None,
            amend: false,
            push: false,
        }
    }

    /// For the last commit, which has words already.
    pub fn amending(rows: &[Row]) -> Self {
        Self { amend: true, ..Self::open(rows, None) }
    }

    /// The proposal is selected, so that typing takes its place.
    pub fn take(&mut self, preview: Preview) {
        if !self.written && self.text.field.value.is_empty() && self.text.field.composing.is_empty() && !preview.message.is_empty() {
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
        (self.written && !self.text.field.value.trim().is_empty() && !self.amend).then_some(self.text)
    }

    pub fn chosen(&self, row: &Row) -> bool {
        let first = if self.amend { row.staged } else { !self.staged || row.staged };
        first != self.turned.contains(&row.path)
    }

    pub fn turn(&mut self, row: &Row) {
        (self.problem, self.refused) = (None, None);
        if !self.turned.remove(&row.path) {
            self.turned.insert(row.path.clone());
        }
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
