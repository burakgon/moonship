//! What a phone and a computer say to each other about the computers the
//! phone reaches: one message of the phone, one answer. Over Moonship Direct
//! they go on channel 12, over SSH through `moonship network phone`. And how
//! a phone asks for a way through this computer to another one, on channel
//! 13 or with `moonship bridge through`.
//!
//! Each message is one JSON object, or the array of `Server`s, of at most
//! `MOST` bytes, behind its length in four bytes, the most significant
//! first, as Direct frames its messages (`LinkMessage`).
//!
//! The phones, which are written in other languages, read and write the
//! same: `tests/network` has a sample of each message, and the tests of all
//! three read those. A field nobody here knows is skipped, and so is a value
//! nobody knows of a field that is known, so that either side may be the
//! later one.

use super::picture::Kind;
use crate::chat::js::J;
use crate::road::way::{Way as Road, is_key};
use std::io::{self, Read, Write};

/// What both write as "network", the version of these messages.
const VERSION: u64 = 1;

/// The most bytes a message has.
pub const MOST: usize = 256 << 10;

/// The most characters of a name, and of what else a device says it is.
pub const NAME: usize = 64;

/// The most things a phone may want at once, and computers in one of them.
const WANTS: usize = 64;
const COMPUTERS: usize = 256;

/// Reads one message: its length, then its text.
pub fn receive(from: &mut impl Read) -> io::Result<String> {
    let wrong = |why: &'static str| io::Error::new(io::ErrorKind::InvalidData, why);
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length == 0 || length > MOST {
        return Err(wrong("the message is empty or too long"));
    }
    let mut text = vec![0; length];
    from.read_exact(&mut text)?;
    String::from_utf8(text).map_err(|_| wrong("the message is not text"))
}

/// Writes one message, its length and its text together.
pub fn send(to: &mut impl Write, text: &str) -> io::Result<()> {
    if text.is_empty() || text.len() > MOST {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the message is empty or too long"));
    }
    let mut framed = (text.len() as u32).to_be_bytes().to_vec();
    framed.extend_from_slice(text.as_bytes());
    to.write_all(&framed)?;
    to.flush()
}

/// What another device says it is called, as it may be shown: on one line,
/// at most `most` characters, and with none that show nothing or turn the
/// text around them. The joiners stay, which Persian words and many emoji
/// are written with.
pub fn said(text: &str, most: usize) -> String {
    let shown = |c: &char| !matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let plain: String = text.chars().filter(shown).map(|c| if c.is_whitespace() || c.is_control() { ' ' } else { c }).collect();
    let words = plain.split(' ').filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    words.chars().take(most).collect::<String>().trim_end().to_owned()
}

/// Whether these are the 32 hexadecimal digits by which a phone or a
/// computer tells itself from every other, as both write them.
pub fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A phone's public key as a line of `authorized_keys` has it, its kind and
/// its bytes alone. None for anything else: such a line may also say what a
/// key is allowed to do.
fn public_key(told: &str) -> Option<String> {
    let mut words = told.trim().split(' ');
    let (kind, body) = (words.next()?, words.next()?);
    if told.len() > 1024 || !["ssh-ed25519", "ecdsa-sha2-nistp256"].contains(&kind) {
        return None;
    }
    let bytes = crate::resume::base64(body.as_bytes())?;
    // It names its kind once more, behind the length of that name.
    let named = bytes.strip_prefix(&(kind.len() as u32).to_be_bytes())?;
    named.starts_with(kind.as_bytes()).then(|| format!("{kind} {body}"))
}

/// A phone's public key for Direct: base64 of a point on P-256, as the two
/// halves behind a 4.
fn direct_key(told: &str) -> Option<String> {
    let bytes = if told.len() <= 128 { crate::resume::base64(told.as_bytes())? } else { return None };
    (bytes.len() == 65 && bytes[0] == 4).then(|| told.to_owned())
}

