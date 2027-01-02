//! A Bridge is a saved route to another computer's Moonship Core. Only
//! an explicit selection changes the destination of a process's requests.
mod by_road;
pub(crate) mod carry;
mod flight;
mod incoming;
pub(crate) mod known;
mod listens;
mod measure;
mod mux;
mod pace;
mod place;
mod profile;
pub(crate) mod preview;
pub(crate) mod through;
mod worker;
use crate::network::connection::Connection;
use crate::sys::Waits as _;
use crate::wire::{self, Reply, Request};
use profile::Host;
use crate::update::Version;
use std::io;

/// How many of a person's requests the sending end of a Bridge judges
/// before they go (`who`'s table): told to the far end when it starts it,
/// as `MOONSHIP_BRIDGE_GATES`. An end before 0.30 says nothing, and judges
/// none of them.
///
/// The far end serves a tag of `PERSONS` only where the sender said a
/// number at least as high as the tag's: a sender that does not judge it
/// could pass a program's request. A later release that makes another tag
/// a person's alone adds it to `PERSONS` with the next number, and raises
/// `GATES` to it.
pub const GATES: u32 = 5;
/// The words about MCP servers, but for their list, are a person's in a tag
/// that is anyone's: from this number on a sender judges them.
pub const GATE_MCP: u32 = 2;
/// So is what a window tells of the pages of a computer's browser, and the way
/// out for what they load, which is one service of a tag that is anyone's.
pub const GATE_PAGES: u32 = 4;
pub const GATES_VAR: &str = "MOONSHIP_BRIDGE_GATES";
/// The greeting that whoever connects knows from before, in hexadecimal
/// digits: a far end that has another one says so, and serves nothing.
pub const PROOF_VAR: &str = "MOONSHIP_BRIDGE_PROOF";
pub const PERSONS: [(u8, u32); 5] = [(Request::VOICE_TAG, 1), (Request::HEAR_TAG, 1), (Request::HEAR_SOUND_TAG, 1), (Request::SETUP_TAG, 3), (Request::BROWSER_TAG, GATE_PAGES)];

/// What a program is told it cannot do, by the tag it sent.
fn cannot(tag: u8) -> &'static str {
    match tag {
        Request::VOICE_TAG => crate::hearing::CANNOT,
        Request::SETUP_TAG => crate::who::SET_UP,
        Request::BROWSER_TAG => crate::browser::CANNOT,
        _ => crate::hear::CANNOT,
    }
}

/// And what a sender is told that does not judge it.
fn older(tag: u8) -> &'static str {
    match tag {
        Request::SETUP_TAG => "The computer you connect from has an older Moonship: update Moonship there to set up agents here.",
        Request::BROWSER_TAG => preview::OLDER,
        _ => "The computer you connect from has a Moonship older than 0.30: update Moonship there to hear speech or manage its keys and models here.",
    }
}

/// Whether the far end serves a request with `tag`: to a far end this
/// computer's Core says a person started (sshd or Direct; never one started
/// inside a Terminal, whatever it says of itself), whose sender said `told`
/// of the gates it judges. Why not, where not.
pub fn served(tag: u8, told: Option<&str>, who: crate::who::Who) -> Result<(), String> {
    let Some((_, needs)) = PERSONS.iter().find(|(of, _)| *of == tag) else { return Ok(()) };
    judged(*needs, cannot(tag), older(tag), told, who)
}

/// Whether the far end serves what only a person asks, as `cannot` names it,
/// to a sender that said `told` of the gates it judges, where it has to judge
/// `needs`: `older` is said to one that does not.
pub fn judged(needs: u32, cannot: &str, older: &str, told: Option<&str>, who: crate::who::Who) -> Result<(), String> {
    who.refuse(cannot)?;
    if told.and_then(|t| t.trim().parse::<u32>().ok()).unwrap_or(0) >= needs { Ok(()) } else { Err(older.to_owned()) }
}

/// From which number of gates on a sender judges the alerts of phones too,
/// which are a person's among the requests of the list, everyone's else.
const ALERTS: u32 = 5;

/// Whether the far end serves a request of the list: not one that says which
/// phones get alerts, from a sender that does not say it judges them. A
/// computer before 0.30 says nothing and passes on what its programs ask.
/// Through a phone nobody asks but its person: its app says so, and Direct
/// for the phones it lets in.
pub fn list_served(frame: &[u8], told: Option<&str>) -> Result<(), String> {
    let judged = told.and_then(|told| told.trim().parse::<u32>().ok()).unwrap_or(0);
    let alerts = || matches!(Request::decode(frame), Some(Request::List(words)) if words.first().is_some_and(|word| word == "alerts"));
    if judged < ALERTS && alerts() {
        return Err("What you connect from has an older Moonship: update Moonship there to change which phones get alerts here.".into());
    }
    Ok(())
}

