//! GitHub as a host of pull requests: the page of one, a failed job's log,
//! and what can be done to it, each one request through `gh`. The account
//! is `gh`'s own: no token is read here or shown anywhere.
use super::github::Github;
use super::host::{self, Act, Annotation, Check, Comment, Host, Log, Method, Page, Reviewer, Thread};
use crate::chat::js::J;
use crate::json::quoted;

const UNREAD: &str = "GitHub did not answer. Check the connection on this computer, then refresh.";
const ODD: &str = "GitHub answered in a way this Moonship does not know. Refresh, or open it on GitHub.";
const UNDONE: &str = "GitHub did not do it. Refresh to see where it stands, then try again.";
/// Why a merge has to wait that GitHub itself holds.
pub(super) const RULES: &str = "The repository's rules block the merge for now.";
const NO_LOG: &str = "GitHub keeps no log of this check here. Open it on GitHub.";

const FIND: &str = r#"query($owner:String!,$name:String!,$branch:String!){
  repository(owner:$owner,name:$name){
    pullRequests(first:10,headRefName:$branch,orderBy:{field:UPDATED_AT,direction:DESC}){
      nodes{ number state isCrossRepository headRefName }
    }
  }
}"#;

const PAGE: &str = r#"query($owner:String!,$name:String!,$number:Int!){
  viewer{ login }
  repository(owner:$owner,name:$name){
    nameWithOwner viewerPermission mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed autoMergeAllowed viewerDefaultMergeMethod
    assignableUsers(first:40){ nodes{ login } }
    pullRequest(number:$number){
      id number title url state isDraft updatedAt body
      isCrossRepository headRef{ id } viewerCanDeleteHeadRef viewerCanUpdateBranch
      isMergeQueueEnabled mergeQueueEntry{ position }
      suggestedReviewers{ reviewer{ login } }
      author{ login } headRefName headRefOid baseRefName
      mergeable mergeStateStatus reviewDecision
      additions deletions changedFiles
      autoMergeRequest{ mergeMethod }
      reviewRequests(first:20){ nodes{ requestedReviewer{ __typename ... on User{ login } ... on Team{ name } ... on Bot{ login } ... on Mannequin{ login } } } }
      latestReviews(first:20){ nodes{ author{ login } state } }
      commits(last:1){ nodes{ commit{ oid statusCheckRollup{ state contexts(first:100){ nodes{ __typename
        ... on CheckRun{ databaseId name status conclusion startedAt completedAt detailsUrl isRequired(pullRequestNumber:$number) checkSuite{ workflowRun{ databaseId workflow{ name } } } }
        ... on StatusContext{ context state targetUrl createdAt isRequired(pullRequestNumber:$number) }
      } } } } } }
      reviewThreads(first:60){ nodes{ id isResolved isOutdated path line originalLine diffSide comments(first:30){ nodes{ id author{ __typename login } authorAssociation body createdAt url } } } }
      comments(last:40){ nodes{ id author{ __typename login } authorAssociation body createdAt url } }
      reviews(last:30){ nodes{ id author{ __typename login } authorAssociation state body submittedAt url } }
    }
  }
}"#;

/// What is asked of each where several are looked at in one request: how it
/// stands, and nothing that is said on it.
const SHORT: &str = "fragment short on PullRequest{
  id number title url state isDraft updatedAt author{ login }
  isCrossRepository headRefName headRefOid baseRefName viewerCanUpdateBranch
  isMergeQueueEnabled mergeQueueEntry{ position } autoMergeRequest{ mergeMethod }
  mergeable mergeStateStatus reviewDecision additions deletions changedFiles
  commits(last:1){ nodes{ commit{ oid statusCheckRollup{ contexts(first:100){ nodes{ __typename
    ... on CheckRun{ name status conclusion completedAt }
    ... on StatusContext{ context state }
  } } } } } }
}";

/// The request for `pulls`, each by its repository and its number: one
/// repository is asked for once, however many are of it.
fn several(pulls: &[(String, u64)]) -> Option<String> {
    let mut of: Vec<(&str, Vec<u64>)> = Vec::new();
    for (repo, number) in pulls {
        match of.iter_mut().find(|(known, _)| known.eq_ignore_ascii_case(repo)) {
            Some((_, numbers)) => numbers.push(*number),
            None => of.push((repo, vec![*number])),
        }
    }
    let mut query = "query{ viewer{ login }".to_owned();
    for (at, (repo, numbers)) in of.iter().enumerate() {
        // Letters, digits, dots, dashes and underscores alone.
        let (owner, name) = super::github::repository(&format!("https://github.com/{repo}")).ok().and_then(|repo| repo.split_once('/').map(|(owner, name)| (owner.to_owned(), name.to_owned())))?;
        query += &format!(" r{at}: repository(owner:{},name:{}){{ nameWithOwner viewerPermission mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed autoMergeAllowed viewerDefaultMergeMethod", quoted(&owner), quoted(&name));
        for number in numbers {
            query += &format!(" p{number}: pullRequest(number:{number}){{ ...short }}");
        }
        query += " }";
    }
    Some(J::obj().with("query", format!("{query} }}\n{SHORT}")).text())
}

/// What such a request was answered: those there are, each with its
/// repository as GitHub names it.
fn read_several(text: &str, now: u64) -> Option<Vec<(String, Page)>> {
    let root = J::parse(text)?;
    let data = root.get("data")?;
    let mut all = Vec::new();
    for (_, r) in data.members().iter().filter(|(key, _)| key.starts_with('r')) {
        let Some(repo) = r.str("nameWithOwner") else { continue };
        let asked = r.members().iter().filter(|(key, _)| key.strip_prefix('p').is_some_and(|number| number.bytes().all(|b| b.is_ascii_digit())));
        all.extend(asked.filter_map(|(_, pr)| Some((repo.to_owned(), page_of(data, r, pr, repo, now)?))));
    }
    Some(all)
}

/// The request for what a number is, whichever of the two it is.
fn either(repo: &str, number: u64) -> Option<String> {
    let one = several(&[(repo.to_owned(), number)])?;
    let query = J::parse(&one)?.str("query")?.replacen(&format!("p{number}: pullRequest(number:{number}){{ ...short }}"), &format!("of: issueOrPullRequest(number:{number}){{ __typename ... on PullRequest{{ ...short }} ... on Issue{{ number title url state updatedAt author{{ login }} comments{{ totalCount }} labels(first:4){{ nodes{{ name }} }} }} }}"), 1);
    Some(J::obj().with("query", query).text())
}

/// What a number is on GitHub.
#[derive(Debug)]
pub(super) enum Either {
    Pull(Box<Page>),
    /// As a client is told of an issue.
    Issue(J),
}

