//! Workspaces on their way: each was asked for on the card, and is made by a
//! worker while the user goes on. The list shows it from the first moment,
//! under the name it will have.
use super::{
    attached::File,
    connection::Connection,
    new_work::begin::{self, What},
    new_workspace::{self, Order, Place, named},
    projects::{self, Projects, Workspace},
    sidebar::Bar,
    talk::keyed,
};
use crate::sys::Waits as _;
use crate::{
    chat::js::J,
    projects::{NAME_USED, first_line},
    review::workspaces::Issue,
    wire::{self, Reply, Request},
};
use desktop::window::View;
use std::{
    collections::HashSet,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

/// What the computer answered: the first Terminal, and what it wants the
/// user to know.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub terminal: u32,
    pub warning: Option<String>,
    /// Its chat never got the first message: the words and the files go into
    /// its field.
    pub unsent: bool,
    /// The project it was to begin with is there, in this folder, and nobody
    /// started in it: there is no Terminal then, and `warning` says why.
    pub stands: Option<String>,
}

enum State {
    Underway(mpsc::Receiver<Result<Made, String>>),
    /// Until the list has it.
    Made(u32),
    Failed(String),
}

pub struct Start {
    pub id: u64,
    pub connection: Connection,
    pub order: Order,
    state: State,
    /// Files of this computer are still on their way to it.
    files: Arc<AtomicBool>,
    /// What the list had of this project before.
    before: HashSet<String>,
    /// How far it is, where its computer tells that.
    pub watch: Option<Watch>,
}

/// How far a workspace is, as its computer tells by the key it is made with.
pub struct Watch {
    key: String,
    asked: Option<mpsc::Receiver<Option<Far>>>,
    next: Instant,
    pub far: Option<Far>,
    /// It was cancelled, and what comes instead of it.
    pub then: Option<Then>,
    stopping: Option<mpsc::Receiver<bool>>,
}

/// What comes instead of a workspace that is cancelled while it is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    /// The page with what was written for it.
    Page,
    /// The same work in the project's own folder.
    Folder,
}

/// The step that is under way, how many files are there of how many, and the
/// last lines that were printed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Far {
    pub step: usize,
    pub files: Option<(u64, u64)>,
    pub says: Vec<String>,
}

/// The steps by the words the computer has for them, and as they are called.
pub const STEPS: [(&str, &str); 4] = [("commit", "Finding the commit"), ("files", "Making the files"), ("copies", "Copying what Git leaves out"), ("agent", "Starting the agent")];

/// So long it is not asked how far one is: most are there by then. And so
/// long after an answer the next question comes.
const FIRST_LOOK: Duration = Duration::from_millis(600);
const LOOKS: Duration = Duration::from_millis(500);

impl Far {
    fn read(body: &str) -> Option<Self> {
        let told = J::parse(body).filter(|told| told.str("state") == Some("making"))?;
        let step = STEPS.iter().position(|(word, _)| told.str("step") == Some(word))?;
        let files = told.num("done").zip(told.num("of")).filter(|(done, of)| *of > 0. && done <= of).map(|(done, of)| (done as u64, of as u64));
        Some(Self { step, files, says: told.arr("says").iter().filter_map(J::as_str).map(str::to_owned).collect() })
    }

    /// How many of its files are there, of a hundred, while they are written.
    pub fn percent(&self) -> Option<u64> {
        self.files.filter(|_| self.step == 1).map(|(done, of)| done * 100 / of)
    }

    /// The step in the line of its row.
    fn line(&self) -> String {
        let step = STEPS[self.step].1;
        self.percent().map_or_else(|| format!("{step}…"), |percent| format!("{step}, {percent}%"))
    }
}

impl Watch {
    fn new(view: View) -> Self {
        view.waker().wake_after(FIRST_LOOK + Duration::from_millis(1));
        Self { key: begin::key(), asked: None, next: Instant::now() + FIRST_LOOK, far: None, then: None, stopping: None }
    }

