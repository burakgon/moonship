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

/// How many files a sentence names; where it would name more, it says
/// where to see them all.
const NAMED: usize = 6;

/// Files by name in a sentence: a few, then how many more, which `git
/// status` in Terminal shows.
fn named(paths: &[String]) -> String {
    let mut names: Vec<String> = paths.iter().take(NAMED).map(|path| format!("“{}”", ship::shown(path))).collect();
    if paths.len() > NAMED {
        names.push(format!("and {} more, which git status in Terminal shows", paths.len() - NAMED));
    }
    names.join(", ")
}

/// Why a rebase that still runs commands between its commits is gone on
/// with in Terminal.
pub(super) fn commands(runs: usize) -> String {
    let what = if runs == 1 { "a command".to_owned() } else { format!("{runs} commands") };
    format!("This rebase still runs {what} between its commits, which can take longer than Moonship waits for Git. Go on in Terminal, in the project’s folder: git rebase --continue")
}

/// Files Git was told to take as unchanged that changed, by name, with the
/// command that undoes the mark.
pub(super) fn hidden(folder: &str) -> String {
    let paths = ship::hidden(folder).unwrap_or_default();
    let Some(first) = paths.first() else { return ship::HIDDEN.into() };
    let mut names: Vec<String> = paths.iter().take(NAMED).map(|path| format!("“{}”", ship::shown(path))).collect();
    if paths.len() > NAMED {
        names.push(format!("and {} more, which git ls-files -v in Terminal marks with a small letter", paths.len() - NAMED));
    }
    let (these, have) = if paths.len() == 1 { ("This file is", "it has") } else { ("These files are", "they have") };
    format!(
        "{these} marked assume-unchanged in Git, and {have} changed, so Git would write over {}: {}. Undo the mark in Terminal with git update-index --no-assume-unchanged -- “{}”{}, then try again.",
        if paths.len() == 1 { "it" } else { "them" },
        names.join(", "),
        ship::shown(first),
        if paths.len() == 1 { "" } else { " and the same for each" },
    )
}

/// A step whose keeping in the stash was stopped after Git kept the files:
/// the entry, by its words and commit, and the way back.
pub(super) fn kept_cut(folder: &str) -> String {
    match ship::newest_entry(folder) {
        Some((id, said)) => {
            let short = id.get(..10).unwrap_or(&id);
            format!(
                "Git was stopped while it kept the files in its stash, after it had put them there: they are in the entry “{}” ({short}). Look at the folder in Terminal: git stash apply {short} brings back what is not there.",
                ship::shown(&said)
            )
        }
        None => ship::KEPT_CUT.into(),
    }
}

/// Why going on, or going back, would not be done: the files in the way.
fn held_by(action: &str, p: &ship::Resume, folder: &str) -> Result<(), String> {
    if action == "continue" && p.operation == ship::Operation::Rebase {
        if p.runs > 0 {
            return Err(commands(p.runs));
        }
        if let Some(words) = ship::commit_first(folder) {
            return Err(words);
        }
        if !p.unstaged.is_empty() {
            return Err(format!("Git will not go on while these files have changes that are not staged: {}. Stage or stash them, then Continue.", named(&p.unstaged)));
        }
    }
    // A file Git is told to take as unchanged is named first: a stash, the
    // way out below, would write over it.
    if action == "abort" && !p.hidden.is_empty() {
        return Err(hidden(folder));
    }
    if action == "abort" && !p.lost.is_empty() {
        // Each way out is one Git takes there: it keeps no stash while a
        // file is in conflict, and a merge, a cherry-pick or a revert
        // aborts keeping what is not staged.
        let then = if p.operation != ship::Operation::Rebase {
            "Unstage them first, in Terminal (git restore --staged with their names): Git keeps what is not staged when it aborts."
        } else if p.unresolved.is_empty() && p.resolved.is_empty() {
            "Stash them first, in Terminal (git stash push --include-untracked), then Abort: git stash pop brings them back after."
        } else {
            "Git keeps no stash while a file is in conflict: settle each conflict here first, then stash them in Terminal (git stash push --include-untracked) and Abort. git stash pop brings them back after."
        };
        return Err(format!("Aborting the {} would throw away these files, which are not saved anywhere: {}. {then}", p.operation.word(), named(&p.lost)));
    }
    Ok(())
}

