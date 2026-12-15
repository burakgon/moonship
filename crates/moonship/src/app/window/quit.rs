//! A sent turn lives in the Core. Its unsent successor belongs to this
//! window, even when its tab or computer is in the background. Keep the
//! draft private and ask before the last step of a normal quit.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Drafts {
    Conversations,
    Bots,
    Both,
}

impl Viewer {
    pub(super) fn unsaved_files(&self) -> bool {
        self.editors.unsaved()
            || self
                .files
                .as_deref()
                .is_some_and(super::super::files::Files::unsaved)
    }

    pub(super) fn unsent(&self) -> Option<Drafts> {
        let agent = self.chats.drafts().next().is_some() || self.other_agent_drafts();
        let bots = self.pages.has_bot_drafts() || self.fleet.has_bot_drafts();
        match (agent, bots) {
            (true, true) => Some(Drafts::Both),
            (true, false) => Some(Drafts::Conversations),
            (false, true) => Some(Drafts::Bots),
            _ => None,
        }
    }

    fn other_agent_drafts(&self) -> bool {
        self.inbox.as_ref().is_some_and(Inbox::retain_drafts)
            || self
                .renaming
                .as_ref()
                .is_some_and(|p| p.message.is_some() && !p.draft.field.value.is_empty())
    }

    // Show the address the user can type into Quick open. Never put
    // draft text in a confirmation or a control description.
    pub(super) fn draft_location(&self, drafts: Drafts) -> Option<String> {
        if drafts != Drafts::Conversations || self.other_agent_drafts() {
            return None;
        }
        let mut entries = self.chats.drafts();
        let (computer, id) = entries.next()?;
        entries
            .next()
            .is_none()
            .then(|| format!("Find “{} #{id}” in Quick open.", computer.name()))
    }
}
