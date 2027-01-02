//! Starting work: what the page of a start is for, one of three kinds, and
//! what each of them keeps while another shows. What it says of that and what
//! its button does next is in `says`, the one list it chooses from in `find`,
//! the computers as it sees them in `world`. Nothing here draws, and nothing
//! here asks a computer: it is told what was answered.
use super::text_field::TextField;
use crate::projects::address::{self, Place as Site};

pub mod begin;
pub mod find;
pub mod says;
pub mod spelling;
pub mod told;
pub mod turn;
#[cfg(test)]
mod walk;
pub mod world;
use world::{Computer, Spot, World};

/// What a start is in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Existing,
    New,
    NoProject,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Existing, Kind::New, Kind::NoProject];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Existing => "Existing Project",
            Kind::New => "New Project",
            Kind::NoProject => "No Project",
        }
    }
}

/// A repository that is to be cloned, with what its link was about, and the
/// address as it was written, to be mended in the list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repo {
    pub site: Site,
    pub typed: String,
}

impl Repo {
    pub fn origin(&self) -> String {
        self.site.origin()
    }

    /// Whose it is, with its server where that is not GitHub.
    pub fn whose(&self) -> String {
        let Site { server, owner, name, .. } = &self.site;
        if server == "github.com" { format!("{owner}/{name}") } else { format!("{server}/{owner}/{name}") }
    }
}

/// A project of another computer that this one has not, and that nothing says
/// where to clone from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lost {
    pub name: String,
    pub computer: String,
    pub root: String,
    /// It has Git, and could be published.
    pub git: bool,
}

/// What Existing Project stands on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum On {
    #[default]
    Nothing,
    /// A project in the list of its computer, by its folder.
    Project(String),
    /// One that is on its way, by the id it will have.
    Arriving(String),
    /// A folder in no list yet: the button adds it.
    Folder(String),
    /// A repository its computer has not: the button clones it.
    Repository(Repo),
    Lost(Lost),
}

/// Where a folder that is made goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    /// The folder above it: none for the usual one of its computer.
    pub parent: Option<String>,
    /// Its own name, where that is not the one made of the project's.
    pub leaf: String,
    /// A person named it: a second copy of a repository goes into it.
    pub mine: bool,
}

/// What a link was about, kept once its repository is a project here: a new
/// branch goes on from that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Want {
    pub branch: String,
    pub pull: Option<u64>,
}

impl Want {
    /// As it is said after "from".
    pub fn says(&self) -> String {
        self.pull.map_or_else(|| self.branch.clone(), |pull| format!("pull request #{pull}"))
    }

    /// Whether a folder on `branch` has what it is about already. What stands
    /// behind the branch in a link may be a folder in it.
    fn met_on(&self, branch: &str) -> bool {
        self.pull.is_none() && (self.branch.is_empty() || crate::projects::branches_said(&self.branch).iter().any(|said| said == branch))
    }
}

/// The project of another computer a repository is cloned from: what was not
/// pushed there stays behind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Apart {
    pub computer: String,
    pub root: String,
}

/// Why a clone came to nothing: one sentence, and what its server said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Failed {
    pub why: String,
    pub detail: String,
}

/// A clone the page stood on that came to nothing. Its computer can forget it
/// once the page has the words that were written for it there, if any were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fell {
    pub id: String,
    pub words: bool,
}

