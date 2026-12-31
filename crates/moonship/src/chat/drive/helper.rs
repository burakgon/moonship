//! A Helper shown as a chat. An Agent opened it with `moonship ask` or
//! `moonship assign`, and its console runs in its Terminal as it did. Its
//! agent starts anew for every message and leaves its last words alone, so
//! the chat has no steps, thoughts or times. What was said is in the Core's
//! record, which the console and the opener's commands read and write, too:
//! this tells it as items, and does there what the person does here. What
//! waits its turn waits there, and goes from there. Nothing is typed into
//! the Terminal, and nothing is kept here: it ends a minute after its last
//! client, or once the Helper is closed.

use super::watch::{CLOSED, OUT_OF_REACH, SLOWEST, Told, Unmet, Watch};
use super::{Driver, ELSEWHERE, Event, Message, Withdrawn};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::consult::{self, Call, State, Turn, clean};
use crate::directory::Provider;
use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

/// Why the opener's message waits.
const WAITS: &str = "Waits for the turn before it.";
/// Why what waits does not go on by itself: the last turn was stopped,
/// here, in the console or by the opener.
const STOPPED: &str = "Paused since it was stopped.";
/// The same after a question: once answered, what waited goes on when told.
const ASKED: &str = "Paused since it asked.";
/// What a Helper takes in one message, or as an answer.
const TOO_LONG: &str = "A Helper takes at most 16 KB in one message.";
/// Why nothing came of what the person did: the Core is away, as for an
/// update.
const AWAY: &str = "Moonship does not answer now. Try again in a moment.";
/// Why a message did not go, as the chat ended with the Core away.
const NOT_GIVEN: &str = "The chat ended before the Helper had it.";
/// The one question of a card, by its id.
pub(crate) const QUESTION: &str = "q1";
/// What is remembered of an item that was taken away.
const GONE: u64 = 0;

/// A message of the person's until the record has it.
#[derive(Debug)]
struct Out {
    id: String,
    key: String,
    text: String,
    /// It may change files.
    edits: bool,
    /// When it is given next.
    at: Instant,
    /// The Core was asked to take it, and was lost before it answered.
    asked: bool,
}

#[derive(Debug)]
pub struct Helper {
    watch: Watch,
    told: Told,
    provider: Provider,
    /// The record as last read, by the turns' numbers.
    turns: Vec<Turn>,
    /// The chat's own item of each message sent from here, by its key.
    mine: HashMap<String, String>,
    /// What was answered from here, by the receipt of the turn that asked.
    answers: HashMap<String, J>,
    /// Each item as it was last told, by a mark of it.
    shown: HashMap<String, u64>,
    /// Whether the next message may change files.
    edits: bool,
    state: String,
    out: VecDeque<Out>,
    events: Vec<Event>,
    over: bool,
}

/// The turns as they ran and wait to: each with the replies to what it asked
/// behind it, as one goes on from the other. By their first numbers, which
/// is their order; a reply can have a higher one than what waits.
fn chains(turns: &[Turn]) -> Vec<Vec<&Turn>> {
    let asked_by = |reply: &Turn| turns.iter().find(|t| t.number == reply.answers && t.number < reply.number);
    turns
        .iter()
        .filter(|t| asked_by(t).is_none())
        .map(|head| {
            let mut chain = vec![head];
            while let Some(reply) = turns.iter().find(|t| asked_by(t).is_some_and(|asked| asked.id == chain[chain.len() - 1].id)) {
                chain.push(reply);
            }
            chain
        })
        .collect()
}

/// Whether the turn runs, or asks and waits for the answer.
fn under_way(turn: &Turn) -> bool {
    matches!(turn.state, State::Running | State::Stopping | State::NeedsInput)
}

fn waits(turn: &Turn) -> bool {
    matches!(turn.state, State::Queued | State::Paused)
}

/// Taken out of the queue: it never began.
fn removed(turn: &Turn) -> bool {
    turn.state == State::Cancelled && turn.answer == consult::REMOVED
}

/// What the person's answer to a question of a Helper's says, in its own
/// chat or in that of the agent that began it: none where they passed the
/// question over.
pub(crate) fn told(answer: &J) -> Result<Option<String>, String> {
    let given: Vec<&str> = answer.get("answers").map_or(&[][..], |answers| answers.arr(QUESTION)).iter().filter_map(J::as_str).chain(answer.str("words")).collect();
    if given.is_empty() {
        return Ok(None);
    }
    let text = given.into_iter().map(str::trim).filter(|words| !words.is_empty()).collect::<Vec<_>>().join("\n\n");
    match text.len() {
        0 => Err("Write an answer.".into()),
        long if long > consult::QUESTION => Err(TOO_LONG.into()),
        _ => Ok(Some(text)),
    }
}

/// The card of what the Helper called `name` asks, in the chat whose agent
/// began it: its one question is with that name, or under it where it begins
/// as a list or anything else that has a line of its own.
pub(crate) fn asks(name: &str, says: &str) -> J {
    let first = says.split_whitespace().next().unwrap_or_default();
    let numbered = first.strip_suffix(['.', ')']).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let marked = matches!(first, "-" | "*" | "+") || first.starts_with(['>', '|']) || first.starts_with("```") || first.starts_with("~~~") || !first.is_empty() && first.bytes().all(|b| b == b'#');
    let title = if numbered || marked { format!("{name} asks:\n\n{says}") } else { format!("{name} asks: {says}") };
    let question = J::obj().with("id", QUESTION).with("title", title.as_str()).with("own", true).with("choices", J::Arr(Vec::new()));
    J::obj().with("kind", "ask").with("of", "choose").with("title", title).with("questions", J::Arr(vec![question]))
}

