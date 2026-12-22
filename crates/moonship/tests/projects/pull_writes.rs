//! What the tab of a pull request and the form that opens one send to
//! GitHub (0.31): a label, a reaction, a Viewed tick, one's own comment
//! edited or deleted, a review with its verdict, a comment on a line now or
//! in the review, and a pull request opened into another branch with its
//! reviewers and labels. Each goes as the person chose it, and words that
//! ask for nothing GitHub knows are refused before anything is sent. A
//! stand-in for gh answers from files and writes down what it is asked to
//! change; no test reaches GitHub.
use super::*;

const HEAD_OF: &str = "topic";

struct Pull {
    host: Host,
    id: String,
    head: String,
}

impl Pull {
    fn new() -> Self {
        let host = Host::new();
        let folder = host.repo();
        git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
        let base = std::fs::read_to_string(folder.join(".git/refs/heads/main")).unwrap().trim().to_owned();
        git(&folder, &["switch", "-q", "-c", HEAD_OF]);
        git(&folder, &["commit", "-q", "--allow-empty", "-m", "Draw less"]);
        let head = std::fs::read_to_string(folder.join(".git/refs/heads/topic")).unwrap().trim().to_owned();
        git(&folder, &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
        git(&folder, &["update-ref", "refs/remotes/origin/main", &base]);
        let id = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").to_owned();
        host.install("bin/gh", include_str!("pull-writes-gh"));
        let row = format!(
            r#"{{"number":128,"url":"https://github.com/team/Orbit/pull/128","title":"Draw less","isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main","state":"OPEN","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"SUCCESS"}}}}}}]}}}}"#
        );
        let reply = format!(
            r#"{{"data":{{"repository":{{"id":"R_1","nameWithOwner":"team/Orbit","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},"base":{{"name":"main","target":{{"oid":"{base}"}}}},"head":{{"name":"topic","target":{{"oid":"{head}"}}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[{row}],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#
        );
        let page = format!(
            r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","viewerPermission":"WRITE","mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":false,"autoMergeAllowed":false,"viewerDefaultMergeMethod":"SQUASH","assignableUsers":{{"nodes":[]}},
            "pullRequest":{{"id":"PR_1","number":128,"title":"Draw less","url":"https://github.com/team/Orbit/pull/128","state":"OPEN","isDraft":false,"updatedAt":"2026-12-19T10:00:00Z","body":"","author":{{"login":"sam"}},
            "headRefName":"topic","headRefOid":"{head}","baseRefName":"main","mergeable":"MERGEABLE","mergeStateStatus":"CLEAN","reviewDecision":"REVIEW_REQUIRED","additions":1,"deletions":1,"changedFiles":1,"autoMergeRequest":null,
            "reviewRequests":{{"nodes":[]}},"latestReviews":{{"nodes":[]}},
            "commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"SUCCESS","contexts":{{"nodes":[]}}}}}}}}]}},
            "reviewThreads":{{"nodes":[]}},"comments":{{"nodes":[]}},"reviews":{{"nodes":[]}}}}}}}}}}"#
        );
        std::fs::write(host.0.join("reply"), reply).unwrap();
        std::fs::write(host.0.join("page"), page).unwrap();
        std::fs::write(host.0.join("pending"), r#"{"data":{"node":{"reviews":{"nodes":[]}}}}"#).unwrap();
        Self { host, id, head }
    }

    fn act(&self, words: &[&str]) -> String {
        let mut args = vec!["projects", "pull-do", self.id.as_str(), "128"];
        args.extend(words);
        self.host.ok(&args)
    }

    fn refused(&self, words: &[&str]) {
        let mut args = vec!["projects", "pull-do", self.id.as_str(), "128"];
        args.extend(words);
        self.host.fails(&args);
    }

    /// What was sent since last asked, and forgotten.
    fn sent(&self) -> String {
        let path = self.host.0.join("writes");
        let sent = std::fs::read_to_string(&path).unwrap_or_default();
        let _ = std::fs::remove_file(path);
        sent
    }
}

