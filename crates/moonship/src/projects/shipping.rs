//! Projects workers on the computer with the workspace. Only an ID goes
//! to the Core, where project_request checks the caller and the folder.
use super::github;
use crate::json::quoted;
use crate::review::ship;
use crate::wire::Writer;
use std::os::unix::net::UnixStream;

const TEXT: usize = 24 << 10;
const CHANGED: &str = "The workspace or Git changed since the preview. Review it again.";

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
    let folder = super::saved_folder(&mut core, id)?;
    match (*action, rest) {
        ("ship", [] | ["--refresh"]) => Ok(status(id, &folder)),
        ("commit", [] | [_, _]) => {
            let p = ship::commit_preview(&folder)?;
            if p.paths.len() > 10_000 {
                return Err("Commit a smaller group of staged files.".into());
            }
            let seen = key(action, id, &p.fingerprint());
            if let [given, text] = rest {
                if text.len() > TEXT || text.trim().is_empty() || text.contains('\0') {
                    return Err("Write a commit message of up to 24 KB.".into());
                }
                if *given != seen || super::saved_folder(&mut core, id)? != folder {
                    return Err(CHANGED.into());
                }
                return Ok(message(ship::commit(p, text)?));
            }
            let paths = p.paths.iter().map(|path| quoted(path)).collect::<Vec<_>>().join(",");
            Ok(format!(
                r#"{{"version":1,"key":"{seen}","branch":{},"head":"{}","paths":[{paths}],"hooks":{},"signed":{}}}"#,
                quoted(&p.branch), p.head, p.hooks, p.signed,
            ))
        }
        ("push", [] | [_]) => {
            let p = ship::push_preview(&folder)?;
            let seen = key(action, id, &p.fingerprint());
            if let [given] = rest {
                if *given != seen || super::saved_folder(&mut core, id)? != folder {
                    return Err(CHANGED.into());
                }
                return Ok(message(ship::push(p)?));
            }
            Ok(format!(
                r#"{{"version":1,"key":"{seen}","branch":{},"head":"{}","remote":{},"target":{},"destination":{},"setUpstream":{},"hooks":{},"signed":{}}}"#,
                quoted(&p.branch), p.head, quoted(&p.remote), quoted(&p.target), quoted(&p.destination),
                p.set_upstream, p.hooks, p.signed,
            ))
        }
        _ => Err(super::UNKNOWN.into()),
    }
}

fn status(id: &str, folder: &str) -> String {
    let p = ship::progress(folder).unwrap_or_else(|reason| {
        let mut p = ship::Progress { reason, ..Default::default() };
        if let Some((_, branch)) = super::checkout::describe(folder) {
            p.branch = branch;
        } else {
            p.reason = "Open a Git checkout or initialize this folder with git init.";
        }
        p
    });
    let (remote, target, repo) = match &p.push {
        Some(push) => (push.remote.as_str(), push.target.as_str(), github::repository(&push.destination).unwrap_or_default()),
        None => ("", "", String::new()),
    };
    let (next, reason) = if p.blocked {
        ("none", p.reason)
    } else if p.files > 0 {
        ("commit", "")
    } else if !p.reason.is_empty() {
        ("none", p.reason)
    } else if p.behind {
        ("none", "Bring this branch up to date with its remote in Terminal.")
    } else if p.ahead > 0 {
        ("push", "")
    } else if repo.is_empty() {
        ("none", "Open the pull request on your Git server in a browser.")
    } else {
        ("none", "")
    };
    format!(
        concat!(
            r#"{{"version":1,"workspace":{},"branch":{},"head":{},"base":{},"files":{},"added":{},"removed":{},"#,
            r#""ahead":{},"published":{},"remote":{},"target":{},"repo":{},"refresh":{},"checked":false,"#,
            r#""pr":null,"next":"{}","reason":{}}}"#,
        ),
        quoted(id), quoted(&p.branch), quoted(p.head.get(..10).unwrap_or("")), quoted(&p.base), p.files, p.added, p.removed,
        p.ahead, p.published, quoted(remote), quoted(target), quoted(&repo), !repo.is_empty(), next, quoted(reason),
    )
}
