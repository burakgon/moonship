//! What stands beside the page new work is written on. The page belongs to
//! its project: the list lights the project's row, the strip keeps the
//! project's tabs, with one for the page after them, and the panel has the
//! project's changes and files.
use super::*;
use crate::app::projects::{Repository, Workspace};
use crate::review::files::Call;

/// The page, as the list, the strip and the panel see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The row it is of: its project's own folder, or the work whose folder
    /// was chosen on it. None while it has no project.
    pub of: Option<String>,
    /// A file, a diff or a pull request of the project is in front of it.
    pub behind: bool,
}

/// Where files are read: in the folder a Terminal works in, or in a saved
/// workspace's own, where no Terminal stands in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stand {
    /// None is 0.
    pub terminal: u32,
    pub workspace: Option<String>,
    pub folder: String,
}

impl Stand {
    /// What its computer is asked for its files by.
    pub fn call(&self) -> Call {
        self.workspace.as_deref().and_then(Call::workspace).unwrap_or_else(|| Call::list(self.terminal, &self.folder))
    }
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
    /// shows, or the one new work is written for. Never one that is in
    /// another window, where that is written for its folder here.
    pub(super) fn shows(&self, workspace: &str) -> bool {
        match &self.new_work {
            Some(page) => page.of.as_deref() == Some(workspace) && self.here(workspace),
            None => self.selection().and_then(|id| self.workspace_id(id)) == Some(workspace),
        }
    }

    /// Whether a workspace itself is in front, and none of its Terminals:
    /// where new work is written for its folder, and in a window of its own
    /// with no Terminal open.
    fn bare(&self) -> bool {
        self.new_work.is_some() || self.focus().is_none() && self.held_workspace().is_some()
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

    /// Where the files of the panel are read: in the folder of the Terminal
    /// keys go to; beside the page new work is written on in its project's
    /// own, through a Terminal that stands there, if one does.
    pub fn files_in_front(&self) -> Option<Stand> {
        if !self.bare() {
            return self.focus().map(|id| self.stands_at(id)).filter(|at| !at.folder.is_empty());
        }
        let ws = self.workspace_in_front()?;
        let through = ws.terminals.iter().copied().filter(|&id| self.works_in(id) == Some(ws.folder.as_str())).min();
        Some(through.map_or_else(|| Self::stands_in(ws), |id| self.stands_at(id)))
    }

    /// Where Terminal `id` works.
    pub fn stands_at(&self, id: u32) -> Stand {
        Stand { terminal: id, workspace: None, folder: self.works_in(id).unwrap_or_default().to_owned() }
    }

    /// A workspace's own folder, with no Terminal of it asked.
    pub fn stands_in(ws: &Workspace) -> Stand {
        Stand { terminal: 0, workspace: Some(ws.id.clone()), folder: ws.folder.clone() }
    }

    /// Another repository of a workspace, beside Terminal `id` of that, which
    /// need not stand in it.
    pub fn stands_with(id: u32, one: &Repository) -> Stand {
        Stand { terminal: id, workspace: Some(one.id.clone()), folder: one.folder.clone() }
    }

    /// The workspace of a place files are read in.
    pub fn workspace_at(&self, at: &Stand) -> Option<&Workspace> {
        match &at.workspace {
            Some(id) => self.projects.row_of(id),
            None => self.workspace_of(at.terminal),
        }
    }

    /// The repository of a place files are read in, by its name, where its
    /// workspace has several.
    pub fn repository_at(&self, at: &Stand) -> Option<&str> {
        let ws = self.workspace_at(at).filter(|ws| ws.several())?;
        let is = |one: &&Repository| at.workspace.as_ref().map_or(one.folder == at.folder, |id| one.id == *id);
        ws.repositories.iter().find(is).map(|one| one.name.as_str())
    }

    /// Whether files can still be read there: its Terminal works in that
    /// folder as before, or its workspace is still kept.
    pub fn stands(&self, at: &Stand) -> bool {
        match &at.workspace {
            Some(id) => self.keeps(id),
            None => self.has_terminal(at.terminal) && self.works_in(at.terminal).unwrap_or_default() == at.folder,
        }
    }

    /// The branch of the workspace in front, as far as its computer has
    /// told.
    pub fn branch_in_front(&self) -> Option<&str> {
        match self.bare() {
            true => self.workspace_in_front().filter(|_| self.projects.ready).map(|ws| ws.branch.as_str()),
            false => self.projects.branch(self.focus()?),
        }
    }

    /// Whether a file read there has its tab in the strip: beside a Terminal
    /// those of the folder it works in, and beside the page new work is
    /// written on those of its project; and at both those of the other
    /// repositories of the workspace in front.
    pub fn has_file(&self, at: &Stand) -> bool {
        if self.workspace_in_front().is_some_and(|ws| at.workspace.as_ref().is_some_and(|id| ws.another(id).is_some())) {
            return true;
        }
        match self.bare() {
            true => self.workspace_in_front().is_some_and(|ws| ws.folder == at.folder || self.projects.workspace(at.terminal).is_some_and(|of| of.id == ws.id)),
            false => self.focus().and_then(|id| self.works_in(id)) == Some(at.folder.as_str()),
        }
    }

    /// The workspace another tab opens in, as far as its computer has told.
    pub fn tabs_go_to(&self) -> Option<&Workspace> {
        let ws = match &self.new_work {
            Some(_) => self.workspace_in_front(),
            None => self.focus().map_or_else(|| self.held_workspace(), |id| self.projects.workspace(id)),
        };
        ws.filter(|_| self.projects.ready)
    }
}