/// What the Core says no with, as the person reads it.
pub(crate) fn said(reason: String) -> String {
    match reason.as_str() {
        "this message is no longer queued" => "It is not waiting any more.".into(),
        "that question is no longer waiting for input" | "that turn has already ended" => "It was answered already.".into(),
        "too many concurrent tasks, wait for a reply" => "Too many Helpers work at once. Try again once one is done.".into(),
        "collect results with moonship inbox and answer, or close an unused Helper" => "Moonship holds no more messages of Helpers. Close one that is done.".into(),
        "answer the current question or finish the running turn first" => "It goes on once the turn before it is over.".into(),
        "the Helper is closed" => CLOSED.into(),
        _ => reason,
    }
}

impl Helper {
    /// The Helper the Core `told` of, with its record read.
    pub fn open(mut watch: Watch, told: Told) -> Result<Helper, String> {
        let turns = watch.consult(Call::Get { id: told.message.clone(), history: true }).map_err(|unmet| match unmet {
            Unmet::Refused(why) => why,
            Unmet::Away | Unmet::Unanswered => AWAY.into(),
        })?;
        Helper::with(watch, told, turns)
    }

    fn with(watch: Watch, told: Told, turns: Vec<Turn>) -> Result<Helper, String> {
        let question = &turns.last().ok_or(ELSEWHERE)?.question;
        let provider = Provider { agent: question.agent.clone(), model: question.model.clone() };
        let mut helper = Helper {
            watch,
            told,
            provider,
            turns: Vec::new(),
            mine: HashMap::new(),
            answers: HashMap::new(),
            shown: HashMap::new(),
            edits: false,
            state: String::new(),
            out: VecDeque::new(),
            events: Vec::new(),
            over: false,
        };
        helper.read(turns);
        Ok(helper)
    }

    /// Its agent, as every chat has it, and what that is called.
    pub fn agent(&self) -> (String, String) {
        match Agent::offered(&self.provider.agent) {
            Some(Agent::Antigravity) => ("antigravity".into(), Agent::Antigravity.title().into()),
            Some(agent) => (agent.name().into(), agent.title().into()),
            None => (self.provider.agent.clone(), self.provider.agent.clone()),
        }
    }

    pub fn folder(&self) -> &str {
        &self.told.folder
    }

    /// The record as it is now.
    fn read(&mut self, turns: Vec<Turn>) {
        self.turns = turns;
        self.tell();
        self.tell_state();
    }

    /// The record as items: what is new in it or changed goes on to the
    /// clients.
    fn tell(&mut self) {
        let turns = std::mem::take(&mut self.turns);
        let busy = turns.iter().any(under_way);
        for chain in chains(&turns) {
            self.tell_one(&chain, busy);
        }
        self.turns = turns;
    }

    /// One message, and what came of it.
    fn tell_one(&mut self, chain: &[&Turn], busy: bool) {
        let (head, last) = (chain[0], chain[chain.len() - 1]);
        let id = self.item_of(head);
        if removed(head) {
            if self.shown.insert(id.clone(), GONE) != Some(GONE) {
                self.events.push(Event::Gone(vec![id]));
            }
            return;
        }
        let opener = format!("Terminal {}", head.question.parent);
        let mut message = J::obj()
            .with("id", id)
            .with("kind", "user")
            .with("text", clean(&head.question.text))
            .with("files", J::Arr(Vec::new()))
            .with("key", head.question.key.as_str())
            .with("state", if waits(head) { "waiting" } else { "sent" });
        if !head.user {
            message.set("by", opener.as_str());
        }
        if head.question.task {
            message.set("access", "edits");
        }
        // Held back, it waits for what the state says.
        if !head.user && waits(head) && busy {
            message.set("why", WAITS);
        }
        self.put(message);
        if waits(head) {
            return;
        }
        let turn = J::obj().with("id", format!("t-{}", head.id)).with("kind", "turn");
        let of = turn.str("id").unwrap_or_default().to_owned();
        // First, so that all that came in it is in it.
        if !self.shown.contains_key(&of) {
            self.put(turn.clone());
        }
        for (at, t) in chain.iter().enumerate() {
            let item = |prefix: &str, kind: &str| J::obj().with("id", format!("{prefix}-{}", t.id)).with("kind", kind).with("turn", of.as_str());
            match t.state {
                State::NeedsInput | State::Clarified => {
                    let asks = clean(&t.answer);
                    // Any words are the answer: it gives none to choose from.
                    let question = J::obj().with("id", QUESTION).with("title", asks.as_str()).with("own", true).with("choices", J::Arr(Vec::new()));
                    let card = item("q", "ask").with("of", "choose").with("title", asks).with("questions", J::Arr(vec![question])).with("skip", "stop");
                    self.put(match (t.state, chain.get(at + 1)) {
                        (State::NeedsInput, _) => card.with("state", "open"),
                        (_, reply) => card.with("state", "answered").with("answer", self.answered(t, reply.copied(), &opener)),
                    });
                }
                State::Answered => self.put(item("a", "text").with("text", clean(&t.answer))),
                State::Failed => {
                    let why = clean(&t.answer);
                    let (first, more) = why.trim().split_once('\n').unwrap_or((why.trim(), ""));
                    let mut note = item("why", "note").with("tone", "bad").with("text", first);
                    if !more.trim().is_empty() {
                        note.set("more", more);
                    }
                    self.put(note);
                }
                _ => {}
            }
        }
        let end = match last.state {
            State::Answered | State::Clarified => "done",
            State::Failed => "failed",
            State::Cancelled => "stopped",
            _ => return,
        };
        self.put(turn.with("end", end));
    }

