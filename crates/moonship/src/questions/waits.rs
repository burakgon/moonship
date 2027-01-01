//! A signal that says in words what the person is to do outside the
//! conversation: "Sign in at App Store Connect", with the page's address. It
//! stands over the field of that conversation and at its row until the agent
//! resolves it, the person says Done or the agent's program ends; and an
//! agent waits for that with `moonship signal wait`, as a command in the
//! background that ends then.

use super::{Change, Event, Key, MAX_ITEMS, Open, Provider, Source};
use crate::chat::js::J;
use crate::sys;
use crate::wire::{self, Reader, Writer};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// The most its words say, and an address.
const WORDS: usize = 200;
const LINK: usize = 2048;
/// How many that ended are remembered of a Terminal.
const OVER: usize = 32;
/// How long `signal wait` waits where nothing else is said, and at most.
const WAITS: u64 = 30 * 60;
const LONGEST: u64 = 24 * 60 * 60;
/// How often it asks.
const EVERY: Duration = Duration::from_millis(500);

const USAGE: &str = "use signal open ID [COUNT], signal open ID --says WORDS [--url ADDRESS], signal resolve ID [ITEM] or signal wait ID [SECONDS]. Use a unique opaque id and 1-based items";
const OLDER: &str = "upgrade the running Moonship Core to use signal";

/// What the person reads of a signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Says {
    /// The signal's id, as its agent gave it.
    pub id: String,
    pub says: String,
    /// Where they do it. Empty where nothing was said.
    pub url: String,
    /// When it began, in seconds since 1970.
    pub since: u64,
}

impl Says {
    pub(super) fn write(&self, w: &mut Writer) {
        w.str(&self.id).str(&self.says).str(&self.url).u64(self.since);
    }

    pub(super) fn read(r: &mut Reader<'_>) -> Option<Says> {
        let says = Says { id: r.str()?, says: r.str()?, url: r.str()?, since: r.u64()? };
        says.fits().then_some(says)
    }

    fn fits(&self) -> bool {
        valid(&self.id) && !self.says.is_empty() && self.says.chars().count() <= WORDS && self.url.len() <= LINK
    }

    /// The same signal in other words: whether they are others.
    pub(super) fn reword(&mut self, new: Says) -> bool {
        let new = Says { since: self.since, ..new };
        let other = *self != new;
        *self = new;
        other
    }

    fn json(&self) -> J {
        let told = J::obj().with("id", self.id.as_str()).with("says", self.says.as_str()).with("since", self.since * 1000);
        if self.url.is_empty() { told } else { told.with("url", self.url.as_str()) }
    }
}

/// One that ended, by its id, and whether the person said Done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Over {
    id: String,
    done: bool,
}

/// How a signal with words stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    Open,
    /// The person said that it is done.
    Done,
    /// It ended otherwise: the agent resolved it, or the program went.
    Ended,
    Unknown,
}

impl Stands {
    fn word(self) -> &'static str {
        match self {
            Stands::Open => "open",
            Stands::Done => "done",
            Stands::Ended => "resolved",
            Stands::Unknown => "unknown",
        }
    }
}

impl Open {
    /// What Terminal `id` waits for in words, the newest: and whether it is
    /// asked in its conversation, not to be done elsewhere.
    pub fn says(&self, id: u32) -> Option<(&Says, bool)> {
        let all = self.active.get(&id)?.says.iter();
        all.max_by_key(|(_, says)| says.since).map(|(source, says)| (says, source.provider == Provider::Chat))
    }

    /// What the person is to do elsewhere for Terminal `id`, the oldest
    /// first, as its chat tells it.
    pub fn waits(&self, id: u32) -> J {
        let mut all: Vec<&Says> = self.active.get(&id).into_iter().flat_map(|p| &p.says).filter(|(source, _)| source.provider == Provider::Local).map(|(_, says)| says).collect();
        all.sort_by_key(|says| says.since);
        J::Arr(all.into_iter().map(Says::json).collect())
    }

