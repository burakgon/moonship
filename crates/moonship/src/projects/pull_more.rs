//! What the tab of a pull request shows beyond its page (0.31): its labels
//! and the repository's, the reactions on its description and comments,
//! which comments are the reader's own, the pending review, its commits
//! with their checks, its files with the reader's Viewed ticks as GitHub
//! keeps them, and its timeline. One bounded query through `gh`, as the
//! page's own (`github_pull.rs`); `pull-more ID NUMBER` answers it.
//!
//! Read from T3 Code (`PullRequestReactions.tsx`, `PullRequestTimelineTab.tsx`,
//! `filesViewedStore.ts`, `PullRequestReviewForm.tsx`) and GitHub's own
//! schema: `viewerViewedState` is VIEWED, UNVIEWED or DISMISSED, the last
//! where a push changed a file since it was ticked.
use super::github::Github;
use super::host::seconds;
use crate::chat::js::J;

const UNREAD: &str = "GitHub did not answer. Check the connection on this computer, then refresh.";
const ODD: &str = "GitHub answered in a way this Moonship does not know. Refresh, or open it on GitHub.";

const REACTIONS: &str = "reactionGroups{ content viewerHasReacted reactors{ totalCount } }";

fn query() -> String {
    format!(
        r#"query($owner:String!,$name:String!,$number:Int!){{
  viewer{{ login }}
  repository(owner:$owner,name:$name){{
    labels(first:100,orderBy:{{field:NAME,direction:ASC}}){{ nodes{{ id name color }} }}
    pullRequest(number:$number){{
      id
      labels(first:20){{ nodes{{ id name color }} }}
      {REACTIONS}
      comments(last:40){{ nodes{{ id viewerDidAuthor viewerCanUpdate viewerCanDelete {REACTIONS} }} }}
      reviewThreads(first:60){{ nodes{{ id comments(first:30){{ nodes{{ id viewerDidAuthor viewerCanUpdate viewerCanDelete }} }} }} }}
      reviews(states:PENDING,first:1){{ nodes{{ id comments{{ totalCount }} }} }}
      commits(last:100){{ nodes{{ commit{{ oid messageHeadline committedDate authors(first:1){{ nodes{{ name user{{ login }} }} }} statusCheckRollup{{ state }} }} }} }}
      files(first:100){{ nodes{{ path additions deletions changeType viewerViewedState }} }}
      timelineItems(last:60,itemTypes:[PULL_REQUEST_COMMIT,LABELED_EVENT,UNLABELED_EVENT,REVIEW_REQUESTED_EVENT,HEAD_REF_FORCE_PUSHED_EVENT,READY_FOR_REVIEW_EVENT,CONVERT_TO_DRAFT_EVENT,MERGED_EVENT,CLOSED_EVENT,REOPENED_EVENT]){{ nodes{{ __typename
        ... on PullRequestCommit{{ commit{{ oid messageHeadline committedDate authors(first:1){{ nodes{{ name user{{ login }} }} }} }} }}
        ... on LabeledEvent{{ createdAt actor{{ login }} label{{ name color }} }}
        ... on UnlabeledEvent{{ createdAt actor{{ login }} label{{ name color }} }}
        ... on ReviewRequestedEvent{{ createdAt actor{{ login }} requestedReviewer{{ __typename ... on User{{ login }} ... on Team{{ name }} }} }}
        ... on HeadRefForcePushedEvent{{ createdAt actor{{ login }} }}
        ... on ReadyForReviewEvent{{ createdAt actor{{ login }} }}
        ... on ConvertToDraftEvent{{ createdAt actor{{ login }} }}
        ... on MergedEvent{{ createdAt actor{{ login }} }}
        ... on ClosedEvent{{ createdAt actor{{ login }} }}
        ... on ReopenedEvent{{ createdAt actor{{ login }} }}
      }} }}
    }}
  }}
}}"#
    )
}

/// One line a person reads, with nothing that could pass for another.
fn line(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(most).collect()
}

fn nodes(value: Option<&J>) -> &[J] {
    value.map_or(&[], |connection| connection.arr("nodes"))
}

fn login(value: Option<&J>) -> String {
    line(value.and_then(|who| who.str("login")).unwrap_or("ghost"), 40)
}

/// GitHub's reactions, as the eight it has, in its own order.
pub(super) const CONTENTS: [(&str, &str); 8] = [
    ("THUMBS_UP", "👍"),
    ("THUMBS_DOWN", "👎"),
    ("LAUGH", "😄"),
    ("HOORAY", "🎉"),
    ("CONFUSED", "😕"),
    ("HEART", "❤️"),
    ("ROCKET", "🚀"),
    ("EYES", "👀"),
];

