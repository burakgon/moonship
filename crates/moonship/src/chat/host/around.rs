//! What this computer's Core knows of the conversation that its agent does
//! not tell in it (`core/around.rs`, 0.52): what the person is to do
//! elsewhere, and how the agents stand that this one began. The Core says that
//! something of it changed, and the chat asks for all of it anew. What the
//! person answers to one of those agents goes to it through the Core, which
//! has its conversation. The other way, a chat that follows an agent's own
//! program in a Terminal tells the Core which key is asked for in it, as that
//! program's Status, which the list goes by, says nothing of that.
//!
//! A thread speaks with the Core, one word after the other in their order,
//! for the chat to wait on nothing: the Core may be away for a moment while
//! Moonship is updated.

use super::*;
use crate::chat::drive::{Event, helper};
use crate::chat::show::asked;
use crate::sys::Waits as _;
use std::sync::mpsc;

/// Why Done was not taken, or an answer.
const UNHEARD: &str = "Moonship did not answer. Try again.";

/// What a person answered to an agent that this conversation's began.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Answer {
    /// That agent as the state had it, with what it asks.
    helper: J,
    /// None where they passed it over.
    text: Option<String>,
    /// Whose answer it is, and the request that brought it.
    by: String,
    key: String,
}

/// What the Core is asked or told.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Word {
    /// All it knows.
    All,
    /// The person did what the signal of this name waits for, by the request
    /// with this key.
    Done { name: String, key: String },
    /// The card of this id asks this in the chat, or is over.
    Asks { card: String, words: Option<String> },
    /// The person's answer to an agent that this conversation's began.
    Answers(Answer),
}

/// What came of a word.
#[derive(Debug)]
pub(super) enum Heard {
    All(Option<J>),
    Done { name: String, key: String, came: Result<(), String> },
    Answered(Answer, Result<(), String>),
    Told,
}

type Speaks = Box<dyn FnMut(Word) -> Heard + Send>;

/// What is under way with the Core.
#[derive(Default)]
pub(super) struct Around {
    /// The Terminal whose conversation this is. None speaks with no Core.
    terminal: Option<u32>,
    /// How a word is said, until the thread that says them has it.
    speaks: Option<Speaks>,
    says: Option<(mpsc::Sender<Word>, mpsc::Receiver<Heard>)>,
    /// How many words were not answered yet, and how many of them ask for
    /// all of it: a second one waits its turn, a third would hear the same.
    owed: usize,
    all: usize,
    /// The cards the Core was told of.
    cards: Vec<String>,
}

impl Around {
    /// For the chat with its socket at `path`.
    pub(super) fn of(path: &Path) -> Around {
        let terminal = path.file_stem().and_then(|name| name.to_str()?.parse().ok());
        Around { terminal, speaks: terminal.map(speaks), ..Around::default() }
    }

    #[cfg(test)]
    fn tried(speaks: Speaks) -> Around {
        Around { terminal: Some(7), speaks: Some(speaks), ..Around::default() }
    }

    fn say(&mut self, word: Word) -> bool {
        if self.terminal.is_none() || word == Word::All && self.all >= 2 {
            return false;
        }
        if let Some(mut speaks) = self.speaks.take() {
            let ((says, words), (tells, heard)) = (mpsc::channel::<Word>(), mpsc::channel());
            let spoken = move || {
                for word in words {
                    if tells.send(speaks(word)).is_err() {
                        return;
                    }
                }
            };
            if std::thread::Builder::new().name("chat-around".into()).spawn(spoken).is_err() {
                return false;
            }
            self.says = Some((says, heard));
        }
        let all = word == Word::All;
        let said = self.says.as_ref().is_some_and(|(says, _)| says.send(word).is_ok());
        self.owed += usize::from(said);
        self.all += usize::from(said && all);
        said
    }

    /// Whether an answer is still to come.
    pub(super) fn waits(&self) -> bool {
        self.owed > 0
    }

