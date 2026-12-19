//! The steps of 0.29 beside the window: pull, update from the base, go on
//! with or abort a paused operation, push in place of a rewritten remote
//! branch, discard and bring back, amend, and another branch. Each asks its
//! computer for a preview and confirms with the key of it, as a commit
//! does, so that nothing is done to a branch that moved meanwhile. And the
//! words an agent gets for a conflict or a refused commit.
use super::state::{Operation, Paused, State};
use super::{Done, UPDATE, made};
use crate::app::{connection::Connection, projects::{array, read, request, text}, text_field::visible};
use crate::{projects, review::ship::{REFUSED, SLOW}};

/// A key from a preview's answer.
fn key(body: &str) -> Result<String, String> {
    read(body).and_then(|root| text(&root, "key")).ok_or_else(|| UPDATE.into())
}

/// What a failure is, with what a refusing hook said where one refused.
pub fn failed(connection: &Connection, id: &str, reason: String) -> Done {
    if reason != REFUSED {
        return Done::Failed(reason);
    }
    let said = request(connection, &["refused", id]).ok().and_then(|body| text(&read(&body)?, "output"));
    match said {
        Some(said) if !said.trim().is_empty() => Done::Refused(reason, said),
        _ => Done::Failed(reason),
    }
}

/// What was done, said, and where it leaves the workspace.
fn said(connection: &Connection, id: &str, body: &str) -> Done {
    let words = read(body).and_then(|root| text(&root, "message")).unwrap_or_default();
    match made(connection, id) {
        Done::Made(state) if !words.is_empty() => Done::Said(words, state),
        done => done,
    }
}

/// Asks for a preview and confirms it at once: the person said yes to what
/// the panel showed, and the key binds it to the branch as it is now.
fn confirmed(connection: &Connection, id: &str, verb: &str, more: &[&str]) -> Done {
    let key = match request(connection, &[verb, id]).and_then(|body| key(&body)) {
        Ok(key) => key,
        Err(reason) => return failed(connection, id, reason),
    };
    let mut args = vec![verb, id, &key];
    args.extend(more);
    match request(connection, &args) {
        Ok(body) => said(connection, id, &body),
        Err(reason) => failed(connection, id, reason),
    }
}

pub fn pull(connection: &Connection, id: &str) -> Done {
    confirmed(connection, id, "pull", &[])
}

pub fn update(connection: &Connection, id: &str, rebase: bool) -> Done {
    confirmed(connection, id, "update", if rebase { &["rebase"] } else { &["merge"] })
}

pub fn resume(connection: &Connection, id: &str, go_on: bool) -> Done {
    confirmed(connection, id, if go_on { "continue" } else { "abort" }, &[])
}

/// Pushes a rewritten branch in place of its remote copy, with the lease of
/// a preview: only while the remote is where this computer saw it.
pub fn replace(connection: &Connection, id: &str) -> Done {
    let body = match request(connection, &["push", id]) {
        Ok(body) => body,
        Err(reason) => return Done::Failed(reason),
    };
    let Some(root) = read(&body) else { return Done::Failed(UPDATE.into()) };
    if text(&root, "lease").is_none_or(|lease| lease.is_empty()) {
        return Done::Failed("The remote branch has nothing that this one does not have any more. Push it as it is.".into());
    }
    let Some(key) = text(&root, "key") else { return Done::Failed(UPDATE.into()) };
    match request(connection, &["push", id, &key, "replace"]) {
        Ok(body) => said(connection, id, &body),
        Err(reason) => failed(connection, id, reason),
    }
}

/// Keeps these files in Git's stash and puts them back as the last commit
/// has them. Only files the person saw go: one that changed since it was
/// listed is left as it is.
pub fn discard(connection: &Connection, id: &str, files: &[String]) -> Done {
    let key = match request(connection, &["discard", id]).and_then(|body| key(&body)) {
        Ok(key) => key,
        Err(reason) => return Done::Failed(reason),
    };
    let mut args = vec!["discard", id, &key, "--"];
    args.extend(files.iter().map(String::as_str));
    let body = match request(connection, &args) {
        Ok(body) => body,
        Err(reason) => return Done::Failed(reason),
    };
    let Some(root) = read(&body) else { return Done::Failed(UPDATE.into()) };
    let (Some(stash), Some(label)) = (text(&root, "kept"), text(&root, "stash")) else { return Done::Failed(UPDATE.into()) };
    let state = match made(connection, id) {
        Done::Made(state) => state,
        _ => None,
    };
    Done::Discarded { stash, label, count: files.len(), state }
}

pub fn restore(connection: &Connection, id: &str, stash: &str) -> Done {
    match request(connection, &["restore", id, stash]) {
        Ok(body) => said(connection, id, &body),
        Err(reason) => Done::Failed(reason),
    }
}

/// The branches there are to switch to.
pub struct Branches {
    pub current: String,
    pub changed: usize,
    pub local: Vec<String>,
    pub remote: Vec<String>,
    /// Branches checked out in another folder, each with that folder.
    pub held: Vec<(String, String)>,
}

/// Settles one file of a paused operation: `ours`, `theirs`, `keep` or
/// `delete`.
pub fn resolve(connection: &Connection, id: &str, how: &str, path: &str) -> Done {
    confirmed(connection, id, "resolve", &[how, path])
}

