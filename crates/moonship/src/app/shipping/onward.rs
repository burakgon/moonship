//! The steps of 0.29 beside the window: pull, update from the base, go on
//! with or abort a paused operation, push in place of a rewritten remote
//! branch, discard and bring back, amend, and another branch. Each asks its
//! computer for a preview and confirms with the key of it, as a commit
//! does, so that nothing is done to a branch that moved meanwhile. And the
//! words an agent gets for a conflict or a refused commit.
use super::state::{Operation, Paused, State, count, flag};
use super::{Asked, Asking, Done, UPDATE, made};
use crate::app::{connection::Connection, projects::{array, read, request, text}, text_field::visible};
use crate::json::Value;
use crate::{projects, review::ship::{OFFLINE, REFUSED, SLOW, UNREACHABLE}};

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

pub fn update(connection: &Connection, id: &str) -> Done {
    confirmed(connection, id, "update", &["merge"])
}

/// Says yes with the key of the preview a question was built from: the
/// step is done to what the question showed, or not at all.
pub fn confirm(connection: &Connection, id: &str, verb: &str, key: &str, more: &[&str]) -> Done {
    let mut args = vec![verb, id, key];
    args.extend(more);
    match request(connection, &args) {
        Ok(body) => said(connection, id, &body),
        Err(reason) => failed(connection, id, reason),
    }
}

/// Reads the preview a question is built from, so that the question acts on
/// what it shows: its key goes with the yes. `then` makes the question's
/// words from the preview, or says why there is nothing to ask.
pub fn asked(connection: &Connection, id: &str, verb: &str, mut asking: Asking, then: impl FnOnce(Asking, &str) -> Result<Asking, String>) -> Done {
    let body = match request(connection, &[verb, id]) {
        Ok(body) => body,
        Err(reason) => return failed(connection, id, reason),
    };
    asking.key = match key(&body) {
        Ok(key) => key,
        Err(reason) => return Done::Failed(reason),
    };
    match then(asking, &body) {
        Ok(asking) => Done::Ask(Box::new(asking)),
        Err(reason) => Done::Failed(reason),
    }
}

/// Goes on with a paused operation, at once, or after a question where it
/// runs programs: the commands a rebase was given to run between its
/// commits, and the repository's hooks, as a commit tells of them.
pub fn go_on(connection: &Connection, id: &str) -> Done {
    let body = match request(connection, &["continue", id]) {
        Ok(body) => body,
        Err(reason) => return failed(connection, id, reason),
    };
    let Some(root) = read(&body) else { return Done::Failed(UPDATE.into()) };
    let Some(key) = text(&root, "key") else { return Done::Failed(UPDATE.into()) };
    let verb = text(&root, "operation").unwrap_or_else(|| "merge".into());
    // Each command the rest of a rebase runs, once, with how often; and how
    // many there are in all. A computer that cannot show them all says so.
    let commands: Vec<(String, usize)> = array(&root, "commands")
        .unwrap_or_default()
        .iter()
        .filter_map(|item| match item.as_str() {
            // As the first builds of 0.29 told them.
            Some(command) => Some((command.to_owned(), 1)),
            None => Some((item.get("command")?.as_str()?.to_owned(), count(&body, item, "times").unwrap_or(1).max(1))),
        })
        .collect();
    let runs = count(&body, &root, "runs");
    if verb == "rebase" && flag(&body, &root, "whole") == Some(false) {
        return Done::Failed("This rebase runs commands Moonship cannot show in full. Continue it in Terminal.".into());
    }
    let hooks = flag(&body, &root, "hooks").unwrap_or(false);
    // An earlier build of 0.29 tells no commands: a rebase may run some.
    let untold = verb == "rebase" && runs.is_none() && commands.is_empty();
    if !hooks && commands.is_empty() && !untold {
        return confirm(connection, id, "continue", &key, &[]);
    }
    let what = if verb == "merge" { "Committing the merge" } else { "Going on" };
    let mut lines = Vec::new();
    let mut block = Vec::new();
    if !commands.is_empty() {
        let all = runs.unwrap_or_else(|| commands.iter().map(|(_, times)| times).sum());
        let how_many = if all == 1 { "a command".to_owned() } else { format!("{all} commands") };
        let them = if commands.len() == 1 { "It is" } else { "They are" };
        lines.push((true, format!("Going on runs {how_many} this rebase was given to run between its commits. {them} shown whole, as Git runs {}:", if commands.len() == 1 { "it" } else { "them" })));
        for (command, times) in &commands {
            let shown = crate::review::ship::shown(command);
            let shown = if *times > 1 { format!("{shown}   ×{times}") } else { shown };
            block.extend(folded_code(&shown));
        }
    } else if untold {
        lines.push((true, "Going on may run commands this rebase was given to run between its commits. Its computer does not tell which: look at them in Terminal with git status first.".into()));
    }
    if hooks {
        lines.push((false, format!("{what} runs this repository’s hooks, as a commit does.")));
    }
    Done::Ask(Box::new(Asking {
        connection: connection.clone(),
        id: id.into(),
        what: Asked::Continue,
        title: format!("Continue the {verb}?"),
        lines,
        block,
        accept: super::state::continues(&verb),
        check: None,
        key,
    }))
}

