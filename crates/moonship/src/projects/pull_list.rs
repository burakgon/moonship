//! The open pull requests of a project's repository on GitHub, for the
//! window's page of pull requests: one bounded query through `gh`, as
//! the page of one asks (`github_pull.rs`), on the computer of the
//! project's folder. `issues pulls FOLDER` answers it (0.30).
//!
//! The groups follow T3 Code's page of pull requests
//! (`apps/web/src/components/pullRequest/pullRequestList.logic.ts`,
//! `PullRequestRow.tsx`): what waits on the reader comes first, then the
//! reader's own, then the rest; a row tells its checks and its review in
//! words.
use super::github::{Github, Permit};
use super::host::seconds;
use crate::chat::js::J;

const FAILED: &str = "GitHub did not answer about its pull requests. Check this computer's connection and refresh.";
const UNREAD: &str = "GitHub gave an answer about its pull requests that could not be read.";
/// The most open pull requests a project lists; the rest are on GitHub.
const FIRST: usize = 50;

const QUERY: &str = "query($owner:String!,$name:String!,$n:Int!,$states:[PullRequestState!],$after:String){viewer{login}\
repository(owner:$owner,name:$name){nameWithOwner pullRequests(states:$states,first:$n,after:$after,orderBy:{field:UPDATED_AT,direction:DESC}){totalCount pageInfo{hasNextPage endCursor} \
nodes{number title url state isDraft createdAt updatedAt mergedAt closedAt additions deletions headRefName baseRefName isCrossRepository headRepositoryOwner{login} \
labels(first:10){nodes{name color}} author{login} reviewDecision \
reviewRequests(first:20){nodes{requestedReviewer{__typename ...on User{login}}}} \
commits(last:1){nodes{commit{statusCheckRollup{state}}}}}}}}";

/// One line a person reads, with nothing that could pass for another.
fn line(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(most).collect()
}

/// What `issues pulls FOLDER [--state open|closed|merged] [--after CURSOR]`
/// answers: the repository, who reads, how many there are in that state,
/// the first of them (or those after a cursor), and the cursor of the next
/// where there are more (0.31: the state and the cursor).
pub(super) fn list(folder: &str, options: &[&str]) -> Result<String, String> {
    let (mut state, mut after) = ("OPEN", None::<String>);
    let mut rest = options;
    loop {
        match rest {
            [] => break,
            ["--state", which, more @ ..] => {
                state = match *which {
                    "open" => "OPEN",
                    "closed" => "CLOSED",
                    "merged" => "MERGED",
                    _ => return Err("A list is of open, closed or merged pull requests.".into()),
                };
                rest = more;
            }
            ["--after", cursor, more @ ..] if !cursor.is_empty() && cursor.len() <= 200 && cursor.bytes().all(|b| b.is_ascii_alphanumeric() || b"=+/_-".contains(&b)) => {
                after = Some((*cursor).to_owned());
                rest = more;
            }
            _ => return Err(super::UNKNOWN.into()),
        }
    }
    let repo = super::issues::repository_of(folder)?;
    let _permit = Permit::acquire()?;
    let gh = Github::connect(repo)?;
    let (owner, name) = gh.repo.split_once('/').unwrap_or_default();
    let variables = J::obj().with("owner", owner).with("name", name).with("n", FIRST).with("states", J::Arr(vec![J::from(state)])).with("after", after.map_or(J::Null, |a| J::from(a.as_str())));
    let request = J::obj().with("query", QUERY).with("variables", variables).text();
    let text = gh.graphql_long(&request, FAILED)?;
    Ok(read(&text, &gh.repo)?.text())
}

/// GitHub's answer as the window reads it.
fn read(text: &str, repo: &str) -> Result<J, String> {
    let told = J::parse(text).ok_or(UNREAD)?;
    if let Some(error) = told.arr("errors").first() {
        let said = line(error.str("message").unwrap_or("it refused"), 200);
        return Err(format!("GitHub said: {said}"));
    }
    let data = told.get("data").ok_or(UNREAD)?;
    let viewer = line(data.get("viewer").and_then(|v| v.str("login")).unwrap_or_default(), 40);
    let pulls = data.get("repository").and_then(|r| r.get("pullRequests")).ok_or(UNREAD)?;
    let total = pulls.num("totalCount").filter(|n| *n >= 0. && *n < 9e15).unwrap_or(0.) as u64;
    let rows: Vec<J> = pulls.arr("nodes").iter().filter_map(|node| row(node, &viewer)).collect();
    let page = pulls.get("pageInfo");
    let next = page.filter(|p| p.flag("hasNextPage")).and_then(|p| p.str("endCursor")).filter(|c| c.len() <= 200 && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"=+/_-".contains(&b)));
    Ok(J::obj().with("version", 1u64).with("repo", repo).with("viewer", viewer).with("total", total).with("pulls", J::Arr(rows)).with("next", next.map_or(J::Null, J::from)))
}