/// Who the phone is that a far end serves, by what let it in and not by what
/// it says: over Direct the mark of the certificate that was checked, in
/// base64; over SSH and over the road the phone that this connection is known
/// to be of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marked {
    Direct(String),
    Device(String),
}

impl Marked {
    pub fn of(connection: &crate::network::connection::Connection) -> Option<Self> {
        use crate::network::connection::Connection;
        match connection {
            Connection::Direct(pin) => {
                let bytes: Option<Vec<u8>> = (0..pin.len()).step_by(2).map(|at| u8::from_str_radix(pin.get(at..at + 2)?, 16).ok()).collect();
                bytes.map(|bytes| Self::Direct(crate::hearing::base64(&bytes)))
            }
            Connection::Ssh(_) | Connection::Link(_) => connection.told().map(Self::Device),
        }
    }
}

/// Puts that into what a phone says of itself as it asks for alerts, whatever
/// it says there or leaves out: its alerts are those of the phone that was let
/// in, and end with its access.
pub fn marked(words: &mut [String], phone: Option<&Marked>) {
    if let (Some(phone), [alerts, add, says]) = (phone, words)
        && alerts == "alerts"
        && add == "add"
        && let Some(mut said) = crate::chat::js::J::parse(says)
    {
        match phone {
            Marked::Direct(mark) => said.set("direct", mark.as_str()),
            Marked::Device(id) => said.set("device", id.as_str()),
        }
        *says = said.text();
    }
}

#[cfg(test)]
mod gates {
    use super::*;
    use crate::who::Who;

    #[test]
    fn a_sender_that_passes_on_a_programs_alerts_changes_none_here() {
        let frame = |words: &[&str]| Request::List(words.iter().map(|word| (*word).to_owned()).collect()).encode()[4..].to_vec();
        for asked in [&["alerts"][..], &["alerts", "add", "{}"], &["alerts", "remove", "p"]] {
            // Silent, as before 0.30, too: what asks there is not known.
            for told in [None, Some("1"), Some("4"), Some("0"), Some("")] {
                assert!(list_served(&frame(asked), told).unwrap_err().contains("update Moonship there"), "{asked:?} {told:?}");
            }
            for told in [GATES, GATES + 1] {
                assert_eq!(list_served(&frame(asked), Some(&told.to_string())), Ok(()), "{asked:?} {told:?}");
            }
        }
        // The rest of the list is served as before, whoever asks.
        for asked in [&["rows"][..], &["notifications"], &["used"], &["read", "all"], &[]] {
            for told in [None, Some("1")] {
                assert_eq!(list_served(&frame(asked), told), Ok(()), "{asked:?} {told:?}");
            }
        }
    }

