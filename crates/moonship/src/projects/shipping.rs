//! Projects workers on the computer with the workspace. Only an ID goes
//! to the Core, where project_request checks the caller and the folder.
use crate::json::quoted;
use crate::review::ship;
use crate::wire::Writer;
use std::os::unix::net::UnixStream;

const CHANGED: &str = "The workspace or Git changed since the preview. Review it again.";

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