    /// Takes what its computer answered, and asks it again after a while.
    /// Whether it says something new.
    fn tend(&mut self, view: View, connection: &Connection) -> bool {
        let mut new = false;
        if let Some(stopping) = &self.stopping
            && let Err(mpsc::TryRecvError::Disconnected) | Ok(_) = stopping.try_recv().inspect(|went| {
                // The computer was not reached: it is made on.
                if !went {
                    (self.then, new) = (None, true);
                }
            })
        {
            self.stopping = None;
        }
        if let Some(asked) = &self.asked {
            match asked.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return new,
                Ok(far) if far.is_some() && far != self.far => (self.far, new) = (far, true),
                _ => {}
            }
            (self.asked, self.next) = (None, Instant::now() + LOOKS);
            view.waker().wake_after(LOOKS + Duration::from_millis(1));
        }
        if Instant::now() < self.next {
            return new;
        }
        let (tx, rx) = mpsc::channel();
        let (way, key, waker) = (connection.clone(), self.key.clone(), view.waker());
        let asking = std::thread::Builder::new().name("making".into()).spawn(move || {
            let far = projects::request(&way, &["making", &key]).ok().and_then(|body| Far::read(&body));
            if tx.send(far).is_ok() {
                waker.wake();
            }
        });
        if asking.is_ok() {
            self.asked = Some(rx);
        }
        new
    }

    /// Cancels it. One that is ready already comes as ever; else what it is
    /// made with answers that it was not made.
    fn stop(&mut self, view: View, connection: &Connection, then: Then) {
        if self.then.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (way, key, waker) = (connection.clone(), self.key.clone(), view.waker());
        let asking = std::thread::Builder::new().name("making".into()).spawn(move || {
            let went = match projects::request(&way, &["making", &key, "stop"]) {
                Err(why) => why == crate::projects::progress::READY,
                Ok(_) => true,
            };
            if tx.send(went).is_ok() {
                waker.wake();
            }
        });
        if asking.is_ok() {
            (self.then, self.stopping) = (Some(then), Some(rx));
        }
    }
}

/// How the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: u64,
    /// The folder of its project: empty where it is in none.
    pub root: String,
    pub project: String,
    pub name: String,
    /// The folder it goes into, where that is there already, and who is
    /// started: both empty where there is none.
    pub folder: String,
    pub agent: String,
    /// The profile that is started in, as "claude@work": its row has the mark
    /// of that from the first moment on.
    pub profile: String,
    /// Which step of it is under way, where its computer says so.
    pub far: Option<String>,
    /// Why it was not made.
    pub failed: Option<String>,
}

/// An agent that was started with something to do and does not say yet that
/// it is at work: its Terminal, the folder it is in and its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landed {
    pub terminal: u32,
    pub folder: String,
    pub agent: String,
}

/// The number of the next one: no other has it in any window.
pub fn number() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

/// What became of one since the last look.
pub enum News {
    Made(u64, Made),
    Failed(u64),
}

impl Start {
    pub fn new(view: View, id: u64, connection: Connection, projects: &Projects, order: Order) -> Self {
        let (tx, rx) = mpsc::channel();
        let used: Vec<_> = projects.saved().filter(|ws| ws.root == order.source.root).collect();
        let names: HashSet<String> = used.iter().map(|ws| ws.name.to_lowercase()).collect();
        let before = used.iter().map(|ws| ws.id.clone()).collect();
        let (route, job, waker) = (connection.clone(), order.clone(), view.waker());
        let (latest, named) = (projects.tasks, projects.named_workspaces);
        let files = Arc::new(AtomicBool::new(false));
        let brings = files.clone();
        let watch = (projects.making && order.place.branches() && order.begins.is_none()).then(|| Watch::new(view));
        let key = watch.as_ref().map(|watch| watch.key.clone());
        let working = std::thread::Builder::new().name("new-workspace".into()).spawn(move || {
            let made = make(&route, &job, key.as_deref(), (latest, named), &names);
            let goes = made.is_ok().then(|| awaited(&route, &job)).filter(|files| !files.is_empty());
            brings.store(goes.is_some(), Ordering::Relaxed);
            if tx.send(made).is_ok() {
                waker.wake();
            }
            if let (Some(files), Some(begins)) = (goes, &job.begins) {
                bring(&route, &begins.key, &files);
                brings.store(false, Ordering::Relaxed);
                waker.wake();
            }
        });
        Self {
            id,
            connection,
            order,
            files,
            state: match working {
                Ok(_) => State::Underway(rx),
                Err(_) => State::Failed("This computer has no room for another task right now.".into()),
            },
            before,
            watch,
        }
    }

