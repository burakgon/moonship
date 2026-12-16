use super::{CHANGED, github, quoted, remote, ship};
use crate::review::{self, Changes};
use std::os::unix::net::UnixStream;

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
    let (remote, target) = p.push.as_ref().map_or(("", ""), |s| (s.remote.as_str(), s.target.as_str()));
    let pr = server.as_ref().and_then(|s| s.pull.as_ref()).map_or("null", |pr| pr.json.as_str());
    let own = if p.base == p.branch { None } else { review::own(folder, &p.head, &p.base).unwrap_or_default() };
    Ok(format!(
        concat!(
            r#"{{"version":1,"workspace":{},"git":{},"branch":{},"head":{},"base":{},"files":{},"added":{},"removed":{},"#,
            r#""linesComplete":{},"ahead":{},"published":{},"remote":{},"target":{},"repo":{},"refresh":{},"checked":{},"#,
            r#""pr":{},"next":"{}","reason":{},"changes":[{}],"commits":{}}}"#,
        ),
        quoted(id), git, quoted(&p.branch), quoted(p.head.get(..10).unwrap_or("")), quoted(&p.base), p.changes.files.len(),
        p.changes.added, p.changes.removed, p.changes.complete, p.ahead, p.published, quoted(remote), quoted(target),
        quoted(&repo), !repo.is_empty(), server.is_some(), pr, next, quoted(reason), rows(&p.changes),
        own.as_ref().map_or_else(|| "null".into(), commits),
    ))
}

fn rows(changes: &Changes) -> String {
    let row = |change: &review::Changed| {
        let number = |n: Option<usize>| n.map_or_else(|| "null".into(), |n| n.to_string());
        let status = if change.file.status == '?' { 'A' } else { change.file.status };
        format!(
            r#"{{"path":{},"from":{},"status":"{status}","staged":{},"unstaged":{},"added":{},"removed":{}}}"#,
            quoted(&change.file.path), quoted(change.file.from.as_deref().unwrap_or("")), change.staged, change.unstaged,
            number(change.lines.map(|(added, _)| added)), number(change.lines.map(|(_, removed)| removed)),
        )
    };
    changes.files.iter().map(row).collect::<Vec<_>>().join(",")
}

fn commits(own: &review::Own) -> String {
    let hex = |key: &[u8; 32]| key.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let list: Vec<_> = own
        .commits
        .iter()
        .map(|c| format!(r#"{{"key":"{}","subject":{},"time":{}}}"#, hex(&c.key), quoted(&c.subject), c.time))
        .collect();
    format!(
        r#"{{"key":"{}","list":[{}],"more":{},"added":{},"removed":{}}}"#,
        hex(&own.key), list.join(","), own.more, own.added, own.removed,
    )
}
