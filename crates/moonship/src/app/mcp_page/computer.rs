//! One computer's list of MCP servers, as the page holds it: what that
//! computer told of it, what is on its way there, and what a person began
//! and has not finished. Its answers come from threads, and are taken in as
//! the window wakes for them. A change goes after the one before it, since
//! each says which revision it is of; servers are tried beside, a few at
//! once.
use super::add::Form;
use super::fields::{Field, Fields};
use super::way_out::way_out;
use crate::app::{connection::Connection, multiline::Editor, text_field::TextField};
use crate::chat::js::J;
use crate::mcp_list::signing::Signing;
use crate::mcp_list::told::{Entry, How, Told, Used};
use crate::mcp_list::{self, Answered, asked, own, paste, told};
use desktop::window::Waker;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

type Answer = mpsc::Receiver<Result<String, String>>;

/// How many servers are tried at once: each may be a program that is
/// downloaded first.
const TRIES: usize = 4;
/// What is said of a computer whose answer is none.
const NO_ANSWER: &str = "This computer did not answer.";

/// What is chosen in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// A server of the list, by its name.
    Server(String),
    /// One in an agent's own list: that agent, and its name there.
    Found(String, String),
}

/// What of a server a change is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Name,
    Runs,
    /// Variables or headers, each by its name and what was written for it.
    Values(Vec<(String, String)>),
    /// One of them, by its name: taken away, or given the name that follows.
    Gone(String),
    Renamed(String, String),
}

/// A change on its way.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// The servers of the form.
    Add(String),
    /// One of an agent's own, by that agent and its name.
    Take(String, String),
    /// `what` of a server is `sent`, as `said` says it.
    Set {
        server: String,
        what: What,
        sent: String,
        said: String,
    },
    Use {
        server: String,
        agent: String,
        on: bool,
    },
    /// What a person answered of an agent with a list of its own, for the
    /// servers named in the question.
    Allow {
        agent: String,
        yes: bool,
        servers: Vec<String>,
    },
    Remove(String),
    /// A server of another computer into this list, as `said` says it: over
    /// the one that is there, as a person saw it at a revision, or anew. It is
    /// switched `off` there for the agents it is off for where it comes from.
    Put {
        server: String,
        said: String,
        over: Option<u32>,
        off: Vec<String>,
        /// By the form of the page, which waits for it.
        form: bool,
    },
}

/// Where something refused is said, but for what a field says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum On {
    Agent(String),
    Server,
    Found,
}

/// What the window has to do for an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happened {
    /// Servers are in the list, and agents with lists of their own were not
    /// asked about yet: whether to add them there.
    Ask { servers: Vec<String>, agents: Vec<String> },
    /// The person signs an agent in to a server at `url`, in their browser.
    Browser { server: String, agent: String, url: String },
    /// Something was refused that has no place on the page any more.
    Failed(String),
    /// A server of another computer was put into the list, or why not.
    Put { server: String, form: bool, why: Option<String> },
    /// A server is there still, and why.
    Stays { server: String, why: String },
}

/// The server that is open, whole.
#[derive(Debug)]
pub struct Open {
    pub server: String,
    /// Which revision its fields say; none until its computer told it whole.
    pub revision: Option<u32>,
    /// The last one it was asked for; none where it is to be asked again.
    asked: Option<u32>,
    /// Why it was not told whole.
    pub why: Option<String>,
    pub fields: Fields,
    /// Whether its tools are listed.
    pub tools: bool,
    /// Its last words, to be selected and copied.
    pub said: Editor,
    /// Its agents were asked whether they are signed in.
    signed: bool,
}

/// How a sign-in stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// The agent is asked where to sign in.
    Asking,
    /// The person's browser is waited for.
    Waiting,
    /// It ended, and why.
    Ended(String),
}

/// An agent being signed in to a server, in a profile.
#[derive(Debug)]
pub struct SigningIn {
    pub server: String,
    pub agent: String,
    pub profile: String,
    pub step: Step,
    /// Since when the browser is waited for.
    pub since: Instant,
    /// The browser does not find its way back to the agent by itself: it
    /// comes back to this computer, and nothing here leads to the agent's.
    pub apart: bool,
    /// The address the browser ended on, pasted by the person.
    pub back: TextField,
    pub refused: Option<String>,
    answer: Option<Answer>,
    finishing: Option<Answer>,
}

#[derive(Debug)]
struct Trying {
    server: String,
    since: Instant,
    at: u64,
    answer: Answer,
}

/// A computer as the window knows it.
pub struct Known {
    /// Its name, `local` for this one, and as its tab says it.
    pub name: String,
    pub title: String,
    pub connection: Connection,
    /// Whether it can be asked for its servers: one of before 0.25 ends the
    /// talk at such words. None until its list of Terminals was read.
    pub asked: Option<bool>,
}

pub struct Computer {
    /// Its name, `local` for this one, and as its tab says it.
    pub name: String,
    pub title: String,
    pub connection: Connection,
    asked: Option<bool>,
    /// Whether the page shows it: what is refused is said there, else by
    /// the window.
    pub seen: bool,
    /// What it told last; none until it did.
    pub told: Option<Told>,
    /// Why it tells nothing.
    pub away: Option<String>,
    pub chosen: Option<Pick>,
    pub open: Option<Open>,
    /// Servers open before, with something typed that is kept nowhere.
    pub left: Vec<Open>,
    /// The form, where it is open; and as it was put away.
    pub form: Option<Form>,
    pub draft: Option<Form>,
    refused: Option<(String, On, String)>,
    saved: Option<(String, What, Instant)>,
    /// How many changes were answered: what was asked before the last of
    /// them may tell what was.
    changes: u64,
    list: Option<(u64, Answer)>,
    whole: Option<(String, Answer)>,
    values: Vec<(String, String, Answer)>,
    signed: Vec<(String, u64, Answer)>,
    queue: VecDeque<Job>,
    sent: Option<(Job, Answer)>,
    to_try: VecDeque<(String, Instant)>,
    trying: Vec<Trying>,
    pub signing: Vec<SigningIn>,
    /// Servers that came into the list, till the question for them is asked;
    /// and the agents that some of them are not for, by the server.
    came: Vec<String>,
    not_for: Vec<(String, String)>,
}

