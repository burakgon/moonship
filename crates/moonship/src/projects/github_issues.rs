//! GitHub as a host of issues, each one request through `gh` as the pull
//! requests' host makes them (`github.rs`). The account is `gh`'s own: no
//! token is read here or shown anywhere.
use super::github::{Github, Permit};
use super::issues::{Act, BODY, COMMENTS, FIRST, Filter, Issue, Issues, Label, Listing, Note, TITLE, Viewed, pictures};
use crate::chat::js::J;

const FAILED: &str = "GitHub did not answer about its issues. Check this computer's connection and try again.";
const UNREAD: &str = "GitHub gave an answer about its issues that could not be read.";

const LIST: &str = "query($q:String!,$n:Int!,$owner:String!,$name:String!){viewer{login}\
repository(owner:$owner,name:$name){labels(first:100,orderBy:{field:NAME,direction:ASC}){nodes{id name color}}milestones(first:50,states:OPEN){nodes{title}}}\
search(type:ISSUE,query:$q,first:$n){issueCount nodes{...on Issue{id number title state url createdAt updatedAt author{login}\
labels(first:10){nodes{id name color}}assignees(first:5){nodes{login}}comments{totalCount}milestone{title}}}}}";

const VIEW: &str = "query($owner:String!,$name:String!,$n:Int!,$c:Int!){viewer{login id}\
repository(owner:$owner,name:$name){id issue(number:$n){id number title state stateReason url createdAt updatedAt body bodyHTML author{login}\
labels(first:20){nodes{id name color}}assignees(first:10){nodes{login}}milestone{title}\
comments(last:$c){totalCount nodes{author{login}createdAt body bodyHTML}}}\
labels(first:100,orderBy:{field:NAME,direction:ASC}){nodes{id name color}}}}";

pub(super) struct GithubIssues {
    gh: Github,
    /// Leaves room for the window's other requests while GitHub is slow.
    _permit: Permit,
}

impl GithubIssues {
    pub(super) fn connect(repo: String) -> Result<Self, String> {
        let permit = Permit::acquire()?;
        Ok(Self { gh: Github::connect(repo)?, _permit: permit })
    }

    fn owner_name(&self) -> J {
        let (owner, name) = self.gh.repo.split_once('/').unwrap_or_default();
        J::obj().with("owner", owner).with("name", name)
    }

    /// Asks GitHub, and reads what it said: its first refusal as words.
    fn ask(&self, query: &str, variables: J) -> Result<J, String> {
        let request = J::obj().with("query", query).with("variables", variables).text();
        let text = self.gh.graphql(&request, FAILED)?;
        let told = J::parse(&text).ok_or(UNREAD)?;
        if let Some(error) = told.arr("errors").first() {
            let said: String = error.str("message").unwrap_or("it refused").chars().filter(|c| !c.is_control()).take(200).collect();
            return Err(format!("GitHub said: {said}"));
        }
        told.get("data").cloned().ok_or_else(|| UNREAD.into())
    }

    fn read(&self, number: u64) -> Result<J, String> {
        self.ask(VIEW, self.owner_name().with("n", number).with("c", COMMENTS))
    }
}

/// Seconds since 1970 of GitHub's time, `2026-12-17T10:00:00Z`; 0 for
/// anything else. The `pr` part's `host::seconds` is the same; one goes at
/// the join.
pub(crate) fn seconds(iso: &str) -> u64 {
    let digits = |from: usize, to: usize| iso.get(from..to).filter(|part| part.bytes().all(|b| b.is_ascii_digit())).and_then(|part| part.parse::<i64>().ok());
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (digits(0, 4), digits(5, 7), digits(8, 10), digits(11, 13), digits(14, 16), digits(17, 19)) else {
        return 0;
    };
    if !(1970..10000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return 0;
    }
    let days = crate::tasks::schedule::days_from_civil(year, month as u8, day as u8);
    u64::try_from(days * 86_400 + hour * 3_600 + minute * 60 + second).unwrap_or(0)
}

/// One line that a person reads, or nothing that could pass for another.
fn line(text: &str, most: usize) -> String {
    text.chars().filter(|c| !c.is_control() && !matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).take(most).collect()
}

fn login(node: &J) -> String {
    line(node.get("author").and_then(|a| a.str("login")).unwrap_or("ghost"), 40)
}

fn nodes<'a>(node: &'a J, key: &str) -> &'a [J] {
    node.get(key).map_or(&[][..], |l| l.arr("nodes"))
}