    fn heard(&mut self) -> Vec<Heard> {
        let heard: Vec<Heard> = self.says.as_ref().map(|(_, heard)| heard.try_iter().collect()).unwrap_or_default();
        self.owed = self.owed.saturating_sub(heard.len());
        self.all = self.all.saturating_sub(heard.iter().filter(|heard| matches!(heard, Heard::All(_))).count());
        heard
    }

    /// Tells the Core of the open `cards`, each with what it asks, and of
    /// those that are over.
    fn asks(&mut self, cards: &[(String, String)]) {
        let over: Vec<String> = self.cards.iter().filter(|told| !cards.iter().any(|(card, _)| card == *told)).cloned().collect();
        for card in over {
            self.cards.retain(|told| *told != card);
            self.say(Word::Asks { card, words: None });
        }
        for (card, words) in cards {
            if !self.cards.contains(card) && self.say(Word::Asks { card: card.clone(), words: Some(words.clone()) }) {
                self.cards.push(card.clone());
            }
        }
    }
}

impl Host {
    /// Tells everyone what the person is to do elsewhere now, by "waits", or
    /// how the agents stand that this conversation's began, by "helpers".
    fn tells_around(&mut self, what: &str, all: Vec<J>) {
        let all = if all.is_empty() { J::Null } else { J::Arr(all) };
        self.talk.apply(Event::State(J::obj().with(what, all)), self.driver.as_mut());
    }

    /// Asks for all the Core knows, once more.
    pub(super) fn look_around(&mut self) {
        self.around.say(Word::All);
    }

    /// The person says that they did what a signal waits for: answered once
    /// the Core has it. None where the request asks something else, or is a
    /// program's, which is refused with the rest that only a person may do.
    pub(super) fn waited(&mut self, request: &J, who: &Who) -> Option<Option<String>> {
        let key = request.str("key").filter(|key| super::super::talk::valid_key(key))?;
        let name = request.str("id").filter(|_| request.str("do") == Some("waited") && !who.inside)?;
        let said = self.around.say(Word::Done { name: name.to_owned(), key: key.to_owned() });
        Some(Some(if said { String::new() } else { J::obj().with("re", key).with("error", UNHEARD).text() }))
    }

    /// The person's answer to an agent that this conversation's began:
    /// answered once that agent has it. None where the request asks
    /// something else, or that agent asks this no more.
    pub(super) fn answers_helper(&mut self, request: &J, who: &Who) -> Option<Option<String>> {
        let key = request.str("key").filter(|key| super::super::talk::valid_key(key))?;
        let asked = request.str("ask").filter(|_| request.str("do") == Some("answer") && !who.inside)?;
        let helper = self.talk.helper_that_asks(asked)?;
        let refused = |why: &str| Some(Some(J::obj().with("re", key).with("error", why).text()));
        let text = match helper::told(request) {
            Ok(text) => text,
            Err(why) => return refused(&why),
        };
        let answer = Answer { helper, text, by: who.by.clone(), key: key.to_owned() };
        if self.around.say(Word::Answers(answer)) { Some(Some(String::new())) } else { refused(UNHEARD) }
    }

    /// Takes in what the Core answered, and tells it what is asked in a
    /// conversation that is followed.
    pub(super) fn around(&mut self) {
        for heard in self.around.heard() {
            self.stirred = true;
            match heard {
                // One that is away for a moment says nothing, nor does one of
                // before: what it said last stands.
                Heard::All(told) => {
                    if let Some(told) = told {
                        for what in ["waits", "helpers"] {
                            self.tells_around(what, told.arr(what).to_vec());
                        }
                    }
                }
                Heard::Done { name, key, came } => {
                    // It waits no more before that is answered: whoever said
                    // Done sees it go once, and not come back for a moment.
                    if came.is_ok() {
                        let waits: Vec<J> = self.talk.state().arr("waits").iter().filter(|wait| wait.str("id") != Some(&name)).cloned().collect();
                        self.tells_around("waits", waits);
                    }
                    self.talk.answers_later(&key, came.map(|()| J::obj()));
                }
                Heard::Answered(answer, came) => {
                    let Answer { helper, text, by, key } = answer;
                    if came.is_ok() {
                        self.talk.helper_answered(&helper, &by, &key, text.as_deref());
                    }
                    self.talk.answers_later(&key, came.map(|()| J::obj()).map_err(helper::said));
                }
                Heard::Told => {}
            }
        }
        // One with an agent of its own says it in its Terminal (`Show`).
        if self.driver.follows() {
            let of = |id: String| Some((id.clone(), self.talk.item(&id).filter(|item| item.str("of") == Some("secret"))?));
            let cards: Vec<(String, String)> = self.talk.asks().into_iter().filter_map(of).map(|(id, item)| (id, asked(&item))).collect();
            self.around.asks(&cards);
        }
    }
}