    /// Hears how far it is while it is made. Whether that is new.
    pub fn tend(&mut self, view: View) -> bool {
        let goes = matches!(self.state, State::Underway(_));
        goes && self.watch.as_mut().is_some_and(|watch| watch.tend(view, &self.connection))
    }

    /// Cancels it while it is made, for what comes `then`.
    pub fn stop(&mut self, view: View, then: Then) {
        if let (State::Underway(_), Some(watch)) = (&self.state, &mut self.watch) {
            watch.stop(view, &self.connection, then);
        }
    }

    /// What was to come instead of it, where it was cancelled.
    pub fn then(&self) -> Option<Then> {
        self.watch.as_ref()?.then
    }

    /// Whether it came to nothing as it was cancelled, with nothing left of
    /// it that the person has to know of.
    pub fn cancelled(&self) -> bool {
        self.then().is_some() && self.failed().is_some_and(|why| why == crate::projects::progress::NOTHING)
    }

    pub fn poll(&mut self) -> Option<News> {
        let State::Underway(answer) = &self.state else { return None };
        let answer = match answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return None,
            // It may have been made all the same.
            Err(mpsc::TryRecvError::Disconnected) => Err(Issue::Check.message().to_owned()),
            Ok(answer) => answer,
        };
        Some(match answer {
            // What is written goes on in what was made for it.
            Ok(Made { stands: Some(folder), warning, .. }) => {
                if let Some(begins) = &mut self.order.begins {
                    begins.stands(&folder);
                }
                self.state = State::Failed(warning.unwrap_or_default());
                News::Failed(self.id)
            }
            Ok(made) => {
                self.state = State::Made(made.terminal);
                News::Made(self.id, made)
            }
            Err(reason) => {
                self.state = State::Failed(reason);
                News::Failed(self.id)
            }
        })
    }

    pub fn underway(&self) -> bool {
        matches!(self.state, State::Underway(_)) || self.files.load(Ordering::Relaxed)
    }

    /// Whether nothing is there of it: what it was made of is all there is.
    pub fn unmade(&self) -> bool {
        !matches!(self.state, State::Made(_))
    }

    pub fn failed(&self) -> Option<&str> {
        match &self.state {
            State::Failed(reason) => Some(reason),
            _ => None,
        }
    }

    /// What it is called before the computer says so: the same rule names
    /// it there. One of several that have one task says which it is.
    pub fn name(&self) -> String {
        match &self.order.among {
            Some(among) => named(&self.base(), 1, &among.who),
            None => self.base(),
        }
    }

    fn base(&self) -> String {
        if !self.order.name.trim().is_empty() {
            return self.order.name.trim().to_owned();
        }
        if !self.order.words.trim().is_empty() {
            return first_line(&told_words(&self.order));
        }
        match &self.order.begins {
            // Without a project nothing is made: it is who starts.
            Some(begins) if matches!(begins.what, What::Loose(_)) => Some(self.agent()).filter(|agent| !agent.is_empty()).unwrap_or_else(|| "Terminal".into()),
            // What is made or brought first is what one waits for.
            Some(begins) => super::new_work::leaf(begins.what.folder()).to_owned(),
            None => "Workspace".into(),
        }
    }

    /// Whether the list has it by itself now. What works in the project's own
    /// folder is there with its first tab, which can be heard of last.
    pub fn listed(&self, bar: &Bar) -> bool {
        let projects = &bar.projects;
        let there = |ws: &Workspace| !ws.beside() || ws.terminals.iter().any(|&id| bar.has_terminal(id));
        match self.state {
            State::Made(terminal) => projects.workspace(terminal).is_some_and(there) || projects.offers.arriving.iter().any(|one| one.terminal == Some(terminal)),
            State::Failed(_) => false,
            // The list can be faster than the answer.
            State::Underway(_) => {
                let name = self.name();
                let mut rows = projects.saved().filter(|ws| ws.root == self.order.source.root && !self.before.contains(&ws.id) && there(ws));
                match &self.order.among {
                    // The others are there as well: it is the one that ends
                    // with its name.
                    Some(among) => rows.any(|ws| projects.abreast.as_ref().is_some_and(|all| all.get(&ws.id) == Some(&among.key)) && ws.name.ends_with(&format!(" · {}", among.who))),
                    None => rows.any(|ws| ws.name.starts_with(&name)),
                }
            }
        }
    }

    /// Whether it is over and the list tells the rest.
    pub fn settled(&self, bar: &Bar) -> bool {
        matches!(self.state, State::Made(_)) && self.listed(bar) && !self.files.load(Ordering::Relaxed)
    }

    /// The agent it starts, by name: empty for a Terminal only.
    fn agent(&self) -> String {
        agent_of(&self.order.agent).to_owned()
    }

    pub fn row(&self) -> Row {
        let (root, project) = match self.order.begins.as_ref().map(|begins| &begins.what) {
            // It is in no project from the first moment on, wherever it works.
            Some(What::Loose(_)) => (String::new(), String::new()),
            Some(what) => (what.folder().to_owned(), super::new_work::leaf(what.folder()).to_owned()),
            None => (self.order.source.root.clone(), self.order.source.project.clone()),
        };
        Row {
            id: self.id,
            root,
            project,
            name: self.name(),
            folder: self.order.folder().to_owned(),
            agent: self.agent(),
            profile: profile_of(&self.order.agent).to_owned(),
            far: self.watch.as_ref().and_then(|watch| if watch.then.is_some() { Some("Cancelling…".into()) } else { watch.far.as_ref().map(Far::line) }),
            failed: self.failed().map(str::to_owned),
        }
    }

    /// The agent it put to work in a folder that was there already, in this
    /// Terminal: none for a new branch, whose folder is its own.
    pub fn landed(&self, terminal: u32) -> Option<Landed> {
        let (folder, agent) = (self.order.folder().to_owned(), self.agent());
        (self.order.task && !folder.is_empty() && !agent.is_empty()).then_some(Landed { terminal, folder, agent })
    }
}