    /// A phone that did not say it could turn no alerts on.
    #[test]
    fn both_phones_and_direct_say_that_they_judge_alerts() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (file, times) in [
            ("mobile/Host/Sources/MoonshipHost/TerminalRelay.swift", 1),
            ("mobile/Bridge/Sources/MoonshipBridge/DesktopTool.swift", 1),
            ("android/bridge/src/main/kotlin/com/bgnresearch/moonship/bridge/Connections.kt", 1),
        ] {
            let text = std::fs::read_to_string(root.join(file)).unwrap_or_else(|why| panic!("{file}: {why}"));
            let said: Vec<u32> = text.split(GATES_VAR).skip(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()).collect();
            assert!(said.len() == times && said.iter().all(|said| *said >= ALERTS), "{file}: {said:?}");
        }
        let direct = std::fs::read_to_string(root.join("mobile/Host/Sources/MoonshipHost/TerminalRelay.swift")).unwrap();
        assert!(direct.contains(crate::network::connection::PIN_VAR), "Direct names the certificate it checked");
    }

    /// The security kind: a phone that Direct let in cannot keep its alerts
    /// from Revoke by saying another mark than its own, or none.
    #[test]
    fn a_phone_that_direct_let_in_has_the_mark_direct_checked() {
        let marked = |words: &[&str], direct: Option<&str>| {
            let mut words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            super::marked(&mut words, direct.map(|mark| Marked::Direct(mark.to_owned())).as_ref());
            words
        };
        let own = "q83vEjRWeJCrze8SNFZ4kKvN7xI0VniQq83vEjRWeJA=";
        let says = |phone: &str| crate::chat::js::J::parse(phone).unwrap();
        for said in [r#"{"phone":"p"}"#, r#"{"direct":"CQkJ","phone":"p"}"#, r#"{"phone":"p","direct":""}"#, r#"{"dir\u0065ct":5,"phone":"p"}"#] {
            let words = marked(&["alerts", "add", said], Some(own));
            assert_eq!((says(&words[2]).str("direct"), says(&words[2]).str("phone")), (Some(own), Some("p")), "{said}");
            // One that came another way says it itself.
            assert_eq!(marked(&["alerts", "add", said], None)[2], said);
        }
        // What the Core cannot read goes to it as it came, and is refused
        // there, as a mark said twice is; nothing else changes.
        for words in [&["alerts", "add", "[]"][..], &["alerts", "add", "{"], &["alerts", "add", r#"{"direct":"CQkJ","direct":"Bw=="}"#], &["alerts", "add"], &["alerts", "add", "{}", "{}"], &["alerts", "change", "p", "{}"], &["notify", "add", "{}"], &["alerts"], &[]] {
            assert_eq!(marked(words, Some(own)), words, "{words:?}");
        }
    }

    #[test]
    fn a_sender_that_does_not_judge_a_persons_request_is_never_served_one() {
        for (tag, needs) in PERSONS {
            // Silent, as before 0.30, or garbled: refused.
            let before = (needs - 1).to_string();
            for told in [None, Some(""), Some("0"), Some("0.29.0"), Some("yes"), Some(before.as_str())] {
                assert!(served(tag, told, Who::Person).unwrap_err().contains("update Moonship there"), "{tag} {told:?}");
            }
            // One that judges it is served.
            assert_eq!(served(tag, Some(&needs.to_string()), Who::Person), Ok(()));
            assert_eq!(served(tag, Some(&GATES.to_string()), Who::Person), Ok(()));
            // A far end started inside a Terminal is a program's, whatever
            // it says of its sender; one the Core cannot place is too.
            for who in [Who::Program(Some(7)), Who::Program(None), Who::Silent, Who::Unseen] {
                assert_eq!(served(tag, Some(&GATES.to_string()), who), Err(who.refusal(cannot(tag))), "{tag} {who:?}");
            }
            // Every tag of the list is one the table makes a person's.
            assert!(crate::who::gated(tag));
        }
        // Any other request is served as before.
        assert_eq!(served(Request::PROFILES_TAG, None, Who::Program(Some(7))), Ok(()));
    }
}
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
pub use place::{ROOM, Step, absent, hex, listed_as};
pub use worker::{Destination, KEPT};
pub(crate) use worker::{Broken, HELLO, Keeper};
/// This installation of Moonship, as every greeting tells it.
pub(crate) fn installation() -> io::Result<[u8; 16]> {
    worker::device()
}

/// Whether any other computer is saved here: one may be where that cannot be
/// read.
pub(crate) fn saves_any() -> bool {
    profile::all().map_or(true, |all| !all.is_empty())
}

/// What the computer that is found by this key is saved as.
pub(crate) fn named_by_key(key: &str) -> Option<String> {
    let saved = profile::all().ok()?.into_iter().filter_map(|(_, host)| host.ok());
    saved.into_iter().find(|host| host.way().is_some_and(|way| way.key == key)).map(|host| host.name)
}

/// The web servers of this account that run here, as a phone lists them.
pub(crate) fn servers_here() -> Vec<crate::network::message::Server> {
    let answer = crate::road::take::shell(listens::ASKS, listens::MOST as u64);
    answer.and_then(|answer| listens::read(&answer)).unwrap_or_default()
}

/// The connections that are here now, of phones and of other computers.
pub(crate) fn incoming_connections() -> Vec<Connection> {
    incoming::who().unwrap_or_default().into_iter().map(|(_, connection)| connection).collect()
}

/// Those that are somebody's, each by the name that `change("disconnect")`
/// takes.
pub(crate) fn connections_of(theirs: impl Fn(&Connection) -> bool) -> Vec<String> {
    incoming::who().unwrap_or_default().into_iter().filter(|(_, connection)| theirs(connection)).map(|(name, _)| name).collect()
}
use pace::Why;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;
use worker::{Begun, Paths, Status};