/// What a press on the page leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    /// Nothing but wait.
    Wait,
    /// The list, with all that is there or with one kind of it alone.
    Open(find::Within),
    Connect,
    Update,
    /// The keys go to the name, and the sentence lights up.
    Name,
    /// The menu of the folder's way.
    Path,
    /// The keys go to the words, which are too long for a start or are not
    /// there yet, and to the name of the branch, which Git refuses.
    Shorten,
    Branch,
    /// The menu of agents, and the sign-in of the one that is chosen.
    Agent,
    AgentSignIn,
    /// The ones that were to start beside it do not.
    OneAgent,
    Kind(Kind),
    /// A new project with this name.
    Named(String),
    /// A project in the list of a computer, by its folder.
    Project(String, String),
    /// The same for what was cloned from the very address that is chosen: what
    /// its link was about goes along.
    Same(String, Spot),
    Arriving(String, String),
    Folder(String, String),
    Repository(Box<Repo>),
    /// The address that was written as a name.
    CloneNamed,
    /// What another computer has, to be cloned to the one that is chosen.
    CloneFrom(String, String),
    /// The other way around: the project shown, on that computer.
    CloneTo(String),
    Computer(String),
    /// The folder above the one that is made; and another one than those
    /// that are offered.
    PutIn(String),
    AnotherPlace,
    /// The folder of work without a project: the home folder where empty;
    /// and another one than those that are offered.
    Loose(String),
    AnotherFolder,
    /// Pictures and files that go with the words, and a folder that is named in
    /// them.
    Files,
    NameFolder,
    /// A folder of a computer is chosen: in this one's own file window, or in
    /// the list of another's folders.
    OpenFolder(String),
    /// The same for the project shown, which is in an unusual place there.
    ItIsThere,
    /// Where a project went whose folder is gone.
    Find,
    /// The conversation a project on its way waits in, by its id.
    GoTo(String),
    Stop,
    Details,
    SignIn,
    /// The repository is asked for again.
    LookAgain,
    Publish,
    InstallGit,
    /// Another computer is added to the list of them.
    AddComputer,
    /// The keys go to the halves, neither of which is chosen.
    Halves,
    /// One of the folders a conversation has of its own becomes the project,
    /// by its place among them.
    Own(usize),
    /// Back to the conversation the page was opened from.
    Back,
}

/// What a start is for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aim {
    pub kind: Kind,
    /// The computer of the kind that shows, as the fleet names it.
    pub at: String,
    pub on: On,
    /// The computer of Existing Project while another kind shows.
    existing_at: String,
    /// New Project: its name, where it goes, and its computer once anything
    /// was written or chosen for it. Until then it follows the page.
    pub(in crate::app) name: TextField,
    pub new_in: Slot,
    new_at: Option<String>,
    /// No Project: its folder, the home folder where empty; its computer as
    /// that of a new project.
    pub folder: String,
    loose_at: Option<String>,
    /// And the one it showed as another kind was chosen: it is there again
    /// when one comes back to it.
    loose_on: Option<String>,
    pub clone_in: Slot,
    /// New Branch is chosen for what its computer has as no project yet.
    pub fresh: bool,
    pub want: Option<Want>,
    pub apart: Option<Apart>,
    pub failed: Option<Failed>,
    /// The repository that comes with the project on its way: where that
    /// comes to nothing it is there again.
    pub brings: Option<Repo>,
    /// The project on its way was in the list of its computer.
    seen: bool,
    /// Its computer is being connected with, at a press on the page.
    pub trying: bool,
    /// What the page did to what it stands on: "Cloned just now."
    pub note: &'static str,
    /// The conversation that goes on in what is chosen, where nothing is
    /// started: it has two of the kinds, and stays on its computer.
    pub turn: Option<turn::Turn>,
}

/// Whether two names of folders are one: a Mac's disk takes them for that.
pub(crate) fn alike(one: &str, other: &str) -> bool {
    one.to_lowercase() == other.to_lowercase()
}

/// The last part of a path.
pub(crate) fn leaf(path: &str) -> &str {
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path)
}

/// The folder above.
pub(crate) fn above(path: &str) -> &str {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/",
        Some((above, _)) => above,
    }
}

pub(crate) fn joined(parent: &str, leaf: &str) -> String {
    format!("{}/{leaf}", parent.trim_end_matches('/'))
}

/// Whether what was written as a name is an address: `://` and `git@` are in
/// no name.
fn an_address(name: &str) -> bool {
    name.contains("://") || name.contains("git@") || address::pasted(name).is_some()
}

impl Aim {
    /// On a computer, with nothing chosen yet.
    pub fn at(computer: &str) -> Self {
        Self { at: computer.to_owned(), existing_at: computer.to_owned(), ..Self::default() }
    }

    /// The name of the folder of a new project, spelled from what was written.
    pub fn spelled(&self) -> Option<String> {
        let name = self.name.value.trim();
        if an_address(name) { None } else { spelling::folder(name) }
    }

