use super::{CHANGED, github, quoted, remote, ship};
use crate::review::{self, Changes};
use std::os::unix::net::UnixStream;
use std::path::Path;

const PLAIN: &str = "Open a Git checkout or initialize this folder with git init.";
const SYNC: &str = "Bring this branch up to date with its remote in Terminal.";
const ACCESS: &str = "Ask for push access to this repository or sign in with a different account.";
const SERVER: &str = "Open the pull request on your Git server in a browser.";
const STARTING: &str = "Publish the starting branch on GitHub before opening a pull request.";

fn next<'a>(
    folder: &str, p: &ship::Progress, repo: &str, checked: Option<&remote::Snapshot>, error: &'a str,
) -> (&'static str, &'a str) {
    if p.blocked {
        return ("none", p.guidance(folder));
    }
    // GitHub is missed for a branch that can have a pull request there. What
    // cannot be done is explained where somebody could want it.
    let apart = p.push.as_ref().is_some_and(|push| push.target != p.base);
    if !p.changes.files.is_empty() {
        return ("commit", if p.published && apart { error } else { "" });
    }
    if p.push.is_none() {
        return ("none", p.guidance(folder));
    }
    let pull = checked.and_then(|s| s.pull.as_ref());
    if let Some(pr) = pull && pr.head == p.head {
        return (if pr.state == "merged" { "delete" } else { "view" }, "");
    }
    if p.ahead > 0 {
        return match checked {
            _ if p.behind => ("none", SYNC),
            Some(s) if !s.write => ("none", ACCESS),
            _ => ("push", if apart { error } else { "" }),
        };
    }
    if pull.is_some() {
        return ("view", "");
    }
    if !apart || !p.published {
        return ("none", "");
    }
    let own = || !p.start.is_empty() && !p.already_in(folder, &p.start);
    if p.behind || repo.is_empty() {
        return ("none", if !own() { "" } else if p.behind { SYNC } else { SERVER });
    }
    if let Some(s) = checked {
        if s.start.is_empty() {
            return ("none", if own() { STARTING } else { "" });
        }
        if !p.already_in(folder, &s.start) {
            return if s.write { ("open", "") } else { ("none", ACCESS) };
        }
    }
    ("none", error)
}

/// The next step as Moonship 0.29 tells it, beside `next` for those before
/// it: also pull, update from the base, replace the remote branch after a
/// rewrite and continue a paused operation; and one line that says what
/// the step is about, or why there is none.
fn step(p: &ship::Progress, paused: &ship::Paused, next: &str, reason: &str) -> (&'static str, String) {
    let count = |n: usize, one: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") };
    if paused.operation.is_some() {
        return match paused.unresolved.len() {
            0 if paused.conflicts.is_empty() => ("continue", String::new()),
            0 => ("continue", "Nothing is in conflict any more.".into()),
            n => ("none", format!("{} in conflict.", if n == 1 { "1 file is".into() } else { format!("{n} files are") })),
        };
    }
    let target = p.push.as_ref().map(|push| format!("{}/{}", push.remote, push.target)).unwrap_or_default();
    if next == "commit" {
        return ("commit", String::new());
    }
    if next == "delete" {
        return ("delete", String::new());
    }
    if p.push.is_some() && p.behind_count > 0 && !p.blocked {
        if p.rewritten {
            let theirs = count(p.behind_count, "commit");
            return ("replace", format!("This branch was rewritten: it takes the place of the {theirs} on {target}."));
        }
        let mine = if p.ahead > 0 { format!(" They are merged with your {}.", count(p.ahead, "commit")) } else { String::new() };
        return ("pull", format!("{target} has {} new.{mine}", count(p.behind_count, "commit")));
    }
    if next == "push" {
        return ("push", String::new());
    }
    if !reason.is_empty() && next == "none" && p.blocked {
        return ("none", reason.to_owned());
    }
    // An open pull request is what comes next; its branch is updated from
    // the menu beside it, as GitHub offers too.
    if next == "view" {
        return ("view", String::new());
    }
    if p.base_new > 0 && p.base != p.branch && !p.blocked && reason != ACCESS {
        let from = if p.base_from.is_empty() { p.base.as_str() } else { p.base_from.as_str() };
        return ("update", format!("{from} has {} new: update first.", count(p.base_new, "commit")));
    }
    if next == "open" {
        return ("open", String::new());
    }
    let why = if p.remoteless && p.push.is_none() && (reason.is_empty() || reason == ship::NO_ORIGIN) {
        // No count of commits to push where there is nowhere to push them.
        "Nothing to commit. This repository has no remote.".into()
    } else if !reason.is_empty() {
        reason.to_owned()
    } else if p.behind && p.behind_count == 0 {
        "Its remote has commits that this computer has not fetched yet.".into()
    } else if p.ahead == 0 && p.published {
        "Nothing to commit. Everything is pushed.".into()
    } else {
        "Nothing to commit.".into()
    };
    ("none", why)
}