/// What stands on the page and is kept nowhere: it goes with the window.
#[derive(Debug, Default, PartialEq)]
pub struct Unkept {
    /// A server is written in a form and not added.
    pub form: bool,
    /// The servers with a change that is typed and not saved.
    pub servers: Vec<String>,
    /// A change is on its way to its computer still.
    pub going: bool,
}

/// In place of a computer's answers, those in a folder, for the window's
/// tests: `list.json` and so on, by the word asked, or `list.orbit.json` for
/// the computer of that name alone. An empty one is an answer on its way: it
/// comes as something is written there; and one that begins with `no: ` is
/// refused so. What was asked is written into `asked` there.
static PRETENDED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn pretend(folder: Option<PathBuf>) {
    *PRETENDED.lock().unwrap_or_else(PoisonError::into_inner) = folder;
}

fn pretended(folder: &Path, computer: &str, words: &[&str]) -> Result<String, String> {
    use std::io::Write as _;
    // What was asked, a line each, for a test to read.
    if let Ok(mut asked) = std::fs::File::options().create(true).append(true).open(folder.join("asked")) {
        let _ = asked.write_all(format!("{computer} {}\n", words.join(" ")).as_bytes());
    }
    if let ["entry" | "value", ..] = words {
        let own = folder.join(format!("mcp-servers.{computer}"));
        return asked::asked_at(&if own.exists() { own } else { folder.join("mcp-servers") }, words);
    }
    let word = words.first().copied().unwrap_or_default();
    let own = folder.join(format!("{word}.{computer}.json"));
    let file = if own.exists() { own } else { folder.join(format!("{word}.json")) };
    let until = Instant::now() + Duration::from_secs(600);
    while Instant::now() < until {
        let text = std::fs::read_to_string(&file).map_err(|_| asked::UNKNOWN.to_owned())?;
        match text.trim() {
            "" => std::thread::sleep(Duration::from_millis(20)),
            text => return text.strip_prefix("no: ").map_or_else(|| Ok(text.to_owned()), |why| Err(why.to_owned())),
        }
    }
    Err(NO_ANSWER.into())
}

/// What `connection`'s computer answers to `words`. Blocks.
pub fn answer_of(connection: &Connection, words: &[&str]) -> Result<String, String> {
    let folder = PRETENDED.lock().unwrap_or_else(PoisonError::into_inner).clone();
    match folder {
        Some(folder) => pretended(&folder, connection.name(), words),
        None if connection.remote() => {
            let all: Vec<String> = std::iter::once("mcp").chain(words.iter().copied()).map(str::to_owned).collect();
            connection.profiles_within(&all, asked::wait(words))
        }
        None => asked::asked(words),
    }
}

/// What `find` finds, on a thread of its own; `waker` wakes the window once it
/// did.
pub fn found_by<T: Send + 'static>(waker: &Waker, find: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let waker = waker.clone();
    // Where no thread starts, the channel is closed: no answer.
    let _ = std::thread::Builder::new().name("mcp-servers".into()).spawn(move || {
        let _ = tx.send(find());
        waker.wake();
    });
    rx
}

/// Asks `connection`'s computer, on a thread of its own; `waker` wakes the
/// window once it answered.
fn ask(connection: &Connection, words: Vec<String>, waker: &Waker) -> Answer {
    let connection = connection.clone();
    found_by(waker, move || answer_of(&connection, &words.iter().map(String::as_str).collect::<Vec<_>>()))
}

/// The answer, once it is there.
pub fn came<T>(answer: &mpsc::Receiver<Result<T, String>>) -> Option<Result<T, String>> {
    match answer.try_recv() {
        Ok(answer) => Some(answer),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err(NO_ANSWER.into())),
    }
}

impl Job {
    /// The server it is of, where it is of one.
    fn server(&self) -> Option<&str> {
        match self {
            Job::Set { server, .. } | Job::Use { server, .. } | Job::Remove(server) | Job::Put { server, .. } => Some(server),
            Job::Add(_) | Job::Take(..) | Job::Allow { .. } => None,
        }
    }

    fn words(&self, revision: u32) -> Vec<String> {
        let words: Vec<&str> = match self {
            Job::Add(said) => vec!["add", said],
            Job::Take(agent, name) => vec!["take", agent, name],
            Job::Set { server, said, .. } => return vec!["set".into(), server.clone(), revision.to_string(), said.clone()],
            Job::Use { server, agent, on } => vec!["use", server, agent, if *on { "on" } else { "off" }],
            Job::Allow { agent, yes, servers } => ["allow", agent, if *yes { "yes" } else { "no" }].into_iter().chain(servers.iter().map(String::as_str)).collect(),
            Job::Remove(server) => vec!["remove", server],
            // Over the one that the person saw, whatever is told since.
            Job::Put { server, said, over: Some(seen), .. } => return vec!["set".into(), server.clone(), seen.to_string(), said.clone()],
            Job::Put { said, .. } => vec!["add", said],
        };
        words.into_iter().map(str::to_owned).collect()
    }
}

impl Computer {
    pub fn new(Known { name, title, connection, asked }: Known) -> Computer {
        Computer { name, title, connection, asked, seen: false, told: None, away: None, chosen: None, open: None, left: Vec::new(), form: None, draft: None, refused: None, saved: None, changes: 0, list: None, whole: None, values: Vec::new(), signed: Vec::new(), queue: VecDeque::new(), sent: None, to_try: VecDeque::new(), trying: Vec::new(), signing: Vec::new(), came: Vec::new(), not_for: Vec::new() }
    }

    /// As a sentence names it: "this Mac", or its name.
    pub fn place(&self) -> String {
        match self.name.as_str() {
            "local" if cfg!(target_os = "macos") => "this Mac".to_owned(),
            "local" => "this computer".to_owned(),
            _ => self.title.clone(),
        }
    }

    /// A sentence of its own as it reads here: what it calls itself there is
    /// that computer's name in this window.
    pub fn sentence(&self, words: &str) -> String {
        if self.name == "local" {
            return words.to_owned();
        }
        ["this Mac", "this computer", "This Mac", "This computer"].iter().fold(words.to_owned(), |words, this| words.replace(this, &self.title))
    }

