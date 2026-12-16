//! Projects workers on the computer with the workspace. Only an ID goes
//! to the Core, where project_request checks the caller and the folder.
use super::github;
use crate::json::quoted;
use crate::review::ship;
use crate::wire::Writer;
use std::os::unix::net::UnixStream;

mod form;
pub(super) mod merged;
mod remote;
mod status;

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
        ("pr", [] | [_, "ready" | "draft", _, _]) => form::run(&mut core, id, &folder, rest),
        ("ship", [] | ["--refresh"]) => status::report(&mut core, id, &folder, !rest.is_empty()),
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