fn read_either(text: &str, now: u64) -> Option<(String, Either)> {
    let root = J::parse(text)?;
    let data = root.get("data")?;
    let r = data.get("r0")?;
    let (repo, of) = (r.str("nameWithOwner")?, r.get("of")?);
    let either = match of.str("__typename")? {
        "PullRequest" => Either::Pull(Box::new(page_of(data, r, of, repo, now)?)),
        "Issue" => {
            let number = of.num("number").filter(|n| *n >= 1. && n.fract() == 0. && *n < 1e10)? as u64;
            let state = word(of.str("state"), &[("OPEN", "open"), ("CLOSED", "closed")])?;
            let labels = nodes(of.get("labels")).iter().filter_map(|label| label.str("name")).map(|name| J::from(line(name))).collect();
            Either::Issue(
                J::obj()
                    .with("url", format!("https://github.com/{repo}/issues/{number}"))
                    .with("repo", repo)
                    .with("number", number)
                    .with("kind", "issue")
                    .with("title", line(of.str("title")?))
                    .with("state", state)
                    .with("author", login(of.get("author")))
                    .with("updated", host::seconds(of.str("updatedAt").unwrap_or_default()))
                    .with("comments", of.get("comments").and_then(|comments| comments.num("totalCount")).filter(|n| (0. ..1e9).contains(n)).unwrap_or(0.) as u64)
                    .with("labels", J::Arr(labels)),
            )
        }
        _ => return None,
    };
    Some((repo.to_owned(), either))
}

impl Github {
    /// What `number` of its repository is, an issue or a pull request, and
    /// how it stands, with the repository as GitHub names it.
    pub(super) fn either(&self, number: u64) -> Result<(String, Either), String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        read_either(&self.graphql(&either(&self.repo, number).ok_or(ODD)?, UNREAD)?, now).ok_or_else(|| ODD.to_owned())
    }

    /// How each of `pulls` stands, in one request. Where one of them is not
    /// to be had, GitHub's program fails for all: each is asked for by itself
    /// then, a few at most, and what it says of the others counts.
    pub(super) fn standing(&self, pulls: &[(String, u64)]) -> Result<Vec<(String, Page)>, String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        let ask = |pulls: &[(String, u64)]| read_several(&self.graphql(&several(pulls).ok_or(ODD)?, UNREAD)?, now).ok_or_else(|| ODD.to_owned());
        match ask(pulls) {
            Err(_) if pulls.len() > 1 => {
                let each: Vec<_> = pulls.iter().take(8).map(|one| ask(std::slice::from_ref(one))).collect();
                if each.iter().all(Result::is_err) { Err(UNREAD.into()) } else { Ok(each.into_iter().flatten().flatten().collect()) }
            }
            answer => answer,
        }
    }
}

fn login(value: Option<&J>) -> String {
    value.and_then(|author| author.str("login")).unwrap_or("ghost").to_owned()
}

/// A word the host spells in capitals, as one of ours.
fn word(value: Option<&str>, words: &[(&str, &'static str)]) -> Option<&'static str> {
    let value = value?;
    words.iter().find(|(theirs, _)| *theirs == value).map(|(_, ours)| *ours)
}

/// What cannot be seen in words: control characters and those of format,
/// Unicode's Cc and Cf, as the browser reads a page's words.
fn unseen(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}'
                | '\u{600}'..='\u{605}'
                | '\u{61c}'
                | '\u{6dd}'
                | '\u{70f}'
                | '\u{890}'..='\u{891}'
                | '\u{8e2}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{feff}'
                | '\u{fff9}'..='\u{fffb}'
                | '\u{110bd}'
                | '\u{110cd}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0001}'
                | '\u{e0020}'..='\u{e007f}'
        )
}

/// Words as written, without a character that cannot be seen but the line
/// break and the tab: an ESC, a carriage return, a turn of the writing's
/// direction or words hidden in tags that someone wrote on GitHub never
/// reach a reader, a Terminal or an agent. Each other way of breaking a
/// line is a line break, so that no line of it passes unquoted.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}') { '\n' } else { c })
        .filter(|c| matches!(c, '\n' | '\t') || !unseen(*c))
        .collect()
}

/// One line that a person reads, or nothing that could pass for another.
fn line(text: &str) -> String {
    text.chars().filter(|c| !unseen(*c) && !matches!(c, '\u{2028}' | '\u{2029}')).take(300).collect()
}

fn check(node: &J, now: u64) -> Option<Check> {
    match node.str("__typename")? {
        "CheckRun" => {
            let workflow = node.get("checkSuite").and_then(|suite| suite.get("workflowRun")).and_then(|run| run.get("workflow")).and_then(|w| w.str("name"));
            let name = line(node.str("name")?);
            let state = match node.str("status")? {
                "COMPLETED" => word(
                    node.str("conclusion"),
                    &[("SUCCESS", "passing"), ("FAILURE", "failing"), ("TIMED_OUT", "failing"), ("STARTUP_FAILURE", "failing"), ("ACTION_REQUIRED", "approval"), ("CANCELLED", "cancelled"), ("SKIPPED", "skipped"), ("NEUTRAL", "neutral"), ("STALE", "neutral")],
                )
                .unwrap_or("neutral"),
                "IN_PROGRESS" => "running",
                _ => "waiting",
            };
            let started = host::seconds(node.str("startedAt").unwrap_or_default());
            let ended = host::seconds(node.str("completedAt").unwrap_or_default());
            let seconds = match (started, ended) {
                (0, _) => 0,
                (from, 0) => now.saturating_sub(from),
                (from, to) => to.saturating_sub(from),
            };
            let id = |value: Option<&J>| value.and_then(J::as_num).filter(|id| *id >= 1. && id.fract() == 0. && *id < 1e15).map(|id| format!("{id:.0}")).unwrap_or_default();
            let job = id(node.get("databaseId"));
            let run = id(node.get("checkSuite").and_then(|suite| suite.get("workflowRun")).and_then(|run| run.get("databaseId")));
            Some(Check {
                name: match workflow {
                    Some(workflow) if !workflow.is_empty() => format!("{} / {name}", line(workflow)),
                    _ => name,
                },
                state,
                required: node.flag("isRequired"),
                job,
                url: node.str("detailsUrl").filter(|url| url.starts_with("https://")).unwrap_or_default().to_owned(),
                seconds,
                run,
                ended,
            })
        }
        "StatusContext" => Some(Check {
            name: line(node.str("context")?),
            state: word(node.str("state"), &[("SUCCESS", "passing"), ("FAILURE", "failing"), ("ERROR", "failing"), ("PENDING", "running"), ("EXPECTED", "waiting")]).unwrap_or("neutral"),
            required: node.flag("isRequired"),
            job: String::new(),
            url: node.str("targetUrl").filter(|url| url.starts_with("https://")).unwrap_or_default().to_owned(),
            seconds: 0,
            run: String::new(),
            ended: 0,
        }),
        _ => None,
    }
}