    /// Why a server did not answer, and what a person can do about it.
    pub fn failure(&self, why: &str) -> String {
        let on = if self.name == "local" { String::new() } else { format!(" on {}", self.title) };
        let way_out = way_out(why, &on).map(|way_out| format!(" {way_out}")).unwrap_or_default();
        self.sentence(why) + &way_out
    }

    pub fn server(&self, name: &str) -> Option<&told::Server> {
        self.told.as_ref()?.server(name)
    }

    /// The server chosen, as it is told.
    pub fn chosen_server(&self) -> Option<&told::Server> {
        match &self.chosen {
            Some(Pick::Server(name)) => self.server(name),
            _ => None,
        }
    }

    pub fn found(&self, agent: &str, name: &str) -> Option<&told::Found> {
        self.told.as_ref()?.found.iter().find(|found| found.name == name && found.of.first().is_some_and(|(id, _)| id == agent))
    }

    /// The servers of the agents' own that can be taken, one of each name:
    /// the list has room for no other.
    pub fn takeable(&self) -> Vec<(String, String)> {
        let mut can: Vec<(String, String)> = Vec::new();
        for found in self.told.iter().flat_map(|told| &told.found).filter(|found| found.cannot.is_empty()) {
            if let Some((agent, _)) = found.of.first().filter(|_| !can.iter().any(|(_, name)| own::same_name(name, &found.name))) {
                can.push((agent.clone(), found.name.clone()));
            }
        }
        can
    }

    // --- Asking

    fn ask(&self, words: &[&str], waker: &Waker) -> Answer {
        ask(&self.connection, words.iter().map(|word| (*word).to_owned()).collect(), waker)
    }

    /// The way to it as it is now, and whether it can be asked: whether that
    /// is news.
    pub fn known(&mut self, now: Known) -> bool {
        self.connection = now.connection;
        let news = now.asked.is_some() && now.asked != self.asked;
        self.asked = now.asked.or(self.asked);
        news
    }

    /// Asks for the list as it is now; one that cannot be asked says so.
    pub fn look(&mut self, waker: &Waker) {
        match self.asked {
            Some(true) if self.list.is_none() => self.list = Some((self.changes, self.ask(&["list"], waker))),
            Some(false) => self.away = Some(self.older()),
            _ => {}
        }
    }

    /// Whether it is still to tell its list for the first time.
    pub fn reading(&self) -> bool {
        self.told.is_none() && self.away.is_none()
    }

    /// Chooses `pick`: its server opens, with what was typed there before.
    pub fn choose(&mut self, pick: Pick, waker: &Waker) {
        self.refused = None;
        let of = match &pick {
            Pick::Server(name) => Some(name.clone()),
            Pick::Found(..) => None,
        };
        self.chosen = Some(pick);
        if self.open.as_ref().map(|open| &open.server) == of.as_ref() {
            return;
        }
        self.put_open_away();
        if let Some(name) = of {
            let left = self.left.iter().position(|open| open.server == name).map(|at| self.left.remove(at));
            self.open = Some(left.unwrap_or_else(|| Open { server: name, revision: None, asked: None, why: None, fields: Fields::default(), tools: false, said: Editor::code(String::new()), signed: false }));
        }
        self.follow(waker);
    }

    /// No value stays readable, nor one that is still to come for its eye.
    pub fn close_eyes(&mut self) {
        self.values.clear();
        self.open.iter_mut().for_each(|open| open.fields.close_eyes(false));
        // The form is still there while it is on its way.
        self.form.iter_mut().for_each(Form::close_eyes);
    }

    /// Whether changes are on their way.
    pub fn sends(&self) -> bool {
        self.sent.is_some()
    }

    /// Adds what a quit would take along of this computer's.
    pub fn unkept(&self, all: &mut Unkept) {
        all.form |= self.form.iter().filter(|_| !self.adding()).chain(&self.draft).any(Form::written);
        all.going |= self.sends();
        let typed = self.open.iter().chain(&self.left).filter(|open| open.fields.any_typed() && self.server(&open.server).is_some());
        all.servers.extend(typed.map(|open| open.server.clone()));
    }

    /// The open server is put away, with what was typed there.
    fn put_open_away(&mut self) {
        // The values asked for are of this one.
        self.values.clear();
        if let Some(mut open) = self.open.take().filter(|open| open.fields.any_typed()) {
            open.fields.close_eyes(false);
            self.left.push(open);
        }
    }

    /// Asks what the open server still wants: itself whole, where it changed
    /// since, and whether its agents are signed in.
    fn follow(&mut self, waker: &Waker) {
        let Some(open) = &self.open else { return };
        let Some(server) = self.server(&open.server) else { return };
        let (name, revision, said) = (server.name.clone(), server.revision, server.said.clone());
        let ask_whole = open.asked != Some(revision) && !server.unread && !self.changing(&name);
        let ask_signed = !open.signed && server.answered == Some(Answered::SignIn);
        if ask_whole {
            self.whole = Some((name.clone(), self.ask(&["entry", &name], waker)));
        }
        if ask_signed {
            self.signed.push((name.clone(), self.changes, self.ask(&["signed", &name], waker)));
        }
        if let Some(open) = &mut self.open {
            if ask_whole {
                open.asked = Some(revision);
            }
            open.signed |= ask_signed;
            if open.said.field.value != said {
                open.said = Editor::code(said);
            }
        }
    }

    /// Whether a change of `server` is on its way.
    pub fn changing(&self, server: &str) -> bool {
        self.jobs().any(|job| matches!(job, Job::Set { .. } | Job::Put { .. }) && job.server() == Some(server))
    }

    /// Whether a server of another computer is on its way into the list.
    pub fn is_given(&self, server: &str) -> bool {
        self.jobs().any(|job| matches!(job, Job::Put { server: put, .. } if put.eq_ignore_ascii_case(server)))
    }

    /// What is on its way and waits, in its order.
    fn jobs(&self) -> impl Iterator<Item = &Job> {
        self.sent.iter().map(|(job, _)| job).chain(&self.queue)
    }

