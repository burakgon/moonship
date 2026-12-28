//! A conversation that goes on on another computer, with its code (0.51,
//! ADR-0084). What is here is asked on the computer it is on, by its own
//! program (`chat::carry::across`): what of the code in its folder would go
//! ([`code`]), that code in one file ([`pack`]), and how the work tree stood
//! as it went, for when it comes back ([`keep_stood`]). The computer it goes on
//! on takes it in ([`comes`]), and [`way`] carries it from the one to the
//! other.
//!
//! What is committed goes as Git has it, also what no server has, and what is
//! not committed as it is. A file with a key in it that is not committed stays
//! unless a person said of that very one that it goes: that also holds where
//! Git would have taken it.
use super::general::everyday;
use super::{address, checkout, left, places, repositories, settings, tools};
use crate::chat::checkpoint::Repo;
use crate::chat::checkpoint::far::{Code, Stood};
use crate::chat::js::J;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub mod comes;
pub mod way;

/// The files that a conversation goes in, in the order they go: what is told of
/// it, the conversation, and its code.
pub const TOLD: &str = "told";
pub const TALK: &str = "talk";
pub const CODE: &str = "code";
pub const PARTS: [&str; 3] = [TOLD, TALK, CODE];

/// So long one Git asked here has.
const WAIT: Duration = Duration::from_secs(20);
/// What the files with a key in them come to at most that go beside the code.
const KEYS: usize = 8 << 20;
/// So many of those that stay are named at most.
const NAMED: usize = 50;

const SEVERAL: &str = "It works in several repositories at once, which cannot go together.";
const UNREAD: &str = "Git could not list the new files here. Commit them or have Git ignore them first.";

/// The work tree that `folder` is in, as `folder` spells it: none where no
/// repository is around it, or one for files of all kinds is.
fn top(folder: &str) -> Option<&str> {
    let top = checkout::nearest(Path::new(folder))?;
    (!everyday(top, &places::home())).then(|| top.to_str())?
}

/// What a person calls the project in `root`.
fn named(root: &str) -> String {
    let said = settings::load().projects.get(root).map(|project| project.name.clone()).filter(|name| !name.is_empty());
    said.or_else(|| Some(Path::new(root).file_name()?.to_str()?.to_owned())).unwrap_or_else(|| root.to_owned())
}

/// The new files in the work tree `top` that Git would take into a commit and
/// that are called as one with a key in it is, by how large each is: none where
/// Git cannot tell them all.
fn open_keys(top: &Path) -> Option<Vec<(String, u64)>> {
    let new = tools::git(top, &["ls-files", "-z", "--others", "--exclude-standard"], WAIT)?;
    let keys = new.split('\0').filter(|path| !path.is_empty() && left::secret(path));
    Some(keys.map(|path| (path.to_owned(), top.join(path).symlink_metadata().map_or(0, |meta| meta.len()))).collect())
}

/// Those of them that Git ignores.
fn closed_keys(top: &Path) -> Vec<(String, u64)> {
    left::private(top).into_iter().filter(|file| file.ignored).map(|file| (file.path, file.size)).collect()
}

/// The repository in `root` as another computer finds it: by its addresses, or
/// where it has none by the commit it began with; and as Git reaches it, never
/// with a login.
fn known_by(root: &str, repo: &Repo, told: &mut J) {
    let (address, others) = places::addresses(root);
    let remotes = checkout::remotes(root);
    let url = remotes.iter().find(|(name, _)| name == "origin").or(remotes.first().filter(|_| remotes.len() == 1)).map(|(_, url)| address::without_credentials(url));
    if let Some(url) = url.filter(|url| address.is_some() && address::place(url).is_some()) {
        told.set("url", url);
    }
    match address {
        Some(address) => told.set("address", address),
        None => {
            if let Some(first) = repo.first() {
                told.set("first", first);
            }
        }
    }
    if !others.is_empty() {
        told.set("others", J::Arr(others.into_iter().map(J::Str).collect()));
    }
}

