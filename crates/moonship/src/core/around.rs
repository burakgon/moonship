//! What the Core knows of a conversation that its agent does not tell in it,
//! for the program that shows it as a chat: what the person is to do
//! elsewhere (`moonship signal open --says`), and how the agents stand that
//! its agent began (`moonship ask`, `moonship assign`), with what they ask.
use super::*;
use crate::chat::js::J;
use crate::consult::{self, Book, Call, State, Turn};

/// The most of a Helper's question that its opener's chat is told, in
/// letters, and of what else a Helper says: the rest is in its own chat.
const ASKS: usize = 4_000;
const SAYS: usize = 200;

/// What the chats were told of around them.
#[derive(Debug, Default)]
pub(super) struct Told {
    /// The program that shows the conversation in a Terminal as a chat, and
    /// asked for what is around it.
    looks: BTreeMap<u32, Pid>,
    /// How the Helpers of each chat stood as it was told of them last.
    helpers: BTreeMap<u32, String>,
}

/// The Terminal whose agent began Helper `helper`, through others where one
/// Helper began the next: the first that is no Helper itself.
fn began(book: &Book, helper: u32) -> Option<u32> {
    let mut at = book.latest(helper)?.question.parent;
    for _ in 0..consult::DEPTH {
        match book.latest(at) {
            Some(turn) => at = turn.question.parent,
            None => break,
        }
    }
    (at != 0 && book.latest(at).is_none()).then_some(at)
}

fn clipped(text: &str, most: usize) -> String {
    let mut letters = text.chars();
    let mut clip: String = letters.by_ref().take(most).collect();
    if letters.next().is_some() {
        clip.truncate(clip.trim_end().len());
        clip.push('…');
    }
    clip
}

/// The first line that says something.
fn line(text: &str) -> String {
    clipped(consult::clean(text).lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default(), SAYS)
}

/// How Helper `helper`, which a person `named` or did not, stands: none of
/// one that a person began. What is asked in a turn of the person's own is
/// answered where they wrote it, so it has no `ask`.
fn stands(book: &Book, helper: u32, named: &str) -> Option<J> {
    let turns: Vec<&Turn> = book.all().iter().filter(|turn| turn.terminal == helper).collect();
    let first = turns.iter().min_by_key(|turn| turn.number).filter(|first| !first.user)?;
    let ended = || turns.iter().filter(|turn| !turn.open()).max_by_key(|turn| turn.number).copied();
    let turn = book.waiting(helper).or_else(|| book.current(helper)).or_else(ended).unwrap_or(first);
    let (at, says) = match turn.state {
        State::NeedsInput => ("asks", clipped(consult::clean(&turn.answer).trim(), ASKS)),
        State::Failed => ("failed", line(&turn.answer)),
        State::Cancelled => ("stopped", String::new()),
        State::Answered | State::Clarified => ("done", line(&turn.answer)),
        State::Running | State::Stopping | State::Queued | State::Paused => ("works", String::new()),
    };
    // One the person set up themselves has only the name they gave it.
    let own = first.question.agent.as_str();
    let (agent, called) = Agent::offered(own).map_or((own, own), |agent| (agent.chat_name(), agent.title()));
    let mut told = J::obj()
        .with("id", first.id.as_str())
        .with("session", first.id.as_str())
        .with("terminal", helper.to_string())
        .with("agent", agent)
        .with("name", if named.is_empty() { called } else { named })
        .with("about", line(&first.question.text))
        .with("at", at);
    if !first.question.model.is_empty() {
        told.set("model", first.question.model.as_str());
    }
    if !says.is_empty() {
        told.set("says", says);
    }
    if at == "asks" && !turn.user {
        told.set("ask", turn.id.as_str());
    }
    Some(told)
}