    /// Where the folder that is made goes, and its name: none while there is
    /// no name, or its computer has not told its folders.
    pub fn slot(&self, world: &World<'_>) -> Option<(String, String)> {
        let there = world.find(&self.at)?;
        let own = |slot: &Slot, name: String| (slot.parent.clone(), if slot.leaf.is_empty() { name } else { slot.leaf.clone() });
        match (self.kind, &self.on) {
            (Kind::New, _) if self.own().is_some() => None,
            (Kind::New, _) => {
                let (parent, leaf) = own(&self.new_in, self.spelled()?);
                Some((parent.or_else(|| there.usual())?, leaf))
            }
            (Kind::Existing, On::Repository(repo)) => {
                let (parent, leaf) = own(&self.clone_in, repo.site.name.clone());
                if let Some(parent) = parent {
                    return Some((parent, leaf));
                }
                let usual = there.usual()?;
                // Another one of that name is there: it goes beside it, under
                // the name of its owner.
                let another = there.taken(&joined(&usual, &repo.site.name)).is_some() && there.have(&repo.origin()).is_empty();
                Some((if another { joined(&usual, &repo.site.owner) } else { usual }, leaf))
            }
            _ => None,
        }
    }

    /// Whether it is known what is made, and not where: its computer has not
    /// told its folders yet.
    pub fn unplaced(&self, world: &World<'_>) -> bool {
        let makes = match (self.kind, &self.on) {
            (Kind::New, _) => self.own().is_none() && self.spelled().is_some(),
            (Kind::Existing, On::Repository(_)) => true,
            _ => false,
        };
        makes && self.slot(world).is_none()
    }

    /// The folder above the one that is made, also where that has no name yet.
    pub fn parent(&self, world: &World<'_>) -> Option<String> {
        if let Some((parent, _)) = self.slot(world) {
            return Some(parent);
        }
        let slot = if self.kind == Kind::New { &self.new_in } else { &self.clone_in };
        slot.parent.clone().or_else(|| world.find(&self.at)?.usual())
    }

    /// The whole way of the folder that is made.
    pub fn makes_at(&self, world: &World<'_>) -> Option<String> {
        self.slot(world).map(|(parent, leaf)| joined(&parent, &leaf))
    }

    /// The folder the page is about, whether it is there or not: none for
    /// nothing chosen.
    pub fn stands_in(&self, world: &World<'_>) -> Option<String> {
        match (self.kind, &self.on) {
            (Kind::NoProject, _) if !self.folder.is_empty() => Some(self.folder.clone()),
            (Kind::NoProject, _) => world.find(&self.at)?.home(),
            (Kind::Existing, On::Project(root) | On::Folder(root)) => Some(root.clone()),
            (Kind::Existing, On::Arriving(id)) => Some(world.find(&self.at)?.arrives(id)?.folder.clone()),
            (Kind::Existing, On::Lost(lost)) => Some(joined(&world.find(&self.at)?.usual()?, leaf(&lost.root))),
            _ => self.own().map(|own| own.folder.clone()).or_else(|| self.makes_at(world)),
        }
    }

    /// What the page is about, as a person reads it: a project's name, that of
    /// a folder or a repository. Empty for nothing yet.
    pub fn named(&self, world: &World<'_>) -> String {
        let there = world.find(&self.at);
        match (self.kind, &self.on) {
            (Kind::NoProject, _) => world.called(&self.at).to_owned(),
            (Kind::New, _) => self.own().map_or_else(|| self.name.value.trim().to_owned(), |own| leaf(&own.folder).to_owned()),
            (_, On::Nothing) => String::new(),
            (_, On::Project(root)) => there.and_then(|there| there.name_of(root)).unwrap_or_else(|| leaf(root).to_owned()),
            (_, On::Arriving(id)) => there.and_then(|there| there.arrives(id)).map(|one| one.title.clone()).unwrap_or_default(),
            (_, On::Folder(folder)) => leaf(folder).to_owned(),
            (_, On::Repository(repo)) => repo.site.name.clone(),
            (_, On::Lost(lost)) => lost.name.clone(),
        }
    }

    /// The whole of what it stands on is left for something else.
    fn goes(&mut self) {
        (self.want, self.apart, self.failed, self.trying, self.note) = (None, None, None, false, "");
        (self.fresh, self.brings, self.seen) = (false, None, false);
        self.clone_in = Slot::default();
    }

    /// The name was used: what it was for is there, and it is chosen now.
    fn use_up(&mut self, folder: &str) {
        if self.kind == Kind::New && self.spelled().is_some_and(|name| alike(&name, leaf(folder))) {
            self.forget_name();
        }
    }