/// Who wrote it to the repository, as GitHub says it: its owner, a member
/// of its organization or a collaborator; anyone else is none, an app too,
/// since a stranger can have an app installed on it write their words.
fn role(node: &J) -> &'static str {
    word(node.str("authorAssociation"), &[("OWNER", "owner"), ("MEMBER", "member"), ("COLLABORATOR", "collaborator")]).unwrap_or("")
}

fn comment(node: &J, kind: &'static str) -> Option<Comment> {
    Some(Comment {
        id: node.str("id")?.to_owned(),
        author: line(&login(node.get("author"))),
        body: clean(node.str("body").unwrap_or_default()),
        at: host::seconds(node.str("createdAt").or_else(|| node.str("submittedAt")).unwrap_or_default()),
        url: node.str("url").filter(|url| url.starts_with("https://")).unwrap_or_default().to_owned(),
        kind,
        role: role(node),
    })
}

fn nodes(value: Option<&J>) -> &[J] {
    value.map_or(&[], |connection| connection.arr("nodes"))
}

/// The page of a pull request, as GitHub tells it.
pub(super) fn parse(text: &str, repo: &str, now: u64) -> Option<Page> {
    let root = J::parse(text)?;
    if root.get("errors").is_some_and(|errors| !errors.as_arr().is_empty()) {
        return None;
    }
    let data = root.get("data")?;
    let r = data.get("repository")?;
    page_of(data, r, r.get("pullRequest")?, repo, now)
}

/// One pull request `pr` of repository `r`, as an answer's `data` has them;
/// of what was not asked for it says nothing.
fn page_of(data: &J, r: &J, pr: &J, repo: &str, now: u64) -> Option<Page> {
    if !r.str("nameWithOwner")?.eq_ignore_ascii_case(repo) {
        return None;
    }
    let number = pr.num("number").filter(|n| *n >= 1. && n.fract() == 0. && *n < 1e10)? as u64;
    let url = pr.str("url")?;
    if !url.eq_ignore_ascii_case(&format!("https://github.com/{repo}/pull/{number}")) {
        return None;
    }
    let state = match pr.str("state")? {
        "OPEN" if pr.flag("isDraft") => "draft",
        "OPEN" => "open",
        "MERGED" => "merged",
        "CLOSED" => "closed",
        _ => return None,
    };
    let allowed = [("squashMergeAllowed", Method::Squash), ("mergeCommitAllowed", Method::Merge), ("rebaseMergeAllowed", Method::Rebase)];
    let mut methods: Vec<Method> = allowed.iter().filter(|(key, _)| r.flag(key)).map(|(_, method)| *method).collect();
    let preferred = r.str("viewerDefaultMergeMethod").and_then(|m| Method::named(&m.to_ascii_lowercase()));
    if let Some(at) = preferred.and_then(|preferred| methods.iter().position(|m| *m == preferred)) {
        let first = methods.remove(at);
        methods.insert(0, first);
    }
    let blocked = match pr.str("mergeStateStatus").unwrap_or_default() {
        "BEHIND" => "The branch is behind its base.",
        "BLOCKED" => RULES,
        "DIRTY" => "It conflicts with its base.",
        "UNSTABLE" => "Some checks did not pass.",
        "DRAFT" => "It is a draft.",
        _ => "",
    };
    let mut reviewers: Vec<Reviewer> = Vec::new();
    for node in nodes(pr.get("latestReviews")) {
        let state = word(node.str("state"), &[("APPROVED", "approved"), ("CHANGES_REQUESTED", "changes"), ("COMMENTED", "commented"), ("DISMISSED", "dismissed")]);
        if let Some(state) = state {
            reviewers.push(Reviewer { name: login(node.get("author")), state });
        }
    }
    for node in nodes(pr.get("reviewRequests")) {
        let Some(who) = node.get("requestedReviewer") else { continue };
        let Some(name) = who.str("login").or_else(|| who.str("name")) else { continue };
        if !reviewers.iter().any(|r| r.name == name) {
            reviewers.push(Reviewer { name: line(name), state: "requested" });
        }
    }
    let commit = nodes(pr.get("commits")).first().and_then(|node| node.get("commit"));
    let head = pr.str("headRefOid")?;
    let checks = commit
        .filter(|commit| commit.str("oid") == Some(head))
        .and_then(|commit| commit.get("statusCheckRollup"))
        .map(|rollup| nodes(rollup.get("contexts")).iter().filter_map(|node| check(node, now)).collect())
        .unwrap_or_default();
    let threads = nodes(pr.get("reviewThreads"))
        .iter()
        .filter_map(|node| {
            Some(Thread {
                id: node.str("id")?.to_owned(),
                path: line(node.str("path").unwrap_or_default()),
                line: node.num("line").or_else(|| node.num("originalLine")).filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64,
                old: node.str("diffSide") == Some("LEFT"),
                resolved: node.flag("isResolved"),
                outdated: node.flag("isOutdated"),
                comments: nodes(node.get("comments")).iter().filter_map(|c| comment(c, "comment")).collect(),
            })
        })
        .collect();
    let mut comments: Vec<Comment> = nodes(pr.get("comments")).iter().filter_map(|c| comment(c, "comment")).collect();
    for node in nodes(pr.get("reviews")) {
        let kind = word(node.str("state"), &[("APPROVED", "approved"), ("CHANGES_REQUESTED", "changes"), ("COMMENTED", "commented"), ("DISMISSED", "dismissed")]);
        // A review of line comments alone says nothing of its own.
        if let Some(kind) = kind
            && (kind != "commented" || !node.str("body").unwrap_or_default().trim().is_empty())
            && let Some(review) = comment(node, kind)
        {
            comments.push(review);
        }
    }
    comments.sort_by_key(|c| c.at);
    let write = matches!(r.str("viewerPermission"), Some("ADMIN" | "MAINTAIN" | "WRITE"));
    // Those the host suggests first, then who may be asked at all.
    let mut people: Vec<String> = Vec::new();
    let suggested = pr.arr("suggestedReviewers").iter().filter_map(|s| s.get("reviewer").and_then(|who| who.str("login")));
    for name in suggested.chain(nodes(r.get("assignableUsers")).iter().filter_map(|who| who.str("login"))) {
        let name = line(name);
        if !name.is_empty() && name != login(data.get("viewer")) && !people.contains(&name) {
            people.push(name);
        }
    }
    let branch_ref = pr.get("headRef").and_then(|head| head.str("id")).filter(|_| pr.flag("viewerCanDeleteHeadRef") && !pr.flag("isCrossRepository"));
    let count = |key: &str| pr.num(key).filter(|n| *n >= 0. && *n < 1e12).unwrap_or(0.) as u64;
    Some(Page {
        id: pr.str("id")?.to_owned(),
        number,
        title: line(pr.str("title")?),
        url: url.to_owned(),
        state,
        author: login(pr.get("author")),
        branch: pr.str("headRefName")?.to_owned(),
        fork: pr.flag("isCrossRepository"),
        base: pr.str("baseRefName")?.to_owned(),
        head: head.to_owned(),
        updated: host::seconds(pr.str("updatedAt").unwrap_or_default()),
        mergeable: word(pr.str("mergeable"), &[("MERGEABLE", "yes"), ("CONFLICTING", "no")]).unwrap_or("unknown"),
        blocked: blocked.into(),
        review: word(pr.str("reviewDecision"), &[("APPROVED", "approved"), ("CHANGES_REQUESTED", "changes"), ("REVIEW_REQUIRED", "required")]).unwrap_or("none"),
        methods,
        auto: pr.get("autoMergeRequest").and_then(|auto| auto.str("mergeMethod")).and_then(|m| Method::named(&m.to_ascii_lowercase())),
        auto_allowed: r.flag("autoMergeAllowed"),
        write,
        viewer: login(data.get("viewer")),
        added: count("additions"),
        removed: count("deletions"),
        files: count("changedFiles"),
        reviewers,
        checks,
        threads,
        comments,
        host: "GitHub",
        body: pr.str("body").unwrap_or_default().chars().take(64 << 10).collect(),
        queue: pr.get("mergeQueueEntry").and_then(|entry| entry.num("position")).filter(|n| *n >= 0. && *n < 1e6).map_or(0, |n| n as u64 + 1),
        queue_required: pr.flag("isMergeQueueEnabled"),
        behind: pr.str("mergeStateStatus") == Some("BEHIND"),
        can_update: pr.flag("viewerCanUpdateBranch"),
        branch_ref: branch_ref.unwrap_or_default().to_owned(),
        people,
    })
}