    /// The person did what the signal `name` of Terminal `id` waits for:
    /// whether it was open.
    pub fn done(&mut self, id: u32, name: &str) -> bool {
        let Some(p) = self.active.get_mut(&id) else { return false };
        let of: Vec<Source> = p.says.iter().filter(|(source, says)| source.provider == Provider::Local && says.id == name).map(|(source, _)| *source).collect();
        let before = p.groups.len();
        let mut retired = Vec::new();
        for source in &of {
            if let Some(says) = p.says.remove(source) {
                retired.push((*source, p.groups.remove(source).unwrap_or_default(), says));
            }
        }
        self.finish(id, before);
        for (source, items, says) in retired {
            self.remember(id, source, items);
            self.ended(id, says, true);
        }
        !of.is_empty()
    }

    pub(super) fn ended(&mut self, id: u32, says: Says, done: bool) {
        let over = self.over.entry(id).or_default();
        over.retain(|over| over.id != says.id);
        if over.len() == OVER {
            over.pop_front();
        }
        over.push_back(Over { id: says.id, done });
    }

    pub fn stands(&self, id: u32, name: &str) -> Stands {
        if self.active.get(&id).is_some_and(|p| p.says.values().any(|says| says.id == name)) {
            return Stands::Open;
        }
        match self.over.get(&id).and_then(|over| over.iter().find(|over| over.id == name)) {
            Some(over) if over.done => Stands::Done,
            Some(_) => Stands::Ended,
            None => Stands::Unknown,
        }
    }

    /// Whether there are words of any, which a Core of before cannot read.
    pub fn has_words(&self) -> bool {
        !self.over.is_empty() || self.active.values().any(|p| !p.says.is_empty())
    }

    /// The words, behind all that a Core of before reads.
    pub fn write_words(&self, w: &mut Writer) {
        let with: Vec<_> = self.active.iter().flat_map(|(id, p)| p.says.iter().map(move |(source, says)| (id, source, says))).collect();
        w.u32(with.len() as u32);
        for (&id, source, says) in with {
            w.u32(id).u32(source.pid as u32).u64(source.started).u32(source.provider as u32).bytes(&source.thread);
            says.write(w);
        }
        let over: Vec<_> = self.over.iter().flat_map(|(id, over)| over.iter().map(move |over| (id, over))).collect();
        w.u32(over.len() as u32);
        for (&id, over) in over {
            w.u32(id).str(&over.id).u32(over.done.into());
        }
    }

    pub fn read_words(&mut self, r: &mut Reader<'_>) -> Option<()> {
        for _ in 0..r.u32()? {
            let id = r.u32()?;
            let (pid, started, provider, thread) = (r.u32()? as sys::Pid, r.u64()?, Provider::read(r), r.bytes()?);
            let says = Says { id: r.text()?, says: r.text()?, url: r.text()?, since: r.u64()? };
            // One that nothing open is of says nothing.
            if let (Some(provider), Ok(thread)) = (provider, thread.try_into())
                && let source = (Source { pid, started, provider, thread })
                && let Some(p) = self.active.get_mut(&id).filter(|p| p.groups.contains_key(&source))
                && says.fits()
            {
                p.says.insert(source, says);
            }
        }
        for _ in 0..r.u32()? {
            let id = r.u32()?;
            let over = Over { id: r.str()?, done: r.u32()? != 0 };
            self.over.entry(id).or_default().push_back(over);
        }
        Some(())
    }

    #[cfg(test)]
    pub(super) fn words_of(&self, id: u32) -> Vec<&str> {
        self.active.get(&id).into_iter().flat_map(|p| p.says.values()).map(|says| says.says.as_str()).collect()
    }
}

/// Whether `id` can be a signal's.
fn valid(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-:".contains(&b))
}

/// The conversation of a signal, by its id: nothing of that is told but this.
fn thread(id: &str) -> (Key, impl Fn(usize) -> Key) {
    let key = format!("moonship.signal.v1:{id}");
    (sys::sha256(key.as_bytes()), move |n| sys::sha256(format!("{key}\0{n}").as_bytes()))
}

/// One line of words, as a row has room for: none where there is nothing.
fn one_line(words: &str) -> Option<String> {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let line: String = line.chars().filter(|c| !c.is_control()).take(WORDS).collect();
    Some(line).filter(|line| !line.is_empty())
}