/// What of the code in `folder` goes with a conversation, for a person to see it
/// before: which project and branch, how much of it no server has, how many
/// files are changed, and those with a key in them; or why none of it can go
/// (`cannot`). None where it has no code: then the conversation goes alone.
pub fn code(folder: &str) -> Option<J> {
    let of = repositories::of(folder);
    if of.several() {
        return Some(J::obj().with("name", named(&of.root)).with("cannot", SEVERAL));
    }
    let top = top(folder)?;
    let root = checkout::describe(top).map_or_else(|| top.to_owned(), |(root, _)| root);
    let mut told = J::obj().with("name", named(&root)).with("inside", folder[top.len()..].trim_matches('/'));
    let read = Repo::found(Path::new(top)).and_then(|repo| repo.ok_or_else(|| "Git finds no repository here.".to_owned())).and_then(|repo| Ok((repo.can_go()?, repo)));
    let (head, repo) = match read {
        Ok(read) => read,
        Err(why) => return Some(told.with("cannot", why)),
    };
    let Some(open) = open_keys(Path::new(top)) else { return Some(told.with("cannot", UNREAD)) };
    told.set("branch", repo.branch());
    told.set("head", head);
    known_by(&root, &repo, &mut told);
    if repo.shallow() {
        told.set("shallow", true);
    }
    let commits = tools::git(Path::new(top), &["rev-list", "--count", "HEAD", "--not", "--remotes"], WAIT);
    told.set("commits", commits.and_then(|count| count.trim().parse::<u64>().ok()).unwrap_or(0));
    let changed = tools::git(Path::new(top), &["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all", "--ignore-submodules=all"], WAIT);
    let changed = changed.map_or(0, |rows| rows.split('\0').filter(|row| !row.is_empty() && !open.iter().any(|(path, _)| row.get(3..) == Some(path))).count());
    told.set("changed", changed);
    let private = closed_keys(Path::new(top)).into_iter().chain(open);
    told.set("private", J::Arr(private.map(|(path, size)| J::obj().with("path", path).with("size", size)).collect()));
    Some(told)
}

/// Packs the code in `folder` into the new file `into`, named `way` meanwhile,
/// but for what a repository with the commits `has` has already: what the
/// other computer is told of it, and how it stood. Of the files with a key in
/// them those in `private` go. None where there is no code.
pub fn pack(folder: &str, way: &str, has: &[String], private: &[String], into: &Path) -> Result<Option<(J, J)>, String> {
    if repositories::of(folder).several() {
        return Err(SEVERAL.into());
    }
    let Some(top) = top(folder) else { return Ok(None) };
    let root = checkout::describe(top).map_or_else(|| top.to_owned(), |(root, _)| root);
    let at = Path::new(top);
    let repo = Repo::found(at)?.ok_or("Git finds no repository here.")?;
    let asked = |path: &String| private.contains(path);
    let stay: Vec<String> = open_keys(at).ok_or(UNREAD)?.into_iter().map(|(path, _)| path).filter(|path| !asked(path)).collect();
    // One that Git ignores is in no tree of its: it goes by its own bytes.
    let (closed, stayed): (Vec<String>, Vec<String>) = closed_keys(at).into_iter().map(|(path, _)| path).partition(asked);
    let stayed: Vec<String> = stay.iter().chain(&stayed).take(NAMED).cloned().collect();
    let (mut keys, mut size) = (Vec::new(), 0);
    for path in closed {
        let bytes = left::read(at, &path).map_err(|_| format!("{path} could not be read."))?;
        size += bytes.len();
        if size > KEYS {
            return Err("The private files you chose are too large to go along. Choose fewer.".into());
        }
        keys.push(J::obj().with("path", path).with("data", crate::resume::encoded(&bytes)));
    }
    let (code, stood) = repo.pack(way, &stay, has, into)?;
    let mut told = told_of(&code).with("name", named(&root)).with("folder", top).with("keys", J::Arr(keys)).with("stayed", list(&stayed));
    known_by(&root, &repo, &mut told);
    if repo.shallow() {
        told.set("shallow", true);
    }
    Ok(Some((told, told_of_stood(&stood))))
}

