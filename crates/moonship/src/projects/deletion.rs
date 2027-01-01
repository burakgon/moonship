//! Deletes a workspace: its Terminals, its card, and its folder where
//! Moonship made it. The first call tells what goes and what is kept, the
//! second brings the key of that answer back. The computer that has the
//! folder does all of it, for every client. ADR 0014 has the rules.
//!
//! A piece of work in several repositories goes as a whole: all of it is
//! planned before anything is touched, and what one of them refuses keeps
//! the others too.
use super::checkout::{describe, worktree_of};
use super::loose;
use super::repositories::Of;
use super::shipping::merged;
use super::tools::each;
use crate::json::quoted;
use crate::review::workspaces::{home, removal::{self, Going}};
use crate::sys;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// As many names of lost files as a card can show.
const NAMES: usize = 100;

/// What the Core knows of a workspace that may go.
pub(crate) struct Facts {
    pub folder: String,
    /// The name the user gave it, if any.
    pub title: String,
    /// Whether it uses the folder of another workspace.
    pub shared: bool,
    pub terminals: String,
    /// Other workspaces in this folder, or in a folder inside it.
    pub others: Vec<String>,
}

impl Facts {
    /// A line each. None of them can hold a line break.
    pub fn text(&self) -> String {
        let shared = if self.shared { "shared" } else { "" };
        let mut lines = vec![self.folder.as_str(), &self.title, shared, &self.terminals];
        lines.extend(self.others.iter().map(String::as_str));
        lines.join("\n")
    }

    fn read(text: &str) -> Option<Self> {
        let mut lines = text.split('\n').map(str::to_owned);
        let (folder, title, shared) = (lines.next()?, lines.next()?, lines.next()? == "shared");
        Some(Self { folder, title, shared, terminals: lines.next()?, others: lines.collect() })
    }

    /// What it's called in the list.
    fn name(&self) -> String {
        if !self.title.is_empty() {
            return self.title.clone();
        }
        let branch = describe(&self.folder).map(|(_, branch)| branch).filter(|b| !b.is_empty());
        branch.unwrap_or_else(|| Path::new(&self.folder).file_name().map_or("/".into(), |n| n.to_string_lossy().into_owned()))
    }
}

/// What becomes of the folder.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    Deleted,
    /// Another workspace uses it.
    Shared,
    /// The user made it: the project's own folder, or a worktree elsewhere.
    Kept,
    Missing,
}

impl Fate {
    fn word(self) -> &'static str {
        match self {
            Self::Deleted => "deleted",
            Self::Shared => "shared",
            Self::Kept => "kept",
            Self::Missing => "missing",
        }
    }

    /// `of` is what the row has. What is kept as a work of its own is one
    /// that Moonship made, whatever its folder.
    fn of(facts: &Facts, of: &Of) -> Result<Self, String> {
        let folder = Path::new(&facts.folder);
        if facts.shared {
            return Ok(Self::Shared);
        }
        if !of.place.is_empty() {
            let work = Path::new(&of.place);
            let mut outer: Vec<_> = of.repositories.iter().collect();
            // An outer one stands again before those inside it.
            outer.sort_by_key(|one| Path::new(&one.folder).components().count());
            for one in outer {
                removal::recover(Path::new(&one.folder), Some(work)).map_err(|why| format!("{}: {why}", one.name))?;
            }
            let there = work.is_dir() || of.repositories.iter().any(|one| Path::new(&one.folder).is_dir());
            return Ok(if there { Self::Deleted } else { Self::Missing });
        }
        let root = describe(&facts.folder).map(|(root, _)| root).unwrap_or_default();
        let made = home().is_some_and(|home| removal::made(folder, &home, &root));
        if made {
            removal::recover(folder, None)?;
        }
        Ok(if !folder.is_dir() {
            Self::Missing
        } else if made && describe(&facts.folder).is_some_and(|(root, _)| root != facts.folder || of.root != facts.folder) {
            Self::Deleted
        } else {
            Self::Kept
        })
    }
}

/// A worktree that goes with its row, and what its deletion takes and keeps.
struct Part {
    id: String,
    /// The repository's name where the row is a work of several.
    name: String,
    /// Its place among them, as the project lists them.
    at: usize,
    folder: String,
    /// Others of the same work that stand inside this one, and whether this
    /// one stands inside another.
    inner: Vec<PathBuf>,
    inside: bool,
    plan: removal::Plan,
    merged: Option<String>,
}