fn labels(node: &J) -> Vec<Label> {
    nodes(node, "labels")
        .iter()
        .filter_map(|l| {
            let color: String = l.str("color").unwrap_or_default().chars().filter(char::is_ascii_hexdigit).take(6).collect();
            Some(Label { id: l.str("id").unwrap_or_default().to_owned(), name: line(l.str("name")?, 100), color: if color.len() == 6 { color } else { "888888".into() } })
        })
        .collect()
}

fn body(text: &str) -> String {
    text.chars().take(BODY).collect()
}

fn issue(node: &J) -> Option<Issue> {
    let number = node.num("number").filter(|n| *n >= 1. && *n < 9e15)? as u64;
    Some(Issue {
        id: node.str("id").unwrap_or_default().to_owned(),
        number,
        title: line(node.str("title")?, TITLE),
        state: if node.str("state") == Some("CLOSED") { "closed" } else { "open" },
        reason: line(&node.str("stateReason").unwrap_or_default().to_ascii_lowercase(), 40),
        url: node.str("url").filter(|u| u.starts_with("https://")).unwrap_or_default().to_owned(),
        author: login(node),
        created: seconds(node.str("createdAt").unwrap_or_default()),
        updated: seconds(node.str("updatedAt").unwrap_or_default()),
        labels: labels(node),
        assignees: nodes(node, "assignees").iter().filter_map(|n| n.str("login").map(|l| line(l, 40))).collect(),
        milestone: line(node.get("milestone").and_then(|m| m.str("title")).unwrap_or_default(), 200),
        comments: node.get("comments").and_then(|c| c.num("totalCount")).filter(|n| *n >= 0. && *n < 9e15).unwrap_or(0.) as u64,
        body: body(node.str("body").unwrap_or_default()),
        pictures: pictures(node.str("bodyHTML").unwrap_or_default()),
        notes: nodes(node, "comments")
            .iter()
            .map(|c| Note { author: login(c), at: seconds(c.str("createdAt").unwrap_or_default()), body: body(c.str("body").unwrap_or_default()), pictures: pictures(c.str("bodyHTML").unwrap_or_default()) })
            .collect(),
    })
}

impl Issues for GithubIssues {
    fn list(&self, filter: &Filter) -> Result<Listing, String> {
        let mut q = format!("repo:{} is:issue sort:updated-desc", self.gh.repo);
        if filter.state != "all" {
            q.push_str(&format!(" is:{}", filter.state));
        }
        if filter.mine {
            q.push_str(" author:@me");
        }
        if filter.assigned {
            q.push_str(" assignee:@me");
        }
        if let Some(label) = &filter.label {
            q.push_str(&format!(" label:\"{label}\""));
        }
        if let Some(milestone) = &filter.milestone {
            q.push_str(&format!(" milestone:\"{milestone}\""));
        }
        if !filter.words.is_empty() {
            q.push(' ');
            q.push_str(&filter.words);
        }
        let data = self.ask(LIST, self.owner_name().with("q", q).with("n", FIRST))?;
        let search = data.get("search").ok_or(UNREAD)?;
        let repository = data.get("repository");
        Ok(Listing {
            repo: self.gh.repo.clone(),
            viewer: line(data.get("viewer").and_then(|v| v.str("login")).unwrap_or_default(), 40),
            count: search.num("issueCount").filter(|n| *n >= 0. && *n < 9e15).unwrap_or(0.) as u64,
            issues: search.arr("nodes").iter().filter_map(issue).collect(),
            labels: repository.map(labels).unwrap_or_default(),
            milestones: repository.map_or(&[][..], |r| nodes(r, "milestones")).iter().filter_map(|m| m.str("title").map(|t| line(t, 200))).collect(),
        })
    }

    fn view(&self, number: u64) -> Result<Viewed, String> {
        let data = self.read(number)?;
        let repository = data.get("repository");
        let found = repository.and_then(|r| r.get("issue")).and_then(issue).ok_or_else(|| format!("{} has no issue #{number}.", self.gh.repo))?;
        Ok(Viewed { repo: self.gh.repo.clone(), viewer: line(data.get("viewer").and_then(|v| v.str("login")).unwrap_or_default(), 40), issue: found, labels: repository.map(labels).unwrap_or_default() })
    }