    /// The new project's own things are done with.
    pub fn forget_name(&mut self) {
        (self.name, self.new_in, self.new_at) = (TextField::default(), Slot::default(), None);
    }

    /// One of the kinds is chosen. Each keeps what was chosen in it; one that
    /// nothing was chosen in yet follows the computer that shows.
    pub fn choose(&mut self, kind: Kind) {
        if kind == self.kind {
            return;
        }
        match self.kind {
            Kind::Existing => self.existing_at.clone_from(&self.at),
            Kind::NoProject => self.loose_on = Some(self.at.clone()),
            Kind::New => {}
        }
        match kind {
            Kind::Existing if self.on == On::Nothing => {}
            Kind::Existing => self.at.clone_from(&self.existing_at),
            Kind::New => match &self.new_at {
                Some(at) => self.at.clone_from(at),
                None => self.new_in = Slot::default(),
            },
            Kind::NoProject => {
                if let Some(at) = self.loose_at.as_ref().or(self.loose_on.as_ref()) {
                    self.at.clone_from(at);
                }
            }
        }
        (self.kind, self.trying) = (kind, false);
    }

    /// Where none of one's projects was chosen yet the page stands on the one
    /// at hand: only whoever has none is asked to choose. By itself it stays
    /// on its computer, and goes `beyond` that for whoever asked for it.
    /// Whether it does now. For a conversation nobody chooses but its person.
    pub fn take_at_hand(&mut self, world: &World<'_>, beyond: bool) -> bool {
        if self.turn.is_some() || (self.kind, &self.on) != (Kind::Existing, &On::Nothing) {
            return false;
        }
        let Some((computer, root)) = world.at_hand(&self.at, beyond) else { return false };
        self.project(&computer, &root);
        true
    }

    /// What was just made or added there is a folder of its own until the
    /// list has it: that it is one of the projects is said already.
    pub fn made(&mut self, folder: &str, note: &'static str) {
        let at = self.at.clone();
        self.folder(&at, folder);
        self.note = note;
    }

    fn exists(&mut self, on: On, computer: &str) {
        self.goes();
        (self.kind, self.on, self.at) = (Kind::Existing, on, computer.to_owned());
        self.existing_at.clone_from(&self.at);
    }

    pub fn project(&mut self, computer: &str, root: &str) {
        self.use_up(root);
        self.exists(On::Project(root.to_owned()), computer);
    }

    pub fn arriving(&mut self, computer: &str, id: &str) {
        self.exists(On::Arriving(id.to_owned()), computer);
    }

    pub fn folder(&mut self, computer: &str, folder: &str) {
        self.use_up(folder);
        self.exists(On::Folder(folder.to_owned()), computer);
    }

    /// Without a project on a computer, in the home folder where `folder` is
    /// empty.
    pub fn loose(&mut self, computer: &str, folder: &str) {
        if self.kind == Kind::Existing {
            self.existing_at.clone_from(&self.at);
        }
        (self.kind, self.at, self.folder, self.trying) = (Kind::NoProject, computer.to_owned(), folder.to_owned(), false);
    }

    /// A repository to be cloned to the computer `at`. One that is on its way
    /// there already is that one.
    pub fn repository(&mut self, world: &World<'_>, repo: Repo, at: &str) {
        if let Some(one) = world.find(at).and_then(|there| there.arrives_from(&repo.origin())) {
            return self.arriving(at, &one.id.clone());
        }
        let pull = repo.site.pull.is_some();
        self.exists(On::Repository(repo), at);
        self.fresh = pull;
    }

    /// A repository whose clone came to nothing before, for the page it was
    /// begun on: with the very folder it was to go to.
    fn repository_again(&mut self, computer: &str, repo: Repo, folder: &str, fresh: bool) {
        let named = leaf(folder) != repo.site.name;
        self.exists(On::Repository(repo), computer);
        self.fresh = fresh;
        self.clone_in = Slot { parent: Some(above(folder).to_owned()), leaf: if named { leaf(folder).to_owned() } else { String::new() }, mine: false };
    }

    /// Its clone was begun: the page stands on the project it will be.
    pub fn began(&mut self, id: &str) {
        let On::Repository(repo) = &self.on else { return };
        (self.brings, self.on, self.seen, self.failed) = (Some(repo.clone()), On::Arriving(id.to_owned()), false, None);
    }

