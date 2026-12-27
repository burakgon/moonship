//! The one list of the page: the projects of all computers, folders that are
//! no project yet and repositories on one's GitHub, looked up in what was
//! fetched before, so that what is typed goes nowhere. Under it what is there
//! always: a folder to open, a repository to clone, and a new project once
//! nothing was found.
use super::{Aim, Do, Kind, On, Repo, above, alike, leaf, world::{Computer, Link, Spot, World, amid}};
use crate::app::{icons::Icon, menus::Command, projects::Workspace, search::fold, shortcuts, text_field::TextField};
use crate::projects::address;

/// How much of it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Within {
    #[default]
    All,
    /// Repositories alone: Clone Repository….
    Repositories,
    /// The computers a folder can be opened on.
    Computers,
}

/// What stands at the start of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Face {
    Tile(String, usize),
    Icon(Icon),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// What it has in common with those after it, said over the first.
    pub group: String,
    pub does: Do,
    pub face: Face,
    /// The owner of a repository, before its name.
    pub owner: String,
    pub name: String,
    /// The computer it is on, where that has to be said.
    pub computer: String,
    pub end: String,
    pub tick: bool,
    /// It is told and cannot be chosen.
    pub off: bool,
}

/// The list while it is open.
#[derive(Clone, Debug, Default)]
pub struct Finder {
    pub(in crate::app) text: TextField,
    pub within: Within,
    /// The row the keys are on, of those of the list and then its foot: none
    /// where nothing was found, so that Return makes nothing by itself.
    pub at: Option<usize>,
    /// What GitHub itself found for some words, inside Clone Repository….
    pub found: Option<(String, Vec<super::told::Repository>)>,
}

const FOLDERS: &str = "Folders not in your projects";
const OFF: &str = "Not connected";

fn row(does: Do, face: Face, name: impl Into<String>) -> Row {
    Row { group: String::new(), does, face, owner: String::new(), name: name.into(), computer: String::new(), end: String::new(), tick: false, off: false }
}

impl Row {
    fn end(mut self, end: impl Into<String>) -> Self {
        self.end = end.into();
        self
    }

    fn group(mut self, group: impl Into<String>) -> Self {
        self.group = group.into();
        self
    }
}

impl Finder {
    pub fn new(within: Within, text: &str) -> Self {
        Self { text: TextField::new(text.to_owned(), true), within, at: Some(0), found: None }
    }

    fn typed(&self) -> &str {
        self.text.value.trim()
    }

    /// Whether each word that was typed is in `text`.
    fn hits(&self, text: &str) -> bool {
        let text = fold(text);
        fold(self.typed()).split_whitespace().all(|word| text.contains(word))
    }

    /// The rows, without those of the foot.
    pub fn rows(&self, aim: &Aim, world: &World<'_>) -> Vec<Row> {
        if aim.turn.is_some() {
            return self.of_a_turn(aim, world);
        }
        if self.within == Within::Computers {
            return self.computers(world);
        }
        if let Some(site) = address::pasted(self.typed()) {
            let repo = Repo { typed: self.typed().to_owned(), site };
            let face = Face::Icon(Icon::Bring);
            let (owner, name, server) = (format!("{}/", repo.site.owner), repo.site.name.clone(), repo.site.server.clone());
            return vec![Row { owner, ..row(Do::Repository(Box::new(repo)), face, name).end(server).group("A repository’s address") }];
        }
        let mut rows = Vec::new();
        if self.within == Within::All {
            self.projects(aim, world, &world.0, &mut rows);
            if !self.typed().is_empty() || rows.is_empty() {
                self.folders(world, &world.0, &mut rows);
            }
        }
        if self.within == Within::Repositories || !self.typed().is_empty() {
            self.repositories(aim, world, &mut rows);
        }
        rows
    }