    /// Whether the form is on its way, here or to another computer.
    pub fn adding(&self) -> bool {
        self.jobs().any(|job| matches!(job, Job::Add(_))) || self.form.as_ref().is_some_and(Form::goes)
    }

    /// Whether this one of an agent's own is on its way into the list.
    pub fn taking(&self, agent: &str, name: &str) -> bool {
        self.jobs().any(|job| matches!(job, Job::Take(of, taken) if of == agent && taken == name))
    }

    pub fn removing(&self, server: &str) -> bool {
        self.jobs().any(|job| matches!(job, Job::Remove(name) if name == server))
    }

    /// Whether that change is on its way already.
    pub fn waits_for(&self, job: &Job) -> bool {
        self.jobs().any(|waits| waits == job)
    }

    /// Whether `used` has its switch on, and whether that is on its way: a
    /// switch shows at once what was pressed.
    pub fn switched(&self, server: &str, used: &Used) -> (bool, bool) {
        let pressed = self.jobs().filter_map(|job| match job {
            Job::Use { server: of, agent, on } if of == server && *agent == used.agent => Some(*on),
            Job::Allow { agent, yes: true, servers } if *agent == used.agent && servers.iter().any(|of| of == server) => Some(true),
            _ => None,
        });
        pressed.last().map_or((used.on, false), |on| (on, true))
    }

    /// Whether an agent has a server of that name: the list's, or its own.
    /// One whose own list could not be changed has what stands there; one that
    /// is kept from it has it not, though the list of another of its profiles
    /// may.
    pub fn has(&self, server: &str, used: &Used) -> bool {
        match self.switched(server, used) {
            (on, true) => on || !used.theirs.is_empty(),
            _ => used.has(),
        }
    }

    /// Whether an agent has the list's server in any of its profiles, and so
    /// loses it with the list.
    pub fn loses(&self, server: &str, used: &Used) -> bool {
        used.written || self.switched(server, used).0
    }

    /// Since when `server` is tried.
    pub fn tried_since(&self, server: &str) -> Option<Instant> {
        let queued = self.to_try.iter().find(|(name, _)| name == server).map(|(_, since)| *since);
        self.trying.iter().find(|trying| trying.server == server).map(|trying| trying.since).or(queued)
    }

    /// Whether the agents are being asked who is signed in to `server`.
    pub fn asks_signed(&self, server: &str) -> bool {
        self.signed.iter().any(|(name, ..)| name == server)
    }

    /// Whether anything on the page turns.
    pub fn turns(&self) -> bool {
        !self.trying.is_empty() || !self.to_try.is_empty() || self.jobs().any(|job| matches!(job, Job::Put { .. }))
    }

    /// Why something of the server chosen was refused.
    pub fn refused(&self, server: &str, on: &On) -> Option<&str> {
        self.refused.as_ref().filter(|(of, at, _)| of == server && at == on).map(|(_, _, why)| why.as_str())
    }

    pub fn refuse(&mut self, server: &str, on: On, why: String) {
        self.refused = Some((server.to_owned(), on, why));
    }

    /// The field of the open server that was kept a moment ago.
    pub fn saved(&self) -> Option<Field> {
        let open = self.open.as_ref()?;
        let (_, what, _) = self.saved.as_ref().filter(|(server, _, at)| *server == open.server && at.elapsed() < crate::app::card::SAVED_FOR)?;
        let row = |name: &String| open.fields.rows.iter().position(|row| row.held.as_ref() == Some(name));
        match what {
            What::Name => Some(Field::Name),
            What::Runs => Some(open.fields.runs()),
            What::Values(given) => given.last().and_then(|(name, _)| row(name)).map(Field::Value),
            What::Renamed(_, name) => row(name).map(Field::ValueName),
            What::Gone(_) => None,
        }
    }

    /// When the page has to be drawn again though nothing happened: Saved
    /// goes, and what takes long says so.
    pub fn wake_at(&self) -> Option<Instant> {
        let now = Instant::now();
        let saved = self.saved.iter().map(|(_, _, at)| *at + crate::app::card::SAVED_FOR);
        let slow = self.trying.iter().map(|trying| trying.since + super::SLOW);
        let browser = self.signing.iter().filter(|signing| signing.step == Step::Waiting).map(|signing| signing.since + super::BACK);
        saved.chain(slow).chain(browser).filter(|at| *at > now).min()
    }

    // --- Changing

    pub fn change(&mut self, job: Job, waker: &Waker) {
        self.refused = None;
        self.queue.push_back(job);
        self.send(waker);
    }

    fn send(&mut self, waker: &Waker) {
        if self.sent.is_some() {
            return;
        }
        let Some(job) = self.queue.pop_front() else { return };
        // The revision its fields say, not the last one told: a person
        // changes what they see.
        let told = |name: &str| self.server(name).map(|server| server.revision);
        let seen = |name: &str| self.open.iter().chain(&self.left).find(|open| open.server == name).and_then(|open| open.revision);
        let revision = job.server().map_or(0, |name| seen(name).or_else(|| told(name)).unwrap_or_default());
        let answer = ask(&self.connection, job.words(revision), waker);
        self.sent = Some((job, answer));
    }

    /// Tries `server`, after those that are being tried.
    pub fn try_it(&mut self, server: &str, waker: &Waker) {
        self.refused = None;
        self.is_to_be_tried(server);
        self.start_tries(waker);
    }

    fn is_to_be_tried(&mut self, server: &str) {
        if !self.to_try.iter().any(|(name, _)| name == server) {
            self.to_try.push_back((server.to_owned(), Instant::now()));
        }
    }

    /// Starts those that are to be tried, a few at a time: one that is being
    /// changed once its last change is kept, else it is started for nothing.
    pub fn start_tries(&mut self, waker: &Waker) {
        while self.trying.len() < TRIES
            && let Some(at) = self.to_try.iter().position(|(name, _)| !self.trying.iter().any(|trying| trying.server == *name) && !self.changing(name))
        {
            let Some((server, since)) = self.to_try.remove(at) else { return };
            let answer = self.ask(&["try", &server], waker);
            self.trying.push(Trying { server, since, at: self.changes, answer });
        }
    }