    /// That came to nothing, or was stopped: the repository is there again,
    /// with where it was to go.
    pub fn came_to_nothing(&mut self, failed: Option<Failed>) {
        let On::Arriving(_) = &self.on else { return };
        self.on = self.brings.take().map_or(On::Nothing, On::Repository);
        (self.failed, self.seen) = (failed, false);
    }

    /// Follows the project on its way it stands on. Gone from the list and
    /// not there, or failed for no reason, it was stopped somewhere; else its
    /// reason stays with the repository. Which one came to nothing.
    pub fn fell(&mut self, world: &World<'_>) -> Option<Fell> {
        let On::Arriving(id) = &self.on else { return None };
        let there = world.find(&self.at).filter(|there| there.bar.projects.ready)?;
        let id = id.clone();
        match there.arrives(&id) {
            Some(one) => {
                self.seen = true;
                if self.brings.is_none() {
                    self.brings = world::site(&one.address).map(|site| Repo { site, typed: String::new() });
                }
                if one.stage != crate::app::projects::Stage::Failed || one.terminal.is_some() {
                    return None;
                }
                self.came_to_nothing((!one.why.is_empty()).then(|| Failed { why: says::failed(&one.why), detail: one.detail.clone() }));
                Some(Fell { id, words: one.words })
            }
            None => {
                if self.seen && !there.bar.projects.saved().any(|ws| ws.id == id) {
                    self.came_to_nothing(None);
                }
                None
            }
        }
    }

    /// The address that stands in the name of a new project.
    pub fn clone_named(&mut self, world: &World<'_>, at: &str) -> bool {
        let typed = self.name.value.trim().to_owned();
        let Some(site) = address::pasted(&typed) else { return false };
        self.forget_name();
        self.repository(world, Repo { site, typed }, at);
        true
    }

    /// A project another computer has, to be cloned to the one that is chosen.
    pub fn clone_of(&mut self, world: &World<'_>, computer: &str, root: &str) {
        let Some(site) = world.find(computer).and_then(|there| there.site_of(root)) else { return };
        let at = self.at.clone();
        self.use_up(root);
        self.exists(On::Repository(Repo { site, typed: String::new() }), &at);
        self.apart = Some(Apart { computer: computer.to_owned(), root: root.to_owned() });
    }

    /// What is shown, on another computer: there where it has it, else to be
    /// cloned there from its own address, and where it has none nothing says
    /// from where.
    pub fn go_to(&mut self, world: &World<'_>, computer: &str) {
        let name = self.named(world);
        match self.on.clone() {
            On::Project(root) => {
                let from = Apart { computer: self.at.clone(), root: root.clone() };
                let there = world.find(&self.at);
                match there.and_then(|there| there.site_of(&root)) {
                    Some(site) => {
                        self.exists(On::Repository(Repo { site, typed: String::new() }), computer);
                        self.apart = Some(from);
                    }
                    None => {
                        let lost = Lost { name, git: there.is_some_and(|there| there.has_git(&root)), computer: from.computer, root };
                        self.exists(On::Lost(lost), computer);
                    }
                }
            }
            On::Lost(lost) if lost.computer == computer => self.project(computer, &lost.root),
            On::Folder(folder) => {
                let there = world.find(&self.at);
                let known = there.and_then(|there| there.found(&folder));
                match known.and_then(|found| world::site(&found.origin)) {
                    Some(site) => {
                        let from = Apart { computer: self.at.clone(), root: folder };
                        self.exists(On::Repository(Repo { site, typed: String::new() }), computer);
                        self.apart = Some(from);
                    }
                    None => {
                        let lost = Lost { name, computer: self.at.clone(), git: known.is_some_and(|found| found.git), root: folder };
                        self.exists(On::Lost(lost), computer);
                    }
                }
            }
            on @ (On::Repository(_) | On::Lost(_)) => {
                let (want, apart) = (self.want.take(), self.apart.take());
                self.exists(on, computer);
                (self.want, self.apart) = (want, apart);
            }
            On::Arriving(id) => match world.find(&self.at).and_then(|there| world::site(&there.arrives(&id)?.address)) {
                Some(site) => self.repository(world, Repo { site, typed: String::new() }, computer),
                None => self.computer(world, computer),
            },
            On::Nothing => self.computer(world, computer),
        }
    }