const USAGE: &str =
    "moonship bridge add|set <name> [user@]host [--port N] [--host-key-alias name] [--identity /path/to/key] [--bin /absolute/path]
         moonship bridge list | map
         moonship bridge connect | disconnect | reconnect | remove | status <name>
         moonship bridge install <name>        put Moonship there, or update the one that is
         moonship bridge install --all         update it on every connected computer that has an older one
         moonship bridge ping <name> [count]
         moonship bridge bench <name> [count]   measure echo and 16 MiB of output in two temporary Terminals
         moonship --on <name> app | layout | status | open -- <command>... | attach <id> | ...
The destination is a verified SSH host. Set up key-based login with ssh first.
Use an SSH config alias for jump hosts, custom routes or identity files.
An @ID is another computer that works on this one. Use bridge disconnect @ID to
end that; which of them may come back by themselves is told by moonship link.
A computer you connect stays connected until you disconnect it: Moonship tries
again by itself whatever ended the connection.
Disconnecting leaves every program on the host running.";

static SELECTED: OnceLock<Destination> = OnceLock::new();
pub fn online(name: &str) -> Result<Option<Destination>, String> {
    Destination::online(&Host::load(name)?).map_err(|e| e.to_string())
}

pub fn selected() -> Option<&'static Destination> {
    SELECTED.get()
}

pub fn select(name: &str, cmd: &str) -> Result<(), String> {
    if !matches!(
        cmd,
        "agents"
            | "projects"
            | "capabilities" | "tools"
            | "ask"
            | "chat"
            | "assign"
            | "answer"
            | "history"
            | "inbox"
            | "reply"
            | "cancel"
            | "unqueue"
            | "resume-queue"
            | "open"
            | "read"
            | "write"
            | "clear"
            | "find"
            | "watch"
            | "wait"
            | "resize"
            | "status"
            | "skill"
            | "layout"
            | "sidebar"
            | "profiles"
            | "mcp"
            | "sleep"
            | "wake"
            | "usage"
            | "updates"
            | "tasks"
            | "join"
            | "divide"
            | "tab"
            | "move"
            | "close"
            | "focus"
            | "rename"
            | "balance"
            | "pin"
            | "unpin"
            | "render"
            | "app"
            | "attach"
            | "restore"
            | "device" | "devices"
    ) {
        return Err("use --on <name> with app, a Terminal, a device or an Agent command. See moonship bridge help".into());
    }
    let host = Host::load(name)?;
    // Who opens a window on it wants it connected. A command only uses it.
    if cmd == "app" {
        let _ = host.want(true);
    }
    let dest = Destination::connect(&host).map_err(|e| e.to_string())?;
    SELECTED
        .set(dest)
        .map_err(|_| "a destination was already selected".into())
}