    /// Where a conversation can go on: it stays on its computer, so only
    /// what is there, and what is there already.
    fn of_a_turn(&self, aim: &Aim, world: &World<'_>) -> Vec<Row> {
        let Some(there) = world.0.iter().position(|there| there.name == aim.at) else { return vec![] };
        let only = &world.0[there..=there];
        let mut rows = Vec::new();
        self.projects(aim, world, only, &mut rows);
        rows.retain(|row| !matches!(row.does, Do::Arriving(..)));
        let group = if world.many() { format!("Your projects on {}", amid(&only[0].called)) } else { "Your projects".to_owned() };
        rows.iter_mut().for_each(|row| row.group.clone_from(&group));
        if !self.typed().is_empty() || rows.is_empty() {
            self.folders(world, only, &mut rows);
        }
        rows.iter_mut().for_each(|row| row.computer.clear());
        rows
    }

    /// What is said under it then, where there are several computers.
    pub fn stays(aim: &Aim, world: &World<'_>) -> Option<String> {
        (aim.turn.is_some() && world.many()).then(|| format!("A conversation stays on its computer, so only {} is here.", amid(world.called(&aim.at))))
    }

    fn computers(&self, world: &World<'_>) -> Vec<Row> {
        let one = |computer: &Computer<'_>| {
            let end = match computer.link {
                Link::There if computer.name == "local" => open_key(),
                Link::There => String::new(),
                Link::Connecting => "Connecting…".to_owned(),
                Link::Off => OFF.to_owned(),
            };
            Row { off: computer.link != Link::There, ..row(Do::OpenFolder(computer.name.to_owned()), Face::Icon(Icon::Monitor), computer.called.clone()).end(end).group("Open Folder on") }
        };
        world.0.iter().map(one).filter(|row| self.hits(&row.name)).collect()
    }

    /// The projects of `among`, by when a person last wrote in each.
    fn projects(&self, aim: &Aim, world: &World<'_>, among: &[Computer<'_>], rows: &mut Vec<Row>) {
        let mut all: Vec<(u64, Row)> = Vec::new();
        for there in among {
            for one in &there.bar.projects.offers.arriving {
                if self.hits(&format!("{} {}", one.title, there.called)) {
                    let computer = if world.many() && there.name != "local" { there.called.clone() } else { String::new() };
                    let tile = there.bar.tile(&one.folder, &one.title);
                    let (does, tick) = (Do::Arriving(there.name.to_owned(), one.id.clone()), aim.kind == Kind::Existing && aim.at == there.name && aim.on == On::Arriving(one.id.clone()));
                    let end = if one.stage == crate::app::projects::Stage::Failed { "Not cloned" } else { "Cloning…" };
                    all.push((one.since, Row { computer, tick, ..row(does, Face::Tile(tile.0, tile.1), one.title.clone()).end(end) }));
                }
            }
            for ws in there.projects() {
                let name = there.name_of(&ws.root).unwrap_or_default();
                let archived = there.bar.projects.archived(&ws.root);
                if archived && self.typed().is_empty() || !self.hits(&format!("{name} {}", there.called)) {
                    continue;
                }
                let far = there.name != "local" || world.twins(&name, there.name);
                let computer = if world.many() && far { there.called.clone() } else { String::new() };
                let end = match there.link {
                    Link::Off => OFF.to_owned(),
                    Link::Connecting => "Connecting…".to_owned(),
                    _ if archived => "Archived".to_owned(),
                    _ => near(there, ws, &name),
                };
                let tile = there.bar.tile(&ws.root, &ws.project);
                let tick = aim.kind == Kind::Existing && aim.at == there.name && aim.on == On::Project(ws.root.clone());
                all.push((there.bar.written_in(&ws.root), Row { computer, tick, ..row(Do::Project(there.name.to_owned(), ws.root.clone()), Face::Tile(tile.0, tile.1), name).end(end) }));
            }
        }
        all.sort_by_key(|(wrote, _)| std::cmp::Reverse(*wrote));
        rows.extend(all.into_iter().map(|(_, row)| row));
    }

    fn folders(&self, world: &World<'_>, among: &[Computer<'_>], rows: &mut Vec<Row>) {
        for there in among.iter().filter(|there| there.link == Link::There) {
            for found in there.folders() {
                let name = leaf(&found.folder);
                if !self.hits(&format!("{name} {}", there.called)) {
                    continue;
                }
                // This one's own folder is told apart only from one of its
                // name elsewhere.
                let twin = || world.0.iter().filter(|other| other.name != there.name).any(|other| other.folders().any(|found| alike(leaf(&found.folder), name)) || other.of_name(name, name).is_some());
                let computer = if world.many() && (there.name != "local" || twin()) { there.called.clone() } else { String::new() };
                rows.push(Row { computer, ..row(Do::Folder(there.name.to_owned(), found.folder.clone()), Face::Icon(Icon::Folder), name).end(there.short(above(&found.folder))).group(FOLDERS) });
            }
        }
    }

    /// One's repositories that are not on the computer that is chosen: those
    /// of the list fetched before, then what GitHub itself found.
    fn repositories(&self, aim: &Aim, world: &World<'_>, rows: &mut Vec<Row>) {
        let Some(there) = world.find(&aim.at) else { return };
        // The list of one computer's account does for all of them.
        let own = there.repositories().or_else(|| world.0.iter().find_map(Computer::repositories));
        let own: Vec<_> = own.map(|own| own.all.iter().filter(|one| self.hits(&one.name)).collect()).unwrap_or_default();
        let more = self.found.iter().filter(|(words, _)| words == self.typed()).flat_map(|(_, all)| all);
        let more: Vec<_> = more.filter(|one| !own.iter().any(|known| alike(&known.name, &one.name))).collect();
        for (one, group) in own.into_iter().map(|one| (one, format!("On your GitHub, not on {}", amid(&there.called)))).chain(more.into_iter().map(|one| (one, "On GitHub".to_owned()))) {
            let Some(site) = address::sought(&one.name) else { continue };
            let origin = site.origin();
            if !there.have(&origin).is_empty() || there.arrives_from(&origin).is_some() {
                continue;
            }
            let on: Vec<&str> = world.0.iter().filter(|other| other.name != there.name && !other.have(&origin).is_empty()).map(|other| other.called.as_str()).collect();
            let end = match on.as_slice() {
                [] if one.private => "Private".to_owned(),
                [] => "Public".to_owned(),
                [one] => format!("On {one}"),
                [one, more @ ..] => format!("On {one} and {} more", more.len()),
            };
            let (owner, name) = (format!("{}/", site.owner), site.name.clone());
            rows.push(Row { owner, ..row(Do::Repository(Box::new(Repo { site, typed: String::new() })), Face::Icon(Icon::Bring), name).end(end).group(group) });
        }
    }

    /// What stands under the list always.
    pub fn foot(&self, aim: &Aim, world: &World<'_>, rows: &[Row]) -> Vec<Row> {
        let typed = self.typed();
        if aim.turn.is_some() {
            return vec![row(Do::OpenFolder(aim.at.clone()), Face::Icon(Icon::Folder), "Open Folder…")];
        }
        let mut foot = Vec::new();
        if rows.is_empty() && self.within == Within::All {
            if typed.is_empty() {
                foot.push(row(Do::Kind(Kind::New), Face::Icon(Icon::Plus), "New Project…"));
            } else {
                foot.push(row(Do::Named(typed.to_owned()), Face::Icon(Icon::Plus), format!("New Project “{typed}”…")));
            }
        }
        if self.within == Within::Repositories && self.signed_out(aim, world) {
            foot.push(row(Do::SignIn, Face::Icon(Icon::Browser), "Sign In to GitHub…"));
        }
        if self.within == Within::All {
            let (open, end) = if world.many() { (Do::Open(Within::Computers), String::new()) } else { (Do::OpenFolder(aim.at.clone()), open_key()) };
            foot.push(row(open, Face::Icon(Icon::Folder), "Open Folder…").end(end));
            foot.push(row(Do::Open(Within::Repositories), Face::Icon(Icon::Bring), "Clone Repository…"));
        } else {
            foot.push(row(Do::Open(Within::All), Face::Icon(Icon::Left), "All Projects"));
        }
        foot
    }

    /// Whether nobody is signed in to GitHub on the computer that is chosen,
    /// which has the program for it.
    fn signed_out(&self, aim: &Aim, world: &World<'_>) -> bool {
        world.find(&aim.at).and_then(Computer::places).is_some_and(|places| places.github.as_deref() == Some(""))
    }

    /// What is said in the place of rows: that nothing was found, with what
    /// could not be asked; or that an address will do.
    pub fn nothing(&self, aim: &Aim, world: &World<'_>, rows: &[Row]) -> Option<String> {
        if !rows.is_empty() {
            return None;
        }
        // Without that program there is nothing to sign in with.
        let program = world.find(&aim.at).filter(|_| self.within == Within::Repositories).and_then(Computer::needs_gh);
        if self.typed().is_empty() {
            let more = match program {
                Some(says) => says,
                None if self.within == Within::Repositories && self.signed_out(aim, world) => "Your own repositories are listed here once you sign in to GitHub.".to_owned(),
                None => return None,
            };
            return Some(format!("Paste a repository’s address. {more}"));
        }
        let silent = if aim.turn.is_some() { vec![] } else { world.silent() };
        let silent = match silent.split_last() {
            None => String::new(),
            Some((one, [])) => format!(" {one} is not connected."),
            Some((last, more)) => format!(" {} and {last} are not connected.", more.join(", ")),
        };
        let program = program.map(|says| format!(" {says}")).unwrap_or_default();
        Some(format!("Nothing found for “{}”.{silent}{program}", self.typed()))
    }

    pub fn hint(&self, aim: &Aim, world: &World<'_>) -> String {
        match self.within {
            _ if aim.turn.is_some() && world.many() => format!("Find a project or a folder on {}", amid(world.called(&aim.at))),
            _ if aim.turn.is_some() => "Find a project or a folder".to_owned(),
            Within::All => "Find a project, a folder or a repository".to_owned(),
            Within::Repositories => "Find a repository, or paste an address".to_owned(),
            Within::Computers => "Which computer?".to_owned(),
        }
    }
}

