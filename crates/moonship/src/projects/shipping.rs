//! Projects workers on the computer with the workspace. Only an ID goes
//! to the Core, where project_request checks the caller and the folder.
use super::github;
use crate::json::quoted;
use crate::review::ship;
use crate::wire::Writer;
use std::os::unix::net::UnixStream;

mod form;
pub(super) mod light;
pub(crate) use light::ONLY_HERE;
/// The form's answer where its branch is not on GitHub yet (0.31: the
/// form offers to push it first).
pub(crate) use form::FIRST as UNPUSHED;
pub(super) mod merged;
mod onward;
mod remote;
mod status;

/// How long a message or a description can be.
pub(crate) use remote::UNSURE;

pub(crate) const TEXT: usize = 24 << 10;
pub(crate) const CHANGED: &str = "The workspace or Git changed since the preview. Review it again.";

pub(super) fn input() -> Result<String, String> {
    use std::io::Read;
    let mut text = String::new();
    std::io::stdin().take(TEXT as u64 + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    Ok(text)
}

fn key(action: &str, id: &str, receipt: &[u8]) -> String {
    let mut w = Writer::default();
    w.tag(1).str(action).str(id).bytes(receipt);
    crate::sys::sha256(&w.finish()).iter().map(|b| format!("{b:02x}")).collect()
}

fn message(result: String) -> String {
    format!(r#"{{"version":1,"message":{}}}"#, quoted(&result))
}

pub(super) fn run(mut core: UnixStream, args: &[&str]) -> Result<String, String> {
    let [action, id, rest @ ..] = args else { return Err(super::UNKNOWN.into()) };
    if matches!((*action, rest), ("ship", ["--repositories"])) {
        return light::read(&mut core, id);
    }
    // A repository is made around all that a folder without Git holds; any
    // other step is of the repository `id` names, or of the row's first.
    let mut folder = if *action == "init" { super::saved_place(&mut core, id)? } else { super::saved_folder(&mut core, id)? };
    // One that was cloned into a project without Git since it was added.
    if *action == "ship" && super::checkout::describe(&folder).is_none() && super::repositories::look_in(&mut core, &folder) {
        folder = super::saved_folder(&mut core, id)?;
    }
    // A step refused for the repository's own programs says which settings
    // they are, and where they are allowed.
    run_in(core, action, id, rest, &folder).map_err(|reason| match reason.as_str() {
        ship::UNALLOWED => onward::unallowed(&folder),
        ship::programs::ELSEWHERE => onward::elsewhere(&folder),
        ship::HIDDEN => onward::hidden(&folder),
        ship::KEPT_CUT => onward::kept_cut(&folder),
        _ => reason,
    })
}

fn run_in(mut core: UnixStream, action: &str, id: &str, rest: &[&str], folder: &str) -> Result<String, String> {
    let folder = folder.to_owned();
    match (action, rest) {
        ("pr", [] | [_, "ready" | "draft", _, _, ..]) => form::run(&mut core, id, &folder, rest),
        ("pr-choices", []) => form::choices(&folder),
        ("ship", [] | ["--refresh"]) => status::report(&mut core, id, &folder, !rest.is_empty()),
        ("commit", []) => {
            let p = ship::choice(&folder)?;
            if p.staged.paths.len().max(p.unstaged.len()) > 10_000 {
                return Err("Commit a smaller group of files.".into());
            }
            // The workspace's name, where it is words: a branch's name says
            // less than nothing at all, which the agent can write from.
            let name = if p.first { super::exchange(&mut core, false, &["ship-name", id])? } else { String::new() };
            let name = if name.trim().contains(char::is_whitespace) { name } else { String::new() };
            let list = |paths: &[String]| paths.iter().map(|path| quoted(path)).collect::<Vec<_>>().join(",");
            Ok(format!(
                r#"{{"version":1,"key":"{}","branch":{},"head":"{}","paths":[{}],"unstaged":[{}],"message":{},"hooks":{},"signed":{}}}"#,
                key(action, id, &p.staged.fingerprint()), quoted(&p.staged.branch), p.staged.head, list(&p.staged.paths),
                list(&p.unstaged), quoted(&name), p.staged.hooks, p.staged.signed,
            ))
        }
        // Since 0.31: what is staged, committed on a new branch made from
        // here first, as "Make a branch first" asks on the default branch.
        ("commit", [given, text, "--branch", name]) => {
            if text.len() > TEXT || text.trim().is_empty() || text.contains('\0') {
                return Err("Write a commit message of up to 24 KB.".into());
            }
            let p = ship::commit_preview(&folder)?;
            if *given != key(action, id, &p.fingerprint()) || super::saved_folder(&mut core, id)? != folder {
                return Err(CHANGED.into());
            }
            ship::steps::branch_here(&folder, name)?;
            let p = ship::commit_preview(&folder)?;
            Ok(message(ship::commit(p, text).map(|said| format!("On the new branch {name}: {said}"))?))
        }
        ("commit", [given, text] | [given, text, "--", _, ..]) => {
            if text.len() > TEXT || text.trim().is_empty() || text.contains('\0') {
                return Err("Write a commit message of up to 24 KB.".into());
            }
            let files = rest.get(3..);
            let p = if files.is_some() { ship::staged(&folder)? } else { ship::commit_preview(&folder)? };
            if *given != key(action, id, &p.fingerprint()) || super::saved_folder(&mut core, id)? != folder {
                return Err(CHANGED.into());
            }
            Ok(message(match files {
                Some(files) => ship::commit_files(p, text, files)?,
                None => ship::commit(p, text)?,
            }))
        }
        ("push", [] | [_] | [_, "replace"] | [_, "replace", _]) => {
            let p = ship::push_preview(&folder)?;
            let seen = key(action, id, &p.fingerprint());
            if let [given, how @ ..] = rest {
                // A question showed where the remote branch was: a fetch
                // since may have brought a commit nobody saw.
                if let [_, lease] = how
                    && p.tip() != *lease
                {
                    return Err(format!("{}/{} changed while you were asked: look again.", p.remote, p.target));
                }
                if *given != seen || super::saved_folder(&mut core, id)? != folder {
                    return Err(CHANGED.into());
                }
                // A push takes another's place only when that is asked for,
                // and only by a person (0.31).
                if !how.is_empty() {
                    onward::person(&mut core, crate::who::GIT_PERSON)?;
                }
                return Ok(message(if how.is_empty() { ship::push(p)? } else { ship::replace(p)? }));
            }
            Ok(format!(
                r#"{{"version":1,"key":"{seen}","branch":{},"head":"{}","remote":{},"target":{},"destination":{},"setUpstream":{},"hooks":{},"signed":{},"replaces":{},"lease":"{}","replacing":{}}}"#,
                quoted(&p.branch), p.head, quoted(&p.remote), quoted(&p.target), quoted(&p.destination),
                p.set_upstream, p.hooks, p.signed, p.replaces, p.lease, p.replacing(),
            ))
        }
        (action, rest) => onward::run(&mut core, id, &folder, action, rest),
    }
}
