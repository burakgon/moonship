//! What has no project goes to one as a person asks for it (0.50): a
//! conversation, as a chat or in its agent's own program, or a shell with the
//! folder it stands in. This is the worker's side: it finds out how that
//! stands, makes what is to be made, and takes it away again where the agent
//! does not get there. First comes the question of trust, then the agent takes
//! the conversation up in its new folder, and only then the Core's list is
//! another (`core::turn`): with a no, or where any of it fails, all is as it
//! was.
use super::general::General;
use super::places::{Listed, Taken, named};
use super::tools::tilde;
use super::turn::{Goes, How, Look, Of, Own, To, Turned};
use super::{UNKNOWN, checkout, creation, deletion, exchange, granted_here, settings};
use crate::chat::js::J;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long one takes at most to go or to come back.
pub(super) const TAKES: Duration = Duration::from_secs(60);

const USE: &str = "Use turn-look TERMINAL, turn TERMINAL KEY WHERE or turn-undo TERMINAL.";
const IN_ONE: &str = "It is in a project already.";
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
        Ok(Self { told, kind })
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

    /// What came of the same press before.
    fn went_by(&self, key: &str) -> Option<Turned> {
        let went = self.told.get("went").filter(|went| went.str("key") == Some(key))?;
        let others = went.arr("was").iter().filter_map(|one| one.num("terminal")).map(|one| one as u32).filter(|one| *one != self.terminal());
        Some(Turned { asks: false, terminal: self.terminal(), id: went.str("row").unwrap_or_default().to_owned(), with: others.collect() })
    }
}

/// The projects of this computer and the folders for files of all kinds.
struct Places {
    listed: Listed,
    general: General,
}

impl Places {
    fn read(core: &mut UnixStream) -> Result<Self, String> {
        let listed = Listed::read(core)?;
        let general = General::here(listed.projects()).ok_or(super::CHECK)?;
        Ok(Self { listed, general })
    }

    /// Whether `folder` is one for files of all kinds, which is no project's.
    fn general(&self, folder: &Path) -> bool {
        self.general.has(folder)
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
    stands.without()?;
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
        Kind::Chat | Kind::Agent => return Err(UNKNOWN.into()),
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
    let stands = Stands::of(core, id)?;
    if let Some(turned) = stands.went_by(key) {
        return Ok(turned);
    }
    stands.without()?;
    let places = Places::read(core)?;
    let now = stands.folder();
    let goal = Goal::of(core, &to, &now, &places)?;
    match stands.kind {
        Kind::Shell => {
            // Where it stands is all there is of it.
            if !goal.there(&now) {
                return Err("A shell goes to the project of the folder it stands in, and to no other.".into());
            }
            let plan = Plan { folder: now, stays: true, ..Plan::of(goal) };
            gone(core, &stands, key, &plan)
        }
        Kind::Chat | Kind::Agent => Err(UNKNOWN.into()),
    }
}

/// Has the Core put it there, once its agent is.
fn gone(core: &mut UnixStream, stands: &Stands, key: &str, plan: &Plan) -> Result<Turned, String> {
    let told = exchange(core, false, &["turn-moves", &stands.terminal().to_string(), key, &plan.json().text()])?;
    let told = J::parse(&told).ok_or(super::CHECK)?;
    let id = told.str("id").ok_or(super::CHECK)?.to_owned();
    plan.settled(core);
    Ok(Turned { asks: false, terminal: stands.terminal(), id, with: told.arr("with").iter().filter_map(J::as_num).map(|one| one as u32).collect() })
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
    /// It was made for this: a folder, with what it is called where that is
    /// spelled otherwise.
    pub new: bool,
    pub title: String,
    /// Its agent is where it was.
    pub stays: bool,
}

impl Plan {
    /// To where nothing is to be made.
    fn of(goal: Goal) -> Self {
        match goal {
            Goal::Row { id, folder } => Self { folder, row: Some(id), ..Self::default() },
            Goal::Exactly { folder } => Self { folder, ..Self::default() },
            Goal::New { folder, title } => Self { folder: folder.to_string_lossy().into_owned(), new: true, title, ..Self::default() },
            Goal::Branch { .. } => Self::default(),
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

    /// It is there: what else a new project has, and what is known of one
    /// without Git.
    fn settled(&self, core: &mut UnixStream) {
        if self.row.is_none() && self.branch.is_none() && !self.new && checkout::describe(&self.folder).is_none() {
            super::repositories::look_in(core, &self.folder);
        }
    }
}

/// `turn-undo TERMINAL`.
fn undo(core: &mut UnixStream, id: &str) -> Result<(), String> {
    let stands = Stands::of(core, id)?;
    let went = match stands.kind {
        Kind::Shell => exchange(core, false, &["turn-back", id])?,
        Kind::Chat | Kind::Agent => return Err(UNKNOWN.into()),
    };
    clean(core, &J::parse(&went).ok_or(super::CHECK)?);
    Ok(())
}

/// Takes away what a move made that was taken back: a new folder with nothing
/// in it but Git's own, a new branch where nothing changed. Anything else
/// stays, and nobody needs to be told.
fn clean(core: &mut UnixStream, went: &J) {
    let folder = went.get("moved").and_then(|moved| moved.str("folder")).unwrap_or_default();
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
    let empty = std::fs::read_dir(folder).is_ok_and(|entries| entries.flatten().all(|entry| matches!(entry.file_name().to_str(), Some(".git" | ".DS_Store"))));
    // Its first commit and no other, on no other branch either, and nothing
    // that was set aside.
    let alone = || {
        let count = super::tools::git(folder, &["rev-list", "--all", "--count"], Duration::from_secs(5));
        !folder.join(".git").exists() || count.is_some_and(|count| matches!(count.trim(), "0" | "1"))
    };
    if empty && alone() && std::fs::remove_dir_all(folder).is_ok()
        && let Some(root) = folder.to_str()
    {
        let _ = settings::update(|store| {
            store.projects.remove(root);
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_new_folder_as_it_was_made_is_taken_away() {
        let home = std::env::temp_dir().join(format!("moonship-turning-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let git = |folder: &Path, args: &[&str]| {
            let mut git = std::process::Command::new("git");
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
        git(&commit, &["-c", "user.name=a", "-c", "user.email=a@b", "commit", "--quiet", "--allow-empty", "-m", "More"]);
        for folder in [&new, &file, &commit] {
            clean_folder(folder);
        }
        assert_eq!([new.exists(), file.exists(), commit.exists()], [false, true, true]);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