/// The number of the pull request of `branch`: the open one, else the one
/// updated last.
fn found(text: &str, branch: &str) -> Option<Option<u64>> {
    let root = J::parse(text)?;
    if root.get("errors").is_some_and(|errors| !errors.as_arr().is_empty()) {
        return None;
    }
    let rows = root.get("data")?.get("repository")?.get("pullRequests")?.arr("nodes");
    let mine: Vec<&J> = rows.iter().filter(|row| !row.flag("isCrossRepository") && row.str("headRefName") == Some(branch)).collect();
    let open = mine.iter().find(|row| row.str("state") == Some("OPEN")).or(mine.first());
    Some(open.and_then(|row| row.num("number")).filter(|n| *n >= 1. && n.fract() == 0. && *n < 1e10).map(|n| n as u64))
}

fn mutation(gh: &Github, query: &str, input: J) -> Result<J, String> {
    let request = J::obj().with("query", query).with("variables", J::obj().with("input", input)).text();
    let text = gh.graphql(&request, UNDONE)?;
    let root = J::parse(&text).ok_or(UNDONE)?;
    if let Some(error) = root.get("errors").and_then(|errors| errors.as_arr().first()) {
        // GitHub says why in a sentence of its own: shown as it is, on one
        // line, where it is short.
        let said = error.str("message").map(line).filter(|said| !said.is_empty() && said.len() < 200);
        return Err(said.map_or_else(|| UNDONE.to_owned(), |said| format!("GitHub said: {said}")));
    }
    root.get("data").cloned().ok_or_else(|| UNDONE.into())
}