impl Core {
    /// Answers `Request::Around`: all of it as JSON, how one signal stands,
    /// that the person did what one waits for, or what they say to a Helper
    /// that asks. That is a person's to say, as the chat's own program does
    /// for them; what a signal waits for is its own agent's too.
    pub(super) fn around(&mut self, client: RawFd, id: u32, words: &[String]) -> Reply {
        if !self.live(id) {
            return Reply::Failed { reason: format!("no terminal {id}") };
        }
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let text = match words.as_slice() {
            [] => {
                if let Some(chat) = sys::peer_pid(client).and_then(|pid| Pid::try_from(pid).ok()) {
                    self.around.looks.insert(id, chat);
                }
                let helpers = self.helpers_of(id);
                self.around.helpers.insert(id, helpers.text());
                J::obj().with("waits", self.layout.questions.waits(id)).with("helpers", helpers).text()
            }
            ["stands", name] => self.layout.questions.told(id, name).to_owned(),
            ["done", name] => {
                let who = self.who_asks(client);
                if !who.person() && who.terminal() != Some(id) {
                    return Reply::Failed { reason: "this signal belongs to another Terminal".into() };
                }
                if self.layout.questions.done(id, name) {
                    self.questions_changed(id);
                }
                String::new()
            }
            ["answer", ask, key, text] => {
                let call = Call::Reply { parent: 0, id: (*ask).into(), text: (*text).into(), key: (*key).into() };
                return self.says_to_helper(client, id, ask, call);
            }
            ["dismiss", ask] => return self.says_to_helper(client, id, ask, Call::Cancel { parent: 0, id: (*ask).into(), queued_only: false }),
            _ => return Reply::Failed { reason: "ask for nothing, stands ID, done ID, answer ASK KEY WORDS or dismiss ASK".into() },
        };
        Reply::Text { text }
    }

    /// The agents that the one in Terminal `id` began, and those they began
    /// in turn, the first begun first: those whose Terminal is there.
    fn helpers_of(&self, id: u32) -> J {
        let book = &self.layout.consultations;
        let mut all: Vec<u32> = Vec::new();
        for turn in book.all() {
            if !all.contains(&turn.terminal) && self.live(turn.terminal) && began(book, turn.terminal) == Some(id) {
                all.push(turn.terminal);
            }
        }
        J::Arr(all.into_iter().filter_map(|helper| stands(book, helper, self.layout.name(helper))).collect())
    }

    /// What the person says, in the chat in Terminal `id`, to what a Helper
    /// begun there asks: done as in that Helper's own chat. Only that chat's
    /// program, which knows who said it, or a person's: an agent answers its
    /// Helpers by `moonship reply`, as an agent.
    fn says_to_helper(&mut self, client: RawFd, id: u32, ask: &str, call: Call) -> Reply {
        let failed = |reason: &str| Reply::Failed { reason: reason.into() };
        let program = sys::peer_pid(client).and_then(|pid| Pid::try_from(pid).ok());
        let chat = program.is_some() && program == self.chat_program(id);
        if !chat && !self.who_asks(client).person() {
            return failed("only a person answers for the person");
        }
        let book = &self.layout.consultations;
        let Some(helper) = book.all().iter().find(|turn| turn.id == ask).map(|turn| turn.terminal).filter(|&helper| began(book, helper) == Some(id)) else {
            return failed("unknown or expired receipt");
        };
        match self.in_chat(client, helper, call) {
            Ok(_) => Reply::Text { text: String::new() },
            Err(reason) => Reply::Failed { reason },
        }
    }

    /// Once a turn: tells each chat whose agent began others that one of
    /// them stands otherwise than it did.
    pub(super) fn tend_helpers(&mut self) {
        let book = &self.layout.consultations;
        if !self.layout_changed && self.changed.is_empty() || book.all().is_empty() && self.around.helpers.is_empty() {
            return;
        }
        let openers: BTreeSet<u32> = book.all().iter().filter_map(|turn| began(book, turn.terminal)).filter(|&id| self.live(id)).collect();
        let now: BTreeMap<u32, String> = openers.into_iter().map(|id| (id, self.helpers_of(id).text())).collect();
        let before = std::mem::take(&mut self.around.helpers);
        let none = "[]";
        for (&id, told) in &now {
            if before.get(&id).map_or(none, String::as_str) != told {
                crate::chat::stirs(id);
            }
        }
        for (&id, told) in &before {
            if told != none && !now.contains_key(&id) && self.live(id) {
                crate::chat::stirs(id);
            }
        }
        self.around.helpers = now;
        let terminals = &self.terminals;
        self.around.looks.retain(|id, _| terminals.contains_key(id));
    }

    /// The Terminal in whose chat Helper `helper` asks what it asks now: of
    /// the agent that began it, while a program shows that as a chat.
    pub(super) fn asks_in_chat_of(&self, helper: u32) -> Option<u32> {
        let book = &self.layout.consultations;
        let id = began(book, helper).filter(|&id| self.live(id))?;
        stands(book, helper, "")?.str("ask")?;
        self.around.looks.get(&id).is_some_and(|&chat| sys::process(chat).is_some() && crate::chat::moonship_peer(u32::try_from(chat).ok())).then_some(id)
    }