    /// The computer alone is chosen: the folder of a new project keeps its
    /// name and goes where that one has its projects.
    pub fn computer(&mut self, world: &World<'_>, computer: &str) {
        let before = std::mem::replace(&mut self.at, computer.to_owned());
        self.trying = false;
        match self.kind {
            Kind::Existing => self.existing_at.clone_from(&self.at),
            Kind::New => {
                self.new_at = Some(self.at.clone());
                if before != self.at {
                    self.new_in.parent = None;
                }
            }
            Kind::NoProject => {
                self.loose_at = Some(self.at.clone());
                // The same folder there, where it has one: its Downloads.
                let tail = world.find(&before).and_then(Computer::home).and_then(|home| Some(self.folder.strip_prefix(&home)?.trim_start_matches('/').to_owned()));
                let there = tail.filter(|tail| !tail.is_empty()).and_then(|tail| {
                    let folder = joined(&world.find(computer)?.home()?, &tail);
                    world.find(computer)?.places()?.general.iter().find(|general| **general == folder).cloned()
                });
                if before != self.at {
                    self.folder = there.unwrap_or_default();
                }
            }
        }
    }

    /// Something was written for the new project: it stays on its computer.
    pub fn wrote_name(&mut self) {
        self.new_at = Some(self.at.clone());
        if let Some(turn) = &mut self.turn {
            turn.wrote_name();
        }
    }

    /// A new project with this name.
    pub fn begin_named(&mut self, name: &str) {
        self.choose(Kind::New);
        (self.name, self.new_in) = (TextField::new(name.trim().to_owned(), false), Slot::default());
        self.wrote_name();
    }

    /// The new project of a page of before, in the very folder it was to be.
    fn on_new(&mut self, computer: &str, title: &str, folder: &str) {
        self.begin_named(title);
        self.at = computer.to_owned();
        self.new_in = Slot { parent: Some(above(folder).to_owned()), leaf: if self.spelled().as_deref() == Some(leaf(folder)) { String::new() } else { leaf(folder).to_owned() }, mine: true };
        self.wrote_name();
    }

    /// The repository its server is asked about: the one that is chosen, or
    /// that of a project whose link named a branch the project does not have.
    /// Behind the branch a folder in it may stand, and the server knows.
    pub fn asks_of(&self, world: &World<'_>) -> Option<Repo> {
        match (self.kind, &self.on) {
            (Kind::Existing, On::Repository(repo)) => Some(repo.clone()),
            (Kind::Existing, On::Project(root)) => {
                let want = self.want.as_ref().filter(|want| want.pull.is_none() && want.branch.contains('/'))?;
                let site = Site { branch: Some(want.branch.clone()), pull: None, ..world.find(&self.at)?.site_of(root)? };
                Some(Repo { site, typed: String::new() })
            }
            _ => None,
        }
    }

    /// Its server told which branch the link leads to: that one is said and
    /// ordered from now on, and no folder in it.
    pub fn leads_to(&mut self, branch: &str) {
        let said = match &mut self.on {
            On::Repository(repo) => repo.site.branch.as_mut(),
            _ => self.want.as_mut().map(|want| &mut want.branch),
        };
        if let Some(said) = said.filter(|said| !branch.is_empty() && crate::projects::branches_said(said).iter().any(|one| one == branch)) {
            *said = branch.to_owned();
        }
    }

    /// What there is of the repository that is chosen, with what its link was
    /// about, unless the folder stands on that branch already.
    pub fn same(&mut self, world: &World<'_>, computer: &str, spot: &Spot) {
        let On::Repository(Repo { site, .. }) = &self.on else { return };
        let want = Want { branch: site.branch.clone().unwrap_or_default(), pull: site.pull };
        match spot {
            Spot::Project(root) => self.project(computer, root),
            Spot::Folder(folder) => self.folder(computer, folder),
        }
        let stands_on = world.find(computer).and_then(|there| there.branch_of(match spot { Spot::Project(at) | Spot::Folder(at) => at }));
        self.want = Some(want).filter(|want| !want.met_on(stands_on.as_deref().unwrap_or_default()));
    }