/// What a phone tells of itself, on every connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phone {
    /// Made once by the app: 32 hexadecimal digits.
    pub id: String,
    /// What it calls itself: the name a person gave it in the app, or its
    /// model's.
    pub name: String,
    pub model: String,
    pub kind: Kind,
    /// "iOS 27.3".
    pub system: String,
    /// The version of the app.
    pub app: String,
    /// Its public keys, for SSH and for Direct: one of each for the whole
    /// app. Empty where it told none, or something that is none.
    pub key: String,
    pub direct: String,
    /// Its key on the road (`crate::road`), in 64 hexadecimal digits: by that
    /// it comes in from then on, whatever it said this over. Empty where its
    /// app is older.
    pub link: String,
}

/// Which computers a phone speaks of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    /// All of them, also one that is added later.
    All,
    These(Vec<String>),
}

impl Which {
    fn read(value: &J) -> Option<Self> {
        match value {
            J::Str(word) if word == "all" => Some(Self::All),
            J::Arr(names) => Some(Self::These(names.iter().filter_map(J::as_str).take(COMPUTERS).map(str::to_owned).collect())),
            _ => None,
        }
    }
}

/// One thing a person did on the phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// It wants to reach these computers through this one.
    Use(Which),
    Leave(Which),
    /// A person gave the phone this name.
    Name(String),
    /// A person answered an agent's question.
    Answer { ask: u64, yes: bool },
    /// A person wants the phone known here again, after it was removed.
    Join,
    /// A person removed this computer on the phone: the phone is to be
    /// removed here as well.
    Forget,
}

impl Want {
    fn read(entry: &J) -> Option<Self> {
        if let Some(which) = entry.get("use") {
            return Which::read(which).map(Self::Use);
        }
        if let Some(which) = entry.get("leave") {
            return Which::read(which).map(Self::Leave);
        }
        if let Some(name) = entry.str("name") {
            return Some(said(name, NAME)).filter(|name| !name.is_empty()).map(Self::Name);
        }
        if let Some(ask) = entry.num("answer") {
            // Nothing that is not a clear yes or no is an answer.
            let Some(J::Bool(yes)) = entry.get("yes") else { return None };
            return (ask >= 0. && ask.fract() == 0.).then_some(Self::Answer { ask: ask as u64, yes: *yes });
        }
        if entry.flag("join") {
            return Some(Self::Join);
        }
        entry.flag("forget").then_some(Self::Forget)
    }
}

/// The phone's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub phone: Phone,
    /// In the order they were done. None: it only asks.
    pub wants: Vec<Want>,
}

impl Told {
    pub fn read(text: &str) -> Option<Self> {
        let told = J::parse(text)?;
        told.num("network").filter(|version| *version >= 1.)?;
        let phone = told.get("phone")?;
        let word = |field: &str| said(phone.str(field).unwrap_or_default(), NAME);
        let id = phone.str("id").filter(|id| is_id(id))?.to_owned();
        let kind = phone.str("kind").and_then(Kind::read).filter(|kind| kind.held()).unwrap_or(Kind::Phone);
        let key = phone.str("key").and_then(public_key).unwrap_or_default();
        let direct = phone.str("direct").and_then(direct_key).unwrap_or_default();
        let link = phone.str("link").filter(|key| is_key(key)).unwrap_or_default().to_owned();
        let phone = Phone { id, name: word("name"), model: word("model"), kind, system: word("system"), app: word("app"), key, direct, link };
        Some(Self { phone, wants: told.arr("do").iter().take(WANTS).filter_map(Want::read).collect() })
    }
}

/// How another computer stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Online,
    /// It is wanted, and Moonship tries to reach it.
    Away,
    /// A person disconnected it.
    Off,
}

impl State {
    fn word(self) -> &'static str {
        match self {
            State::Online => "online",
            State::Away => "away",
            State::Off => "off",
        }
    }
}

/// The computer that answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Here {
    /// The one its Terminals' greeting has: 32 hexadecimal digits.
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub system: String,
    pub moonship: String,
    /// How the phone finds this computer on the road from now on. None for a
    /// phone that told no key, or one that was removed here.
    pub link: Option<Road>,
}

/// The phone that asked, as this computer has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct You {
    /// What it is called here, told apart from every other one.
    pub name: String,
    /// It has all computers, also one that is added later.
    pub all: bool,
}