    /// Asks for the value of `name` of the open server, for its eye.
    pub fn ask_value(&mut self, name: &str, waker: &Waker) {
        let Some(server) = self.open.as_ref().map(|open| open.server.clone()) else { return };
        if !self.values.iter().any(|(of, asked, _)| *of == server && asked == name) {
            let answer = self.ask(&["value", &server, name], waker);
            self.values.push((server, name.to_owned(), answer));
        }
    }

    // --- Signing in

    pub fn sign_in(&mut self, server: &str, agent: &str, profile: &str, waker: &Waker) {
        self.signing.retain(|signing| !(signing.server == server && signing.agent == agent));
        let answer = Some(self.ask(&["signin", server, agent, profile], waker));
        self.signing.push(SigningIn { server: server.to_owned(), agent: agent.to_owned(), profile: profile.to_owned(), step: Step::Asking, since: Instant::now(), apart: false, back: TextField::default(), refused: None, answer, finishing: None });
    }

    pub fn signing_in(&self, server: &str, agent: &str) -> Option<&SigningIn> {
        self.signing.iter().find(|signing| signing.server == server && signing.agent == agent)
    }

    pub fn signing_in_mut(&mut self, server: &str, agent: &str) -> Option<&mut SigningIn> {
        self.signing.iter_mut().find(|signing| signing.server == server && signing.agent == agent)
    }

    /// The address the browser ended on, pasted, is given to the agent.
    pub fn finish(&mut self, server: &str, agent: &str, waker: &Waker) {
        let connection = self.connection.clone();
        let Some(signing) = self.signing_in_mut(server, agent).filter(|signing| signing.finishing.is_none()) else { return };
        let address = signing.back.value.trim().to_owned();
        if address.is_empty() {
            signing.refused = Some("Paste the whole address the browser ended on.".into());
            return;
        }
        signing.refused = None;
        let words = ["finish", server, agent, &signing.profile, &address].map(str::to_owned).to_vec();
        signing.finishing = Some(ask(&connection, words, waker));
    }

    /// The sign-in is given up. Its computer is told, which has nothing to
    /// answer that a person waits for.
    pub fn cancel(&mut self, server: &str, agent: &str, waker: &Waker) {
        if let Some(at) = self.signing.iter().position(|signing| signing.server == server && signing.agent == agent) {
            let signing = self.signing.remove(at);
            drop(self.ask(&["finish", server, agent, &signing.profile], waker));
        }
    }

    // --- Answers

    /// Takes in what was answered: whether anything was, and what the window
    /// has to do for it. Those that are to be tried now are started after it.
    pub fn poll(&mut self, waker: &Waker) -> (bool, Vec<Happened>) {
        let mut happened = Vec::new();
        let mut any = false;
        if let Some((at, answer)) = &self.list
            && let Some(answer) = came(answer)
        {
            let old = *at != self.changes;
            self.list = None;
            any = true;
            match answer.map(|text| Told::parse(&text)) {
                _ if old => self.look(waker),
                Ok(Some(told)) => self.told(told, waker),
                Ok(None) => self.away = Some(self.older()),
                Err(why) if why == crate::profiles::UNKNOWN || self.name != "local" && why == asked::UNKNOWN => self.away = Some(self.older()),
                Err(why) => self.away = Some(why),
            }
        }
        if let Some((_, answer)) = &self.sent
            && let Some(answer) = came(answer)
            && let Some((job, _)) = self.sent.take()
        {
            any = true;
            self.changes += 1;
            self.answered(&job, answer, waker, &mut happened);
            self.send(waker);
            self.ask_for_those_that_came(&mut happened);
            self.follow(waker);
        }
        if let Some((name, answer)) = &self.whole
            && let Some(answer) = came(answer)
        {
            let name = name.clone();
            self.whole = None;
            any = true;
            let entry = answer.and_then(|text| Entry::parse(&text).ok_or_else(|| NO_ANSWER.to_owned())).map_err(|why| self.sentence(&why));
            // While a change of it is on its way it is asked again after.
            let changing = self.changing(&name);
            if let Some(open) = self.open.as_mut().filter(|open| open.server == name && !changing) {
                match entry {
                    Ok(entry) => {
                        let elsewhere = open.revision.replace(entry.revision).is_some_and(|seen| seen != entry.revision);
                        open.fields.fill(&entry, elsewhere);
                        open.why = None;
                    }
                    // Asked again with the next list.
                    Err(why) => (open.asked, open.why) = (None, Some(why)),
                }
            }
        }
        for at in (0..self.values.len()).rev() {
            let Some(answer) = came(&self.values[at].2) else { continue };
            let (server, name, _) = self.values.remove(at);
            any = true;
            let value = answer.ok().and_then(|text| J::parse(&text)?.str("value").map(str::to_owned));
            if let Some(open) = self.open.as_mut().filter(|open| open.server == server)
                && let Some(row) = open.fields.rows.iter_mut().find(|row| row.held.as_ref() == Some(&name))
                && value.is_some()
            {
                (row.known, row.open) = (value, true);
                row.refill();
            }
        }
        for at in (0..self.trying.len()).rev() {
            let Some(answer) = came(&self.trying[at].answer) else { continue };
            let tried = self.trying.remove(at);
            any = true;
            self.take_list(answer, tried.at, Some(&tried.server), waker);
        }
        for at in (0..self.signed.len()).rev() {
            let Some(answer) = came(&self.signed[at].2) else { continue };
            let (_, asked, _) = self.signed.remove(at);
            any = true;
            self.take_list(answer, asked, None, waker);
        }
        any |= self.poll_signing(waker, &mut happened);
        (any, happened)
    }

    /// Whether its Moonship has no such list yet.
    pub fn is_older(&self) -> bool {
        self.away.as_ref() == Some(&self.older())
    }

    /// What is said of a computer whose Moonship has no such list yet.
    pub fn older(&self) -> String {
        format!("Update Moonship on {} to set up its MCP servers here.", self.title)
    }

    /// A list that came with an answer to something else, asked at `at`: one
    /// asked before a change is not trusted, and is asked for anew.
    fn take_list(&mut self, answer: Result<String, String>, at: u64, of: Option<&str>, waker: &Waker) {
        match answer.map(|text| Told::parse(&text)) {
            Ok(Some(told)) if at == self.changes && self.sent.is_none() => self.told(told, waker),
            Ok(_) => self.look(waker),
            Err(why) => {
                if let Some(server) = of {
                    self.refuse(server, On::Server, why);
                }
            }
        }
    }

