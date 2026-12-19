//! The GitHub issues of a project, through the host's GitHub CLI: listed
//! with the filters a person uses, one read with its comments and the
//! pictures they show, and what a person does to one. Each answer is the
//! computer's own JSON, so that another computer's window reads it as
//! this one's does. Only GitHub is a host here; another would be one more
//! `Host` behind the same verbs.
use super::github::{self, Github};
use crate::chat::js::J;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const FAILED: &str = "GitHub did not answer about its issues. Check this computer's connection and try again.";
const NO_REPO: &str = "This project has no GitHub repository among its remotes.";
const UNREAD: &str = "GitHub gave an answer about its issues that could not be read.";
/// The most a list asks for, and the comments a view shows.
const FIRST: usize = 50;
const COMMENTS: usize = 40;
/// GitHub's own limits on what an issue and a comment hold.
const TITLE: usize = 256;
const BODY: usize = 65_536;

const LIST: &str = "query($q:String!,$n:Int!,$owner:String!,$name:String!){viewer{login}\
repository(owner:$owner,name:$name){labels(first:100,orderBy:{field:NAME,direction:ASC}){nodes{name color}}milestones(first:50,states:OPEN){nodes{title}}}\
search(type:ISSUE,query:$q,first:$n){issueCount nodes{...on Issue{number title state url createdAt updatedAt author{login}\
labels(first:10){nodes{name color}}assignees(first:5){nodes{login}}comments{totalCount}milestone{title}}}}}";

const VIEW: &str = "query($owner:String!,$name:String!,$n:Int!,$c:Int!){viewer{login id}\
repository(owner:$owner,name:$name){id issue(number:$n){id number title state stateReason url createdAt body bodyHTML author{login}\
labels(first:20){nodes{id name color}}assignees(first:10){nodes{login}}milestone{title}\
comments(last:$c){totalCount nodes{author{login}createdAt body bodyHTML}}}\
labels(first:100,orderBy:{field:NAME,direction:ASC}){nodes{id name color}}}}";

/// What a caller may ask: `issues VERB FOLDER …`, the folder any of a
/// project's.
pub(super) fn serve(args: &[&str]) -> Result<String, String> {
    match args {
        ["list", folder, options @ ..] => list(folder, options),
        ["view", folder, number] => view(folder, number),
        ["comment", folder, number, body] => act(folder, number, Act::Comment(body)),
        ["close", folder, number] => act(folder, number, Act::Close),
        ["reopen", folder, number] => act(folder, number, Act::Reopen),
        ["assign", folder, number] => act(folder, number, Act::Assign(true)),
        ["unassign", folder, number] => act(folder, number, Act::Assign(false)),
        ["label", folder, number, name, how @ ("on" | "off")] => act(folder, number, Act::Label(name, *how == "on")),
        ["new", folder, title, body] => new(folder, title, body),
        _ => Err(super::UNKNOWN.into()),
    }
}

/// The repository whose issues a folder's project has: its `upstream`
/// remote's, else its `origin`'s, else the first on GitHub.
fn repository(folder: &str) -> Result<String, String> {
    if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
        return Err(format!("{folder} is not a folder on this computer."));
    }
    let mut git = Command::new("/usr/bin/git");
    git.current_dir(folder).args(["--no-pager", "config", "--get-regexp", r"^remote\..*\.url$"]).env("GIT_TERMINAL_PROMPT", "0");
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") && key != "GIT_TERMINAL_PROMPT" {
            git.env_remove(key);
        }
    }
    let told = crate::review::capture(&mut git, None, Duration::from_secs(5), 64 << 10, false, NO_REPO).map_err(|_| NO_REPO)?;
    let told = String::from_utf8_lossy(&told);
    let remotes: Vec<(&str, String)> = told
        .lines()
        .filter_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some((name, github::repository(url.trim()).ok()?))
        })
        .collect();
    ["upstream", "origin"]
        .iter()
        .find_map(|wanted| remotes.iter().find(|(name, _)| name == wanted))
        .or(remotes.first())
        .map(|(_, repo)| repo.clone())
        .ok_or_else(|| NO_REPO.into())
}

fn connect(folder: &str) -> Result<(Github, github::Permit), String> {
    let repo = repository(folder)?;
    let permit = github::Permit::acquire()?;
    Ok((Github::connect(repo)?, permit))
}

/// Asks GitHub, and reads what it said: its first refusal as words.
fn ask(gh: &Github, query: &str, variables: J) -> Result<J, String> {
    let request = J::obj().with("query", query).with("variables", variables).text();
    let text = gh.graphql(&request, FAILED)?;
    let told = J::parse(&text).ok_or(UNREAD)?;
    if let Some(error) = told.arr("errors").first() {
        let said: String = error.str("message").unwrap_or("it refused").chars().filter(|c| !c.is_control()).take(200).collect();
        return Err(format!("GitHub said: {said}"));
    }
    told.get("data").cloned().ok_or_else(|| UNREAD.into())
}