/// Another computer, which this one is connected with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reached {
    /// How it is named to `Way`, and what is shown.
    pub name: String,
    pub title: String,
    /// As `Here::id`. None where it was never reached.
    pub id: Option<String>,
    pub kind: Kind,
    /// Empty where nobody told, as the version is.
    pub system: String,
    pub moonship: String,
    pub state: State,
    /// Why it is not reached, as a sentence.
    pub why: String,
    /// Whether the phone may reach it through this one.
    pub yours: bool,
}

/// A question of an agent that waits for a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub id: u64,
    /// Who asks, and the project it works in, or nothing.
    pub by: String,
    pub project: String,
    /// The name of the phone that would be changed, and whether that is the
    /// one that reads this: every phone that is here shows the question.
    pub phone: String,
    pub you: bool,
    /// The computers it would get, and those it would lose.
    pub adds: Vec<String>,
    pub leaves: Vec<String>,
    /// It would get all, also one that is added later.
    pub all: bool,
}

/// Something the phone wanted that could not be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failed {
    /// "use", "leave", "name", "answer", "join", "forget".
    pub what: &'static str,
    /// The computer, or nothing.
    pub computer: String,
    /// One sentence for a person.
    pub why: String,
}

/// The computer's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// Rises with every change that concerns a phone. The list of projects
    /// has it too, as "network": where that one is another, the phone asks
    /// again.
    pub revision: u64,
    pub here: Here,
    /// None where this phone was removed here: then nothing more is said
    /// than which computer answers.
    pub you: Option<You>,
    pub computers: Vec<Reached>,
    pub asks: Vec<Asked>,
    pub failed: Vec<Failed>,
}

impl Answer {
    pub fn json(&self) -> String {
        let here = &self.here;
        let names = |names: &[String]| J::Arr(names.iter().map(J::from).collect());
        let own = J::obj().with("id", &here.id).with("name", &here.name).with("kind", here.kind.word()).with("system", &here.system).with("moonship", &here.moonship);
        let own = match &here.link {
            Some(way) => own.with("link", way.json()),
            None => own,
        };
        let told = J::obj().with("network", VERSION).with("revision", self.revision).with("here", own);
        let Some(you) = &self.you else { return told.text() };
        let computer = |c: &Reached| {
            let named = J::obj().with("name", &c.name);
            let named = match &c.id {
                Some(id) => named.with("id", id),
                None => named,
            };
            named.with("title", &c.title).with("kind", c.kind.word()).with("system", &c.system).with("moonship", &c.moonship).with("state", c.state.word()).with("why", &c.why).with("yours", c.yours)
        };
        let ask = |ask: &Asked| {
            let who = J::obj().with("id", ask.id).with("by", &ask.by).with("project", &ask.project).with("phone", &ask.phone).with("you", ask.you);
            who.with("adds", names(&ask.adds)).with("leaves", names(&ask.leaves)).with("all", ask.all)
        };
        let failed = |failed: &Failed| J::obj().with("what", failed.what).with("computer", &failed.computer).with("why", &failed.why);
        told.with("you", J::obj().with("name", &you.name).with("all", you.all))
            .with("computers", self.computers.iter().map(computer).collect::<Vec<_>>())
            .with("asks", self.asks.iter().map(ask).collect::<Vec<_>>())
            .with("failed", self.failed.iter().map(failed).collect::<Vec<_>>())
            .text()
    }
}

/// What a phone wants of another computer, through this one: the one message
/// that opens channel 13, and the words of `moonship bridge through`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    /// `Reached::name`.
    pub computer: String,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// The Bridge's protocol, from its first byte, as if the phone had
    /// reached that computer itself.
    Terminal,
    /// SFTP.
    Files,
    /// The web server on this port of that computer.
    Web(u16),
    /// Whatever that computer reaches under this name or address, at this
    /// port: what a page loads that the phone shows by way of it (ADR 0075).
    Reach(String, u16),
    /// Which web servers run there: one message, the `Server`s.
    Servers,
    /// Its simulators and emulators, as `moonship bridge devices` shows them.
    Devices,
}