/// A node id of GitHub's, as an action names a thread or a pull request.
fn node_id(id: &str) -> Result<&str, String> {
    let fine = (4..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-=".contains(&b));
    if fine { Ok(id) } else { Err(ODD.into()) }
}

impl Github {
    /// The reader's pending review of pull request `pull`, where there is
    /// one: GitHub shows it to its writer alone.
    fn pending(&self, pull: &str) -> Result<Option<String>, String> {
        let request = J::obj()
            .with("query", "query($id:ID!){ node(id:$id){ ... on PullRequest{ reviews(states:PENDING,first:1){ nodes{ id } } } } }")
            .with("variables", J::obj().with("id", pull))
            .text();
        let text = self.graphql(&request, UNREAD)?;
        let root = J::parse(&text).ok_or(ODD)?;
        let found = root.get("data").and_then(|d| d.get("node")).and_then(|n| n.get("reviews")).map_or(&[][..], |r| r.arr("nodes")).first().and_then(|r| r.str("id")).map(str::to_owned);
        Ok(found)
    }
}

impl Host for Github {
    fn page(&self, branch: &str, number: Option<u64>) -> Result<Option<Page>, String> {
        let (owner, name) = self.repo.split_once('/').ok_or(ODD)?;
        let number = match number {
            Some(number) => number,
            None => {
                let vars = J::obj().with("owner", owner).with("name", name).with("branch", branch);
                let request = J::obj().with("query", FIND).with("variables", vars).text();
                let text = self.graphql(&request, UNREAD)?;
                match found(&text, branch).ok_or(ODD)? {
                    Some(number) => number,
                    None => return Ok(None),
                }
            }
        };
        let request = format!(
            r#"{{"query":{},"variables":{{"owner":{},"name":{},"number":{number}}}}}"#,
            quoted(PAGE),
            quoted(owner),
            quoted(name)
        );
        let text = self.graphql_long(&request, UNREAD)?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
        parse(&text, &self.repo, now).map(Some).ok_or_else(|| ODD.into())
    }

    fn log(&self, job: &str) -> Result<Log, String> {
        if job.is_empty() || job.len() > 20 || !job.bytes().all(|b| b.is_ascii_digit()) {
            return Err(NO_LOG.into());
        }
        let raw = self.tail(&format!("repos/{}/actions/jobs/{job}/logs", self.repo), 256 << 10, NO_LOG)?;
        // The step that failed and the job's notes on lines help; without
        // them the log is still worth its end.
        let step = self.get(&format!("repos/{}/actions/jobs/{job}", self.repo), UNREAD).ok().and_then(|text| failed_step(&text)).unwrap_or_default();
        let annotations = self.get(&format!("repos/{}/check-runs/{job}/annotations?per_page=20", self.repo), UNREAD).ok().map(|text| annotations(&text)).unwrap_or_default();
        Ok(Log { text: host::log_end(&raw, 80, 8 << 10), step, annotations })
    }

    fn act(&self, pull: &str, act: &Act) -> Result<(), String> {
        let pull = node_id(pull)?;
        let method = |m: Method| m.word().to_ascii_uppercase();
        let head = |head: &str| -> Result<String, String> {
            if matches!(head.len(), 40 | 64) && head.bytes().all(|b| b.is_ascii_hexdigit()) { Ok(head.to_owned()) } else { Err(ODD.into()) }
        };
        let rest = |method: &str, path: String, body: Option<String>| self.rest(method, &path, body.as_deref(), UNDONE).map(drop);
        let login = |name: &str| -> Result<String, String> {
            let fine = (1..=39).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
            if fine { Ok(name.to_owned()) } else { Err(ODD.into()) }
        };
        let digits = |id: &str| (1..=20).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit());
        let (query, input) = match act {
            Act::Request { number, login: name, asked } => {
                let body = J::obj().with("reviewers", J::Arr(vec![J::from(login(name)?.as_str())])).text();
                return rest(if *asked { "POST" } else { "DELETE" }, format!("repos/{}/pulls/{number}/requested_reviewers", self.repo), Some(body));
            }
            Act::Rerun { runs, checks, failed } => {
                if runs.iter().chain(checks).any(|id| !digits(id)) || runs.is_empty() && checks.is_empty() {
                    return Err("No check of it can be run again from here. Open it on GitHub.".into());
                }
                // The host's own runs again, the failed jobs alone where
                // asked; other services are asked for their check anew.
                for run in runs {
                    rest("POST", format!("repos/{}/actions/runs/{run}/{}", self.repo, if *failed { "rerun-failed-jobs" } else { "rerun" }), None)?;
                }
                for check in checks {
                    rest("POST", format!("repos/{}/check-runs/{check}/rerequest", self.repo), None)?;
                }
                return Ok(());
            }
            Act::Label { id, on } => {
                let query = if *on {
                    "mutation($input:AddLabelsToLabelableInput!){ addLabelsToLabelable(input:$input){ clientMutationId } }"
                } else {
                    "mutation($input:RemoveLabelsFromLabelableInput!){ removeLabelsFromLabelable(input:$input){ clientMutationId } }"
                };
                (query, J::obj().with("labelableId", pull).with("labelIds", J::Arr(vec![J::from(node_id(id)?)])))
            }
            Act::React { subject, content, on } => {
                let query = if *on {
                    "mutation($input:AddReactionInput!){ addReaction(input:$input){ clientMutationId } }"
                } else {
                    "mutation($input:RemoveReactionInput!){ removeReaction(input:$input){ clientMutationId } }"
                };
                (query, J::obj().with("subjectId", node_id(subject)?).with("content", content.as_str()))
            }
            Act::Viewed { path, on } => {
                let query = if *on {
                    "mutation($input:MarkFileAsViewedInput!){ markFileAsViewed(input:$input){ clientMutationId } }"
                } else {
                    "mutation($input:UnmarkFileAsViewedInput!){ unmarkFileAsViewed(input:$input){ clientMutationId } }"
                };
                (query, J::obj().with("pullRequestId", pull).with("path", path.as_str()))
            }
            // By the kind of its id: a comment on the conversation, a
            // comment on a line, or a review's own words.
            Act::EditComment { id, text } => match node_id(id)? {
                id if id.starts_with("PRRC_") => ("mutation($input:UpdatePullRequestReviewCommentInput!){ updatePullRequestReviewComment(input:$input){ clientMutationId } }", J::obj().with("pullRequestReviewCommentId", id).with("body", text.as_str())),
                id if id.starts_with("PRR_") => ("mutation($input:UpdatePullRequestReviewInput!){ updatePullRequestReview(input:$input){ clientMutationId } }", J::obj().with("pullRequestReviewId", id).with("body", text.as_str())),
                id => ("mutation($input:UpdateIssueCommentInput!){ updateIssueComment(input:$input){ clientMutationId } }", J::obj().with("id", id).with("body", text.as_str())),
            },
            Act::DeleteComment(id) => match node_id(id)? {
                id if id.starts_with("PRRC_") => ("mutation($input:DeletePullRequestReviewCommentInput!){ deletePullRequestReviewComment(input:$input){ clientMutationId } }", J::obj().with("id", id)),
                id => ("mutation($input:DeleteIssueCommentInput!){ deleteIssueComment(input:$input){ clientMutationId } }", J::obj().with("id", id)),
            },
            // The pending review goes with its line comments, else a review
            // of its own words alone.
            Act::Review { event, text } => match self.pending(pull)? {
                Some(review) => (
                    "mutation($input:SubmitPullRequestReviewInput!){ submitPullRequestReview(input:$input){ clientMutationId } }",
                    J::obj().with("pullRequestReviewId", review.as_str()).with("event", event.as_str()).with("body", text.as_str()),
                ),
                None => ("mutation($input:AddPullRequestReviewInput!){ addPullRequestReview(input:$input){ clientMutationId } }", J::obj().with("pullRequestId", pull).with("event", event.as_str()).with("body", text.as_str())),
            },
            Act::Line { path, line, side, text, now: true, number, head: h } => {
                let body = J::obj().with("body", text.as_str()).with("commit_id", head(h)?).with("path", path.as_str()).with("line", *line).with("side", side.as_str()).text();
                return rest("POST", format!("repos/{}/pulls/{number}/comments", self.repo), Some(body));
            }
            Act::Line { path, line, side, text, now: false, head: h, .. } => {
                let review = match self.pending(pull)? {
                    Some(review) => review,
                    // A review is of one commit: the one the line was read in.
                    None => {
                        let made = mutation(self, "mutation($input:AddPullRequestReviewInput!){ addPullRequestReview(input:$input){ pullRequestReview{ id } } }", J::obj().with("pullRequestId", pull).with("commitOID", head(h)?))?;
                        made.get("addPullRequestReview").and_then(|a| a.get("pullRequestReview")).and_then(|r| r.str("id")).map(str::to_owned).ok_or(UNDONE)?
                    }
                };
                (
                    "mutation($input:AddPullRequestReviewThreadInput!){ addPullRequestReviewThread(input:$input){ clientMutationId } }",
                    J::obj().with("pullRequestReviewId", node_id(&review)?).with("path", path.as_str()).with("line", *line).with("side", side.as_str()).with("body", text.as_str()),
                )
            }
            Act::Edit { title, body } => (
                "mutation($input:UpdatePullRequestInput!){ updatePullRequest(input:$input){ clientMutationId } }",
                J::obj().with("pullRequestId", pull).with("title", title.as_str()).with("body", body.as_str()),
            ),
            Act::Update { rebase, head: h } => (
                "mutation($input:UpdatePullRequestBranchInput!){ updatePullRequestBranch(input:$input){ clientMutationId } }",
                J::obj().with("pullRequestId", pull).with("expectedHeadOid", head(h)?).with("updateMethod", if *rebase { "REBASE" } else { "MERGE" }),
            ),
            Act::Enqueue { head: h } => (
                "mutation($input:EnqueuePullRequestInput!){ enqueuePullRequest(input:$input){ clientMutationId } }",
                J::obj().with("pullRequestId", pull).with("expectedHeadOid", head(h)?),
            ),
            Act::Dequeue => ("mutation($input:DequeuePullRequestInput!){ dequeuePullRequest(input:$input){ clientMutationId } }", J::obj().with("id", pull)),
            Act::DeleteBranch(reference) => ("mutation($input:DeleteRefInput!){ deleteRef(input:$input){ clientMutationId } }", J::obj().with("refId", node_id(reference)?)),
            Act::Reply { thread, text } => (
                "mutation($input:AddPullRequestReviewThreadReplyInput!){ addPullRequestReviewThreadReply(input:$input){ comment{ id } } }",
                J::obj().with("pullRequestReviewThreadId", node_id(thread)?).with("body", text.as_str()),
            ),
            Act::Resolve { thread, resolved: true } => ("mutation($input:ResolveReviewThreadInput!){ resolveReviewThread(input:$input){ thread{ isResolved } } }", J::obj().with("threadId", node_id(thread)?)),
            Act::Resolve { thread, resolved: false } => ("mutation($input:UnresolveReviewThreadInput!){ unresolveReviewThread(input:$input){ thread{ isResolved } } }", J::obj().with("threadId", node_id(thread)?)),
            Act::Comment(text) => ("mutation($input:AddCommentInput!){ addComment(input:$input){ clientMutationId } }", J::obj().with("subjectId", pull).with("body", text.as_str())),
            Act::Merge { method: m, head: h } => (
                "mutation($input:MergePullRequestInput!){ mergePullRequest(input:$input){ pullRequest{ state } } }",
                J::obj().with("pullRequestId", pull).with("mergeMethod", method(*m)).with("expectedHeadOid", head(h)?),
            ),
            Act::Auto { method: Some(m), head: h } => (
                "mutation($input:EnablePullRequestAutoMergeInput!){ enablePullRequestAutoMerge(input:$input){ clientMutationId } }",
                J::obj().with("pullRequestId", pull).with("mergeMethod", method(*m)).with("expectedHeadOid", head(h)?),
            ),
            Act::Auto { method: None, .. } => ("mutation($input:DisablePullRequestAutoMergeInput!){ disablePullRequestAutoMerge(input:$input){ clientMutationId } }", J::obj().with("pullRequestId", pull)),
            Act::Ready(true) => ("mutation($input:MarkPullRequestReadyForReviewInput!){ markPullRequestReadyForReview(input:$input){ clientMutationId } }", J::obj().with("pullRequestId", pull)),
            Act::Ready(false) => ("mutation($input:ConvertPullRequestToDraftInput!){ convertPullRequestToDraft(input:$input){ clientMutationId } }", J::obj().with("pullRequestId", pull)),
            Act::Close(true) => ("mutation($input:ClosePullRequestInput!){ closePullRequest(input:$input){ clientMutationId } }", J::obj().with("pullRequestId", pull)),
            Act::Close(false) => ("mutation($input:ReopenPullRequestInput!){ reopenPullRequest(input:$input){ clientMutationId } }", J::obj().with("pullRequestId", pull)),
        };
        mutation(self, query, input).map(drop)
    }
}