fn row(node: &J, viewer: &str) -> Option<J> {
    let number = node.num("number").filter(|n| *n >= 1. && *n < 9e15)? as u64;
    let checks = match node.get("commits").map(|c| c.arr("nodes")).and_then(|n| n.last()).and_then(|n| n.get("commit")).and_then(|c| c.get("statusCheckRollup")).and_then(|r| r.str("state")) {
        Some("FAILURE" | "ERROR") => "failing",
        Some("PENDING" | "EXPECTED") => "running",
        Some("SUCCESS") => "passing",
        _ => "none",
    };
    let review = match node.str("reviewDecision") {
        Some("APPROVED") => "approved",
        Some("CHANGES_REQUESTED") => "changes",
        Some("REVIEW_REQUIRED") => "required",
        _ => "none",
    };
    let asked = !viewer.is_empty()
        && node
            .get("reviewRequests")
            .map_or(&[][..], |r| r.arr("nodes"))
            .iter()
            .filter_map(|n| n.get("requestedReviewer"))
            .any(|who| who.str("login").is_some_and(|login| login.eq_ignore_ascii_case(viewer)));
    let author = line(node.get("author").and_then(|a| a.str("login")).unwrap_or("ghost"), 40);
    Some(
        J::obj()
            .with("number", number)
            .with("title", line(node.str("title")?, 256))
            .with("url", node.str("url").filter(|u| u.starts_with("https://")).unwrap_or_default())
            .with("author", author.as_str())
            .with("mine", !viewer.is_empty() && author.eq_ignore_ascii_case(viewer))
            .with("branch", line(node.str("headRefName").unwrap_or_default(), 255))
            .with("base", line(node.str("baseRefName").unwrap_or_default(), 255))
            .with("draft", node.flag("isDraft"))
            .with("fork", node.flag("isCrossRepository"))
            .with("created", seconds(node.str("createdAt").unwrap_or_default()))
            .with("updated", seconds(node.str("updatedAt").unwrap_or_default()))
            .with("checks", checks)
            .with("review", review)
            .with("asked", asked)
            // 0.31: its state, its size, its labels, whose fork, and when
            // it was merged or closed.
            .with("state", match node.str("state") {
                Some("MERGED") => "merged",
                Some("CLOSED") => "closed",
                _ if node.flag("isDraft") => "draft",
                _ => "open",
            })
            .with("added", node.num("additions").filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64)
            .with("removed", node.num("deletions").filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64)
            .with("labels", J::Arr(node.get("labels").map_or(&[][..], |l| l.arr("nodes")).iter().filter_map(|l| {
                let color: String = l.str("color").unwrap_or_default().chars().filter(char::is_ascii_hexdigit).take(6).collect();
                Some(J::obj().with("name", line(l.str("name")?, 100)).with("color", if color.len() == 6 { color } else { "888888".into() }))
            }).collect()))
            .with("owner", if node.flag("isCrossRepository") { line(node.get("headRepositoryOwner").and_then(|o| o.str("login")).unwrap_or_default(), 40) } else { String::new() })
            .with("ended", seconds(node.str("mergedAt").or_else(|| node.str("closedAt")).unwrap_or_default())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer from GitHub, odd parts and all, is read without a fall,
    /// and nothing it says takes the place of another line.
    #[test]
    fn a_list_from_github_is_read_whatever_it_holds() {
        let text = r#"{"data":{"viewer":{"login":"ada"},"repository":{"pullRequests":{"totalCount":3,"nodes":[
            {"number":128,"title":"Draw only\nthe rows","url":"https://github.com/a/b/pull/128","isDraft":false,"author":{"login":"Ada"},"headRefName":"topic","baseRefName":"main","reviewDecision":"CHANGES_REQUESTED","commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"FAILURE"}}}]}},
            {"number":7,"title":"Docs","author":null,"reviewRequests":{"nodes":[{"requestedReviewer":{"__typename":"User","login":"ada"}},{"requestedReviewer":null}]},"commits":{"nodes":[]}},
            {"number":-1,"title":"odd"},
            {"title":"no number"},
            "not a pull request"
        ]}}}}"#;
        let listed = read(text, "a/b").unwrap();
        let rows = listed.arr("pulls");
        assert_eq!((rows.len(), listed.num("total")), (2, Some(3.)));
        let first = &rows[0];
        assert_eq!((first.str("title"), first.str("checks"), first.str("review"), first.flag("mine")), (Some("Draw onlythe rows"), Some("failing"), Some("changes"), true));
        let second = &rows[1];
        assert_eq!((second.str("author"), second.flag("asked"), second.str("checks"), second.str("url")), (Some("ghost"), true, Some("none"), Some("")));
        assert!(read("{}", "a/b").is_err() && read("not json", "a/b").is_err());
        assert_eq!(read(r#"{"errors":[{"message":"Could not resolve\u0007"}]}"#, "a/b").unwrap_err(), "GitHub said: Could not resolve");
    }
}