    /// The way of the folder that is made, as a person wrote it whole. Where
    /// it has no parent it says nothing.
    pub fn put_at(&mut self, world: &World<'_>, written: &str) -> bool {
        let Some(there) = world.find(&self.at) else { return false };
        let whole = there.whole(written.trim());
        let Some(whole) = whole.filter(|whole| whole.starts_with('/')) else { return false };
        let (parent, name) = match whole.rsplit_once('/') {
            Some(("", name)) => ("/".to_owned(), name.to_owned()),
            Some((parent, name)) => (parent.to_owned(), name.to_owned()),
            None => return false,
        };
        if self.kind == Kind::New && self.name.value.trim().is_empty() && !name.is_empty() {
            self.name = TextField::new(name.clone(), false);
        }
        let own = if self.kind == Kind::New { self.spelled() } else if let On::Repository(repo) = &self.on { Some(repo.site.name.clone()) } else { None };
        let slot = if self.kind == Kind::New { &mut self.new_in } else { &mut self.clone_in };
        *slot = Slot { parent: Some(parent), leaf: Some(name).filter(|name| !name.is_empty() && own.as_ref() != Some(name)).unwrap_or_default(), mine: true };
        if self.kind == Kind::New {
            self.wrote_name();
        }
        true
    }

    /// The folder above it is chosen.
    pub fn put_in(&mut self, parent: &str) {
        let slot = if self.kind == Kind::New { &mut self.new_in } else { &mut self.clone_in };
        (slot.parent, slot.mine) = (Some(parent.to_owned()), true);
        if self.kind == Kind::New {
            self.wrote_name();
        }
    }

    /// Whether the page is still for what it was for as it was `pressed`: a
    /// folder becomes the project it is in by itself, and all else a person
    /// chose or wrote since.
    pub fn stays(&self, pressed: &Aim, world: &World<'_>) -> bool {
        let its = |folder: &str| world.find(&self.at).and_then(|there| there.row(folder)).is_some_and(|ws| self.on == On::Project(ws.root.clone()));
        let same = self.on == pressed.on || matches!(&pressed.on, On::Folder(folder) if its(folder));
        same && (self.kind, &self.at, &self.name.value) == (pressed.kind, &pressed.at, &pressed.name.value)
    }

    /// What it stands on may be in the list of its computer by now: a folder
    /// that was added, a repository that was cloned. Whether it was.
    pub fn settle(&mut self, world: &World<'_>) -> bool {
        let Some(there) = world.find(&self.at).filter(|_| self.kind == Kind::Existing) else { return false };
        let mut want = self.want.take();
        let (root, note) = match &self.on {
            On::Folder(folder) => match there.row(folder) {
                Some(ws) => (ws.root.clone(), "In your projects now."),
                None => {
                    self.want = want;
                    return false;
                }
            },
            On::Arriving(id) if there.arrives(id).is_none() => match there.bar.projects.saved().find(|ws| ws.id == *id) {
                Some(ws) => {
                    // What its link was about is still what the start is
                    // for, unless the clone stands on that.
                    if let Some(Repo { site, .. }) = &self.brings
                        && (site.pull.is_some() || site.branch.is_some())
                    {
                        let of = Want { branch: site.branch.clone().unwrap_or_default(), pull: site.pull };
                        want = Some(of).filter(|of| !of.met_on(&ws.branch));
                    }
                    (ws.root.clone(), "Cloned just now.")
                }
                None => {
                    self.want = want;
                    return false;
                }
            },
            // Forgotten meanwhile, in this window or another: nothing starts
            // in it any more.
            On::Project(root) if there.bar.projects.ready && there.row(root).is_none() && there.link == world::Link::There => {
                self.goes();
                self.on = On::Nothing;
                return true;
            }
            _ => {
                self.want = want;
                return false;
            }
        };
        let note = if self.note.is_empty() { note } else { self.note };
        self.goes();
        (self.on, self.note, self.want) = (On::Project(root), note, want);
        true
    }

    /// What is left of the page once it is put away, for the next one: the
    /// new project that was begun on it, and where work without a project was
    /// `written`. A project's own is with its draft.
    pub fn after(&self, written: bool) -> Self {
        let mut next = Self { name: self.name.clone(), new_in: self.new_in.clone(), new_at: self.new_at.clone(), folder: self.folder.clone(), loose_at: self.loose_at.clone(), ..Self::default() };
        match self.kind {
            Kind::New if written => next.wrote_name_on(&self.at),
            Kind::NoProject if written => next.loose_at = Some(self.at.clone()),
            Kind::NoProject => (next.folder, next.loose_at) = (String::new(), None),
            _ => {}
        }
        next
    }