/// The profile that a start's first word opens, in a Terminal or in a chat.
fn profile_of(word: &str) -> &str {
    word.strip_prefix("chat:").or_else(|| word.strip_prefix("agent:")).unwrap_or(word)
}

/// What the agent is called that a start's first word opens, in a Terminal
/// or as a chat, under whichever profile: empty for a Terminal only.
fn agent_of(word: &str) -> &'static str {
    new_workspace::agent_title(profile_of(word).split('@').next().unwrap_or_default()).unwrap_or_default()
}

/// The names to try for a workspace the computer does not name itself.
fn names(words: &str, used: &HashSet<String>) -> impl Iterator<Item = String> {
    let (base, first) = if words.trim().is_empty() { ("Workspace".to_owned(), 1) } else { (first_line(words), 0) };
    let free = move |name: &String| !used.contains(&name.to_lowercase());
    // The list here may be older than the computer's.
    (first..first + 200)
        .map(move |n| match n {
            0 => base.clone(),
            1 if first == 0 => format!("{base} 2"),
            n if first == 0 => format!("{base} {}", n + 1),
            n => format!("{base} {n}"),
        })
        .filter(free)
        .take(20)
}

/// The names to try for one of several that have one task: each ends with who
/// it is.
fn names_of(words: &str, who: &str, used: &HashSet<String>) -> Vec<String> {
    let base = if words.trim().is_empty() { "Workspace".to_owned() } else { first_line(words) };
    (1..=200).map(|nth| named(&base, nth, who)).filter(|name| !used.contains(&name.to_lowercase())).take(20).collect()
}

/// Asks the computer for it. The others of one task that are made at the same
/// moment may move the branch they all start from: then nothing was made, and
/// it is asked once more, by where that is now.
fn make(connection: &Connection, order: &Order, watch: Option<&str>, knows: (bool, bool), used: &HashSet<String>) -> Result<Made, String> {
    let handed;
    let order = if order.keys.is_empty() || by_line(order) {
        order
    } else {
        handed = hand(connection, order)?;
        &handed
    };
    let mut over = None;
    let mut made = make_once(connection, order, watch, knows, used, &mut over);
    for _ in 0..2 {
        let moved = matches!(&made, Err(why) if why.ends_with(Issue::Changed.message()));
        if order.among.is_none() || !moved {
            break;
        }
        made = make_once(connection, order, watch, knows, used, &mut over);
    }
    made
}

