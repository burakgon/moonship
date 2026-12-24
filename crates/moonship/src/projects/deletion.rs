//! Deletes a workspace: its Terminals, its card, and its folder where
//! Moonship made it. The first call tells what goes and what is kept, the
//! second brings the key of that answer back. The computer that has the
//! folder does all of it, for every client. ADR 0014 has the rules.
use super::shipping::merged;
use crate::json::quoted;
use crate::review::workspaces::{home, removal};
use crate::sys;
use std::os::unix::net::UnixStream;
use std::path::Path;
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
        let branch = super::checkout::describe(&self.folder).map(|(_, branch)| branch).filter(|b| !b.is_empty());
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

    fn of(facts: &Facts) -> Result<Self, String> {
        let folder = Path::new(&facts.folder);
        let root = super::checkout::describe(&facts.folder).map(|(root, _)| root).unwrap_or_default();
        let made = home().is_some_and(|home| removal::made(folder, &home, &root));
        if facts.shared {
            return Ok(Self::Shared);
        }
        if made {
            removal::recover(folder)?;
        }
        Ok(if !folder.is_dir() {
            Self::Missing
        } else if made && super::checkout::describe(&facts.folder).is_some_and(|(root, _)| root != facts.folder) {
            Self::Deleted
        } else {
            Self::Kept
        })
    }
}

pub(super) fn delete(mut core: UnixStream, id: &str, key: Option<&str>) -> Result<String, String> {
    let facts = super::exchange(&mut core, false, &["deletion", id])?;
    let facts = Facts::read(&facts).ok_or(super::UPDATE)?;
    let fate = Fate::of(&facts)?;
    let mut plan = if fate == Fate::Deleted {
        if let Some(other) = facts.others.first() {
            return Err(format!("“{other}” uses this folder too. Delete it first."));
        }
        removal::plan(&facts.folder)?
    } else {
        removal::Plan::default()
    };
    // What is kept can still change until then: it's kept all the same.
    let mut seen = vec!["delete", id, fate.word(), &facts.folder, &facts.terminals];
    // A merge learned between preview and confirmation must never
    // turn "keep the branch" into "delete it" without another look.
    let merged = if plan.commits > 0 { merged::tip(id, &facts.folder, &plan.branch) } else { None };
    if let Some(head) = &merged {
        plan.commits = 0;
        seen[0] = "delete-merged";
        seen.push(head);
    }
    seen.extend(plan.lost.iter().map(String::as_str));
    let seen: String = sys::sha256(seen.join("\0").as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let name = facts.name();
    // The actions a person said run before it goes: where its folder is
    // there and no other workspace has it.
    let first = if matches!(fate, Fate::Deleted | Fate::Kept) { super::actions::deleting(&facts.folder) } else { vec![] };
    let Some(key) = key else {
        let lost: Vec<_> = plan.lost.iter().take(NAMES).map(|name| quoted(name)).collect();
        // Since 0.29 the actions that run first, where there are any.
        let runs: Vec<_> = first.iter().map(|action| quoted(&action.name)).collect();
        let runs = if runs.is_empty() { String::new() } else { format!(r#","runs":[{}]"#, runs.join(",")) };
        return Ok(format!(
            r#"{{"version":1,"key":"{seen}","workspace":{},"name":{},"folder":"{}","terminals":[{}],"uncommitted":{},"branch":{},"commits":{},"lost":[{}],"more":{}{runs}}}"#,
            quoted(id), quoted(&name), fate.word(), facts.terminals, plan.uncommitted, quoted(&plan.branch), plan.commits,
            lost.join(","), plan.lost.len() - lost.len(),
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
    let kept = if fate == Fate::Deleted {
        removal::remove(&facts.folder, &name, &plan.lost, merged.as_deref())?
    } else {
        removal::Kept::default()
    };
    super::exchange(&mut core, false, &["deleted", id])?;
    merged::forget(id);
    if fate == Fate::Deleted {
        removal::sweep(&facts.folder);
    }
    Ok(format!(r#"{{"version":1,"deleted":true,"stash":{},"branch":{}}}"#, quoted(&kept.stash), quoted(&kept.branch)))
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
