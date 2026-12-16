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