    /// What a question was answered with, as told here or by the reply the
    /// record has: the opener's, or a person's elsewhere. One answered
    /// before the record named the reply says nothing more.
    fn answered(&self, asked: &Turn, reply: Option<&Turn>, opener: &str) -> J {
        if let Some(answer) = self.answers.get(&asked.id) {
            return answer.clone();
        }
        let Some(reply) = reply else { return J::obj() };
        let answers = J::obj().with(QUESTION, J::Arr(vec![clean(&reply.question.text).into()]));
        let answer = J::obj().with("answers", answers);
        if reply.user { answer } else { answer.with("by", opener) }
    }

    /// The item of a message: the chat's own for one sent from here.
    fn item_of(&self, head: &Turn) -> String {
        self.mine.get(&head.question.key).filter(|_| head.user).cloned().unwrap_or_else(|| format!("m-{}", head.id))
    }

    fn put(&mut self, item: J) {
        let mut mark = DefaultHasher::new();
        item.text().hash(&mut mark);
        let mark = mark.finish().max(GONE + 1);
        if self.shown.insert(item.str("id").unwrap_or_default().to_owned(), mark) != Some(mark) {
            self.events.push(Event::Set(item));
        }
    }

    /// Why what waits does not go on by itself, while nothing is under way.
    fn held(&self) -> Option<&'static str> {
        if self.turns.iter().any(under_way) || !self.turns.iter().any(|t| t.state == State::Paused) {
            return None;
        }
        let ran = chains(&self.turns).into_iter().rfind(|chain| !chain[0].open() && !removed(chain[0]))?;
        Some(match ran[ran.len() - 1].state {
            State::Failed => crate::chat::talk::FAILED,
            State::Cancelled => STOPPED,
            _ => ASKED,
        })
    }

    fn tell_state(&mut self) {
        let mut can = vec![J::from("queue")];
        if self.turns.iter().any(under_way) {
            can.push(J::from("stop"));
        }
        // What an agent of the person's own may do is up to it.
        let (ask, edits) = if self.provider.custom() {
            ("It is told to change nothing, and runs with your account’s rights", "It is told that it may change files, for this message alone")
        } else {
            ("Answers and changes nothing", "Edits files in its folder, for this message alone")
        };
        let choice = |id: &str, name: &str, about: &str| J::obj().with("id", id).with("name", name).with("about", about).with("access", id);
        let options = vec![
            J::obj().with("id", "model").with("name", "Model").with("value", self.provider.model.as_str()).with("shown", self.provider.title()).with("locked", true).with("choices", J::Arr(Vec::new())),
            J::obj().with("id", "mode").with("name", "Mode").with("value", if self.edits { "edits" } else { "ask" }).with("choices", J::Arr(vec![choice("ask", "Ask", ask), choice("edits", "Edits allowed", edits)])),
        ];
        let state = J::obj().with("follows", true).with("can", J::Arr(can)).with("options", J::Arr(options)).with("held", self.held().map_or(J::Null, J::from));
        let text = state.text();
        if text != self.state {
            self.state = text;
            self.events.push(Event::State(state));
        }
    }

    /// Asks the Core: the record is read again once it changed.
    fn hear(&mut self, now: Instant) {
        match self.watch.hear(now) {
            // Its Terminal's number is another's now.
            Some(Ok(told)) if told.agent != consult::HELPER || told.session != self.told.session => self.close(ELSEWHERE),
            Some(Ok(told)) if told.reports != self.told.reports => {
                // Not read, it is as before to the next look.
                if let Ok(turns) = self.watch.consult(Call::Get { id: told.message.clone(), history: true }) {
                    self.told = told;
                    self.read(turns);
                }
            }
            Some(Ok(_)) => {}
            Some(Err(why)) => self.close(if Watch::closed(&why) { CLOSED } else { ELSEWHERE }),
            None if self.watch.lost(now) => self.close(OUT_OF_REACH),
            None => {}
        }
    }

    /// What the person does with the Helper here, done as in its Terminal,
    /// and what came of it read at once.
    fn does(&mut self, call: Call) -> Result<(), Unmet> {
        let done = self.watch.consult(Call::InChat { terminal: self.watch.terminal, call: Box::new(call) }).map(drop);
        if !matches!(done, Err(Unmet::Away | Unmet::Unanswered)) {
            self.hear(Instant::now());
        }
        done
    }

    /// The same, for a request that says why not.
    fn asked(&mut self, call: Call) -> Result<(), String> {
        self.does(call).map_err(|unmet| match unmet {
            Unmet::Refused(why) => said(why),
            Unmet::Away | Unmet::Unanswered => AWAY.into(),
        })
    }

    /// Gives the record the messages that are due, in their order: one the
    /// Core did not answer for is given again, by the same key, and counts
    /// once.
    fn give(&mut self, now: Instant) {
        while let Some(out) = self.out.front().filter(|out| now >= out.at) {
            let say = Call::Say { task: out.edits, text: out.text.clone(), key: out.key.clone() };
            self.lift();
            let done = self.does(say);
            // Gone with the chat, where the Helper was closed by then.
            let Some(mut out) = self.out.pop_front() else { return };
            match done {
                Ok(()) => {}
                Err(Unmet::Refused(why)) => self.failed(out, &said(why)),
                Err(unmet) => {
                    out.asked |= unmet == Unmet::Unanswered;
                    out.at = now + SLOWEST;
                    self.out.push_front(out);
                    return;
                }
            }
        }
    }

    /// A person's next message ends the pause of a stop, as in any chat:
    /// what waited goes first. What an Agent left waiting goes on only when
    /// told.
    fn lift(&mut self) {
        if self.held() != Some(STOPPED) || self.turns.iter().any(|t| t.state == State::Paused && !t.user) {
            return;
        }
        let _ = self.go_on();
    }

    /// A message the record does not have, and why: its words stay.
    fn failed(&mut self, out: Out, why: &str) {
        self.mine.remove(&out.key);
        let mut item = J::obj().with("id", out.id).with("kind", "user").with("text", out.text).with("files", J::Arr(Vec::new())).with("key", out.key).with("state", "failed").with("why", why);
        // What was chosen for it is there to be sent with it again.
        if out.edits {
            item.set("access", "edits");
        }
        self.events.push(Event::Set(item));
    }

    /// The Helper, or the Core, is gone: what was not given yet never is.
    fn close(&mut self, why: &str) {
        while let Some(out) = self.out.pop_front() {
            if out.asked {
                self.events.push(Event::Unsure(out.id));
            } else {
                self.failed(out, why);
            }
        }
        self.over = true;
    }
}