/// Asks this computer's Core, which may be away for a moment.
#[cfg(not(test))]
fn ask_core(request: crate::wire::Request) -> Option<crate::wire::Reply> {
    use crate::wire::{MAX_FRAME, Reply, receive, send};
    const MOST: Duration = Duration::from_secs(2);
    let (word, until) = (request.encode(), Instant::now() + MOST);
    loop {
        let answer = crate::cli::local_connection(false).ok().flatten().and_then(|mut core| {
            core.writes_within(Some(MOST)).and_then(|()| core.reads_within(Some(MOST))).ok()?;
            send(&mut core, &word).ok()?;
            Reply::decode(&receive(&mut core, MAX_FRAME).ok()?)
        });
        if answer.is_some() || Instant::now() >= until {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The process of the agent in Terminal `terminal`, as the Core knows it.
#[cfg(not(test))]
pub(super) fn agent_in(terminal: u32) -> Option<crate::sys::Pid> {
    match ask_core(crate::wire::Request::Talk { id: terminal })? {
        crate::wire::Reply::Talk { pid, .. } => Some(pid).filter(|pid| *pid > 1),
        _ => None,
    }
}

#[cfg(test)]
pub(super) fn agent_in(_: u32) -> Option<crate::sys::Pid> {
    None
}

/// How a chat's program speaks with this computer's Core of Terminal
/// `terminal`.
#[cfg(not(test))]
fn speaks(terminal: u32) -> Speaks {
    use crate::questions::waits::asked_in_chat;
    use crate::wire::{Reply, Request};
    Box::new(move |word| match word {
        Word::All => Heard::All(match ask_core(Request::Around { id: terminal, words: Vec::new() }) {
            Some(Reply::Text { text }) => J::parse(&text),
            _ => None,
        }),
        Word::Done { name, key } => {
            let came = match ask_core(Request::Around { id: terminal, words: vec!["done".into(), name.clone()] }) {
                Some(Reply::Text { .. }) => Ok(()),
                Some(Reply::Failed { reason }) => Err(reason),
                _ => Err(UNHEARD.into()),
            };
            Heard::Done { name, key, came }
        }
        Word::Answers(answer) => {
            let ask = answer.helper.str("ask").unwrap_or_default().to_owned();
            let words = match &answer.text {
                Some(text) => vec!["answer".into(), ask, answer.key.clone(), text.clone()],
                None => vec!["dismiss".into(), ask],
            };
            let came = match ask_core(Request::Around { id: terminal, words }) {
                Some(Reply::Text { .. }) => Ok(()),
                Some(Reply::Failed { reason }) => Err(reason),
                _ => Err(UNHEARD.into()),
            };
            Heard::Answered(answer, came)
        }
        // One of before takes no such words: the list says nothing of it.
        Word::Asks { card, words } => {
            ask_core(Request::QuestionEvent { id: terminal, event: asked_in_chat(&card, words.as_deref()) });
            Heard::Told
        }
    })
}

/// A test's chat has no Core, and must not find the person's own.
#[cfg(test)]
fn speaks(_: u32) -> Speaks {
    Box::new(|word| match word {
        Word::All => Heard::All(None),
        Word::Done { name, key } => Heard::Done { name, key, came: Ok(()) },
        Word::Answers(answer) => Heard::Answered(answer, Ok(())),
        Word::Asks { .. } => Heard::Told,
    })
}

/// The Core's word to the chat in Terminal `terminal`, where one is shown:
/// something of what it knows of it is other now. A thread says it, for the
/// Core to wait on nobody.
pub(crate) fn stirs(terminal: u32) {
    let path = socket_path(&terminal.to_string());
    if !path.exists() {
        return;
    }
    let says = move || {
        if let Ok(mut chat) = UnixStream::connect(path) {
            let _ = chat.writes_within(Some(Duration::from_secs(2)));
            let _ = chat.write_all(b"{\"do\":\"around\"}\n");
        }
    };
    let _ = std::thread::Builder::new().name("chat-stirs".into()).spawn(says);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// One whose Core answers as many words as are let through, and the
    /// words it heard.
    fn tried() -> (Around, mpsc::Sender<()>, Arc<Mutex<Vec<Word>>>) {
        let (lets, let_through) = mpsc::channel();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = heard.clone();
        let around = Around::tried(Box::new(move |word| {
            let _ = let_through.recv();
            hears.lock().unwrap().push(word.clone());
            match word {
                Word::All => Heard::All(J::parse(r#"{"waits":[{"id":"form-742","says":"Sign in","since":5}]}"#)),
                Word::Done { name, key } => Heard::Done { name, key, came: Err("no".into()) },
                Word::Answers(answer) => Heard::Answered(answer, Ok(())),
                Word::Asks { .. } => Heard::Told,
            }
        }));
        (around, lets, heard)
    }

    fn until_heard(around: &mut Around, count: usize) -> Vec<Heard> {
        let mut all = Vec::new();
        let end = crate::patience::patience();
        while all.len() < count {
            assert!(Instant::now() < end, "{all:?}");
            all.extend(around.heard());
            std::thread::sleep(Duration::from_millis(2));
        }
        all
    }

    #[test]
    fn what_the_core_knows_is_asked_for_once_more_and_no_oftener_while_it_is_asked() {
        let (mut around, lets, words) = tried();
        assert!(!around.waits());
        // As often as it says so: the one under way may have been answered
        // just before the last change, one more hears that too.
        let said = (0..20).filter(|_| around.say(Word::All)).count();
        assert_eq!((said, around.waits()), (2, true));
        assert!(around.say(Word::Done { name: "form-742".into(), key: "k1".into() }));
        for _ in 0..3 {
            lets.send(()).unwrap();
        }
        let heard = until_heard(&mut around, 3);
        assert!(matches!(&heard[..], [Heard::All(Some(_)), Heard::All(Some(_)), Heard::Done { key, came: Err(_), .. }] if key == "k1"));
        assert!(!around.waits());
        assert_eq!(words.lock().unwrap().len(), 3);
        assert!(around.say(Word::All));
        // One in no Terminal says nothing.
        assert!(!Around::of(Path::new("/tmp/helper-abc.sock")).say(Word::All) && !Around::default().say(Word::All));
    }

    #[test]
    fn a_card_is_told_once_and_its_end_once() {
        let (mut around, lets, words) = tried();
        let card = |id: &str| (id.to_owned(), format!("Asks for {id}"));
        around.asks(&[card("i1")]);
        around.asks(&[card("i1"), card("i2")]);
        around.asks(&[card("i1"), card("i2")]);
        around.asks(&[card("i2")]);
        around.asks(&[]);
        around.asks(&[]);
        drop(lets);
        until_heard(&mut around, 4);
        let asks = |card: &str, words: Option<&str>| Word::Asks { card: card.into(), words: words.map(str::to_owned) };
        assert_eq!(*words.lock().unwrap(), [asks("i1", Some("Asks for i1")), asks("i2", Some("Asks for i2")), asks("i1", None), asks("i2", None)]);
    }
}