/// A command in the lines of a question's block, never cut: where it is
/// wider than the block, each line that goes on from the one above starts
/// with a mark.
pub fn folded_code(text: &str) -> Vec<String> {
    use crate::app::glyphs::Style;
    // The question's narrowest block, less the mark.
    const ROOM: f64 = 320.;
    // At a space where there is one, as the card of a repository's
    // programs folds its values; a word too long for a line goes on in the
    // next. Every character is kept.
    crate::app::multiline::wrap(text, ROOM, |part| Style::Code.wide(part))
        .into_iter()
        .enumerate()
        .map(|(at, range)| {
            let line = text.get(range).unwrap_or_default().trim_end();
            if at == 0 { line.to_owned() } else { format!("↪ {line}") }
        })
        .collect()
}

/// How many files are confirmed each by its own key; more go by the key of
/// all that changed, which is short.
const BY_FILE: usize = 100;

/// The words of the question before a discard, from the preview its key
/// comes from: the files as they were read after the press, not as the
/// panel last showed them. The chosen files that have no changes any more
/// are left out; where none is left, there is nothing to ask.
pub fn discarding(mut asking: Asking, body: &str) -> Result<Asking, String> {
    let root = read(body).ok_or(UPDATE)?;
    let Asked::Discard(chosen) = &asking.what else { return Err(UPDATE.into()) };
    let ours = |file: &Value| Some((text(file, "path")?, text(file, "from").unwrap_or_default(), text(file, "kind")?));
    let all = array(&root, "files").ok_or(UPDATE)?;
    let listed: Vec<(String, String, String)> = all.iter().map(ours).collect::<Option<_>>().ok_or(UPDATE)?;
    let taken = |(path, from, _): &(String, String, String)| chosen.contains(path) || !from.is_empty() && chosen.contains(from);
    let rows: Vec<&(String, String, String)> = listed.iter().filter(|file| taken(file)).collect();
    if rows.is_empty() {
        return Err("The chosen files have no changes any more.".into());
    }
    // Confirmed by the keys of these files where each has one (0.41), a yes
    // holds although an agent writes others meanwhile.
    let keys: Option<Vec<String>> = all.iter().zip(&listed).filter(|(_, file)| taken(file)).map(|(file, _)| text(file, "key")).collect();
    if let Some(keys) = keys.filter(|keys| keys.len() <= BY_FILE) {
        asking.key = keys.join(",");
    }
    let short = |path: &str| format!("“{}”", visible(path.rsplit('/').next().unwrap_or(path)));
    // A rename by both its names: the old comes back, the new leaves.
    let name = |path: &str, from: &str| if from.is_empty() { short(path) } else { format!("{} → {}", short(from), short(path)) };
    // A deletion that is discarded brings the file back, as Orca and
    // VS Code call it.
    let restores = rows.iter().all(|(_, _, kind)| kind == "deleted");
    let (title, accept) = match rows.as_slice() {
        [(path, from, _)] if restores => (format!("Restore {}?", name(path, from)), "Restore"),
        [(path, from, _)] => (format!("Discard the changes to {}?", name(path, from)), "Discard"),
        _ if rows.len() == listed.len() => (format!("Discard all changes to {}?", super::state::files(rows.len())), "Discard"),
        _ => (format!("Discard the changes to {}?", super::state::files(rows.len())), "Discard"),
    };
    let mut lines = Vec::new();
    // The files by name, as GitHub Desktop lists them, up to a few.
    if rows.len() > 1 {
        const NAMED: usize = 8;
        let mut named: Vec<String> = rows.iter().take(NAMED).map(|(path, from, _)| name(path, from)).collect();
        if rows.len() > NAMED {
            named.push(format!("and {} more", rows.len() - NAMED));
        }
        lines.push((false, format!("{}.", named.join(", "))));
    }
    let mut back = if restores { "It comes back as the last commit has it.".to_owned() } else { "The files go back to how the last commit has them.".to_owned() };
    // The new name of a rename or a copy is a new file too.
    if rows.iter().any(|(_, from, kind)| kind == "new" || !from.is_empty()) {
        back += " New files leave the folder.";
    }
    lines.push((false, back));
    lines.push((false, "Moonship keeps the changes in Git’s stash first: Undo brings them back.".into()));
    let files = rows.iter().flat_map(|(path, from, _)| [from, path]).filter(|path| !path.is_empty()).cloned().collect();
    (asking.title, asking.accept, asking.lines, asking.what) = (title, accept.into(), lines, Asked::Discard(files));
    Ok(asking)
}