impl Part {
    /// `folder` as the deletion would take it, in `work` where it has others
    /// beside it.
    fn look(at: usize, [id, name, folder]: [&str; 3], (inner, inside): (Vec<PathBuf>, bool), work: Option<&Path>) -> Result<Self, String> {
        let mut part = Self { id: id.to_owned(), name: name.to_owned(), at, folder: folder.to_owned(), inner, inside, plan: removal::Plan::default(), merged: None };
        let mut plan = part.going(work, |going| removal::plan(&going)).map_err(|why| part.said(why))?;
        // A merge learned between preview and confirmation must never
        // turn "keep the branch" into "delete it" without another look.
        if plan.commits > 0 && let Some(head) = merged::tip(id, folder, &plan.branch) {
            plan.commits = 0;
            part.merged = Some(head);
        }
        part.plan = plan;
        Ok(part)
    }

    fn going<A>(&self, work: Option<&Path>, then: impl FnOnce(Going<'_>) -> A) -> A {
        let inner: Vec<&Path> = self.inner.iter().map(PathBuf::as_path).collect();
        then(Going { folder: &self.folder, work, inner: &inner, inside: self.inside, lost: &self.plan.lost })
    }

    /// `why` of this one, by its name among several.
    fn said(&self, why: String) -> String {
        if self.name.is_empty() { why } else { format!("{}: {why}", self.name) }
    }

    fn json(&self) -> String {
        let (lost, more) = names(&self.plan.lost);
        format!(
            r#"{{"id":{},"name":{},"folder":{},"uncommitted":{},"branch":{},"commits":{},"lost":[{lost}],"more":{more}}}"#,
            quoted(&self.id), quoted(&self.name), quoted(&self.folder), self.plan.uncommitted, quoted(&self.plan.branch), self.plan.commits,
        )
    }
}

/// A repository of a work that went, and what was kept of it in Git.
struct Gone {
    id: String,
    name: String,
    at: usize,
    kept: removal::Kept,
}

/// What the deletion of a work of several keeps of each repository: written
/// beside the work's folder before the first of them goes, and there until
/// the row is gone. Of one that stopped halfway the next tells it.
struct Notes {
    file: PathBuf,
    /// The row's id. Another work may stand in the same place later.
    row: String,
    /// Those that went before.
    gone: Vec<Gone>,
}

impl Notes {
    /// None where the row is no work of several.
    fn read(row: &str, of: &Of) -> Option<Self> {
        let work = Path::new(&of.place);
        let file = work.with_file_name(format!(".deleting-{}.kept", work.file_name()?.to_str()?));
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let told: Vec<&str> = text.split('\0').collect();
        let (told, _) = told.strip_prefix(&[row]).unwrap_or_default().as_chunks::<3>();
        let gone = of.repositories.iter().enumerate().filter(|(_, one)| away(&one.folder)).filter_map(|(at, one)| {
            let [_, stash, branch] = told.iter().find(|[id, ..]| *id == one.id)?;
            let branch = if removal::there(Path::new(&one.source), branch) { *branch } else { "" };
            Some(Gone { id: one.id.clone(), name: one.name.clone(), at, kept: removal::Kept { stash: (*stash).to_owned(), branch: branch.to_owned() } })
        });
        Some(Self { gone: gone.collect(), file, row: row.to_owned() })
    }