fn list(all: &[String]) -> J {
    J::Arr(all.iter().map(|one| J::from(one.as_str())).collect())
}

fn listed(told: &J, key: &str) -> Vec<String> {
    told.arr(key).iter().filter_map(J::as_str).map(str::to_owned).collect()
}

fn told_of(code: &Code) -> J {
    let told = J::obj().with("head", code.head.as_str()).with("branch", code.branch.as_str()).with("follows", code.follows.as_str()).with("files", code.files.as_str()).with("left", list(&code.left)).with("newLeft", code.new_left);
    [("staged", &code.staged), ("sent", &code.sent)].into_iter().fold(told, |told, (key, id)| if let Some(id) = id { told.with(key, id.as_str()) } else { told })
}

/// What came as [`told_of`] says it, where each of it is what it says: the
/// other computer may have any Moonship.
fn code_of(told: &J) -> Option<Code> {
    let id = |key: &str| told.str(key).filter(|id| crate::chat::checkpoint::object_id(id)).map(str::to_owned);
    let branch = |key: &str| told.str(key).unwrap_or_default().to_owned();
    let (branch, follows) = (branch("branch"), branch("follows"));
    let plain = |name: &String| name.is_empty() || settings::branch_name_ok(name).is_ok();
    let staged = match told.get("staged") {
        Some(_) => Some(id("staged")?),
        None => None,
    };
    let code = Code { head: id("head")?, branch, follows, sent: id("sent"), files: id("files")?, staged, left: listed(told, "left"), new_left: told.flag("newLeft") };
    (plain(&code.branch) && plain(&code.follows)).then_some(code)
}

fn told_of_stood(stood: &Stood) -> J {
    let told = J::obj().with("folder", stood.folder.to_string_lossy().into_owned()).with("head", stood.head.as_str()).with("files", stood.files.as_str()).with("kept", list(&stood.kept));
    match &stood.staged {
        Some(staged) => told.with("staged", staged.as_str()),
        None => told,
    }
}

/// Where it is kept how the work tree in `folder` stood.
fn stood_at(folder: &Path) -> Option<PathBuf> {
    let name = crate::conversations::claude::place(folder.to_str()?);
    Some(super::begin::beside(".projects.stood")?.join(name))
}

/// Keeps how a work tree stood as a conversation went from it with its code.
/// Where that comes back and nothing was done there since, it is laid there
/// again, as all that is in it is in what comes.
pub fn keep_stood(stood: &J) {
    if let Some(at) = stood.str("folder").and_then(|folder| stood_at(Path::new(folder))) {
        let _ = tools::write_whole(&at, stood.text().as_bytes());
    }
}

/// How the work tree in `folder` stood as the last conversation went from it.
fn stood(folder: &Path) -> Option<Stood> {
    let told = J::parse(std::str::from_utf8(&super::catalog::read_private(&stood_at(folder)?, 4 << 20).ok()??).ok()?)?;
    let its = PathBuf::from(told.str("folder")?);
    let word = |key: &str| told.str(key).map(str::to_owned);
    (its == folder).then_some(Stood { head: word("head")?, files: word("files")?, staged: word("staged"), kept: listed(&told, "kept"), folder: its })
}

/// How this computer's Core has the Terminal `terminal`: what its person called
/// it, and the piece of work that it is in.
pub fn called(terminal: u32) -> Option<J> {
    J::parse(&super::turning::ask(&["leaves", &terminal.to_string()]).ok()?)
}

/// What a person calls this computer.
pub fn here() -> String {
    crate::network::me::name()
}
