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

    pub(super) fn unsent(&self) -> bool {
        self.chats.drafts().next().is_some() || self.message_unsent()
    }

    fn message_unsent(&self) -> bool {
        self.renaming.as_ref().is_some_and(|p| p.message.is_some() && !p.draft.field.value.is_empty())
    }

    // Show the address the user can type into Search. Never put draft text
    // in a confirmation or a control description.
    pub(super) fn draft_location(&self) -> Option<String> {
        if self.message_unsent() {
            return None;
        }
        let mut entries = self.chats.drafts();
        let (computer, id) = entries.next()?;
        entries
            .next()
            .is_none()
            .then(|| format!("Find “{} #{id}” in Search.", computer.name()))
    }
}
