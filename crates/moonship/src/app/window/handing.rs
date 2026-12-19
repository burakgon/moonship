//! Words on their way from a review, a file, a failed action or a pull
//! request to an Agent. Its Terminal comes to the front, and they go in as
//! a paste once its screen is there; one shown as a chat has them in its
//! message field. Return stays the user's: they read what they send, and a
//! permission question is never answered by accident.
use super::*;
use crate::app::changes::Origin;

#[derive(Debug, Clone)]
pub(super) struct Words {
    pub text: String,
    /// The review whose notes these are: it keeps them until they are in.
    pub notes: Option<Origin>,
    /// Where the notes on lines of files these hold are kept, likewise.
    pub files: Option<std::path::PathBuf>,
}

impl Viewer {
    /// The Agents that work in the workspace of Terminal `id`, the last
    /// looked at first, and whether each waits for the user.
    pub(super) fn agents_beside(&self, id: u32) -> Vec<(u32, bool)> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let mut here = bar.projects.workspace(id).map_or_else(|| vec![id], |ws| ws.terminals.clone());
        bar.projects.latest_first(&mut here);
        here.into_iter()
            .filter_map(|id| {
                let facts = bar.terminal_facts(id)?;
                let runs = !facts.status.is_empty() && facts.exited.is_none() && !facts.conversation;
                runs.then(|| (id, facts.attention_status() == "blocked"))
            })
            .collect()
    }

    /// What the one Agent that words would go to is called.
    pub(super) fn agent_here(&self) -> Option<String> {
        let bar = self.bar.as_ref()?;
        let &[(id, _)] = self.agents_beside(bar.focus()?).as_slice() else { return None };
        let known = bar.terminal_facts(id).and_then(|facts| agents::Agent::named(facts.app()));
        Some(known.map_or_else(|| bar.name(id).into_owned(), |agent| agent.title().to_owned()))
    }

    /// Gives words to the Agent of this workspace, or asks which: one of
    /// several, or a new one where none runs.
    pub(super) fn ask_agent(&mut self, view: View, id: u32, words: Words) {
        match self.agents_beside(id).as_slice() {
            &[(agent, _)] => self.hand(view, agent, words),
            agents => {
                let agents: Vec<u32> = agents.iter().map(|&(id, _)| id).collect();
                if !self.offer_agents(view, &agents, &words) {
                    self.opening_failed(view, "No coding agent on this computer. Help → Set Up Agents… says how to add one.");
                }
            }
        }
    }

    pub(super) fn hand(&mut self, view: View, id: u32, words: Words) {
        let Some(facts) = self.bar.as_ref().and_then(|bar| bar.terminal_facts(id)) else { return };
        let blocked = facts.attention_status() == "blocked";
        self.set_aside();
        self.leave_document();
        self.look_at(view, id);
        if blocked {
            self.opening_failed(view, "Answer the agent first, then send this again.");
            return;
        }
        if self.bar.as_ref().is_some_and(|bar| self.talks.shows(&self.connection, bar, id) == Some(true)) {
            if let Some(origin) = &words.notes {
                self.words_given(origin);
            }
            self.talks.paste(&self.connection, id, words.text);
            // In its field: the notes on files went with it.
            if let Some(place) = words.files {
                self.file_notes_sent(view, place);
            }
            return;
        }
        self.go_to_opened(view, "the agent".into(), id);
        self.hold_words(view, words);
    }

    /// A new Agent, in the form the settings say: one that starts as a chat
    /// has the words in its field once its program says it is one, as a
    /// paste (`settle_opening`); one in a Terminal at its prompt.
    pub(super) fn hand_to_new(&mut self, view: View, agent: agents::Agent, words: Words) {
        self.set_aside();
        self.open_agent(view, agent);
        self.hold_words(view, words);
    }

    /// The notes that wait for the workspace of Terminal `id`, on lines of
    /// files and on its diff, for an Agent in one message.
    pub(super) fn send_notes(&mut self, view: View, id: u32, connection: crate::app::connection::Connection, files: Option<std::path::PathBuf>) {
        let origin = self.bar.as_ref().and_then(|bar| crate::app::changes::Home::of(bar, id, false)).map(|home| Origin::of(home.workspace, id, connection));
        let diff = origin.as_ref().and_then(|origin| crate::app::changes::waiting(origin, self.changes.iter().chain(self.editors.reviews()), &self.notebooks));
        let diff = match diff.transpose() {
            Ok(diff) => diff,
            Err(reason) => return self.opening_failed(view, reason),
        };
        let notes = files.as_deref().map(crate::app::files::notes::waiting).unwrap_or_default();
        match crate::app::files::notes::bundle(diff.clone(), &notes) {
            Ok(text) => self.ask_agent(view, id, Words { text, notes: origin.filter(|_| diff.is_some()), files }),
            Err(reason) => self.opening_failed(view, reason),
        }
    }

    /// How many of the diff's notes wait for the workspace of Terminal
    /// `id`: told to the file in front now and then.
    pub(super) fn count_diff_notes(&mut self) {
        let Some(f) = self.files.as_deref().filter(|f| f.diff_notes_due()) else { return };
        let (id, connection) = (f.id, f.connection.clone());
        let origin = self.bar.as_ref().and_then(|bar| crate::app::changes::Home::of(bar, id, false)).map(|home| Origin::of(home.workspace, id, connection));
        let count = origin.map_or(0, |origin| crate::app::changes::waiting_count(&origin, self.changes.iter().chain(self.editors.reviews()), &self.notebooks));
        if let Some(f) = self.files.as_deref_mut() {
            f.set_diff_notes(count);
        }
    }

    /// They are in the prompt: the review can let go of its notes.
    pub(super) fn words_given(&mut self, origin: &Origin) {
        self.notebooks.given(origin);
        self.editors.given(origin);
    }
}
