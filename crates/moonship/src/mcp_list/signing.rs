//! Signing an agent in to a server of the list, by a press on the page.
//!
//! The sign-in is the agent's own: its program asks the service where the
//! person's browser is to go, hears it come back, and keeps what it is given
//! where it keeps such things. Moonship runs that program for it (`claude`),
//! or asks Codex's server (`codex`), tells the page which address the browser
//! is to open, and holds the program until the person is done, five minutes
//! at most. It never sees a token.
//!
//! `signin NAME AGENT PROFILE` begins one, or takes up the one under way;
//! `signed NAME AGENT PROFILE` tells how it stands, and asks the agent where
//! none is; `finish NAME AGENT PROFILE ADDRESS` hands on where the browser
//! ended, and without an address gives the sign-in up. Each is answered by a
//! `Signing`. `signed NAME` asks every agent that has the server, and is
//! answered with the list. What an agent said is kept in the list.

mod claude;
mod codex;

use super::asked::{self, Here, UNKNOWN};
use super::told::{How, Signs};
use super::client::{self, Found};
use super::{Answered, Server, Tried};
use crate::agents::Agent;
use crate::chat::js::J;
use crate::hearing::http::Call;
use crate::sys::Pid;
use crate::usage::Problem;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

pub const NOT_FINISHED: &str = "The sign-in was not finished.";
const NOT_THE_ONE: &str = "Paste the whole address the browser ended on.";
const ANOTHER: &str = "This is not the address of this sign-in.";
/// How much an agent's program may say in one sign-in: its tools, too.
const MOST_SAID: usize = 16 << 20;

/// How an agent stands to a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signing {
    /// It waits for the person's browser, which is to open `url`.
    Waiting {
        url: String,
        /// Where the browser comes back to on the list's computer; 0 where it
        /// comes back to another place.
        port: u16,
        /// After how many seconds the sign-in is given up.
        left: u64,
    },
    Signed,
    /// Why not, in a sentence; empty where nobody was signing in, or where
    /// the person gave it up.
    Unsigned(String),
}

impl Signing {
    pub fn json(&self) -> String {
        let (state, url, port, left, why) = match self {
            Signing::Waiting { url, port, left } => ("waiting", url.as_str(), *port, *left, ""),
            Signing::Signed => ("signed", "", 0, 0, ""),
            Signing::Unsigned(why) => ("unsigned", "", 0, 0, why.as_str()),
        };
        J::obj().with("version", 1u64).with("state", state).with("url", url).with("port", u64::from(port)).with("left", left).with("why", why).text()
    }

    /// What a computer answered; none where that is no such answer.
    pub fn parse(text: &str) -> Option<Signing> {
        let told = J::parse(text)?;
        Some(match told.str("state")? {
            // Nothing but a page of the web is for a browser to open.
            "waiting" => Signing::Waiting { url: told.str("url").filter(|url| super::host(url).is_some())?.to_owned(), port: told.num("port").unwrap_or_default() as u16, left: told.num("left").unwrap_or_default() as u64 },
            "signed" => Signing::Signed,
            "unsigned" => Signing::Unsigned(told.str("why").unwrap_or_default().to_owned()),
            _ => return None,
        })
    }
}

/// How a sign-in begins.
enum Begun {
    /// It is signed in already.
    Signed(Found),
    /// The browser is to open this.
    Go(String),
}

/// An agent's program, asked about one server.
trait Asked: Send {
    /// The process that was started for it, which leads all it starts; none
    /// where one that runs anyway is asked.
    fn program(&self) -> Option<Pid>;
    /// Whether it is signed in, and what it then has there. Until `until`.
    fn signed(&mut self, until: Instant) -> Result<Option<Found>, String>;
    /// Begins a sign-in.
    fn begin(&mut self, until: Instant) -> Result<Begun, String>;
    /// How the one it began ended; none while it waits for the browser.
    fn ended(&mut self) -> Option<Result<Found, String>>;
    /// Gives it the address the browser ended on.
    fn came(&mut self, address: &str) -> Result<(), String>;
}