pub fn branches(connection: &Connection, id: &str) -> Done {
    let body = match request(connection, &["branches", id]) {
        Ok(body) => body,
        Err(reason) => return Done::Failed(reason),
    };
    let parsed = read(&body).and_then(|root| {
        let list = |key: &str| array(&root, key)?.iter().map(|name| Some(name.as_str()?.to_owned())).collect::<Option<Vec<_>>>();
        let changed = root.get("changed").and_then(|value| body.get(value.start..value.end)?.parse().ok())?;
        let held = match root.get("held").map(|held| &held.kind) {
            Some(crate::json::Kind::Object(members)) => members.iter().filter_map(|member| Some((member.name.clone(), member.value.as_str()?.to_owned()))).collect(),
            _ => Vec::new(),
        };
        Some(Branches { current: text(&root, "current")?, changed, local: list("local")?, remote: list("remote")?, held })
    });
    parsed.map_or_else(|| Done::Failed(UPDATE.into()), Done::Branches)
}

pub fn switch(connection: &Connection, id: &str, to: &str, new: bool, keep: bool) -> Done {
    let key = match request(connection, &["branches", id]).and_then(|body| key(&body)) {
        Ok(key) => key,
        Err(reason) => return Done::Failed(reason),
    };
    let mut args = vec!["switch", id, &key, to];
    if new {
        args.push("new");
    }
    args.push(if keep { "keep" } else { "carry" });
    match request(connection, &args) {
        Ok(body) => said(connection, id, &body),
        Err(reason) => Done::Failed(reason),
    }
}

/// Looks at the branch's remote, for so many seconds. A computer that
/// cannot is not asked again while the window is open.
pub fn fetch(connection: &Connection, id: &str, seconds: u64) -> Fetched {
    let limit = seconds.to_string();
    match request(connection, &["fetch", id, &limit]) {
        Ok(_) => Fetched::Looked,
        Err(reason) if reason == projects::UNKNOWN => Fetched::Never,
        Err(reason) if reason == SLOW => Fetched::Slow,
        Err(_) => Fetched::Refused,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetched {
    Looked,
    /// It took longer than it was given: the next look is given more.
    Slow,
    /// The remote did not answer without a password or a prompt.
    Refused,
    Never,
}

fn listed(paths: &[String]) -> String {
    const MOST: usize = 40;
    let mut words: String = paths.iter().take(MOST).map(|path| format!("- {}\n", visible(path))).collect();
    if paths.len() > MOST {
        words += &format!("- and {} more\n", paths.len() - MOST);
    }
    words
}

/// One message for the agent of the workspace: what Git paused, the files
/// in conflict, and the ask to resolve them and go on.
pub fn conflict_words(state: &State, paused: &Paused) -> String {
    let verb = paused.operation.word();
    let branch = visible(if paused.branch.is_empty() { &state.branch } else { &paused.branch });
    let onto = visible(&paused.onto);
    let what = match paused.operation {
        Operation::Merge if onto.is_empty() => format!("a merge into {branch}"),
        Operation::Merge => format!("merging {onto} into {branch}"),
        Operation::Rebase if onto.is_empty() => format!("a rebase of {branch}"),
        Operation::Rebase => format!("rebasing {branch} onto {onto}"),
        Operation::CherryPick => format!("a cherry-pick of “{onto}” onto {branch}"),
        Operation::Revert => format!("a revert of “{onto}” on {branch}"),
    };
    let step = if paused.of > 1 && paused.at > 0 { format!(", at commit {} of {}", paused.at, paused.of) } else { String::new() };
    let files = if paused.conflicts.is_empty() { &paused.unresolved } else { &paused.conflicts };
    let count = if files.len() == 1 { "this file".to_owned() } else { format!("these {} files", files.len()) };
    let mut words = format!("Git paused {what}{step} because of conflicts in {count}:\n{}", listed(files));
    words += &format!(
        "\nResolve each conflict so that the result keeps what both sides meant, remove the conflict markers, stage the files and run `git {verb} --continue`.",
    );
    if paused.operation != Operation::Merge {
        words += " If it stops at another conflict, resolve that one the same way until it is done.";
    }
    words
}

/// The same for a commit, or a merge's commit, that a hook refused: what
/// the hook said, and the ask to fix it and commit again.
pub fn refusal_words(state: &State, said: &str, message: Option<&str>, files: &[String]) -> String {
    const MOST: usize = 12 << 10;
    let said = said.trim_end();
    let cut = if said.len() > MOST {
        let at = (said.len() - MOST..said.len()).find(|&at| said.is_char_boundary(at)).unwrap_or(said.len());
        format!("…\n{}", &said[at..])
    } else {
        said.to_owned()
    };
    let branch = visible(&state.branch);
    let mut words = format!("A hook of this repository refused the commit on {branch}. This is what it said:\n\n```\n{cut}\n```\n\n");
    words += "Fix what it asks for, without turning the hook off";
    match message.filter(|message| !message.trim().is_empty()) {
        Some(message) => {
            words += ", then make the commit again with this message:\n\n";
            words += message.trim();
            words += "\n";
            if !files.is_empty() {
                words += &format!("\nIt is to hold these files:\n{}", listed(files));
            }
        }
        None => words += ", then commit again.\n",
    }
    words
}