/// The repository's own settings that run programs, as the panel's card and
/// the phones show them: each whole, the file it is in, whether it changes
/// with what is pulled, and what it was when last allowed.
pub(super) fn programs_json(folder: &str) -> Result<String, String> {
    let p = ship::programs(folder)?;
    let before = p.before.as_deref().unwrap_or_default();
    let list: Vec<String> = p
        .listed
        .iter()
        .map(|program| {
            let was = before.iter().find(|(key, _)| *key == program.key).map(|(_, value)| value);
            let was = match was {
                Some(value) if *value == program.value => "null".to_owned(),
                Some(value) => quoted(value),
                None if p.before.is_some() => r#""""#.to_owned(),
                None => "null".to_owned(),
            };
            // Since 0.29's last round, at the end: a hook of the Git
            // folder, by its name and its sha256, rather than a setting.
            format!(
                r#"{{"key":{},"value":{},"file":{},"moves":{},"was":{was}{}}}"#,
                quoted(&program.key), quoted(&program.value), quoted(&program.file), program.moves, if program.hook { r#","hook":true"# } else { "" },
            )
        })
        .collect();
    let gone: Vec<String> = before.iter().filter(|(key, _)| !p.listed.iter().any(|program| program.key == *key)).map(|(key, _)| quoted(key)).collect();
    Ok(format!(
        r#"{{"version":1,"hash":"{}","allowed":{},"file":{},"list":[{}],"gone":[{}]}}"#,
        p.hex(), p.clear(), quoted(&p.file), list.join(","), gone.join(","),
    ))
}

/// The words of a refusal where the repository's settings run programs
/// that were not allowed: which settings, and where to allow them.
pub(super) fn unallowed(folder: &str) -> String {
    let listed = ship::programs(folder).map(|p| p.listed).unwrap_or_default();
    let mut unique: Vec<String> = Vec::new();
    for program in &listed {
        let name = if program.hook { format!("the hook {}", program.key) } else { program.key.clone() };
        if !unique.contains(&name) {
            unique.push(name);
        }
    }
    if unique.is_empty() {
        return ship::UNALLOWED.into();
    }
    format!(
        "{}: {}. Moonship runs none of them until you allow it in the Moonship window on a computer, in Moonship 0.29 or later: press Allow in the project’s Changes panel.",
        ship::programs::heading(listed.iter().any(|program| !program.hook), listed.iter().any(|program| program.hook)),
        unique.join(", "),
    )
}

/// The words where the repository's work tree is another folder than the
/// project's: both folders.
pub(super) fn elsewhere(folder: &str) -> String {
    match ship::programs::top_of(folder) {
        Some(top) => format!(
            "This repository’s settings (core.worktree) put its files in {top}, and this project’s folder {folder} is not in it, so Moonship runs no Git here. Look at it in Terminal."
        ),
        None => ship::programs::ELSEWHERE.into(),
    }
}

/// The second look, inside the step: a program in one of the Terminals is
/// refused here too, in the Core's words (0.31). A Core of before 0.29
/// cannot tell: refused.
pub(super) fn person(core: &mut UnixStream, cannot: &str) -> Result<(), String> {
    match crate::tasks::caller(core, false)? {
        crate::tasks::Caller::Person => Ok(()),
        crate::tasks::Caller::Program(_) => Err(crate::who::Who::Program(None).refusal(cannot)),
    }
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
            held_by(action, &p, folder)?;
            // Since 0.29 also the commands a rebase still runs between its
            // commits, which going on runs: each once and whole, how many
            // times it runs, how many runs there are in all, and whether
            // they could all be told.
            let going = action == "continue";
            let commands: Vec<String> = p.commands.iter().filter(|_| going).map(|(command, times)| format!(r#"{{"command":{},"times":{times}}}"#, quoted(command))).collect();
            Ok(format!(
                r#"{{"version":1,"key":"{}","operation":"{}","onto":{},"branch":{},"resolved":[{}],"unresolved":[{}],"hooks":{},"commands":[{}],"runs":{},"whole":{}}}"#,
                key(action, id, &p.fingerprint()), p.operation.word(), quoted(&p.onto), quoted(&p.branch), list(&p.resolved), list(&p.unresolved),
                going && p.hooks, commands.join(","), if going { p.runs } else { 0 }, !going || p.whole,
            ))
        }
        ("continue" | "abort", [given]) => {
            let p = ship::resume_preview(folder)?;
            held_by(action, &p, folder)?;
            confirmed(core, id, folder, given, &key(action, id, &p.fingerprint()))?;
            Ok(message(if action == "continue" { ship::proceed(p)? } else { ship::abort(p)? }))
        }
        ("discard", []) => {
            let p = ship::discard_preview(folder)?;
            // Each file with what discarding does to it, for the words of
            // the question that this key confirms, and with a key of its own
            // (0.41): the keys of those chosen confirm these alone, whatever
            // is written beside them meanwhile.
            let files: Vec<String> = p.files.iter().enumerate()
                .map(|(at, (path, from, kind))| format!(
                    r#"{{"path":{},"from":{},"kind":"{kind}","key":"{}"}}"#,
                    quoted(path), quoted(from), key(action, id, &p.fingerprint_of(at)),
                ))
                .collect();
            Ok(format!(
                r#"{{"version":1,"key":"{}","branch":{},"paths":[{}],"files":[{}]}}"#,
                key(action, id, &p.fingerprint()), quoted(&p.branch), list(&p.paths), files.join(","),
            ))
        }
        ("discard", [given] | [given, "--", _, ..]) => {
            person(core, crate::who::GIT_PERSON)?;
            let p = ship::discard_preview(folder)?;
            let whole = key(action, id, &p.fingerprint());
            let seen = match rest.get(2..) {
                Some(files) if *given != whole => p.chosen(files).map(|at| key(action, id, &p.fingerprint_of(at))).collect::<Vec<_>>().join(","),
                _ => whole,
            };
            confirmed(core, id, folder, given, &seen)?;
            let name = super::super::exchange(core, false, &["ship-name", id]).unwrap_or_default();
            // A folder with no workspace name is named by its branch, as the
            // stash entry is.
            let label = format!("Discarded from {}", if name.trim().is_empty() { p.branch.trim() } else { name.trim() });
            let (kept, count) = ship::discard(p, rest.get(2..), &name)?;
            let files = if count == 1 { "1 file".to_owned() } else { format!("{count} files") };
            if kept.is_empty() {
                return Ok(message(format!("Discarded {files}.")));
            }
            Ok(format!(
                r#"{{"version":1,"message":{},"kept":"{kept}","stash":{}}}"#,
                quoted(&format!("Discarded {files}. They are in Git’s stash as “{}”.", label.trim_end_matches(' '))), quoted(&label),
            ))
        }
        // Since 0.31: what a person stages, takes back out of the index and
        // throws away, by file, by hunk and by line. A hunk is named by its
        // `@@` line and the digest of its lines as they were seen.
        ("stage", ["--", paths @ ..]) if !paths.is_empty() => {
            ship::staging::stage(folder, paths)?;
            Ok(message(String::new()))
        }
        ("unstage", ["--", paths @ ..]) if !paths.is_empty() => {
            ship::staging::unstage(folder, paths)?;
            Ok(message(String::new()))
        }
        ("stage-all", []) => {
            ship::staging::stage_all(folder)?;
            Ok(message(String::new()))
        }
        ("unstage-all", []) => {
            ship::staging::unstage_all(folder)?;
            Ok(message(String::new()))
        }
        ("halves", [path]) => {
            let (staged, unstaged) = ship::staging::halves(folder, path)?;
            Ok(format!(r#"{{"version":1,"staged":{},"unstaged":{}}}"#, quoted(&staged), quoted(&unstaged)))
        }
        ("stage-hunk" | "unstage-hunk", [path, header, seen]) => {
            ship::staging::hunk(folder, path, header, seen, action == "unstage-hunk", None)?;
            Ok(message(String::new()))
        }
        ("stage-lines" | "unstage-lines", [path, header, seen, lines]) => {
            let chosen = lines.split(',').map(|n| n.trim().parse::<usize>()).collect::<Result<Vec<_>, _>>().map_err(|_| "Choose lines that were added or removed.")?;
            ship::staging::hunk(folder, path, header, seen, action == "unstage-lines", Some(&chosen))?;
            Ok(message(String::new()))
        }
        ("discard-hunk", [path, header, seen]) => {
            person(core, crate::who::GIT_PERSON)?;
            let kept = ship::staging::discard_hunk(folder, path, header, seen)?;
            Ok(format!(r#"{{"version":1,"message":"","undo":"{kept}"}}"#))
        }
        ("restore-hunk", [kept]) => {
            ship::staging::restore_hunk(folder, kept)?;
            Ok(message(String::new()))
        }
        // Since 0.31: a commit's menu, the stash, and a repository's
        // beginning.
        ("log", [skip, count] | [skip, count, _]) => {
            let (skip, count) = (skip.parse().unwrap_or(0), count.parse::<usize>().unwrap_or(20).clamp(1, 200));
            let base = rest.get(2).copied().unwrap_or("");
            let head = crate::review::ship::steps::head(folder);
            let (list, more) = crate::review::page(folder, &head, base, skip, count)?;
            let unpushed = crate::review::unpushed(folder);
            let list: Vec<String> = list.iter().map(|c| super::status::commit(c, unpushed.as_ref())).collect();
            Ok(format!(r#"{{"version":1,"commits":[{}],"more":{more}}}"#, list.join(",")))
        }
        ("revert", [hash]) => Ok(message(ship::steps::revert(folder, hash)?)),
        ("cherry-pick", [hash, branch]) => Ok(message(ship::steps::cherry_pick(folder, hash, branch)?)),
        ("checkout", [hash]) => Ok(message(ship::steps::checkout(folder, hash)?)),
        ("stash", [text]) => Ok(message(ship::steps::stash(folder, text)?)),
        ("stashes", []) => {
            let list: Vec<String> = ship::steps::stashes(folder)?
                .iter()
                .map(|s| format!(r#"{{"hash":"{}","ref":{},"message":{},"time":{}}}"#, s.hash, quoted(&s.name), quoted(&s.message), s.time))
                .collect();
            Ok(format!(r#"{{"version":1,"stashes":[{}]}}"#, list.join(",")))
        }
        ("stash-apply", [hash]) => Ok(message(ship::steps::stash_apply(folder, hash)?)),
        ("stash-drop", [hash]) => {
            person(core, crate::who::GIT_PERSON)?;
            Ok(message(ship::steps::stash_drop(folder, hash)?))
        }
        ("init", []) => {
            super::super::repositories::none_in(folder)?;
            Ok(message(ship::steps::init(folder)?))
        }
        // Its question names the files that look like keys in what the
        // first push would send.
        ("publish", []) => {
            let found: Vec<String> = ship::steps::secrets_to_push(folder)?.iter().map(|path| quoted(path)).collect();
            Ok(format!(r#"{{"version":1,"secrets":[{}]}}"#, found.join(",")))
        }
        ("publish", [name, how @ ("private" | "public")]) => {
            person(core, crate::who::PUBLISH_PERSON)?;
            Ok(message(ship::steps::publish(folder, name, *how == "private")?))
        }
        ("restore", [stash]) => {
            let (count, lost) = ship::restore(folder, stash)?;
            let words = if count == 1 { "Brought back 1 file.".into() } else { format!("Brought back {count} files.") };
            Ok(message(words + &ship::not_put_back(&lost)))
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
        // Since 0.29: the repository's own settings that run programs, and
        // whether they were allowed; and a person's Allow of them, as they
        // were shown.
        ("programs", []) => Ok(programs_json(folder)?),
        // Who asks was looked at before: the window alone.
        ("allow-programs", [shown]) => {
            ship::allow(folder, shown)?;
            Ok(message("Allowed for this repository: Moonship runs its settings’ programs as Git does.".into()))
        }
        ("forget-programs", []) => {
            ship::disallow(folder)?;
            Ok(message("Moonship asks again before it runs this repository’s own Git hooks: allow them again to run them.".into()))
        }
        ("refused", []) => {
            let said = ship::refused(folder);
            Ok(format!(r#"{{"version":1,"output":{}}}"#, said.as_deref().map_or_else(|| "null".into(), quoted)))
        }
        ("branches", []) => {
            let p = ship::branches(folder)?;
            Ok(format!(
                r#"{{"version":1,"key":"{}","current":{},"changed":{},"local":[{}],"remote":[{}],"held":{{{}}},"merged":[{}]}}"#,
                key("switch", id, &p.fingerprint()), quoted(&p.current), p.changed, list(&p.local), list(&p.remote),
                p.held.iter().map(|(branch, folder)| format!("{}:{}", quoted(branch), quoted(folder))).collect::<Vec<_>>().join(","),
                list(&p.merged),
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