/// The menu of the folder one that is made goes into: where projects go on
/// its computer, the last ones, and another; and for a repository a copy
/// that is there already.
pub fn ways(aim: &Aim, world: &World<'_>) -> (Vec<Row>, Vec<Row>) {
    let Some(there) = world.find(&aim.at) else { return Default::default() };
    let parent = aim.parent(world);
    let mut all: Vec<String> = there.usual().into_iter().collect();
    for more in parent.iter().chain(there.places().into_iter().flat_map(|places| &places.last)) {
        if !all.iter().any(|known| alike(known, more)) {
            all.push(more.clone());
        }
    }
    let one = |folder: String| Row { tick: parent.as_ref() == Some(&folder), ..row(Do::PutIn(folder.clone()), Face::Icon(Icon::Folder), there.short(&folder)).group("Put it in") };
    let mut rows: Vec<Row> = all.into_iter().take(5).map(one).collect();
    rows.push(row(Do::AnotherPlace, Face::Icon(Icon::Folder), "Another Folder…"));
    let foot = if aim.kind == Kind::Existing { vec![row(Do::ItIsThere, Face::Icon(Icon::Search), "It Is There Already…")] } else { vec![] };
    (rows, foot)
}

/// The folders work without a project is offered in beside the home folder:
/// the one with one's projects, then Downloads and the others, those that
/// its computer told are there.
pub fn general(aim: &Aim, world: &World<'_>) -> Vec<Row> {
    let Some((there, places)) = world.find(&aim.at).and_then(|there| Some((there, there.places()?))) else { return vec![] };
    let all = places.general.iter().filter(|folder| !alike(folder, &places.home));
    all.take(5).map(|folder| Row { tick: aim.folder == *folder, ..row(Do::Loose(folder.clone()), Face::Icon(Icon::Folder), there.short(folder)) }).collect()
}

