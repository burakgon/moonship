//! Carries a conversation from one computer to another (0.52, ADR-0084). This
//! runs on the computer whose person asked for it, in its window or on a phone
//! of its: that one has the way to both, which need none to each other. It may
//! be one of the two itself.
//!
//! It is a process of its own, as a turn may run for hours before the
//! conversation goes, and no window has to stay open for that. The conversation
//! says in its state how far it is and why it does not go on, and has it tried
//! again or kept there: this waits for what a person says of it. A lost way is
//! looked for anew. Each step may be done twice and is one: what is packed is
//! named by its time, a part by where it begins, what is opened by the key.
use super::super::{CHECK, UNKNOWN, UPDATE, begin, catalog};
use super::comes::{BUSY, broken};
use super::*;
use crate::chat::spoken::{Spoken, Unheard};
use crate::chat::{MOVED_ON, STAYS};
use crate::wire::{self, Request};
use std::collections::HashMap;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::time::Instant;

/// So long a lost way is looked for before the person is told, and how often.
const COMES: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(2);
/// The same before the conversation says that it is on its way: whoever asked
/// for it waits to hear.
const FIRST: Duration = Duration::from_secs(8);
/// So long one that is open there is told of in the one it left.
const TELLS: Duration = Duration::from_secs(60 * 60);
/// So long one that did not go on waits for its person.
const STANDS: Duration = Duration::from_secs(15 * 60);
/// So long it may take to be laid out there.
const OPENS: Duration = Duration::from_secs(20 * 60);
/// So long the conversation has for an answer that waits for nothing.
const ANSWERS: Duration = Duration::from_secs(40);
/// So long whoever asks for it waits to hear that it is on its way.
const BEGINS: Duration = Duration::from_secs(45);
/// So long it is known what became of one, in seconds.
const KEPT: u64 = 86_400;

/// A computer by the name that this one has for it. This one has none.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Computer(String);

/// Why a step of it was not done.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    /// The way to the computer of this name is lost, for now perhaps.
    Lost(String),
    /// Another is at the same just now.
    Busy,
    /// It stays where it is: a person said so, or went on there.
    Stays,
    /// Something was said there since it was packed.
    Anew,
    /// Why it does not go on, for its person.
    Said(String),
}

/// What a person asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Order {
    from: Computer,
    terminal: u32,
    to: Computer,
    profile: String,
    private: Vec<String>,
    go: bool,
}

impl Order {
    fn of(told: &str) -> Option<Self> {
        let told = J::parse(told)?;
        let (from, to) = (told.get("from")?, told.get("to")?);
        let on = |place: &J| place.str("on").filter(|on| on.len() <= 255 && !on.chars().any(char::is_control)).map(|on| Computer(on.to_owned()));
        let terminal = from.num("terminal").filter(|id| *id >= 1.0 && *id <= f64::from(u32::MAX) && id.fract() == 0.0)? as u32;
        let order = Self { from: on(from)?, terminal, to: on(to)?, profile: to.str("profile").unwrap_or_default().to_owned(), private: listed(&told, "private"), go: told.flag("go") };
        (order.from != order.to).then_some(order)
    }
}

impl Computer {
    /// What a person calls it.
    fn called(&self) -> String {
        if self.0.is_empty() { here() } else { self.0.clone() }
    }

    fn stream(&self) -> Result<UnixStream, Stop> {
        let lost = || Stop::Lost(self.called());
        if self.0.is_empty() {
            return crate::cli::connect().map_err(|_| lost());
        }
        crate::bridge::online(&self.0).ok().flatten().ok_or_else(lost)?.stream().map_err(|_| lost())
    }

    fn chat(&self, terminal: u32) -> Result<Spoken, Stop> {
        let stream = if self.0.is_empty() {
            crate::chat::reach(terminal).map_err(Stop::Said)?
        } else {
            let mut stream = self.stream()?;
            wire::send(&mut stream, &Request::Chat { id: terminal, inside: false }.encode()).map_err(|_| Stop::Lost(self.called()))?;
            stream
        };
        Spoken::with(stream).map_err(|_| Stop::Lost(self.called()))
    }

    /// Asks its Moonship, and reads what that says.
    fn asks(&self, args: &[&str]) -> Result<J, Stop> {
        let told = super::super::run(self.stream()?, !self.0.is_empty(), args).map_err(|why| self.refused(why))?;
        J::parse(&told).ok_or_else(|| self.refused(UNKNOWN.to_owned()))
    }

    fn refused(&self, why: String) -> Stop {
        match why.as_str() {
            UPDATE | CHECK => Stop::Lost(self.called()),
            UNKNOWN => Stop::Said(format!("Update Moonship on {} first: the one there cannot take in a conversation yet.", self.called())),
            BUSY => Stop::Busy,
            _ => Stop::Said(why),
        }
    }
}

