//! The computers as the page of a start sees them: which are there, what is
//! in each, and what of it is the same.
use super::{above, alike, joined, leaf, told::{Found, Places, Repositories}};
use crate::app::{
    connection::Connection,
    projects::{Arriving, Stage, Workspace},
    sidebar::Bar,
};
use crate::projects::address::{self, Place as Site};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// How one gets to a computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Link {
    #[default]
    There,
    /// Its connection comes about.
    Connecting,
    Off,
}

/// What a computer answered about its places and its GitHub, while the window
/// is open: none of it before it answered.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    pub places: Option<Places>,
    pub repositories: Option<Repositories>,
}

pub struct Computer<'a> {
    /// As the fleet names it: `local` is this one.
    pub name: &'a str,
    /// As a person reads it.
    pub called: String,
    pub link: Link,
    /// The way to it, or what stands for one where there is none.
    pub route: Connection,
    pub bar: &'a Bar,
    pub heard: Option<&'a Heard>,
}

/// Something of a computer by its folder: in its list, or not yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Project(String),
    Folder(String),
}

/// The computers of this window, this one first.
pub struct World<'a>(pub Vec<Computer<'a>>);

/// The repository of an origin as a list tells it.
pub(crate) fn site(origin: &str) -> Option<Site> {
    if origin.is_empty() { None } else { address::place(&format!("https://{origin}")) }
}

/// A computer's name within a sentence: this one is no name of its own
/// but on a Mac.
pub fn amid(called: &str) -> &str {
    if called == HERE { "this computer" } else { called }
}

const HERE: &str = "This Computer";

impl<'a> World<'a> {
    /// Whether there is more than one: a computer is named only then.
    pub fn many(&self) -> bool {
        self.0.len() > 1
    }

    pub fn find(&self, name: &str) -> Option<&Computer<'a>> {
        self.0.iter().find(|computer| computer.name == name)
    }

    /// The list of a computer: of one that is saved here no more that of the
    /// first, so that there is one to read.
    pub fn bar(&self, name: &str) -> &'a Bar {
        self.find(name).or(self.0.first()).expect("a window has a computer").bar
    }

    pub fn called<'s>(&'s self, name: &'s str) -> &'s str {
        self.find(name).map_or(name, |computer| &computer.called)
    }

    /// Those that are not there now, as they are named.
    pub fn silent(&self) -> Vec<&str> {
        self.0.iter().filter(|computer| computer.link == Link::Off).map(|computer| computer.called.as_str()).collect()
    }

    /// The project new work is in before one was chosen, by its computer and
    /// its folder: the one in front of the person at `at`, else the one they
    /// wrote or began work in last, there or with `beyond` on any computer
    /// that is there, and of those alike the first in the list. None only
    /// where there is none.
    pub fn at_hand(&self, at: &str, beyond: bool) -> Option<(String, String)> {
        let offered = |there: &&Computer<'a>, root: &str| there.bar.offers_work_in(root);
        let front = self.find(at).filter(|there| there.link == Link::There).and_then(|there| Some((there.name, there.bar.project_in_front().filter(|root| offered(&there, root))?)));
        let last = || {
            let there = self.0.iter().filter(|there| there.link == Link::There && (beyond || there.name == at));
            let all = there.flat_map(|there| there.projects().filter(move |ws| offered(&there, &ws.root)).map(move |ws| (there, ws.root.as_str())));
            all.min_by_key(|(there, root)| Reverse(there.bar.written_in(root))).map(|(there, root)| (there.name, root))
        };
        front.or_else(last).map(|(name, root)| (name.to_owned(), root.to_owned()))
    }

    /// Whether another computer has a project of this name, or two folders of
    /// one computer have it.
    pub fn twins(&self, name: &str, of: &str) -> bool {
        self.0.iter().filter(|computer| computer.name != of).any(|computer| computer.projects().any(|ws| alike(&computer.name_of(&ws.root).unwrap_or_default(), name)))
    }
}

impl<'a> Computer<'a> {
    pub fn off(&self) -> bool {
        self.link == Link::Off
    }