/// Whether `url` opens in a browser.
pub fn opens(url: &str) -> bool {
    let web = ["https://", "http://"].iter().any(|scheme| url.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')));
    web && url.len() <= LINK && !url.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn event(provider: Provider, id: &str, change: Change, says: Option<(String, String)>) -> Event {
    let says = says.map(|(says, url)| Says { id: id.to_owned(), says, url, since: crate::core::seconds() });
    Event { provider, thread: thread(id).0, change, says }
}

/// What a conversation followed in its Terminal asks of the person and the
/// agent's own Status does not tell, by the id of its card: in `words`, or
/// over where there are none.
pub fn asked_in_chat(id: &str, words: Option<&str>) -> Event {
    match words.and_then(one_line) {
        Some(words) => event(Provider::Chat, id, Change::Opened(vec![thread(id).1(1)]), Some((words, String::new()))),
        None => event(Provider::Chat, id, Change::End, None),
    }
}

/// Explicit reports from a local agent or plugin. Keep the ID opaque and
/// stable across retries; a guessed Terminal number cannot target a sibling.
pub fn signal(args: &[&str]) -> Result<(), String> {
    let (event, plain) = told_by(args)?;
    let id = terminal()?;
    match (told(id, event)?, plain) {
        // One that ended counts no more, whatever is said of it: the agent
        // would wait for a person who sees nothing.
        (Told::Taken, Some(_)) if how(id, args[1])?.is_some_and(|how| how != "open") => Err(format!("{} is over already: open another, with an id of its own", args[1])),
        (Told::Taken, _) => Ok(()),
        // A Core of before knows no words: it counts the signal, as it did.
        (Told::Older, Some(plain)) => match told(id, plain)? {
            Told::Taken => Ok(()),
            Told::Older => Err(OLDER.into()),
        },
        (Told::Older, None) => Err(OLDER.into()),
    }
}

/// What `args` report, and the same without its words where it has some.
fn told_by(args: &[&str]) -> Result<(Event, Option<Event>), String> {
    let [action @ ("open" | "resolve"), id, tail @ ..] = args else { return Err(USAGE.into()) };
    if !valid(id) {
        return Err(USAGE.into());
    }
    let (_, item) = thread(id);
    let number = |n: &str| n.parse::<usize>().ok().filter(|n| (1..=MAX_ITEMS).contains(n)).ok_or(USAGE);
    match (*action, tail) {
        ("open", [n]) => Ok((event(Provider::Local, id, Change::Opened((1..=number(n)?).map(item).collect()), None), None)),
        ("resolve", []) => Ok((event(Provider::Local, id, Change::End, None), None)),
        ("resolve", [n]) => Ok((event(Provider::Local, id, Change::Submitted(vec![item(number(n)?)]), None), None)),
        ("open", tail) => {
            let (mut says, mut url) = (None, String::new());
            let mut tail = tail.iter();
            while let Some(flag) = tail.next() {
                match (*flag, tail.next()) {
                    ("--says", Some(words)) => says = Some(one_line(words).ok_or("Say in a few words what the person is to do.")?),
                    ("--url", Some(address)) if opens(address) => url = (*address).to_owned(),
                    ("--url", Some(_)) => return Err("The link is one that opens in a browser, as https://appstoreconnect.apple.com.".into()),
                    _ => return Err(USAGE.into()),
                }
            }
            let plain = || event(Provider::Local, id, Change::Opened(vec![item(1)]), None);
            match says {
                Some(says) => Ok((event(Provider::Local, id, Change::Opened(vec![item(1)]), Some((says, url))), Some(plain()))),
                None if url.is_empty() => Ok((plain(), None)),
                None => Err("Say with --says what the person is to do there.".into()),
            }
        }
        _ => Err(USAGE.into()),
    }
}

fn terminal() -> Result<u32, String> {
    crate::cli::terminal_it_needs().filter(|&id| id != 0).ok_or_else(|| "run signal from the agent in its own Moonship Terminal".into())
}

/// How the signal `name` of Terminal `id` stands, as a word; none where no
/// Core says so now.
fn how(id: u32, name: &str) -> Result<Option<String>, String> {
    match crate::cli::ask_running(&wire::Request::Around { id, words: vec!["stands".into(), name.into()] }) {
        Ok(Some(wire::Reply::Text { text })) => Ok(Some(text)),
        Ok(Some(wire::Reply::Failed { reason })) if reason != "malformed request" => Err(reason),
        Ok(Some(_)) => Err(OLDER.into()),
        Ok(None) | Err(_) => Ok(None),
    }
}

enum Told {
    Taken,
    /// The Core is of before such an event.
    Older,
}

fn told(id: u32, event: Event) -> Result<Told, String> {
    match crate::cli::ask_running(&wire::Request::QuestionEvent { id, event }).map_err(|e| e.to_string())? {
        Some(wire::Reply::Done) => Ok(Told::Taken),
        Some(wire::Reply::Failed { reason }) if reason != "malformed request" => Err(reason),
        None => Err("there is no running Moonship Terminal".into()),
        _ => Ok(Told::Older),
    }
}

/// How `moonship signal wait` ends where nobody said Done and the agent did
/// not resolve it in time.
const TIMED_OUT: u8 = 4;

/// `moonship signal wait ID [SECONDS]`: until the person did what the signal
/// waits for, or it ended otherwise. It says which, and ends with a number of
/// its own where it waited in vain.
pub fn wait(args: &[&str]) -> Result<u8, String> {
    let (id, seconds) = match args {
        [id] => (*id, WAITS),
        [id, seconds] => (*id, seconds.parse().ok().filter(|seconds| *seconds <= LONGEST).ok_or(USAGE)?),
        _ => return Err(USAGE.into()),
    };
    if !valid(id) {
        return Err(USAGE.into());
    }
    let terminal = terminal()?;
    let until = Instant::now() + Duration::from_secs(seconds);
    // The Core is away for a moment while it is updated.
    let mut away = None::<Instant>;
    loop {
        match how(terminal, id)?.as_deref() {
            Some("open") => away = None,
            Some("unknown") => return Err(format!("no signal {id} says what it waits for: open it first with --says")),
            Some(how) => {
                println!("{how}");
                return Ok(0);
            }
            None if away.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(60) => {}
            None => return Err("there is no running Moonship Terminal".into()),
        }
        if Instant::now() >= until {
            println!("timed out");
            return Ok(TIMED_OUT);
        }
        std::thread::sleep(EVERY.min(until.saturating_duration_since(Instant::now())));
    }
}

impl Open {
    /// Answers what `Request::Around` asks of the signals of Terminal `id`:
    /// how one stands, as a word.
    pub fn told(&self, id: u32, name: &str) -> &'static str {
        self.stands(id, name).word()
    }
}

/// Of each Terminal, the words of its signals.
pub(super) type Words = BTreeMap<Source, Says>;

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(id: &str, says: &str, since: u64) -> Event {
        let (mut event, _) = told_by(&["open", id, "--says", says, "--url", "https://appstoreconnect.apple.com"]).unwrap();
        event.says.as_mut().unwrap().since = since;
        event
    }

    fn sent(event: Event) -> Event {
        let bytes = wire::Request::QuestionEvent { id: 8, event }.encode();
        match wire::Request::decode(&bytes[4..]) {
            Some(wire::Request::QuestionEvent { event, .. }) => event,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_signal_says_what_the_person_is_to_do_and_where() {
        let mut open = Open::default();
        assert!(open.apply(8, 3, 12, sent(opened("form-742", "Sign in at\n App Store Connect", 1_700_000_000))).unwrap());
        assert_eq!(open.count(8), 1);
        let (says, asks) = open.says(8).unwrap();
        assert_eq!((says.id.as_str(), says.says.as_str(), says.url.as_str(), asks), ("form-742", "Sign in at App Store Connect", "https://appstoreconnect.apple.com", false));
        assert_eq!(open.waits(8).text(), r#"[{"id":"form-742","says":"Sign in at App Store Connect","since":1700000000000,"url":"https://appstoreconnect.apple.com"}]"#);
        assert_eq!(open.stands(8, "form-742"), Stands::Open);
        assert_eq!(open.stands(8, "other"), Stands::Unknown);
        // Told again in other words, it is the one that stands.
        assert!(open.apply(8, 3, 12, sent(opened("form-742", "Sign in and accept", 1_700_000_900))).unwrap());
        assert!(!open.apply(8, 3, 12, sent(opened("form-742", "Sign in and accept", 1_700_000_900))).unwrap());
        assert_eq!((open.count(8), open.words_of(8)), (1, vec!["Sign in and accept"]));
        assert_eq!(open.says(8).unwrap().0.since, 1_700_000_000);
        // The newest is what the row says, all of them what the chat has.
        assert!(open.apply(8, 3, 12, sent(opened("code", "Read the code on your phone", 1_700_000_100))).unwrap());
        assert_eq!(open.says(8).unwrap().0.id, "code");
        assert_eq!(open.waits(8).as_arr().len(), 2);
    }

    #[test]
    fn it_ends_by_done_by_the_agent_or_with_its_program_and_who_waits_hears_which() {
        let mut open = Open::default();
        for id in ["one", "two", "three"] {
            open.apply(8, 3, 12, opened(id, "Sign in", 5)).unwrap();
        }
        // One of another Terminal, or none of that name.
        assert!(!open.done(9, "one") && !open.done(8, "four"));
        let before = open.revision(8);
        assert!(open.done(8, "one"));
        assert!(!open.done(8, "one"));
        assert_ne!(open.revision(8), before);
        let (resolve, _) = told_by(&["resolve", "two"]).unwrap();
        assert!(open.apply(8, 3, 12, resolve).unwrap());
        assert_eq!((open.stands(8, "one"), open.stands(8, "two"), open.stands(8, "three")), (Stands::Done, Stands::Ended, Stands::Open));
        // A hook that tries again does not bring one back that was done.
        assert!(!open.apply(8, 3, 12, opened("one", "Sign in", 9)).unwrap());
        assert_eq!(open.count(8), 1);
        assert!(open.forget(8, 3, 12));
        assert!(open.says(8).is_none() && open.count(8) == 0);
        assert_eq!(open.stands(8, "three"), Stands::Ended);
        // As many as are remembered, and no more.
        for n in 0..2 * OVER {
            open.apply(8, 4, 11, opened(&format!("n{n}"), "Sign in", 5)).unwrap();
            assert!(open.done(8, &format!("n{n}")));
        }
        assert_eq!((open.over[&8].len(), open.stands(8, "n0")), (OVER, Stands::Unknown));
        assert!(open.clear(8) || open.is_empty());
        assert!(open.is_empty());
    }

    #[test]
    fn a_chat_that_follows_tells_what_is_asked_in_it() {
        let mut open = Open::default();
        assert!(open.apply(8, 40, 12, sent(asked_in_chat("i4", Some("Asks for npm token")))).unwrap());
        let (says, asks) = open.says(8).unwrap();
        assert_eq!((says.says.as_str(), asks), ("Asks for npm token", true));
        // It is answered on its card, and is nothing to be done elsewhere.
        assert_eq!(open.waits(8).text(), "[]");
        assert!(!open.done(8, "i4"));
        assert!(open.apply(8, 40, 12, sent(asked_in_chat("i4", None))).unwrap());
        assert!(open.says(8).is_none());
        // Its own process is what it ends with.
        let me = std::process::id() as sys::Pid;
        assert_eq!(asked_in_chat("i4", None).source(me, 1).map(|(pid, _)| pid), Some(me));
    }

    #[test]
    fn what_cannot_be_read_or_opened_is_refused() {
        for args in [
            &["open"][..],
            &["open", "form 742"],
            &["open", "form-742", "0"],
            &["open", "form-742", "129"],
            &["open", "form-742", "--says"],
            &["open", "form-742", "--says", " \n "],
            &["open", "form-742", "--url", "https://example.com"],
            &["open", "form-742", "--says", "Sign in", "--url", "file:///etc/passwd"],
            &["open", "form-742", "--says", "Sign in", "--url", "javascript:alert(1)"],
            &["resolve", "form-742", "0"],
            &["close", "form-742"],
        ] {
            assert!(told_by(args).is_err(), "{args:?}");
        }
        assert!(told_by(&["open", "form-742", "2"]).unwrap().1.is_none());
        // Without its words it is the event a Core of before reads.
        let (with, plain) = told_by(&["open", "form-742", "--says", "Sign in"]).unwrap();
        let plain = plain.unwrap();
        assert!(with.says.is_some() && plain.says.is_none() && with.thread == plain.thread && with.change == plain.change);
        let mut open = Open::default();
        open.apply(8, 3, 12, sent(plain)).unwrap();
        assert!(open.count(8) == 1 && open.says(8).is_none() && !open.has_words());
    }
}