    /// With what is kept of these, which go next.
    fn write(&self, next: &[[&str; 3]]) {
        let before = self.gone.iter().map(|one| [one.id.as_str(), &one.kept.stash, &one.kept.branch]);
        let all: Vec<[&str; 3]> = before.chain(next.iter().copied()).collect();
        // Without it a deletion that stops halfway tells less, and does the
        // same.
        let _ = if all.is_empty() { std::fs::remove_file(&self.file) } else { std::fs::write(&self.file, [&[self.row.as_str()], all.as_flattened()].concat().join("\0")) };
    }
}

/// Whether no worktree stands at `folder`: a person took it away, or a
/// deletion did.
fn away(folder: &str) -> bool {
    Path::new(folder).join(".git").symlink_metadata().is_err()
}

/// As many names as a card can show, and how many more there are.
fn names(all: &[String]) -> (String, usize) {
    let shown: Vec<_> = all.iter().take(NAMES).map(|name| quoted(name)).collect();
    (shown.join(","), all.len() - shown.len())
}

/// All that goes with a row whose folders Moonship made.
#[derive(Default)]
struct Whole {
    /// Its worktrees, in the order they are deleted in.
    parts: Vec<Part>,
    /// The folder of a work of several.
    work: Option<PathBuf>,
    /// The same where it is only a folder around the worktrees, and what was
    /// made or changed beside them there.
    around: Option<PathBuf>,
    loose: Vec<String>,
    /// The project without Git that the work has copies of, and when the
    /// first worktree was made, after those.
    copied: Option<PathBuf>,
    made: Option<(i64, i64)>,
}

/// Whether nothing at all was made or changed beside the worktrees of the
/// workspace `id`, whatever its name: more than a person is told who deletes
/// it, for when nobody looks.
pub(crate) fn untouched(mut core: UnixStream, id: &str) -> bool {
    let Ok(of) = super::repositories::of_id(&mut core, id) else { return false };
    let place = Path::new(&of.place);
    if of.place.is_empty() || !place.is_dir() || describe(&of.place).is_some() {
        return true;
    }
    let there: Vec<&Path> = of.repositories.iter().map(|one| Path::new(&one.folder)).filter(|folder| folder.join(".git").symlink_metadata().is_ok()).collect();
    loose::untouched(place, describe(&of.root).is_none().then_some(Path::new(&of.root)), made(&of), &there)
}

/// When the first of its worktrees was made. What stands beside them was
/// copied before that. Nobody knows it once one is gone, which may have been
/// the first: one that joined later was made after days of work.
fn made(of: &Of) -> Option<(i64, i64)> {
    of.repositories.iter().map(|one| super::checkout::made_at(&one.folder)).collect::<Option<Vec<_>>>()?.into_iter().min()
}

impl Whole {
    /// Nothing goes unless all of it can.
    fn plan(id: &str, facts: &Facts, of: &Of) -> Result<Self, String> {
        if of.place.is_empty() {
            return Ok(Self { parts: vec![Part::look(0, [id, "", &facts.folder], (Vec::new(), false), None)?], ..Self::default() });
        }
        let mut there = Vec::new();
        for (at, one) in of.repositories.iter().enumerate() {
            // One that a person took away is no more to be deleted. What is
            // in its place by now is looked at as anything else in the
            // work's folder.
            if away(&one.folder) {
                continue;
            }
            if !worktree_of(&one.folder, &one.source) {
                let gone = |folder: &str| !Path::new(folder).exists();
                return Err(if gone(&of.root) {
                    format!("The project’s folder is not at {} any more. Say on its page where it is now first.", of.root)
                } else if gone(&one.source) {
                    format!("{} is not at {} any more. Add it to the project from where it is now first.", one.name, one.source)
                } else {
                    format!("{}: Git can’t read this worktree. Check {} in a Terminal.", one.name, one.folder)
                });
            }
            there.push((at, one));
        }
        // One inside another goes before that, and the row's own last.
        let inside = |folder: &str, other: &str| folder != other && Path::new(folder).starts_with(other);
        let depth = |folder: &str| there.iter().filter(|(_, other)| inside(folder, &other.folder)).count();
        let mut order: Vec<_> = there.iter().map(|&(at, one)| (std::cmp::Reverse(depth(&one.folder)), one.folder == facts.folder, at, one)).collect();
        order.sort_by_key(|&(depth, own, at, _)| (depth, own, at));
        let work = Path::new(&of.place);
        let parts = each(&order, |&(std::cmp::Reverse(depth), _, at, one)| {
            let inner = there.iter().filter(|(_, other)| inside(&other.folder, &one.folder)).map(|(_, other)| other.folder.clone().into()).collect();
            Part::look(at, [&one.id, &one.name, &one.folder], (inner, depth > 0), Some(work))
        });
        let mut whole = Self {
            parts: parts.into_iter().collect::<Result<_, _>>()?,
            work: Some(work.into()),
            around: (work.is_dir() && describe(&of.place).is_none()).then(|| work.into()),
            loose: Vec::new(),
            copied: describe(&of.root).is_none().then(|| of.root.clone().into()),
            made: made(of),
        };
        whole.loose = match &whole.around {
            Some(around) => whole.beside(around)?,
            None => Vec::new(),
        };
        Ok(whole)
    }

    fn beside(&self, around: &Path) -> Result<Vec<String>, String> {
        let worktrees: Vec<&Path> = self.parts.iter().map(|part| Path::new(&part.folder)).collect();
        loose::changed(around, self.copied.as_deref(), self.made, &worktrees)
    }

