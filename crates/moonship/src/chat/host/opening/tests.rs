use super::*;
use crate::chat::checkpoint::Repo;
use crate::chat::checkpoint::tests::Lab;
use crate::chat::drive::{ELSEWHERE, Message};
use crate::chat::kept::{self, Stretch};
use crate::chat::show::Show;
use crate::chat::talk::Talk;
use crate::sys::Waits as _;
use std::cell::RefCell;
use std::io::BufRead;
use std::rc::Rc;

/// An agent's own program in a Terminal as its driver tells of it: it shows
/// another conversation once the test says so.
#[derive(Debug, Default)]
struct Program {
    session: String,
    events: Vec<Event>,
    /// What each look at it brings, before all of `events` at once.
    looks: std::collections::VecDeque<Vec<Event>>,
    asked: Vec<Open>,
    sent: Vec<String>,
    /// Why it cannot be asked now, known at once.
    refuses: Option<Refusal>,
    /// It ended, or shows what another reader is for.
    over: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct There(Rc<RefCell<Program>>);

impl Driver for There {
    fn follows(&self) -> bool {
        true
    }
    fn opens(&self) -> bool {
        true
    }
    fn conversation(&self) -> Option<String> {
        Some(self.0.borrow().session.clone())
    }
    fn may_open(&mut self, _what: &Open) -> Result<(), Refusal> {
        self.0.borrow().refuses.clone().map_or(Ok(()), Err)
    }
    fn open(&mut self, what: Open) -> Result<(), Refusal> {
        self.0.borrow_mut().asked.push(what);
        Ok(())
    }
    fn events(&mut self) -> Vec<Event> {
        let mut program = self.0.borrow_mut();
        program.looks.pop_front().unwrap_or_else(|| std::mem::take(&mut program.events))
    }
    fn over(&self) -> bool {
        self.0.borrow().over
    }
    fn wake(&self) -> Option<Instant> {
        self.over().then(Instant::now)
    }
    fn send(&mut self, message: &Message) -> Result<bool, String> {
        self.0.borrow_mut().sent.push(message.text.to_owned());
        Ok(false)
    }
    fn answer(&mut self, _ask: &J, _answer: &J) -> Result<bool, String> {
        Ok(false)
    }
    fn stop(&mut self, _hard: bool) -> Result<(), String> {
        Ok(())
    }
    fn option(&mut self, _id: &str, _value: &J) -> Result<(), String> {
        Ok(())
    }
    fn act(&mut self, _item: &J, _action: &str) -> Result<(), String> {
        Ok(())
    }
    fn control(&mut self, _what: &str, _request: &J) -> Result<(), String> {
        Ok(())
    }
}

/// The program of a conversation, with nobody at it: here the one that reads
/// that in Terminal 7.
pub(crate) struct Read<Agent = There> {
    pub(crate) host: Host,
    pub(crate) there: Agent,
    keys: u32,
    /// The line of whoever asks: none, as of one that is gone by the time it
    /// is answered.
    line: RawFd,
    /// What was answered at once, by its key.
    said: HashMap<String, J>,
    /// The folder that is this one's alone, and goes with it.
    _own: Option<Own>,
}

struct Own(PathBuf);

impl Drop for Own {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Three turns, the second typed in the Terminal: such a message has no key.
const SAID: [&str; 9] = [
    r#"{"id":"i1","kind":"user","text":"One","state":"sent","key":"k1"}"#,
    r#"{"id":"t-1","kind":"turn","began":1,"end":"done"}"#,
    r#"{"id":"r1","kind":"text","text":"First.","turn":"t-1"}"#,
    r#"{"id":"u-2","kind":"user","text":"fix the tests","state":"sent","by":"Terminal"}"#,
    r#"{"id":"t-2","kind":"turn","began":2,"end":"done"}"#,
    r#"{"id":"r2","kind":"text","text":"Second.","turn":"t-2"}"#,
    r#"{"id":"u-3","kind":"user","text":"Three","state":"sent","by":"Terminal"}"#,
    r#"{"id":"t-3","kind":"turn","began":3,"end":"done"}"#,
    r#"{"id":"r3","kind":"text","text":"Third.","turn":"t-3"}"#,
];

fn read(session: &str, folder: &str, said: &[&str]) -> Read {
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!("ms-there-{}-{}", std::process::id(), LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let head = J::obj().with("agent", "codex").with("name", "Codex").with("folder", folder).with("session", session);
    let there = There(Rc::new(RefCell::new(Program { session: session.to_owned(), ..Program::default() })));
    there.0.borrow_mut().events.extend(said.iter().map(|item| Event::Set(J::parse(item).unwrap())));
    Read { _own: Some(Own(dir.clone())), ..begun(head, there, &dir.join("7.sock")) }
}

/// The program of a conversation of `head` with the agent `there`, whose
/// socket is `path`.
pub(crate) fn begun<Agent: Driver + Clone + 'static>(head: J, there: Agent, path: &Path) -> Read<Agent> {
    let listener = UnixListener::bind(path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let talk = Talk::fleeting("0123456789abcdef0123456789abcdef", head, &path.with_extension("jsonl")).unwrap();
    let mut show = Show::new("codex", false);
    show.pause(true);
    let mut host = Host::new(talk, Box::new(there.clone()), show, listener, path.to_owned(), None).unwrap();
    host.settle();
    host.look_there();
    host.settle();
    Read { host, there, keys: 0, line: -1, said: HashMap::new(), _own: None }
}

impl<Agent> Read<Agent> {
    /// A request of a person's: its key, for its answer.
    pub(crate) fn ask(&mut self, request: J) -> String {
        let key = self.asks(request);
        self.host.settle();
        key
    }

    /// The same, before the program looks at what came of it: the files kept
    /// ahead of a message are not known to be yet, however fast that was.
    pub(crate) fn asks(&mut self, request: J) -> String {
        self.keys += 1;
        let key = format!("k-{}", self.keys);
        self.hears(&key, request);
        key
    }

    fn ask_as(&mut self, key: &str, request: J) {
        self.hears(key, request);
        self.host.settle();
    }

    fn hears(&mut self, key: &str, request: J) {
        let person = Who { inside: false, by: "Ada".into() };
        let request = request.with("key", key);
        let answer = match self.host.takeback(self.line, &request, &person) {
            Some(answer) => answer,
            None => Some(self.host.talk.request(&person, &request, self.host.driver.as_mut())),
        };
        if let Some(answer) = answer.as_deref().and_then(J::parse) {
            self.said.insert(key.to_owned(), answer);
        }
    }

    pub(crate) fn answer(&self, key: &str) -> Option<J> {
        self.said.get(key).cloned().or_else(|| self.host.answer_of(key))
    }

    /// How far the message sent with `key` is, and why it did not go.
    pub(crate) fn state_of(&self, key: &str) -> (String, Option<String>) {
        let message = self.host.talk.recent(50).into_iter().find(|item| item.str("key") == Some(key)).unwrap();
        (message.str("state").unwrap().to_owned(), message.str("why").map(str::to_owned))
    }

    /// Whether the note of a going back stands there with its Undo.
    pub(crate) fn undoes(&self) -> bool {
        self.host.talk.recent(50).iter().any(|item| item.str("kind") == Some("note") && item.get("action").is_some_and(|a| a.str("id") == Some("undo")))
    }

    /// Why what waits is held.
    pub(crate) fn held(&self) -> Option<String> {
        self.host.talk.state().str("held").map(str::to_owned)
    }

    /// The last item, as it stands under everything.
    fn last(&self) -> J {
        self.host.talk.recent(1).pop().unwrap()
    }

    fn going(&self) -> Option<String> {
        self.host.talk.state().str("going").map(str::to_owned)
    }

    /// Until nothing is under way with the files.
    pub(crate) fn files_done(&mut self) {
        let until = crate::patience::patience();
        while self.host.taking.owed() {
            assert!(Instant::now() < until, "the files are never done");
            std::thread::sleep(Duration::from_millis(5));
            self.host.settle();
        }
    }
}

impl Read {
    /// The program in the Terminal tells `events`.
    fn tells(&mut self, events: Vec<Event>) {
        self.there.0.borrow_mut().events.extend(events);
        self.host.settle();
    }

    /// It shows `session` now.
    fn shows(&mut self, session: &str) {
        session.clone_into(&mut self.there.0.borrow_mut().session);
        self.tells(vec![Event::Session(session.into()), Event::Opened(Ok(session.into()))]);
    }

    /// Somebody opened `session` there, with `/clear` or `/resume`, which
    /// has `said` in it.
    fn by_hand(&mut self, session: &str, said: &[&str]) {
        session.clone_into(&mut self.there.0.borrow_mut().session);
        let items = said.iter().map(|item| Event::Set(J::parse(item).unwrap()));
        self.tells([Event::Session(session.into())].into_iter().chain(items).collect());
    }

    fn ids(&self) -> Vec<String> {
        SAID.iter().map(|item| J::parse(item).unwrap().str("id").unwrap().to_owned()).filter(|id| self.host.talk.item(id).is_some()).collect()
    }
}

pub(crate) fn rewind(message: &str) -> J {
    J::obj().with("do", "rewind").with("id", message)
}

pub(crate) fn undo() -> J {
    J::obj().with("do", "undo")
}

pub(crate) fn send(text: &str) -> J {
    J::obj().with("do", "send").with("text", text)
}

fn name(what: &str) -> String {
    format!("{what}-{}", std::process::id())
}

/// The number of a line of the agent's that closed may be that of the client
/// who came in the same round: what they say is heard.
#[test]
fn a_client_who_has_the_number_of_a_line_that_closed_is_heard() {
    let mut read = read(&name("numbers"), "", &SAID);
    let host = &mut read.host;
    host.listener.set_nonblocking(true).unwrap();
    let mut window = UnixStream::connect(&host.path).unwrap();
    host.accept();
    host.watched = host.clients.keys().copied().collect();
    host.watch_driver();
    window.write_all(b"{}\n").unwrap();
    let mut events = [EMPTY; 4];
    let heard = host.kq.wait(&mut events, Some(Duration::from_secs(5))).unwrap();
    assert!(events[..heard].iter().any(|event| host.clients.contains_key(&(event.ident as RawFd))));
}

/// What comes at the very moment a client joins is told them too: they have
/// all of it until then at once, and what comes from then on after it.
#[test]
fn a_client_misses_nothing_that_comes_as_they_join() {
    let mut read = read(&name("joins"), "", &SAID);
    let note = |n: usize| Event::Set(J::obj().with("id", format!("note-{n}")).with("kind", "note").with("text", format!("Note {n}.")));
    // Each time the loop turns there is one more of them.
    read.there.0.borrow_mut().looks = (0..4).flat_map(|n| [vec![note(n)], Vec::new()]).collect();
    let host = &mut read.host;
    host.listener.set_nonblocking(true).unwrap();
    let mut window = UnixStream::connect(&host.path).unwrap();
    host.accept();
    window.write_all(b"{\"hello\":1}\n").unwrap();
    let fd = *host.clients.keys().next().unwrap();
    host.read(fd);
    while !read.there.0.borrow().looks.is_empty() {
        host.settle();
    }
    window.set_nonblocking(true).unwrap();
    let mut told = String::new();
    let _ = std::io::Read::read_to_string(&mut window, &mut told);
    let missed: Vec<usize> = (0..4).filter(|n| !told.contains(&format!("Note {n}."))).collect();
    assert!(told.contains(r#""ready":true"#) && missed.is_empty(), "missed {missed:?}: {told}");
}

const WENT: &str = "Went back to before “fix the tests”. The files stay as they are.";

/// Edit from Here on a message typed in the Terminal, and Undo: the program
/// is asked for a copy, what went leaves the chat once it shows it, and the
/// words are answered with the conversation whose field they belong into.
#[test]
fn a_message_typed_in_the_terminal_is_gone_back_to_and_undo_shows_the_conversation_before_again() {
    let (old, new) = (name("back-old"), name("back-new"));
    let mut read = read(&old, "", &SAID);
    let key = read.ask(rewind("u-2"));
    assert_eq!((read.answer(&key), read.going().as_deref(), read.ids().len()), (None, Some("back"), 9), "nothing goes before the Terminal shows it");
    assert!(matches!(&read.there.0.borrow().asked[..], [Open::Before { message, previous: Some(turn) }] if message.str("id") == Some("u-2") && turn == "t-1"));
    assert!(matches!(went::found("codex", &old, None), Some(Found::Cut(_))), "kept before anything changed");
    read.tells(vec![Event::Copied(new.clone())]);
    assert!(matches!(went::found("codex", &new, None), Some(Found::There(_))));
    read.shows(&new);
    let answer = read.answer(&key).unwrap();
    assert_eq!((answer.str("text"), answer.str("session"), answer.flag("ok")), (Some("fix the tests"), Some(new.as_str()), true));
    assert_eq!((read.ids(), read.going()), (vec!["i1".to_owned(), "t-1".into(), "r1".into()], None));
    let note = read.last();
    assert_eq!((note.str("text"), note.get("action").and_then(|a| a.str("id"))), (Some(WENT), Some("undo")));
    assert_eq!(went::found("codex", &old, None), None);

    let key = read.ask(J::obj().with("do", "act").with("action", "undo").with("id", note.str("id").unwrap()));
    assert_eq!((read.answer(&key), read.going().as_deref()), (None, Some("undo")));
    assert_eq!(read.there.0.borrow().asked.last(), Some(&Open::Again { session: old.clone() }));
    // What went is told again from the agent's own record.
    read.tells(SAID[3..].iter().map(|item| Event::Set(J::parse(item).unwrap())).collect());
    read.shows(&old);
    assert_eq!(read.answer(&key).unwrap().str("session"), Some(old.as_str()));
    assert_eq!((read.ids().len(), read.last().str("id"), went::found("codex", &new, None)), (9, Some("r3"), None));
    let key = read.ask(undo());
    assert_eq!(read.answer(&key).unwrap().str("error"), Some(open::TOO_LATE));
}

/// A message sent while it goes stands as one on its way, goes to the
/// conversation that comes, and makes the going back final; so does one
/// typed in the Terminal later.
#[test]
fn a_message_sent_while_it_goes_back_goes_after_it_and_makes_it_final() {
    let (old, new, third) = (name("while-old"), name("while-new"), name("while-third"));
    let mut read = read(&old, "", &SAID);
    read.ask(rewind("u-3"));
    let sent = read.ask(send("Three, better"));
    let second = read.ask(send("and four"));
    let of = |read: &Read, key: &str| {
        let answer = read.host.talk.recent(20).into_iter().find(|item| item.str("key") == Some(key)).unwrap();
        answer.str("state").unwrap().to_owned()
    };
    assert_eq!((of(&read, &sent).as_str(), of(&read, &second).as_str(), read.there.0.borrow().sent.len()), ("sending", "waiting", 0));
    // Nothing else is chosen or gone back to meanwhile.
    for request in [rewind("i1"), undo(), J::obj().with("do", "clear"), J::obj().with("do", "option").with("id", "model").with("value", "x"), J::obj().with("do", "compact")] {
        let key = read.ask(request);
        assert_eq!(read.answer(&key).and_then(|a| a.str("error").map(str::to_owned)).as_deref(), Some(open::CHANGES));
    }
    read.shows(&new);
    assert_eq!(read.there.0.borrow().sent, ["Three, better", "and four"], "each once, in order");
    let note = read.host.talk.recent(20).into_iter().find(|item| item.str("kind") == Some("note")).unwrap();
    assert_eq!((note.str("text"), note.get("action")), (Some("Went back to before “Three”. The files stay as they are."), None));
    assert_eq!(went::found("codex", &new, None), None);

    // Without one, the note waits until something is typed in the Terminal.
    read.tells(vec![Event::Set(J::parse(r#"{"id":"t-4","kind":"turn","began":4,"end":"done"}"#).unwrap())]);
    for item in read.host.talk.recent(20).into_iter().filter(|item| item.str("kind") == Some("user") && item.str("state") != Some("sent")) {
        read.tells(vec![Event::Sent(item.str("id").unwrap().into())]);
    }
    read.ask(rewind("u-2"));
    read.shows(&third);
    assert!(read.last().get("action").is_some());
    read.tells(vec![Event::Set(J::parse(r#"{"id":"u-9","kind":"user","text":"Typed there","state":"sent","by":"Terminal"}"#).unwrap())]);
    assert_eq!(went::found("codex", &third, None), None);
    let key = read.ask(undo());
    assert_eq!(read.answer(&key).unwrap().str("error"), Some(open::TOO_LATE));
}

/// The program shows what it showed: nothing is gone, the message sent for
/// what was to come is not sent to what stayed, and what Undo could undo
/// before, it still can.
#[test]
fn where_it_does_not_go_back_all_is_as_it_was_and_the_undo_before_it_still_is_there() {
    let (old, new) = (name("not-old"), name("not-new"));
    let mut read = read(&old, "", &SAID);
    read.ask(rewind("u-3"));
    read.shows(&new);
    let ids = read.ids();
    // Known at once: nothing begins, and the button goes with it.
    read.there.0.borrow_mut().refuses = Some(open::unsent());
    let key = read.ask(rewind("u-2"));
    let answer = read.answer(&key).unwrap();
    assert_eq!((answer.str("error"), answer.str("offer")), (open::unsent().why.as_str().into(), Some("terminal")));
    assert_eq!((read.there.0.borrow().asked.len(), read.going()), (1, None));
    read.there.0.borrow_mut().refuses = None;
    // Asked, and it did not.
    let key = read.ask(rewind("u-2"));
    let sent = read.ask(send("for what was to come"));
    read.tells(vec![Event::Opened(Err(open::not_back("Codex")))]);
    assert_eq!(read.answer(&key).unwrap().str("error"), Some("Codex did not go back. Nothing was changed."));
    let message = read.host.talk.recent(20).into_iter().find(|item| item.str("key") == Some(&sent)).unwrap();
    assert_eq!((message.str("state"), message.str("text"), read.there.0.borrow().sent.len()), (Some("failed"), Some("for what was to come"), 0));
    assert_eq!((read.ids(), read.going()), (ids, None));
    assert!(matches!(went::found("codex", &new, None), Some(Found::There(went)) if went.from == old), "the first going back can be undone still");
    // Nor did it say anything at all.
    let key = read.ask(undo());
    read.host.late_there(Instant::now() + open::MOST + LONGER);
    read.host.settle();
    assert_eq!(read.answer(&key).unwrap().str("error"), Some("Codex did not undo it. Nothing was changed."));
    let key = read.ask(undo());
    read.shows(&old);
    assert_eq!(read.answer(&key).unwrap().str("session"), Some(old.as_str()));
}

/// The program opens the copy after all, long after it was waited for: the
/// chat says so, and has its Undo as the next reader of it would.
#[test]
fn a_copy_that_opens_after_it_was_given_up_is_a_going_back_with_its_undo() {
    let (old, new) = (name("late-old"), name("late-new"));
    let mut read = read(&old, "", &SAID);
    let key = read.ask(rewind("u-2"));
    read.tells(vec![Event::Copied(new.clone())]);
    read.tells(vec![Event::Opened(Err(open::not_back("Codex")))]);
    assert!(read.answer(&key).unwrap().str("error").is_some() && !read.undoes());
    read.by_hand(&new, &SAID[..3]);
    assert_eq!((read.last().str("text"), read.undoes()), (Some(WENT), true));
    let key = read.ask(undo());
    assert_eq!(read.there.0.borrow().asked.last(), Some(&Open::Again { session: old.clone() }));
    read.shows(&old);
    assert!(read.answer(&key).unwrap().flag("ok") && !read.undoes());
}

/// Moonship, or the computer, stops at each step: the next program that
/// reads the conversation the Terminal shows says the truth of it.
#[test]
fn wherever_it_stops_the_next_reader_says_what_became_of_it() {
    let (old, new) = (name("stop-old"), name("stop-new"));
    let cut = |session: &str, said: &[&str]| {
        let read = read(session, "", said);
        let last = read.last();
        (last.str("text").unwrap_or_default().to_owned(), last.get("action").is_some())
    };
    // Before the copy, and before the program was asked to open it.
    for copied in [false, true] {
        let mut read = read(&old, "", &SAID);
        read.ask(rewind("u-2"));
        if copied {
            read.tells(vec![Event::Copied(new.clone())]);
        }
        drop(read);
        assert_eq!(cut(&old, &SAID), (open::CUT_SHORT.to_owned(), false), "copied: {copied}");
        assert_eq!(cut(&old, &SAID).0, "Third.", "said once");
        // The copy nobody opened is no conversation anyone is at.
        if let Some(Found::There(went)) = went::found("codex", &new, None) {
            went.over("codex");
        }
    }
    // As the program had opened it, and after that.
    for told in [false, true] {
        let mut read = read(&old, "", &SAID);
        read.ask(rewind("u-2"));
        read.tells(vec![Event::Copied(new.clone())]);
        if told {
            read.shows(&new);
        }
        drop(read);
        assert_eq!(cut(&new, &SAID[..3]), (WENT.to_owned(), true), "told: {told}");
    }
    // Undo works from there too.
    let mut again = read(&new, "", &SAID[..3]);
    let key = again.ask(undo());
    assert_eq!(again.there.0.borrow().asked, [Open::Again { session: old.clone() }]);
    // Stopped in the undo: it can be asked once more.
    drop(again);
    assert_eq!(cut(&new, &SAID[..3]), (WENT.to_owned(), true));
    let _ = key;
    // Something was typed there while nobody read it: nothing to undo.
    let typed = r#"{"id":"u-7","kind":"user","text":"Typed there","state":"sent","by":"Terminal"}"#;
    let more: Vec<&str> = SAID[..3].iter().copied().chain([typed]).collect();
    assert_eq!(cut(&new, &more), ("Typed there".to_owned(), false));
    assert_eq!(cut(&new, &SAID[..3]).0, "First.");
}

/// A client that lost its line asks again with the same key: it is answered
/// once it is over, and what was asked happens once.
#[test]
fn whoever_asks_again_with_the_same_key_gets_the_one_answer() {
    let (old, new) = (name("key-old"), name("key-new"));
    let mut read = read(&old, "", &SAID);
    let key = read.ask(rewind("u-2"));
    read.host.opens.left(-1);
    read.ask_as(&key, rewind("u-2"));
    assert_eq!((read.answer(&key), read.there.0.borrow().asked.len()), (None, 1));
    read.shows(&new);
    let answer = read.answer(&key).unwrap();
    read.ask_as(&key, rewind("u-2"));
    assert_eq!((read.answer(&key), read.there.0.borrow().asked.len()), (Some(answer), 1));
}

/// New Conversation: a note, and what was said before it stands above and is
/// not gone back to, as it is another conversation's.
#[test]
fn a_new_conversation_leaves_the_one_before_whole_and_not_to_be_gone_back_to() {
    let (old, new) = (name("new-old"), name("new-new"));
    let mut read = read(&old, "", &SAID);
    let key = read.ask(J::obj().with("do", "clear"));
    assert_eq!((read.there.0.borrow().asked.last(), read.going().as_deref()), (Some(&Open::New), Some("new")));
    read.shows(&new);
    assert_eq!(read.answer(&key).unwrap().str("session"), Some(new.as_str()));
    assert_eq!((read.last().str("text"), read.ids().len()), (Some("A new conversation began in the Terminal."), 9));
    let key = read.ask(rewind("u-2"));
    assert_eq!(read.answer(&key).unwrap().str("error"), Some("That message is in the conversation before this one."));
    // Its own first message has nothing before it.
    read.tells(vec![Event::Set(J::parse(r#"{"id":"u-4","kind":"user","text":"Anew","state":"sent","by":"Terminal"}"#).unwrap()), Event::Set(J::parse(r#"{"id":"t-4","kind":"turn","began":4,"end":"done"}"#).unwrap())]);
    read.ask(rewind("u-4"));
    assert!(matches!(read.there.0.borrow().asked.last(), Some(Open::Before { previous: None, .. })));
}

/// What stands behind what was said in the Terminal before: a line as what it
/// is of, a message as its words and how far it is.
fn since(read: &Read) -> Vec<String> {
    let of = |item: &J| match item.str("kind") {
        Some("note") => format!("— {} —", item.str("of").unwrap_or("?")),
        _ => format!("{} ({})", item.str("text").unwrap_or_default(), item.str("state").or(item.str("end")).unwrap_or_default()),
    };
    read.host.talk.recent(50).iter().skip_while(|item| item.str("id") != Some("r3")).skip(1).map(of).collect()
}

fn anew(text: &str) -> J {
    send(text).with("anew", true)
}

/// A new conversation that begins with a message: its line and the message
/// are in the chat as it is sent, and the message goes once the Terminal shows
/// the new one. The chat is called by it from then on.
#[test]
fn a_message_begins_a_new_conversation_in_the_terminal_and_goes_once_that_is_there() {
    let (old, new) = (name("first-old"), name("first-new"));
    let mut read = read(&old, "", &SAID);
    assert_eq!(read.host.talk.title(), Some("One"));
    let key = read.ask(anew("Draw the logo"));
    assert_eq!((read.there.0.borrow().asked.clone(), read.going().as_deref(), read.answer(&key)), (vec![Open::New], Some("new"), None));
    assert_eq!((since(&read), read.there.0.borrow().sent.len()), (vec!["— new —".to_owned(), "Draw the logo (sending)".into()], 0));
    read.shows(&new);
    let answer = read.answer(&key).unwrap();
    let message = read.host.talk.item(answer.str("id").unwrap()).unwrap();
    assert_eq!((message.str("text"), answer.str("session")), (Some("Draw the logo"), Some(new.as_str())));
    assert_eq!((read.there.0.borrow().sent.clone(), read.ids().len()), (vec!["Draw the logo".to_owned()], 9));
    assert_eq!(since(&read), ["— new —", "Draw the logo (sending)"]);
    assert_eq!(read.host.talk.title(), Some("Draw the logo"));
    // What was said before is not gone back to, and it has nothing before it.
    let id = message.str("id").unwrap();
    read.tells(vec![Event::Sent(id.into()), Event::Set(J::parse(r#"{"id":"t-4","kind":"turn","began":4,"end":"done"}"#).unwrap())]);
    let key = read.ask(rewind("u-2"));
    assert_eq!(read.answer(&key).unwrap().str("error"), Some("That message is in the conversation before this one."));
    read.ask(rewind(id));
    assert!(matches!(read.there.0.borrow().asked.last(), Some(Open::Before { previous: None, .. })));
}

/// What is written while the Terminal opens it goes into it too, behind the
/// first.
#[test]
fn a_message_sent_as_a_new_conversation_opens_goes_behind_its_first() {
    let mut read = read(&name("behind-old"), "", &SAID);
    read.ask(anew("Draw the logo"));
    let key = read.ask(send("And its colours"));
    assert_eq!(since(&read), ["— new —", "Draw the logo (sending)", "And its colours (waiting)"]);
    read.shows(&name("behind-new"));
    assert!(read.answer(&key).unwrap().flag("ok"));
    assert_eq!(read.there.0.borrow().sent.first().map(String::as_str), Some("Draw the logo"));
    assert!(since(&read)[2].starts_with("And its colours (") && read.state_of(&key).1.is_none(), "{:?}", since(&read));
}

/// The Terminal does not take it: no line stays, nothing goes into the
/// conversation that stayed, and the message is in the field of whoever sent
/// it again. Where they are gone by then it stands there as not sent.
#[test]
fn a_new_conversation_that_does_not_come_gives_its_message_back() {
    let old = name("stays-old");
    let mut read = read(&old, "", &SAID);
    read.line = 99;
    let key = read.ask(anew("Draw the logo"));
    let next = read.ask(send("And its colours"));
    read.tells(vec![Event::Opened(Err(open::in_the_terminal()))]);
    assert_eq!(read.answer(&key).unwrap().str("error"), Some(open::in_the_terminal().why.as_str()));
    assert_eq!((since(&read), read.going()), (vec!["And its colours (failed)".to_owned()], None));
    assert_eq!((read.state_of(&next).1.as_deref(), read.host.talk.title()), (Some(STAYED), Some("One")));
    read.line = -1;
    read.ask(anew("Draw the logo"));
    read.tells(vec![Event::Opened(Err(open::in_the_terminal()))]);
    assert_eq!(since(&read), ["And its colours (failed)", "Draw the logo (failed)"]);
    assert!(read.there.0.borrow().sent.is_empty());
}

/// Nothing changes where it cannot begin: the program is asked nothing.
#[test]
fn what_forbids_a_new_conversation_is_said_before_its_message_leaves_the_field() {
    let mut read = read(&name("forbids"), "", &SAID);
    let refused = |read: &mut Read, request: J| {
        let key = read.ask(request);
        read.answer(&key).unwrap().str("error").unwrap_or_default().to_owned()
    };
    let quiet = || J::obj().with("follows", true).with("phase", J::Null);
    assert_eq!(refused(&mut read, anew(" ")), crate::chat::NO_WORDS);
    read.tells(vec![Event::State(quiet().with("phase", "working"))]);
    assert_eq!(refused(&mut read, anew("Draw")), "It works now: stop it first.");
    read.tells(vec![Event::State(quiet().with("phase", "asking"))]);
    assert_eq!(refused(&mut read, anew("Draw")), "Answer what it asks first.");
    read.tells(vec![Event::State(quiet())]);
    read.there.0.borrow_mut().refuses = Some(open::unsent());
    assert_eq!(refused(&mut read, anew("Draw")), open::unsent().why);
    assert_eq!((since(&read), read.there.0.borrow().asked.len(), read.going()), (Vec::new(), 0, None));
    // A program in a Terminal is no person.
    let inside = Who { inside: true, by: "Terminal 4".into() };
    let answer = read.host.takeback(-1, &anew("Draw").with("key", "in"), &inside).flatten().and_then(|line| J::parse(&line)).unwrap();
    assert_eq!(answer.str("error"), Some(crate::chat::talk::BY_A_PERSON));
}

/// `/clear` typed there, then a message with the field's own new conversation
/// still waiting: that is as new as it can be, and one line stands. Another
/// conversation chosen there is not called a new one.
#[test]
fn what_the_terminal_began_is_told_from_what_it_went_to_and_begun_no_second_time() {
    let mut read = read(&name("one-typed-there"), "", &SAID);
    read.ask(J::obj().with("do", "draft").with("text", "Draw").with("anew", true));
    read.by_hand(&name("new-typed-there"), &[]);
    let draft = read.host.talk.take_out().iter().rev().find_map(|line| J::parse(line)?.get("draft").cloned());
    assert_eq!((since(&read), draft.map(|draft| draft.flag("anew"))), (vec!["— new —".to_owned()], None));
    let key = read.ask(anew("Draw the logo"));
    assert_eq!((read.answer(&key).unwrap().flag("ok"), read.there.0.borrow().asked.len()), (true, 0));
    assert_eq!(since(&read), ["— new —", "Draw the logo (sending)"]);
    read.by_hand(&name("other-typed-there"), &[r#"{"id":"u-9","kind":"user","text":"Water the plants","state":"sent","by":"Terminal"}"#, r#"{"id":"t-9","kind":"turn","began":9,"end":"done"}"#]);
    assert_eq!(since(&read)[2..], ["— other —", "Water the plants (sent)", " (done)"]);
    assert_eq!(read.host.talk.title(), Some("Water the plants"));
}

/// What forbids it is said in its own words, and nothing is asked of the
/// program.
#[test]
fn what_forbids_going_back_is_said_and_nothing_is_begun() {
    let old = name("no-old");
    let mut read = read(&old, "", &SAID);
    let refused = |read: &mut Read, state: J, request: J| {
        read.tells(vec![Event::State(state)]);
        let key = read.ask(request);
        let answer = read.answer(&key).unwrap();
        (answer.str("error").unwrap_or_default().to_owned(), answer.str("offer").map(str::to_owned))
    };
    let quiet = || J::obj().with("follows", true).with("phase", J::Null).with("back", J::Null);
    assert_eq!(refused(&mut read, quiet().with("phase", "working"), rewind("u-2")).0, "It works now: stop it first.");
    assert_eq!(refused(&mut read, quiet().with("phase", "asking"), rewind("u-2")).0, "Answer what it asks first.");
    assert_eq!(refused(&mut read, quiet().with("phase", "working"), J::obj().with("do", "clear")).0, "It works now: stop it first.");
    let older = open::older("Claude Code", "2.1.336");
    assert_eq!(refused(&mut read, quiet().with("back", older.json()), rewind("u-2")), (older.why.clone(), Some("terminal".into())));
    assert_eq!(refused(&mut read, quiet(), rewind("r2")).0, "There is no such message.");
    let steered = J::parse(r#"{"id":"u-5","kind":"user","text":"Into it","state":"sent","turn":"t-3"}"#).unwrap();
    read.tells(vec![Event::Set(steered)]);
    assert_eq!(refused(&mut read, quiet(), rewind("u-5")).0, "Go back to the message that began that turn.");
    assert_eq!(refused(&mut read, quiet(), rewind("u-2").with("files", true)).0, "This turn has no checkpoint of its files.");
    assert_eq!((read.there.0.borrow().asked.len(), went::found("codex", &old, None)), (0, None));
}

/// A chat that goes on from an answer here reads its beginning from this
/// program, in parts.
#[test]
fn a_copy_up_to_an_answer_is_told_in_parts() {
    let mut read = read(&name("copy"), "", &SAID);
    let long = "x".repeat(700 << 10);
    read.tells(vec![Event::Set(J::obj().with("id", "r1").with("kind", "text").with("text", long.as_str()).with("turn", "t-1")), Event::Set(J::obj().with("id", "r2").with("kind", "text").with("text", long.as_str()).with("turn", "t-2"))]);
    let (mut items, mut parts) = (Vec::new(), 0);
    let copied = loop {
        parts += 1;
        let part = read.host.talk.copy_part("r2", items.len()).unwrap();
        items.extend(part.arr("items").iter().cloned());
        if let Some(rest) = part.get("copy") {
            break crate::chat::talk::Copied::of(rest, items).unwrap();
        }
    };
    let ids: Vec<&str> = copied.items.iter().filter_map(|item| item.str("id")).collect();
    assert_eq!((parts, ids), (2, vec!["i1", "t-1", "r1", "u-2", "t-2", "r2"]));
    assert_eq!((copied.turn.as_str(), copied.after.as_deref(), copied.head.str("agent")), ("t-2", Some("u-3"), Some("codex")));
    assert!(read.host.talk.copy_part("r9", 0).is_err());
}

/// Work in conversation `session` from `from` to `to` that wrote `files`, as
/// it is kept beside the Core.
fn worked(lab: &Lab, session: &str, (from, to): (f64, f64), files: &[(&str, &str)]) -> Stretch {
    let (repo, name) = (Repo::of(&lab.dir).unwrap(), kept::name("codex", session).unwrap());
    let folder = std::fs::canonicalize(&lab.dir).unwrap().to_str().unwrap().to_owned();
    let before = repo.take(&name, "before").unwrap();
    files.iter().for_each(|(path, text)| lab.write(path, text));
    let after = repo.take(&name, "after").unwrap();
    let counts = Some((files.len() as u64, 1, 0).into());
    Stretch { terminal: 7, folder, from, to: Some(to), before: Some(before.tree), head: before.head, after: Some(after.tree), then: after.head, counts, ..Stretch::default() }
}

/// A repository whose first turn made a file and whose second changed one,
/// and the program that reads the conversation with what was kept of them
/// beside the Core.
fn with_files(lab: &Lab, session: &str) -> Read {
    let worked = |at: f64, files: &[(&str, &str)]| worked(lab, session, (at, at), files);
    let stretches = vec![worked(1.0, &[("src/first.rs", "fn first() {}\n")]), worked(2.0, &[("src/a.rs", "fn a() { by the turn }\n")]), worked(3.0, &[])];
    kept::put("codex", session, stretches);
    read(session, lab.dir.to_str().unwrap(), &SAID)
}

/// The same in a project with a second repository, `server`, that joined it
/// after the first turn: the two turns since changed a file there.
fn with_two(web: &Lab, server: &Lab, session: &str) -> Read {
    use crate::chat::several::tests::{place, tell};
    let there = |lab: &Lab| std::fs::canonicalize(&lab.dir).unwrap();
    tell(&[place("a1", "web", &there(web)), place("b2", "server", &there(server))]);
    let own = [(1.0, "fn a() {}\n"), (2.0, "fn a() { by the turn }\n"), (3.0, "fn a() { by the third }\n")].map(|(at, text)| worked(web, session, (at, at), &[("src/a.rs", text)]));
    let others = [(2.0, "listen 80\n"), (3.0, "listen 81\n")].map(|(at, text)| Stretch { other: true, ..worked(server, session, (at, at), &[("conf", text)]) });
    kept::put("codex", session, own.into_iter().chain(others).collect());
    read(session, web.dir.to_str().unwrap(), &SAID)
}

/// What the turn's card says it changed.
fn card(read: &Read, turn: &str) -> Option<f64> {
    read.host.talk.item(turn)?.num("files").filter(|files| *files > 0.0)
}

/// A turn that broke off and went on, as after an error, was at work twice.
/// Its card says what it changed in all, once that is counted.
#[test]
fn a_turn_that_rested_in_its_middle_is_counted_as_one() {
    let lab = Lab::new("there-rested");
    let session = name("rested");
    let first = worked(&lab, &session, (1_000.0, 4_000.0), &[("src/a.rs", "fn a() { once }\n")]);
    let second = worked(&lab, &session, (6_000.0, 9_000.0), &[("src/a.rs", "fn a() { twice }\nfn b() {}\n"), ("src/c.rs", "fn c() {}\n")]);
    kept::put("codex", &session, vec![first.clone(), second.clone()]);
    let turn = r#"{"id":"t-1","kind":"turn","began":1000,"ms":8000,"end":"done"}"#;
    let mut read = read(&session, lab.dir.to_str().unwrap(), &[SAID[0], turn, SAID[2]]);
    read.files_done();
    let turn = read.host.talk.item("t-1").unwrap();
    assert_eq!((turn.num("files"), turn.num("add"), turn.num("del")), (Some(2.0), Some(3.0), Some(1.0)));
    let tree = |key: &str| turn.get("checkpoint")?.str(key).map(str::to_owned);
    assert_eq!((tree("before"), tree("base"), tree("after")), (first.before, None, second.after));
}

/// The three turns, the third still at work.
const WORKS: [&str; 8] = [SAID[0], SAID[1], SAID[2], SAID[3], SAID[4], SAID[5], SAID[6], r#"{"id":"t-3","kind":"turn","began":3}"#];

/// Each way what waits is held as a turn ends: a person stopped it, it
/// failed, its plan is used up.
const HOLDS: [&str; 3] = ["stopped", "failed", "plan"];

/// A message waits for the turn that runs, which ends so that it is held
/// (`HOLDS`): its key, and why it waits.
fn held(read: &mut Read, how: &str) -> (String, String) {
    let key = read.ask(send("and the docs").with("when", "after"));
    match how {
        "stopped" => {
            read.ask(J::obj().with("do", "stop"));
            read.tells(vec![Event::Ended("stopped")]);
        }
        "plan" => read.tells(vec![Event::State(J::obj().with("usedUp", true)), Event::Ended("failed")]),
        _ => read.tells(vec![Event::Ended("failed")]),
    }
    assert_eq!((read.state_of(&key), read.there.0.borrow().sent.len()), (("waiting".into(), None), 0), "{how}");
    let why = read.held().unwrap();
    (key, why)
}

/// What waited its turn already, held, is no message sent since: it waits
/// on, Undo is there and undoes, and Resume sends it once.
#[test]
fn messages_that_were_held_as_it_went_back_wait_on_and_undo_is_there() {
    let mut reasons = Vec::new();
    for how in HOLDS {
        let (old, new) = (name(&format!("held-{how}-old")), name(&format!("held-{how}-new")));
        let mut read = read(&old, "", &WORKS);
        let (waits, why) = held(&mut read, how);
        let still = |read: &Read| assert_eq!((read.state_of(&waits), read.held().as_deref(), read.there.0.borrow().sent.len()), (("waiting".into(), None), Some(why.as_str()), 0), "{how}");
        let key = read.ask(rewind("u-2"));
        read.tells(vec![Event::Copied(new.clone())]);
        read.shows(&new);
        assert_eq!(read.answer(&key).unwrap().str("session"), Some(new.as_str()), "{how}");
        still(&read);
        assert!(read.undoes() && matches!(went::found("codex", &new, None), Some(Found::There(_))), "{how}: no Undo, though no message went");
        let key = read.ask(undo());
        read.tells(WORKS[3..].iter().map(|item| Event::Set(J::parse(item).unwrap().with("end", "stopped"))).collect());
        read.shows(&old);
        assert_eq!(read.answer(&key).unwrap().str("session"), Some(old.as_str()), "{how}");
        still(&read);
        assert!(!read.undoes(), "{how}");
        read.ask(J::obj().with("do", "go"));
        assert_eq!(read.there.0.borrow().sent, ["and the docs"], "{how}");
        reasons.push(why);
    }
    reasons.dedup();
    assert_eq!(reasons.len(), HOLDS.len(), "{reasons:?}");
}

/// Where the program does not go back, or not undo it, or begins a new
/// conversation, they wait on as they did, for the same reason.
#[test]
fn messages_that_were_held_wait_on_where_it_does_not_go_back_and_in_a_new_conversation() {
    for how in HOLDS {
        let (old, new) = (name(&format!("stays-{how}-old")), name(&format!("stays-{how}-new")));
        let mut read = read(&old, "", &WORKS);
        let (waits, why) = held(&mut read, how);
        let still = |read: &Read, at: &str| assert_eq!((read.state_of(&waits), read.held().as_deref(), read.there.0.borrow().sent.len()), (("waiting".into(), None), Some(why.as_str()), 0), "{how}, {at}");
        read.ask(rewind("u-2"));
        read.tells(vec![Event::Opened(Err(open::not_back("Codex")))]);
        still(&read, "as it did not go back");
        // One sent meanwhile was meant for what was to come: it alone is
        // not sent, and what waited is held as before it.
        read.ask(rewind("u-2"));
        let sent = read.ask(send("fix them all"));
        read.tells(vec![Event::Opened(Err(open::not_back("Codex")))]);
        assert_eq!(read.state_of(&sent).0, "failed", "{how}");
        still(&read, "beside one sent meanwhile");
        read.ask(rewind("u-2"));
        read.shows(&new);
        read.ask(undo());
        read.tells(vec![Event::Opened(Err(open::not_undone("Codex")))]);
        still(&read, "as it did not undo it");
        assert!(read.undoes(), "{how}");
        let key = read.ask(J::obj().with("do", "clear"));
        read.shows(&name(&format!("stays-{how}-third")));
        assert!(read.answer(&key).unwrap().flag("ok"), "{how}");
        still(&read, "in a new conversation");
    }
}

/// A message sent while it goes back makes that final, held ones or not,
/// and goes as in any chat: it takes a person's pause away, and what waited
/// goes before it; past what a failed turn holds it goes alone.
#[test]
fn a_message_sent_while_it_goes_back_beside_held_ones_makes_it_final_and_goes() {
    for how in HOLDS {
        let (old, new) = (name(&format!("beside-{how}-old")), name(&format!("beside-{how}-new")));
        let mut read = read(&old, "", &WORKS);
        let (waits, why) = held(&mut read, how);
        read.ask(rewind("u-2"));
        let sent = read.ask(send("fix them all"));
        assert_eq!(read.there.0.borrow().sent.len(), 0, "{how}");
        read.shows(&new);
        assert!(!read.undoes() && went::found("codex", &new, None).is_none(), "{how}: Undo though a message went");
        let goes = |read: &Read, texts: &[&str]| assert_eq!(read.there.0.borrow().sent, texts, "{how}");
        if how == "stopped" {
            read.host.settle();
            goes(&read, &["and the docs", "fix them all"]);
        } else {
            goes(&read, &["fix them all"]);
            assert_eq!((read.state_of(&waits).0.as_str(), read.held()), ("waiting", Some(why)), "{how}");
        }
        assert_eq!(read.state_of(&sent).0, "sending", "{how}");
    }
}

/// The files go back with it and come again with Undo, also where a message
/// was held meanwhile: none went.
#[test]
fn undo_brings_the_files_back_beside_a_held_message() {
    let lab = Lab::new("there-held");
    let (old, new) = (name("held-files-old"), name("held-files-new"));
    drop(with_files(&lab, &old));
    let mut read = read(&old, lab.dir.to_str().unwrap(), &WORKS);
    let (waits, _) = held(&mut read, "stopped");
    read.ask(rewind("u-2").with("files", true));
    read.files_done();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
    read.shows(&new);
    assert!(read.undoes());
    let key = read.ask(undo());
    read.files_done();
    read.shows(&old);
    let answer = read.answer(&key).unwrap();
    assert_eq!((answer.str("error"), lab.read("src/a.rs").as_deref()), (None, Some("fn a() { by the turn }\n")));
    assert_eq!(read.state_of(&waits).0, "waiting");
}

/// One that is about to go by itself, its files just being kept, waits for
/// the conversation that comes: the one before would answer it while the
/// files are taken back.
#[test]
fn a_message_about_to_go_by_itself_waits_for_the_conversation_that_comes() {
    let lab = Lab::new("there-next");
    let (old, new) = (name("next-old"), name("next-new"));
    drop(with_files(&lab, &old));
    let mut read = read(&old, lab.dir.to_str().unwrap(), &WORKS);
    read.ask(send("and the docs").with("when", "after"));
    read.tells(vec![Event::Ended("done")]);
    assert!(read.there.0.borrow().sent.is_empty(), "its files are kept first");
    let key = read.ask(rewind("u-2").with("files", true));
    read.files_done();
    assert_eq!((read.there.0.borrow().sent.len(), lab.read("src/a.rs").as_deref()), (0, Some("fn a() {}\n")), "typed into the conversation before");
    read.shows(&new);
    assert!(read.answer(&key).unwrap().flag("ok"));
    read.files_done();
    assert_eq!(read.there.0.borrow().sent, ["and the docs"]);
    read.host.settle();
    assert!(!read.undoes(), "a message went since");
}

/// A going back cut short leaves the one before it as it was: the next
/// reader has that one's Undo.
#[test]
fn a_second_going_back_cut_short_leaves_the_undo_of_the_first() {
    let lab = Lab::new("there-twice");
    let (old, new) = (name("twice-old"), name("twice-new"));
    let mut first = with_files(&lab, &old);
    let saved = |text: &str| lab.write("src/first.rs", text);
    first.ask(rewind("u-3"));
    first.tells(vec![Event::Copied(new.clone())]);
    first.shows(&new);
    first.files_done();
    first.ask(rewind("u-2").with("files", true));
    first.files_done();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
    drop(first);
    let mut next = read(&new, lab.dir.to_str().unwrap(), &SAID[..6]);
    next.files_done();
    let notes: Vec<String> = next.host.talk.recent(20).iter().filter(|item| item.str("kind") == Some("note")).map(|item| item.str("text").unwrap().to_owned()).collect();
    assert_eq!(notes, ["Going back was cut short. The conversation is as it was, and so are its files.", "Went back to before “Three”. The files stay as they are."]);
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() { by the turn }\n"));
    assert!(next.undoes());
    saved("mine\n");
    let key = next.ask(undo());
    assert_eq!(next.there.0.borrow().asked, [Open::Again { session: old.clone() }]);
    next.shows(&old);
    assert_eq!((next.answer(&key).unwrap().str("session"), lab.read("src/first.rs").as_deref()), (Some(old.as_str()), Some("mine\n")));
}

/// But not beside a message sent while its files are put right: that one
/// goes, and makes the first final.
#[test]
fn a_message_sent_while_a_cut_short_one_is_put_right_makes_the_first_final() {
    let lab = Lab::new("there-twice-sent");
    let (old, new) = (name("twice-sent-old"), name("twice-sent-new"));
    let mut first = with_files(&lab, &old);
    first.ask(rewind("u-3"));
    first.shows(&new);
    first.files_done();
    first.ask(rewind("u-2").with("files", true));
    first.files_done();
    drop(first);
    let mut next = read(&new, lab.dir.to_str().unwrap(), &SAID[..6]);
    next.ask(send("go on"));
    next.files_done();
    assert_eq!((next.there.0.borrow().sent.len(), lab.read("src/a.rs").as_deref()), (1, Some("fn a() { by the turn }\n")));
    next.host.settle();
    assert!(!next.undoes() && went::found("codex", &new, None).is_none(), "Undo though a message went");
}

/// The files go back before the conversation is asked for, are put back
/// where that does not come, and come again with Undo.
#[test]
fn the_files_go_back_first_and_are_put_back_where_the_conversation_does_not_follow() {
    let lab = Lab::new("there-files");
    let (old, new) = (name("files-old"), name("files-new"));
    let mut read = with_files(&lab, &old);
    let turned = "fn a() { by the turn }\n";
    let back = rewind("u-2").with("files", true);
    let key = read.ask(back.clone());
    assert_eq!((read.going().as_deref(), read.there.0.borrow().asked.len()), (Some("back"), 0));
    read.files_done();
    assert_eq!((lab.read("src/a.rs").as_deref(), read.there.0.borrow().asked.len()), (Some("fn a() {}\n"), 1), "the files first, then the conversation");
    assert!(matches!(went::found("codex", &old, None), Some(Found::Cut(went)) if went.files.len() == 1), "kept before a file changed");
    // Saved by the person in those seconds: it stays.
    lab.write("src/person.rs", "mine\n");
    read.tells(vec![Event::Opened(Err(open::not_back("Codex")))]);
    read.files_done();
    assert_eq!(read.answer(&key).unwrap().str("error"), Some("Codex did not go back. Nothing was changed."));
    assert_eq!((lab.read("src/a.rs").as_deref(), lab.read("src/person.rs").as_deref(), went::found("codex", &old, None)), (Some(turned), Some("mine\n"), None));

    let key = read.ask(back);
    read.files_done();
    read.shows(&new);
    assert_eq!(read.answer(&key).unwrap().str("session"), Some(new.as_str()));
    assert_eq!(read.last().str("text"), Some("Went back to before “fix the tests”. The files were taken back too."));
    // Undo that the program does not follow leaves both gone back.
    let key = read.ask(undo());
    read.files_done();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some(turned));
    read.tells(vec![Event::Opened(Err(open::not_undone("Codex")))]);
    read.files_done();
    assert_eq!((read.answer(&key).unwrap().str("error"), lab.read("src/a.rs").as_deref()), (Some("Codex did not undo it. Nothing was changed."), Some("fn a() {}\n")));
    let key = read.ask(undo());
    read.files_done();
    read.shows(&old);
    assert_eq!((read.answer(&key).unwrap().str("session"), lab.read("src/a.rs").as_deref()), (Some(old.as_str()), Some(turned)));
}

/// In every repository of the project where that is asked, each to where it
/// was as the first of those turns began that it had; and as in the first
/// alone, all of it is put back where the conversation does not follow, and
/// comes again with Undo, also in the next program that reads it.
#[test]
fn the_files_of_every_repository_go_back_and_come_again_together() {
    let (web, server) = (Lab::new("there-two-web"), Lab::new("there-two-server"));
    let (old, new) = (name("two-old"), name("two-new"));
    let mut read = with_two(&web, &server, &old);
    let checkpoint = |read: &Read, turn: &str| read.host.talk.item(turn).unwrap().get("checkpoint").cloned().unwrap();
    assert!(checkpoint(&read, "t-1").get("others").is_none(), "it joined the project later");
    let second = checkpoint(&read, "t-2");
    assert_eq!((second.str("name"), second.arr("others")[0].str("name"), second.arr("others")[0].num("files")), (Some("web"), Some("server"), Some(1.0)));
    let files = || (web.read("src/a.rs").unwrap(), server.read("conf"));
    let turned = ("fn a() { by the third }\n".to_owned(), Some("listen 81\n".to_owned()));
    let gone = ("fn a() {}\n".to_owned(), None);
    assert_eq!(files(), turned);

    let all = rewind("u-2").with("files", true).with("all", true);
    let key = read.ask(all.clone());
    read.files_done();
    assert_eq!(files(), gone);
    assert!(matches!(went::found("codex", &old, None), Some(Found::Cut(went)) if went.files.len() == 2), "kept of both before a file changed");
    read.tells(vec![Event::Opened(Err(open::not_back("Codex")))]);
    read.files_done();
    assert_eq!((read.answer(&key).unwrap().str("error"), files()), (Some("Codex did not go back. Nothing was changed."), turned.clone()));

    // Stopped with the files gone back: the next reader puts both back.
    read.ask(all.clone());
    read.files_done();
    assert_eq!(files(), gone);
    drop(read);
    let mut read = self::read(&old, web.dir.to_str().unwrap(), &SAID);
    read.files_done();
    assert_eq!(files(), turned);

    let key = read.ask(all);
    read.files_done();
    read.shows(&new);
    assert_eq!((read.answer(&key).unwrap().str("session"), files()), (Some(new.as_str()), gone.clone()));
    let note = "Went back to before “fix the tests”. The files were taken back too, in web and server.";
    assert_eq!(read.last().str("text"), Some(note));
    drop(read);
    let mut next = self::read(&new, web.dir.to_str().unwrap(), &SAID[..3]);
    assert_eq!(next.last().str("text"), Some(note));
    // Undo that the program does not follow leaves both gone back.
    next.ask(undo());
    next.files_done();
    assert_eq!(files(), turned);
    next.tells(vec![Event::Opened(Err(open::not_undone("Codex")))]);
    next.files_done();
    assert_eq!(files(), gone);
    next.ask(undo());
    next.files_done();
    next.shows(&old);
    assert_eq!(files(), turned);
}

/// A window or phone that shows the first repository alone takes back that
/// one's files and no other's; and where one cannot go back, none does.
#[test]
fn the_files_go_back_in_the_first_alone_as_asked_or_in_all_or_none() {
    let (web, server) = (Lab::new("there-first-web"), Lab::new("there-first-server"));
    let (old, new) = (name("first-old"), name("first-new"));
    let mut read = with_two(&web, &server, &old);
    let files = || (web.read("src/a.rs").unwrap(), server.read("conf"));
    let turned = files();
    read.ask(rewind("u-2").with("files", true));
    read.files_done();
    assert_eq!(files(), ("fn a() {}\n".to_owned(), turned.1.clone()));
    read.shows(&new);
    assert_eq!(read.last().str("text"), Some("Went back to before “fix the tests”. The files were taken back too, in web. Those in server stay as they are."));
    read.ask(undo());
    read.files_done();
    read.shows(&old);
    assert_eq!(files(), turned);
    read.files_done();
    // The checkpoints of the second are gone.
    let mut read = self::read(&old, web.dir.to_str().unwrap(), &SAID);
    Repo::of(&server.dir).unwrap().forget(&kept::name("codex", &old).unwrap()).unwrap();
    let key = read.ask(rewind("u-2").with("files", true).with("all", true));
    read.files_done();
    let answer = read.answer(&key).unwrap();
    let error = answer.str("error").unwrap();
    assert!(error.starts_with("server could not be taken back: ") && error.ends_with(" Nothing was changed."), "{error}");
    assert_eq!((files(), read.there.0.borrow().asked.len(), read.going(), went::found("codex", &old, None)), (turned, 0, None, None));
}

/// An agent that works above its repositories has no files of its own.
#[test]
fn an_agent_above_its_repositories_has_the_files_of_each() {
    let (web, server) = (Lab::new("there-above-web"), Lab::new("there-above-server"));
    let old = name("above");
    drop(with_two(&web, &server, &old));
    let above = web.dir.parent().unwrap();
    assert!(!above.join(".git").exists());
    let mut read = self::read(&old, above.to_str().unwrap(), &SAID);
    assert_eq!((card(&read, "t-2"), read.host.talk.outside_git), (Some(1.0), false));
    let key = read.ask(rewind("u-2").with("files", true).with("all", true));
    read.files_done();
    assert_eq!((read.answer(&key), web.read("src/a.rs").as_deref(), server.read("conf")), (None, Some("fn a() {}\n"), None));
}

/// Another conversation is opened in the Terminal by hand while files are
/// taken back, or brought back by Undo: the program is asked nothing in that
/// one, the files are put back as they were, and it is said why.
#[test]
fn another_conversation_opened_by_hand_while_files_go_back_leaves_all_as_it_was() {
    let lab = Lab::new("there-hand");
    let (old, new, third) = (name("hand-old"), name("hand-new"), name("hand-third"));
    let (turned, gone) = ("fn a() { by the turn }\n", "fn a() {}\n");
    let mut read = with_files(&lab, &old);
    let key = read.ask(rewind("u-2").with("files", true));
    let sent = read.ask(send("for what was to come"));
    read.by_hand(&third, &[]);
    read.files_done();
    assert_eq!((read.answer(&key).and_then(|a| a.str("error").map(str::to_owned)).as_deref(), lab.read("src/a.rs").as_deref()), (Some(ELSEWHERE), Some(turned)));
    assert_eq!(read.state_of(&sent), ("failed".to_owned(), Some(ELSEWHERE.to_owned())));
    assert_eq!((read.there.0.borrow().asked.len(), read.going(), went::found("codex", &old, None)), (0, None, None));
    // Undo in the copy, which keeps its way back for whoever shows it next.
    let lab = Lab::new("there-hand-undo");
    let mut read = with_files(&lab, &old);
    read.ask(rewind("u-2").with("files", true));
    read.files_done();
    read.shows(&new);
    let key = read.ask(undo());
    read.by_hand(&third, &[]);
    read.files_done();
    assert_eq!((read.answer(&key).and_then(|a| a.str("error").map(str::to_owned)).as_deref(), lab.read("src/a.rs").as_deref()), (Some(ELSEWHERE), Some(gone)));
    assert_eq!((read.there.0.borrow().asked.len(), read.going(), read.undoes()), (1, None, false));
    let mut next = self::read(&new, lab.dir.to_str().unwrap(), &SAID[..3]);
    assert!(next.undoes());
    next.ask(undo());
    next.files_done();
    next.shows(&old);
    assert_eq!(lab.read("src/a.rs").as_deref(), Some(turned));
}

/// What is kept of the conversation that was opened by hand is looked for
/// once the files are done: it was gone back in, and Undo is there.
#[test]
fn the_undo_of_a_conversation_opened_by_hand_while_files_go_back_is_there() {
    let lab = Lab::new("there-hand-look");
    let (old, new, other) = (name("hands-old"), name("hands-new"), name("hands-other"));
    let said = [
        r#"{"id":"v-1","kind":"user","text":"Four","state":"sent","by":"Terminal"}"#,
        r#"{"id":"w-1","kind":"turn","began":4,"end":"done"}"#,
        r#"{"id":"v-2","kind":"user","text":"Five","state":"sent","by":"Terminal"}"#,
        r#"{"id":"w-2","kind":"turn","began":5,"end":"done"}"#,
    ];
    let mut first = read(&old, "", &said);
    first.ask(rewind("v-2"));
    first.shows(&new);
    drop(first);
    let mut read = with_files(&lab, &other);
    read.ask(rewind("u-2").with("files", true));
    read.by_hand(&new, &said[..2]);
    read.files_done();
    assert!(read.undoes());
    let key = read.ask(undo());
    assert_eq!(read.there.0.borrow().asked, [Open::Again { session: old.clone() }]);
    read.shows(&old);
    assert!(read.answer(&key).unwrap().flag("ok"));
}

/// The Terminal shows what another reader is for, or a chat begins in it,
/// while files are taken back: this one ends once they are as they were and
/// whoever asked was told.
#[test]
fn the_program_ends_only_once_files_that_go_back_are_as_they_were() {
    for begins in [false, true] {
        let lab = Lab::new(&format!("there-ends-{begins}"));
        let old = name(&format!("ends-{begins}"));
        let mut read = with_files(&lab, &old);
        // They wait for those of the last turn, which are still being kept.
        let kept = kept::read("codex", &old).unwrap().stretches;
        let mut open = kept.clone();
        open.last_mut().unwrap().to = None;
        kept::put("codex", &old, open);
        let back = rewind("u-2").with("files", true);
        let key = read.ask(back.clone());
        let path = read.host.path.clone();
        read.there.0.borrow_mut().over = !begins;
        let (session, socket) = (old.clone(), path.clone());
        let client = std::thread::spawn(move || {
            let says = |lines: &str| {
                let mut client = UnixStream::connect(&socket).unwrap();
                client.reads_within(Some(crate::patience::PATIENCE)).unwrap();
                client.write_all(format!("{{\"hello\":1,\"app\":\"test\",\"last\":0}}\n{lines}").as_bytes()).unwrap();
                let mut lines = std::io::BufReader::new(client).lines().map_while(Result::ok).filter_map(|line| J::parse(&line));
                assert!(lines.next().is_some(), "it ended with the files under way");
                lines
            };
            // Asked again on a line of its own: the answer comes there.
            let yields = if begins { "{\"do\":\"yield\"}\n" } else { "" };
            let mut asked = says(&format!("{}\n{yields}", back.with("key", key.as_str()).text()));
            // Once another is heard, that was.
            drop(says(""));
            kept::put("codex", &session, kept);
            asked.find(|line| line.str("re") == Some(key.as_str()))
        });
        read.host.run().unwrap();
        let answer = client.join().unwrap().unwrap();
        assert_eq!((answer.str("error"), lab.read("src/a.rs").as_deref()), (Some(ELSEWHERE), Some("fn a() { by the turn }\n")), "{begins}");
        assert_eq!((read.there.0.borrow().asked.len(), went::found("codex", &old, None), path.exists()), (0, None, false), "{begins}");
    }
}

/// The copy a going back opens keeps what is known of the files of the
/// turns it has, for whoever reads it next, and goes back in them too.
#[test]
fn the_copy_keeps_the_files_of_the_turns_it_has() {
    let lab = Lab::new("there-copy");
    let (old, new) = (name("copy-old"), name("copy-new"));
    let mut first = with_files(&lab, &old);
    assert_eq!((card(&first, "t-1"), card(&first, "t-2"), card(&first, "t-3")), (Some(1.0), Some(1.0), None));
    first.ask(rewind("u-2"));
    first.shows(&new);
    // Told all the while.
    assert_eq!(card(&first, "t-1"), Some(1.0));
    first.files_done();
    assert_eq!((card(&first, "t-1"), kept::read("codex", &new).unwrap().stretches.len()), (Some(1.0), 1));
    // And gone back to with its files once the old one is forgotten.
    Repo::of(&lab.dir).unwrap().forget(&kept::name("codex", &old).unwrap()).unwrap();
    let mut next = read(&new, lab.dir.to_str().unwrap(), &SAID[..3]);
    assert_eq!(card(&next, "t-1"), Some(1.0));
    next.ask(rewind("i1").with("files", true));
    next.files_done();
    assert_eq!((lab.read("src/first.rs"), lab.read("src/a.rs").as_deref()), (None, Some("fn a() { by the turn }\n")), "the files stayed as they were with the first going back");
}

/// A copy that goes on as another account has what is kept of the files of its
/// turns, and goes back in them for itself, also once this one is gone.
#[test]
fn a_copy_of_all_of_it_has_the_files_of_its_turns_too() {
    let lab = Lab::new("there-carried");
    let (here, there) = (name("carried-here"), name("carried-there"));
    let mut first = with_files(&lab, &here);
    first.host.files_go_to(&there);
    first.files_done();
    let times = |session: &str| kept::read("codex", session).unwrap().stretches.iter().map(|stretch| (stretch.from, stretch.to)).collect::<Vec<_>>();
    assert_eq!((times(&here).len(), times(&there)), (3, times(&here)));
    drop(first);
    Repo::of(&lab.dir).unwrap().forget(&kept::name("codex", &here).unwrap()).unwrap();
    let mut copy = read(&there, lab.dir.to_str().unwrap(), &SAID);
    assert_eq!((card(&copy, "t-1"), card(&copy, "t-2"), card(&copy, "t-3")), (Some(1.0), Some(1.0), None));
    copy.ask(rewind("u-2").with("files", true));
    copy.files_done();
    assert_eq!((lab.read("src/first.rs").as_deref(), lab.read("src/a.rs").as_deref()), (Some("fn first() {}\n"), Some("fn a() {}\n")));
}

/// Stopped once the files had gone back: the next reader puts them back.
#[test]
fn files_gone_back_with_no_conversation_after_them_are_put_back_by_the_next_reader() {
    let lab = Lab::new("there-cut");
    let old = name("cut-old");
    let mut first = with_files(&lab, &old);
    first.ask(rewind("u-2").with("files", true));
    first.files_done();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some("fn a() {}\n"));
    drop(first);
    let mut next = read(&old, lab.dir.to_str().unwrap(), &SAID);
    // A message meanwhile waits for the files.
    next.ask(send("go on"));
    assert_eq!(next.there.0.borrow().sent.len(), 0);
    next.files_done();
    let note = next.host.talk.recent(20).into_iter().find(|item| item.str("kind") == Some("note")).unwrap();
    assert_eq!(note.str("text"), Some("Going back was cut short. The conversation is as it was, and so are its files."));
    assert_eq!((lab.read("src/a.rs").as_deref(), went::found("codex", &old, None)), (Some("fn a() { by the turn }\n"), None));
    next.files_done();
    assert_eq!(next.there.0.borrow().sent, ["go on"]);
}

/// Stopped between the files and the conversation, going back or in its
/// Undo: whichever conversation the agent's program shows, the next reader
/// says of the files what is so, and Undo has all of it back.
#[test]
fn wherever_it_stopped_the_next_reader_knows_whether_the_files_went() {
    let lab = Lab::new("there-stopped");
    let folder = lab.dir.to_str().unwrap();
    let (turned, gone) = ("fn a() { by the turn }\n", "fn a() {}\n");
    let (old, new) = (name("stopped-old"), name("stopped-new"));
    let mut first = with_files(&lab, &old);
    first.ask(rewind("u-2").with("files", true));
    first.files_done();
    first.tells(vec![Event::Copied(new.clone())]);
    drop(first);
    // The program had opened the copy by then.
    let mut next = read(&new, folder, &SAID[..3]);
    assert_eq!((next.last().str("text"), lab.read("src/a.rs").as_deref()), (Some("Went back to before “fix the tests”. The files were taken back too."), Some(gone)));
    next.ask(undo());
    next.files_done();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some(turned));
    drop(next);
    // It had not opened the old one yet, with its files there again.
    let mut next = read(&new, folder, &SAID[..3]);
    assert_eq!(next.last().str("text"), Some(WENT));
    next.ask(undo());
    next.shows(&old);
    assert_eq!((next.undoes(), lab.read("src/a.rs").as_deref()), (false, Some(turned)));
    drop(next);
    // It opened a copy only once the files of it were put back.
    let late = name("stopped-late");
    let mut first = read(&old, folder, &SAID);
    first.ask(rewind("u-2").with("files", true));
    first.files_done();
    first.tells(vec![Event::Copied(late.clone())]);
    drop(first);
    let mut next = read(&old, folder, &SAID);
    next.files_done();
    assert_eq!(lab.read("src/a.rs").as_deref(), Some(turned));
    drop(next);
    let next = read(&late, folder, &SAID[..3]);
    assert_eq!((next.last().str("text"), next.undoes()), (Some(WENT), true));
}