/// How long the parts of it take, at most.
#[derive(Clone, Copy)]
struct Within {
    /// The person, from the press.
    person: Duration,
    /// An agent's first answer.
    agent: Duration,
    /// One answer to `signed` while a sign-in is under way.
    turn: Duration,
    /// Until an agent took an address, and until it is then signed in.
    finish: Duration,
    /// Between two looks at a sign-in under way.
    look: Duration,
}

const WITHIN: Within = Within { person: Duration::from_secs(300), agent: Duration::from_secs(45), turn: Duration::from_secs(10), finish: Duration::from_secs(15), look: Duration::from_millis(500) };

/// How long what became of a sign-in is told again, and what every agent said
/// of a server is taken for so.
const KEPT: Duration = Duration::from_secs(60);

/// The agent of a profile, ready to be asked about a server; none where
/// nobody can be signed in, as the profile was never used. A person's press
/// makes its folder then.
type Open = Arc<dyn Fn(&Server, &str, bool) -> Result<Option<Box<dyn Asked>>, String> + Send + Sync>;

/// Answers the words of a sign-in to a server of the list in the file at
/// `path`. Blocks: the first answer up to 45 seconds, `signed NAME` twice that.
pub fn asked_in(path: &Path, words: &[&str]) -> Result<String, String> {
    asked_with(path, words, &Here::look(path), &(Arc::new(open) as Open), WITHIN)
}