pub(super) fn report(core: &mut UnixStream, id: &str, folder: &str, refresh: bool) -> Result<String, String> {
    let mut git = true;
    let mut p = ship::progress(folder).unwrap_or_else(|reason| match super::super::checkout::describe(folder) {
        Some((_, branch)) => ship::Progress::stuck(folder, branch, reason),
        None => {
            git = false;
            ship::Progress::default()
        }
    });
    let repo = p.push.as_ref().and_then(|push| github::repository(&push.destination).ok()).unwrap_or_default();
    let mut error = String::new();
    let mut server = None;
    if refresh && !repo.is_empty() {
        let answer = remote::lookup(&repo, &p);
        let current = ship::progress(folder)?;
        if super::super::saved_folder(core, id)? != folder || current.push != p.push {
            return Err(CHANGED.into());
        }
        p = current;
        match answer {
            Ok(s) => {
                if let (Some(push), Some(pr)) = (&p.push, &s.pull) {
                    super::merged::observe(id, push, pr);
                }
                p.base.clone_from(s.pull.as_ref().map_or(&s.base, |pr| &pr.base));
                if p.compare(folder, s.head.as_deref(), &s.start).is_err() {
                    // Keep the local count if GitHub's base is newer than
                    // the clone. Only an unseen destination tip blocks a push.
                    p.behind = p.published;
                }
                server = Some(s);
            }
            Err(reason) => error = reason,
        }
    }
    let (next, reason) = if git { next(folder, &p, &repo, server.as_ref(), &error) } else { ("none", PLAIN) };
    let paused = if git { ship::paused(folder) } else { ship::Paused::default() };
    if p.branch.is_empty() {
        p.branch.clone_from(&paused.branch);
    }
    let (step, why) = if git { step(&p, &paused, next, reason) } else { ("none", PLAIN.to_owned()) };
    // A piece of work is done once it is in every repository it has.
    let open = if next == "delete" { super::super::repositories::of_id(core, id).ok().and_then(|of| super::light::open_beside(&of, folder)) } else { None };
    let (next, step, why) = match open {
        Some(open) => ("view", "view", open),
        None => (next, step, why),
    };
    // Since 0.29's last round: no Continue where Git would not go on. A
    // rebase that still runs commands goes on in Terminal, where they run
    // as long as they take; at a command or a `break`, what is changed is
    // committed or stashed first.
    let (step, why) = match step {
        "continue" if git && paused.operation == Some(ship::Operation::Rebase) => match (ship::runs_commands(folder), ship::commit_first(folder)) {
            (0, None) => (step, why),
            (0, Some(words)) => ("none", words),
            (runs, _) => ("none", super::onward::commands(runs)),
        },
        _ => (step, why),
    };
    // Where the work tree is another folder, both folders are named.
    let elsewhere = (reason == ship::programs::ELSEWHERE).then(|| super::onward::elsewhere(folder));
    let (reason, why) = match &elsewhere {
        Some(words) => (words.as_str(), if why == ship::programs::ELSEWHERE { words.clone() } else { why }),
        None => (reason, why),
    };
    // What is not looked at is said whatever comes next.
    let why = if git && review::whole_home(Path::new(folder)) { format!("{why} {}", review::UNLISTED).trim_start().to_owned() } else { why };
    let (remote, target) = p.push.as_ref().map_or(("", ""), |s| (s.remote.as_str(), s.target.as_str()));
    let pr = server.as_ref().and_then(|s| s.pull.as_ref()).map_or("null", |pr| pr.json.as_str());
    let own = if p.base == p.branch { None } else { review::own(folder, &p.head, &p.base).unwrap_or_default() };
    let body = format!(
        concat!(
            r#"{{"version":1,"workspace":{},"git":{},"branch":{},"head":{},"base":{},"files":{},"added":{},"removed":{},"#,
            r#""linesComplete":{},"ahead":{},"published":{},"remote":{},"target":{},"repo":{},"refresh":{},"checked":{},"#,
            r#""pr":{},"next":"{}","reason":{},"changes":[{}],"commits":{},"#,
            r#""behind":{},"baseNew":{},"baseFrom":{},"rewritten":{},"paused":{},"step":"{}","why":{},"kept":{},"recent":[{}]{}}}"#,
        ),
        quoted(id), git, quoted(&p.branch), quoted(p.head.get(..10).unwrap_or("")), quoted(&p.base), p.changes.files.len(),
        p.changes.added, p.changes.removed, p.changes.complete, p.ahead, p.published, quoted(remote), quoted(target),
        quoted(&repo), !repo.is_empty(), server.is_some(), pr, next, quoted(reason), rows(&p.changes),
        own.as_ref().map_or_else(|| "null".into(), |own| commits(own, folder)),
        p.behind_count, p.base_new, quoted(&p.base_from), p.rewritten, held(&paused), step, quoted(&why),
        kept(folder, git, &p.branch),
        // A branch with nothing of its own, as its base is: its newest commits.
        if own.as_ref().is_some_and(|own| !own.commits.is_empty()) || !git { String::new() } else { recent(folder, &p.head) },
        // Since 0.29's last round, at the end and only where it is so.
        if git && p.remoteless { r#","remoteless":true"# } else { "" },
    );
    // Since 0.31, at the end: the repository's default branch, and whether
    // this is it, for "You are on main." and "Make a branch first".
    let body = match ship::steps::default_branch(folder).filter(|_| git) {
        Some(main) => format!(r#"{},"defaultBranch":{},"onDefault":{}}}"#, body.strip_suffix('}').unwrap_or(&body), quoted(&main), main == p.branch),
        None => body,
    };
    // How many entries Git's stash has, for "Show stashes", where it has any.
    let stashes = if git { ship::steps::stashes(folder).map(|list| list.len()).unwrap_or(0) } else { 0 };
    let body = if stashes > 0 { format!(r#"{},"stashes":{stashes}}}"#, body.strip_suffix('}').unwrap_or(&body)) } else { body };
    // Since 0.29, at the end: the repository's own settings that run
    // programs: to allow, or, where a person allowed them, to stop.
    match ship::programs(folder).ok().filter(|programs| git && !programs.listed.is_empty()) {
        Some(_) => Ok(format!(r#"{},"programs":{}}}"#, body.strip_suffix('}').unwrap_or(&body), super::onward::programs_json(folder)?)),
        None => Ok(body),
    }
}

/// What was kept in Git's stash when the person last switched away from
/// this branch, while it is there: `{"stash":OID,"to":BRANCH}`, or null.
fn kept(folder: &str, git: bool, branch: &str) -> String {
    match ship::kept(folder, branch).filter(|_| git && !branch.is_empty()) {
        Some((stash, to)) => format!(r#"{{"stash":"{stash}","to":{}}}"#, quoted(&to)),
        None => "null".into(),
    }
}

/// A paused operation, or null. Which files hold Git's markers is told
/// last: a computer that tells it also puts them back into a file resolved
/// by hand (`resolve ID KEY undo PATH`), which an older one refuses.
fn held(paused: &ship::Paused) -> String {
    let Some(operation) = paused.operation else { return "null".into() };
    let list = |paths: &[String]| paths.iter().map(|path| quoted(path)).collect::<Vec<_>>().join(",");
    let (at, of) = paused.step.unwrap_or_default();
    format!(
        r#"{{"operation":"{}","onto":{},"branch":{},"at":{at},"of":{of},"conflicts":[{}],"unresolved":[{}],"kinds":[{}],"settled":[{}],"marked":[{}]}}"#,
        operation.word(), quoted(&paused.onto), quoted(&paused.branch), list(&paused.conflicts), list(&paused.unresolved),
        paused.kinds.iter().map(|kind| format!("\"{}\"", kind.word())).collect::<Vec<_>>().join(","),
        paused.settled.iter().zip(paused.undoable.iter().chain(std::iter::repeat(&false))).map(|((path, took, kind), undo)| format!(r#"{{"path":{},"took":"{}","kind":"{}","undo":{undo}}}"#, quoted(path), took.word(), kind.word())).collect::<Vec<_>>().join(","),
        list(&paused.marked),
    )
}

fn rows(changes: &Changes) -> String {
    let row = |change: &review::Changed| {
        let number = |n: Option<usize>| n.map_or_else(|| "null".into(), |n| n.to_string());
        let status = if change.file.status == '?' { 'A' } else { change.file.status };
        // Since 0.31, at its end and only of a file staged in part: each
        // half's lines, `[added, removed]` of what is staged and of what is not.
        let halves = change.halves.map_or_else(String::new, |((a, r), (b, s))| format!(r#","stagedLines":[{a},{r}],"unstagedLines":[{b},{s}]"#));
        format!(
            r#"{{"path":{},"from":{},"status":"{status}","staged":{},"unstaged":{},"added":{},"removed":{}{halves}}}"#,
            quoted(&change.file.path), quoted(change.file.from.as_deref().unwrap_or("")), change.staged, change.unstaged,
            number(change.lines.map(|(added, _)| added)), number(change.lines.map(|(_, removed)| removed)),
        )
    };
    changes.files.iter().map(row).collect::<Vec<_>>().join(",")
}

/// A commit as the panel lists it. Since 0.31, at its end: its whole hash,
/// who wrote it, and whether a remote branch has it (true where there is
/// no remote to push to).
pub(super) fn commit(c: &review::Commit, unpushed: Option<&std::collections::HashSet<String>>) -> String {
    let hex = c.key.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let pushed = unpushed.is_none_or(|list| !list.contains(&c.hash));
    format!(r#"{{"key":"{hex}","subject":{},"time":{},"hash":"{}","author":{},"pushed":{pushed}}}"#, quoted(&c.subject), c.time, c.hash, quoted(&c.author))
}

fn recent(folder: &str, head: &str) -> String {
    let list = review::recent(folder, head).unwrap_or_default();
    let unpushed = review::unpushed(folder);
    list.iter().map(|c| commit(c, unpushed.as_ref())).collect::<Vec<_>>().join(",")
}

fn commits(own: &review::Own, folder: &str) -> String {
    let hex = |key: &[u8; 32]| key.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let unpushed = review::unpushed(folder);
    let list: Vec<_> = own.commits.iter().map(|c| commit(c, unpushed.as_ref())).collect();
    format!(
        r#"{{"key":"{}","list":[{}],"more":{},"added":{},"removed":{}}}"#,
        hex(&own.key), list.join(","), own.more, own.added, own.removed,
    )
}