/// Whether a chat is sent its first message over its own line, once it is
/// there: with pictures and files. What is made or brought first has them with
/// the order.
fn by_line(order: &Order) -> bool {
    order.agent.starts_with("chat:") && !order.files.is_empty() && order.begins.as_ref().is_none_or(|begins| matches!(begins.what, What::Loose(_)))
}

/// Hands the keys of the words to its computer, apart from them; and the order
/// as its agent gets it, whose words say which start each is of. The same press
/// once more is the same start.
fn hand(connection: &Connection, order: &Order) -> Result<Order, String> {
    let token = order.begins.as_ref().map(|begins| begins.key.clone()).filter(|key| !key.is_empty()).unwrap_or_else(begin::key);
    let keys = J::obj().with("secrets", keyed::given(&order.keys)).text();
    projects::request(connection, &["start-keys", &token, &keys]).map_err(|why| if why == crate::projects::UNKNOWN { projects::older(connection) } else { why })?;
    Ok(Order { words: keyed::of_start(&order.words, &order.keys, &token), ..order.clone() })
}

/// The words as a name is made of them.
fn told_words(order: &Order) -> String {
    crate::chat::secrets::start::plain(&keyed::plain(&order.words, &order.keys))
}

/// The same once. Only a name that is taken is tried again with another:
/// nothing was made then. An earlier Moonship does not fetch the `latest`
/// commit, nor is a workspace `named` there. The files that went `over` to
/// another computer do so once.
#[allow(clippy::too_many_arguments)]
fn make_once(connection: &Connection, order: &Order, watch: Option<&str>, (latest, named): (bool, bool), used: &HashSet<String>, over: &mut Option<Vec<String>>) -> Result<Made, String> {
    let folder = match order.begins.as_ref().map(|begins| (&begins.what, begins)) {
        Some((What::Loose(folder), _)) => Some(folder),
        // What is made or brought first goes there as one order.
        Some((_, begins)) => return begun(connection, order, begins),
        None => None,
    };
    // Of several repositories each says for itself where it starts.
    let takes = new_workspace::takes_of(connection, order)?;
    let from = new_workspace::starts_from(connection, &takes)?;
    let ids = takes.iter().map(|one| one.id.as_str()).collect::<Vec<_>>().join(",");
    let key = match &order.place {
        Place::Folder | Place::Work(_) | Place::Commit(..) | Place::Wanted(_) => None,
        _ if folder.is_some() || !takes.is_empty() => None,
        // One that tells a project's repositories starts each from its usual
        // branch by itself.
        Place::Fresh if !order.source.each.is_empty() => None,
        place => {
            let project = new_workspace::project_of(connection, &order.source, named)?;
            let Some(base) = place.find(&project) else {
                return Err("That branch is gone. Choose another one to start from.".into());
            };
            Some(new_workspace::said_key(base))
        }
    };
    // A chat gets pictures and files with its first message, once it is
    // there, as its composer sends them; an agent in a Terminal gets their
    // paths behind the words. The words alone name it then.
    let chat = order.agent.starts_with("chat:");
    let by_line = by_line(order);
    // Of a picture no model is shown as it is, an agent in a Terminal gets
    // the JPEG (0.48).
    let shown: Vec<String> = order.files.iter().filter(|_| order.task && !chat).map(|path| File::to_go(path).map_or_else(|| path.clone(), |file| file.path.display().to_string())).collect();
    // On another computer the files go over first, and their paths there
    // are written: nothing is made if one does not get there.
    let files = if connection.remote() && !shown.is_empty() {
        if over.is_none() {
            *over = Some(super::sending::over(connection, &shown, &|_, _| {}).map_err(|why| if why == crate::projects::UNKNOWN { super::projects::older(connection) } else { format!("{why} Press Start to send it again.") })?);
        }
        over.as_ref().unwrap_or(&shown)
    } else {
        &shown
    };
    let task = match order.task {
        false => None,
        true if by_line => None,
        true if chat || files.is_empty() => Some(order.words.clone()),
        true => Some(behind(&order.words, files)),
    };
    let first_message = |made: &mut Made| {
        if by_line && let Err(why) = super::first_message::send(connection, made.terminal, &order.words, &order.files, &order.keys) {
            (made.warning, made.unsent) = (Some(format!("The first message did not reach the chat: {why} It waits in the chat’s field.")), true);
        }
    };
    // Without a project it is a tab in that folder.
    if let Some(folder) = folder {
        let mut args = vec!["temp", folder];
        if !order.agent.is_empty() {
            args.extend(["--agent", &order.agent]);
            args.extend(model_said(order));
        }
        if let Some(task) = &task {
            args.extend(["--task", task]);
        }
        let body = projects::request(connection, &args).map_err(|why| if why == crate::projects::UNKNOWN { projects::older(connection) } else { why })?;
        let mut made = read(&body).ok_or_else(|| Issue::Check.message().to_owned())?;
        first_message(&mut made);
        // Words that nobody is told name the tab.
        if !order.task && !order.words.trim().is_empty() {
            call(connection, made.terminal, &first_line(&told_words(order)));
        }
        return Ok(made);
    }
    // A name written under Options is the name, never another (0.31).
    let names: Vec<_> = if let Some(among) = &order.among {
        if order.name.trim().is_empty() { names_of(&told_words(order), &among.who, used) } else { vec![new_workspace::named(&order.name, 1, &among.who)] }
    } else if !order.name.trim().is_empty() {
        vec![order.name.trim().to_owned()]
    } else if task.is_some() && order.files.is_empty() {
        vec![String::new()]
    } else {
        names(&told_words(order), used).collect()
    };
    let mut reason = NAME_USED.to_owned();
    for name in names {
        let mut args = match (&key, &order.place) {
            (Some(key), _) => vec!["create", &order.source.id, &name, if latest { "--latest" } else { "--base" }, key],
            (None, place) if !takes.is_empty() || *place == Place::Fresh => vec!["create", &order.source.id, &name],
            // From a commit by its hash (0.31).
            (None, Place::Commit(hash, _)) => vec!["create", &order.source.id, &name, "--commit", hash],
            // In the folder of a piece of work, on the branch it has.
            (None, Place::Work(work)) => vec!["share", &work.id, &name],
            (None, _) => vec!["share", order.source.own().0, &name],
        };
        // The branch's whole name, as written.
        if let Some(branch) = order.branch.as_deref().filter(|_| order.place.branches()) {
            args.extend(["--branch", branch]);
        }
        // Those that have one task begin at one commit, and are compared.
        if let Some(among) = order.among.as_ref().filter(|_| order.place.branches()) {
            args.extend(["--with", &among.key]);
        }
        // Under this key it says how far it is, and is cancelled.
        if let Some(watch) = watch.filter(|_| args[0] == "create") {
            args.extend(["--watch", watch]);
        }
        // The repositories that get it, and where each starts that does not
        // start from its usual branch.
        if order.names_takes && !takes.is_empty() {
            args.extend(["--repositories", &ids]);
        }
        args.extend(from.iter().map(String::as_str));
        if !order.agent.is_empty() {
            args.extend(["--agent", &order.agent]);
        }
        args.extend(model_said(order));
        if let Some(task) = &task {
            args.extend(["--task", task]);
        }
        match projects::request(connection, &args) {
            Ok(body) => {
                let mut made = read(&body).ok_or_else(|| Issue::Check.message().to_owned())?;
                first_message(&mut made);
                return Ok(made);
            }
            Err(why) if why == NAME_USED || why == Issue::Conflict.message() || order.branch.is_none() && crate::projects::is_taken(&why) => reason = why,
            Err(why) => return Err(why),
        }
    }
    Err(reason)
}