fn asked_with(path: &Path, words: &[&str], here: &Here, open: &Open, within: Within) -> Result<String, String> {
    let server = |name: &str| {
        let list = super::read_at(path)?;
        list.of(name).cloned().ok_or_else(|| list.gone(name))
    };
    if let ["signed", name] = words {
        everyone(path, &server(name)?, here, open, within)?;
        return asked::answer(path, &["list"], here);
    }
    let [word, name, agent, profile, rest @ ..] = words else { return Err(UNKNOWN.into()) };
    let known = here.agents.iter().find(|known| known.id == *agent && known.signs == Signs::Here).filter(|known| known.profiles.iter().any(|(id, _)| id == profile));
    let server = server(name)?;
    let (Some(known), true) = (known, server.is_address()) else { return Err(UNKNOWN.into()) };
    let of = Of { path: path.to_owned(), server: server.name.clone(), profile: (*profile).to_owned() };
    let signing = match (*word, rest) {
        ("signin", []) => Held::begin(of, server, &known.title, open, within).stands(Instant::now() + within.agent + Duration::from_secs(5), |stands| stands.now.is_some()),
        ("signed", []) => match Held::known(&of) {
            Some(held) => held.stands(Instant::now() + within.turn, |stands| stands.over.is_some()),
            None => ask(path, &server, profile, open, within),
        },
        ("finish", []) => {
            Held::known(&of).inspect(|held| held.give_up());
            Signing::Unsigned(String::new())
        }
        ("finish", [address]) => match Held::known(&of) {
            Some(held) => {
                held.came(address, within)?;
                held.stands(Instant::now() + within.finish, |stands| stands.over.is_some())
            }
            None => Signing::Unsigned(NOT_FINISHED.into()),
        },
        _ => return Err(UNKNOWN.into()),
    };
    Ok(signing.json())
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Which sign-in: the server of a list, and the profile that signs in.
#[derive(Clone, PartialEq, Eq)]
struct Of {
    path: PathBuf,
    server: String,
    profile: String,
}

/// A sign-in under way, or one that ended a moment ago.
struct Held {
    of: Of,
    ends: Instant,
    stands: Mutex<Stands>,
    changed: Condvar,
    /// To the thread that has the agent's program.
    say: Mutex<mpsc::Sender<Say>>,
}

#[derive(Default)]
struct Stands {
    /// None until the agent said where the browser is to go.
    now: Option<Signing>,
    /// Since when it is over.
    over: Option<Instant>,
    /// The agent's program, while one runs for it alone.
    program: Option<Pid>,
}

enum Say {
    Came(String, mpsc::Sender<Result<(), String>>),
    GivenUp,
}

static HELD: Mutex<Vec<Arc<Held>>> = Mutex::new(Vec::new());

impl Held {
    fn known(of: &Of) -> Option<Arc<Held>> {
        let mut all = lock(&HELD);
        all.retain(|held| lock(&held.stands).over.is_none_or(|at| at.elapsed() < KEPT));
        all.iter().find(|held| held.of == *of).cloned()
    }

    fn is_over(&self) -> bool {
        lock(&self.stands).over.is_some()
    }

    /// Begins one, or takes up the one under way.
    fn begin(of: Of, server: Server, title: &str, open: &Open, within: Within) -> Arc<Held> {
        let (say, heard) = mpsc::channel();
        let held = {
            let mut all = lock(&HELD);
            if let Some(held) = all.iter().find(|held| held.of == of && !held.is_over()) {
                return Arc::clone(held);
            }
            all.retain(|held| held.of != of);
            let held = Arc::new(Held { of, ends: Instant::now() + within.person, stands: Mutex::default(), changed: Condvar::new(), say: Mutex::new(say) });
            all.push(Arc::clone(&held));
            held
        };
        let (mine, open) = (Arc::clone(&held), Arc::clone(open));
        let begun = std::thread::Builder::new().name("mcp-sign-in".into()).spawn(move || {
            // The program goes after what became of it is told: it may take
            // a moment to leave.
            let mut agent = None;
            let over = mine.run(&mut agent, &server, &heard, &open, within);
            mine.end(over);
        });
        if begun.is_err() {
            held.end(Signing::Unsigned(format!("{title} could not be started.")));
        }
        held
    }

    fn run(&self, agent: &mut Option<Box<dyn Asked>>, server: &Server, heard: &mpsc::Receiver<Say>, open: &Open, within: Within) -> Signing {
        let until = Instant::now() + within.agent;
        let begun = open(server, &self.of.profile, true).and_then(|opened| {
            let agent = agent.insert(opened.ok_or(NOT_FINISHED)?);
            lock(&self.stands).program = agent.program();
            agent.begin(until)
        });
        let Some(agent) = agent else { return Signing::Unsigned(begun.err().unwrap_or_default()) };
        let signed = |found: &Found| {
            keep(&self.of, server, Some(found));
            Signing::Signed
        };
        let url = match begun {
            Ok(Begun::Signed(found)) => return signed(&found),
            Ok(Begun::Go(url)) => url,
            Err(why) => return Signing::Unsigned(why),
        };
        let port = comes_back(&url).and_then(|back| own_place(&back)).map_or(0, |(_, port)| port);
        self.tell(Signing::Waiting { url: url.clone(), port, left: 0 });
        while Instant::now() < self.ends {
            match heard.recv_timeout(within.look) {
                Ok(Say::Came(address, answer)) => {
                    let came = pasted(&url, &address).and_then(|address| agent.came(&address));
                    let _ = answer.send(came);
                }
                Ok(Say::GivenUp) | Err(mpsc::RecvTimeoutError::Disconnected) => return Signing::Unsigned(String::new()),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            match agent.ended() {
                None => {}
                Some(Ok(found)) => return signed(&found),
                Some(Err(why)) => return Signing::Unsigned(why),
            }
        }
        Signing::Unsigned(NOT_FINISHED.into())
    }

    fn tell(&self, signing: Signing) {
        let mut stands = lock(&self.stands);
        if stands.over.is_none() {
            stands.now = Some(signing);
        }
        self.changed.notify_all();
    }

    /// Unless it is over: the person may have given it up meanwhile.
    fn end(&self, signing: Signing) {
        let mut stands = lock(&self.stands);
        if stands.over.is_none() {
            *stands = Stands { now: Some(signing), over: Some(Instant::now()), program: None };
        }
        self.changed.notify_all();
    }

    fn give_up(&self) {
        self.end(Signing::Unsigned(String::new()));
        let _ = lock(&self.say).send(Say::GivenUp);
    }

    /// Hands on the address a person pasted, or says why it is none.
    fn came(&self, address: &str, within: Within) -> Result<(), String> {
        let (answer, taken) = mpsc::channel();
        if lock(&self.say).send(Say::Came(address.to_owned(), answer)).is_err() {
            return Ok(());
        }
        // One that ended meanwhile says itself how.
        taken.recv_timeout(within.finish).unwrap_or(Ok(()))
    }

    /// How it stands once that is `enough`, or at `until`.
    fn stands(&self, until: Instant, enough: impl Fn(&Stands) -> bool) -> Signing {
        let mut stands = lock(&self.stands);
        while !enough(&stands) {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            stands = self.changed.wait_timeout(stands, left).unwrap_or_else(PoisonError::into_inner).0;
        }
        match stands.now.clone() {
            Some(Signing::Waiting { url, port, .. }) => Signing::Waiting { url, port, left: self.ends.saturating_duration_since(Instant::now()).as_secs() },
            Some(signing) => signing,
            None => Signing::Unsigned(NOT_FINISHED.into()),
        }
    }
}

/// Whether `pid` is of an agent's program that this process runs for a
/// sign-in right now.
pub fn runs(pid: Pid) -> bool {
    lock(&HELD).iter().any(|held| lock(&held.stands).program.is_some_and(|program| program == pid || crate::sys::group_of(pid) == Some(program)))
}

/// Asks the agent of `profile` whether it is signed in to `server`, and keeps
/// what it says.
fn ask(path: &Path, server: &Server, profile: &str, open: &Open, within: Within) -> Signing {
    let of = Of { path: path.to_owned(), server: server.name.clone(), profile: profile.to_owned() };
    let until = Instant::now() + within.agent;
    let said = open(server, profile, false).and_then(|agent| agent.map_or(Ok(None), |mut agent| agent.signed(until)));
    match said {
        Ok(found) => {
            keep(&of, server, found.as_ref());
            if found.is_some() { Signing::Signed } else { Signing::Unsigned(String::new()) }
        }
        // It could not say: what it said before stays.
        Err(why) => Signing::Unsigned(why),
    }
}

/// Asks every agent that signs in here and has `server`, two at a time, each
/// profile of it; not where that was done a moment ago, and not of a server
/// that asks for no sign-in.
fn everyone(path: &Path, server: &Server, here: &Here, open: &Open, within: Within) -> Result<(), String> {
    static ASKED: Mutex<Vec<(PathBuf, String, u32, Instant)>> = Mutex::new(Vec::new());
    if server.tried.as_ref().is_none_or(|tried| tried.answered != Answered::SignIn) || !server.is_address() {
        return Ok(());
    }
    {
        let mut asked = lock(&ASKED);
        asked.retain(|(.., at)| at.elapsed() < KEPT);
        if asked.iter().any(|(list, name, revision, _)| list == path && *name == server.name && *revision == server.revision) {
            return Ok(());
        }
        asked.push((path.to_owned(), server.name.clone(), server.revision, Instant::now()));
    }
    let list = super::read_at(path)?;
    let have = here.agents.iter().filter(|agent| agent.signs == Signs::Here && list.gives(server, &agent.id, agent.how == How::Own));
    let profiles = Mutex::new(have.flat_map(|agent| agent.profiles.iter().map(|(id, _)| id.as_str())).collect::<Vec<_>>().into_iter());
    let until = Instant::now() + within.agent;
    std::thread::scope(|threads| {
        for _ in 0..2 {
            threads.spawn(|| {
                while Instant::now() < until {
                    let Some(profile) = lock(&profiles).next() else { return };
                    let of = Of { path: path.to_owned(), server: server.name.clone(), profile: profile.to_owned() };
                    // One that signs in right now will say so itself.
                    if Held::known(&of).is_none_or(|held| held.is_over()) {
                        ask(path, server, profile, open, within);
                    }
                }
            });
        }
    });
    Ok(())
}

/// Keeps in the list whether the agent of a profile is signed in, and what
/// the server then told it: Moonship itself is told nothing there. Not of a
/// server that is another by now.
fn keep(of: &Of, server: &Server, found: Option<&Found>) {
    let found = found.map(|found| {
        let Found { version, tools } = client::plain(server, found.clone());
        Tried { at: crate::versions::now(), answered: Answered::SignIn, why: String::new(), said: String::new(), version, tools }.kept()
    });
    let _ = super::update_at(&of.path, |list| {
        let Some(known) = list.servers.iter_mut().find(|known| known.name == of.server && known.runs == server.runs) else { return Ok(()) };
        known.signed.insert(of.profile.clone(), found.is_some());
        if let Some(found) = &found
            && known.tried.as_ref().is_none_or(|tried| tried.answered == Answered::SignIn && (tried.tools != found.tools || tried.version != found.version))
        {
            known.tried = Some(found.clone());
        }
        Ok(())
    });
}

/// The agent of `profile` on this computer.
fn open(server: &Server, profile: &str, pressed: bool) -> Result<Option<Box<dyn Asked>>, String> {
    let runs = crate::usage::runs(profile)?;
    if runs.program.is_empty() {
        return Err(stopped(runs.agent, Problem::NotInstalled));
    }
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().map_err(|e| format!("Moonship has no folder of its own to run it in ({e})."))?;
    let command = crate::usage::command(Path::new(&runs.program), &runs.env)?;
    open_as(server, runs.agent, command, crate::profiles::kept_by(runs.agent, &runs.env), &runtime.dir, pressed)
}

/// `agent` as `command` runs it, in a folder made in `folder`; `home` is where
/// the profile has it keep its own.
fn open_as(server: &Server, agent: Agent, command: Command, home: Option<PathBuf>, folder: &Path, pressed: bool) -> Result<Option<Box<dyn Asked>>, String> {
    if let Some(home) = home.filter(|home| !home.is_dir()) {
        use std::os::unix::fs::DirBuilderExt;
        // Its program would make the folder for everyone to read.
        if !pressed {
            return Ok(None);
        }
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&home).map_err(|e| format!("The profile's folder could not be made ({e})."))?;
    }
    Ok(Some(match agent {
        Agent::Claude => Box::new(claude::Claude::open(command, server)?),
        Agent::Codex => Box::new(codex::Codex::open(command, folder, server)?),
        _ => return Err(UNKNOWN.into()),
    }))
}

/// Why an agent's program gave no answer, in words of this page.
fn stopped(agent: Agent, problem: Problem) -> String {
    match problem {
        Problem::NotInstalled => format!("{} is not on {}.", agent.title(), client::HERE),
        Problem::Unsupported => update(agent),
        Problem::SignedOut => format!("{} is not signed in itself yet.", agent.title()),
        Problem::Failed(why) => why,
    }
}

fn update(agent: Agent) -> String {
    format!("Update {} to sign in from here.", agent.title())
}

/// What an agent says of `server`, as the end of a sentence of ours: its
/// first line, without a key.
fn says(server: &Server, words: &str) -> String {
    let line = words.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("no reason was told");
    super::cut(client::without_keys(server, line).trim_end_matches('.'), 200).to_owned()
}

/// Where the browser comes back to once the person is done at `url`: the
/// address the agent gave the service. None where there is more than one: the
/// page a service names may bring one of its own, and an agent adds its own
/// to that.
pub fn comes_back(url: &str) -> Option<String> {
    let plain = |text: &str| crate::projects::address::percent_decoded(&text.replace('+', " "));
    let asks = url.split('#').next()?.split_once('?')?.1;
    let mut named = asks.split('&').filter_map(|ask| {
        let (name, value) = ask.split_once('=').unwrap_or((ask, ""));
        (plain(name).as_deref() == Some("redirect_uri")).then_some(value)
    });
    plain(named.next().filter(|_| named.next().is_none())?)
}

/// Where the browser of a sign-in at `url` comes back to on the computer it is
/// opened on, for a client on another device that catches it there. None where
/// it is an address of the web, or not to be told.
pub fn returns(url: &str) -> Option<String> {
    comes_back(url).filter(|back| own_place(back).is_some())
}

/// What `back` names of the computer it is opened on, its addresses and the
/// port; none where it is an address of another one.
pub fn own_place(back: &str) -> Option<(Vec<IpAddr>, u16)> {
    let (host, port) = super::host(back)?.rsplit_once(':')?;
    let (older, newer) = (IpAddr::from(Ipv4Addr::LOCALHOST), IpAddr::from(Ipv6Addr::LOCALHOST));
    let addresses = match host.to_ascii_lowercase().as_str() {
        // A browser tries both.
        "localhost" => vec![older, newer],
        "127.0.0.1" => vec![older],
        "[::1]" => vec![newer],
        _ => return None,
    };
    Some((addresses, port.parse().ok()?))
}

/// The host with its port, and the path, of an address over HTTP. The names
/// of the computer itself are one.
fn place(address: &str) -> Option<(String, &str)> {
    let host = super::host(address)?;
    let rest = address.split_once("://")?.1.split(['?', '#']).next()?;
    let path = rest.split_once('/').map_or("", |(_, path)| path);
    let host = host.to_ascii_lowercase();
    let own = ["127.0.0.1", "[::1]"].iter().find_map(|own| host.strip_prefix(own)).filter(|rest| rest.is_empty() || rest.starts_with(':'));
    Some((own.map_or(host.clone(), |port| format!("localhost{port}")), path))
}

/// `address`, as a person copied it out of the browser, where the sign-in at
/// `url` can have ended there.
pub fn pasted(url: &str, address: &str) -> Result<String, String> {
    let address = address.trim();
    // Some browsers leave the scheme of the web out.
    let address = if address.contains("://") { address.to_owned() } else { format!("http://{address}") };
    let ended = address.split_once('?').is_some_and(|(_, asks)| asks.split(['&', '#']).any(|ask| ask.starts_with("code=") || ask.starts_with("error=")));
    let whole = address.bytes().all(|c| c.is_ascii_graphic()) && address.len() <= 16 << 10;
    let same = match comes_back(url) {
        Some(back) => place(&back).is_some_and(|back| place(&address) == Some(back)),
        // A service may be told it beforehand: the agent knows whether it is.
        None => place(&address).is_some(),
    };
    match (ended && whole, same) {
        (true, true) => Ok(address),
        (true, false) => Err(ANOTHER.into()),
        (false, _) => Err(NOT_THE_ONE.into()),
    }
}

/// Opens on this computer the address the browser of another one ended on,
/// for an agent that hears it only here. Nothing is ever opened but a port of
/// the computer itself at which an agent waits.
pub fn opened_here(url: &str, address: &str) -> Result<(), String> {
    let address = pasted(url, address)?;
    let (_, port) = own_place(&address).ok_or(NOT_THE_ONE)?;
    if !crate::bridge::preview::an_agent_waits_at(port) {
        return Err(NOT_FINISHED.into());
    }
    let mut call = Call::to(&address).through("", "*");
    call.seconds = 10;
    match call.begin() {
        Ok(answer) if answer.status < 400 => Ok(()),
        Ok(_) => Err(NOT_THE_ONE.into()),
        Err(_) => Err(NOT_FINISHED.into()),
    }
}

#[cfg(test)]
mod tests;
