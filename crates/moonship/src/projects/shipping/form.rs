//! A confirmation names the workspace, its exact push preview, both
//! GitHub refs and the offered form. Only the user supplies the final text.
use super::{CHANGED, TEXT, github, key, quoted, remote, ship};
use crate::projects::{exchange, saved_folder, valid_title};
use crate::{runtime::Runtime, sys, wire::Writer};
use std::fs::File;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;

const FIRST: &str = "Push this branch to GitHub before opening a pull request.";
const BASE: &str = "Publish the starting branch on GitHub or choose a different base in Terminal.";

// A lost answer can precede the PR becoming visible. Serialize forms
// across workers, including shared folders, and invalidate every preview
// of this head before the one write. Only a random nonce lives on disk.
const BUSY: &str = "Check for a pull request already opening on this branch, then refresh.";

fn reserve(repository: &str, branch: &str) -> Result<(File, [u8; 32]), String> {
    let runtime = Runtime::locate();
    runtime.ensure_private().map_err(|_| BUSY)?;
    let slot = key("head", repository, branch.as_bytes());
    let file = File::options().read(true).write(true).create(true).truncate(false).mode(0o600)
        .open(runtime.dir.join(format!("pr-{slot}"))).map_err(|_| BUSY)?;
    if !sys::try_lock(&file).map_err(|_| BUSY)? {
        return Err(BUSY.into());
    }
    let mut nonce = [0; 32];
    if file.read_exact_at(&mut nonce, 0).is_err() {
        nonce = renew(&file)?;
    }
    Ok((file, nonce))
}

fn renew(file: &File) -> Result<[u8; 32], String> {
    let mut nonce = [0; 32];
    sys::random(&mut nonce).and_then(|()| file.write_all_at(&nonce, 0)).map_err(|_| BUSY)?;
    Ok(nonce)
}

fn answer(pull: &remote::Pull, created: bool) -> String {
    format!(r#"{{"version":1,"created":{created},"pr":{}}}"#, pull.json)
}

fn offer(name: &str, subjects: &[String], template: &str) -> Result<(String, String), String> {
    if template.len() > TEXT || template.contains('\0') {
        return Err("Open this pull request on GitHub to use the full repository template.".into());
    }
    let mut body = template.to_owned();
    for subject in subjects.iter().rev() {
        let separator = if body.is_empty() { "" } else if body == template { "\n\n" } else { "\n" };
        if body.len() + separator.len() + 2 + subject.len() > TEXT {
            break;
        }
        body.push_str(separator);
        body.push_str("- ");
        body.push_str(subject);
    }
    let title = std::iter::once(name).chain(subjects.iter().map(String::as_str))
        .find(|s| valid_title(s)).unwrap_or("Update branch");
    Ok((title.into(), body))
}

pub(super) fn run(core: &mut UnixStream, id: &str, folder: &str, args: &[&str]) -> Result<String, String> {
    if let [_, _, title, body] = args
        && (!valid_title(title) || body.len() > TEXT || body.contains('\0'))
    {
        return Err("Use a one-line title up to 512 bytes and a description up to 24 KB.".into());
    }
    let p = ship::progress(folder)?;
    let push = p.push.as_ref().ok_or(p.reason)?;
    let repo = github::repository(&push.destination)
        .map_err(|_| "Open this pull request on your Git server in a browser.")?;
    let _permit = github::Permit::acquire()?;
    let gh = github::Github::connect(repo.clone())?;
    let (reservation, nonce) = reserve(&repo.to_ascii_lowercase(), &push.target)?;
    let server = remote::inspect(&gh, &p, true)?;
    let name = exchange(core, false, &["ship-name", id])?;
    if saved_folder(core, id)? != folder || ship::push_preview(folder).as_ref() != Ok(push) {
        return Err(CHANGED.into());
    }
    if let Some(pr) = &server.pull {
        super::merged::observe(id, push, pr);
        return Ok(answer(pr, false));
    }
    if !server.write {
        return Err("Sign in to GitHub with an account that has push access to this repository.".into());
    }
    if server.head.as_ref() != Some(&p.head) {
        return Err(FIRST.into());
    }
    if server.base == push.target || server.start.is_empty() {
        return Err(BASE.into());
    }
    let subjects = p.subjects(folder, &server.start)?;
    if subjects.is_empty() {
        return Err("Make a commit on this branch before opening a pull request.".into());
    }
    let (title, body) = offer(&name, &subjects, &server.template)?;
    let mut w = Writer::default();
    w.tag(1).bytes(&nonce).bytes(&push.fingerprint()).str(&repo).str(&server.repository).str(&server.base)
        .str(&server.start).str(&title).str(&body);
    let seen = key("pr", id, &w.finish());
    let [given, mode, title, body] = args else {
        return Ok(format!(
            r#"{{"version":1,"key":"{seen}","repo":{},"branch":{},"head":"{}","target":{},"base":{},"title":{},"body":{},"draft":false}}"#,
            quoted(&repo), quoted(&p.branch), push.head, quoted(&push.target), quoted(&server.base), quoted(&title), quoted(&body),
        ));
    };
    if *given != seen {
        return Err(CHANGED.into());
    }
    renew(&reservation)?;
    match server.create(&gh, &p, *mode == "draft", title, body) {
        Ok(pr) => Ok(answer(&pr, true)),
        // The request may have succeeded. Only read again, never retry a write.
        Err(reason) => match remote::inspect(&gh, &p, false) {
            Ok(s) if s.repository == server.repository => s.pull.map(|pr| answer(&pr, false)).ok_or(reason),
            _ => Err(reason),
        },
    }
}
