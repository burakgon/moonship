//! Words on their way from a review, a file, a failed action or a pull
//! request to an Agent. Its Terminal comes to the front, and they go in as
//! a paste once its screen is there; one shown as a chat has them in its
//! message field. Return stays the user's: they read what they send, and a
//! permission question is never answered by accident.
use super::*;
use crate::app::changes::Origin;
use crate::app::line_notes::InMessage;
use pane::{Input, Subscription};

/// What is said where words are not given to an agent that asks something.
pub(super) const ANSWER_FIRST: &str = "Answer the agent first, then send this again.";

#[derive(Debug, Clone)]
pub(super) struct Words {
    pub text: String,
    /// The review whose notes these are: it keeps them until they are in.
    pub notes: Option<Origin>,
    /// The notes on lines of files these hold, as they were when Send was
    /// pressed, likewise: of each store they are from.
    pub files: Vec<InMessage>,
}

/// What words for an Agent take with them once they are in its prompt or
/// its field, and not before: the notes of a diff, and notes on lines of
/// files. Several words held for one Agent on its way take all theirs.
/// Where notes go: to the agent Send names, to another running one, to a
/// new one, or to the pasteboard (0.31).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotesTo {
    Named,
    Agent(u32),
    New(agents::Agent),
    Copy,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Given {
    pub diff: Vec<Origin>,
    pub files: Vec<InMessage>,
}