fn owner_name(gh: &Github) -> (String, String) {
    let (owner, name) = gh.repo.split_once('/').unwrap_or_default();
    (owner.to_owned(), name.to_owned())
}

fn number_of(number: &str) -> Result<u64, String> {
    number.strip_prefix('#').unwrap_or(number).parse::<u64>().ok().filter(|n| (1..=u64::from(i32::MAX as u32)).contains(n)).ok_or_else(|| format!("{number} is not an issue's number."))
}

/// A name a filter quotes: plain, as GitHub's search reads it.
fn plain(word: &str, most: usize) -> Result<&str, String> {
    (!word.is_empty() && word.chars().count() <= most && !word.chars().any(|c| c.is_control() || c == '"')).then_some(word).ok_or_else(|| format!("{word} cannot be looked for."))
}

/// Seconds since 1970 of GitHub's time, `2026-12-17T10:00:00Z`.
pub(crate) fn instant(iso: &str) -> Option<i64> {
    let date = iso.get(..10)?;
    let time = iso.get(11..19)?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    let (h, min, s) = (t.next()??, t.next()??, t.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    let days = crate::tasks::schedule::days_from_civil(y, m as u8, day as u8);
    Some(days * 86_400 + h * 3_600 + min * 60 + s)
}

fn login(node: &J) -> String {
    node.get("author").and_then(|a| a.str("login")).unwrap_or("ghost").chars().take(40).collect()
}

fn labels(node: &J) -> J {
    let nodes = node.get("labels").map_or(&[][..], |l| l.arr("nodes"));
    J::Arr(nodes.iter().filter_map(|l| Some(J::obj().with("name", l.str("name")?).with("color", l.str("color").unwrap_or("888888")))).collect())
}

fn logins(node: &J, key: &str) -> J {
    let nodes = node.get(key).map_or(&[][..], |l| l.arr("nodes"));
    J::Arr(nodes.iter().filter_map(|n| n.str("login").map(J::from)).collect())
}

/// The pictures a body shows, as GitHub's own page has them: the
/// addresses of its `<img>`s, on GitHub's hosts alone.
pub(crate) fn pictures(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<img") {
        rest = &rest[at + 4..];
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = &rest[..end];
        if let Some(src) = tag.split(" src=\"").nth(1).and_then(|s| s.split('"').next()) {
            let src = src.replace("&amp;", "&");
            if picture_host(&src) && !found.contains(&src) && found.len() < 12 {
                found.push(src);
            }
        }
        rest = &rest[end..];
    }
    found
}

/// Whether an address is one of GitHub's for pictures.
pub(crate) fn picture_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    matches!(host, "private-user-images.githubusercontent.com" | "user-images.githubusercontent.com" | "camo.githubusercontent.com" | "raw.githubusercontent.com" | "objects.githubusercontent.com")
        || rest.starts_with("github.com/user-attachments/")
        || (host == "github.com" && rest.contains("/assets/"))
}

fn list(folder: &str, options: &[&str]) -> Result<String, String> {
    let (gh, _permit) = connect(folder)?;
    let (owner, name) = owner_name(&gh);
    let mut q = format!("repo:{} is:issue sort:updated-desc", gh.repo);
    let mut state = "open";
    let mut at = 0;
    while let Some(option) = options.get(at) {
        let value = options.get(at + 1).copied();
        match (*option, value) {
            ("--state", Some(s @ ("open" | "closed" | "all"))) => state = s,
            ("--mine", _) => q.push_str(" author:@me"),
            ("--assigned", _) => q.push_str(" assignee:@me"),
            ("--label", Some(label)) => q.push_str(&format!(" label:\"{}\"", plain(label, 100)?)),
            ("--milestone", Some(m)) => q.push_str(&format!(" milestone:\"{}\"", plain(m, 200)?)),
            ("--search", Some(words)) => {
                let words: String = words.chars().filter(|c| !c.is_control()).take(256).collect();
                q.push(' ');
                q.push_str(&words);
            }
            _ => return Err(format!("{option} is not a filter of issues.")),
        }
        at += if matches!(*option, "--mine" | "--assigned") { 1 } else { 2 };
    }
    if state != "all" {
        q.push_str(&format!(" is:{state}"));
    }
    let data = ask(&gh, LIST, J::obj().with("q", q).with("n", FIRST).with("owner", owner).with("name", name))?;
    let search = data.get("search").ok_or(UNREAD)?;
    let issues: Vec<J> = search
        .arr("nodes")
        .iter()
        .filter_map(|node| {
            let number = node.num("number")?;
            Some(
                J::obj()
                    .with("number", number)
                    .with("title", node.str("title")?.chars().take(TITLE).collect::<String>())
                    .with("state", node.str("state").unwrap_or("OPEN").to_lowercase())
                    .with("url", node.str("url").unwrap_or_default())
                    .with("author", login(node))
                    .with("created", node.str("createdAt").and_then(instant).unwrap_or(0) as f64)
                    .with("updated", node.str("updatedAt").and_then(instant).unwrap_or(0) as f64)
                    .with("labels", labels(node))
                    .with("assignees", logins(node, "assignees"))
                    .with("comments", node.get("comments").and_then(|c| c.num("totalCount")).unwrap_or(0.))
                    .with("milestone", node.get("milestone").and_then(|m| m.str("title")).unwrap_or_default()),
            )
        })
        .collect();
    let repo = data.get("repository");
    let milestones = repo.and_then(|r| r.get("milestones")).map_or(&[][..], |m| m.arr("nodes"));
    Ok(J::obj()
        .with("version", 1u64)
        .with("repo", gh.repo.as_str())
        .with("viewer", data.get("viewer").and_then(|v| v.str("login")).unwrap_or_default())
        .with("count", search.num("issueCount").unwrap_or(0.))
        .with("issues", J::Arr(issues))
        .with("labels", repo.map_or(J::Arr(vec![]), labels))
        .with("milestones", J::Arr(milestones.iter().filter_map(|m| m.str("title").map(J::from)).collect()))
        .text())
}