/// The model and effort chosen for a start, as its computer takes them.
fn model_said(order: &Order) -> Vec<&str> {
    let mut said = vec![];
    if !order.choice.model.is_empty() {
        said.extend(["--model", order.choice.model.as_str()]);
        if !order.choice.effort.is_empty() {
            said.extend(["--effort", order.choice.effort.as_str()]);
        }
    } else if order.default {
        // The agent's default where the profile names a model.
        said.extend(["--model", ""]);
    }
    said
}

/// Gives a Terminal its name: nothing is lost where it keeps its own.
fn call(connection: &Connection, terminal: u32, name: &str) {
    let Ok(mut core) = connection.stream(false) else { return };
    if core.reads_within(Some(NAMING)).is_ok() && wire::send(&mut core, &Request::Rename { id: terminal, name: name.to_owned() }.encode()).is_ok() {
        let _ = wire::receive(&mut core, wire::MAX_FRAME).ok().and_then(|frame| Reply::decode(&frame));
    }
}

/// How long the Core may take to name a Terminal; and for how long files are
/// sent again over a connection that went.
const NAMING: Duration = Duration::from_secs(10);
const BRINGING: Duration = Duration::from_secs(10 * 60);

/// Asks for what is made, brought or added first, and for who starts in it.
/// Another computer is told which files come after it: it waits for them.
fn begun(connection: &Connection, order: &Order, begins: &begin::Begins) -> Result<Made, String> {
    let far = connection.remote();
    let (files, awaits) = if far { (vec![], awaited(connection, order).into_iter().map(|(name, _)| name).collect()) } else { (order.files.iter().map(|path| goes(path)).collect(), vec![]) };
    let me = begin::named("local");
    let answer = begin::ask(connection, &begins.key, &begins.what.order(Some(begin::start(order, &files, &awaits, &me))))?;
    match answer.terminal {
        Some(terminal) => Ok(Made { terminal, warning: answer.warning, ..Made::default() }),
        None if answer.coming => Err(Issue::Check.message().to_owned()),
        None => Ok(Made { warning: answer.warning, stands: Some(answer.folder), ..Made::default() }),
    }
}