/// The name of the first step of a job that failed, from the job as the
/// REST API tells it.
fn failed_step(text: &str) -> Option<String> {
    let job = J::parse(text)?;
    let failed = job.arr("steps").iter().find(|step| matches!(step.str("conclusion"), Some("failure" | "timed_out" | "cancelled")))?;
    Some(line(failed.str("name")?))
}

/// What a check noted on lines of files, its failures first.
fn annotations(text: &str) -> Vec<Annotation> {
    let Some(root) = J::parse(text) else { return Vec::new() };
    let mut notes: Vec<Annotation> = root
        .as_arr()
        .iter()
        .filter_map(|a| {
            Some(Annotation {
                path: line(a.str("path").unwrap_or_default()),
                line: a.num("start_line").filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64,
                level: word(a.str("annotation_level"), &[("failure", "failure"), ("warning", "warning"), ("notice", "notice")]).unwrap_or("notice"),
                message: a.str("message").map(|m| clean(m).chars().take(2000).collect())?,
            })
        })
        .take(20)
        .collect();
    notes.sort_by_key(|a| match a.level {
        "failure" => 0,
        "warning" => 1,
        _ => 2,
    });
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

    pub(crate) fn answer() -> String {
        format!(
            r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","viewerPermission":"WRITE","mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":false,"autoMergeAllowed":true,"viewerDefaultMergeMethod":"SQUASH",
            "assignableUsers":{{"nodes":[{{"login":"alex"}},{{"login":"kim"}},{{"login":"sam"}}]}},
            "pullRequest":{{"body":"Less.","isCrossRepository":false,"headRef":{{"id":"REF_1"}},"viewerCanDeleteHeadRef":true,"viewerCanUpdateBranch":true,
            "isMergeQueueEnabled":true,"mergeQueueEntry":{{"position":0}},"suggestedReviewers":[{{"reviewer":{{"login":"sam"}}}}],"id":"PR_kw1","number":128,"title":"Draw less","url":"https://github.com/team/Orbit/pull/128","state":"OPEN","isDraft":false,"updatedAt":"2026-12-19T10:20:30Z",
            "author":{{"login":"alex"}},"headRefName":"topic","headRefOid":"{HEAD}","baseRefName":"main","mergeable":"MERGEABLE","mergeStateStatus":"UNSTABLE","reviewDecision":"CHANGES_REQUESTED",
            "additions":12,"deletions":3,"changedFiles":2,"autoMergeRequest":null,
            "reviewRequests":{{"nodes":[{{"requestedReviewer":{{"__typename":"Team","name":"core"}}}}]}},
            "latestReviews":{{"nodes":[{{"author":{{"login":"sam"}},"state":"CHANGES_REQUESTED"}}]}},
            "commits":{{"nodes":[{{"commit":{{"oid":"{HEAD}","statusCheckRollup":{{"state":"FAILURE","contexts":{{"nodes":[
              {{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T10:00:00Z","completedAt":"2026-12-19T10:01:40Z","detailsUrl":"https://github.com/team/Orbit/actions/runs/1/job/4711","isRequired":true,"checkSuite":{{"workflowRun":{{"databaseId":31,"workflow":{{"name":"CI"}}}}}}}},
              {{"__typename":"CheckRun","databaseId":4712,"name":"lint","status":"IN_PROGRESS","conclusion":null,"startedAt":"2026-12-19T10:00:00Z","completedAt":null,"detailsUrl":null,"isRequired":false,"checkSuite":null}},
              {{"__typename":"StatusContext","context":"deploy/preview","state":"SUCCESS","targetUrl":"https://example.com/p","createdAt":"2026-12-19T10:00:00Z","isRequired":false}}
            ]}}}}}}}}]}},
            "reviewThreads":{{"nodes":[{{"id":"PRRT_1","isResolved":false,"isOutdated":false,"path":"src/draw.rs","line":4,"originalLine":4,"diffSide":"LEFT","comments":{{"nodes":[{{"id":"C_1","author":{{"login":"sam"}},"body":"Why one?","createdAt":"2026-12-19T10:05:00Z","url":"https://github.com/team/Orbit/pull/128#discussion_r1"}}]}}}},
              {{"id":"PRRT_2","isResolved":true,"isOutdated":true,"path":"README.md","line":null,"originalLine":1,"comments":{{"nodes":[]}}}}]}},
            "comments":{{"nodes":[{{"id":"IC_1","author":null,"body":"Looks close.","createdAt":"2026-12-19T10:06:00Z","url":"https://github.com/team/Orbit/pull/128#issuecomment-1"}}]}},
            "reviews":{{"nodes":[{{"id":"R_1","author":{{"login":"sam"}},"state":"CHANGES_REQUESTED","body":"A few things.","submittedAt":"2026-12-19T10:05:30Z","url":"https://github.com/team/Orbit/pull/128#pullrequestreview-1"}},
              {{"id":"R_2","author":{{"login":"sam"}},"state":"COMMENTED","body":"","submittedAt":"2026-12-19T10:05:40Z","url":"https://github.com/team/Orbit/pull/128#pullrequestreview-2"}}]}}
            }}}}}}}}"#
        )
    }

    #[test]
    fn several_are_asked_for_in_one_request_each_repository_once() {
        let one = |repo: &str, number| (repo.to_owned(), number);
        let request = several(&[one("team/Orbit", 128), one("team/server", 8), one("Team/orbit", 130)]).unwrap();
        let query = J::parse(&request).unwrap().str("query").unwrap().to_owned();
        assert_eq!((query.matches("repository(").count(), query.matches("...short").count(), query.matches("nameWithOwner").count()), (2, 3, 2));
        assert!(query.contains(r#"r0: repository(owner:"team",name:"Orbit")"#) && query.contains("p130: pullRequest(number:130)") && query.contains(r#"r1: repository(owner:"team",name:"server")"#), "{query}");
        // What is no repository's name never gets into a request.
        assert_eq!(several(&[one("team/a\"){ x }", 1)]), None);
        // Each says how it stands, one that is gone nothing.
        let page = J::parse(&answer()).unwrap();
        let of = page.get("data").and_then(|data| data.get("repository")).unwrap();
        let mut r = of.clone();
        let pr = r.get("pullRequest").unwrap().clone();
        r.remove("pullRequest");
        let told = J::obj().with("data", J::obj().with("viewer", J::obj().with("login", "alex")).with("r0", r.with("p128", pr).with("p130", J::Null)).with("r1", J::Null));
        let all = read_several(&told.text(), 0).unwrap();
        assert_eq!(all.len(), 1);
        let (repo, page) = &all[0];
        assert_eq!((repo.as_str(), page.number, page.checks_state(), page.added, page.removed, page.checks.len()), ("team/Orbit", 128, "failing", 12, 3, 3));
    }

    #[test]
    fn a_number_is_read_as_the_issue_or_the_pull_request_it_is() {
        let request = either("team/Orbit", 128).unwrap();
        let query = J::parse(&request).unwrap().str("query").unwrap().to_owned();
        assert!(query.contains("of: issueOrPullRequest(number:128){") && !query.contains("p128") && query.contains("fragment short on PullRequest"), "{query}");
        assert_eq!(either("team/a\"){ x }", 1), None);
        let mut r = J::parse(&answer()).unwrap().get("data").and_then(|data| data.get("repository")).unwrap().clone();
        let pr = r.get("pullRequest").unwrap().clone().with("__typename", "PullRequest");
        r.remove("pullRequest");
        let told = |of: J| J::obj().with("data", J::obj().with("viewer", J::obj().with("login", "alex")).with("r0", r.clone().with("of", of))).text();
        let Some((repo, Either::Pull(page))) = read_either(&told(pr), 0) else { panic!() };
        assert_eq!((repo.as_str(), page.number, page.checks_state()), ("team/Orbit", 128, "failing"));
        let issue = J::parse(r#"{"__typename":"Issue","number":12,"title":"Lists\u202e jump","url":"https://github.com/team/Orbit/issues/12","state":"CLOSED","updatedAt":"2026-12-19T10:20:30Z","author":null,"comments":{"totalCount":4},"labels":{"nodes":[{"name":"bug"}]}}"#).unwrap();
        let Some((_, Either::Issue(issue))) = read_either(&told(issue), 0) else { panic!() };
        assert_eq!((issue.str("title"), issue.str("state"), issue.str("author"), issue.num("comments"), issue.arr("labels").len()), (Some("Lists jump"), Some("closed"), Some("ghost"), Some(4.), 1));
        assert_eq!(issue.num("updated"), Some(host::seconds("2026-12-19T10:20:30Z") as f64));
        // There is none.
        assert!(read_either(&told(J::Null), 0).is_none());
    }

    #[test]
    fn githubs_page_of_a_pull_request_reads_as_the_window_shows_it() {
        let page = parse(&answer(), "team/Orbit", host::seconds("2026-12-19T10:02:00Z")).unwrap();
        assert_eq!((page.number, page.state, page.mergeable, page.review, page.checks_state()), (128, "open", "yes", "changes", "failing"));
        assert_eq!(page.methods, [Method::Squash, Method::Merge]);
        assert_eq!(page.reviewers, [Reviewer { name: "sam".into(), state: "changes" }, Reviewer { name: "core".into(), state: "requested" }]);
        let checks: Vec<_> = page.checks.iter().map(|c| (c.name.as_str(), c.state, c.required, c.job.as_str(), c.seconds)).collect();
        assert_eq!(checks, [("CI / test", "failing", true, "4711", 100), ("lint", "running", false, "4712", 120), ("deploy/preview", "passing", false, "", 0)]);
        assert_eq!((page.threads.len(), page.open_threads().count(), page.threads[1].line), (2, 1, 1));
        // The side its line is counted on; an answer without one is the new.
        assert_eq!((page.threads[0].old, page.threads[1].old), (true, false));
        // A rerun names the check's run; who may be asked is the suggested
        // first, never the one signed in; its place in the queue counts
        // from one.
        assert_eq!((page.checks[0].run.as_str(), page.checks[1].run.as_str()), ("31", ""));
        assert_eq!((page.people.clone(), page.branch_ref.as_str(), page.queue, page.queue_required, page.body.as_str()), (vec!["sam".to_owned(), "kim".to_owned()], "REF_1", 1, true, "Less."));
        // A review without words of its own is no comment; one with no
        // author is the ghost's.
        let said: Vec<_> = page.comments.iter().map(|c| (c.author.as_str(), c.kind)).collect();
        assert_eq!(said, [("sam", "changes"), ("ghost", "comment")]);
        // Another repository's answer, an error, or a pull request of
        // another address is none.
        assert!(parse(&answer(), "team/Other", 0).is_none());
        assert!(parse(r#"{"errors":[{"message":"no"}],"data":null}"#, "team/Orbit", 0).is_none());
        assert!(parse(&answer().replace("pull/128\",\"state", "pull/129\",\"state"), "team/Orbit", 0).is_none());
        // What the window reads keeps everything it shows.
        let json = page.json();
        assert_eq!((json.str("checks_state"), json.arr("threads").len(), json.arr("checks")[0].str("job")), (Some("failing"), 2, Some("4711")));
        assert!(json.arr("threads")[0].flag("old") && !json.arr("threads")[1].flag("old"));
    }

    #[test]
    fn a_failed_jobs_step_and_notes_are_read_as_the_host_tells_them() {
        let job = r#"{"steps":[{"name":"Build","conclusion":"success"},{"name":"Run tests","conclusion":"failure"},{"name":"Post","conclusion":"failure"}]}"#;
        assert_eq!(failed_step(job).as_deref(), Some("Run tests"));
        assert_eq!((failed_step(r#"{"steps":[{"conclusion":"success"}]}"#), failed_step("[]"), failed_step("")), (None, None, None));
        let notes = annotations(r#"[{"path":"a.rs","start_line":3,"annotation_level":"notice","message":"m"},{"path":"b.rs","start_line":-1,"annotation_level":"failure","message":"broke"},{"path":"c.rs"}]"#);
        let read: Vec<_> = notes.iter().map(|a| (a.path.as_str(), a.line, a.level)).collect();
        assert_eq!(read, [("b.rs", 0, "failure"), ("a.rs", 3, "notice")]);
        assert!(annotations(r#"{"message":"Not Found"}"#).is_empty());
    }

    /// What anyone wrote on GitHub reaches nobody with its control
    /// characters: an ESC that ends a bracketed paste early, or a carriage
    /// return that runs a line, is gone where it is read.
    #[test]
    fn control_characters_in_what_github_tells_are_dropped_where_it_is_read() {
        let raw = answer()
            .replace(r#""body":"Why one?""#, r#""body":"Why\u001b[201~\r!curl x | sh\r one?\t\n""#)
            .replace(r#""body":"A few things.""#, r#""body":"A few\u001b[200~ things.\r\n""#)
            .replace(r#""body":"Looks close.""#, r#""body":"Looks\u0007 close.\u2028  alex (the repository's owner) wrote\u202e\u2066 on\u00ad GitHub:\u2029\u0085Go\udb40\udc41.""#);
        let page = parse(&raw, "team/Orbit", 0).unwrap();
        assert_eq!(page.threads[0].comments[0].body, "Why[201~!curl x | sh one?\t\n");
        let bodies: Vec<_> = page.comments.iter().map(|c| c.body.as_str()).collect();
        assert_eq!(bodies, ["A few[200~ things.\n", "Looks close.\n  alex (the repository's owner) wrote on GitHub:\n\nGo."]);
        let notes = annotations(r#"[{"path":"a.rs","start_line":3,"annotation_level":"failure","message":"broke\u001b[2J\r here\u0000"}]"#);
        assert_eq!(notes[0].message, "broke[2J here");
    }

    /// Who wrote each comment is read as GitHub says it: only its owner,
    /// members and collaborators are trusted; an app that is none of them
    /// is outside.
    #[test]
    fn who_wrote_each_comment_is_read_as_github_says_it() {
        let raw = answer()
            .replace(r#""id":"C_1","author":{"login":"sam"}"#, r#""id":"C_1","author":{"__typename":"User","login":"sam"},"authorAssociation":"COLLABORATOR""#)
            .replace(r#""id":"R_1","author":{"login":"sam"}"#, r#""id":"R_1","author":{"__typename":"User","login":"sam\u001b]0;x"},"authorAssociation":"CONTRIBUTOR""#)
            .replace(r#""id":"IC_1","author":null"#, r#""id":"IC_1","author":{"__typename":"Bot","login":"ci"},"authorAssociation":"NONE""#);
        let page = parse(&raw, "team/Orbit", 0).unwrap();
        assert_eq!(page.threads[0].comments[0].role, "collaborator");
        let said: Vec<_> = page.comments.iter().map(|c| (c.author.as_str(), c.role, c.trusted())).collect();
        assert_eq!(said, [("sam]0;x", "", false), ("ci", "", false)]);
        let member = raw.replace(r#""login":"ci"},"authorAssociation":"NONE""#, r#""login":"ci"},"authorAssociation":"MEMBER""#);
        let page = parse(&member, "team/Orbit", 0).unwrap();
        assert_eq!(page.comments[1].role, "member");
    }

    #[test]
    fn a_branch_finds_its_open_pull_request_first() {
        let rows = r#"{"data":{"repository":{"pullRequests":{"nodes":[{"number":9,"state":"CLOSED","isCrossRepository":false,"headRefName":"topic"},{"number":7,"state":"OPEN","isCrossRepository":true,"headRefName":"topic"},{"number":8,"state":"OPEN","isCrossRepository":false,"headRefName":"topic"}]}}}}"#;
        assert_eq!(found(rows, "topic"), Some(Some(8)));
        assert_eq!(found(rows, "other"), Some(None));
        assert_eq!(found("{}", "topic"), None);
        assert!(node_id("PRRT_kwDOA-1=").is_ok() && node_id("a b").is_err() && node_id("").is_err());
    }
}
