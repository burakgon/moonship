//! Words on their way from a review, a file, a failed action or a pull
//! request to an Agent. Its Terminal comes to the front, and they go in as
//! a paste once its screen is there; one shown as a chat has them in its
//! message field. Return stays the user's: they read what they send, and a
//! permission question is never answered by accident.
use super::*;
use crate::app::changes::Origin;
use crate::app::files::notes::InMessage;
use pane::{Input, Subscription};

#[derive(Debug, Clone)]
pub(super) struct Words {
    pub text: String,
    /// The review whose notes these are: it keeps them until they are in.
    pub notes: Option<Origin>,
    /// The notes on lines of files these hold, as they were when Send was
    /// pressed, likewise.
    pub files: Option<InMessage>,
}

/// What words for an Agent take with them once they are in its prompt or
/// its field, and not before: the notes of a diff, and notes on lines of
/// files. Several words held for one Agent on its way take all theirs.
#[derive(Debug, Clone, Default)]
pub(super) struct Given {
    pub diff: Vec<Origin>,
    pub files: Vec<InMessage>,
}

impl Words {
    pub(super) fn given(&self) -> Given {
        Given { diff: self.notes.iter().cloned().collect(), files: self.files.iter().cloned().collect() }
    }
}

impl Given {
    /// What other words for the same Agent on its way take, too.
    pub(super) fn add(&mut self, more: Given) {
        self.diff.extend(more.diff);
        self.files.extend(more.files);
    }
}

impl Viewer {
    /// The Agents that work in the workspace of Terminal `id`, the last
    /// looked at first, and whether each waits for the user: those that
    /// tell their status, and an agent in its own program that tells none,
    /// as a Codex typed in its shell (0.29).
    pub(super) fn agents_beside(&self, id: u32) -> Vec<(u32, bool)> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let mut here = bar.projects.workspace(id).map_or_else(|| vec![id], |ws| ws.terminals.clone());
        bar.projects.latest_first(&mut here);
        here.into_iter()
            .filter_map(|id| {
                let facts = bar.terminal_facts(id)?;
                runs(facts).then(|| (id, facts.attention_status() == "blocked"))
            })
            .collect()
    }

    /// The Agents of the other workspaces in the folder of Terminal `id`'s,
    /// the last looked at first: what words say of its files is the same
    /// for them (0.29).
    fn agents_sharing(&self, id: u32) -> Vec<u32> {
        let Some(bar) = &self.bar else { return Vec::new() };
        let Some(ws) = bar.projects.workspace(id).filter(|ws| !ws.folder.is_empty()) else { return Vec::new() };
        let others = bar.projects.workspaces.iter().filter(|other| other.id != ws.id && other.folder == ws.folder);
        let mut there: Vec<u32> = others.flat_map(|other| other.terminals.iter().copied()).collect();
        bar.projects.latest_first(&mut there);
        there.retain(|&id| bar.terminal_facts(id).is_some_and(runs));
        there
    }

    /// What the one Agent that words would go to is called.
    pub(super) fn agent_here(&self) -> Option<String> {
        let bar = self.bar.as_ref()?;
        let &[(id, _)] = self.agents_beside(bar.focus()?).as_slice() else { return None };
        let known = bar.terminal_facts(id).and_then(|facts| agents::Agent::offered(facts.agent()));
        Some(known.map_or_else(|| bar.name(id).into_owned(), |agent| agent.title().to_owned()))
    }

    /// Gives words to the Agent of this workspace, or asks which: one of
    /// several, of those of the workspaces in its folder after its own, or
    /// a new one where none runs.
    pub(super) fn ask_agent(&mut self, view: View, id: u32, words: Words) {
        match self.agents_beside(id).as_slice() {
            &[(agent, _)] => self.hand(view, agent, words),
            agents => {
                let mut agents: Vec<u32> = agents.iter().map(|&(id, _)| id).collect();
                agents.extend(self.agents_sharing(id));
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
        // A chat has them in its field, as a paste there; what they hold
        // leaves only once they are in. One not ready yet takes them once
        // it is (`settle_opening`).
        if self.bar.as_ref().is_some_and(|bar| self.talks.shows(&self.connection, bar, id) == Some(true)) && self.talks.ready(&self.connection, id) {
            let given = words.given();
            match self.talks.paste_now(&self.connection, id, words.text) {
                Ok(()) => self.handed(view, given),
                Err(why) => self.opening_failed(view, why.words()),
            }
            return;
        }
        self.go_to_opened(view, "the agent".into(), id);
        self.opening_for_running_agent();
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
        // Only notes that are there go, and only they leave once sent: with
        // none on files, the message holds the diff's alone.
        let files = files.and_then(InMessage::waiting);
        let notes = files.as_ref().map(|m| m.notes.clone()).unwrap_or_default();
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

    /// They are in the prompt: the review can let go of its notes, wherever
    /// it is: closed, behind, or in front again.
    pub(super) fn words_given(&mut self, origin: &Origin) {
        // Read from their kept file only where no review here holds them.
        if self.changes.iter().chain(self.editors.reviews()).any(|changes| origin.is(changes)) {
            self.notebooks.given(origin);
        } else {
            self.notebooks.give(origin);
        }
        self.editors.given(origin);
        if let Some(changes) = self.changes.as_mut().filter(|changes| origin.is(changes)) {
            changes.give_notes();
            changes.keep_notes();
        }
    }

    /// The diff's notes given last come back where they were.
    pub(super) fn words_taken_back(&mut self, origin: &Origin) {
        self.notebooks.bring_back(origin);
        self.editors.bring_back(origin);
        if let Some(changes) = self.changes.as_mut().filter(|changes| origin.is(changes)) {
            changes.bring_back_notes();
        }
    }

    /// Every write of words for an Agent into its Terminal goes through
    /// here, at once or once "Paste several lines?" is answered: what they
    /// take with them leaves only once they are in. Nothing here asks which
    /// program holds the Terminal's foreground: the words go on the
    /// person's press, with the Terminal in front; they are pasted and never
    /// sent; several lines without bracketed paste are asked about first;
    /// and words held for an agent that starts wait for its status and for
    /// bracketed paste. An agent stopped with Ctrl-Z leaves its shell in
    /// front, and the words then stand on the shell's line, unsent, for the
    /// person to see. (`agent_in_front` is the Core's, for words that go by
    /// themselves, as a chat's follower's; the window cannot ask it.)
    pub(super) fn write_words_for_agent(&mut self, view: View, index: usize, inputs: Vec<Input>, approved: Option<Subscription>, given: Given) {
        if inputs.iter().any(Input::multiline_paste) {
            if self.paste_batch(view, index, inputs, approved, Some(given.clone())) {
                self.handed(view, given);
            }
            return;
        }
        let Some(pane) = self.panes.get_mut(index) else { return };
        for input in inputs {
            pane.queue(input);
        }
        self.handed(view, given);
    }
}

/// Whether a Terminal's facts are of an Agent that runs and can be given
/// words: one that tells its status, or one in its own program that tells
/// none, as a Codex typed in its shell; not a consultation, nor one its
/// shell holds stopped, whose words would go to the shell's prompt.
fn runs(facts: &wire::Facts) -> bool {
    let agent = !facts.status.is_empty() || agents::Agent::offered(facts.agent()).is_some();
    agent && facts.exited.is_none() && !facts.conversation && !facts.stopped()
}