impl Driver for Helper {
    fn end(&mut self) {
        self.close(NOT_GIVEN);
    }

    fn terminal(&mut self) -> Result<std::process::Command, String> {
        Err("It goes on in its Terminal already.".into())
    }

    fn follows(&self) -> bool {
        true
    }

    fn helper(&self) -> bool {
        true
    }

    fn conversation(&self) -> Option<String> {
        Some(self.told.session.clone())
    }

    fn serves(&mut self, session: &str) -> bool {
        session == self.told.session && !self.over
    }

    fn over(&self) -> bool {
        self.over
    }

    fn minds(&mut self, at_work: bool) {
        self.watch.minds(at_work);
    }

    fn clients(&mut self, count: usize) {
        self.watch.clients(count);
    }

    fn wake(&self) -> Option<Instant> {
        if self.over {
            return Some(Instant::now());
        }
        [Some(self.watch.wake()), self.out.front().map(|out| out.at)].into_iter().flatten().min()
    }

    fn tick(&mut self, now: Instant) {
        if self.watch.left(now) && self.out.is_empty() {
            self.over = true;
            return;
        }
        self.give(now);
        if self.watch.due(now, !self.out.is_empty()) {
            self.hear(now);
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// What the record would never take, and what a program in a Terminal
    /// would do through here with a person's rights: it has commands of its
    /// own, which know whose Helper it is.
    fn refuses(&self, inside: bool, what: &str, request: &J) -> Option<String> {
        let why = match what {
            "send" if inside => consult::BY_COMMAND,
            "stop" if inside => "stop it with moonship cancel",
            "send" if !request.arr("files").is_empty() => "A Helper takes words alone: write where the file is.",
            "send" if request.str("text").is_some_and(|text| text.trim().len() > consult::QUESTION) => TOO_LONG,
            _ => return None,
        };
        Some(why.into())
    }

    /// Goes to the record at once, whatever runs: it says whether the
    /// message waits. Each may change files only if so chosen for it.
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.mine.insert(message.key.to_owned(), message.id.to_owned());
        let now = Instant::now();
        self.out.push_back(Out { id: message.id.to_owned(), key: message.key.to_owned(), text: message.text.trim().to_owned(), edits: std::mem::take(&mut self.edits), at: now, asked: false });
        // After one that waits for the Core.
        if self.out.len() == 1 {
            self.give(now);
        }
        self.tell_state();
        Ok(false)
    }

    fn withdraw(&mut self, id: &str) -> Withdrawn {
        let Some(at) = self.out.iter().position(|out| out.id == id && !out.asked) else { return Withdrawn::No };
        if let Some(out) = self.out.remove(at) {
            self.mine.remove(&out.key);
        }
        Withdrawn::Done
    }

    fn take_back(&mut self, id: &str) -> Result<(), String> {
        let turn = self.turns.iter().find(|t| waits(t) && self.item_of(t) == id).ok_or("It is not waiting any more.")?;
        self.asked(Call::Cancel { parent: 0, id: turn.id.clone(), queued_only: true })
    }

    fn go_on(&mut self) -> Result<(), String> {
        let Some(first) = self.turns.iter().find(|t| t.state == State::Paused) else { return Ok(()) };
        self.asked(Call::Resume { parent: 0, id: first.id.clone() })
    }

    fn answer(&mut self, ask: &J, answer: &J) -> Result<bool, String> {
        let asked = ask.str("id").and_then(|id| id.strip_prefix("q-")).ok_or("There is no such question.")?.to_owned();
        // Passed over, with nothing to go on to: the turn ends with it.
        let Some(text) = told(answer)? else {
            return self.asked(Call::Cancel { parent: 0, id: asked, queued_only: false }).map(|()| false);
        };
        // Before the record is read again, which tells the card with it.
        self.answers.insert(asked.clone(), answer.clone());
        let done = self.asked(Call::Reply { parent: 0, id: asked.clone(), text, key: answer.str("key").unwrap_or_default().to_owned() });
        if done.is_err() {
            self.answers.remove(&asked);
        }
        done.map(|()| false)
    }

    /// Stops the turn under way, or the question it asked.
    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        let Some(id) = self.turns.iter().find(|t| under_way(t)).map(|t| t.id.clone()) else { return Ok(()) };
        let done = self.asked(Call::Cancel { parent: 0, id: id.clone(), queued_only: false });
        // Over by then, it needs no stop.
        if self.turns.iter().any(|t| t.id == id && under_way(t)) { done } else { Ok(()) }
    }