/// What would go, as the conversation says it, and where it would go on, as the
/// other computer does.
fn looked(order: &Order, chat: &mut Option<Spoken>) -> Result<J, Stop> {
    let mut one = match chat.take() {
        Some(chat) => chat,
        None => order.from.chat(order.terminal)?,
    };
    let told = one.ask(J::obj().with("do", "carry").with("look", true), Some(Instant::now() + ANSWERS), |_| ());
    let mut told = match told {
        Err(Unheard::Lost) => return Err(Stop::Lost(order.from.called())),
        Err(Unheard::Said(why)) => return Err(Stop::Said(why)),
        Ok(told) => told.get("look").cloned().ok_or_else(|| Stop::Said(UNKNOWN.into()))?,
    };
    *chat = Some(one);
    told.set("version", 1u64);
    if let Some(why) = told.get("code").and_then(|code| code.str("cannot")).map(str::to_owned) {
        return Ok(told.with("why", why));
    }
    let mut facts = J::obj().with("agent", told.str("agent").unwrap_or_default());
    if let Some(code) = told.get("code") {
        // Where it would go is asked with no more than says which code it is.
        let known = ["name", "address", "first", "others", "url", "shallow"];
        facts.set("code", known.into_iter().filter_map(|key| Some((key, code.get(key)?.clone()))).fold(J::obj(), |all, (key, value)| all.with(key, value)));
    }
    let fits = order.to.asks(&["carry-fits", &facts.text()])?;
    for key in ["why", "place", "tips"] {
        if let Some(value) = fits.get(key) {
            told.set(key, value.clone());
        }
    }
    Ok(told)
}

/// `projects carry-look ORDER`: what would go and where to, for the person to
/// see it before they say so, and `why` where it cannot. Nothing is changed.
pub fn look(order: &str) -> Result<String, String> {
    let order = Order::of(order).ok_or(UNKNOWN)?;
    let told = looked(&order, &mut None).map_err(said)?;
    // What the repository there has is between the two.
    let mut told = told;
    told.remove("tips");
    Ok(told.text())
}

/// Why it did not even begin, for whoever asked.
fn said(stop: Stop) -> String {
    match stop {
        Stop::Said(why) => why,
        Stop::Lost(name) => format!("{name} does not answer. Look whether it is connected."),
        Stop::Stays | Stop::Anew => STAYS.into(),
        Stop::Busy => BUSY.into(),
    }
}

/// Where it is kept what became of each.
fn all() -> Option<PathBuf> {
    begin::beside(".projects.ways")
}

fn file(key: &str) -> Result<PathBuf, String> {
    all().filter(|_| super::super::valid_id(key)).map(|all| all.join(key)).ok_or_else(|| UNKNOWN.to_owned())
}

fn kept(file: &Path) -> Option<J> {
    J::parse(std::str::from_utf8(&catalog::read_private(file, 1 << 20).ok()??).ok()?)
}

/// How one stands: `begins`, `goes` once the conversation says so, `failed` with
/// why where it never did, and `over`.
fn keep(file: &Path, order: &str, at: &str, why: &str) -> std::io::Result<()> {
    tools::write_whole(file, J::obj().with("order", order).with("at", at).with("why", why).text().as_bytes())
}

/// `projects carry KEY ORDER`: has the conversation in a Terminal go on on
/// another computer: `{"from":{"on","terminal"},"to":{"on","profile"},
/// "private":[PATH],"go"?}`, where `on` is the name of a connected computer and
/// "" this one. It answers once the conversation says so in its state, or why
/// it does not. The same key again is the same.
pub fn carry(key: &str, order: &str) -> Result<String, String> {
    let file = file(key)?;
    Order::of(order).ok_or(UNKNOWN)?;
    {
        let _turn = settings::hold(&file, CHECK)?;
        if kept(&file).is_none() {
            sweep();
            keep(&file, order, "begins", "").map_err(|_| "Moonship could not keep that it goes there. Look at the room on this computer’s disk.")?;
            if begins(key).is_err() {
                let _ = std::fs::remove_file(&file);
                return Err("Moonship could not start what carries it.".into());
            }
        }
    }
    let until = Instant::now() + BEGINS;
    loop {
        let told = kept(&file).ok_or(CHECK)?;
        match told.str("at") {
            Some("begins") if Instant::now() < until => std::thread::sleep(Duration::from_millis(40)),
            Some("begins") | None => return Err(CHECK.into()),
            Some("failed") => return Err(told.str("why").unwrap_or(CHECK).to_owned()),
            Some(_) => return Ok(J::obj().with("version", 1u64).text()),
        }
    }
}

