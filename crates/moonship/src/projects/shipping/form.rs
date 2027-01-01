//! A confirmation names the workspace, its exact push preview, both
//! GitHub refs and the offered form. Only the user supplies the final text.
use crate::chat::js::J;
use super::{CHANGED, TEXT, github, key, quoted, remote, ship};
use crate::projects::pulls::Note;
use crate::projects::{exchange, saved_folder, valid_title};
use crate::{runtime::Runtime, sys, wire::Writer};
use std::fs::File;
use std::os::unix::fs::{FileExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;

pub(crate) const FIRST: &str = "Push this branch to GitHub before opening a pull request.";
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

/// The line that names the pull requests that other repositories of the
/// workspace have open from a branch of this name: GitHub links them.
fn beside(core: &mut UnixStream, id: &str, folder: &str, branch: &str) -> Option<String> {
    let of = crate::projects::repositories::of_id(core, id).ok().filter(|of| of.several())?;
    let others = of.repositories.iter().filter(|one| one.folder != folder);
    let open = others.filter_map(|one| Note::read(&one.id)).filter(|note| note.number > 0 && note.branch == branch && matches!(note.state.as_str(), "open" | "draft"));
    let named: Vec<String> = open.map(|note| format!("{}#{}", note.repo, note.number)).collect();
    match named.as_slice() {
        [] => None,
        [one] => Some(format!("Goes with {one}.")),
        [some @ .., last] => Some(format!("Goes with {} and {last}.", some.join(", "))),
    }
}

/// Notes the pull request that was opened from `branch` there just now, and
/// tells its number.
fn noted(id: &str, gh: &github::Github, branch: &str, pull: &remote::Pull) -> u64 {
    let told = J::parse(&pull.json).unwrap_or(J::Null);
    let number = told.num("number").filter(|n| *n >= 1. && *n < 1e10).map_or(0, |n| n as u64);
    if number > 0 {
        let word = |key: &str| told.str(key).unwrap_or_default().to_owned();
        Note::opened(id, &Note {
            repo: gh.repo.clone(), branch: branch.to_owned(), number, title: word("title"), url: word("url"),
            state: pull.state.to_owned(), checks: word("checks"), review: "none".into(), head: pull.head.clone(), ..Note::default()
        });
    }
    number
}

/// What the form asks besides its title and words (0.31): the branch it
/// goes into, where not the default, its reviewers and its labels.
#[derive(Default)]
struct Wants {
    base: Option<String>,
    reviewers: Vec<String>,
    labels: Vec<String>,
}

fn wants(options: &[&str]) -> Result<Wants, String> {
    let mut wants = Wants::default();
    let mut rest = options;
    let login = |name: &str| (1..=39).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    loop {
        match rest {
            [] => return Ok(wants),
            ["--base", base, more @ ..] if !base.is_empty() && base.len() <= 255 && !base.starts_with('-') && !base.contains(['\0', '\n', ' ', '~', '^', ':', '?', '*', '[', '\\']) && !base.contains("..") => {
                wants.base = Some((*base).to_owned());
                rest = more;
            }
            ["--reviewer", name, more @ ..] if login(name) && wants.reviewers.len() < 20 => {
                wants.reviewers.push((*name).to_owned());
                rest = more;
            }
            ["--label", name, more @ ..] if !name.trim().is_empty() && name.len() <= 100 && !name.contains(['\0', '\n']) && wants.labels.len() < 20 => {
                wants.labels.push((*name).to_owned());
                rest = more;
            }
            _ => return Err("The form asks for a base branch, reviewers by their logins and labels by their names.".into()),
        }
    }
}

/// What the form offers to choose (0.31): who may review, the labels, and
/// the open issues, newest first; read from GitHub, never written.
const CHOICES: &str = "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){\
assignableUsers(first:100){nodes{login}} labels(first:100){nodes{name color}} \
issues(states:OPEN,first:50,orderBy:{field:UPDATED_AT,direction:DESC}){nodes{number title}}} viewer{login}}";

pub(super) fn choices(folder: &str) -> Result<String, String> {
    let p = ship::progress(folder)?;
    let push = p.push.as_ref().ok_or(p.reason)?;
    let repo = github::repository(&push.destination).map_err(|_| "This branch does not go to GitHub.")?;
    let _permit = github::Permit::acquire()?;
    let gh = github::Github::connect(repo)?;
    let (owner, name) = gh.repo.split_once('/').unwrap_or_default();
    let request = J::obj().with("query", CHOICES).with("variables", J::obj().with("owner", owner).with("name", name)).text();
    let text = gh.graphql(&request, "GitHub did not say who may review, nor its labels.")?;
    read_choices(&text)
}

/// GitHub's answer as the form reads it: whatever it holds, a line each.
fn read_choices(text: &str) -> Result<String, String> {
    let told = J::parse(text).ok_or("GitHub's answer could not be read.")?;
    if let Some(error) = told.arr("errors").first() {
        let said: String = error.str("message").unwrap_or("it refused").chars().filter(|c| !c.is_control()).take(200).collect();
        return Err(format!("GitHub said: {said}"));
    }
    let repo = told.get("data").and_then(|d| d.get("repository")).ok_or("GitHub's answer could not be read.")?;
    let viewer = told.get("data").and_then(|d| d.get("viewer")).and_then(|v| v.str("login")).unwrap_or_default();
    let clean = |s: &str, most: usize| s.chars().filter(|c| !c.is_control()).take(most).collect::<String>();
    let nodes = |key: &str| repo.get(key).map(|k| k.arr("nodes").to_vec()).unwrap_or_default();
    let reviewers: Vec<J> = nodes("assignableUsers").iter().filter_map(|u| u.str("login")).filter(|l| *l != viewer && !l.is_empty()).map(|l| J::from(clean(l, 39).as_str())).collect();
    let labels: Vec<J> = nodes("labels").iter().filter_map(|l| Some(J::obj().with("name", clean(l.str("name")?, 100).as_str()).with("color", clean(l.str("color").unwrap_or_default(), 6).as_str()))).collect();
    let issues: Vec<J> = nodes("issues").iter().filter_map(|i| Some(J::obj().with("number", i.num("number").filter(|n| *n >= 1. && *n < 1e10)?).with("title", clean(i.str("title").unwrap_or_default(), 300).as_str()))).collect();
    Ok(J::obj().with("version", 1u64).with("reviewers", J::Arr(reviewers)).with("labels", J::Arr(labels)).with("issues", J::Arr(issues)).text())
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
    let (title, mut body) = offer(&name, &subjects, &server.template)?;
    if let Some(beside) = beside(core, id, folder, &push.target).filter(|beside| body.len() + 2 + beside.len() <= TEXT) {
        body = format!("{body}\n\n{beside}");
    }
    let mut w = Writer::default();
    w.tag(1).bytes(&nonce).bytes(&push.fingerprint()).str(&repo).str(&server.repository).str(&server.base)
        .str(&server.start).str(&title).str(&body);
    let seen = key("pr", id, &w.finish());
    let (fixed, options) = args.split_at(args.len().min(4));
    let [given, mode, title, body] = fixed else {
        // What goes in, as the form shows it folded (0.31): at the end.
        let (commits, files) = p.going(folder, &server.start).unwrap_or_default();
        let commits = commits.iter().map(|(short, subject)| format!(r#"{{"short":{},"title":{}}}"#, quoted(short), quoted(subject))).collect::<Vec<_>>().join(",");
        let files = files.iter().map(|(path, added, removed)| format!(r#"{{"path":{},"added":{added},"removed":{removed}}}"#, quoted(path))).collect::<Vec<_>>().join(",");
        return Ok(format!(
            r#"{{"version":1,"key":"{seen}","repo":{},"branch":{},"head":"{}","target":{},"base":{},"title":{},"body":{},"draft":false,"commits":[{commits}],"files":[{files}]}}"#,
            quoted(&repo), quoted(&p.branch), push.head, quoted(&push.target), quoted(&server.base), quoted(&title), quoted(&body),
        ));
    };
    let wants = wants(options)?;
    if *given != seen {
        return Err(CHANGED.into());
    }
    renew(&reservation)?;
    match server.create_into(&gh, &p, *mode == "draft", title, body, wants.base.as_deref()) {
        Ok(pr) => {
            let number = noted(id, &gh, &push.target, &pr);
            // Its reviewers and labels, once it is open: what GitHub
            // refuses of them is said, and the pull request stays open.
            let mut refused = Vec::new();
            if number > 0 && !wants.reviewers.is_empty() {
                let reviewers = J::obj().with("reviewers", J::Arr(wants.reviewers.iter().map(|r| J::from(r.as_str())).collect())).text();
                if gh.rest("POST", &format!("repos/{}/pulls/{}/requested_reviewers", gh.repo, number), Some(&reviewers), "GitHub did not ask them for a review.").is_err() {
                    refused.push("GitHub did not ask the reviewers.");
                }
            }
            if number > 0 && !wants.labels.is_empty() {
                let labels = J::obj().with("labels", J::Arr(wants.labels.iter().map(|l| J::from(l.as_str())).collect())).text();
                if gh.rest("POST", &format!("repos/{}/issues/{}/labels", gh.repo, number), Some(&labels), "GitHub did not add the labels.").is_err() {
                    refused.push("GitHub did not add the labels.");
                }
            }
            let mut said = answer(&pr, true);
            if !refused.is_empty() {
                said.pop();
                said.push_str(&format!(r#","refused":{}}}"#, quoted(&refused.join(" "))));
            }
            Ok(said)
        }
        // The request may have succeeded. Only read again, never retry a write.
        Err(reason) => match remote::inspect(&gh, &p, false) {
            Ok(s) if s.repository == server.repository => s.pull.ok_or(reason).map(|pr| {
                noted(id, &gh, &push.target, &pr);
                answer(&pr, false)
            }),
            _ => Err(reason),
        },
    }
}