    /// The list as it is now.
    fn told(&mut self, mut told: Told, waker: &Waker) {
        let by_name = |one: &str, other: &str| one.to_lowercase().cmp(&other.to_lowercase());
        told.servers.sort_by(|one, other| by_name(&one.name, &other.name));
        told.found.sort_by(|one, other| by_name(&one.name, &other.name));
        // Of two that one agent has under a name, in two files of its own,
        // the first is the one that can be taken.
        let whose = |found: &told::Found| found.of.first().map(|(id, _)| id.clone());
        told.found.dedup_by(|second, first| second.name == first.name && whose(second) == whose(first));
        // Where the one chosen stood: the next one takes its place.
        let stood = self.chosen_server().map(|server| &server.name).and_then(|name| self.told.as_ref()?.servers.iter().position(|server| server.name == *name));
        self.told = Some(told);
        self.away = None;
        // With one that came its like in another agent's list is found no
        // more, by its name or its address: it is not taken as well.
        let found = |agent: &str, name: &str| self.found(agent, name).is_some();
        let gone: Vec<Job> = self.queue.iter().filter(|job| matches!(job, Job::Take(agent, name) if !found(agent, name))).cloned().collect();
        self.queue.retain(|job| !gone.contains(job));
        let there = match &self.chosen {
            Some(Pick::Server(name)) => self.server(name).is_some(),
            Some(Pick::Found(agent, name)) => self.found(agent, name).is_some(),
            None => false,
        };
        if !there {
            self.chosen = None;
            let next = self.told.as_ref().and_then(|told| told.servers.get(stood.unwrap_or_default()).or(told.servers.last()));
            match next.map(|server| server.name.clone()) {
                Some(name) => self.choose(Pick::Server(name), waker),
                None => self.put_open_away(),
            }
        }
        self.follow(waker);
    }

    fn answered(&mut self, job: &Job, answer: Result<String, String>, waker: &Waker, happened: &mut Vec<Happened>) {
        let told = match answer.map(|text| Told::parse(&text)) {
            Ok(Some(told)) => told,
            Ok(None) => return self.refused_of(job, NO_ANSWER.into(), waker, happened),
            Err(why) => return self.refused_of(job, why, waker, happened),
        };
        let added = told.added.clone();
        let named = match job {
            Job::Set { server, what, sent, .. } => {
                self.kept(server, what, sent);
                Some(if *what == What::Name { sent.clone() } else { server.clone() })
            }
            _ => None,
        };
        match job {
            Job::Add(_) => {
                if self.form.as_mut().is_none_or(|form| form.answered(&self.name, None)) {
                    self.form = None;
                }
            }
            Job::Remove(name) => {
                self.left.retain(|open| open.server != *name);
                self.open = self.open.take().filter(|open| open.server != *name);
            }
            _ => {}
        }
        // The first of those that came is the one shown.
        if let (Job::Add(_) | Job::Take(..), Some(first)) = (job, added.iter().min_by_key(|name| name.to_lowercase()))
            && !matches!((&self.chosen, job), (Some(Pick::Server(name)), Job::Take(..)) if self.came.contains(name))
        {
            self.chosen = Some(Pick::Server(first.clone()));
        }
        self.told(told, waker);
        // Its fields have this change, so they say the revision it made, and
        // what waits of that server goes on from there. A revision further on
        // is somebody else's change, which they do not say.
        if let Some(server) = named.as_deref().and_then(|name| self.server(name)).map(|server| (server.name.clone(), server.revision)) {
            for open in self.open.iter_mut().chain(&mut self.left).filter(|open| open.server == server.0) {
                open.revision = open.revision.map(|seen| if server.1 == seen.wrapping_add(1) { server.1 } else { seen });
            }
        }
        if let Some(Pick::Server(name)) = self.chosen.clone() {
            self.choose(Pick::Server(name), waker);
        }
        let mut put = None;
        if let Job::Put { server, off, form, .. } = job {
            happened.push(Happened::Put { server: server.clone(), form: *form, why: None });
            put = Some(server.clone());
            let there = |agent: &&String| self.told.as_ref().is_some_and(|told| told.agent(agent).is_some());
            let off: Vec<String> = off.iter().filter(there).cloned().collect();
            for agent in off.into_iter().rev() {
                self.not_for.push((server.clone(), agent.clone()));
                self.queue.push_front(Job::Use { server: server.clone(), agent, on: false });
            }
        }
        for name in added.iter().chain(&named).chain(&put) {
            if self.server(name).is_some_and(|server| server.answered.is_none()) {
                self.is_to_be_tried(name);
            }
        }
        self.came.extend(added);
    }

    /// A change of the open server is kept: its fields say so.
    fn kept(&mut self, server: &str, what: &What, sent: &str) {
        self.saved = Some((server.to_owned(), what.clone(), Instant::now()));
        if *what == What::Name {
            self.renamed(server, sent);
        }
        let open = self.open.iter_mut().chain(&mut self.left).find(|open| open.server == if *what == What::Name { sent } else { server });
        let Some(open) = open else { return };
        let fields = &mut open.fields;
        match what {
            What::Name => fields.name.kept(sent),
            What::Runs => {
                let field = fields.runs();
                fields.clear(field);
                if let Some(typed) = fields.typed_mut(field) {
                    typed.kept(sent);
                }
                // What it had as the other kind is gone there.
                if fields.address { fields.command.fill("") } else { fields.url.fill("") }
            }
            What::Values(given) => {
                for (name, sent) in given {
                    let hidden = fields.hides(name, sent);
                    let Some(at) = fields.row_of(name) else { continue };
                    fields.clear(Field::Value(at));
                    fields.clear(Field::ValueName(at));
                    let row = &mut fields.rows[at];
                    row.held = Some(name.clone());
                    row.name.kept(name);
                    row.value.kept(sent);
                    row.known = Some(sent.clone());
                    row.hidden = hidden;
                    row.open &= hidden;
                    row.refill();
                }
            }
            What::Gone(name) => fields.rows.retain(|row| row.held.as_ref() != Some(name)),
            What::Renamed(old, name) => {
                if let Some(at) = fields.rows.iter().position(|row| row.held.as_ref() == Some(old)) {
                    fields.clear(Field::ValueName(at));
                    let row = &mut fields.rows[at];
                    row.held = Some(name.clone());
                    row.name.kept(sent);
                }
            }
        }
        // Its revision is another now, and its values may be hidden.
        open.asked = None;
    }

