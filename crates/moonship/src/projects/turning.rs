//! What has no project goes to one as a person asks for it (0.50): a
//! conversation, as a chat or in its agent's own program, or a shell with the
//! folder it stands in. This is the worker's side: it finds out how that
//! stands, makes what is to be made, and takes it away again where the agent
//! does not get there. First comes the question of trust, then the agent takes
//! the conversation up in its new folder, and only then the Core's list is
//! another (`core::turn`): with a no, or where any of it fails, all is as it
//! was.
mod agents;
mod talks;

use super::general::General;
use super::places::{Listed, Taken, named};
use super::tools::tilde;
use super::turn::{Goes, How, Look, Of, Own, To, Turned, UNSEEN};
use super::{UNKNOWN, begin, checkout, creation, deletion, exchange, granted_here, made, making, settings};
use crate::chat::js::J;
use crate::sys::Waits as _;
use std::collections::BTreeSet;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use talks::Talks;
pub(crate) use talks::{STARTING, waits};

/// How long one takes at most to go or to come back.
pub(super) const TAKES: Duration = Duration::from_secs(60);

const USE: &str = "Use turn-look TERMINAL, turn TERMINAL KEY WHERE or turn-undo TERMINAL.";
const IN_ONE: &str = "It is in a project already.";
const THERE: &str = "It works there already.";
const HELPER: &str = "A Helper goes with the conversation it helps.";
/// Of a shell in a folder for files of all kinds.
const NO_FOLDER: &str = "It stands in no folder of its own";