/// The words of the question before a push that replaces the remote
/// branch, from the preview that holds where that branch is: the push takes
/// its place only while it is still there.
pub fn replacing(mut asking: Asking, body: &str) -> Result<Asking, String> {
    let root = read(body).ok_or(UPDATE)?;
    let lease = text(&root, "lease").filter(|lease| !lease.is_empty())
        .ok_or("The remote branch has nothing that this one does not have any more. Push it as it is.")?;
    let target = format!("{}/{}", visible(&text(&root, "remote").unwrap_or_default()), visible(&text(&root, "target").unwrap_or_default()));
    let theirs = match count(body, &root, "replacing").unwrap_or(0) {
        0 => "commits".to_owned(),
        1 => "1 commit".to_owned(),
        count => format!("{count} commits"),
    };
    asking.lines = vec![
        (true, format!("{target} has {theirs} that this branch no longer has: how it was before it was rewritten. The push puts this branch in their place.")),
        (false, "If someone pushed to it since this question opened, nothing is replaced and the panel says so.".into()),
    ];
    asking.what = Asked::Replace { lease };
    Ok(asking)
}

/// Keeps these files in Git's stash and puts them back as the last commit
/// has them, with the key of the preview the question showed.
pub fn discard(connection: &Connection, id: &str, key: &str, files: &[String]) -> Done {
    let mut args = vec!["discard", id, key, "--"];
    args.extend(files.iter().map(String::as_str));
    let body = match request(connection, &args) {
        Ok(body) => body,
        Err(reason) => return Done::Failed(reason),
    };
    let Some(root) = read(&body) else { return Done::Failed(UPDATE.into()) };
    // With nothing kept there is no way back to offer.
    let (Some(stash), Some(label)) = (text(&root, "kept"), text(&root, "stash")) else { return said(connection, id, &body) };
    let state = match made(connection, id) {
        Done::Made(state) => state,
        _ => None,
    };
    Done::Discarded { stash, label, count: files.len(), state }
}

/// Allows the repository's own settings that run programs, as the card
/// showed them: by their fingerprint, which a change of them changes.
/// The panel then says it on the line that offers to stop.
pub fn allow_programs(connection: &Connection, id: &str, hash: &str) -> Done {
    match request(connection, &["allow-programs", id, hash]) {
        Ok(_) => made(connection, id),
        Err(reason) => Done::Failed(reason),
    }
}

/// Forgets what was allowed of the repository's own settings: the card
/// stands again, which says it.
pub fn forget_programs(connection: &Connection, id: &str) -> Done {
    match request(connection, &["forget-programs", id]) {
        Ok(_) => made(connection, id),
        Err(reason) => Done::Failed(reason),
    }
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
    /// Those of `local` with nothing of their own; none where the computer
    /// does not say (before 0.53).
    pub merged: Option<Vec<String>>,
    /// The key of this list: a switch is done to what it showed.
    pub key: String,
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
        Some(Branches { current: text(&root, "current")?, changed, local: list("local")?, remote: list("remote")?, held, merged: list("merged"), key: text(&root, "key")? })
    });
    parsed.map_or_else(|| Done::Failed(UPDATE.into()), Done::Branches)
}

/// The key to go back to branch `was` of a workspace on `now`: none where it
/// is gone or merged, or checked out elsewhere, or where nothing can be
/// switched now.
pub fn back_to(connection: &Connection, id: &str, was: &str, now: &str) -> Option<String> {
    let Done::Branches(branches) = self::branches(connection, id) else { return None };
    let own = branches.current == now && branches.local.iter().any(|name| name == was) && branches.merged.as_ref()?.iter().all(|name| name != was);
    own.then_some(branches.key)
}

/// Goes back to it, with what is not committed.
pub fn goes_back(connection: &Connection, id: &str, key: &str, was: &str) -> Result<(), String> {
    request(connection, &["switch", id, key, was, "carry"]).map(|_| ())
}