    fn act(&self, number: u64, act: &Act) -> Result<(), String> {
        let data = self.read(number)?;
        let repository = data.get("repository");
        let id = repository.and_then(|r| r.get("issue")).and_then(|i| i.str("id")).ok_or_else(|| format!("{} has no issue #{number}.", self.gh.repo))?.to_owned();
        let (mutation, input) = match act {
            Act::Comment(words) => ("mutation($i:AddCommentInput!){addComment(input:$i){clientMutationId}}", J::obj().with("subjectId", id).with("body", words.as_str())),
            Act::Close(not_planned) => ("mutation($i:CloseIssueInput!){closeIssue(input:$i){clientMutationId}}", J::obj().with("issueId", id).with("stateReason", if *not_planned { "NOT_PLANNED" } else { "COMPLETED" })),
            Act::Reopen => ("mutation($i:ReopenIssueInput!){reopenIssue(input:$i){clientMutationId}}", J::obj().with("issueId", id)),
            Act::Assign(on) => {
                let me = data.get("viewer").and_then(|v| v.str("id")).ok_or(UNREAD)?;
                let input = J::obj().with("assignableId", id).with("assigneeIds", J::Arr(vec![J::from(me)]));
                if *on {
                    ("mutation($i:AddAssigneesToAssignableInput!){addAssigneesToAssignable(input:$i){clientMutationId}}", input)
                } else {
                    ("mutation($i:RemoveAssigneesFromAssignableInput!){removeAssigneesFromAssignable(input:$i){clientMutationId}}", input)
                }
            }
            Act::Label(name, on) => {
                let all = repository.map(labels).unwrap_or_default();
                let label = all.iter().find(|l| l.name == *name && !l.id.is_empty()).ok_or_else(|| format!("{} has no label {name}.", self.gh.repo))?;
                let input = J::obj().with("labelableId", id).with("labelIds", J::Arr(vec![J::from(label.id.as_str())]));
                if *on {
                    ("mutation($i:AddLabelsToLabelableInput!){addLabelsToLabelable(input:$i){clientMutationId}}", input)
                } else {
                    ("mutation($i:RemoveLabelsFromLabelableInput!){removeLabelsFromLabelable(input:$i){clientMutationId}}", input)
                }
            }
        };
        self.ask(mutation, J::obj().with("i", input)).map(|_| ())
    }

    fn file(&self, title: &str, words: &str) -> Result<(u64, String), String> {
        let data = self.ask("query($owner:String!,$name:String!){repository(owner:$owner,name:$name){id}}", self.owner_name())?;
        let repo = data.get("repository").and_then(|r| r.str("id")).ok_or(UNREAD)?.to_owned();
        let made = self.ask("mutation($i:CreateIssueInput!){createIssue(input:$i){issue{number url}}}", J::obj().with("i", J::obj().with("repositoryId", repo).with("title", title).with("body", words)))?;
        let issue = made.get("createIssue").and_then(|c| c.get("issue")).ok_or(UNREAD)?;
        let number = issue.num("number").filter(|n| *n >= 1. && *n < 9e15).ok_or(UNREAD)? as u64;
        Ok((number, issue.str("url").unwrap_or_default().to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn githubs_answer_reads_as_an_issue_and_what_is_odd_in_it_as_nothing() {
        assert_eq!(seconds("1970-01-02T00:00:01Z"), 86_401);
        assert_eq!(seconds("2026-12-19T10:20:30.5Z"), 1_797_675_630);
        for bad in ["", "bad", "2026-13-01T00:00:00Z", "1969-12-31T23:59:59Z"] {
            assert_eq!(seconds(bad), 0, "{bad}");
        }
        let node = J::parse(r#"{"number":4,"title":"Crash\u0007 on \u202estart","state":"CLOSED","stateReason":"NOT_PLANNED","url":"javascript:x","author":null,"labels":{"nodes":[{"id":"L","name":"bug","color":"zz"}]},"comments":{"totalCount":3,"nodes":[{"body":"hi"}]}}"#).unwrap();
        let read = issue(&node).unwrap();
        assert_eq!((read.title.as_str(), read.state, read.reason.as_str(), read.url.as_str(), read.author.as_str()), ("Crash on start", "closed", "not_planned", "", "ghost"));
        assert_eq!((read.labels[0].color.as_str(), read.comments, read.notes.len()), ("888888", 3, 1));
        assert_eq!(read.json(true).num("earlier"), Some(2.));
        assert!(issue(&J::parse(r#"{"number":-1,"title":"x"}"#).unwrap()).is_none());
    }
}