    /// What Terminal `id` asks beside its Status is other than it was: its
    /// row, the layout kept for a Handoff, and its chat, where one is shown,
    /// say so.
    pub(super) fn questions_changed(&mut self, id: u32) {
        if self.layout.questions.count(id) == 0 {
            self.layout.questions_ended(id);
        }
        self.changed.insert(id);
        self.keep_layout_now();
        crate::chat::stirs(id);
    }

    /// The conversation in Terminal `id` is over: what a person gave its
    /// agent beside it goes. One that sleeps goes on when it wakes.
    pub(super) fn conversation_over(&self, id: u32) {
        if self.terminals.get(&id).is_none_or(|t| t.asleep().is_none())
            && let Some(runtime) = crate::chat::secrets::runtime()
        {
            crate::chat::secrets::ends(&runtime, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consult::Question;

    /// Turn `number` of Helper `terminal`, which `parent` opened.
    fn turn(terminal: u32, parent: u32, number: u32, state: State, answer: &str) -> Turn {
        let question = Question { parent, agent: if terminal == 6 { "claude" } else { "codex" }.into(), text: format!("\n Check {number} of {terminal} \nin all\u{1b}[31m files"), cwd: "/orbit".into(), ..Question::default() };
        Turn { id: format!("r{terminal}-{number}"), terminal, number, depth: 1, user: false, unread: false, ran: true, history_shortened: false, answers: 0, question, state, answer: answer.into() }
    }

    fn book(turns: Vec<Turn>) -> Book {
        let mut book = Book::default();
        for turn in turns {
            book.push(turn, None);
        }
        book
    }

    #[test]
    fn what_a_chats_agents_ask_is_told_to_the_chat_that_began_the_first_of_them() {
        let mut own = turn(8, 3, 1, State::Running, "");
        own.user = true;
        let book = book(vec![turn(5, 3, 1, State::NeedsInput, "Which **colour**?\n\n- Blue\n- Red\n"), turn(6, 5, 1, State::Running, ""), own]);
        assert_eq!([3, 5, 6, 8, 9].map(|id| began(&book, id)), [None, Some(3), Some(3), Some(3), None]);
        let told = stands(&book, 5, "").unwrap();
        assert_eq!(
            told.text(),
            r#"{"id":"r5-1","session":"r5-1","terminal":"5","agent":"codex","name":"Codex","about":"Check 1 of 5","at":"asks","says":"Which **colour**?\n\n- Blue\n- Red","ask":"r5-1"}"#
        );
        // One that the person gave a name has that.
        let named = stands(&book, 6, "Survey").unwrap();
        assert_eq!(["agent", "name", "at", "says", "ask"].map(|part| named.str(part)), [Some("claude"), Some("Survey"), Some("works"), None, None]);
        // The person began the last one themselves, in its own tab.
        assert_eq!(stands(&book, 8, ""), None);
        assert_eq!(stands(&book, 3, ""), None);
    }

    #[test]
    fn a_helper_that_asks_no_more_says_what_came_of_it() {
        let at = |turns: Vec<Turn>| {
            let told = stands(&book(turns), 5, "").unwrap();
            ["at", "says", "ask"].map(|part| told.str(part).map(str::to_owned))
        };
        let some = |words: &str| Some(words.to_owned());
        let first = |state: State, answer: &str| turn(5, 3, 1, state, answer);
        assert_eq!(at(vec![first(State::Answered, "\n## Found\nTwo faults.")]), [some("done"), some("## Found"), None]);
        assert_eq!(at(vec![first(State::Failed, "codex stopped")]), [some("failed"), some("codex stopped"), None]);
        assert_eq!(at(vec![first(State::Cancelled, "question dismissed")]), [some("stopped"), None, None]);
        // What waits behind one that failed does not make it one at work.
        assert_eq!(at(vec![first(State::Failed, "codex stopped"), turn(5, 3, 2, State::Paused, "")]), [some("failed"), some("codex stopped"), None]);
        assert_eq!(at(vec![first(State::Clarified, "Which?"), turn(5, 3, 2, State::Running, "")]), [some("works"), None, None]);
        // What it asks in a turn the person wrote is theirs to answer there.
        let mut theirs = turn(5, 3, 2, State::NeedsInput, "Which file?");
        theirs.user = true;
        assert_eq!(at(vec![first(State::Answered, "Done."), theirs]), [some("asks"), some("Which file?"), None]);
        let long = at(vec![first(State::NeedsInput, &"ağ ".repeat(3000))])[1].clone().unwrap();
        assert!(long.chars().count() <= ASKS + 1 && long.ends_with("ağ…"), "{}", long.chars().count());
    }
}