/// One issue, and what its viewer and repository are known by.
fn read(gh: &Github, number: u64) -> Result<(J, J), String> {
    let (owner, name) = owner_name(gh);
    let data = ask(gh, VIEW, J::obj().with("owner", owner).with("name", name).with("n", number).with("c", COMMENTS))?;
    let issue = data.get("repository").and_then(|r| r.get("issue")).filter(|i| !matches!(i, J::Null)).cloned().ok_or_else(|| format!("{} has no issue #{number}.", gh.repo))?;
    Ok((data, issue))
}

fn view(folder: &str, number: &str) -> Result<String, String> {
    let number = number_of(number)?;
    let (gh, _permit) = connect(folder)?;
    let (data, issue) = read(&gh, number)?;
    let comments = issue.get("comments");
    let shown: Vec<J> = comments
        .map_or(&[][..], |c| c.arr("nodes"))
        .iter()
        .map(|c| {
            J::obj()
                .with("author", login(c))
                .with("created", c.str("createdAt").and_then(instant).unwrap_or(0) as f64)
                .with("body", c.str("body").unwrap_or_default().chars().take(BODY).collect::<String>())
                .with("pictures", J::Arr(pictures(c.str("bodyHTML").unwrap_or_default()).into_iter().map(J::from).collect()))
        })
        .collect();
    let total = comments.and_then(|c| c.num("totalCount")).unwrap_or(0.);
    let told = J::obj()
        .with("number", number)
        .with("title", issue.str("title").unwrap_or_default())
        .with("state", issue.str("state").unwrap_or("OPEN").to_lowercase())
        .with("reason", issue.str("stateReason").unwrap_or_default().to_lowercase())
        .with("url", issue.str("url").unwrap_or_default())
        .with("author", login(&issue))
        .with("created", issue.str("createdAt").and_then(instant).unwrap_or(0) as f64)
        .with("body", issue.str("body").unwrap_or_default().chars().take(BODY).collect::<String>())
        .with("pictures", J::Arr(pictures(issue.str("bodyHTML").unwrap_or_default()).into_iter().map(J::from).collect()))
        .with("labels", labels(&issue))
        .with("assignees", logins(&issue, "assignees"))
        .with("milestone", issue.get("milestone").and_then(|m| m.str("title")).unwrap_or_default())
        .with("earlier", (total - shown.len() as f64).max(0.))
        .with("comments", J::Arr(shown));
    let all = data.get("repository").map_or(J::Arr(vec![]), labels);
    Ok(J::obj().with("version", 1u64).with("repo", gh.repo.as_str()).with("viewer", data.get("viewer").and_then(|v| v.str("login")).unwrap_or_default()).with("issue", told).with("labels", all).text())
}