/// The same in a sentence, before one of them is chosen.
pub fn elsewhere(there: &Computer<'_>) -> String {
    let home = there.home().unwrap_or_default();
    let usual = there.usual().filter(|usual| !alike(usual, &home) && there.places().is_none_or(|places| places.usual_there));
    let downloads = there.places().is_none_or(|places| places.general.iter().any(|folder| leaf(folder) == "Downloads"));
    match (usual.map(|usual| there.short(&usual)), downloads) {
        (Some(usual), true) => format!("{usual}, Downloads or any other"),
        (Some(usual), false) => format!("{usual} or any other"),
        (None, true) => "Downloads or any other".to_owned(),
        (None, false) => format!("Any folder on {}", amid(&there.called)),
    }
}

/// The folder of a project, where another of its name is on the same computer.
fn near(there: &Computer<'_>, ws: &Workspace, name: &str) -> String {
    let twin = there.projects().any(|other| other.root != ws.root && there.name_of(&other.root).is_some_and(|other| alike(&other, name)));
    if twin { there.short(above(&ws.root)) } else { String::new() }
}

/// The key that opens a folder of this computer from anywhere, as it is given
/// now.
pub fn open_key() -> String {
    shortcuts::label(Command::OpenFolder)
}

/// A computer in the menu of them: what choosing it means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub computer: String,
    pub called: String,
    pub says: String,
    pub does: Do,
    pub tick: bool,
    pub off: bool,
    /// Where it has more than one that could be meant: each by its folder.
    pub several: Vec<(String, Do)>,
}