/// The file at `path` as an agent gets it: of a picture no model is shown as
/// it is, the JPEG.
fn goes(path: &str) -> String {
    File::to_go(path).map_or_else(|| path.to_owned(), |file| file.path.display().to_string())
}

/// The files another computer waits for, each under a name of its own.
fn awaited(connection: &Connection, order: &Order) -> Vec<(String, String)> {
    if !connection.remote() || order.begins.as_ref().is_none_or(|begins| matches!(begins.what, What::Loose(_))) {
        return vec![];
    }
    apart(order.files.iter().map(|path| goes(path)).collect())
}

/// Files by their names, those of one name told apart.
fn apart(paths: Vec<String>) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = Vec::new();
    for path in paths {
        let own = std::path::Path::new(&path);
        let part = |part: Option<&std::ffi::OsStr>| part.map(|part| part.to_string_lossy().into_owned()).unwrap_or_default();
        let (stem, end) = (part(own.file_stem()), part(own.extension()));
        let named = |n: usize| match (n, end.is_empty()) {
            (1, true) => stem.clone(),
            (1, false) => format!("{stem}.{end}"),
            (n, true) => format!("{stem} {n}"),
            (n, false) => format!("{stem} {n}.{end}"),
        };
        let name = (1..).map(named).find(|name| !all.iter().any(|(known, _)| known == name)).unwrap_or_default();
        all.push((name, path));
    }
    all
}

/// Sends the files another computer waits for, one after the other, and
/// tells it where each is. A connection that went is waited for.
fn bring(connection: &Connection, key: &str, files: &[(String, String)]) {
    let until = Instant::now() + BRINGING;
    for (name, path) in files {
        loop {
            let there = super::sending::over(connection, std::slice::from_ref(path), &|_, _| {}).and_then(|there| projects::request(connection, &["begin-file", key, name, there.first().map_or("", String::as_str)]));
            match there {
                Ok(_) => break,
                Err(why) if (begin::unanswered(&why) || why.ends_with("the connection was lost.")) && !connection.retired() && Instant::now() < until => std::thread::sleep(Duration::from_secs(2)),
                // It says itself which one it still waits for.
                Err(_) => break,
            }
        }
    }
}

/// The words, and behind them the files' paths as a drop into a Terminal
/// writes them.
pub fn behind(words: &str, files: &[String]) -> String {
    let paths: Vec<String> = files.iter().map(|path| super::window::shell_escaped(path)).collect();
    let words = words.trim_end();
    if words.is_empty() { paths.join(" ") } else { format!("{words} {}", paths.join(" ")) }
}