fn reactions(node: &J) -> J {
    J::Arr(
        node.arr("reactionGroups")
            .iter()
            .filter_map(|group| {
                let content = group.str("content").filter(|c| CONTENTS.iter().any(|(word, _)| word == c))?;
                let count = group.get("reactors").and_then(|r| r.num("totalCount")).filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64;
                (count > 0).then(|| J::obj().with("content", content).with("count", count).with("mine", group.flag("viewerHasReacted")))
            })
            .collect(),
    )
}

fn label(node: &J) -> Option<J> {
    let color: String = node.str("color").unwrap_or_default().chars().filter(char::is_ascii_hexdigit).take(6).collect();
    Some(J::obj().with("id", line(node.str("id").unwrap_or_default(), 128)).with("name", line(node.str("name")?, 100)).with("color", if color.len() == 6 { color } else { "888888".into() }))
}

fn ci(state: Option<&str>) -> &'static str {
    match state {
        Some("FAILURE" | "ERROR") => "failing",
        Some("PENDING" | "EXPECTED") => "running",
        Some("SUCCESS") => "passing",
        _ => "none",
    }
}

fn commit(node: &J) -> Option<J> {
    let oid = node.str("oid").filter(|oid| matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let author = nodes(node.get("authors")).first();
    let who = author.and_then(|a| a.get("user")).and_then(|u| u.str("login")).or_else(|| author.and_then(|a| a.str("name"))).unwrap_or("someone");
    Some(
        J::obj()
            .with("oid", oid)
            .with("title", line(node.str("messageHeadline").unwrap_or_default(), 300))
            .with("author", line(who, 60))
            .with("at", seconds(node.str("committedDate").unwrap_or_default()))
            .with("ci", ci(node.get("statusCheckRollup").and_then(|r| r.str("state")))),
    )
}

/// The page's extras as GitHub tells them, read for the window.
pub(super) fn read(text: &str) -> Result<J, String> {
    let root = J::parse(text).ok_or(ODD)?;
    if let Some(error) = root.arr("errors").first() {
        return Err(format!("GitHub said: {}", line(error.str("message").unwrap_or("it refused"), 200)));
    }
    let data = root.get("data").ok_or(ODD)?;
    let repo = data.get("repository").ok_or(ODD)?;
    let pr = repo.get("pullRequest").ok_or("GitHub has no such pull request any more.")?;
    let mine = |c: &J| {
        J::obj()
            .with("id", line(c.str("id").unwrap_or_default(), 128))
            .with("mine", c.flag("viewerDidAuthor"))
            .with("edit", c.flag("viewerCanUpdate"))
            .with("delete", c.flag("viewerCanDelete"))
            .with("reactions", reactions(c))
    };
    let mut comments: Vec<J> = nodes(pr.get("comments")).iter().filter(|c| c.str("id").is_some()).map(mine).collect();
    for thread in nodes(pr.get("reviewThreads")) {
        comments.extend(nodes(thread.get("comments")).iter().filter(|c| c.str("id").is_some()).map(mine));
    }
    let pending = nodes(pr.get("reviews")).first().and_then(|review| {
        let id = review.str("id")?;
        let count = review.get("comments").and_then(|c| c.num("totalCount")).filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64;
        Some(J::obj().with("id", line(id, 128)).with("comments", count))
    });
    let files: Vec<J> = nodes(pr.get("files"))
        .iter()
        .filter_map(|f| {
            let viewed = match f.str("viewerViewedState") {
                Some("VIEWED") => "viewed",
                Some("DISMISSED") => "changed",
                _ => "unviewed",
            };
            let count = |key: &str| f.num(key).filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64;
            Some(J::obj().with("path", line(f.str("path")?, 4096)).with("added", count("additions")).with("removed", count("deletions")).with("change", line(&f.str("changeType").unwrap_or_default().to_ascii_lowercase(), 20)).with("viewed", viewed))
        })
        .collect();
    let mut timeline = Vec::new();
    for item in nodes(pr.get("timelineItems")) {
        let at = seconds(item.str("createdAt").unwrap_or_default());
        let actor = login(item.get("actor"));
        let entry = match item.str("__typename").unwrap_or_default() {
            "PullRequestCommit" => match item.get("commit").and_then(commit) {
                Some(c) => J::obj().with("kind", "commit").with("at", c.num("at").unwrap_or(0.)).with("actor", c.str("author").unwrap_or_default()).with("oid", c.str("oid").unwrap_or_default()).with("title", c.str("title").unwrap_or_default()),
                None => continue,
            },
            kind @ ("LabeledEvent" | "UnlabeledEvent") => {
                let Some(name) = item.get("label").and_then(label) else { continue };
                J::obj().with("kind", if kind == "LabeledEvent" { "labeled" } else { "unlabeled" }).with("at", at).with("actor", actor).with("label", name)
            }
            "ReviewRequestedEvent" => {
                let who = item.get("requestedReviewer").and_then(|r| r.str("login").or_else(|| r.str("name"))).unwrap_or("someone");
                J::obj().with("kind", "review-requested").with("at", at).with("actor", actor).with("who", line(who, 60))
            }
            "HeadRefForcePushedEvent" => J::obj().with("kind", "force-pushed").with("at", at).with("actor", actor),
            "ReadyForReviewEvent" => J::obj().with("kind", "ready").with("at", at).with("actor", actor),
            "ConvertToDraftEvent" => J::obj().with("kind", "draft").with("at", at).with("actor", actor),
            "MergedEvent" => J::obj().with("kind", "merged").with("at", at).with("actor", actor),
            "ClosedEvent" => J::obj().with("kind", "closed").with("at", at).with("actor", actor),
            "ReopenedEvent" => J::obj().with("kind", "reopened").with("at", at).with("actor", actor),
            _ => continue,
        };
        timeline.push(entry);
    }
    Ok(J::obj()
        .with("version", 1u64)
        .with("id", line(pr.str("id").unwrap_or_default(), 128))
        .with("viewer", login(data.get("viewer")))
        .with("labels", J::Arr(nodes(pr.get("labels")).iter().filter_map(label).collect()))
        .with("repoLabels", J::Arr(nodes(repo.get("labels")).iter().filter_map(label).collect()))
        .with("reactions", reactions(pr))
        .with("comments", J::Arr(comments))
        .with("pending", pending.unwrap_or(J::Null))
        .with("commits", J::Arr(nodes(pr.get("commits")).iter().filter_map(|n| n.get("commit")).filter_map(commit).collect()))
        .with("files", J::Arr(files))
        .with("timeline", J::Arr(timeline)))
}

/// `pull-more`: the extras of pull request `number` of `gh`'s repository.
pub(super) fn more(gh: &Github, number: u64) -> Result<String, String> {
    let (owner, name) = gh.repo.split_once('/').ok_or(ODD)?;
    let request = J::obj().with("query", query()).with("variables", J::obj().with("owner", owner).with("name", name).with("number", number)).text();
    let text = gh.graphql_long(&request, UNREAD)?;
    Ok(read(&text)?.text())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What GitHub tells of a pull request's extras is read whatever odd
    /// parts it has: none makes a fall, none passes for another's line.
    #[test]
    fn the_extras_are_read_whatever_they_hold() {
        let text = r#"{"data":{"viewer":{"login":"dev"},"repository":{"labels":{"nodes":[{"id":"L1","name":"bug","color":"d73a4a"},{"name":null}]},
          "pullRequest":{"id":"PR_1","labels":{"nodes":[{"id":"L2","name":"perf\u0007","color":"zz"}]},
          "reactionGroups":[{"content":"THUMBS_UP","viewerHasReacted":true,"reactors":{"totalCount":2}},{"content":"WHAT","reactors":{"totalCount":9}},{"content":"ROCKET","reactors":{"totalCount":0}}],
          "comments":{"nodes":[{"id":"IC_1","viewerDidAuthor":true,"viewerCanUpdate":true,"viewerCanDelete":true},{"noid":1}]},
          "reviewThreads":{"nodes":[{"id":"T","comments":{"nodes":[{"id":"RC_1"}]}}]},
          "reviews":{"nodes":[{"id":"PRR_1","comments":{"totalCount":2}}]},
          "commits":{"nodes":[{"commit":{"oid":"4be1c09aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","messageHeadline":"Draw less","authors":{"nodes":[{"user":{"login":"dev"}}]},"statusCheckRollup":{"state":"FAILURE"}}},{"commit":{"oid":"short"}}]},
          "files":{"nodes":[{"path":"src/pane.rs","additions":31,"deletions":9,"viewerViewedState":"DISMISSED"},{"additions":1}]},
          "timelineItems":{"nodes":[{"__typename":"LabeledEvent","createdAt":"2026-12-19T09:00:00Z","actor":{"login":"dev"},"label":{"name":"performance","color":"aaaaaa"}},{"__typename":"Unknown"},{"__typename":"PullRequestCommit","commit":{"oid":"x"}}]}}}}}"#;
        let got = read(text).unwrap();
        assert_eq!((got.arr("labels").len(), got.arr("repoLabels").len()), (1, 1));
        assert_eq!(got.arr("labels").first().and_then(|l| l.str("name")), Some("perf"));
        assert_eq!(got.arr("reactions").len(), 1);
        assert_eq!((got.arr("comments").len(), got.get("pending").and_then(|p| p.num("comments"))), (2, Some(2.)));
        assert_eq!(got.arr("commits").len(), 1);
        assert_eq!(got.arr("files").first().and_then(|f| f.str("viewed")), Some("changed"));
        assert_eq!(got.arr("timeline").len(), 1);
        assert!(super::read("nonsense").is_err() && super::read(r#"{"data":{"repository":{}}}"#).is_err());
    }
}
