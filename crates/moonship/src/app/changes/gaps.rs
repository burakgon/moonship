//! Gaps under lines: rows of their own that push the code under them down
//! and cover nothing. The page lays them out; what is in them is drawn by
//! whoever fills them: the notes on lines (`notes.rs`), or a filler given
//! to the page, as a pull request's review comments.
use super::{Outcome, diff::Diff};
use crate::app::{renderer::Mark, sidebar::Rect, theme::Theme};
use crate::review::File;
use desktop::window::{Event, View};

/// Who fills a gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// The notes on lines of the page itself.
    Notes,
    /// The filler given to the page.
    Filler,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gap {
    /// The filler's own, stable across frames.
    pub key: u64,
    pub who: Who,
    /// The line of the file's diff the gap stands under: an index in
    /// `Diff::lines`.
    pub after: u32,
    /// In points.
    pub height: f64,
}

/// Lines chosen for a gap to open under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub path: String,
    /// Indexes in the file's `Diff::lines`.
    pub first: u32,
    pub last: u32,
    /// The lines as the page shows them, each with its mark.
    pub quote: String,
    /// The file's own line numbers, of the side the last line is on, and
    /// whether that is the side before the change.
    pub numbers: (u32, u32),
    pub old: bool,
}

/// Whoever fills gaps under lines, other than the notes: the page asks it
/// at each layout and draws each gap's rectangle through it.
pub trait Filler {
    /// The gaps under lines of `file`, whose diff is `diff`.
    fn gaps(&self, file: &File, diff: &Diff) -> Vec<Gap>;
    /// The file was read again, where `before` was shown: what follows lines
    /// goes along with them.
    fn settle(&mut self, _file: &File, _before: Option<&Diff>, _diff: &Diff) {}
    /// A gap is asked for under chosen lines; whether one opened.
    fn open(&mut self, _chosen: Chosen) -> bool {
        false
    }
    /// Draws the gap `key` at `at`, of which only `clip` is in sight; gives
    /// back where the caret is while it has the keys.
    #[allow(clippy::too_many_arguments)]
    fn draw(&self, key: u64, at: Rect, clip: Rect, scale: f64, theme: &Theme, keys: bool, marks: &mut Vec<Mark<'static>>, words: Option<&mut String>) -> Option<Rect>;
    /// An event in the gap `key` (a press in it), or any key while it is
    /// `typing`.
    fn input(&mut self, view: View, key: u64, at: Rect, event: &Event, scale: f64) -> Option<Outcome>;
    fn typing(&self) -> bool {
        false
    }
}

/// The diff page as the window and a pull request's Files tab use it: what
/// else it draws for a page that is not a source of the workspace's own.
pub struct Given {
    /// What the head says the page is of: no source menu goes with it.
    pub title: String,
    #[allow(dead_code, reason = "the page is made of them once, as given")]
    pub patches: Vec<crate::review::Patch>,
    /// Viewed ticks on the files' heads, where given.
    pub viewed: Option<Viewed>,
    /// A "+" on a line opens a review comment, not a note.
    pub comments: bool,
    pub filler: Option<Box<dyn Filler>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Viewed {
    pub files: std::collections::BTreeSet<String>,
    pub changed_since: std::collections::BTreeSet<String>,
}