fn goes(computer: &str, spot: &Spot) -> Do {
    match spot {
        Spot::Project(root) => Do::Project(computer.to_owned(), root.clone()),
        Spot::Folder(folder) => Do::Folder(computer.to_owned(), folder.clone()),
    }
}

/// The rows of the computers' menu.
pub fn places(aim: &Aim, world: &World<'_>) -> Vec<Place> {
    let origin = match (&aim.on, world.find(&aim.at)) {
        (On::Repository(repo), _) => Some(repo.origin()),
        (On::Project(root) | On::Folder(root), Some(there)) => there.site_of(root).map(|site| site.origin()),
        (On::Arriving(id), Some(there)) => there.arrives(id).map(|one| one.address.clone()),
        _ => None,
    };
    let about = aim.kind == Kind::Existing && aim.on != On::Nothing;
    let one = |there: &Computer<'_>| {
        let mine = there.name == aim.at;
        let alone = Place { computer: there.name.to_owned(), called: there.called.clone(), says: String::new(), does: Do::Computer(there.name.to_owned()), tick: mine, off: false, several: vec![] };
        if there.off() {
            return Place { says: OFF.to_owned(), off: true, ..alone };
        }
        if !about {
            let says = if aim.kind == Kind::New { there.usual().map(|usual| there.short(&usual)).unwrap_or_default() } else { String::new() };
            return Place { says, ..alone };
        }
        if mine && let On::Project(folder) | On::Folder(folder) = &aim.on {
            return Place { says: there.short(folder), ..alone };
        }
        if let On::Lost(lost) = &aim.on
            && lost.computer == there.name
        {
            return Place { says: there.short(&lost.root), does: Do::CloneTo(there.name.to_owned()), ..alone };
        }
        let have = origin.as_deref().map(|origin| there.have(origin)).unwrap_or_default();
        if let Some(spot) = have.first() {
            return Place { says: there.short(spot.folder()), does: goes(there.name, spot), tick: false, ..alone };
        }
        let forks = origin.as_deref().map(|origin| there.forks(origin)).unwrap_or_default();
        let whose = |spot: &Spot, site: &address::Place| format!("{}, from {}/{}", there.short(spot.folder()), site.owner, site.name);
        match forks.as_slice() {
            [(spot, site)] if !mine => return Place { says: whose(spot, site), does: goes(there.name, spot), ..alone },
            [_, _, ..] if !mine => {
                let several = forks.iter().map(|(spot, site)| (whose(spot, site), goes(there.name, spot))).chain([("Clone It There".to_owned(), Do::CloneTo(there.name.to_owned()))]).collect();
                return Place { says: format!("{} forks of it", forks.len()), several, ..alone };
            }
            _ => {}
        }
        let says = match (origin.is_some(), mine) {
            (true, true) => "Will be cloned there",
            (true, false) => "Not found there, will be cloned",
            _ => "Not found there",
        };
        Place { says: says.to_owned(), does: if mine { Do::Computer(there.name.to_owned()) } else { Do::CloneTo(there.name.to_owned()) }, ..alone }
    };
    world.0.iter().map(one).collect()
}