impl Way {
    /// None where it wants something that this Moonship does not know.
    pub fn read(text: &str) -> Option<Self> {
        let told = J::parse(text)?;
        let what = match told.str("what")? {
            "terminal" => What::Terminal,
            "files" => What::Files,
            "web" => What::Web(port(told.num("port")?)?),
            "reach" => What::Reach(told.str("host").filter(|host| is_host(host))?.to_owned(), port(told.num("port")?)?),
            "servers" => What::Servers,
            "devices" => What::Devices,
            _ => return None,
        };
        Some(Self { computer: told.str("computer").filter(|name| !name.is_empty())?.to_owned(), what })
    }
}

/// Whether it is a name or an address that a connection goes to. A page says
/// it, and it becomes a word of a command: nothing else is one.
pub fn is_host(host: &str) -> bool {
    !host.starts_with('-') && (1..=253).contains(&host.len()) && host.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))
}

fn port(told: f64) -> Option<u16> {
    (told.fract() == 0. && (1. ..=65535.).contains(&told)).then_some(told as u16)
}

/// What the phone reads where a way could not be made: one sentence for a
/// person.
pub fn refusal(why: &str) -> String {
    J::obj().with("why", why).text()
}

/// A web server that runs on a computer, as Direct's channel 9 tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub port: u16,
    /// "Vite": one of the names both phones know.
    pub runtime: &'static str,
    /// It answers at ::1 alone.
    pub ipv6: bool,
}

