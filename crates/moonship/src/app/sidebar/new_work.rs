//! What stands beside the page new work is written on. The page belongs to
//! its project: the list lights the project's row, the strip keeps the
//! project's tabs, with one for the page after them, and the panel has the
//! project's changes and files.
use super::*;
use crate::app::projects::Workspace;

/// The page, as the list, the strip and the panel see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The row it is of: its project's own folder, or the work whose folder
    /// was chosen on it. None while it has no project.
    pub of: Option<String>,
    /// A file, a diff or a pull request of the project is in front of it.
    pub behind: bool,
}

impl Bar {
    /// Puts the page new work is written on in the Main area, or takes it
    /// away. The Terminals behind it keep their size meanwhile. Whether that
    /// changes what shows.
    pub fn show_new_work(&mut self, page: Option<Page>) -> bool {
        if self.new_work == page {
            return false;
        }
        if self.new_work.is_none() != page.is_none() {
            // It begins without the panel, and leaves it as it was.
            (self.page_panel, self.panel_peeking) = (false, false);
            self.docked_behind = self.documents.iter().find(|document| document.active).and_then(|document| document.split).filter(|_| page.is_some());
        }
        let of = |page: &Option<Page>| page.as_ref().map(|page| page.of.clone());
        self.list.reveal |= of(&self.new_work) != of(&page);
        self.new_work = page;
        self.lay_out(self.size, self.scale);
        true
    }

    /// Whether a workspace is the one in front: that of what the Main area
    /// shows, or the one new work is written for.
    pub(super) fn shows(&self, workspace: &str) -> bool {
        match &self.new_work {
            Some(page) => page.of.as_deref() == Some(workspace),
            None => self.selection().and_then(|id| self.workspace_id(id)) == Some(workspace),
        }
    }

    /// The Terminal the workspace in front is looked at from: the one keys
    /// go to; beside the page new work is written on, the project's used
    /// last, where one of it is open.
    pub fn terminal_in_front(&self) -> Option<u32> {
        match &self.new_work {
            Some(_) => self.workspace_terminal(self.workspace_in_front()?),
            None => self.focus(),
        }
    }

    /// Whether a file read through Terminal `id`, in `folder`, has its tab
    /// in the strip: beside a Terminal those of the folder it works in, and
    /// beside the page new work is written on those of its project.
    pub fn has_file(&self, id: u32, folder: &str) -> bool {
        match &self.new_work {
            Some(_) => self.workspace_in_front().is_some_and(|ws| ws.folder == folder || self.projects.workspace(id).is_some_and(|of| of.id == ws.id)),
            None => self.focus().and_then(|id| self.works_in(id)) == Some(folder),
        }
    }

    /// The workspace another tab opens in, as far as its computer has told.
    pub fn tabs_go_to(&self) -> Option<&Workspace> {
        let ws = match &self.new_work {
            Some(_) => self.workspace_in_front(),
            None => self.focus().and_then(|id| self.projects.workspace(id)),
        };
        ws.filter(|_| self.projects.ready)
    }
}
