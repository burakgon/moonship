//! The page of a pull request, over the window: what it sends to GitHub
//! is what the person chose, for the thread, the head and the run they
//! saw. A stand-in for gh answers from files and writes down what it was
//! asked to do; no test reaches GitHub.
use super::*;
use std::path::Path;

const COMMAND_RETURN: &str = "key down 24 100000 0d 0d 0d";

const GH: &str = r#"#!/bin/sh
case "$1 $2" in
    "auth status") exit 0 ;;
    "api --hostname")
        if [ "$4" = "--method" ]; then
            printf 'REST %s %s\n' "$5" "$6" >> "$HOME/writes"
            echo '{}'; exit 0
        fi
        case "$4" in
            */logs) printf '2026-12-19T10:00:00.0000000Z test draw::rows ... FAILED\n' ;;
            */annotations*) echo '[]' ;;
            */actions/jobs/*) echo '{"steps":[{"name":"Run tests","conclusion":"failure"}]}' ;;
            *) echo '{}' ;;
        esac
        exit 0 ;;
esac
input=$(cat)
case "$input" in
    *mutation*) printf '%s\n' "$input" >> "$HOME/writes"; echo '{"data":{}}' ;;
    *viewerDefaultMergeMethod*) [ ! -f "$HOME/slow" ] || sleep 1; cat "$HOME/page" ;;
    *) cat "$HOME/reply" ;;
esac
"#;

fn git(folder: &Path, home: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git").current_dir(folder).env_clear().env("HOME", home).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1").args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A branch at GitHub with an open pull request: a check of it failed, a
/// reviewer asked something on a line.
fn at_github(host: &Client) {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
    git(&folder, &host.0, &["init", "-q"]);
    std::fs::write(folder.join("draw.rs"), "one\n").unwrap();
    git(&folder, &host.0, &["add", "."]);
    git(&folder, &host.0, &["commit", "-qm", "Start"]);
    let base = git(&folder, &host.0, &["rev-parse", "HEAD"]);
    git(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("draw.rs"), "two\n").unwrap();
    git(&folder, &host.0, &["commit", "-qam", "Draw less"]);
    git(&folder, &host.0, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git(&folder, &host.0, &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    git(&folder, &host.0, &["update-ref", "refs/remotes/origin/main", &base]);
    let head = git(&folder, &host.0, &["rev-parse", "HEAD"]);
    let row = format!(
        r#"{{"number":128,"url":"https://github.com/team/Orbit/pull/128","title":"Draw less","isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main","state":"OPEN","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"FAILURE"}}}}}}]}}}}"#
    );
    let reply = format!(
        r#"{{"data":{{"repository":{{"id":"R_1","nameWithOwner":"team/Orbit","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},"base":{{"name":"main","target":{{"oid":"{base}"}}}},"head":{{"name":"topic","target":{{"oid":"{head}"}}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[{row}],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#
    );
    let page = format!(
        r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","viewerPermission":"WRITE","mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":false,"autoMergeAllowed":false,"viewerDefaultMergeMethod":"SQUASH","assignableUsers":{{"nodes":[]}},
        "pullRequest":{{"id":"PR_1","number":128,"title":"Draw less","url":"https://github.com/team/Orbit/pull/128","state":"OPEN","isDraft":false,"updatedAt":"2026-12-19T10:00:00Z","body":"","author":{{"login":"alex"}},
        "headRefName":"topic","headRefOid":"{head}","baseRefName":"main","mergeable":"MERGEABLE","mergeStateStatus":"UNSTABLE","reviewDecision":"REVIEW_REQUIRED","additions":1,"deletions":1,"changedFiles":1,"autoMergeRequest":null,
        "reviewRequests":{{"nodes":[]}},"latestReviews":{{"nodes":[]}},
        "commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"FAILURE","contexts":{{"nodes":[
          {{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T09:00:00Z","completedAt":"2026-12-19T09:01:00Z","detailsUrl":"https://github.com/team/Orbit/actions/runs/31/job/4711","isRequired":true,"checkSuite":{{"workflowRun":{{"databaseId":31,"workflow":{{"name":"CI"}}}}}}}}]}}}}}}}}]}},
        "reviewThreads":{{"nodes":[{{"id":"PRRT_1","isResolved":false,"isOutdated":false,"path":"draw.rs","line":1,"originalLine":1,"comments":{{"nodes":[{{"id":"C_1","author":{{"login":"sam"}},"body":"Why two?","createdAt":"2026-12-19T09:30:00Z","url":"https://github.com/team/Orbit/pull/128#discussion_r1"}}]}}}}]}},
        "comments":{{"nodes":[]}},"reviews":{{"nodes":[]}}}}}}}}}}"#
    );
    std::fs::write(host.0.join("reply"), reply).unwrap();
    std::fs::write(host.0.join("page"), page).unwrap();
}

fn writes(host: &Client) -> String {
    std::fs::read_to_string(host.0.join("writes")).unwrap_or_default()
}

#[test]
fn the_page_sends_github_the_thread_the_head_and_the_run_that_were_seen() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    let folder = host.0.join("Orbit");
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, " View #128\n");
    // The number leads to its page, where the failed check shows its step.
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    assert!(app.scene().contains(" failing CI_/_test required "), "{}", app.scene());
    app.click("pr check-0");
    see(&mut app, "Failed at “Run tests”");
    see(&mut app, "test draw::rows ... FAILED");
    // Its failed run is run again by its number.
    app.click("pr rerun-failed");
    until(|| writes(&host).contains("REST POST repos/team/Orbit/actions/runs/31/rerun-failed-jobs"));
    // From here GitHub answers each read of the page a second late.
    std::fs::write(host.0.join("slow"), "").unwrap();
    // A reply typed while the page is read anew stays, with the keys.
    app.click("pr tab-conversation");
    see(&mut app, "\npr reply-0 ");
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    std::fs::write(host.0.join("page"), page.replace(r#""title":"Draw less""#, r#""title":"Draw less often""#)).unwrap();
    app.click("pr refresh");
    app.click("pr reply-0");
    app.ask("paste Two rows, one each.");
    see(&mut app, "#128 Draw less often\n");
    see(&mut app, " focus text Two rows, one each.\n");
    // A reply goes to its thread, with what was typed, on ⌘↩.
    app.ask(COMMAND_RETURN);
    until(|| writes(&host).contains("addPullRequestReviewThreadReply"));
    let sent = writes(&host);
    assert!(sent.contains(r#""pullRequestReviewThreadId":"PRRT_1""#) && sent.contains("Two rows, one each."), "{sent}");
    // A merge asks for a second press, also while the reply is on its way,
    // and the reply's answer leaves it open.
    assert!(!sent.contains("mergePullRequest"));
    // A failed check holds it: the strip offers to fix it, and a merge
    // past it is the arrow's, asked once more in words that name it.
    assert!(app.scene().contains(" to fix the checks"), "{}", app.scene());
    app.click("pr methods");
    see(&mut app, "Merge Anyway…");
    app.ask("context-choose Merge Anyway…");
    see(&mut app, " Squash and Merge Anyway\n");
    assert!(app.scene().contains("1 required check failed. Merge anyway?"), "{}", app.scene());
    let sent_and_shown = |scene: &str| scene.lines().any(|line| line.starts_with("pr reply-0 ") && line.ends_with(" text "));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(6);
    while !sent_and_shown(&app.scene()) {
        assert!(std::time::Instant::now() < end, "the reply's answer never came: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(app.scene().contains(" Squash and Merge Anyway\n"), "{}", app.scene());
    assert!(!writes(&host).contains("mergePullRequest"));
    // New commits come while it waits: it stays open and says so, and its
    // press asks for a fresh one rather than merging what was not seen.
    let seen = git(&folder, &host.0, &["rev-parse", "HEAD"]);
    git(&folder, &host.0, &["commit", "-q", "--allow-empty", "-m", "Later"]);
    let head = git(&folder, &host.0, &["rev-parse", "HEAD"]);
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    std::fs::write(host.0.join("page"), page.replace(&seen, &head)).unwrap();
    app.click("pr refresh");
    see(&mut app, "New commits came to topic since you pressed");
    assert!(app.scene().contains(" Squash and Merge Anyway\n"), "{}", app.scene());
    app.click("pr merge");
    see(&mut app, " Squash and Merge Anyway\n");
    assert!(!writes(&host).contains("mergePullRequest"));
    // The fresh press merges, with the head it saw.
    app.click("pr merge");
    until(|| writes(&host).contains("mergePullRequest"));
    let sent = writes(&host);
    assert!(sent.contains(&format!(r#""expectedHeadOid":"{head}""#)) && sent.contains(r#""mergeMethod":"SQUASH""#), "{sent}");
}

/// Which tab of the strip is in front: its line's first words.
fn front(scene: &str) -> String {
    scene.lines().filter(|line| line.starts_with("tab ") || line.starts_with("pull-tab ")).find(|line| line.contains(" front ")).map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

/// The pull request's tab gives the front to a press on another tab, to
/// the next and previous tab keys, and to a menu command; pressed again it
/// comes back as it was, with a reply written and not sent (0.31).
#[test]
fn the_pull_requests_tab_gives_the_front_away_and_comes_back_as_it_was() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    let folder = host.0.join("Orbit");
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, " View #128\n");
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    app.click("pr tab-conversation");
    see(&mut app, "\npr reply-0 ");
    app.click("pr reply-0");
    app.ask("paste Half a thought");
    see(&mut app, " focus text Half a thought\n");
    let pull = front(&app.scene());
    assert!(pull.starts_with("pull-tab "), "{}", app.scene());
    let back = |app: &mut App, how: &str| {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while front(&app.scene()) == pull {
            assert!(std::time::Instant::now() < end, "{how}: the pull request's tab kept the front: {}", app.scene());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(app.scene().lines().any(|line| line.starts_with(&format!("{pull} "))), "{how}: its tab left the strip: {}", app.scene());
        app.click(&pull);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(6);
        while front(&app.scene()) != pull || !app.scene().contains(" text Half a thought\n") {
            assert!(std::time::Instant::now() < end, "{how}: it did not come back as it was: {}", app.scene());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    // A press on the Terminal's tab.
    app.click("tab 1");
    back(&mut app, "a press on the Terminal's tab");
    // The next tab and the one before. (⌘1 goes to the Sidebar's first
    // row, which brings back what was in front there.)
    for (how, number) in [("the next tab", 3), ("the tab before", 4)] {
        app.ask(&format!("command {number}"));
        back(&mut app, how);
    }
    // Find and the sidebar's key leave the page in front, as it was; a new
    // Terminal puts it behind its tab with its words kept.
    for number in [8, 26, 26] {
        app.ask(&format!("command {number}"));
        let scene = app.scene();
        assert!(front(&scene) == pull && scene.contains(" text Half a thought\n"), "{number}: {scene}");
    }
    app.ask("command 2");
    back(&mut app, "a new Terminal");
}
