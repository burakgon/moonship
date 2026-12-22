//! A sent turn lives in the Core. Its unsent successor belongs to this
//! window, even when its tab or computer is in the background. Keep the
//! draft private and ask before the last step of a normal quit.
use super::*;

impl Viewer {
    pub(super) fn unsaved_files(&self) -> bool {
        self.editors.unsaved()
            || self
                .files
                .as_deref()
                .is_some_and(super::super::files::Files::unsaved)
    }

    /// How many open files of a folder have changes that are not saved.
    pub(super) fn unsaved_in(&self, folder: &str) -> usize {
        let front = self.files.as_deref().into_iter();
        front.chain(self.editors.files()).filter(|file| file.connection.same(&self.connection) && file.folder == folder && file.unsaved()).count()
    }

    /// What was open of a folder that is gone.
    pub(super) fn forget_documents(&mut self, route: &Connection, folder: &str) {
        self.files.take_if(|file| file.connection.same(route) && file.folder == folder);
        self.changes.take_if(|changes| changes.connection.same(route) && changes.home.folder == folder);
        self.editors.forget(route, folder);
    }

    pub(super) fn unsent(&self) -> bool {
        self.chats.drafts().next().is_some()
    }

    /// Whether something written on the Issues page is not sent, with the
    /// page open or gone: it is kept until then, in this window alone.
    pub(super) fn unsent_issues(&self) -> bool {
        self.issues_unsent(|_, _| true)
    }

    /// The same, of the projects in the Sidebar: what is kept for one that
    /// left it is on no page to be sent from, and would hold an update up
    /// for good.
    pub(super) fn unsent_issues_listed(&self) -> bool {
        self.issues_unsent(|computer, root| self.has(computer, |bar| root.is_empty() || bar.projects.saved().any(|ws| ws.root == root)))
    }

    /// Whether something written on the page of a pull request is not sent,
    /// with the page in front, behind its tab or closed a while ago.
    pub(super) fn unsent_pulls(&self) -> bool {
        self.pulls_unsent(|_, _| true)
    }

    /// The same, of the workspaces still there.
    pub(super) fn unsent_pulls_listed(&self) -> bool {
        self.pulls_unsent(|computer, workspace| self.has(computer, |bar| bar.keeps(workspace)))
    }

    fn pulls_unsent(&self, of: impl Fn(&str, &str) -> bool) -> bool {
        self.pull_page.iter().chain(&self.pull_pages).any(|page| page.unsent() && of(page.connection.name(), &page.id))
    }

    /// Whether a new task is written and not made, in the form or left for
    /// New Task to bring back.
    pub(super) fn unmade_tasks(&self) -> bool {
        self.tasks_unmade(|_| true)
    }

    /// The same, of the computers still in the list.
    pub(super) fn unmade_tasks_listed(&self) -> bool {
        self.tasks_unmade(|computer| self.has(computer, |_| true))
    }

    fn tasks_unmade(&self, of: impl Fn(&str) -> bool) -> bool {
        self.tasks_page.as_ref().is_some_and(|page| page.unmade()) || crate::app::tasks_page::unmade(of)
    }

    /// Whether a computer is there and its list has what `has` looks for.
    fn has(&self, computer: &str, has: impl Fn(&Bar) -> bool) -> bool {
        if computer == self.connection.name() {
            return self.bar.as_ref().is_some_and(has);
        }
        self.fleet.every_bar().any(|(name, _, bar, _)| name == computer && has(bar))
    }

    fn issues_unsent(&self, of: impl Fn(&str, &str) -> bool) -> bool {
        self.issues_page.as_ref().is_some_and(|page| page.unsent()) || crate::app::issues_page::keeps(of)
    }

    // Show the address the user can type into Search. Never put draft text
    // in a confirmation or a control description.
    pub(super) fn draft_location(&self) -> Option<String> {
        let mut entries = self.chats.drafts();
        let (computer, id) = entries.next()?;
        entries
            .next()
            .is_none()
            .then(|| format!("Find “{} #{id}” in Search.", computer.name()))
    }
}