    /// What the key of an answer stands for: what is kept can still change
    /// until then, as it's kept all the same.
    fn seen<'a>(&'a self, seen: &mut Vec<&'a str>) {
        if self.work.is_none() {
            for part in &self.parts {
                if let Some(head) = &part.merged {
                    seen[0] = "delete-merged";
                    seen.push(head);
                }
                seen.extend(part.plan.lost.iter().map(String::as_str));
            }
            return;
        }
        seen[0] = "delete-several";
        for part in &self.parts {
            seen.extend(["part", &part.id, &part.folder, part.merged.as_deref().unwrap_or_default()]);
            seen.extend(part.plan.lost.iter().map(String::as_str));
        }
        seen.push("loose");
        seen.extend(self.loose.iter().map(String::as_str));
    }

    /// The parts as the project lists them.
    fn listed(&self) -> Vec<&Part> {
        let mut parts: Vec<&Part> = self.parts.iter().collect();
        parts.sort_by_key(|part| part.at);
        parts
    }

    /// Every file that would be lost: among several with its repository.
    fn lost(&self) -> Vec<String> {
        let of = |part: &Part, name: &String| if part.name.is_empty() { name.clone() } else { format!("{}/{name}", part.name) };
        self.listed().into_iter().flat_map(|part| part.plan.lost.iter().map(move |name| of(part, name))).chain(self.loose.iter().cloned()).collect()
    }

    /// The branch that is told where one is: one that stays before the rest.
    fn branch(&self) -> &str {
        let parts = self.listed();
        let made = || parts.iter().filter(|part| !part.plan.branch.is_empty());
        made().find(|part| part.plan.commits > 0).or_else(|| made().next()).map_or("", |part| &part.plan.branch)
    }

    /// Deletes all of it. Every worktree is set aside first, and where one
    /// cannot be all are in their places again. Told is what was kept of
    /// each of the parts, and before the first goes `notes` have it.
    fn delete(&self, title: &str, notes: Option<&Notes>) -> Result<Vec<removal::Kept>, String> {
        // One inside another finds that one's folder there again.
        let back = |aside: &[removal::Aside], why: String| aside.iter().rev().fold(why, |why, one| one.back(why));
        let work = self.work.as_deref();
        let mut aside = Vec::new();
        for part in &self.parts {
            match part.going(work, |going| removal::aside(&going, title)) {
                Ok(one) => aside.push(one),
                Err(why) => return Err(back(&aside, part.said(why))),
            }
        }
        let as_seen = |around: &Path| self.beside(around).is_ok_and(|loose| loose == self.loose);
        if self.around.as_deref().is_some_and(|around| !as_seen(around)) {
            return Err(back(&aside, removal::BUSY.into()));
        }
        let next: Vec<[&str; 3]> = self.parts.iter().zip(&aside).map(|(part, aside)| [part.id.as_str(), &aside.stash, &part.plan.branch]).collect();
        if let Some(notes) = notes {
            notes.write(&next);
        }
        let mut kept = Vec::new();
        for (at, part) in self.parts.iter().enumerate() {
            match aside[at].delete(part.merged.as_deref()) {
                Ok(one) => kept.push(one),
                Err(why) if at == 0 => {
                    if let Some(notes) = notes {
                        notes.write(&[]);
                    }
                    return Err(back(&aside, part.said(why)));
                }
                Err(_) => {
                    let gone: Vec<&str> = self.parts[..at].iter().map(|part| part.name.as_str()).collect();
                    return Err(back(&aside[at..], format!("Git couldn’t delete the folder of {}. Deleted so far: {}.", part.name, gone.join(", "))));
                }
            }
        }
        if let Some(around) = &self.around {
            // What came there in this moment stays, and the row with it.
            let gone = removal::gone(around).ok_or("The folder of this workspace could not be deleted. Its worktrees are gone.")?;
            if !as_seen(&gone) && std::fs::rename(&gone, around).is_ok() {
                return Err(removal::BUSY.into());
            }
        }
        Ok(kept)
    }
}