    /// The same once its work is on its way: what that was for is begun.
    pub fn sent(&self) -> Self {
        let mut next = self.after(false);
        if self.kind == Kind::New {
            next.forget_name();
        }
        next
    }

    /// What the page that stays is for once its work was started behind it:
    /// the same again. What was to be made or brought first is begun by then: a
    /// new project has no name yet, and a repository is asked for anew.
    pub fn behind(&self) -> Self {
        let mut next = self.sent().on_computer(&self.at);
        match (self.kind, &self.on) {
            (Kind::New, _) => next.choose(Kind::New),
            (Kind::NoProject, _) => next.loose(&self.at, &self.folder),
            (_, On::Project(root)) => next.project(&self.at, root),
            (_, On::Arriving(id)) => next.arriving(&self.at, id),
            (_, On::Folder(folder)) => next.folder(&self.at, folder),
            (_, On::Repository(_) | On::Lost(_) | On::Nothing) => {}
        }
        next
    }

    /// The page opens on a computer, the one in front.
    pub fn on_computer(self, computer: &str) -> Self {
        Self { at: computer.to_owned(), existing_at: computer.to_owned(), ..self }
    }

    fn wrote_name_on(&mut self, computer: &str) {
        self.new_at = Some(computer.to_owned());
    }

    /// What was written for a repository is on the page again: with the
    /// computer and the folder that were chosen for it.
    pub fn again(&mut self, kept: &Self) {
        if !matches!(self.on, On::Repository(_)) || self.kept_by() != kept.kept_by() {
            return;
        }
        (self.at, self.existing_at) = (kept.at.clone(), kept.at.clone());
        (self.clone_in, self.fresh, self.apart) = (kept.clone_in.clone(), kept.fresh, kept.apart.clone());
    }

    /// What was written is kept by this, with the computer's name where it is
    /// of that one alone. A project's draft is kept by its folder, as ever.
    pub fn kept_by(&self) -> (String, String) {
        let here = |key: String| (self.at.clone(), key);
        match (self.kind, &self.on) {
            (Kind::New, _) => (String::new(), "new".into()),
            (Kind::NoProject, _) => here(format!("{LOOSE}{}", self.folder)),
            (_, On::Nothing) => (String::new(), String::new()),
            (_, On::Project(root)) => here(root.clone()),
            (_, On::Arriving(id)) => here(coming_key(id)),
            (_, On::Folder(folder)) => here(format!("dir:{folder}")),
            (_, On::Lost(lost)) => here(format!("dir:{}", lost.root)),
            (_, On::Repository(repo)) => (String::new(), repository_key(repo)),
        }
    }

    /// And what may have been written for it before it was that: a project
    /// for its clone, whose id it keeps, or for its folder while that was in
    /// no list; and the home folder as the project it once could be.
    pub fn kept_before(&self, world: &World<'_>) -> Vec<(String, String)> {
        let there = world.find(&self.at);
        let keys = match (self.kind, &self.on) {
            (Kind::Existing, On::Project(root)) => {
                let clone = there.and_then(|there| there.projects().find(|ws| ws.root == *root)).map(|ws| coming_key(&ws.id));
                clone.into_iter().chain([format!("dir:{root}")]).collect()
            }
            (Kind::NoProject, _) if self.folder.is_empty() => there.and_then(Computer::home).into_iter().collect(),
            _ => vec![],
        };
        keys.into_iter().map(|key| (self.at.clone(), key)).collect()
    }
}

/// What is written for a clone on its way is kept by its id.
pub fn coming_key(id: &str) -> String {
    format!("coming:{id}")
}

/// How the drafts of work without a project begin their key: the folder is
/// behind it.
pub const LOOSE: &str = "none:";

/// One for each branch and each pull request of a repository, on whichever
/// computer it is to be.
pub fn repository_key(repo: &Repo) -> String {
    let about = repo.site.pull.map(|pull| pull.to_string()).or_else(|| repo.site.branch.clone()).unwrap_or_default();
    format!("git:{}/{about}", repo.origin()).to_lowercase()
}