pub fn servers(all: &[Server]) -> String {
    let server = |server: &Server| J::obj().with("port", u64::from(server.port)).with("runtime", server.runtime).with("ipv6", server.ipv6);
    J::Arr(all.iter().map(server).collect()).text()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The samples the phones' tests read as well.
    macro_rules! sample {
        ($name:literal) => {
            include_str!(concat!("../../tests/network/", $name))
        };
    }

    const ID: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";

    /// The same JSON, however it is spaced.
    fn same(written: &str, sample: &str) {
        assert_eq!(J::parse(written).unwrap().pretty(), J::parse(sample).unwrap().pretty());
    }

    #[test]
    fn a_phone_tells_what_it_is_and_what_was_done_on_it() {
        let told = Told::read(sample!("phone.json")).unwrap();
        let phone = &told.phone;
        assert_eq!((phone.id.as_str(), phone.name.as_str(), phone.model.as_str()), (ID, "iPhone 17 Pro", "iPhone 17 Pro"));
        assert_eq!((phone.kind, phone.system.as_str(), phone.app.as_str()), (Kind::Phone, "iOS 27.3", "0.42.4"));
        assert!(phone.key.starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI"), "{}", phone.key);
        assert_eq!(crate::resume::base64(phone.direct.as_bytes()).unwrap().len(), 65);
        assert!(is_key(&phone.link), "{}", phone.link);
        let these = |names: &[&str]| Which::These(names.iter().map(|name| (*name).to_owned()).collect());
        assert_eq!(
            told.wants,
            [
                Want::Use(these(&["studio", "mac-mini"])),
                Want::Use(Which::All),
                Want::Leave(these(&["studio"])),
                Want::Name("Alex's iPhone".into()),
                Want::Answer { ask: 7, yes: true },
                Want::Join,
            ]
        );
    }

    #[test]
    fn what_a_person_did_is_told_in_the_order_they_did_it() {
        let told = Told::read(sample!("phone-again.json")).unwrap();
        assert_eq!(told.wants, [Want::Join, Want::Use(Which::These(vec!["studio".into(), "attic".into()]))]);
        let told = Told::read(sample!("phone-forget.json")).unwrap();
        assert_eq!((told.phone.id.as_str(), told.wants), (ID, vec![Want::Forget]));
    }

    #[test]
    fn a_phone_that_tells_only_who_it_is_only_asks() {
        let told = Told::read(sample!("phone-least.json")).unwrap();
        assert_eq!(told.phone, Phone { id: ID.into(), name: String::new(), model: String::new(), kind: Kind::Phone, system: String::new(), app: String::new(), key: String::new(), direct: String::new(), link: String::new() });
        assert!(told.wants.is_empty());
    }

    #[test]
    fn what_a_later_phone_says_is_skipped_where_nobody_knows_it() {
        let told = Told::read(sample!("phone-later.json")).unwrap();
        assert_eq!((told.phone.name.as_str(), told.phone.kind), ("iPhone 19", Kind::Phone));
        assert_eq!(told.wants, [Want::Use(Which::These(vec!["studio".into()])), Want::Answer { ask: 8, yes: false }]);
    }

    #[test]
    fn a_message_of_nobody_is_none() {
        for text in [
            "",
            "[]",
            r#"{"phone":{"id":"8f1c02d47ab95e3360cc1f2a9b7e54d1"}}"#,
            r#"{"network":1}"#,
            r#"{"network":1,"phone":{"name":"iPhone"}}"#,
            r#"{"network":1,"phone":{"id":"../../settings"}}"#,
            r#"{"network":1,"phone":{"id":"8F1C02D47AB95E3360CC1F2A9B7E54D1"}}"#,
        ] {
            assert_eq!(Told::read(text), None, "{text}");
        }
    }

    #[test]
    fn a_yes_is_a_yes_and_nothing_else_is() {
        let wants = |entry: &str| Told::read(&format!(r#"{{"network":1,"phone":{{"id":"{ID}"}},"do":[{entry}]}}"#)).unwrap().wants;
        assert_eq!(wants(r#"{"answer":7,"yes":true}"#), [Want::Answer { ask: 7, yes: true }]);
        for entry in [r#"{"answer":7}"#, r#"{"answer":7,"yes":1}"#, r#"{"answer":7,"yes":"true"}"#, r#"{"answer":-7,"yes":true}"#, r#"{"answer":7.5,"yes":true}"#, r#"{"use":"All"}"#, r#"{"use":true}"#, r#"{"join":false}"#, r#"{"forget":false}"#, r#"{"forget":"studio"}"#, r#"{"name":" \n "}"#] {
            assert!(wants(entry).is_empty(), "{entry}");
        }
    }

    #[test]
    fn a_name_is_one_line_that_reads_from_its_start() {
        assert_eq!(said("  Alex\u{2019}s\n iPhone\t", NAME), "Alex\u{2019}s iPhone");
        assert_eq!(said("a\u{202e}b\u{2066}c\u{200b}d\u{feff}\u{7}", NAME), "abcd");
        assert_eq!(said("İrem’in Çığ telefonu", NAME), "İrem’in Çığ telefonu");
        assert_eq!(said("👩\u{200d}💻 phone", NAME), "👩\u{200d}💻 phone");
        assert_eq!(said(&"ş".repeat(100), NAME).chars().count(), NAME);
        assert_eq!(said("four words cut here", 5), "four");
    }

    #[test]
    fn a_key_is_only_a_key() {
        let told = Told::read(sample!("phone.json")).unwrap().phone;
        assert_eq!(public_key(&format!("{} a name behind it", told.key)), Some(told.key.clone()));
        for text in [format!("command=\"x\" {}", told.key), told.key.replace("ed25519", "rsa"), told.key.replacen(' ', "\n", 1), "ssh-ed25519".into(), "ssh-ed25519 AAAA".into(), String::new()] {
            assert_eq!(public_key(&text), None, "{text}");
        }
        assert_eq!(direct_key(&told.direct), Some(told.direct.clone()));
        assert_eq!(direct_key("AAAA"), None);
    }

    fn here() -> Here {
        Here { id: "3d9a41f07c2b48e6a15f0e7788c1b2d4".into(), name: "MacBook Pro".into(), kind: Kind::Laptop, system: "macOS".into(), moonship: "0.42.4".into(), link: None }
    }

    fn studio() -> Reached {
        Reached {
            name: "studio".into(),
            title: "studio".into(),
            id: Some("b7705c1e94d24fa38e61d0c95a3f1277".into()),
            kind: Kind::Desktop,
            system: "Linux".into(),
            moonship: "0.42.3".into(),
            state: State::Online,
            why: String::new(),
            yours: true,
        }
    }

    #[test]
    fn a_computer_answers_as_the_samples_have_it() {
        let you = Some(You { name: "iPhone 17 Pro".into(), all: true });
        let mini = Reached {
            name: "mac-mini".into(),
            title: "mac-mini".into(),
            id: Some("0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f".into()),
            kind: Kind::Server,
            system: "macOS".into(),
            moonship: "0.42.4".into(),
            state: State::Away,
            why: "mac-mini does not answer.".into(),
            yours: true,
        };
        let attic = Reached { name: "attic".into(), title: "attic".into(), id: None, system: String::new(), moonship: String::new(), state: State::Off, yours: false, ..studio() };
        let ask = Asked { id: 7, by: "Claude Code".into(), project: "moonship".into(), phone: "Pixel 10".into(), you: false, adds: vec!["studio".into(), "mac-mini".into()], leaves: vec![], all: false };
        let way = J::parse(sample!("answer.json")).and_then(|told| Road::read(told.get("here")?.get("link")?));
        assert!(way.is_some());
        let whole = Answer { revision: 1_798_227_000_041, here: Here { link: way, ..here() }, you: you.clone(), computers: vec![studio(), mini, attic], asks: vec![ask], failed: vec![] };
        same(&whole.json(), sample!("answer.json"));

        let alone = Answer { revision: 41, here: here(), you, computers: vec![], asks: vec![], failed: vec![] };
        same(&alone.json(), sample!("answer-alone.json"));

        let why = "MacBook Pro has no computer called attic any more.";
        let failed = Answer { you: Some(You { name: "iPhone 17 Pro".into(), all: false }), computers: vec![studio()], failed: vec![Failed { what: "use", computer: "attic".into(), why: why.into() }], ..alone.clone() };
        same(&failed.json(), sample!("answer-failed.json"));

        // One that was removed here hears who answers, and nothing of what
        // this computer is connected with.
        let removed = Answer { you: None, computers: vec![studio()], ..alone };
        same(&removed.json(), sample!("answer-removed.json"));
    }

    #[test]
    fn a_way_is_asked_for_as_the_samples_have_it() {
        let way = |what| Some(Way { computer: "studio".into(), what });
        assert_eq!(Way::read(sample!("through-terminal.json")), way(What::Terminal));
        assert_eq!(Way::read(sample!("through-files.json")), way(What::Files));
        assert_eq!(Way::read(sample!("through-web.json")), way(What::Web(5173)));
        assert_eq!(Way::read(sample!("through-reach.json")), way(What::Reach("wiki.acme.example".into(), 8443)));
        for host in ["", "-oProxyCommand=x", "a b", "a;b", "a/b", "$(id)", "wiki.acme.example\n"] {
            assert_eq!(Way::read(&J::obj().with("computer", "studio").with("what", "reach").with("host", host).with("port", 80u64).text()), None, "{host:?}");
        }
        assert_eq!(Way::read(sample!("through-servers.json")), way(What::Servers));
        assert_eq!(Way::read(sample!("through-devices.json")), way(What::Devices));
        for text in [
            r#"{"computer":"studio","what":"screen"}"#,
            r#"{"computer":"studio","what":"web"}"#,
            r#"{"computer":"studio","what":"web","port":0}"#,
            r#"{"computer":"studio","what":"web","port":65536}"#,
            r#"{"computer":"studio","what":"web","port":80.5}"#,
            r#"{"computer":"","what":"files"}"#,
            r#"{"what":"files"}"#,
        ] {
            assert_eq!(Way::read(text), None, "{text}");
        }
        same(&refusal("studio does not answer."), sample!("through-refused.json"));
        let told = [Server { port: 5173, runtime: "Vite", ipv6: false }, Server { port: 8000, runtime: "Python", ipv6: true }];
        same(&servers(&told), sample!("servers.json"));
    }

    #[test]
    fn a_message_goes_behind_its_length() {
        let mut wire = Vec::new();
        send(&mut wire, "{}").unwrap();
        assert_eq!(wire, [0, 0, 0, 2, b'{', b'}']);
        assert_eq!(receive(&mut wire.as_slice()).unwrap(), "{}");
        assert!(receive(&mut &[0, 0, 0, 0][..]).is_err());
        assert!(receive(&mut &[0, 4, 0, 1][..]).is_err());
        assert!(receive(&mut &[0, 0, 0, 3, b'{', b'}'][..]).is_err());
        assert!(send(&mut Vec::new(), &" ".repeat(MOST + 1)).is_err());
    }
}
