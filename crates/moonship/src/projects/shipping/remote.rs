//! One bounded, read-only GitHub query. Match GitHub's branch, not
//! necessarily the local branch name. A fork can have the same name.
use super::github::{self, Github};
use crate::json::{self, Kind, Value, quoted};
use crate::review::ship::Progress;

const FAILED: &str = "Check the GitHub connection and repository access on this computer, then refresh.";
const INVALID: &str = "Check the repository and refresh to verify the pull request.";

const QUERY: &str = r#"query($owner:String!, $name:String!, $branch:String!, $head:String!, $base:String!, $compose:Boolean!) {
  repository(owner:$owner, name:$name) {
    id nameWithOwner viewerPermission
    pullRequestTemplates @include(if:$compose) { filename body }
    defaultBranchRef { name target { oid } }
    base: ref(qualifiedName:$base) { name target { oid } }
    head: ref(qualifiedName:$head) { name target { oid } }
    pullRequests(first:20, headRefName:$branch, orderBy:{field:UPDATED_AT,direction:DESC}) {
      pageInfo { hasNextPage }
      nodes {
        number title url state isDraft isCrossRepository headRefName headRefOid baseRefName
        commits(last:1) { nodes { commit { oid statusCheckRollup { state } } } }
      }
    }
  }
}"#;

pub(super) struct Pull {
    pub state: &'static str,
    pub base: String,
    pub head: String,
    pub json: String,
}

pub(super) struct Snapshot {
    pub repository: String,
    pub template: String,
    pub write: bool,
    pub base: String,
    pub start: String,
    pub head: Option<String>,
    pub pull: Option<Pull>,
}

pub(super) fn lookup(repo: &str, p: &Progress) -> Result<Snapshot, String> {
    let _permit = github::Permit::acquire()?;
    let gh = Github::connect(repo.into())?;
    inspect(&gh, p, false)
}

