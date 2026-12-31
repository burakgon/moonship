//! What stands beside the page new work is written on. The page belongs to
//! its project: the list lights the project's row, the strip keeps the
//! project's tabs, with one for the page after them, and the panel has the
//! project's changes and files.
use super::*;
use crate::app::projects::{Repository, Workspace, plain, way};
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

    /// When a person last wrote in the project at `root`, as its computer
    /// tells it; of one that does not tell that, when something of it was
    /// looked at last.
    pub fn written_in(&self, root: &str) -> u64 {
        use crate::rows::{Place, Row};
        if self.sidebar.tells_wrote {
            return self.sidebar.wrote.iter().find(|one| one.kind == Place::Project && one.key == root).map_or(0, |one| one.wrote);
        }
        let rows = |ws: &Workspace| std::iter::once(Row::Workspace(ws.id.clone())).chain(ws.terminals.iter().map(|&id| Row::Terminal(id))).collect::<Vec<_>>();
        self.projects.saved().filter(|ws| ws.root == root).flat_map(rows).filter_map(|row| self.sidebar.list.touched(&row)).max().unwrap_or(0)
    }

    /// The conversation a person last wrote in, by its computer and its
    /// Terminal: `List::last_written`.
    pub fn last_written(&self) -> Option<(&str, u32)> {
        self.list.last_written()
    }

    /// The project of what is in front, by its folder: none for what is in
    /// no project.
    pub fn project_in_front(&self) -> Option<&str> {
        let ws = self.projects.workspace(self.sidebar.helpers.root(self.focus()?))?;
        (!ws.temp).then_some(ws.root.as_str())
    }

    /// A list made up for a test tells when one wrote in a project.
    #[cfg(test)]
    pub fn tell_wrote(&mut self, root: &str, wrote: u64) {
        self.sidebar.tells_wrote = true;
        self.sidebar.wrote.push(crate::rows::Wrote { kind: crate::rows::Place::Project, key: root.to_owned(), wrote, looked: 0 });
    }

    /// Whether the main window offers the project at `root` for new work by
    /// itself: one with a window of its own has its page there.
    pub fn offers_work_in(&self, root: &str) -> bool {
        *self.window_of_project(root) == Holds::Everything && !self.projects.archived(root)
    }

    /// Whether a workspace is the one in front: that of the session in front,
    /// also while its project's browser is, or the one new work is written for.
    /// Never one that is in another window, where that is written for its
    /// folder here.
    pub(super) fn shows(&self, workspace: &str) -> bool {
        match &self.new_work {
            Some(page) => page.of.as_deref() == Some(workspace) && self.here(workspace),
            None => self.session_in_front().and_then(|id| self.workspace_id(id)) == Some(workspace),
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

    /// The workspace a place is in, where its files go by repository and the
    /// place is in one of those or beside them: a Terminal goes where its
    /// shell goes.
    fn parted_at(&self, at: &Stand) -> Option<&Workspace> {
        let folder = std::path::Path::new(&at.folder);
        self.workspace_at(at).filter(|ws| ws.by_repository() && ws.folders().any(|of| folder.starts_with(of)))
    }

    /// What the tree of files is of: the place the files of the panel are read
    /// in, or of a workspace whose files go by repository all of it, wherever
    /// in it the Terminal works.
    pub fn tree_in_front(&self) -> Option<Stand> {
        let at = self.files_in_front()?;
        Some(match self.parted_at(&at) {
            Some(ws) => Stand { terminal: at.terminal, ..Self::stands_in(ws) },
            None => at,
        })
    }

    /// The repositories the tree of files at a place is of, where its files go
    /// by them.
    pub fn repositories_at(&self, at: &Stand) -> &[Repository] {
        at.workspace.as_ref().and_then(|id| self.projects.find(id)).map_or(&[], |ws| &ws.repositories)
    }

    /// The folders the files of Terminal `id` are found in, the one it works
    /// in first: of a workspace whose files go by repository each of those,
    /// and its own folder where they lie in it.
    pub fn folders_of(&self, id: u32) -> Vec<(Option<&Repository>, Stand)> {
        self.folders_from(self.stands_at(id))
    }

    fn folders_from(&self, at: Stand) -> Vec<(Option<&Repository>, Stand)> {
        let Some(ws) = self.parted_at(&at) else { return vec![(None, at)] };
        let mut all: Vec<_> = ws.repositories.iter().filter(|one| !one.missing).map(|one| (Some(one), Self::stands_with(at.terminal, one))).collect();
        if !ws.repositories.iter().any(|one| one.folder == ws.folder) {
            all.push((None, Stand { terminal: at.terminal, ..Self::stands_in(ws) }));
        }
        let folder = std::path::Path::new(&at.folder);
        let own = all.iter().enumerate().filter(|(_, (_, of))| folder.starts_with(&of.folder)).max_by_key(|(_, (_, of))| of.folder.len()).map(|(n, _)| n);
        let Some(own) = own else { return vec![(None, at)] };
        all[..=own].rotate_right(1);
        all
    }

    /// The other folders an agent that works in `folder` can name files of, in
    /// the workspace of its Terminal `id`: the way to each from there, and what
    /// lists its files.
    pub fn folders_beside(&self, id: u32, folder: &str) -> Vec<(String, Call)> {
        self.stands_beside(id, folder).map(|at| (way(folder, &at.folder), at.call())).collect()
    }

    /// The same folders themselves: files in them open here.
    pub fn stands_beside(&self, id: u32, folder: &str) -> impl Iterator<Item = Stand> {
        let all = self.folders_from(Stand { terminal: id, workspace: None, folder: folder.to_owned() });
        all.into_iter().skip(1).map(|(_, at)| at)
    }

    /// Where the file is read that is named from a place files are read in,
    /// or by its whole path, and its path there: in the innermost folder that
    /// has it of a workspace whose files go by repository.
    pub fn holds_file(&self, at: &Stand, named: &str) -> Option<(Stand, String)> {
        self.parted_at(at)?;
        let whole = if named.starts_with('~') { named.into() } else { plain(&std::path::Path::new(&at.folder).join(named)) };
        let whole = self.abbreviate(whole.to_str()?);
        let inside = |(_, of): (_, Stand)| {
            let path = std::path::Path::new(&whole).strip_prefix(self.abbreviate(&of.folder)).ok()?.to_str().filter(|path| !path.is_empty())?.to_owned();
            Some((of, path))
        };
        self.folders_from(at.clone()).into_iter().filter_map(inside).max_by_key(|(of, _)| of.folder.len())
    }

    /// The repository of a place files are read in, by its name, where the
    /// files of its workspace go by that.
    pub fn repository_at(&self, at: &Stand) -> Option<&str> {
        let ws = self.workspace_at(at).filter(|ws| ws.by_repository())?;
        let is = |one: &&Repository| at.workspace.as_ref().map_or(one.folder == at.folder, |id| one.id == *id);
        ws.repositories.iter().find(is).map(|one| one.name.as_str())
    }

    /// What a file read there stands under: its project, or its repository
    /// where the files go by that. None once that is gone: it is never what
    /// is in front since.
    pub fn called_at(&self, at: &Stand) -> Option<String> {
        if !self.stands(at) {
            return None;
        }
        let repository = self.repository_at(at).map(str::to_owned);
        repository.or_else(|| Some(self.projects.workspace(at.terminal)?.project.clone()))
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
    /// repositories of the workspace in front. One of a repository that was
    /// taken out of its project has none until that is back.
    pub fn has_file(&self, at: &Stand) -> bool {
        if at.workspace.as_ref().is_some_and(|id| self.projects.taken_out(id)) {
            return false;
        }
        if self.workspace_in_front().is_some_and(|ws| ws.by_repository() && at.workspace.as_ref().is_some_and(|id| ws.holds(id))) {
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