/// `turn-look`, `turn` and `turn-undo`, on the computer that has it.
pub(super) fn serve(mut core: UnixStream, args: &[&str]) -> Result<String, String> {
    match args {
        ["turn-look", id] => look(&mut core, id).map(|look| look.json().text()),
        ["turn", id, key, told] => {
            granted_here(&core, false, "turn-access")?;
            turn(&mut core, id, key, told).map(|turned| turned.text())
        }
        ["turn-undo", id] => {
            granted_here(&core, false, "turn-access")?;
            undo(&mut core, id).map(|()| r#"{"version":1}"#.to_owned())
        }
        _ => Err(USE.into()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Chat,
    Agent,
    Shell,
}

/// How what is in a Terminal stands, as the Core knows it.
struct Stands {
    told: J,
    kind: Kind,
    /// Whoever asks knows that nobody can see whether words stand unsent at the
    /// prompt of its program, and has it end all the same.
    knows: bool,
}

impl Stands {
    fn of(core: &mut UnixStream, id: &str) -> Result<Self, String> {
        let told = J::parse(&exchange(core, false, &["turn-stands", id])?).ok_or(super::UPDATE)?;
        let kind = match told.str("kind") {
            Some("chat") => Kind::Chat,
            Some("agent") => Kind::Agent,
            Some("shell") => Kind::Shell,
            _ => return Err(HELPER.into()),
        };
        Ok(Self { knows: told.flag("warned"), told, kind })
    }

    fn terminal(&self) -> u32 {
        self.told.num("terminal").unwrap_or_default() as u32
    }

    /// The folder it works in, by its real path.
    fn folder(&self) -> String {
        let folder = self.told.str("folder").unwrap_or_default();
        super::asked::real(folder).unwrap_or_else(|| folder.to_owned())
    }

    /// It has no project.
    fn without(&self) -> Result<(), String> {
        if self.told.flag("none") { Ok(()) } else { Err(IN_ONE.into()) }
    }

    /// The row of the project it is in already.
    fn within(&self) -> Option<&str> {
        self.told.str("row").filter(|row| !row.is_empty() && !self.told.flag("none"))
    }

    /// It can go to a project: it has none, or it is a conversation, which
    /// goes on in another one as well (0.53).
    fn goes(&self) -> Result<(), String> {
        if self.told.flag("moves") && self.kind != Kind::Shell { Ok(()) } else { self.without() }
    }

    /// Whether it went nowhere as it became a project's: its agent works where
    /// it did.
    fn went_nowhere(&self) -> bool {
        let moved = self.told.get("went").and_then(|went| went.get("moved"));
        let folder = |key: &str| moved.and_then(|moved| moved.str(key)).unwrap_or_default();
        moved.is_some() && (folder("from").is_empty() || Path::new(folder("from")).starts_with(folder("folder")))
    }

    /// How far it is on the way it went by the same press.
    fn way(&self, key: &str) -> Option<&J> {
        self.told.get("way").filter(|way| way.str("key") == Some(key))
    }

    /// What came of the same press before.
    fn went_by(&self, key: &str) -> Option<Turned> {
        let went = self.told.get("went").filter(|went| went.str("key") == Some(key))?;
        let others = went.arr("was").iter().filter_map(|one| one.num("terminal")).map(|one| one as u32).filter(|one| *one != self.terminal());
        Some(Turned { asks: false, terminal: self.terminal(), id: went.str("row").unwrap_or_default().to_owned(), with: others.collect(), warning: String::new() })
    }
}

/// The projects of this computer and the folders for files of all kinds.
pub(super) struct Places {
    listed: Listed,
    general: General,
}

impl Places {
    fn read(core: &mut UnixStream) -> Result<Self, String> {
        let listed = Listed::read(core)?;
        let general = General::here(listed.projects()).ok_or(super::CHECK)?;
        Ok(Self { listed, general })
    }

    #[cfg(test)]
    pub fn of_test(home: &Path, usual: &Path) -> Self {
        Self { listed: Listed::default(), general: General::of(home, usual) }
    }

    /// Whether `folder` is one for files of all kinds, which is no project's.
    pub fn general(&self, folder: &Path) -> bool {
        self.general.has(folder)
    }

    /// The folders a project lies right in: the home folder, the one a new one
    /// goes to, and those the others are in, but for one inside a project.
    pub fn parents(&self) -> BTreeSet<PathBuf> {
        let beside = self.listed.projects().filter_map(Path::parent).filter(|above| !self.general.home().starts_with(above) && self.of(above).is_none());
        self.general.both().into_iter().chain(beside).map(Path::to_owned).collect()
    }

    /// The project that `folder` is, lies in, or is a work tree of.
    fn of(&self, folder: &Path) -> Option<Of> {
        let around = || folder.ancestors().filter(|above| !self.general(above)).find_map(|above| self.listed.row(above));
        let tree = || folder.to_str().and_then(checkout::project).filter(|root| Path::new(root) != folder).and_then(|root| self.listed.row(Path::new(&root)));
        let row = around().or_else(tree)?;
        let own = self.listed.own(row);
        let work = own.filter(|own| own.id != row.id).map(|_| row.id.clone());
        Some(Of { id: own.unwrap_or(row).id.clone(), name: row.project.clone(), work })
    }
}

/// Whether the program of its agent may end: nothing stands unsent at its
/// prompt, or whoever asks knows that nobody can see that.
fn may_end(core: &mut UnixStream, stands: &Stands, talks: &Talks) -> Result<(), String> {
    talks.has_said(stands)?;
    if stands.knows || !talks.unseen(stands) { Ok(()) } else { Err(unseen(core, stands)) }
}

/// Tells the person so, and has the Core know it: until something is typed
/// there, the same press once more has it end.
fn unseen(core: &mut UnixStream, stands: &Stands) -> String {
    let _ = exchange(core, false, &["turn-warned", &stands.terminal().to_string()]);
    UNSEEN.to_owned()
}

/// Where one goes, as it was found out before anything is made.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Goal {
    /// A row of the list, whose work is in `folder`.
    Row { id: String, folder: String },
    /// This very folder becomes a project.
    Exactly { folder: String },
    New { folder: PathBuf, title: String },
    /// A new branch of a project, in a folder of its own.
    Branch { id: String },
}

impl Goal {
    fn of(core: &mut UnixStream, to: &To, now: &str, places: &Places) -> Result<Self, String> {
        match to {
            To::Own { folder } => {
                let path = named(folder)?;
                let real = path.canonicalize().ok().filter(|real| real.is_dir()).ok_or_else(|| format!("{} is not there any more.", tilde(&path)))?;
                if places.general(&real) {
                    return Err(format!("{} has files of all kinds, so it becomes no project. Choose a folder in it, or a new one.", tilde(&real)));
                }
                let folder = real.to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
                match places.of(&real) {
                    Some(of) => Self::row(core, of.work.unwrap_or(of.id)),
                    None => Ok(Self::Exactly { folder }),
                }
            }
            To::New { folder, title } => {
                let stands = super::places::Stands::at(core, folder)?;
                let shown = tilde(&stands.folder);
                match stands.taken {
                    Taken::Free => {}
                    _ => return Err(format!("{shown} is there already. Choose another name.")),
                }
                if !stands.writes {
                    return Err(format!("{shown} cannot be made: this account may not write there."));
                }
                if !title.is_empty() && !super::valid_title(title) {
                    return Err("Name the project, on one line.".into());
                }
                Ok(Self::New { folder: stands.real, title: title.clone() })
            }
            To::Project { id, work: Some(work) } => {
                // One of that project's, and not another's.
                let listed = places.listed.by_id(id).zip(places.listed.by_id(work)).is_some_and(|(project, work)| project.root == work.root);
                if listed { Self::row(core, work.clone()) } else { Err(GONE.into()) }
            }
            To::Project { id, work: None } => {
                let project = places.listed.by_id(id).ok_or(GONE)?;
                // The work tree of it that this one works in, though nobody
                // put it in the list, is that very one.
                let tree = checkout::project(now).filter(|root| *root == project.root && *root != now && places.listed.row(Path::new(now)).is_none());
                if tree.is_some() { Ok(Self::Exactly { folder: now.to_owned() }) } else { Self::row(core, id.clone()) }
            }
            To::Branch { id } => {
                places.listed.by_id(id).ok_or(GONE)?;
                Ok(Self::Branch { id: id.clone() })
            }
        }
    }

    fn row(core: &mut UnixStream, id: String) -> Result<Self, String> {
        let folder = super::saved_place(core, &id)?;
        if !Path::new(&folder).is_dir() {
            return Err(format!("{} is not there any more. Say on the project’s page where it is now.", tilde(Path::new(&folder))));
        }
        Ok(Self::Row { id, folder })
    }

    /// The folder it is in where nothing is to be made.
    fn folder(&self) -> Option<&str> {
        match self {
            Goal::Row { folder, .. } | Goal::Exactly { folder } => Some(folder),
            Goal::New { .. } | Goal::Branch { .. } => None,
        }
    }

    /// Whether one that works in `now` is there already.
    fn there(&self, now: &str) -> bool {
        self.folder().is_some_and(|folder| Path::new(now).starts_with(folder))
    }
}

const GONE: &str = "That project is not in the list any more.";

/// `turn-look TERMINAL`.
fn look(core: &mut UnixStream, id: &str) -> Result<Look, String> {
    let stands = Stands::of(core, id)?;
    stands.goes()?;
    let places = Places::read(core)?;
    let now = stands.folder();
    let mut look = Look { now: now.clone(), waits: stands.told.str("waits").unwrap_or_default().to_owned(), ..Look::default() };
    match stands.kind {
        Kind::Shell => {
            look.shell = true;
            look.goes = Goes::Stays;
            look.own = works(&places, &now, Goes::Stays).into_iter().collect();
            if look.own.is_empty() {
                NO_FOLDER.clone_into(&mut look.waits);
            }
        }
        Kind::Chat | Kind::Agent => {
            let talks = Talks::of(&stands)?;
            look = talks.look(&stands, &places);
            // Claude Code's own program goes there itself, with all it has
            // running; the others end first.
            if stands.kind == Kind::Agent {
                look.ends = if talks.agent == "claude" { Vec::new() } else { crate::asleep::ends(core, stands.terminal()) };
            }
        }
    }
    if let Some(row) = stands.within() {
        // What it has made in there is that project's: only a folder it made
        // elsewhere can be one of its own.
        look.own.retain(|own| own.how == How::Made && places.of(Path::new(&own.folder)).is_none());
        look.loose.clear();
        look.within = Some(places.listed.by_id(row).map(|row| row.project.clone()).unwrap_or_default());
    }
    look.project = look.own.first().and_then(|own| places.of(Path::new(&own.folder)));
    Ok(look)
}

/// The folder it works in now, where that is its own: how it goes on there.
fn works(places: &Places, now: &str, goes: Goes) -> Option<Own> {
    let path = Path::new(now);
    let own = path.is_absolute() && path.is_dir() && !places.general(path);
    own.then(|| Own { folder: now.to_owned(), how: How::Works, git: checkout::describe(now).is_some(), goes })
}

/// `turn TERMINAL KEY WHERE`.
fn turn(core: &mut UnixStream, id: &str, key: &str, told: &str) -> Result<Turned, String> {
    if key.is_empty() || !super::valid_label(key, 64) {
        return Err(USE.into());
    }
    let to = To::read(told).ok_or(USE)?;
    let mut stands = Stands::of(core, id)?;
    stands.knows |= To::knows(told);
    if let Some(turned) = stands.went_by(key) {
        return Ok(turned);
    }
    if stands.way(key).is_some() {
        return agents::follow(core, id, key);
    }
    stands.goes()?;
    let places = Places::read(core)?;
    let talks = if stands.kind == Kind::Shell { None } else { Some(Talks::of(&stands)?) };
    let now = talks.as_ref().map_or_else(|| stands.folder(), |talks| talks.now.clone());
    let goal = Goal::of(core, &to, &now, &places)?;
    let Some(mut talks) = talks else {
        // Where it stands is all there is of it.
        if !goal.there(&now) {
            return Err("A shell goes to the project of the folder it stands in, and to no other.".into());
        }
        let plan = Plan { folder: now, stays: true, ..Plan::of(goal) };
        return gone(core, &stands, key, &plan);
    };
    // The same press once more, of one that is on its way or asks first.
    if stands.kind == Kind::Chat && let Some(told) = talks.on_its_way(key) {
        return told.map(|told| turned_as(&stands, &told));
    }
    let why = talks.waits(&stands);
    if !why.is_empty() {
        return Err(format!("{why}."));
    }
    // Out of one project into another it is there only where it works in that
    // very folder: one that lies in the other's folder has files of its own.
    let stays = match stands.within() {
        Some(row) if matches!(&goal, Goal::Row { id, .. } if id == row) => return Err(THERE.into()),
        Some(_) => goal.folder() == Some(talks.root.as_str()),
        None => goal.there(&talks.root),
    };
    if !stays {
        talks.can_go(&stands)?;
        may_end(core, &stands, &talks)?;
    }
    // Nobody else has it go anywhere until this is over.
    exchange(core, false, &["turn-begins", id, key])?;
    let made = goal.folder().is_some_and(|folder| talks.made(&places).iter().any(|made| made == folder));
    let (plan, warning) = Plan::ready(core, goal, &talks.title(&stands))?;
    // What becomes a project with all that is in it leaves nothing behind.
    let loose = if stays || stands.within().is_some() { Vec::new() } else { talks.loose(&talks.root, &places) };
    let plan = Plan { from: talks.root.clone(), loose, stays, ..plan };
    let turned = match stands.kind {
        Kind::Chat => chat(core, &stands, &mut talks, key, &plan, made),
        _ => agents::turn(core, &stands, &talks, key, &plan),
    };
    turned.map(|turned| Turned { warning, ..turned })
}

/// Has a chat's own program carry it out, which goes on with it also where the
/// person is asked first, and takes back what was made if it does not get
/// there.
fn chat(core: &mut UnixStream, stands: &Stands, talks: &mut Talks, key: &str, plan: &Plan, made: bool) -> Result<Turned, String> {
    // Something may be typed in its agent's own program since.
    let ends = if plan.stays { Ok(()) } else { may_end(core, stands, talks) };
    let told = match ends.map(|()| talks.asks("turn", key, Some(plan.json().with("made", made)))) {
        Ok(Some(Ok(told))) => told,
        Ok(Some(Err(why))) | Err(why) => {
            unmake(&plan.json());
            return Err(why);
        }
        Ok(None) => return Err(super::CHECK.into()),
    };
    Ok(turned_as(stands, &told))
}

/// What the program of a chat said of it.
fn turned_as(stands: &Stands, told: &J) -> Turned {
    let with = told.arr("with").iter().filter_map(J::as_num).map(|one| one as u32).collect();
    Turned { asks: told.str("state") == Some("trust"), terminal: stands.terminal(), id: told.str("id").unwrap_or_default().to_owned(), with, warning: String::new() }
}

/// Has the Core put it there, once its agent is.
fn gone(core: &mut UnixStream, stands: &Stands, key: &str, plan: &Plan) -> Result<Turned, String> {
    let told = moves(core, stands.terminal(), key, &plan.json())?;
    let id = told.str("id").ok_or(super::CHECK)?.to_owned();
    Ok(Turned { asks: false, terminal: stands.terminal(), id, with: told.arr("with").iter().filter_map(J::as_num).map(|one| one as u32).collect(), warning: String::new() })
}

/// Has this computer's list have what is in `terminal` where `plan` says, and
/// does what else a new project has: what the Core says of it.
fn moves(core: &mut UnixStream, terminal: u32, key: &str, plan: &J) -> Result<J, String> {
    let told = J::parse(&exchange(core, false, &["turn-moves", &terminal.to_string(), key, &plan.text()])?).ok_or(super::CHECK)?;
    settle(core, plan);
    Ok(told)
}

/// What else a project has that is new in the list, as `plan` says.
fn settle(core: &mut UnixStream, plan: &J) {
    let folder = plan.str("folder").unwrap_or_default();
    match plan.str("new") {
        Some("folder") => {
            making::note(folder);
            if let Some(above) = Path::new(folder).parent().and_then(Path::to_str) {
                settings::note_place(above);
            }
        }
        // Of one that became a project as it is: the repositories in it, where
        // it has no Git itself.
        Some("") if plan.str("row").is_none() && checkout::describe(folder).is_none() => drop(super::repositories::look_in(core, folder)),
        _ => {}
    }
}

/// The three of these that this computer's Core has done once it saw an agent
/// there, or that it did not get there or came back: on a thread, for the disk.
/// [`settle`] of what went where `plan` says.
pub(crate) fn settles(plan: J) {
    beside(move || {
        with_core(|core| {
            settle(core, &plan);
            Ok(())
        })
    });
}

/// [`unmake`] of `plan`.
pub(crate) fn unmakes(plan: J) {
    beside(move || {
        unmake(&plan);
        Ok(())
    });
}

/// [`clean`] of what `went`.
pub(crate) fn cleans(went: J) {
    beside(move || {
        with_core(|core| {
            clean(core, &went);
            Ok(())
        })
    });
}

/// How often, and how far apart, a conversation is read again for a folder that
/// came while its agent worked: its last steps may be written down after it
/// said that it was done.
const READS: u32 = 4;
const READ: Duration = Duration::from_secs(1);

/// The agent in `terminal` is done with what it did since second `since`: the
/// folders it made are told to the Core. What was said is read only where a
/// folder came meanwhile.
pub(crate) fn finds_made(terminal: u32, since: u64) {
    beside(move || {
        with_core(|core| {
            let id = terminal.to_string();
            for read in 0..READS {
                let stands = Stands::of(core, &id)?;
                let places = Places::read(core)?;
                if stands.without().is_err() || !made::since(since, &places) {
                    return Ok(());
                }
                let folders = Talks::of(&stands)?.made(&places);
                if !folders.is_empty() || read + 1 == READS {
                    let folders = folders.iter().map(|folder| super::turn::Made::of(folder).json()).collect();
                    let told = J::obj().with("of", stands.told.str("session").unwrap_or_default()).with("folders", J::Arr(folders));
                    return exchange(core, false, &["turn-made", &id, &told.text()]).map(drop);
                }
                std::thread::sleep(READ);
            }
            Ok(())
        })
    });
}

fn beside(work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let _ = std::thread::Builder::new().name("turned".into()).spawn(work);
}

/// How long the program of a chat looks for the Core, which may begin again at
/// this moment.
const COMES_BACK: Duration = Duration::from_secs(3);

/// Asks this computer's Core, for the program of a chat.
pub(crate) fn ask(args: &[&str]) -> Result<String, String> {
    with_core(|core| exchange(core, false, args))
}

/// [`moves`], for the program of a chat.
pub(crate) fn carry(terminal: u32, key: &str, plan: &J) -> Result<J, String> {
    with_core(|core| moves(core, terminal, key, plan))
}

/// The folder that the agent in `terminal` made in `turn`, one of whose
/// `items` these are: nothing where it has a project.
pub(crate) fn made_in(terminal: u32, items: &[J], turn: &str, folder: &str) -> Result<J, String> {
    with_core(|core| {
        if Stands::of(core, &terminal.to_string())?.without().is_err() {
            return Ok(J::Null);
        }
        let found = made::look(items, folder, Some(turn), &Places::read(core)?);
        Ok(found.folders.first().map_or(J::Null, |folder| super::turn::Made::of(folder).json()))
    })
}

/// Does `work` with this computer's Core, and once more where that went away
/// in the middle of it: whatever is asked of it here is done once.
pub(super) fn with_core<T>(work: impl Fn(&mut UnixStream) -> Result<T, String>) -> Result<T, String> {
    let until = Instant::now() + COMES_BACK;
    loop {
        let came = match crate::cli::local_connection(false) {
            Ok(Some(mut core)) => {
                let _ = core.reads_within(Some(Duration::from_secs(20)));
                work(&mut core)
            }
            _ => Err(super::UPDATE.to_owned()),
        };
        match came {
            Err(why) if (why == super::UPDATE || why == super::CHECK) && Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
            came => return came,
        }
    }
}

/// What the Core is told of one that goes, once everything is made: the words
/// of `turn-moves`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Plan {
    /// The folder it works in from then on, the one it did, and what of its
    /// own stays there.
    pub folder: String,
    pub from: String,
    pub loose: Vec<String>,
    /// The row, where it is in the list; else that of a new branch, as
    /// [`creation::alone`] made it; else `folder` becomes one.
    pub row: Option<String>,
    pub branch: Option<J>,
    /// The folder was made for this.
    pub new: bool,
    /// Its agent is where it was.
    pub stays: bool,
}

impl Plan {
    /// To `goal`, which is made where it is not there yet, for a conversation
    /// called `title`; and what of it is not as it should be, in a sentence or
    /// two.
    fn ready(core: &mut UnixStream, goal: Goal, title: &str) -> Result<(Self, String), String> {
        match goal {
            Goal::New { folder, title } => {
                let name = if title.is_empty() { folder.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_owned() } else { title };
                let (folder, made) = begin::made_at(core, &folder.to_string_lossy(), &name, false, || Ok(()))?;
                Ok((Self { folder, new: true, ..Self::default() }, made.why))
            }
            Goal::Branch { id } => {
                let made = creation::alone(core.try_clone().map_err(|_| super::UPDATE)?, &id, title)?;
                let folder = made.str("folder").ok_or(super::CHECK)?.to_owned();
                let warning = made.str("warning").unwrap_or_default().to_owned();
                Ok((Self { folder, branch: Some(made), ..Self::default() }, warning))
            }
            goal => Ok((Self::of(goal), String::new())),
        }
    }

    /// To where nothing is to be made.
    fn of(goal: Goal) -> Self {
        match goal {
            Goal::Row { id, folder } => Self { folder, row: Some(id), ..Self::default() },
            Goal::Exactly { folder } => Self { folder, ..Self::default() },
            Goal::New { .. } | Goal::Branch { .. } => Self::default(),
        }
    }

    pub fn json(&self) -> J {
        let mut told = self.branch.clone().unwrap_or_else(J::obj);
        told.set("folder", self.folder.as_str());
        told.set("from", self.from.as_str());
        told.set("loose", J::Arr(self.loose.iter().map(J::from).collect()));
        if let Some(row) = &self.row {
            told.set("row", row.as_str());
        }
        told.with("new", if self.branch.is_some() { "branch" } else if self.new { "folder" } else { "" }).with("stays", self.stays)
    }
}

/// `turn-undo TERMINAL`.
fn undo(core: &mut UnixStream, id: &str) -> Result<(), String> {
    let stands = Stands::of(core, id)?;
    let went = match stands.kind {
        Kind::Shell => J::parse(&exchange(core, false, &["turn-back", id])?).ok_or(super::CHECK)?,
        // Its own program settles whether something was sent first.
        Kind::Chat => {
            let mut talks = Talks::of(&stands)?;
            if !stands.went_nowhere() {
                may_end(core, &stands, &talks)?;
            }
            let told = talks.asks("turn-back", &crate::chat::journal_id(), None).ok_or(super::CHECK)??;
            told.get("went").cloned().ok_or(super::CHECK)?
        }
        Kind::Agent => return agents::undo(core, &stands),
    };
    clean(core, &went);
    Ok(())
}

/// Takes away what was made for one that did not get there, as its `plan`
/// says: only where nothing is in it. Done twice it does nothing more.
pub(crate) fn unmake(plan: &J) {
    match plan.str("new") {
        Some("folder") => clean_folder(Path::new(plan.str("folder").unwrap_or_default())),
        Some("branch") => creation::unmake(plan),
        _ => {}
    }
}

/// Takes away what a move made that was taken back: a new folder with nothing
/// in it but Git's own, a new branch where nothing changed. Anything else
/// stays, and nobody needs to be told.
fn clean(core: &mut UnixStream, went: &J) {
    let folder = went.get("moved").and_then(|moved| moved.str("folder")).unwrap_or_default();
    // Pi's own copy of the conversation, as it was made.
    let talk = went.get("talk").filter(|talk| talk.str("agent") == Some("pi") && talk.str("now") != talk.str("before"));
    if let Some((now, before)) = talk.and_then(|talk| talk.str("now").zip(talk.str("before"))) {
        let from = went.get("moved").and_then(|moved| moved.str("from")).unwrap_or_default();
        crate::chat::pi_copy_undone(now, folder, before, from);
    }
    match went.str("new") {
        Some("folder") => clean_folder(Path::new(folder)),
        Some("branch") => {
            let Some(row) = went.str("row") else { return };
            let stream = || core.try_clone().map_err(|_| super::UPDATE.to_owned());
            let plan = stream().and_then(|stream| deletion::delete(stream, row, None)).ok().and_then(|plan| J::parse(&plan));
            let Some(plan) = plan else { return };
            let nothing = plan.num("uncommitted") == Some(0.0) && plan.num("commits") == Some(0.0) && plan.arr("lost").is_empty() && plan.arr("loose").is_empty();
            if nothing && stream().is_ok_and(|stream| deletion::untouched(stream, row)) {
                let _ = stream().and_then(|stream| deletion::delete(stream, row, plan.str("key")));
            }
        }
        _ => {}
    }
}

/// Removes a folder that was made for a project, where it is as it was made.
fn clean_folder(folder: &Path) {
    // Its first commit and no other, on no other branch either, and nothing
    // that was set aside. A checkpoint of Moonship's has what is in it: nothing.
    let alone = || {
        let count = super::tools::git(folder, &["rev-list", "--exclude=refs/moonship/*", "--all", "--count"], Duration::from_secs(5));
        !folder.join(".git").exists() || count.is_some_and(|count| matches!(count.trim(), "0" | "1"))
    };
    if emptied(folder, alone)
        && let Some(root) = folder.to_str()
    {
        let _ = settings::update(|store| {
            store.projects.remove(root);
            Ok(())
        });
    }
}

/// Whether `folder` is gone now: it had nothing but what Git and the Finder
/// keep in it, and Git's is as it was made (`alone`). That takes a moment to
/// find out, in which somebody may save a file there: only those two are
/// removed by name, and the folder itself once there is nothing in it.
fn emptied(folder: &Path, alone: impl Fn() -> bool) -> bool {
    let bare = || std::fs::read_dir(folder).is_ok_and(|entries| entries.flatten().all(|entry| matches!(entry.file_name().to_str(), Some(".git" | ".DS_Store"))));
    if !bare() || !alone() || !bare() {
        return false;
    }
    let _ = std::fs::remove_file(folder.join(".DS_Store"));
    let _ = std::fs::remove_dir_all(folder.join(".git"));
    std::fs::remove_dir(folder).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_folder_as_it_was_made_is_taken_away() {
        let home = std::env::temp_dir().join(format!("moonship-turning-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let git = |folder: &Path, args: &[&str]| {
            let mut git = std::process::Command::new(crate::review::ship::which::git());
            assert!(git.current_dir(folder).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap().status.success(), "{args:?}");
        };
        let made = |name: &str| {
            let folder = home.join(name);
            std::fs::create_dir_all(&folder).unwrap();
            git(&folder, &["init", "--quiet"]);
            git(&folder, &["-c", "user.name=a", "-c", "user.email=a@b", "commit", "--quiet", "--allow-empty", "-m", "Begin"]);
            folder
        };
        let (new, file, commit) = (made("new"), made("file"), made("commit"));
        std::fs::write(file.join("a.py"), "a").unwrap();
        git(&new, &["-c", "user.name=a", "-c", "user.email=a@b", "commit", "--quiet", "--allow-empty", "-m", "Kept"]);
        git(&new, &["update-ref", "refs/moonship/checkpoints/x", "HEAD"]);
        git(&new, &["reset", "--quiet", "--soft", "HEAD~1"]);
        git(&commit, &["-c", "user.name=a", "-c", "user.email=a@b", "commit", "--quiet", "--allow-empty", "-m", "More"]);
        for folder in [&new, &file, &commit] {
            clean_folder(folder);
        }
        assert_eq!([new.exists(), file.exists(), commit.exists()], [false, true, true]);
        // Saved there while Git is asked.
        let late = made("late");
        let saves = || std::fs::write(late.join("notes.txt"), "by hand").is_ok();
        assert!(!emptied(&late, saves));
        assert_eq!(std::fs::read_to_string(late.join("notes.txt")).unwrap(), "by hand");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