    fn option(&mut self, id: &str, value: &J) -> Result<(), String> {
        if id != "mode" {
            return Err("A Helper has no such choice.".into());
        }
        self.edits = value.as_str() == Some("edits");
        self.tell_state();
        Ok(())
    }

    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Err("Do it in the Terminal.".into())
    }

    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Err("Do it in the Terminal.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::talk::{Talk, Who};
    use crate::consult::Question;
    use crate::wire::{Reply, Request};
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};

    /// A turn of the opener's in Terminal 2, by its number.
    fn turn(number: u32, state: State, text: &str, answer: &str) -> Turn {
        let question = Question { parent: 2, agent: "codex".into(), text: text.into(), key: format!("k{number}"), cwd: "/orbit".into(), ..Question::default() };
        Turn { id: format!("r{number}"), terminal: 5, number, depth: 1, user: false, unread: false, ran: false, history_shortened: false, answers: 0, question, state, answer: answer.into() }
    }

    fn of_person(mut turn: Turn) -> Turn {
        turn.user = true;
        turn
    }

    fn edits(mut turn: Turn) -> Turn {
        turn.question.task = true;
        turn
    }

    fn reply(mut turn: Turn, to: u32) -> Turn {
        turn.answers = to;
        turn
    }

    /// The Helper with a chat over it, as its program has them, and a Core
    /// that says `answer` to all it is asked and keeps what that was.
    struct Shown {
        talk: Talk,
        helper: Helper,
        asked: Arc<Mutex<Vec<Call>>>,
    }

    fn shown_with(turns: Vec<Turn>, answer: impl Fn(&Call) -> Option<Reply> + Send + 'static) -> Shown {
        let (core, mut client) = UnixStream::pair().unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let told = Told { agent: consult::HELPER.into(), session: "r1".into(), folder: "/orbit".into(), reports: 1, ..Told::default() };
        let (kept, talks) = (asked.clone(), told.clone());
        std::thread::spawn(move || {
            while let Ok(frame) = crate::wire::receive(&mut client, 1 << 20) {
                let reply = match Request::decode(&frame) {
                    Some(Request::Talk { .. }) => Some(Reply::Talk { session: talks.session.clone(), folder: talks.folder.clone(), pid: 1, status: String::new(), kind: String::new(), message: "r1".into(), reports: talks.reports, agent: talks.agent.clone(), keys: 0, cut: false }),
                    Some(Request::Consult(call)) => {
                        let reply = answer(&call);
                        kept.lock().unwrap().push(call);
                        reply
                    }
                    _ => None,
                };
                let Some(reply) = reply else { return };
                if crate::wire::send(&mut client, &reply.encode()).is_err() {
                    return;
                }
            }
        });
        let helper = Helper::with(Watch::stand_in(5, core, Instant::now()), told, turns).unwrap();
        let chat = crate::chat::journal_id();
        let path = std::env::temp_dir().join(format!("ms-helper-{chat}"));
        let mut talk = Talk::fleeting(&chat, J::obj().with("agent", "codex").with("name", "Codex").with("folder", "/orbit").with("session", "r1"), &path).unwrap();
        talk.helper = helper.helper();
        let mut shown = Shown { talk, helper, asked };
        shown.settle();
        shown
    }

    fn shown(turns: Vec<Turn>) -> Shown {
        shown_with(turns, |_| Some(Reply::Turns(Vec::new())))
    }

    impl Shown {
        fn settle(&mut self) {
            for event in self.helper.events() {
                self.talk.apply(event, &mut self.helper);
            }
        }

        fn reads(&mut self, turns: Vec<Turn>) {
            self.helper.read(turns);
            self.settle();
        }

        /// What the chat has, top to bottom, in short.
        fn all(&self) -> Vec<String> {
            let words = |item: &J| match item.str("kind").unwrap_or_default() {
                "user" => format!("{} “{}”", item.str("state").unwrap(), item.str("text").unwrap()),
                "turn" => format!("turn {}", item.str("end").unwrap_or("runs")),
                "ask" => {
                    let answer = item.get("answer").map(|a| format!(" {}{}", a.get("answers").map(J::text).unwrap_or_default(), a.str("by").map(|by| format!(" by {by}")).unwrap_or_default())).unwrap_or_default();
                    format!("ask “{}” {}{answer}", item.str("title").unwrap(), item.str("state").unwrap())
                }
                kind => format!("{kind} “{}”", item.str("text").unwrap()),
            };
            self.talk.recent(100).iter().map(words).collect()
        }

        fn state(&self, key: &str) -> Option<String> {
            let state = self.talk.state();
            state.get(key).map(|value| value.as_str().map_or_else(|| value.text(), str::to_owned))
        }

        fn asks(&mut self, request: &str) -> J {
            let who = Who { inside: false, by: "Ada's MacBook".into() };
            let answer = self.talk.request(&who, &J::parse(request).unwrap(), &mut self.helper);
            self.settle();
            J::parse(&answer).unwrap()
        }

        fn calls(&self) -> Vec<Call> {
            std::mem::take(&mut *self.asked.lock().unwrap())
        }
    }

    #[test]
    fn the_openers_message_says_who_sent_it_and_that_it_may_edit_and_its_answer_has_no_time() {
        let mut one = shown(vec![turn(1, State::Running, "Check the limit.", "")]);
        assert_eq!(one.all(), ["note “Terminal 2 sent this.”", "sent “Check the limit.”", "turn runs"]);
        assert_eq!((one.state("phase").as_deref(), one.state("turn").as_deref()), (Some("working"), Some("{}")));
        assert_eq!((one.state("helper").as_deref(), one.state("follows").as_deref()), (Some("true"), Some("true")));
        assert_eq!(one.state("can").as_deref(), Some(r#"["queue","stop","draft","media","instead"]"#));
        one.reads(vec![turn(1, State::Answered, "Check the limit.", "It is **3**.")]);
        assert_eq!(one.all(), ["note “Terminal 2 sent this.”", "sent “Check the limit.”", "turn done", "text “It is **3**.”"]);
        assert!(one.talk.recent(9).iter().all(|item| item.get("ms").is_none() && item.get("began").is_none()));
        assert_eq!((one.state("phase").as_deref(), one.state("can").as_deref()), (Some("quiet"), Some(r#"["queue","draft","media","instead"]"#)));
        // Read later, all at once, it is the same; so is one that may edit,
        // and says so, and the person's own, which no one else sent.
        let later = shown(vec![edits(turn(1, State::Answered, "Make it a setting.", "Done.")), edits(of_person(turn(2, State::Answered, "And a test.", "Added."))), of_person(turn(3, State::Answered, "Why?", "Because."))]);
        assert_eq!(
            later.all(),
            [
                "note “Terminal 2 sent this. Edits allowed.”", "sent “Make it a setting.”", "turn done", "text “Done.”",
                "note “Edits allowed.”", "sent “And a test.”", "turn done", "text “Added.”",
                "sent “Why?”", "turn done", "text “Because.”"
            ]
        );
    }

    #[test]
    fn what_waits_says_so_and_stands_under_all_before_it_once_it_goes() {
        let (first, waiting) = (|state, answer| turn(1, state, "first", answer), |state| edits(turn(2, state, "second", "")));
        let mut one = shown(vec![first(State::Running, ""), waiting(State::Queued), of_person(turn(3, State::Queued, "third", ""))]);
        assert_eq!(one.all(), ["note “Terminal 2 sent this.”", "sent “first”", "turn runs", "waiting “second”", "waiting “third”"]);
        assert_eq!(one.state("queue").as_deref(), Some(r#"["m-r2","m-r3"]"#));
        let why = |one: &Shown, id: &str| one.talk.item(id).unwrap().str("why").map(str::to_owned);
        assert_eq!((why(&one, "m-r2").as_deref(), why(&one, "m-r3")), (Some(WAITS), None));
        assert_eq!(one.state("held"), None);
        // The first is answered and the second goes; the third is taken out.
        let gone = Turn { answer: consult::REMOVED.into(), ..of_person(turn(3, State::Cancelled, "third", "")) };
        one.reads(vec![first(State::Answered, "one"), waiting(State::Running), gone]);
        assert_eq!(one.all(), ["note “Terminal 2 sent this.”", "sent “first”", "turn done", "text “one”", "note “Terminal 2 sent this. Edits allowed.”", "sent “second”", "turn runs"]);
        assert_eq!(why(&one, "m-r2"), None);
    }

    #[test]
    fn a_question_is_a_card_and_the_turn_goes_on_with_its_answer() {
        let asks = || turn(1, State::NeedsInput, "Check the platform.", "Which platform first?");
        let mut one = shown(vec![asks(), turn(2, State::Paused, "Then the tests.", "")]);
        assert_eq!(one.all(), ["note “Terminal 2 sent this.”", "sent “Check the platform.”", "turn runs", "ask “Which platform first?” open", "waiting “Then the tests.”"]);
        assert_eq!((one.state("phase").as_deref(), one.state("held")), (Some("asking"), None));
        let card = one.talk.item("q-r1").unwrap();
        let question = &card.arr("questions")[0];
        assert!(card.str("skip") == Some("stop") && question.flag("own") && question.arr("choices").is_empty());
        // The opener answers: it is in the same turn, though its number is
        // after the one that waits, which stays held until told to go on.
        let asked = |state| Turn { state, ..asks() };
        let answers = |state, answer: &str| reply(turn(3, state, "Tablet", answer), 1);
        let waits = || turn(2, State::Paused, "Then the tests.", "");
        one.reads(vec![asked(State::Clarified), waits(), answers(State::Running, "")]);
        assert_eq!(one.all()[3], r#"ask “Which platform first?” answered {"q1":["Tablet"]} by Terminal 2"#);
        one.reads(vec![asked(State::Clarified), waits(), answers(State::Answered, "Tablet is checked.")]);
        assert_eq!(one.all()[2..], ["turn done", r#"ask “Which platform first?” answered {"q1":["Tablet"]} by Terminal 2"#, "waiting “Then the tests.”", "text “Tablet is checked.”"]);
        assert_eq!(one.state("held").as_deref(), Some(ASKED));
        // One that was not answered but stopped is withdrawn.
        let mut two = shown(vec![asks()]);
        two.reads(vec![Turn { answer: "question dismissed".into(), ..asked(State::Cancelled) }]);
        assert_eq!(two.all()[2..], ["turn stopped", "ask “Which platform first?” gone"]);
        // A record of before tells no reply: the question is over all the
        // same, and what was answered stands as the message it was.
        let old = shown(vec![asked(State::Clarified), of_person(turn(2, State::Answered, "Tablet", "Checked."))]);
        assert_eq!(old.all()[2..], ["turn done", "ask “Which platform first?” answered ", "sent “Tablet”", "turn done", "text “Checked.”"]);
    }

    #[test]
    fn a_turn_that_failed_says_why_and_holds_what_waits_as_one_that_was_stopped_does() {
        let ends = |state, answer: &str| vec![turn(1, state, "first", answer), turn(2, State::Paused, "second", "")];
        let mut one = shown(ends(State::Failed, "codex stopped (exit status: 38).\nNo final answer."));
        assert_eq!(one.all()[2..], ["turn failed", "note “codex stopped (exit status: 38).”", "waiting “second”"]);
        assert_eq!(one.talk.item("why-r1").unwrap().str("more"), Some("No final answer."));
        assert_eq!(one.state("held").as_deref(), Some(crate::chat::talk::FAILED));
        assert!(one.talk.item("m-r2").unwrap().get("why").is_none());
        assert_eq!(shown(ends(State::Cancelled, "Stopped by request")).state("held").as_deref(), Some(STOPPED));
        // Resume goes to the record, for the first that waits.
        assert!(one.asks(r#"{"key":"g","do":"go"}"#).flag("ok"));
        assert_eq!(one.calls(), [Call::InChat { terminal: 5, call: Box::new(Call::Resume { parent: 0, id: "r2".into() }) }]);
    }

    #[test]
    fn what_the_person_does_is_done_in_the_record_and_edits_are_allowed_for_one_message() {
        let mut one = shown(vec![turn(1, State::Running, "first", ""), of_person(turn(2, State::Queued, "second", ""))]);
        let in_chat = |call| Call::InChat { terminal: 5, call: Box::new(call) };
        let mode = |one: &Shown| one.talk.state().arr("options")[1].str("value").unwrap().to_owned();
        assert_eq!(mode(&one), "ask");
        assert!(one.asks(r#"{"key":"o","do":"option","id":"mode","value":"edits"}"#).flag("ok"));
        assert_eq!(mode(&one), "edits");
        let id = one.asks(r#"{"key":"s","do":"send","text":" Also the docs. "}"#).str("id").unwrap().to_owned();
        assert_eq!(mode(&one), "ask");
        assert_eq!(one.calls(), [in_chat(Call::Say { task: true, text: "Also the docs.".into(), key: "s".into() })]);
        // The record has it by its key: it stays the item the client knows.
        let mut sent = edits(of_person(turn(3, State::Queued, "Also the docs.", "")));
        sent.question.key = "s".into();
        one.reads(vec![turn(1, State::Running, "first", ""), of_person(turn(2, State::Queued, "second", "")), sent]);
        assert_eq!(one.state("queue").as_deref(), Some(format!(r#"["m-r2","{id}"]"#).as_str()));
        assert!(one.talk.item(&id).unwrap().str("access") == Some("edits") && one.talk.item(&format!("{id}-task")).is_none());
        // Don't Send and Stop.
        assert!(one.asks(r#"{"key":"d","do":"drop","id":"m-r2"}"#).flag("ok"));
        assert!(one.asks(r#"{"key":"t","do":"stop"}"#).flag("ok"));
        assert_eq!(one.calls(), [in_chat(Call::Cancel { parent: 0, id: "r2".into(), queued_only: true }), in_chat(Call::Cancel { parent: 0, id: "r1".into(), queued_only: false })]);
        // Neither its place nor its words are this program's to change, nor
        // the model; and it is offered nothing of the agent's own.
        for request in [r#"{"key":"1","do":"move","id":"ID","place":0}"#, r#"{"key":"2","do":"now","id":"ID"}"#, r#"{"key":"3","do":"edit","id":"ID","text":"x"}"#, r#"{"key":"4","do":"option","id":"model","value":"x"}"#] {
            assert!(one.asks(&request.replace("ID", &id)).get("error").is_some(), "{request}");
        }
        assert_eq!(one.asks(r#"{"key":"5","do":"commands"}"#).arr("commands").len(), 0);
        assert!(one.calls().is_empty());
    }

    #[test]
    fn an_answer_goes_with_the_question_and_what_no_helper_takes_is_refused_with_its_words_kept() {
        let mut one = shown(vec![turn(1, State::NeedsInput, "first", "Which?")]);
        let long = "a".repeat(consult::QUESTION + 1);
        for request in [r#"{"key":"1","do":"answer","ask":"q-r1","answers":{"q1":["  "]}}"#.to_owned(), format!(r#"{{"key":"2","do":"answer","ask":"q-r1","answers":{{"q1":["{long}"]}}}}"#), format!(r#"{{"key":"3","do":"send","text":"{long}"}}"#), r#"{"key":"4","do":"send","text":"See this.","files":["f1"]}"#.to_owned()] {
            assert!(one.asks(&request).get("error").is_some(), "{}", &request[..60]);
        }
        assert!(one.calls().is_empty() && one.talk.recent(9).len() == 4);
        assert!(one.asks(r#"{"key":"5","do":"answer","ask":"q-r1","answers":{"q1":["Tablet"]}}"#).flag("ok"));
        assert_eq!(one.calls(), [Call::InChat { terminal: 5, call: Box::new(Call::Reply { parent: 0, id: "r1".into(), text: "Tablet".into(), key: "5".into() }) }]);
        // Told again from the record, the card still says who answered it.
        one.reads(vec![turn(1, State::Clarified, "first", "Which?"), reply(of_person(turn(2, State::Running, "Tablet", "")), 1)]);
        assert_eq!(one.all()[3], r#"ask “Which?” answered {"q1":["Tablet"]} by Ada's MacBook"#);
        // A second answer is told so.
        let mut late = shown_with(vec![turn(1, State::NeedsInput, "first", "Which?")], |_| Some(Reply::Failed { reason: "that question is no longer waiting for input".into() }));
        assert_eq!(late.asks(r#"{"key":"6","do":"answer","ask":"q-r1","answers":{"q1":["Phone"]}}"#).str("error"), Some("It was answered already."));
        // Passed over it stops, as there is no other question to go on to.
        let mut two = shown(vec![turn(1, State::NeedsInput, "first", "Which?")]);
        assert!(two.asks(r#"{"key":"7","do":"answer","ask":"q-r1","answers":{}}"#).flag("ok"));
        assert_eq!(two.calls(), [Call::InChat { terminal: 5, call: Box::new(Call::Cancel { parent: 0, id: "r1".into(), queued_only: false }) }]);
        two.reads(vec![turn(1, State::Cancelled, "first", "question dismissed")]);
        assert_eq!(two.all()[2..], ["turn stopped", "ask “Which?” answered {} by Ada's MacBook"]);
    }

    #[test]
    fn a_stop_that_came_too_late_is_no_error_and_one_that_was_refused_is() {
        let refused = || shown_with(vec![turn(1, State::Running, "first", "")], |call| Some(match call {
            Call::InChat { .. } => Reply::Failed { reason: "no such turn".into() },
            _ => Reply::Turns(vec![turn(1, State::Answered, "first", "one")]),
        }));
        // The record says it still runs: nobody asked for it to be read.
        assert_eq!(refused().asks(r#"{"key":"1","do":"stop"}"#).str("error"), Some("no such turn"));
        let mut over = refused();
        over.helper.told.reports = 0;
        assert!(over.asks(r#"{"key":"1","do":"stop"}"#).flag("ok"));
        assert_eq!(over.all()[2..], ["turn done", "text “one”"]);
    }

    #[test]
    fn a_program_in_a_terminal_neither_writes_nor_stops_through_the_chat() {
        let mut one = shown(vec![turn(1, State::Running, "first", "")]);
        let program = Who { inside: true, by: "Terminal 9".into() };
        for (request, why) in [(r#"{"key":"1","do":"send","text":"x"}"#, consult::BY_COMMAND), (r#"{"key":"2","do":"stop"}"#, "stop it with moonship cancel"), (r#"{"key":"3","do":"go"}"#, "may read, send and stop"), (r#"{"key":"4","do":"option","id":"mode","value":"edits"}"#, "may read, send and stop")] {
            let answer = one.talk.request(&program, &J::parse(request).unwrap(), &mut one.helper);
            assert!(answer.contains(why), "{answer}");
        }
        assert!(one.calls().is_empty() && !one.helper.edits);
        assert!(one.talk.request(&program, &J::parse(r#"{"key":"5","do":"page"}"#).unwrap(), &mut one.helper).contains("first"));
    }

    #[test]
    fn a_message_ends_the_pause_of_a_stop_only_for_the_persons_own() {
        let paused = |user| Turn { user, ..turn(2, State::Paused, "second", "") };
        for (user, ended, resumes) in [(true, State::Cancelled, true), (false, State::Cancelled, false), (true, State::Failed, false)] {
            let mut one = shown(vec![turn(1, ended, "first", "over"), paused(user)]);
            one.asks(r#"{"key":"s","do":"send","text":"third"}"#);
            let calls: Vec<bool> = one.calls().iter().map(|call| matches!(call, Call::InChat { call, .. } if matches!(**call, Call::Resume { .. }))).collect();
            assert_eq!(calls, if resumes { vec![true, false] } else { vec![false] }, "{user} {ended:?}");
        }
    }

    /// The Core may have it: given again by the same key it counts once,
    /// and the chat, ending first, says it does not know. One it refused
    /// did not go, and says why.
    #[test]
    fn a_message_the_core_did_not_answer_for_may_have_arrived_and_one_it_refused_did_not() {
        let mut one = shown_with(vec![turn(1, State::Answered, "first", "one")], |_| None);
        one.asks(r#"{"key":"s","do":"send","text":"second"}"#);
        let state = |one: &Shown| one.talk.recent(1)[0].str("state").unwrap().to_owned();
        assert_eq!(state(&one), "sending");
        assert!(!one.asks(r#"{"key":"d","do":"drop","id":"ID"}"#.replace("ID", one.talk.recent(1)[0].str("id").unwrap()).as_str()).flag("ok"));
        one.helper.end();
        one.settle();
        assert_eq!(state(&one), "unsure");
        let mut two = shown_with(vec![turn(1, State::Answered, "first", "one")], |_| Some(Reply::Failed { reason: "too many concurrent tasks, wait for a reply".into() }));
        two.asks(r#"{"key":"o","do":"option","id":"mode","value":"edits"}"#);
        two.asks(r#"{"key":"s","do":"send","text":"second"}"#);
        let last = two.talk.recent(1).remove(0);
        assert_eq!((last.str("state"), last.str("text"), last.str("access")), (Some("failed"), Some("second"), Some("edits")));
        assert!(last.str("why").unwrap().starts_with("Too many Helpers"));
    }

    #[test]
    fn each_kind_of_agent_is_told_as_every_chat_tells_it() {
        let of = |agent: &str, model: &str| {
            let mut first = turn(1, State::Running, "first", "");
            (first.question.agent, first.question.model) = (agent.into(), model.into());
            let one = shown(vec![first]);
            let options = one.talk.state().arr("options").to_vec();
            assert!(options[0].flag("locked"));
            (one.helper.agent(), options[0].str("shown").unwrap().to_owned(), options[1].arr("choices")[0].str("about").unwrap().contains("rights"))
        };
        let told = |agent: &str, name: &str, shown: &str, own: bool| ((agent.to_owned(), name.to_owned()), shown.to_owned(), own);
        assert_eq!(of("codex", ""), told("codex", "Codex", "Codex", false));
        assert_eq!(of("claude", ""), told("claude", "Claude Code", "Claude Code", false));
        assert_eq!(of("pi", "claude-sonnet-5-6@high").0, told("pi", "Pi", "", false).0);
        assert_eq!(of("opencode", ""), told("opencode", "OpenCode", "OpenCode", false));
        assert_eq!(of("agy", "").0, told("antigravity", "Antigravity", "", false).0);
        // A program of the person's own keeps no promise of Moonship's.
        assert_eq!(of("reviewer", ""), told("reviewer", "reviewer", "reviewer", true));
    }

    /// With the name of whoever asks it, and the marks of a list, a heading
    /// or a block of code where they begin a line.
    #[test]
    fn what_a_helper_asks_is_told_with_its_name() {
        let title = |says: &str| asks("Codex", says).str("title").unwrap().to_owned();
        for says in ["Which colour?", "**Which** colour?", "`draw.rs` or `view.rs`?", "2 or 3 rows?", "3.5 or 4?", "-1 or 1?"] {
            assert_eq!(title(says), format!("Codex asks: {says}"));
        }
        for says in ["- Blue\n- Red", "1. Blue\n2. Red", "## Which colour?", "> Blue\n\nIs that it?", "```\ncargo test\n```\nor not?", "| a |\n|---|"] {
            assert_eq!(title(says), format!("Codex asks:\n\n{says}"));
        }
    }
}