/// Has a process of its own carry it, apart from whoever asked for it.
fn begins(key: &str) -> std::io::Result<()> {
    let mut command = Command::new(crate::beside::own()?);
    command.args(["projects", "carry-run", key]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/").env_remove("MOONSHIP_TERMINAL");
    let mut child = crate::sys::detached(&mut command)?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn sweep() {
    for one in all().and_then(|all| std::fs::read_dir(all).ok()).into_iter().flatten().flatten() {
        let old = one.metadata().and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age.as_secs() > KEPT);
        if old {
            let _ = std::fs::remove_file(one.path());
        }
    }
}

/// What the process does that [`carry`] began.
pub fn run(key: &str) -> Result<(), String> {
    let file = file(key)?;
    let words = kept(&file).filter(|told| told.str("at") == Some("begins")).and_then(|told| told.str("order").map(str::to_owned)).ok_or(UNKNOWN)?;
    let order = Order::of(&words).ok_or(UNKNOWN)?;
    let mut way = Way { key: key.to_owned(), order, chat: None, has: None, there: (0.0, HashMap::new()), goes: false, lost: None, noted: Box::new(move |at, why| drop(keep(&file, &words, at, why))) };
    way.goes_on();
    Ok(())
}

/// Where it is kept how it stands, and why.
type Notes = Box<dyn Fn(&str, &str)>;

struct Way {
    key: String,
    order: Order,
    chat: Option<Spoken>,
    /// What the repository there has, once that computer said that it takes it.
    has: Option<Vec<String>>,
    /// How much of each file is there, of what was packed at that time.
    there: (f64, HashMap<&'static str, u64>),
    /// The conversation says that it is on its way.
    goes: bool,
    /// Since when a way is lost.
    lost: Option<Instant>,
    /// Keeps how it stands.
    noted: Notes,
}

impl Way {
    fn goes_on(&mut self) {
        loop {
            let why = match self.once() {
                Ok(()) => return (self.noted)("over", ""),
                Err(Stop::Anew) => continue,
                Err(Stop::Stays) => break,
                Err(Stop::Lost(name)) => {
                    let most = if self.goes { COMES } else { FIRST };
                    if self.lost.get_or_insert_with(Instant::now).elapsed() < most {
                        std::thread::sleep(AGAIN);
                        continue;
                    }
                    if self.goes { format!("The way to {name} was lost.") } else { said(Stop::Lost(name)) }
                }
                Err(stop) => said(stop),
            };
            // The conversation says nothing of it yet: whoever asked does.
            if !self.goes {
                self.over();
                return (self.noted)("failed", &why);
            }
            if !self.stands(&why) {
                break;
            }
            (self.has, self.lost) = (None, None);
        }
        self.over();
        (self.noted)("over", "");
    }

    /// All of it once, but for what is done already.
    fn once(&mut self) -> Result<(), Stop> {
        if self.has.is_none() {
            let told = looked(&self.order, &mut self.chat)?;
            if let Some(why) = told.str("why") {
                return Err(Stop::Said(why.to_owned()));
            }
            self.has = Some(listed(&told, "tips"));
        }
        let asks = J::obj().with("to", self.order.to.called()).with("has", list(self.has.as_deref().unwrap_or_default())).with("private", list(&self.order.private)).with("go", self.order.go);
        // Once its turn is over, however long that takes.
        let packed = self.tells(asks, None)?;
        let at = packed.num("at").unwrap_or_default();
        if self.there.0 != at {
            self.there = (at, HashMap::new());
        }
        for name in PARTS {
            let Some(size) = packed.get("parts").and_then(|parts| parts.num(name)).filter(|size| *size > 0.0) else { continue };
            self.sends(name, size as u64)?;
        }
        self.tells(J::obj().with("opens", true), Some(ANSWERS))?;
        let opened = self.opens()?;
        self.went(&opened, packed.str("session").unwrap_or_default(), at);
        Ok(())
    }

    /// Asks the conversation for `what` of this way.
    fn tells(&mut self, what: J, most: Option<Duration>) -> Result<J, Stop> {
        let mut chat = match self.chat.take() {
            Some(chat) => chat,
            None => self.order.from.chat(self.order.terminal)?,
        };
        let (way, goes, noted) = (self.key.as_str(), &mut self.goes, &self.noted);
        let told = chat.ask(what.with("do", "carry").with("way", way), most.map(|most| Instant::now() + most), |state| {
            if !*goes && state.get("carry").and_then(|carry| carry.str("way")) == Some(way) {
                *goes = true;
                noted("goes", "");
            }
        });
        if told == Err(Unheard::Lost) {
            return Err(Stop::Lost(self.order.from.called()));
        }
        (self.chat, self.lost) = (Some(chat), None);
        told.map_err(|why| match why {
            Unheard::Said(why) if why == STAYS => Stop::Stays,
            Unheard::Said(why) if why == MOVED_ON => Stop::Anew,
            Unheard::Said(why) => Stop::Said(why),
            Unheard::Lost => Stop::Lost(self.order.from.called()),
        })
    }

    /// The file `name` of so many bytes, from where it ends there.
    fn sends(&mut self, name: &'static str, size: u64) -> Result<(), Stop> {
        let mut from = self.there.1.get(name).copied().unwrap_or(0);
        while from < size {
            let part = self.tells(J::obj().with("read", name).with("from", from), Some(ANSWERS))?;
            let told = self.order.to.asks(&["carry-part", &self.key, name, &from.to_string(), part.str("data").unwrap_or_default()])?;
            self.lost = None;
            let there = told.num("at").unwrap_or_default().max(0.0) as u64;
            if there <= from {
                return Err(Stop::Said(format!("What was sent did not arrive on {}.", self.order.to.called())));
            }
            from = there;
            self.there.1.insert(name, from);
        }
        Ok(())
    }

    /// All of it is there: it is laid out and opened.
    fn opens(&mut self) -> Result<J, Stop> {
        let order = J::obj().with("profile", self.order.profile.as_str()).with("from", self.order.from.called()).with("to", self.order.to.called()).text();
        let until = Instant::now() + OPENS;
        loop {
            match self.order.to.asks(&["carry-open", &self.key, &order]) {
                Err(Stop::Busy) if Instant::now() < until => std::thread::sleep(AGAIN),
                Err(Stop::Said(why)) => {
                    // What came broken comes once more.
                    if broken(&why) {
                        self.there.1.clear();
                    }
                    return Err(Stop::Said(why));
                }
                told => return told,
            }
        }
    }

    /// It is open there: the one it left, `of`, says so from now on.
    fn went(&mut self, opened: &J, of: &str, at: f64) {
        let word = |key: &str| opened.str(key).unwrap_or_default();
        let went = J::obj().with("to", self.order.to.called()).with("profile", word("profile")).with("session", word("session")).with("said", word("warning")).with("of", of).with("at", at);
        let until = Instant::now() + TELLS;
        while matches!(self.tells(J::obj().with("went", went.clone()), Some(ANSWERS)), Err(Stop::Lost(_))) && Instant::now() < until {
            std::thread::sleep(AGAIN);
        }
    }

    /// Its person reads why in the conversation: whether they have it tried
    /// again.
    fn stands(&mut self, why: &str) -> bool {
        let until = Instant::now() + STANDS;
        while let Some(left) = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) {
            match self.tells(J::obj().with("failed", why), Some(left)) {
                Ok(_) => return true,
                Err(Stop::Lost(_)) => std::thread::sleep(AGAIN),
                Err(_) => return false,
            }
        }
        false
    }

    /// It does not go on there: what came goes again.
    fn over(&mut self) {
        self.chat = None;
        for _ in 0..COMES.as_secs() / AGAIN.as_secs() {
            match self.order.to.asks(&["carry-over", &self.key]) {
                Err(Stop::Lost(_) | Stop::Busy) if !self.there.1.is_empty() => std::thread::sleep(AGAIN),
                _ => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_for_names_two_computers_and_a_terminal() {
        let read = |from: &str, to: &str, more: &str| Order::of(&format!(r#"{{"from":{from},"to":{to}{more}}}"#));
        let here = r#"{"on":"","terminal":7}"#;
        let order = read(here, r#"{"on":"workbench","profile":"claude@work"}"#, r#","private":[".env"],"go":true"#).unwrap();
        assert_eq!(order, Order { from: Computer(String::new()), terminal: 7, to: Computer("workbench".into()), profile: "claude@work".into(), private: vec![".env".into()], go: true });
        // The other way about, with no more said than has to be.
        let back = read(r#"{"on":"workbench","terminal":3}"#, r#"{"on":""}"#, "").unwrap();
        assert_eq!((back.to, back.private.len(), back.go), (Computer(String::new()), 0, false));
        for (from, to) in [(here, r#"{"on":""}"#), (r#"{"on":"","terminal":0}"#, r#"{"on":"workbench"}"#), (r#"{"on":""}"#, r#"{"on":"workbench"}"#), (here, "{}"), (here, r#"{"on":"a\nb"}"#)] {
            assert_eq!(read(from, to, ""), None, "{from} {to}");
        }
    }

    #[test]
    fn a_lost_way_is_told_from_a_word_that_says_no() {
        let there = Computer("workbench".into());
        for lost in [UPDATE, CHECK] {
            assert_eq!(there.refused(lost.into()), Stop::Lost("workbench".into()));
        }
        assert_eq!(there.refused(BUSY.into()), Stop::Busy);
        assert_eq!(there.refused(UNKNOWN.into()), Stop::Said("Update Moonship on workbench first: the one there cannot take in a conversation yet.".into()));
        assert_eq!(there.refused("Git is not installed there.".into()), Stop::Said("Git is not installed there.".into()));
    }
}