impl Words {
    pub(super) fn given(&self) -> Given {
        Given { diff: self.notes.iter().cloned().collect(), files: self.files.clone() }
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
    pub(super) fn agents_sharing(&self, id: u32) -> Vec<u32> {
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
        let &[(id, _)] = self.agents_beside(bar.terminal_in_front()?).as_slice() else { return None };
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
                    self.opening_failed(view, "No coding agent on this computer. Settings › Agents says how to add one.");
                }
            }
        }
    }

    /// Gives words to a running Agent. That of another workspace in the
    /// folder can be in another window: it has them there.
    pub(super) fn hand(&mut self, view: View, id: u32, words: Words) {
        let computer = self.connection.name().to_owned();
        if let Some(there) = self.window_with(&computer, id) {
            return self.lead(view, there, &computer, move |there, view| there.hand(view, id, words));
        }
        let Some(facts) = self.bar.as_ref().and_then(|bar| bar.terminal_facts(id)) else { return };
        let blocked = facts.attention_status() == "blocked";
        self.set_aside();
        self.leave_document();
        self.look_at(view, id);
        if blocked {
            self.opening_failed(view, ANSWER_FIRST);
            return;
        }
        // A chat has them in its field, as a paste there; what they hold
        // leaves only once they are in. One not ready yet takes them once
        // it is (`settle_opening`).
        let chat = self.bar.as_ref().is_some_and(|bar| self.talks.shows(&self.connection, bar, id) == Some(true));
        if chat && self.talks.ready(&self.connection, id) {
            let given = words.given();
            match self.talks.paste_now(&self.connection, id, words.text) {
                Ok(()) => self.handed(view, given),
                Err(why) => self.opening_failed(view, why.words()),
            }
            return;
        }
        self.go_to_opened(view, "the agent".into(), id);
        self.opening_for_running_agent();
        // One that sleeps in its Terminal wakes for them; in a chat they
        // wait in its field, and it wakes once they are sent.
        if !chat && self.is_to_wake(id) {
            self.opening_wakes(view, id);
            self.wake_here(view, id);
        }
        self.hold_words(view, words);
    }

    /// A new Agent, in the form the settings say: one that starts as a chat
    /// has the words in its field once its program says it is one, as a
    /// paste (`settle_opening`); one in a Terminal at its prompt. It starts
    /// with the account a menu of new ones named (`new_account`), or, where
    /// the plan of that one is used up, with its fallback, and says so.
    pub(super) fn hand_to_new(&mut self, view: View, agent: agents::Agent, words: Words) {
        match self.new_account(agent) {
            Some(account) => {
                let account = self.goes_to(&self.connection.clone(), account);
                let chat = self.program_for(account.agent.chat_name(), None).starts_with("chat:");
                self.open_profile_in(view, None, &account, chat, (&account.model, &account.effort));
            }
            None => {
                self.set_aside();
                self.open_agent(view, agent);
            }
        }
        self.hold_words(view, words);
    }

    /// The account a new Agent starts with where nobody chose one: that of
    /// new work here, if it is this agent's, else the first of the agent's
    /// that pickers show. None on a computer that tells of no accounts.
    fn new_account(&self, agent: agents::Agent) -> Option<crate::app::new_tab::Profile> {
        let projects = &self.bar.as_ref()?.projects;
        let usual = projects.opens_on(self.bar.as_ref()?.workspace_in_front());
        let own = || projects.profiles.iter().flatten().filter(|account| account.agent == agent);
        own().find(|account| Some(&account.id) == usual.as_ref()).or_else(|| own().find(|account| !account.hidden)).cloned()
    }

    /// Whom a new one would be, as a menu says it: "Claude Code · Work".
    pub(super) fn new_title(&self, agent: agents::Agent) -> String {
        self.new_account(agent).map_or_else(|| agent.title().to_owned(), |account| account.title)
    }

    /// The notes that wait for the workspace of Terminal `id`, on lines of
    /// files and on its diff, for an Agent in one message: the one Send
    /// names, another, a new one, or the pasteboard as text.
    pub(super) fn send_notes(&mut self, view: View, id: u32, place: Option<std::path::PathBuf>, to: NotesTo) {
        let words = match self.waiting_notes(place) {
            Ok(words) => words,
            Err(reason) => return self.opening_failed(view, reason),
        };
        match to {
            NotesTo::Named => match self.notes_target(id) {
                Some((agent, _)) => self.hand(view, agent, words),
                None => self.ask_agent(view, id, words),
            },
            NotesTo::Agent(agent) => self.hand(view, agent, words),
            NotesTo::New(agent) => self.hand_to_new(view, agent, words),
            NotesTo::Copy => self.copy_and_say(view, &words.text),
        }
    }

    /// The notes that wait at `place` and in the stores that go with it, as
    /// words for an Agent: only they are marked sent once those are in. Of
    /// one repository they end with which it is, as other words do; those of
    /// several stand under theirs.
    pub(super) fn waiting_notes(&self, place: Option<std::path::PathBuf>) -> Result<Words, &'static str> {
        use crate::app::line_notes::{bundle, bundle_by, whose};
        let stores = place.map(|place| self.notes_with(&place)).unwrap_or_default();
        let waits: Vec<_> = stores.into_iter().filter_map(|store| Some((store.over, InMessage::waiting(store.place)?))).collect();
        let first = waits.first().map(|(_, message)| message.clone());
        if let Some((text, files)) = bundle_by(waits) {
            return Ok(Words { text, notes: None, files });
        }
        let Some(message) = first else { return Ok(Words { text: bundle(&[])?, notes: None, files: Vec::new() }) };
        Ok(Words { text: self.about(&whose(&message.place), bundle(&message.notes)?), notes: None, files: vec![message] })
    }

    /// Words for an agent of a workspace, with the repository they are about
    /// where files go by that: `of` is its id, or its folder in the workspace
    /// in front.
    pub(super) fn about(&self, of: &str, words: String) -> String {
        let ws = self.bar.as_ref().and_then(|bar| bar.projects.row_of(of).or_else(|| bar.workspace_in_front()));
        match ws.and_then(|ws| ws.repositories.iter().find(|one| one.id == of || one.folder == of)) {
            Some(one) => one.about(&words),
            None => words,
        }
    }

    /// The agent Send gives notes to, for the workspace of Terminal `id`:
    /// the one there looked at last, by its Terminal and its name.
    pub(super) fn notes_target(&self, id: u32) -> Option<(u32, String)> {
        let &(agent, _) = self.agents_beside(id).first()?;
        Some((agent, self.agent_name(agent)))
    }

    /// An agent's name as a person knows it: "Claude Code", else its tab's.
    pub(super) fn agent_name(&self, id: u32) -> String {
        let Some(bar) = &self.bar else { return String::new() };
        let known = bar.terminal_facts(id).and_then(|facts| agents::Agent::offered(facts.agent()));
        known.map_or_else(|| bar.name(id).into_owned(), |agent| agent.title().to_owned())
    }

    /// What the head of the file in front says of the notes of its project,
    /// on lines of files and of diffs, and the agent Send names. At once
    /// after a change, else once a second.
    pub(super) fn tell_files_notes(&mut self) {
        let Some(f) = self.files.as_deref().filter(|f| f.notes_due()) else { return };
        let shown = self.notes_shown(f.id, f.notes_place());
        if let Some(f) = self.files.as_deref_mut() {
            f.set_notes_head(shown);
        }
    }

    /// What the head of the diff in front says of the notes of its project:
    /// read again with every frame, as its notes are its own to change.
    pub(super) fn tell_changes_notes(&mut self) {
        let Some(changes) = self.changes.as_ref() else { return };
        let shown = self.notes_shown(changes.home.terminal, changes.notes_store());
        if let Some(changes) = self.changes.as_mut() {
            changes.notes_head = shown;
            // What changed in the store elsewhere (sent, resolved in the
            // list, written on a file) shows here at once.
            changes.keep_notes();
        }
    }

    /// The diff's notes were given, or taken back: the reviews read the
    /// store again, wherever they are (0.31: the store marks them).
    pub(super) fn words_given(&mut self, origin: &Origin) {
        self.editors.given(origin);
        if let Some(changes) = self.changes.as_mut().filter(|changes| origin.is(changes)) {
            changes.keep_notes();
        }
    }

    pub(super) fn words_taken_back(&mut self, origin: &Origin) {
        self.words_given(origin);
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

    /// A command from the chat of Terminal `id` stands at the prompt of a new
    /// Terminal in the same folder, as if pasted there: its person reads it
    /// and presses Return. Several lines are asked about first where the shell
    /// would run them as they come.
    pub(super) fn put_in_terminal(&mut self, view: View, id: u32, command: String) {
        let (argv, start, env) = self.connection.shell(&self.settings);
        let cwd = self.bar.as_ref().and_then(|bar| bar.works_in(id)).map_or(start, str::to_owned);
        self.start_terminal(view, Request::Open { argv, cwd, env }, None);
        self.hold_pasted(view, command);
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