pub(super) fn delete(mut core: UnixStream, id: &str, key: Option<&str>) -> Result<String, String> {
    let facts = super::exchange(&mut core, false, &["deletion", id])?;
    let facts = Facts::read(&facts).ok_or(super::UPDATE)?;
    // As the Core knows it, also where the file that says it is not handed out
    // in this moment: what is not told here stays behind as nobody's.
    let of = super::repositories::of_id(&mut core, id)?;
    let fate = Fate::of(&facts, &of)?;
    let whole = if fate == Fate::Deleted {
        if let Some(other) = facts.others.first() {
            return Err(format!("“{other}” uses this folder too. Delete it first."));
        }
        Whole::plan(id, &facts, &of)?
    } else {
        Whole::default()
    };
    let notes = matches!(fate, Fate::Deleted | Fate::Missing).then(|| Notes::read(id, &of)).flatten();
    if let Some(notes) = notes.as_ref().filter(|notes| notes.gone.is_empty()) {
        // All that was set aside is back.
        notes.write(&[]);
    }
    let mut seen = vec!["delete", id, fate.word(), &facts.folder, &facts.terminals];
    whole.seen(&mut seen);
    let seen: String = sys::sha256(seen.join("\0").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let name = facts.name();
    // The actions a person said run before it goes: where its folder is
    // there and no other workspace has it.
    let first = if matches!(fate, Fate::Deleted | Fate::Kept) && Path::new(&facts.folder).is_dir() { super::actions::deleting(&facts.folder) } else { vec![] };
    let Some(key) = key else {
        let (lost, more) = names(&whole.lost());
        // Since 0.29 the actions that run first, where there are any.
        let runs: Vec<_> = first.iter().map(|action| quoted(&action.name)).collect();
        let runs = if runs.is_empty() { String::new() } else { format!(r#","runs":[{}]"#, runs.join(",")) };
        // Each repository of a work of several, and the files beside them.
        let several = if whole.work.is_some() {
            let parts: Vec<String> = whole.listed().into_iter().map(Part::json).collect();
            format!(r#","repositories":[{}],"loose":[{}]"#, parts.join(","), names(&whole.loose).0)
        } else {
            String::new()
        };
        let sum = |count: fn(&removal::Plan) -> usize| whole.parts.iter().map(|part| count(&part.plan)).sum::<usize>();
        return Ok(format!(
            r#"{{"version":1,"key":"{seen}","workspace":{},"name":{},"folder":"{}","terminals":[{}],"uncommitted":{},"branch":{},"commits":{},"lost":[{lost}],"more":{more}{several}{runs}}}"#,
            quoted(id), quoted(&name), fate.word(), facts.terminals, sum(|plan| plan.uncommitted), quoted(whole.branch()), sum(|plan| plan.commits),
        ));
    };
    if key != seen {
        return Err(removal::CHANGED.into());
    }
    // One that fails keeps the workspace, its Terminals and its folder.
    if !first.is_empty() {
        let root = super::actions::project_of(&facts.folder);
        // None from a Core that gives no workspace any.
        let ports = super::ports::first(&mut core, id).ok().flatten();
        super::actions::before_deleting(&root, &facts.folder, &name, ports, Duration::from_secs(60))?;
    }
    // From here on nothing opens in this workspace, until it's gone or this
    // connection ends.
    let groups = super::exchange(&mut core, false, &["deleting", id, fate.word(), &facts.terminals])?;
    wait(&groups);
    let kept = whole.delete(&name, notes.as_ref())?;
    super::exchange(&mut core, false, &["deleted", id])?;
    merged::forget(id);
    whole.parts.iter().for_each(|part| merged::forget(&part.id));
    if fate == Fate::Deleted {
        removal::sweep(if of.place.is_empty() { &facts.folder } else { &of.place });
    }
    let mut gone: Vec<Gone> = whole.parts.iter().zip(kept).map(|(part, kept)| Gone { id: part.id.clone(), name: part.name.clone(), at: part.at, kept }).collect();
    if let Some(notes) = notes {
        let _ = std::fs::remove_file(&notes.file);
        gone.extend(notes.gone);
    }
    let first = |of: fn(&removal::Kept) -> &String| gone.iter().map(|one| of(&one.kept)).find(|kept| !kept.is_empty()).map_or(String::from("\"\""), |kept| quoted(kept));
    let (stash, branch) = (first(|kept| &kept.stash), first(|kept| &kept.branch));
    let several = if of.place.is_empty() || gone.is_empty() && whole.work.is_none() {
        String::new()
    } else {
        gone.sort_by_key(|one| one.at);
        let each: Vec<String> = gone.iter().map(|one| format!(r#"{{"id":{},"name":{},"stash":{},"branch":{}}}"#, quoted(&one.id), quoted(&one.name), quoted(&one.kept.stash), quoted(&one.kept.branch))).collect();
        format!(r#","repositories":[{}]"#, each.join(","))
    };
    Ok(format!(r#"{{"version":1,"deleted":true,"stash":{stash},"branch":{branch}{several}}}"#))
}

/// A program that was told to leave may still save its work. The Keeper
/// ends what is left of it after a second.
fn wait(groups: &str) {
    let groups: Vec<i32> = groups.split(' ').filter_map(|n| n.parse().ok()).filter(|n| *n > 1).collect();
    let end = Instant::now() + Duration::from_secs(3);
    while groups.iter().any(|&group| sys::signal_group(group, 0).is_ok()) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
}