    /// The server `old` is called `new` from now on, also in what waits.
    fn renamed(&mut self, old: &str, new: &str) {
        let name = |of: &mut String| {
            if of == old {
                new.clone_into(of);
            }
        };
        for job in &mut self.queue {
            match job {
                Job::Set { server, .. } | Job::Use { server, .. } | Job::Remove(server) => name(server),
                Job::Allow { servers, .. } => servers.iter_mut().for_each(name),
                Job::Add(_) | Job::Take(..) | Job::Put { .. } => {}
            }
        }
        self.open.iter_mut().chain(&mut self.left).for_each(|open| name(&mut open.server));
        self.to_try.iter_mut().for_each(|(server, _)| name(server));
        self.came.iter_mut().for_each(name);
        if let Some(Pick::Server(server)) = &mut self.chosen {
            name(server);
        }
        if let Some((server, ..)) = &mut self.saved {
            name(server);
        }
    }

    /// A change was refused: said where it was pressed or typed, and what is
    /// typed stays there.
    fn refused_of(&mut self, job: &Job, why: String, waker: &Waker, happened: &mut Vec<Happened>) {
        let why = self.sentence(&why);
        let mut said = false;
        match job {
            Job::Add(_) => {
                if let Some(form) = &mut self.form {
                    form.answered(&self.name, Some(why.clone()));
                    said = true;
                }
            }
            Job::Put { server, form, .. } => {
                happened.push(Happened::Put { server: server.clone(), form: *form, why: Some(why.clone()) });
                return self.look(waker);
            }
            Job::Take(agent, name) => {
                said = self.chosen == Some(Pick::Found(agent.clone(), name.clone()));
                self.refuse(name, On::Found, why.clone());
            }
            Job::Set { server, what, .. } => {
                if let Some(open) = self.open.iter_mut().chain(&mut self.left).find(|open| open.server == *server) {
                    let fields = &mut open.fields;
                    let field = match what {
                        What::Name => Some(Field::Name),
                        What::Runs => Some(fields.runs()),
                        // At the one it is about, where it names one.
                        What::Values(given) => given.iter().find(|(name, _)| why.contains(name.as_str())).or(given.first()).and_then(|(name, _)| fields.row_of(name)).map(Field::Value),
                        What::Gone(name) => fields.row_of(name).map(Field::Value),
                        What::Renamed(name, _) => fields.row_of(name).map(Field::ValueName),
                    };
                    if let Some(field) = field {
                        fields.refuse(field, why.clone());
                        said = self.chosen == Some(Pick::Server(server.clone()));
                    }
                    // It may have changed elsewhere: shown as it is now.
                    open.asked = None;
                }
            }
            Job::Use { server, agent, .. } => {
                said = self.chosen == Some(Pick::Server(server.clone()));
                self.refuse(server, On::Agent(agent.clone()), why.clone());
            }
            Job::Allow { agent, servers, .. } => {
                if let Some(Pick::Server(name)) = self.chosen.clone().filter(|pick| matches!(pick, Pick::Server(name) if servers.contains(name))) {
                    said = true;
                    self.refuse(&name, On::Agent(agent.clone()), why.clone());
                }
            }
            // One that is not looked at is said beside its computer's name.
            Job::Remove(server) if !self.seen => {
                happened.push(Happened::Stays { server: server.clone(), why });
                return self.look(waker);
            }
            Job::Remove(server) => {
                said = self.chosen == Some(Pick::Server(server.clone()));
                self.refuse(server, On::Server, why.clone());
            }
        }
        if !said || !self.seen {
            happened.push(Happened::Failed(why));
        }
        self.look(waker);
    }

    /// Once all that was added is in the list: whether agents with lists of
    /// their own are to have it there, asked of those nobody was asked about.
    fn ask_for_those_that_came(&mut self, happened: &mut Vec<Happened>) {
        if self.came.is_empty() || self.jobs().any(|job| matches!(job, Job::Add(_) | Job::Take(..) | Job::Put { .. })) {
            return;
        }
        let (servers, not_for) = (std::mem::take(&mut self.came), std::mem::take(&mut self.not_for));
        let Some(told) = &self.told else { return };
        let servers: Vec<String> = servers.into_iter().filter(|name| told.server(name).is_some()).collect();
        let is_for = |agent: &str, server: &str| !not_for.iter().any(|(of, not)| of == server && not == agent);
        let wants = |agent: &told::Agent| servers.iter().filter_map(|name| told.server(name)).any(|server| is_for(&agent.id, &server.name) && server.used.iter().any(|used| used.agent == agent.id && used.switch()));
        // Those that the same servers are for are asked about at once.
        let mut asks: Vec<(Vec<String>, Vec<String>)> = Vec::new();
        for agent in told.agents.iter().filter(|agent| agent.how == How::Own && agent.own.is_none() && agent.why.is_empty() && wants(agent)) {
            let its: Vec<String> = servers.iter().filter(|server| is_for(&agent.id, server)).cloned().collect();
            match asks.iter_mut().find(|(servers, _)| *servers == its) {
                Some((_, agents)) => agents.push(agent.id.clone()),
                None => asks.push((its, vec![agent.id.clone()])),
            }
        }
        happened.extend(asks.into_iter().map(|(servers, agents)| Happened::Ask { servers, agents }));
    }