enum Act<'a> {
    Comment(&'a str),
    Close,
    Reopen,
    Assign(bool),
    Label(&'a str, bool),
}

fn act(folder: &str, number: &str, act: Act<'_>) -> Result<String, String> {
    let number = number_of(number)?;
    if let Act::Comment(body) = act
        && (body.trim().is_empty() || body.chars().count() > BODY)
    {
        return Err("A comment needs words, at most 65,536 characters of them.".into());
    }
    let (gh, _permit) = connect(folder)?;
    let (data, issue) = read(&gh, number)?;
    let id = issue.str("id").ok_or(UNREAD)?.to_owned();
    let (mutation, input) = match act {
        Act::Comment(body) => ("mutation($i:AddCommentInput!){addComment(input:$i){clientMutationId}}", J::obj().with("subjectId", id).with("body", body)),
        Act::Close => ("mutation($i:CloseIssueInput!){closeIssue(input:$i){clientMutationId}}", J::obj().with("issueId", id)),
        Act::Reopen => ("mutation($i:ReopenIssueInput!){reopenIssue(input:$i){clientMutationId}}", J::obj().with("issueId", id)),
        Act::Assign(on) => {
            let me = data.get("viewer").and_then(|v| v.str("id")).ok_or(UNREAD)?;
            let input = J::obj().with("assignableId", id).with("assigneeIds", J::Arr(vec![J::from(me)]));
            if on {
                ("mutation($i:AddAssigneesToAssignableInput!){addAssigneesToAssignable(input:$i){clientMutationId}}", input)
            } else {
                ("mutation($i:RemoveAssigneesFromAssignableInput!){removeAssigneesFromAssignable(input:$i){clientMutationId}}", input)
            }
        }
        Act::Label(name, on) => {
            let all = data.get("repository").and_then(|r| r.get("labels")).map_or(&[][..], |l| l.arr("nodes"));
            let label = all.iter().find(|l| l.str("name") == Some(name)).and_then(|l| l.str("id")).ok_or_else(|| format!("{} has no label {name}.", gh.repo))?;
            let input = J::obj().with("labelableId", id).with("labelIds", J::Arr(vec![J::from(label)]));
            if on {
                ("mutation($i:AddLabelsToLabelableInput!){addLabelsToLabelable(input:$i){clientMutationId}}", input)
            } else {
                ("mutation($i:RemoveLabelsFromLabelableInput!){removeLabelsFromLabelable(input:$i){clientMutationId}}", input)
            }
        }
    };
    ask(&gh, mutation, J::obj().with("i", input))?;
    Ok(J::obj().with("version", 1u64).with("number", number).with("done", true).text())
}

fn new(folder: &str, title: &str, body: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > TITLE || body.chars().count() > BODY {
        return Err("An issue needs a title of at most 256 characters, and words of at most 65,536.".into());
    }
    let (gh, _permit) = connect(folder)?;
    let (owner, name) = owner_name(&gh);
    let data = ask(&gh, "query($owner:String!,$name:String!){repository(owner:$owner,name:$name){id}}", J::obj().with("owner", owner).with("name", name))?;
    let repo = data.get("repository").and_then(|r| r.str("id")).ok_or(UNREAD)?.to_owned();
    let made = ask(
        &gh,
        "mutation($i:CreateIssueInput!){createIssue(input:$i){issue{number url}}}",
        J::obj().with("i", J::obj().with("repositoryId", repo).with("title", title).with("body", body)),
    )?;
    let issue = made.get("createIssue").and_then(|c| c.get("issue")).ok_or(UNREAD)?;
    Ok(J::obj().with("version", 1u64).with("number", issue.num("number").unwrap_or(0.)).with("url", issue.str("url").unwrap_or_default()).text())
}

/// The issue a workspace works on, as its name or branch tells it: the
/// branch of one started from an issue is `…issue-123…`, its name
/// `Issue #123: …`.
pub(crate) fn of_workspace(name: &str, branch: &str) -> Option<u64> {
    let leading = |text: &str| -> Option<u64> {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|n| *n >= 1)
    };
    let branch = branch.rsplit('/').next().unwrap_or(branch);
    branch.strip_prefix("issue-").and_then(leading).or_else(|| name.strip_prefix("Issue #").and_then(leading))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_taken_from_githubs_hosts_alone_and_a_workspace_names_its_issue() {
        let html = r#"<p>See <img src="https://private-user-images.githubusercontent.com/1/a.png?jwt=x&amp;y=1" alt="a"> and <img alt="b" src="http://evil.example/b.png"> <img src="https://example.com/c.png"></p>"#;
        assert_eq!(pictures(html), ["https://private-user-images.githubusercontent.com/1/a.png?jwt=x&y=1"]);
        assert_eq!(instant("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(instant("bad"), None);
        assert_eq!(of_workspace("Issue #12: Crash on start", "ms/issue-12-crash-on-start"), Some(12));
        assert_eq!(of_workspace("Fix the crash", "ms/fix-the-crash"), None);
        assert_eq!(of_workspace("Issue #7 notes", "main"), Some(7));
        assert!(number_of("0").is_err() && number_of("#5") == Ok(5) && number_of("99999999999").is_err());
    }
}
