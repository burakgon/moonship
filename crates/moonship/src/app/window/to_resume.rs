//! The conversations to go on with, for the chats in which nothing was said
//! yet (0.55): the computer in front is asked for them as such a chat comes
//! into sight, once for each, and the chat shows them under its field
//! (`talk/to_resume.rs`). One that is gone on with takes the place of the
//! chat, which held nothing.
use super::*;
use crate::app::{
    conversations::{Conversation, Conversations},
    new_workspace::recent,
    talk::to_resume::{Row, Untold, of_folder},
};

/// So long what a computer told of them holds for the next such chat.
const HOLDS: Duration = Duration::from_secs(20);

/// What the computer in front told of them last, and what was open there as
/// it was asked: with one of these closed its conversation is another to go
/// on with.
#[derive(Default)]
pub(super) struct ToResume(Option<(Conversations, Vec<u32>)>);

impl Viewer {
    /// Asks for them where a chat in sight is to show them, and hands them to
    /// it once they are told.
    pub(super) fn tend_to_resume(&mut self, view: View) {
        if let Some((told, _)) = &mut self.to_resume.0 {
            told.poll();
        }
        let route = self.connection.clone();
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.projects.ready) else { return };
        let untold = self.talks.untold(&route, bar);
        if untold.is_empty() {
            return;
        }
        let open = bar.ids();
        let holds = |(told, then): &(Conversations, Vec<u32>)| {
            told.route.same(&route) && then.iter().all(|id| open.contains(id)) && (told.waits() || told.asked.is_some_and(|asked| asked.elapsed() < HOLDS))
        };
        if !self.to_resume.0.as_ref().is_some_and(holds) {
            self.to_resume.0 = Some((self.read_conversations(view, &route), open));
        }
        let Some((told, _)) = self.to_resume.0.as_ref().filter(|(told, _)| !told.waits()) else { return };
        let Some(bar) = &self.bar else { return };
        let now = crate::app::new_tab::now();
        let rows = |of: &Untold| -> Vec<Row> {
            // Under a project's folder all is that project's; under one that
            // is nobody's is everything somebody has.
            let whole = bar.workspace_of(of.terminal).is_some_and(|ws| !ws.temp);
            let own = bar.profile_of(of.terminal).map(|profile| profile.id.as_str());
            of_folder(&told.rows, &of.agent, &of.folder, whole).into_iter().map(|c| Row { conversation: c.clone(), when: recent::when(bar, c, now, own) }).collect()
        };
        let rows: Vec<(u32, Vec<Row>)> = untold.iter().map(|of| (of.terminal, rows(of))).collect();
        for (terminal, rows) in rows {
            if self.talks.tell_to_resume(&route, terminal, rows) {
                view.request_frame();
            }
        }
    }

    /// One of them goes on from here, by whatever led to it: it is open now,
    /// and the next chat is not offered it from what was told before.
    pub(super) fn goes_on(&mut self, conversation: &Conversation) {
        if let Some((told, _)) = &mut self.to_resume.0 {
            told.rows.retain(|c| !c.is(conversation));
        }
    }

    /// The chat in front where nothing was said nor written, if a
    /// conversation of `folder` can take its place.
    pub(super) fn gives_its_place(&self, folder: &str) -> Option<u32> {
        let bar = self.bar.as_ref()?;
        let id = bar.selection().filter(|&id| self.talks.untouched(&self.connection, id))?;
        let its = &bar.workspace_of(id)?.folder;
        (folder == its || folder.strip_prefix(its.as_str()).is_some_and(|rest| rest.starts_with('/'))).then_some(id)
    }

    /// One of them, pressed under the field of the chat in Terminal `id`.
    pub(super) fn resume_in_place(&mut self, view: View, id: u32, conversation: Conversation) {
        if self.bar.as_ref().and_then(Bar::selection) != Some(id) {
            self.look_at(view, id);
        }
        let route = self.connection.clone();
        self.resume_conversation(view, route, conversation, Some(true));
    }
}