    fn poll_signing(&mut self, waker: &Waker, happened: &mut Vec<Happened>) -> bool {
        let connection = self.connection.clone();
        let (mut any, mut ended) = (false, false);
        self.signing.retain_mut(|signing| {
            let finished = signing.finishing.as_ref().and_then(came);
            let answered = signing.answer.as_ref().and_then(came);
            any |= finished.is_some() || answered.is_some();
            if finished.is_some() {
                signing.finishing = None;
            }
            if answered.is_some() {
                signing.answer = None;
            }
            // An address that cannot be the one is said under its field, and
            // the browser is waited for still.
            if let Some(Err(why)) = &finished {
                signing.refused = Some(why.clone());
            }
            for (answer, first) in [(finished.filter(Result::is_ok), false), (answered, true)] {
                let Some(answer) = answer else { continue };
                match answer.and_then(|text| Signing::parse(&text).ok_or_else(|| NO_ANSWER.to_owned())) {
                    Ok(Signing::Signed) => {
                        ended = true;
                        return false;
                    }
                    Ok(Signing::Waiting { url, .. }) => {
                        if signing.step == Step::Asking {
                            (signing.step, signing.since) = (Step::Waiting, Instant::now());
                            happened.push(Happened::Browser { server: signing.server.clone(), agent: signing.agent.clone(), url });
                        }
                        // Asked again at once: it answers as the sign-in ends,
                        // or after a while.
                        if first {
                            let words = ["signed", &signing.server, &signing.agent, &signing.profile].map(str::to_owned).to_vec();
                            signing.answer = Some(ask(&connection, words, waker));
                        }
                    }
                    Ok(Signing::Unsigned(why)) => {
                        ended = true;
                        if why.is_empty() {
                            return false;
                        }
                        signing.step = Step::Ended(why);
                    }
                    Err(why) => signing.step = Step::Ended(why),
                }
            }
            true
        });
        if ended {
            self.look(waker);
        }
        any
    }
}

/// A server as `add` says it, or several.
pub fn added(servers: &[mcp_list::Server]) -> String {
    J::Arr(servers.iter().map(mcp_list::Server::said).collect()).text()
}

/// What `set` is told of a command written in its field.
pub fn command_said(line: &str) -> Result<String, String> {
    let words = super::fields::command(line)?;
    Ok(J::obj().with("command", J::Arr(words.iter().map(J::from).collect())).text())
}

/// The same of an address.
pub fn address_said(address: &str) -> Result<String, String> {
    if paste::ends_in_sse(address) {
        return Err(paste::OLD_ADDRESS.into());
    }
    Ok(J::obj().with("url", address).text())
}

/// The same of variables or headers, and of one that is taken away.
pub fn values_said(address: bool, given: &[(String, String)]) -> String {
    let values = given.iter().map(|(name, value)| (name.clone(), J::from(value.trim()))).collect();
    J::obj().with(if address { "headers" } else { "variables" }, J::Obj(values)).text()
}

pub fn gone_said(address: bool, name: &str) -> String {
    J::obj().with(if address { "headers" } else { "variables" }, J::Obj(vec![(name.to_owned(), J::Null)])).text()
}

/// The same of a variable or a header that is called `new`.
pub fn renamed_said(old: &str, new: &str) -> String {
    J::obj().with("rename", J::Obj(vec![(old.to_owned(), J::from(new))])).text()
}

/// What goes on in a test of the page, which asks no computer.
#[cfg(test)]
#[derive(Clone, Debug)]
pub enum Trial {
    Trying(Duration),
    Asking(&'static str),
    Waiting(&'static str, Duration),
    Ended(&'static str, &'static str),
    Refused(&'static str, &'static str),
    Sent(Job),
    Saved(What),
}

#[cfg(test)]
impl Computer {
    /// A computer that told `told`.
    pub fn trial(name: &str, title: &str, mut told: Told) -> Computer {
        told.servers.sort_by_key(|server| server.name.to_lowercase());
        let mut computer = Computer::new(Known { name: name.into(), title: title.into(), connection: Connection::new(None, true), asked: Some(true) });
        computer.chosen = told.servers.first().map(|server| Pick::Server(server.name.clone()));
        computer.told = Some(told);
        computer
    }

    /// The eye of `name` was pressed: its value comes by what this gives.
    pub fn asks_for(&mut self, name: &str) -> mpsc::Sender<Result<String, String>> {
        let (tx, rx) = mpsc::channel();
        let server = self.open.as_ref().map(|open| open.server.clone()).unwrap_or_default();
        self.values.push((server, name.to_owned(), rx));
        tx
    }

    /// Opens a server as `mcp-servers` beside the fixture has it.
    pub fn open_as(&mut self, name: Option<&str>) {
        let list = mcp_list::List::parse(include_str!("../../../tests/data/mcp/mcp-servers")).expect("the fixture's file");
        let said = name.and_then(|name| self.server(name)).map(|server| server.said.clone()).unwrap_or_default();
        self.open = name.and_then(|name| list.of(name)).map(|server| {
            let entry = Entry::of(server);
            Open { server: server.name.clone(), revision: Some(entry.revision), asked: Some(entry.revision), why: None, fields: Fields::told(&entry), tools: true, said: Editor::code(said), signed: true }
        });
    }

    pub fn goes_on(&mut self, server: &str, trial: &Trial) {
        let ago = |by: Duration| Instant::now().checked_sub(by).unwrap_or_else(Instant::now);
        let nothing = || mpsc::channel().1;
        let signing = |agent: &str, step: Step, since: Instant| SigningIn { server: server.to_owned(), agent: agent.to_owned(), profile: agent.to_owned(), step, since, apart: false, back: TextField::default(), refused: None, answer: None, finishing: None };
        match trial {
            Trial::Trying(by) => self.trying.push(Trying { server: server.to_owned(), since: ago(*by), at: 0, answer: nothing() }),
            Trial::Asking(agent) => self.signing.push(signing(agent, Step::Asking, Instant::now())),
            Trial::Waiting(agent, by) => self.signing.push(signing(agent, Step::Waiting, ago(*by))),
            Trial::Ended(agent, why) => self.signing.push(signing(agent, Step::Ended((*why).into()), Instant::now())),
            Trial::Refused(agent, why) => self.refuse(server, On::Agent((*agent).into()), (*why).into()),
            Trial::Sent(job) => self.sent = Some((job.clone(), nothing())),
            Trial::Saved(what) => self.saved = Some((server.to_owned(), what.clone(), Instant::now())),
        }
    }
}