pub(super) fn inspect(gh: &Github, p: &Progress, compose: bool) -> Result<Snapshot, String> {
    let repo = &gh.repo;
    let (owner, name) = repo.split_once('/').ok_or(INVALID)?;
    let branch = &p.push.as_ref().ok_or(INVALID)?.target;
    let vars = format!(
        r#"{{"owner":{},"name":{},"branch":{},"head":{},"base":{},"compose":{compose}}}"#,
        quoted(owner), quoted(name), quoted(branch),
        quoted(&format!("refs/heads/{branch}")), quoted(&format!("refs/heads/{}", p.base))
    );
    let request = format!(r#"{{"query":{},"variables":{vars}}}"#, quoted(QUERY));
    let text = gh.graphql(&request, FAILED)?;
    snapshot(&text, repo, branch, p).ok_or(INVALID.into())
}

fn hash(value: &Value) -> Option<&str> {
    let hash = value.as_str()?;
    (matches!(hash.len(), 40 | 64) && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

fn label(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty() && super::super::valid_label(s, 4096))
}

fn flag(text: &str, value: &Value) -> Option<bool> {
    matches!(value.kind, Kind::Bool).then(|| &text[value.start..value.end] == "true")
}

fn snapshot(text: &str, repo: &str, branch: &str, p: &Progress) -> Option<Snapshot> {
    let root = json::parse(text)?;
    let r = root.get("data")?.get("repository")?;
    if root.get("errors").is_some() || !r.get("nameWithOwner")?.as_str()?.eq_ignore_ascii_case(repo) {
        return None;
    }
    let repository = label(r.get("id")?)?.to_owned();
    let template = match r.get("pullRequestTemplates") {
        Some(Value { kind: Kind::Array(items), .. }) => {
            let default = items.iter().find(|t| t.get("filename").and_then(Value::as_str)
                .is_some_and(|f| f.eq_ignore_ascii_case("pull_request_template.md")));
            default.or(items.first()).and_then(|t| t.get("body")?.as_str()).unwrap_or("").to_owned()
        }
        None | Some(Value { kind: Kind::Null, .. }) => String::new(),
        _ => return None,
    };
    let write = matches!(r.get("viewerPermission")?.as_str(), Some("ADMIN" | "MAINTAIN" | "WRITE"));
    let base = if p.chosen { r.get("base")? } else { r.get("defaultBranchRef")? };
    let (base, start) = if matches!(base.kind, Kind::Null) {
        (p.base.clone(), String::new())
    } else {
        let name = label(base.get("name")?)?;
        if p.chosen && name != p.base {
            return None;
        }
        (name.to_owned(), hash(base.get("target")?.get("oid")?)?.to_owned())
    };
    let head = match r.get("head")? {
        Value { kind: Kind::Null, .. } => None,
        h if label(h.get("name")?)? == branch => Some(hash(h.get("target")?.get("oid")?)?.to_owned()),
        _ => return None,
    };
    let pulls = r.get("pullRequests")?;
    let Kind::Array(rows) = &pulls.get("nodes")?.kind else { return None };
    if rows.len() > 20 {
        return None;
    }
    let mut pull = None;
    for row in rows {
        if flag(text, row.get("isCrossRepository")?)? || row.get("headRefName")?.as_str()? != branch {
            continue;
        }
        let pr = parse_pull(text, row, repo)?;
        if matches!(pr.state, "open" | "draft") {
            pull = Some(pr);
            break;
        }
        // A new use of a closed or merged branch starts a different task.
        if pull.is_none() && pr.head == p.head {
            pull = Some(pr);
        }
    }
    if pull.is_none() && flag(text, pulls.get("pageInfo")?.get("hasNextPage")?)? {
        return None;
    }
    Some(Snapshot { repository, template, write, base, start, head, pull })
}

fn parse_pull(text: &str, row: &Value, repo: &str) -> Option<Pull> {
    let (number, url) = github::item_number(text, row, repo)?;
    let title = quoted(label(row.get("title")?)?);
    let state = match row.get("state")?.as_str()? {
        "OPEN" if flag(text, row.get("isDraft")?)? => "draft",
        "OPEN" => "open",
        "CLOSED" => "closed",
        "MERGED" => "merged",
        _ => return None,
    };
    let base = label(row.get("baseRefName")?)?.to_owned();
    let head = hash(row.get("headRefOid")?)?.to_owned();
    let Kind::Array(nodes) = &row.get("commits")?.get("nodes")?.kind else { return None };
    let [node] = nodes.as_slice() else { return None };
    let commit = node.get("commit")?;
    if hash(commit.get("oid")?)? != head {
        return None;
    }
    let checks = match commit.get("statusCheckRollup")? {
        Value { kind: Kind::Null, .. } => "none",
        rollup => match rollup.get("state")?.as_str()? {
            "SUCCESS" => "passing",
            "ERROR" | "FAILURE" => "failing",
            "PENDING" | "EXPECTED" => "running",
            _ => return None,
        },
    };
    let json = format!(
        r#"{{"number":{number},"title":{title},"url":"{url}","state":"{state}","checks":"{checks}"}}"#
    );
    Some(Pull { state, base, head, json })
}

const CREATE: &str = r#"mutation($input:CreatePullRequestInput!) {
  createPullRequest(input:$input) {
    pullRequest {
      number title url state isDraft isCrossRepository headRefName headRefOid baseRefName
      commits(last:1) { nodes { commit { oid statusCheckRollup { state } } } }
    }
  }
}"#;
/// It may have opened all the same.
pub(crate) const UNSURE: &str = "Refresh this branch on GitHub to check whether the pull request opened.";

// Use the repository ID and two existing refs. No command here can push,
// create a fork, interpret the text as flags, or read it from another file.
impl Snapshot {
    /// Opens it, into `base` where one is given: another pull request's
    /// branch, to stack on it (0.31); else into the default branch.
    pub(super) fn create_into(
        &self, gh: &Github, p: &Progress, draft: bool, title: &str, body: &str, base: Option<&str>,
    ) -> Result<Pull, String> {
        let branch = &p.push.as_ref().ok_or(INVALID)?.target;
        let into = base.unwrap_or(&self.base);
        let input = format!(
            r#"{{"repositoryId":{},"headRefName":{},"baseRefName":{},"draft":{draft},"title":{},"body":{}}}"#,
            quoted(&self.repository), quoted(branch), quoted(into), quoted(title), quoted(body),
        );
        let request = format!(r#"{{"query":{},"variables":{{"input":{input}}}}}"#, quoted(CREATE));
        let text = gh.graphql(&request, UNSURE)?;
        let root = json::parse(&text).ok_or(UNSURE)?;
        let row = root.get("data").and_then(|data| data.get("createPullRequest"))
            .and_then(|result| result.get("pullRequest")).ok_or(UNSURE)?;
        let pr = parse_pull(&text, row, &gh.repo).ok_or(UNSURE)?;
        if root.get("errors").is_some() || flag(&text, row.get("isCrossRepository").ok_or(UNSURE)?) != Some(false)
            || row.get("headRefName").and_then(Value::as_str) != Some(branch)
            || pr.base != into || pr.head != p.head
        {
            return Err(UNSURE.into());
        }
        Ok(pr)
    }
}