    /// Its Moonship starts work in its projects, and makes, brings and opens
    /// none: of before 0.50.
    pub fn older(&self) -> bool {
        self.bar.projects.ready && !self.bar.projects.offers.begins
    }

    pub fn places(&self) -> Option<&'a Places> {
        self.heard?.places.as_ref()
    }

    pub fn repositories(&self) -> Option<&'a Repositories> {
        self.heard?.repositories.as_ref()
    }

    /// Its projects, each by the row of its own folder.
    pub fn projects(&self) -> impl Iterator<Item = &'a Workspace> + use<'a> {
        self.bar.projects.mains()
    }

    pub fn home(&self) -> Option<String> {
        if let Some(places) = self.places() {
            return Some(places.home.clone());
        }
        self.bar.home_there()
    }

    /// Where its projects go: what it says itself, and until then the folder
    /// most of them are in, as it will find out too.
    pub fn usual(&self) -> Option<String> {
        if let Some(places) = self.places() {
            return Some(places.usual.clone());
        }
        let default = joined(&self.home()?, "Developer");
        let mut beside: BTreeMap<&str, usize> = BTreeMap::new();
        for ws in self.projects() {
            *beside.entry(above(&ws.root)).or_default() += 1;
        }
        let most = beside.into_iter().min_by_key(|(above, count)| (Reverse(*count), *above != default));
        Some(most.map_or(default, |(above, _)| above.to_owned()))
    }

    /// Whether a folder there is for files of all kinds and never a project:
    /// the home folder with what it has of itself and all around it, and the
    /// one projects go to.
    pub fn everyday(&self, folder: &str) -> bool {
        let Some(home) = self.home().filter(|home| !home.is_empty()) else { return false };
        let around = home.strip_prefix(folder.trim_end_matches('/')).is_some_and(|tail| tail.is_empty() || tail.starts_with('/'));
        around || ["Desktop", "Documents", "Downloads"].iter().any(|name| folder == joined(&home, name)) || self.usual().as_deref() == Some(folder)
    }

    /// A folder as it is read: from the home folder where it is in that.
    pub fn short(&self, folder: &str) -> String {
        let home = self.home().filter(|home| !home.is_empty());
        let tail = home.as_deref().and_then(|home| folder.strip_prefix(home)).filter(|tail| tail.is_empty() || tail.starts_with('/'));
        tail.map_or_else(|| folder.to_owned(), |tail| format!("~{tail}"))
    }

    /// The same the other way around: none for a `~` where the home folder is
    /// not known.
    pub fn whole(&self, written: &str) -> Option<String> {
        match written.strip_prefix('~') {
            Some(tail) if tail.is_empty() || tail.starts_with('/') => Some(format!("{}{tail}", self.home()?)),
            _ => Some(written.to_owned()),
        }
    }

    pub fn row(&self, root: &str) -> Option<&'a Workspace> {
        self.bar.projects.main(root)
    }

    /// What a project is called there. Of two of one name the list says the
    /// folder before it too, which the page has a line for.
    pub fn name_of(&self, root: &str) -> Option<String> {
        self.row(root).map(|ws| {
            let told = ws.project.contains('/') && ws.root.ends_with(ws.project.as_str());
            self.bar.called(&ws.root, if told { leaf(&ws.root) } else { &ws.project })
        })
    }

    /// What is said where a sign-in to GitHub would be offered and it has not
    /// the program that does it.
    pub fn needs_gh(&self) -> Option<String> {
        self.places().filter(|places| places.github.is_none()).map(|_| format!("Install GitHub CLI (gh) on {} to see your repositories.", amid(&self.called)))
    }

    pub fn branch_of(&self, folder: &str) -> Option<String> {
        self.row(folder).map(|ws| ws.branch.clone())
    }

    pub fn has_git(&self, root: &str) -> bool {
        self.row(root).is_some_and(Workspace::has_git)
    }

    /// Whether a project's folder is not there any more.
    pub fn gone(&self, root: &str) -> bool {
        self.bar.projects.missing.contains(root)
    }

    pub fn arrives(&self, id: &str) -> Option<&'a Arriving> {
        self.bar.projects.offers.arrives(id)
    }

    /// What is on its way there from a repository.
    pub fn arrives_from(&self, origin: &str) -> Option<&'a Arriving> {
        self.bar.projects.offers.arriving.iter().find(|one| address::same(&one.address, origin))
    }

    /// The repository of a project or a folder there: none where it was never
    /// published, or its computer does not tell.
    pub fn site_of(&self, folder: &str) -> Option<Site> {
        let origin = match self.bar.projects.offers.origin(folder) {
            Some(origin) => &origin.origin,
            None => &self.found(folder)?.origin,
        };
        site(origin)
    }

    /// A folder it told that is no project.
    pub fn found(&self, folder: &str) -> Option<&'a Found> {
        self.folders().find(|found| alike(&found.folder, folder))
    }

    /// The folders it told that are in no list: one that was added since it
    /// was asked is a project now.
    pub fn folders(&self) -> impl Iterator<Item = &'a Found> + use<'a> {
        let (places, projects) = (self.places(), &self.bar.projects);
        let listed: std::collections::HashSet<String> = projects.saved().flat_map(|ws| [&ws.root, &ws.folder]).chain(projects.offers.arriving.iter().map(|one| &one.folder)).map(|folder| folder.to_lowercase()).collect();
        places.into_iter().flat_map(|places| &places.folders).filter(move |found| !listed.contains(&found.folder.to_lowercase()))
    }

    /// What stands at a folder there, as far as it told: a project, the work
    /// of one, or a folder.
    pub fn taken(&self, folder: &str) -> Option<Spot> {
        let projects = &self.bar.projects;
        let listed = projects.saved().find(|ws| alike(&ws.folder, folder) || alike(&ws.root, folder)).map(|ws| Spot::Project(ws.root.clone()));
        // One that came to nothing holds no folder.
        let comes = || projects.offers.arriving.iter().find(|one| one.stage != Stage::Failed && alike(&one.folder, folder)).map(|one| Spot::Folder(one.folder.clone()));
        listed.or_else(comes).or_else(|| self.found(folder).map(|found| Spot::Folder(found.folder.clone())))
    }

    /// What it has of a repository: one whose own address that is. More than
    /// one where it was cloned twice; its projects first.
    pub fn have(&self, origin: &str) -> Vec<Spot> {
        let offers = &self.bar.projects.offers;
        let listed = self.projects().filter(|ws| offers.origin(&ws.root).is_some_and(|own| address::same(&own.origin, origin)));
        let found = self.folders().filter(|found| address::same(&found.origin, origin));
        listed.map(|ws| Spot::Project(ws.root.clone())).chain(found.map(|found| Spot::Folder(found.folder.clone()))).collect()
    }

    /// Those that know a repository only beside their own: forks of it. Each
    /// with whose it is.
    pub fn forks(&self, origin: &str) -> Vec<(Spot, Site)> {
        let offers = &self.bar.projects.offers;
        let knows = |own: &str, remotes: &[String]| !address::same(own, origin) && remotes.iter().any(|remote| address::same(remote, origin));
        let listed = self.projects().filter_map(|ws| Some((ws, offers.origin(&ws.root)?))).filter(|(_, own)| knows(&own.origin, &own.remotes));
        let found = self.folders().filter(|found| knows(&found.origin, &found.remotes));
        listed.filter_map(|(ws, own)| Some((Spot::Project(ws.root.clone()), site(&own.origin)?))).chain(found.filter_map(|found| Some((Spot::Folder(found.folder.clone()), site(&found.origin)?)))).collect()
    }

    /// What it has under a name alone, whoever's that is: all a new project
    /// asks about.
    pub fn of_name(&self, name: &str, folder: &str) -> Option<Spot> {
        let listed = self.projects().find(|ws| alike(leaf(&ws.root), folder) || self.name_of(&ws.root).is_some_and(|known| alike(&known, name)));
        let found = || self.folders().find(|found| alike(leaf(&found.folder), folder)).map(|found| Spot::Folder(found.folder.clone()));
        listed.map(|ws| Spot::Project(ws.root.clone())).or_else(found)
    }
}