#[test]
fn the_tab_sends_github_the_label_reaction_tick_comment_and_review_that_were_chosen() {
    let t = Pull::new();
    // Words GitHub knows nothing of go nowhere.
    for bad in [&["label", "L_bug", "yes"][..], &["react", "IC_7", "HEART2", "on"], &["viewed", "", "on"], &["review", "request-changes", " "], &["review", "merge", "Fine"], &["line", "draw.rs", "0", "right", "now", "Why?"], &["line", "draw.rs", "1", "up", "now", "Why?"], &["edit-comment", "IC_7", ""]] {
        t.refused(bad);
    }
    assert_eq!(t.sent(), "");
    // A label on and off, by its id, on this pull request.
    t.act(&["label", "L_bug", "on"]);
    let sent = t.sent();
    assert!(sent.contains("addLabelsToLabelable") && sent.contains(r#""labelableId":"PR_1""#) && sent.contains(r#""labelIds":["L_bug"]"#), "{sent}");
    t.act(&["label", "L_bug", "off"]);
    assert!(t.sent().contains("removeLabelsFromLabelable"));
    // A reaction on what it was given for.
    t.act(&["react", "IC_7", "THUMBS_UP", "on"]);
    let sent = t.sent();
    assert!(sent.contains("addReaction") && sent.contains(r#""subjectId":"IC_7""#) && sent.contains(r#""content":"THUMBS_UP""#), "{sent}");
    t.act(&["react", "IC_7", "THUMBS_UP", "off"]);
    assert!(t.sent().contains("removeReaction"));
    // Viewed, by the file's path.
    t.act(&["viewed", "src/draw.rs", "on"]);
    let sent = t.sent();
    assert!(sent.contains("markFileAsViewed") && sent.contains(r#""path":"src/draw.rs""#) && sent.contains(r#""pullRequestId":"PR_1""#), "{sent}");
    t.act(&["viewed", "src/draw.rs", "off"]);
    assert!(t.sent().contains("unmarkFileAsViewed"));
    // One's own comment, by the kind its id names.
    t.act(&["edit-comment", "IC_7", "Two rows."]);
    let sent = t.sent();
    assert!(sent.contains("updateIssueComment") && sent.contains("Two rows."), "{sent}");
    t.act(&["edit-comment", "PRRC_3", "One row."]);
    assert!(t.sent().contains("updatePullRequestReviewComment"));
    t.act(&["delete-comment", "PRRC_3"]);
    assert!(t.sent().contains("deletePullRequestReviewComment"));
    t.act(&["delete-comment", "IC_7"]);
    assert!(t.sent().contains("deleteIssueComment"));
    // A review with no pending one is a review of its own; with one, that
    // one is submitted with its line comments.
    t.act(&["review", "approve", "Good."]);
    let sent = t.sent();
    assert!(sent.contains("addPullRequestReview") && sent.contains(r#""event":"APPROVE""#) && sent.contains("Good."), "{sent}");
    std::fs::write(t.host.0.join("pending"), r#"{"data":{"node":{"reviews":{"nodes":[{"id":"PRR_pending"}]}}}}"#).unwrap();
    t.act(&["review", "request-changes", "Draw one row."]);
    let sent = t.sent();
    assert!(sent.contains("submitPullRequestReview") && sent.contains(r#""pullRequestReviewId":"PRR_pending""#) && sent.contains(r#""event":"REQUEST_CHANGES""#), "{sent}");
    // A comment on a line now goes alone, on the head that was read.
    t.act(&["line", "src/draw.rs", "12", "right", "now", "Why two?"]);
    let sent = t.sent();
    assert!(sent.starts_with("REST POST repos/team/Orbit/pulls/128/comments ") && sent.contains(&format!(r#""commit_id":"{}""#, t.head)) && sent.contains(r#""line":12"#) && sent.contains(r#""side":"RIGHT""#), "{sent}");
    // Named with the commit it was read in, it goes; read in another, the
    // line may stand elsewhere now, and nothing is sent.
    t.act(&["line", "src/draw.rs", "12", "right", "now", "Why two?", &t.head]);
    assert!(t.sent().contains("Why two?"));
    for how in ["now", "add"] {
        t.refused(&["line", "src/draw.rs", "12", "right", how, "Why two?", "0123456789abcdef0123456789abcdef01234567"]);
        assert_eq!(t.sent(), "", "{how}");
    }
    // Added to the review: into the pending one, or one made for it.
    t.act(&["line", "src/draw.rs", "3", "left", "add", "Kept?"]);
    let sent = t.sent();
    assert!(sent.contains("addPullRequestReviewThread") && sent.contains(r#""pullRequestReviewId":"PRR_pending""#) && sent.contains(r#""side":"LEFT""#) && !sent.contains("REST"), "{sent}");
    std::fs::write(t.host.0.join("pending"), r#"{"data":{"node":{"reviews":{"nodes":[]}}}}"#).unwrap();
    t.act(&["line", "src/draw.rs", "3", "right", "add", "Kept?", &t.head]);
    let sent = t.sent();
    let made = sent.find("addPullRequestReview(").unwrap();
    let thread = sent.find("addPullRequestReviewThread").unwrap();
    assert!(made < thread && sent.contains(r#""pullRequestReviewId":"PRR_new""#), "{sent}");
    // The one made is of the commit the line was read in.
    assert!(sent.contains(&format!(r#""commitOID":"{}""#, t.head)), "{sent}");
}

#[test]
fn the_form_opens_into_the_chosen_branch_and_asks_its_reviewers_and_labels() {
    let t = Pull::new();
    // The branch has no pull request yet.
    let reply = std::fs::read_to_string(t.host.0.join("reply")).unwrap();
    let empty = reply.split(r#""pullRequests":{"nodes":["#).next().unwrap().to_owned() + r#""pullRequests":{"nodes":[],"pageInfo":{"hasNextPage":false}}}}}"#;
    std::fs::write(t.host.0.join("reply"), &empty).unwrap();
    let preview = t.host.ok(&["projects", "pr", &t.id]);
    assert!(preview.contains(r#""commits":[{"short":""#) && preview.contains(r#""title":"Draw less"}]"#), "{preview}");
    let key = field(&preview, "key").to_owned();
    // Logins and labels are asked for as GitHub names them, or not at all.
    for bad in [&["--reviewer", "two words"][..], &["--label", ""], &["--base", "-x"], &["--base", "a..b"], &["--assignee", "sam"]] {
        let mut args = vec!["projects", "pr", t.id.as_str(), key.as_str(), "ready", "Draw less", "Body"];
        args.extend(bad);
        t.host.fails(&args);
    }
    assert!(!t.host.0.join("writes").exists());
    let opened = format!(
        r#"{{"number":129,"url":"https://github.com/team/Orbit/pull/129","title":"Draw less","isCrossRepository":false,"headRefName":"topic","headRefOid":"{}","baseRefName":"ms/settings","state":"OPEN","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{}","statusCheckRollup":null}}}}]}}}}"#,
        t.head, t.head
    );
    std::fs::write(t.host.0.join("after"), &empty).unwrap();
    std::fs::write(t.host.0.join("created"), format!(r#"{{"data":{{"createPullRequest":{{"pullRequest":{opened}}}}}}}"#)).unwrap();
    let done = t.host.ok(&["projects", "pr", &t.id, &key, "ready", "Draw less", "Body", "--base", "ms/settings", "--reviewer", "sam", "--reviewer", "kai", "--label", "good first issue"]);
    assert!(done.contains(r#""created":true"#) && !done.contains("refused"), "{done}");
    let sent = t.sent();
    let lines: Vec<&str> = sent.lines().collect();
    assert_eq!(lines.len(), 3, "{sent}");
    assert!(lines[0].contains(r#""baseRefName":"ms/settings""#), "{sent}");
    assert_eq!(lines[1], r#"REST POST repos/team/Orbit/pulls/129/requested_reviewers {"reviewers":["sam","kai"]}"#);
    assert_eq!(lines[2], r#"REST POST repos/team/Orbit/issues/129/labels {"labels":["good first issue"]}"#);
}

#[test]
fn the_forms_choices_are_read_from_github_and_never_written() {
    let t = Pull::new();
    std::fs::write(
        t.host.0.join("choices"),
        r#"{"data":{"viewer":{"login":"alex"},"repository":{"assignableUsers":{"nodes":[{"login":"alex"},{"login":"sam"},{"login":null}]},"labels":{"nodes":[{"name":"bug","color":"d73a4a"},{"color":"ffffff"}]},"issues":{"nodes":[{"number":41,"title":"Tiles flicker"},{"number":"x"}]}}}}"#,
    )
    .unwrap();
    let told = t.host.ok(&["projects", "pr-choices", &t.id]);
    assert_eq!(told, r#"{"version":1,"reviewers":["sam"],"labels":[{"name":"bug","color":"d73a4a"}],"issues":[{"number":41,"title":"Tiles flicker"}]}"#);
    assert!(!t.host.0.join("writes").exists());
}

/// Runs `script` in a Terminal of `host`, gone to the background with
/// MOONSHIP_TERMINAL taken away, as the who tests do: what it wrote.
fn in_a_terminal(host: &Host, script: &str) -> String {
    let (path, out) = (host.0.join("asks.sh"), host.0.join("asked"));
    std::fs::write(&path, format!("{script}\necho end\n")).unwrap();
    let line = format!("( env -u MOONSHIP_TERMINAL sh '{}' > '{}' 2>&1 & ); exec cat", path.display(), out.display());
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    std::fs::read_to_string(&out).unwrap()
}

/// What speaks for the person on a pull request, or cannot be taken back,
/// is refused to a program in a Terminal; its comment goes, marked as its
/// own where GitHub shows it; the person does all of it (0.31).
#[test]
fn a_program_in_a_terminal_cannot_approve_merge_or_delete_and_its_comment_says_it_is_one() {
    let t = Pull::new();
    let ms = format!(
        "HOME='{home}' TMPDIR='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}' projects pull-do {id} 128",
        home = t.host.0.display(),
        bin = env!("CARGO_BIN_EXE_moonship"),
        id = t.id,
    );
    let refused: [(&str, String); 5] = [
        ("approve", "review approve 'LGTM'".into()),
        ("changes", "review request-changes 'No.'".into()),
        ("delete", "delete-comment IC_7".into()),
        ("merge", format!("merge squash {}", t.head)),
        ("added", "line src/draw.rs 3 right add 'Kept?'".into()),
    ];
    let mut script: Vec<String> = refused.iter().map(|(name, act)| format!("echo '== {name}'; {ms} {act} 2>&1; echo \"exit $?\"")).collect();
    script.push(format!("echo '== comment'; {ms} comment 'Seen it.' > /dev/null 2>&1; echo \"exit $?\""));
    let said = in_a_terminal(&t.host, &script.join("\n"));
    let answer = |asked: &str| said.split(&format!("== {asked}\n")).nth(1).and_then(|rest| rest.split("\n== ").next()).unwrap_or_default().trim_end().trim_end_matches("end").trim_end().to_owned();
    for (name, _) in &refused {
        let told = answer(name);
        assert!(told.contains("Moonship cannot tell a person from a program inside a Terminal") && told.ends_with("exit 1"), "{name}: {said}");
    }
    assert!(answer("comment").ends_with("exit 0"), "{said}");
    let sent = t.sent();
    assert_eq!(sent.lines().count(), 1, "{sent}");
    assert!(sent.contains("addComment") && sent.contains("Seen it.") && sent.contains("The person did not type it."), "{sent}");
    // The person, outside every Terminal: each goes, a comment unmarked.
    t.act(&["review", "approve", "LGTM"]);
    t.act(&["review", "request-changes", "No."]);
    t.act(&["delete-comment", "IC_7"]);
    t.act(&["merge", "squash", &t.head]);
    t.act(&["comment", "Seen it."]);
    let sent = t.sent();
    for part in ["addPullRequestReview", "REQUEST_CHANGES", "deleteIssueComment", "mergePullRequest", "addComment"] {
        assert!(sent.contains(part), "{part}: {sent}");
    }
    assert!(!sent.contains("did not type it"), "{sent}");
}