fn read(body: &str) -> Option<Made> {
    let answer = projects::read(body)?;
    let terminal = projects::number(body, answer.get("terminal")?).filter(|id| *id != 0)?;
    Some(Made { terminal, warning: projects::text(&answer, "warning"), ..Made::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_workspace_with_nothing_to_say_gets_the_next_free_number() {
        let used = ["workspace 1", "workspace 2", "login"].map(str::to_owned).into();
        assert_eq!(names("", &used).next().unwrap(), "Workspace 3");
        assert_eq!(names("Login", &used).next().unwrap(), "Login 2");
        assert_eq!(names("Search", &used).take(3).collect::<Vec<_>>(), ["Search", "Search 2", "Search 3"]);
        assert_eq!(names("Search", &used).count(), 20, "it gives up in the end");
    }

    #[test]
    fn how_far_one_is_stands_in_its_line_step_by_step() {
        let far = |rest: &str| Far::read(&format!(r#"{{"version":1,"state":"making",{rest}}}"#));
        let files = far(r#""step":"files","done":90,"of":200,"says":["Preparing worktree"]"#).unwrap();
        assert_eq!((files.line().as_str(), files.says.len()), ("Making the files, 45%", 1));
        // Once the files are there, how many they were says nothing more.
        assert_eq!(far(r#""step":"copies","done":200,"of":200,"says":[]"#).unwrap().line(), "Copying what Git leaves out…");
        // A step of a later Moonship, and one that is over.
        assert_eq!(far(r#""step":"polish","says":[]"#), None);
        assert_eq!(Far::read(r#"{"version":1,"state":"made","step":"agent","says":[]}"#), None);
    }

    #[test]
    fn files_of_one_name_are_told_apart_for_the_computer_that_waits_for_them() {
        let paths = ["/a/photo.jpg", "/b/photo.jpg", "/c/notes", "/d/notes", "/e/plan.pdf"].map(str::to_owned).to_vec();
        assert_eq!(apart(paths).iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["photo.jpg", "photo 2.jpg", "notes", "notes 2", "plan.pdf"]);
    }

    #[test]
    fn a_start_names_its_agent_under_every_profile_and_a_terminal_only_names_none() {
        for word in ["agent:claude", "agent:claude@work", "chat:claude", "chat:claude@work", "claude"] {
            assert_eq!(agent_of(word), "Claude Code", "{word}");
        }
        assert_eq!((agent_of("agent:codex"), agent_of("chat:antigravity@x"), agent_of("agy")), ("Codex", "Antigravity", "Antigravity"));
        assert_eq!((agent_of(""), agent_of("zsh")), ("", ""));
        assert_eq!(["agent:claude@work", "chat:codex", "claude", ""].map(profile_of), ["claude@work", "codex", "claude", ""]);
    }

    /// The files of a chat go over its own line, and what is with them: any
    /// other start has them with the order.
    #[test]
    fn what_goes_with_the_first_message_of_a_chat_waits_for_the_chat() {
        let order = |agent: &str, files: &[&str]| Order { agent: agent.into(), files: files.iter().map(|&file| file.to_owned()).collect(), ..Order::none() };
        assert!(by_line(&order("chat:claude", &["/a/photo.jpg"])));
        assert!(!by_line(&order("chat:claude", &[])) && !by_line(&order("agent:claude", &["/a/photo.jpg"])));
    }

    #[test]
    fn an_answer_tells_the_terminal_and_what_went_wrong_on_the_way() {
        let made = read(r#"{"version":1,"terminal":7,"name":"Search","head":"12","baseStatus":"cached","warning":"Some files stayed."}"#);
        assert_eq!(made, Some(Made { terminal: 7, warning: Some("Some files stayed.".into()), ..Made::default() }));
        assert_eq!(read(r#"{"version":1,"terminal":8}"#), Some(Made { terminal: 8, ..Made::default() }));
        for wrong in ["", "{}", r#"{"version":1}"#, r#"{"version":1,"terminal":0}"#, r#"{"version":2,"terminal":8}"#] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