impl Spot {
    pub fn folder(&self) -> &str {
        match self {
            Spot::Project(folder) | Spot::Folder(folder) => folder,
        }
    }
}

/// Computers made up for the tests of the page: what each has in its list,
/// and what it answered of its places.
#[cfg(test)]
pub(crate) mod made {
    use super::*;
    use crate::app::{new_work::told::{Places, Repositories}, projects, sidebar::Shared};

    pub struct Made {
        pub name: &'static str,
        pub called: &'static str,
        pub link: Link,
        pub route: Connection,
        pub bar: Bar,
        pub heard: Heard,
        home: &'static str,
        usual: &'static str,
        rows: Vec<String>,
        folders: Vec<String>,
        arriving: Vec<String>,
        git: bool,
        github: &'static str,
        gh: bool,
        begins: bool,
    }

    impl Made {
        pub fn new(name: &'static str, called: &'static str, home: &'static str, usual: &'static str) -> Self {
            let route = if name == "local" { Connection::default() } else { Connection::new(Some(crate::bridge::Destination::other(name)), true) };
            let mut made = Self { name, called, link: Link::There, route, bar: Bar::new(Shared::default()), heard: Heard::default(), home, usual, rows: vec![], folders: vec![], arriving: vec![], git: true, github: "ada", gh: true, begins: true };
            made.bar.away = true;
            made.tell();
            made
        }