fn ping(host: &Host, count: usize) -> io::Result<()> {
    let target = Destination::connect(host)?;
    let mut stream = target.stream()?;
    stream.reads_within(Some(std::time::Duration::from_secs(10)))?;
    let frame = Request::Layout.encode();
    let mut samples = Vec::with_capacity(count);
    for _ in 0..count {
        let start = Instant::now();
        wire::send(&mut stream, &frame)?;
        let message = wire::receive(&mut stream, wire::MAX_FRAME)?;
        if !matches!(Reply::decode(&message), Some(Reply::Sidebar(_))) {
            return Err(io::Error::other("unexpected reply to bridge ping"));
        }
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    let p = |n: usize| samples[(count * n).div_ceil(100) - 1] as f64 / 1000.;
    println!(
        "{}  {} round trips  p50 {:.3} ms  p95 {:.3} ms  p99 {:.3} ms",
        target.name,
        count,
        p(50),
        p(95),
        p(99)
    );
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Computer {
    pub name: String,
    pub address: String,
    pub port: Option<u16>,
    pub route: String,
    pub state: String,
    pub detail: String,
    /// The Moonship there, if it said its version.
    pub version: Option<Version>,
}

impl Computer {
    /// Its version, if that is before this one.
    pub fn older(&self) -> Option<Version> {
        self.version.filter(|version| *version < Version::current())
    }
}

/// How the reason begins where the profile of a computer cannot be read.
pub const UNREAD: &str = "its profile cannot be read";

fn describe(host: &Host) -> Result<Computer, String> {
    let paths = Paths::for_host(host).map_err(|e| e.to_string())?;
    let text = paths.status();
    let state = text.name().to_owned();
    let detail = match host.wanted() {
        // It is not begun by itself before that reads.
        Err(why) if matches!(text, Status::Offline(_)) => format!("{KEPT} cannot be read: {why}"),
        _ => text.detail(),
    };
    Ok(Computer {
        name: host.name.clone(),
        address: host.address.clone(),
        port: host.port,
        route: host.route(),
        state,
        detail,
        version: paths.version(),
    })
}

/// Why Moonship is not on another computer after all.
pub enum Failure {
    /// It could not be put there, in words for a person.
    Place(String),
    /// It is there, and does not answer.
    Connect(String),
}

impl Failure {
    /// In words, also where they are read on a phone.
    pub fn told(self, name: &str) -> String {
        match self {
            Failure::Place(why) => why,
            Failure::Connect(why) => format!("Moonship is on {name} now, and it does not answer yet. {why}"),
        }
    }

    /// The same for a shell, with what to type there.
    pub fn says(self, name: &str) -> String {
        match self {
            Failure::Connect(why) => Failure::Connect(goes_on(why, name)),
            place => place,
        }
        .told(name)
    }
}

/// Puts this version of Moonship on a saved computer, or has the package
/// there update itself, then reaches it again. A Bridge that is up goes over to
/// it with all that is open, and with what is typed meanwhile; one that does not
/// is taken down first. Where that computer does not answer at once, the link
/// goes on trying by itself. Of many that are asked for, a few go at once.
pub fn install(name: &str, stop: &AtomicBool, tell: impl Fn(Step)) -> Result<(), Failure> {
    let host = Host::load(name).map_err(Failure::Place)?;
    let _place = place::Place::take(stop, &tell).ok_or_else(|| Failure::Place("stopped".into()))?;
    place::place(&host, stop, &tell).map_err(Failure::Place)?;
    tell(Step::Connecting);
    let _ = host.want(true);
    let paths = Paths::for_host(&host);
    if paths.as_ref().is_ok_and(Paths::goes_over) {
        return Ok(());
    }
    let again = paths.and_then(|paths| paths.stop()).and_then(|()| Destination::press(&host).map(drop));
    again.map_err(|e| Failure::Connect(e.to_string()))
}

/// What only a person does, as the refusal of anybody else says it.
pub const PUT: &str = "put Moonship on another computer, or update it there";

/// `moonship bridge install --all`: brings Moonship up to date on every
/// connected computer that has an older one, side by side, and tells each
/// thing that one comes to in a line that begins with its name.
fn install_all() -> Result<(), String> {
    let mut behind = Vec::new();
    for computer in computers()?.into_iter().filter(|computer| computer.state != "incoming") {
        if computer.state != "online" {
            eprintln!("{} is not connected and is left out.", computer.name);
        } else if computer.older().is_some() {
            behind.push(computer.name);
        }
    }
    if behind.is_empty() {
        println!("No connected computer has a Moonship older than {}.", Version::current());
        return Ok(());
    }
    let one = |name: &str| {
        let last = std::cell::Cell::new("");
        let tell = |step| {
            let says = match step {
                Step::Waiting => "waits for its turn",
                Step::Looking => "looking…",
                Step::Fetching(_) => "downloading…",
                Step::Sending(_) => "installing…",
                Step::Updating(_) => "updating the package there…",
                Step::Connecting => "connecting…",
            };
            if last.replace(says) != says {
                println!("{name}: {says}");
            }
        };
        match install(name, &AtomicBool::new(false), tell) {
            Ok(()) => {
                let has = Host::load(name).and_then(|host| describe(&host)).ok().and_then(|computer| computer.version);
                println!("{name}: has Moonship {}", has.unwrap_or(Version::current()));
                true
            }
            Err(failure) => {
                eprintln!("{name}: {}", failure.says(name));
                false
            }
        }
    };
    let went = std::thread::scope(|scope| {
        let asked: Vec<_> = behind.iter().map(|name| scope.spawn(|| one(name))).collect();
        asked.into_iter().filter_map(|asked| asked.join().ok()).filter(|went| *went).count()
    });
    match behind.len() - went {
        0 => Ok(()),
        1 => Err("One computer was not updated.".into()),
        n => Err(format!("{n} computers were not updated.")),
    }
}

/// How a saved computer is reached over SSH: its address, `[user@]host`,
/// and its port where one was given. An editor opens its folders so.
pub fn reached_by(name: &str) -> Option<(String, Option<u16>)> {
    let host = Host::load(name).ok()?;
    Some((host.address, host.port))
}

pub fn computers() -> Result<Vec<Computer>, String> {
    let listed = profile::all()?.into_iter().map(|(name, host)| match host {
        Ok(host) => describe(&host),
        // It waits for a person, who has it written anew or removes it.
        Err(why) => Ok(Computer { address: name.clone(), route: name.clone(), name, port: None, state: "offline".into(), detail: format!("{UNREAD}: {why}"), version: None }),
    });
    let mut computers = listed.collect::<Result<Vec<_>, _>>()?;
    computers.extend(incoming::list().map_err(|e| e.to_string())?);
    Ok(computers)
}

/// Begins every link that is wanted and that nobody holds, as a window
/// starts, each on a thread of its own; and anew those that another login of
/// this Mac left behind, or that another Moonship began, as the one before an
/// update.
pub fn renew() {
    for host in profile::all().unwrap_or_default().into_iter().filter_map(|(_, host)| host.ok()) {
        let _ = std::thread::Builder::new().name("link-again".into()).spawn(move || {
            if let Err(e) = Destination::renew(&host) {
                eprintln!("moonship: the link to {} is not there again yet: {e}", host.name);
            }
        });
    }
}

/// How often one link is begun whose process ends at once, as where there is
/// no memory for one: the last time, and how many times in a row.
static BEGUN: LazyLock<Mutex<HashMap<String, (Instant, u32)>>> = LazyLock::new(Mutex::default);

/// Whether a link that nobody holds is begun again now.
fn due(name: &str, now: Instant) -> bool {
    let mut begun = BEGUN.lock().unwrap_or_else(PoisonError::into_inner);
    let (at, times) = begun.get(name).copied().unwrap_or((now, 0));
    let pause = Duration::from_secs(2 << times.min(5));
    let since = now.duration_since(at);
    if times > 0 && since < pause {
        return false;
    }
    // One that held for a while begins to count anew.
    let times = if since > 2 * pause { 1 } else { times + 1 };
    begun.insert(name.to_owned(), (now, times));
    true
}

#[test]
fn a_link_whose_process_ends_right_away_is_begun_ever_more_slowly_and_at_once_after_one_that_held() {
    let first = Instant::now();
    let due = |second| due("ends-right-away", first + Duration::from_secs(second));
    let begun: Vec<u64> = (0..200).filter(|second| due(*second)).collect();
    assert_eq!(begun, [0, 4, 12, 28, 60, 124, 188]);
    // The last one held for more than two minutes.
    assert!(due(317) && !due(320) && due(321));
}

/// How the state of a computer that may come in begins, which nobody saved
/// here: what is known of it is its key, its name and when it was here.
pub const KNOWN: &str = "known";

/// Those that may come in over the road and are not saved here, each by an @
/// and its key: with `detail` empty while it is here. What `computers` has of
/// those goes, as they are here under one name each.
fn known(computers: &mut Vec<Computer>) {
    let Ok(all) = crate::road::computers::all() else { return };
    if all.is_empty() {
        return;
    }
    let here = incoming::who().unwrap_or_default();
    let saved: Vec<String> = profile::all().unwrap_or_default().into_iter().filter_map(|(_, host)| host.ok()?.way()).map(|way| way.key).collect();
    for computer in all.into_iter().filter(|computer| !saved.contains(&computer.key)) {
        let theirs = Connection::Link(computer.key.clone());
        let ids: Vec<&String> = here.iter().filter(|(_, connection)| *connection == theirs).map(|(id, _)| id).collect();
        computers.retain(|one| !ids.contains(&&one.name));
        let seen = if ids.is_empty() { computer.seen.to_string() } else { String::new() };
        let version = Version::parse(&computer.moonship);
        let name = computer.called();
        computers.push(Computer { name: format!("@{}", computer.key), route: name.clone(), address: name, port: None, state: KNOWN.into(), detail: seen, version });
    }
}

/// The computers as a running window shows them, asked every second. A link
/// that is wanted and that nobody holds is begun here: its process was
/// killed, or ended with what macOS ended it with. To the window it is one
/// that connects, and its rows stay. One whose computer showed another key
/// waits for a person, or for another network, where another computer can
/// have had that address.
pub fn tended() -> Result<Vec<Computer>, String> {
    static NETWORK: LazyLock<Option<Mutex<crate::sys::Network>>> = LazyLock::new(|| crate::sys::Network::new().ok().map(Mutex::new));
    let mut computers = computers()?;
    // A phone is one of the phones, also while it is here.
    if computers.iter().any(|computer| computer.state == "incoming") {
        let phones = crate::network::phones::connections();
        computers.retain(|computer| !phones.contains(&computer.name));
    }
    known(&mut computers);
    let moved = NETWORK.as_ref().is_some_and(|network| network.lock().unwrap_or_else(PoisonError::into_inner).changed());
    for computer in computers.iter_mut().filter(|computer| computer.state == "offline") {
        let Some((host, paths)) = Host::load(&computer.name).ok().and_then(|host| Some((host.clone(), Paths::for_host(&host).ok()?))) else { continue };
        if !paths.dropped().is_some_and(|why| why != Why::Another || moved) {
            continue;
        }
        if due(&host.name, Instant::now()) && !crate::login::ended() {
            paths.settle();
            if let Err(e) = Destination::begin(&host) {
                eprintln!("moonship: the link to {} could not be begun: {e}", host.name);
            }
        }
        (computer.state, computer.detail) = ("connecting".to_owned(), String::new());
    }
    Ok(computers)
}

/// A person goes to a computer that is on its way back: it is tried now.
pub fn hurry(name: &str) {
    if let Some(paths) = Host::load(name).ok().and_then(|host| Paths::for_host(&host).ok()) {
        paths.hurry();
    }
}

/// What is wrong with a name or a route, before anything is saved.
#[derive(Debug, PartialEq, Eq)]
pub enum Wrong {
    Name,
    Address,
    /// The first option that is not understood.
    Option(String),
}

/// Checks a name and a route as `add` would, and saves nothing.
pub fn check(name: &str, route: &str) -> Result<(), Wrong> {
    if !profile::named(name) {
        return Err(Wrong::Name);
    }
    let fields: Vec<_> = route.split_ascii_whitespace().collect();
    let (address, options) = fields.split_first().ok_or(Wrong::Address)?;
    Host::parse(name, address, &[]).map_err(|_| Wrong::Address)?;
    Host::parse(name, address, options).map_err(|_| {
        let wrong = options.chunks(2).find(|pair| Host::parse(name, address, pair).is_err());
        Wrong::Option(wrong.map_or(options[0], |pair| pair[0]).to_owned())
    })?;
    Ok(())
}

/// Both entry points use the same route validation, worker lifetime and
/// peer check. Starting a window is an explicit user action.
pub fn change(op: &str, name: &str, route: &str) -> Result<(), String> {
    if op == "remove" {
        crate::app::browser_profiles::computer_goes(name)?;
    }
    match (op, name.strip_prefix('@')) {
        ("disconnect", Some(_)) => return incoming::disconnect(name).map_err(|e| e.to_string()),
        ("remove", Some(key)) => return crate::road::computers::remove(key).map_err(|e| e.to_string()),
        _ => {}
    }
    let changed = make(op, name, route);
    // Whatever came of it: one that is wanted now and does not answer yet is
    // another thing to a phone, too.
    crate::network::revision::rises();
    changed
}

fn make(op: &str, name: &str, route: &str) -> Result<(), String> {
    if matches!(op, "add" | "set") {
        let fields: Vec<_> = route.split_ascii_whitespace().collect();
        let (address, options) = fields.split_first().ok_or("Enter the SSH address")?;
        return save(op, name, address, options);
    }
    let host = if op == "remove" { Host::saved(name) } else { Host::load(name) }?;
    let paths = Paths::for_host(&host).map_err(|e| e.to_string())?;
    if op == "remove" {
        // No window begins it meanwhile.
        let _ = host.want(false);
        paths.forget().map_err(|e| e.to_string())?;
        host.remove()?;
        crate::network::forget(name);
        return Ok(());
    }
    // What the person wants is kept first: whatever begins or ends the link
    // from here on goes by it.
    let kept = host.want(op != "disconnect");
    if matches!(op, "reconnect" | "disconnect") {
        paths.stop().map_err(|e| e.to_string())?;
    }
    if op == "disconnect" {
        return kept.map_err(|e| format!("it is connected again by itself, as that could not be kept: {e}"));
    }
    Destination::press(&host).map_err(|e| e.to_string())?;
    if op == "open" {
        use std::process::{Command, Stdio};
        let mut child = Command::new(crate::beside::own().map_err(|e| e.to_string())?)
            .args(["--on", name, "app"])
            .env_remove("MOONSHIP_TERMINAL")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}

fn save(op: &str, name: &str, address: &str, options: &[&str]) -> Result<(), String> {
    let replacement = Host::parse(name, address, options)?;
    if op == "add" {
        return replacement.save(false);
    }
    let paths = Paths::for_host(&Host::saved(name)?).map_err(|e| e.to_string())?;
    paths.settle();
    // The new way first: a link that is begun from here on has it, and none
    // that leads to whoever answered at the one before.
    replacement.save(true)?;
    replacement.forget_way();
    paths.leave_way().map_err(|e| e.to_string())
}

/// Why a computer did not answer, for a shell, where nothing else says that
/// Moonship goes on trying.
fn goes_on(why: String, name: &str) -> String {
    let tries = Host::load(name).ok().and_then(|host| Paths::for_host(&host).ok()).is_some_and(|paths| paths.wanted() && paths.dropped().is_none());
    if tries { format!("{why}\nMoonship tries again by itself. To stop it: moonship bridge disconnect {name}") } else { why }
}

pub fn run(args: &[&str]) -> Result<(), String> {
    match args {
        [op @ ("add" | "set"), name, address, rest @ ..] => {
            let saved = save(op, name, address, rest);
            crate::network::revision::rises();
            saved
        }
        ["list"] | [] | ["map"] => {
            let hosts = computers()?;
            if args == ["map"] {
                println!("● This computer");
            }
            for (i, h) in hosts.iter().enumerate() {
                if args == ["map"] {
                    let fork = if i + 1 == hosts.len() { "╰" } else { "├" };
                    let dot = match h.state.as_str() {
                        "online" => "●",
                        "incoming" => "◀",
                        _ => "○",
                    };
                    println!(
                        "  {fork}──{dot}  {}  {}  {}  {}",
                        h.name, h.address, h.state, h.detail
                    );
                } else {
                    println!("{}\t{}\t{}\t{}", h.name, h.route, h.state, h.detail);
                }
            }
            Ok(())
        }
        ["status", name] => {
            let h = if name.starts_with('@') {
                incoming::list()
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .find(|h| h.name == *name)
                    .ok_or("incoming Bridge not found")?
            } else {
                describe(&Host::load(name)?)?
            };
            println!("{}\t{}\t{}\t{}", h.name, h.route, h.state, h.detail);
            Ok(())
        }
        ["serve"] => worker::serve().map_err(|e| e.to_string()),
        ["devices"] => crate::devices::carries().map_err(|e| e.to_string()),
        ["supervise", name] => worker::supervise(&Host::load(name)?, Begun::Asked).map_err(|e| e.to_string()),
        ["supervise", name, "again"] => worker::supervise(&Host::load(name)?, Begun::Again).map_err(|e| e.to_string()),
        ["supervise", name, "wanted"] => worker::supervise(&Host::load(name)?, Begun::Wanted).map_err(|e| e.to_string()),
        ["supervise", name, "over"] => worker::take_over(&Host::load(name)?).map_err(|e| e.to_string()),
        [op @ ("bench" | "ping"), name, tail @ ..] => {
            let count = match tail {
                [] => {
                    if *op == "bench" {
                        200
                    } else {
                        1
                    }
                }
                [n] => n
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=10000).contains(n))
                    .ok_or("count must be 1 to 10000")?,
                _ => return Err(USAGE.into()),
            };
            let host = Host::load(name)?;
            if *op == "bench" {
                Destination::connect(&host)
                    .and_then(|dest| measure::bench(&dest, count))
                    .map_err(|e| e.to_string())
            } else {
                ping(&host, count).map_err(|e| e.to_string())
            }
        }
        ["install", ..] if let Err(why) = crate::who::told(Some(std::process::id())).refuse(PUT) => Err(why),
        ["install", "--all"] => install_all(),
        ["install", name] => {
            let last = std::cell::Cell::new(None);
            install(name, &AtomicBool::new(false), |step| {
                if last.replace(Some(step)) != Some(step) {
                    match step {
                        // Nothing else goes on in this process.
                        Step::Waiting => {}
                        Step::Looking => eprintln!("Looking at {name}…"),
                        Step::Updating(_) => eprintln!("Updating the package there…"),
                        Step::Fetching(percent) => eprint!("\rDownloading… {percent} %  "),
                        Step::Sending(percent) => eprint!("\rInstalling… {percent} %  "),
                        Step::Connecting => eprintln!("\rConnecting…          "),
                    }
                }
            })
            .map_err(|failure| {
                if matches!(last.get(), Some(Step::Fetching(_) | Step::Sending(_))) {
                    eprintln!();
                }
                failure.says(name)
            })?;
            run(&["status", name])
        }
        [op @ ("connect" | "disconnect" | "reconnect" | "remove"), name] => {
            change(op, name, "").map_err(|why| match absent(&why, name) {
                Some(Ok(())) => format!("Moonship is not on {name} yet. Put it there with: moonship bridge install {name}"),
                Some(Err(why)) => why,
                None => goes_on(why, name),
            })?;
            if *op == "remove" || name.starts_with('@') {
                return Ok(());
            }
            run(&["status", name])
        }
        ["help" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}