pub fn switch(connection: &Connection, id: &str, key: &str, to: &str, new: bool, keep: bool) -> Done {
    let mut args = vec!["switch", id, key, to];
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
        Err(reason) if reason == OFFLINE => Fetched::Offline,
        Err(reason) if reason == UNREACHABLE || reason.trim().is_empty() => Fetched::Refused,
        Err(reason) => Fetched::Failed(reason),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fetched {
    Looked,
    /// It took longer than it was given: the next look is given more.
    Slow,
    /// The remote did not answer without a password or a prompt.
    Refused,
    /// The remote could not be reached, for a reason that can pass.
    Offline,
    /// What else its computer said, such as a repository whose own settings
    /// name a program.
    Failed(String),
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

/// One entry of Git's stash, as its menu lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stash {
    pub hash: String,
    pub message: String,
    pub time: u64,
}

/// A step of 0.31 that its computer does at once, and says what came of it.
/// An older computer does not know it, and it is told so.
pub fn step(connection: &Connection, id: &str, args: &[&str]) -> Done {
    match request(connection, args) {
        Ok(body) => said(connection, id, &body),
        Err(reason) if reason == projects::UNKNOWN => Done::Failed(super::OLDER_STEP.into()),
        Err(reason) => failed(connection, id, reason),
    }
}

/// Files into the index, or out of it: the message being written stays.
pub fn stage(connection: &Connection, id: &str, verb: &str, paths: &[String]) -> Done {
    let all = paths.is_empty();
    let mut args = vec![if all { if verb == "stage" { "stage-all" } else { "unstage-all" } } else { verb }, id];
    if !all {
        args.push("--");
        args.extend(paths.iter().map(String::as_str));
    }
    match request(connection, &args) {
        Ok(_) => match made(connection, id) {
            Done::Made(state) => Done::Staged(state),
            done => done,
        },
        Err(reason) if reason == projects::UNKNOWN => Done::Failed(super::OLDER_STEP.into()),
        Err(reason) => failed(connection, id, reason),
    }
}

/// One change of a file into the index, or `out` of it, as the person saw
/// it in the diff: where the file moved on since, nothing changes.
pub fn index_change(connection: &Connection, id: &str, path: &str, shown: &str, out: bool, loose: bool) -> Done {
    match crate::app::changes::halves::index(connection, id, path, shown, out, loose) {
        Ok(_) => match made(connection, id) {
            Done::Made(state) => Done::Staged(state),
            done => done,
        },
        Err(reason) if reason == projects::UNKNOWN => Done::Failed(super::OLDER_STEP.into()),
        Err(reason) => failed(connection, id, reason),
    }
}

/// The stash's entries.
pub fn stashes(connection: &Connection, id: &str) -> Done {
    let body = match request(connection, &["stashes", id]) {
        Ok(body) => body,
        Err(reason) if reason == projects::UNKNOWN => return Done::Failed(super::OLDER_STEP.into()),
        Err(reason) => return Done::Failed(reason),
    };
    let list = read(&body).and_then(|root| {
        array(&root, "stashes")?
            .iter()
            .map(|entry| {
                let hash = text(entry, "hash")?;
                let time = entry.get("time").and_then(|value| body.get(value.start..value.end)?.parse().ok()).unwrap_or(0);
                Some(Stash { hash, message: text(entry, "message")?, time })
            })
            .collect::<Option<Vec<_>>>()
    });
    list.map_or_else(|| Done::Failed(UPDATE.into()), Done::Stashes)
}

/// More of the branch's commits, after the `skip` the panel holds.
pub fn log(connection: &Connection, id: &str, skip: usize, base: &str) -> Done {
    let (skip, count) = (skip.to_string(), "30".to_owned());
    let mut args = vec!["log", id, &skip, &count];
    if !base.is_empty() {
        args.push(base);
    }
    let body = match request(connection, &args) {
        Ok(body) => body,
        Err(reason) if reason == projects::UNKNOWN => return Done::Failed(super::OLDER_STEP.into()),
        Err(reason) => return Done::Failed(reason),
    };
    let parsed = read(&body).and_then(|root| {
        let list = array(&root, "commits")?.iter().map(|value| super::state::Commit::read(&body, value)).collect::<Option<Vec<_>>>()?;
        Some((list, flag(&body, &root, "more").unwrap_or(false)))
    });
    parsed.map_or_else(|| Done::Failed(UPDATE.into()), |(list, more)| Done::Commits(list, more))
}