        /// A project of its list, in its usual folder unless `at` is a whole
        /// way; `origin` as `owner/name`, of GitHub, or none.
        pub fn project(mut self, at: &str, branch: &str, origin: &str) -> Self {
            self.add(at, branch, origin, "");
            self
        }

        pub fn add(&mut self, at: &str, branch: &str, origin: &str, more: &str) {
            let folder = self.whole(at);
            let name = leaf(&folder).to_owned();
            let origin = match origin.split('/').count() {
                0 | 1 => String::new(),
                2 => format!(r#","origin":"github.com/{origin}""#),
                _ => format!(r#","origin":"{origin}""#),
            };
            let id = format!("{}-{}", self.name, self.rows.len());
            self.rows.push(format!(r#"{{"id":"{id}","project":"{name}","root":"{folder}","name":"{name}","folder":"{folder}","git":{},"branch":"{branch}","terminals":[]{origin}{more}}}"#, !branch.is_empty()));
            self.tell();
        }

        pub fn folder(mut self, at: &str, origin: &str) -> Self {
            let folder = self.whole(at);
            let origin = if origin.is_empty() { String::new() } else { format!(r#","origin":"github.com/{origin}""#) };
            self.folders.push(format!(r#"{{"folder":"{folder}"{origin},"git":true,"agents":["claude"],"last":10}}"#));
            self.tell();
            self
        }

        pub fn arrives(&mut self, id: &str, at: &str, origin: &str, state: &str, terminal: Option<u32>) {
            let (folder, terminal) = (self.whole(at), terminal.map_or(String::new(), |id| format!(r#","terminal":{id}"#)));
            let state = match state {
                "failed" => r#""failed","why":"github.com did not answer.","detail":"fatal: could not read""#.to_owned(),
                "stopped" => r#""failed","stopped":true"#.to_owned(),
                "unsent" => r#""failed","why":"github.com did not answer.","words":true"#.to_owned(),
                state => format!(r#""{state}""#),
            };
            self.arriving.push(format!(r#"{{"id":"{id}","key":"k","folder":"{folder}","title":"{}","address":"github.com/{origin}","state":{state},"since":99{terminal}}}"#, leaf(at)));
            self.tell();
        }

        /// When a person wrote in one of its projects last.
        pub fn wrote(&mut self, at: &str, when: u64) {
            let folder = self.whole(at);
            self.bar.tell_wrote(&folder, when);
        }

        /// What was on its way is not any more.
        pub fn goes(&mut self, id: &str) {
            self.arriving.retain(|one| !one.contains(&format!(r#""id":"{id}""#)));
            self.tell();
        }

        /// What was on its way is there.
        pub fn came(&mut self, id: &str, at: &str, origin: &str) {
            self.arriving.clear();
            let folder = self.whole(at);
            let name = leaf(&folder).to_owned();
            self.rows.push(format!(r#"{{"id":"{id}","project":"{name}","root":"{folder}","name":"{name}","folder":"{folder}","git":true,"branch":"main","terminals":[],"origin":"github.com/{origin}"}}"#));
            self.tell();
        }

        pub fn without_git(mut self) -> Self {
            self.git = false;
            self.tell();
            self
        }

        pub fn signed_out(mut self) -> Self {
            self.github = "";
            self.tell();
            self
        }

        /// It has no `gh`: it tells of no account, signed in or not.
        pub fn without_gh(mut self) -> Self {
            self.gh = false;
            self.github = "";
            self.tell();
            self
        }

        pub fn of_before(mut self) -> Self {
            self.begins = false;
            self.tell();
            self
        }

        pub fn whole(&self, at: &str) -> String {
            if at.starts_with('/') { at.to_owned() } else { format!("{}/{at}", self.usual) }
        }

        fn tell(&mut self) {
            let begins = if self.begins { r#","begin":1,"turns":1"# } else { "" };
            self.bar.projects = projects::listed_as(&format!(r#"{{"version":1,"agents":["claude"],"tempProjects":true,"workspaces":[{}],"coming":[{}]{begins}}}"#, self.rows.join(","), self.arriving.join(",")));
            let general = ["Downloads", "Desktop"].map(|name| format!(r#""{}/{name}""#, self.home)).join(",");
            let github = if self.gh { format!(r#","github":"{}""#, self.github) } else { String::new() };
            self.heard.places = Places::read(&format!(r#"{{"version":1,"home":"{}","usual":"{}","usualThere":true,"last":[],"general":["{}",{general}],"git":{},"gitInstall":"xcode-select --install"{github},"folders":[{}]}}"#, self.home, self.usual, self.usual, self.git, self.folders.join(",")));
            self.heard.repositories = (!self.github.is_empty()).then(|| Repositories::read(r#"{"version":1,"login":"ada","repositories":[{"name":"ada/envelope","private":false},{"name":"ada/homebrew","private":false},{"name":"ada/super-zarta","private":true},{"name":"ada/keeper","private":false},{"name":"ada/pg-flash","private":false}]}"#).unwrap());
        }
    }

    pub fn world(all: &[Made]) -> World<'_> {
        World(all.iter().map(|made| Computer { name: made.name, called: made.called.to_owned(), link: made.link, route: made.route.clone(), bar: &made.bar, heard: Some(&made.heard) }).collect())
    }

    /// Four computers, as somebody has them.
    pub fn four() -> Vec<Made> {
        vec![
            Made::new("local", "This Mac", "/Users/ada", "/Users/ada/Developer")
                .project("orbit", "main", "ada/orbit")
                .project("atlas", "flight", "ada/atlas")
                .project("recipes", "", "")
                .project("harbor", "main", "ada/harbor")
                .folder("openzip", "ada/openzip")
                .folder("clipboard", "")
                .folder("kalp", "ada/kalp"),
            Made::new("workbench", "workbench", "/home/ada", "/home/ada/Developer").project("envelope", "cloud", "ada/envelope").project("harbor", "main", "ada/harbor").folder("openzip", "ada/openzip").folder("keeper", "ada/keeper"),
            Made::new("attic", "attic", "/home/ada", "/home/ada/Developer").project("harbor", "main", "ada/harbor").project("site", "main", "ada/site"),
            Made::new("mini", "mini", "/Users/ada", "/Users/ada/Projects").project("Screens", "main", "ada/screens"),
        ]
    }

    /// One computer alone.
    pub fn one() -> Vec<Made> {
        four().into_iter().take(1).collect()
    }
}
