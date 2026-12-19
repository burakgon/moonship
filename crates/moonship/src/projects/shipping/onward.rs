//! The verbs of 0.29 that take a workspace's work the rest of the way: a
//! look at its remote, pull, update from the base, go on with or abort a
//! paused operation, discard and undo, amend, the words of a refused hook,
//! another branch in a project's own folder, and one file of a conflict
//! settled. Each one that changes
//! something has its preview and key, as commit and push do.
use super::{CHANGED, TEXT, key, message, quoted};
use crate::review::ship;
use std::os::unix::net::UnixStream;

fn list(paths: &[String]) -> String {
    paths.iter().map(|path| quoted(path)).collect::<Vec<_>>().join(",")
}

/// The key a preview gave, and whether the folder is still the one it was.
fn confirmed(core: &mut UnixStream, id: &str, folder: &str, given: &str, seen: &str) -> Result<(), String> {
    if given != seen || super::super::saved_folder(core, id)? != folder {
        return Err(CHANGED.into());
    }
    Ok(())
}

fn way(action: &str) -> ship::Way {
    if action == "pull" { ship::Way::Pull } else { ship::Way::Update }
}

pub(super) fn run(core: &mut UnixStream, id: &str, folder: &str, action: &str, rest: &[&str]) -> Result<String, String> {
    match (action, rest) {
        ("fetch", []) => Ok(message(ship::fetch(folder, 30)?)),
        // Since 0.29: how long the remote has to answer, which grows after
        // a look that took longer.
        ("fetch", [seconds]) => Ok(message(ship::fetch(folder, seconds.parse().unwrap_or(30))?)),
        ("pull" | "update", []) => {
            let p = ship::bring_preview(folder, way(action))?;
            let how = if p.outgoing == 0 { "fast-forward" } else if p.rebases { "rebase" } else { "merge" };
            Ok(format!(
                r#"{{"version":1,"key":"{}","branch":{},"from":{},"base":{},"tip":"{}","incoming":{},"outgoing":{},"how":"{how}","published":{},"rebase":{},"touching":[{}]}}"#,
                key(action, id, &p.fingerprint()), quoted(&p.branch), quoted(&p.from), quoted(&p.base), p.tip(), p.incoming, p.outgoing,
                p.published, action == "update" && !p.published, list(&p.touching),
            ))
        }
        ("pull", [given]) | ("update", [given] | [given, "merge" | "rebase"]) => {
            let p = ship::bring_preview(folder, way(action))?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            Ok(message(ship::bring(p, rest.get(1) == Some(&"rebase"))?))
        }
        ("continue" | "abort", []) => {
            let p = ship::resume_preview(folder)?;
            // Since 0.29 also the commands a rebase still runs between its
            // commits, which going on runs.
            let commands = if action == "continue" { list(&p.commands) } else { String::new() };
            Ok(format!(
                r#"{{"version":1,"key":"{}","operation":"{}","onto":{},"branch":{},"resolved":[{}],"unresolved":[{}],"hooks":{},"commands":[{commands}]}}"#,
                key(action, id, &p.fingerprint()), p.operation.word(), quoted(&p.onto), quoted(&p.branch), list(&p.resolved), list(&p.unresolved),
                action == "continue" && p.hooks,
            ))
        }
        ("continue" | "abort", [given]) => {
            let p = ship::resume_preview(folder)?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            Ok(message(if action == "continue" { ship::proceed(p)? } else { ship::abort(p)? }))
        }
        ("discard", []) => {
            let p = ship::discard_preview(folder)?;
            // Each file with what discarding does to it, for the words of
            // the question that this key confirms.
            let files: Vec<String> = p.files.iter()
                .map(|(path, from, kind)| format!(r#"{{"path":{},"from":{},"kind":"{kind}"}}"#, quoted(path), quoted(from)))
                .collect();
            Ok(format!(
                r#"{{"version":1,"key":"{}","branch":{},"paths":[{}],"files":[{}]}}"#,
                key(action, id, &p.fingerprint()), quoted(&p.branch), list(&p.paths), files.join(","),
            ))
        }
        ("discard", [given] | [given, "--", _, ..]) => {
            let p = ship::discard_preview(folder)?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            let name = super::super::exchange(core, false, &["ship-name", id]).unwrap_or_default();
            // A folder with no workspace name is named by its branch, as the
            // stash entry is.
            let label = format!("Discarded from {}", if name.trim().is_empty() { p.branch.trim() } else { name.trim() });
            let (kept, count) = ship::discard(p, rest.get(2..), &name)?;
            let files = if count == 1 { "1 file".to_owned() } else { format!("{count} files") };
            Ok(format!(
                r#"{{"version":1,"message":{},"kept":"{kept}","stash":{}}}"#,
                quoted(&format!("Discarded {files}. They are in Git’s stash as “{}”.", label.trim_end_matches(' '))), quoted(&label),
            ))
        }
        ("restore", [stash]) => {
            let count = ship::restore(folder, stash)?;
            Ok(message(if count == 1 { "Brought back 1 file.".into() } else { format!("Brought back {count} files.") }))
        }
        ("amend", []) => {
            let p = ship::amend_preview(folder)?;
            let c = &p.staged;
            Ok(format!(
                r#"{{"version":1,"key":"{}","branch":{},"head":"{}","message":{},"on":{},"paths":[{}],"unstaged":[{}],"hooks":{},"signed":{}}}"#,
                key(action, id, &c.fingerprint()), quoted(&c.branch), c.head, quoted(&p.message), quoted(&p.on), list(&c.paths),
                list(&p.unstaged), c.hooks, c.signed,
            ))
        }
        ("amend", [given, text] | [given, text, "--", ..]) => {
            if text.len() > TEXT || text.trim().is_empty() || text.contains('\0') {
                return Err("Write a commit message of up to 24 KB.".into());
            }
            let p = ship::staged(folder)?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            Ok(message(ship::amend(p, text, rest.get(3..))?))
        }
        ("resolve", []) => {
            let p = ship::resume_preview(folder)?;
            let kinds: Vec<String> = p.kinds.iter().map(|(path, kind)| format!("{}:\"{}\"", quoted(path), kind.word())).collect();
            Ok(format!(
                r#"{{"version":1,"key":"{}","operation":"{}","onto":{},"branch":{},"kinds":{{{}}}}}"#,
                key(action, id, &p.fingerprint()), p.operation.word(), quoted(&p.onto), quoted(&p.branch), kinds.join(","),
            ))
        }
        ("resolve", [given, how, path]) => {
            let how = ship::Settle::read(how).ok_or(super::super::UNKNOWN)?;
            let p = ship::resume_preview(folder)?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            Ok(message(ship::settle(p, path, how)?))
        }
        ("refused", []) => {
            let said = ship::refused(folder);
            Ok(format!(r#"{{"version":1,"output":{}}}"#, said.as_deref().map_or_else(|| "null".into(), quoted)))
        }
        ("branches", []) => {
            let p = ship::branches(folder)?;
            Ok(format!(
                r#"{{"version":1,"key":"{}","current":{},"changed":{},"local":[{}],"remote":[{}],"held":{{{}}}}}"#,
                key("switch", id, &p.fingerprint()), quoted(&p.current), p.changed, list(&p.local), list(&p.remote),
                p.held.iter().map(|(branch, folder)| format!("{}:{}", quoted(branch), quoted(folder))).collect::<Vec<_>>().join(","),
            ))
        }
        ("switch", [given, to, how @ ..]) => {
            let (new, keep) = match how {
                [] | ["carry"] => (false, false),
                ["keep"] => (false, true),
                ["new"] | ["new", "carry"] => (true, false),
                ["new", "keep"] => (true, true),
                _ => return Err(super::super::UNKNOWN.into()),
            };
            let p = ship::branches(folder)?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            Ok(message(ship::switch(p, to, new, keep)?))
        }
        _ => Err(super::super::UNKNOWN.into()),
    }
}
