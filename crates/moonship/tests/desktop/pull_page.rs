//! The page of a pull request, over the window: what it sends to GitHub
//! is what the person chose, for the thread, the head and the run they
//! saw. The page of them all stands on one head with one row of tools
//! under it, and Esc clears its search before it closes it. A stand-in for
//! gh answers from files and writes down what it was asked to do; no test
//! reaches GitHub.
use super::*;
use std::path::Path;

const COMMAND_RETURN: &str = "key down 24 100000 0d 0d 0d";

pub(super) const GH: &str = r#"#!/bin/sh
case "$1 $2" in
    "auth status") exit 0 ;;
    "api --hostname")
        if [ "$4" = "--method" ]; then
            [ ! -f "$HOME/refuse" ] || exit 1
            printf 'REST %s %s\n' "$5" "$6" >> "$HOME/writes"
            [ "$7" != "--input" ] || cat >> "$HOME/writes"
            echo '{}'; exit 0
        fi
        case "$4" in
            -H) cat "$HOME/diff" ;;
            */logs) [ ! -f "$HOME/ran" ] || { cat "$HOME/ran"; exit 0; }; printf '2026-12-19T10:00:00.0000000Z test draw::rows ... FAILED\n' ;;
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
pub(super) fn at_github(host: &Client) {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
    git(&folder, &host.0, &["init", "-q"]);
    std::fs::write(folder.join("draw.rs"), "one\n").unwrap();
    git(&folder, &host.0, &["add", "."]);
    git(&folder, &host.0, &["commit", "-qm", "Start"]);
    git(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("draw.rs"), "two\n").unwrap();
    git(&folder, &host.0, &["commit", "-qam", "Draw less"]);
    git(&folder, &host.0, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git(&folder, &host.0, &["update-ref", "refs/remotes/origin/topic", "topic"]);
    git(&folder, &host.0, &["update-ref", "refs/remotes/origin/main", "main"]);
    let [reply, page] = answers(&host.0, &folder, "team/Orbit", 128, "Draw less");
    std::fs::write(host.0.join("reply"), reply).unwrap();
    std::fs::write(host.0.join("page"), page).unwrap();
}

/// What GitHub says of `repository`, whose checkout is `folder`, with one
/// open pull request from its branch `topic`, of which a check failed and a
/// line was asked about: to who looks for one, and to its page.
pub(super) fn answers(home: &Path, folder: &Path, repository: &str, number: u64, title: &str) -> [String; 2] {
    let [base, head] = ["main", "topic"].map(|branch| git(folder, home, &["rev-parse", branch]));
    let row = format!(
        r#"{{"number":{number},"url":"https://github.com/{repository}/pull/{number}","title":"{title}","isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main","state":"OPEN","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"FAILURE"}}}}}}]}}}}"#
    );
    let reply = format!(
        r#"{{"data":{{"repository":{{"id":"R_1","nameWithOwner":"{repository}","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},"base":{{"name":"main","target":{{"oid":"{base}"}}}},"head":{{"name":"topic","target":{{"oid":"{head}"}}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[{row}],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#
    );
    let page = format!(
        r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"{repository}","viewerPermission":"WRITE","mergeCommitAllowed":true,"squashMergeAllowed":true,"rebaseMergeAllowed":false,"autoMergeAllowed":false,"viewerDefaultMergeMethod":"SQUASH","assignableUsers":{{"nodes":[]}},
        "pullRequest":{{"id":"PR_1","number":{number},"title":"{title}","url":"https://github.com/{repository}/pull/{number}","state":"OPEN","isDraft":false,"updatedAt":"2026-12-19T10:00:00Z","body":"","author":{{"login":"alex"}},
        "headRefName":"topic","headRefOid":"{head}","baseRefName":"main","mergeable":"MERGEABLE","mergeStateStatus":"UNSTABLE","reviewDecision":"REVIEW_REQUIRED","additions":1,"deletions":1,"changedFiles":1,"autoMergeRequest":null,
        "reviewRequests":{{"nodes":[]}},"latestReviews":{{"nodes":[]}},
        "commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"FAILURE","contexts":{{"nodes":[
          {{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T09:00:00Z","completedAt":"2026-12-19T09:01:00Z","detailsUrl":"https://github.com/{repository}/actions/runs/31/job/4711","isRequired":true,"checkSuite":{{"workflowRun":{{"databaseId":31,"workflow":{{"name":"CI"}}}}}}}}]}}}}}}}}]}},
        "reviewThreads":{{"nodes":[{{"id":"PRRT_1","isResolved":false,"isOutdated":false,"path":"draw.rs","line":1,"originalLine":1,"comments":{{"nodes":[{{"id":"C_1","author":{{"login":"sam"}},"body":"Why two?","createdAt":"2026-12-19T09:30:00Z","url":"https://github.com/{repository}/pull/{number}#discussion_r1"}}]}}}}]}},
        "comments":{{"nodes":[]}},"reviews":{{"nodes":[]}}}}}}}}}}"#
    );
    [reply, page]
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
    // Refresh is in the head's "…".
    app.click("pr more");
    app.ask("context-choose Refresh");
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
    // A failed check holds it: the head's main action asks an agent to fix
    // it, and a merge past it is the arrow's, asked once more in words that
    // name it.
    assert!(app.scene().contains(" to Fix the Checks"), "{}", app.scene());
    app.click("pr methods");
    see(&mut app, "Merge Anyway…");
    app.ask("context-choose Merge Anyway…");
    see(&mut app, " Squash and Merge Anyway\n");
    assert!(app.scene().contains("1 required check failed. Merge anyway?"), "{}", app.scene());
    let sent_and_shown = |scene: &str| scene.lines().any(|line| line.starts_with("pr reply-0 ") && line.ends_with(" text "));
    let end = patience();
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
    app.click("pr more");
    app.ask("context-choose Refresh");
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

/// A second press just as Merge's question comes under the pointer answers
/// nothing: it was meant for what stood there. One of a moment later merges.
#[test]
fn a_double_click_on_merge_asks_and_does_not_answer() {
    let host = Client::new();
    let mut app = talked_about(&host, &[]);
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    std::fs::write(host.0.join("page"), page.replace(r#""conclusion":"FAILURE""#, r#""conclusion":"SUCCESS""#).replace(r#""state":"FAILURE""#, r#""state":"SUCCESS""#)).unwrap();
    app.click("pr more");
    app.ask("context-choose Refresh");
    until(|| app.scene().lines().any(|line| line.starts_with("pr merge ") && line.ends_with(" Squash and Merge")));
    let [x, y, width, height] = rect_of(&app.scene(), "pr merge ");
    let press = format!("click {} {} 0", x + width / 2, y + height / 2);
    let began = std::time::Instant::now();
    app.ask(&press);
    // The question is on the screen once the next frame is drawn.
    app.ask(&format!("frame {}", host.0.join("asked.png").display()));
    app.ask(&press);
    let quick = began.elapsed() < std::time::Duration::from_millis(330);
    let scene = app.scene();
    // On a computer too busy for a hand's double click the second press may
    // come late enough to be an answer, or not.
    let asks = scene.contains("\npr cancel ");
    assert!(asks || !quick, "{scene}");
    if asks {
        let [x2, y2, width2, height2] = rect_of(&scene, "pr merge ");
        assert!((x2..x2 + width2).contains(&(x + width / 2)) && (y2..y2 + height2).contains(&(y + height / 2)), "the answer is elsewhere: {scene}");
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!writes(&host).contains("mergePullRequest"));
        app.click("pr merge");
    }
    until(|| writes(&host).contains("mergePullRequest"));
}

/// A failed check's log left open: while the check runs again there is none
/// under it, and once it failed again its new log is read and stands there.
#[test]
fn a_log_left_open_is_the_new_one_once_its_check_ran_again() {
    let host = Client::new();
    let mut app = talked_about(&host, &[]);
    app.click("pr tab-checks");
    app.click("pr check-0");
    see(&mut app, "test draw::rows ... FAILED");
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    let refresh = |app: &mut App, page: String| {
        std::fs::write(host.0.join("page"), page).unwrap();
        app.click("pr more");
        app.ask("context-choose Refresh");
    };
    let again = page.replace("4711", "4712");
    assert_ne!(again, page);
    refresh(&mut app, again.replace(r#""status":"COMPLETED","conclusion":"FAILURE""#, r#""status":"IN_PROGRESS","conclusion":null"#));
    until(|| app.scene().lines().any(|line| line.starts_with("pr check-0 ") && line.contains(" running ")));
    assert!(!app.scene().contains("\npr log-0 "), "{}", app.scene());
    std::fs::write(host.0.join("ran"), "test draw::columns ... FAILED\n").unwrap();
    refresh(&mut app, again);
    see(&mut app, "test draw::columns ... FAILED");
    // Passed, it has none, and a press on it is for GitHub.
    refresh(&mut app, page.replace(r#""conclusion":"FAILURE""#, r#""conclusion":"SUCCESS""#));
    until(|| app.scene().lines().any(|line| line.starts_with("pr check-0 ") && line.contains(" passing ")));
    assert!(!app.scene().contains("\npr log-0 "), "{}", app.scene());
}

/// A long log read to its end goes as its check runs again: the checks are
/// in sight then, and a turn of the wheel goes on from there.
#[test]
fn a_long_log_that_goes_leaves_the_checks_in_sight() {
    let host = Client::new();
    std::fs::write(host.0.join("ran"), (0..300).map(|n| format!("line {n}\n")).collect::<String>()).unwrap();
    let mut app = talked_about(&host, &[]);
    app.click("pr tab-checks");
    app.click("pr check-0");
    see(&mut app, " | line 299");
    let [x, y, wide, high] = rect_of(&app.scene(), "pr page ");
    let (x, y) = (x + wide / 2, y + high * 3 / 4);
    let head = |scene: &str| {
        let [_, y, _, high] = rect_of(scene, "pr tab-checks ");
        y + high
    };
    app.ask(&format!("wheel {x} {y} -500"));
    until(|| {
        let scene = app.scene();
        rect_of(&scene, "pr check-0 ")[1] < head(&scene)
    });
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    std::fs::write(host.0.join("page"), page.replace("4711", "4712").replace(r#""status":"COMPLETED","conclusion":"FAILURE""#, r#""status":"IN_PROGRESS","conclusion":null"#)).unwrap();
    app.click("pr more");
    app.ask("context-choose Refresh");
    until(|| app.scene().lines().any(|line| line.starts_with("pr check-0 ") && line.contains(" running ")));
    let scene = app.scene();
    assert!(!scene.contains("\npr log-0 ") && rect_of(&scene, "pr check-0 ")[1] >= head(&scene), "{scene}");
}

/// Which tab of the strip is in front: its line's first words.
pub(super) fn front(scene: &str) -> String {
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
        let end = patience();
        while front(&app.scene()) == pull {
            assert!(std::time::Instant::now() < end, "{how}: the pull request's tab kept the front: {}", app.scene());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(app.scene().lines().any(|line| line.starts_with(&format!("{pull} "))), "{how}: its tab left the strip: {}", app.scene());
        app.click(&pull);
        let end = patience();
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

/// Close Tab on a pull request's tab closes it, as it does a file's: it only
/// put the page behind its tab. What was written there is there again once
/// the pull request opens. A command of a file's alone says so.
#[test]
fn close_tab_closes_a_pull_requests_tab_and_keeps_what_was_written_there() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1280 800");
    app.ask("command 322");
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains(" Open a file first.")));
    assert_eq!(reply(&mut app).0, "Half a thought");
    app.ask("command 7");
    until(|| !app.scene().contains("\npull-tab "));
    until(|| app.scene().contains("\npane 1 "));
    assert!(host.ok(&["layout"]).contains("tab 1") && !app.scene().contains("close card "), "{}", app.scene());
    see(&mut app, "\nship pull ");
    app.click("ship pull");
    see(&mut app, "\npull-tab ");
    until(|| app.scene().contains("\npr reply-0 ") && reply(&mut app).0 == "Half a thought");
}

/// Over the page of new work it closes the pull request alone, and that page
/// is in front again with its words.
#[test]
fn close_tab_on_a_pull_request_over_new_work_leads_back_to_what_is_written() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1280 800");
    let pull = app.scene().lines().find(|line| line.starts_with("pull-tab ")).unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
    app.ask("command 81");
    see(&mut app, "new-workspace page ");
    app.ask("commit Fix the build");
    let on_page = |app: &mut App| app.scene().contains("new-workspace page ") && super::starting::words(app) == "Fix the build";
    until(|| on_page(&mut app));
    app.click(&pull);
    until(|| app.scene().contains("\npr reply-0 "));
    assert!(!app.scene().contains("new-workspace page "), "{}", app.scene());
    app.ask("command 7");
    until(|| !app.scene().contains("\npull-tab "));
    assert!(on_page(&mut app), "{}", app.scene());
    app.ask("command 7");
    until(|| !app.scene().contains("new-workspace page "));
    see(&mut app, "\npane 1 ");
}

/// Orbit with a file of its own, a Terminal and pull request #128 in front,
/// a reply begun there; the computer can talk.
pub(super) fn a_reply_begun(host: &Client, size: &str) -> App {
    install_in(host, "gh", GH);
    at_github(host);
    let folder = host.0.join("Orbit");
    std::fs::write(folder.join("README.md"), "# Orbit\n").unwrap();
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt")));
    app.ask("animate off");
    app.ask(&format!("resize {size}"));
    app.ask("focus in");
    begin_a_reply(&mut app);
    app
}

/// Opens the pull request of the workspace in front, and begins a reply.
#[track_caller]
fn begin_a_reply(app: &mut App) {
    see(app, "\nship pull ");
    app.click("ship pull");
    see(app, "\npr check-0 ");
    app.click("pr tab-conversation");
    see(app, "\npr reply-0 ");
    app.click("pr reply-0");
    app.ask("commit Half a thought");
    see(app, " focus text Half a thought\n");
}

/// What the page's reply says, and whether it has the keys.
pub(super) fn reply(app: &mut App) -> (String, bool) {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with("pr reply-0 ")).unwrap_or_else(|| panic!("{scene}"));
    (line.split_once(" text ").unwrap().1.to_owned(), line.contains(" focus "))
}

/// Beside a reply begun on a pull request's page, what is typed into a field
/// of the right panel is that field's: Find file and the message of a
/// commit. The page has the keys again once it is pressed, or chosen in the
/// strip.
#[test]
fn what_is_typed_in_the_right_panel_never_goes_into_the_reply_beside_it() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let begun = || "Half a thought".to_owned();
    for (tab, field, words) in [("files", "explorer find", "readme"), ("changes", "ship message", "Fix the retry")] {
        app.click(&format!("button {tab}"));
        see(&mut app, &format!("\n{field} "));
        app.click(field);
        app.ask(&format!("commit {words}"));
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{field} ")) && line.contains(words)));
        app.ask("paste  again");
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("{field} ")) && line.contains(&format!("{words} again"))));
        assert_eq!(reply(&mut app), (begun(), false), "{field}: {}", app.scene());
    }
    app.click("pr reply-0");
    app.ask("commit  and more");
    see(&mut app, " focus text Half a thought and more\n");
    assert!(app.scene().contains(" text Fix the retry again | "), "{}", app.scene());
}

/// The card's lower corners are round under a pull request's page and under
/// a file, as they are under a Terminal: each had its square ground there.
#[test]
fn the_cards_corners_stay_round_with_a_pull_request_and_a_file_in_it() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    for look in ["dark", "light"] {
        app.ask(&format!("appearance {look}"));
        let page = rect_of(&app.scene(), "pr page ");
        assert_eq!(corners_are_round(&mut app, &host, page), [true; 2], "a pull request's page, {look}");
    }
    let page = rect_of(&app.scene(), "pr page ");
    app.click("button files");
    see(&mut app, "\nexplorer-file README.md ");
    app.click("explorer-file README.md");
    see(&mut app, "\nfile-tab README.md ");
    assert_eq!(corners_are_round(&mut app, &host, page), [true; 2], "a file");
}

/// What the strip opens stands over a pull request's page and has the keys,
/// and the page has them again once it is put away.
#[test]
fn the_card_of_the_strips_plus_stands_over_a_pull_request_in_front() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let drawn = |app: &mut App| {
        let frame = host.0.join("card.png");
        app.ask(&format!("frame {}", frame.display()));
        ::desktop::png::read(&frame).unwrap()
    };
    let before = drawn(&mut app);
    app.click("button new-tab");
    see(&mut app, "\nagent-picker open ");
    let scene = app.scene();
    let start = if scene.contains("\nagent-picker open wide ") { "agent-picker open wide " } else { "agent-picker open " };
    let [x, y, width, height] = rect_of(&scene, start);
    let after = drawn(&mut app);
    let changed = (y..y + height).flat_map(|y| (x..x + width).map(move |x| (y as usize, x as usize))).filter(|(y, x)| {
        let at = (y * before.0 + x) * 4;
        before.2[at..at + 4] != after.2[at..at + 4]
    });
    assert!(changed.count() > (width * height / 2) as usize, "the card is under the page: {scene}");
    app.ask("commit claude");
    app.still();
    assert_eq!(reply(&mut app), ("Half a thought".to_owned(), false), "{}", app.scene());
    while app.scene().contains("\nagent-picker open ") {
        send_key(&mut app, 0x35, 0);
    }
    app.ask("commit  and more");
    see(&mut app, " focus text Half a thought and more\n");
}

/// In a narrow window the right panel lies over the page: a press there is
/// the panel's, and one beside it puts it away and does nothing else.
#[test]
fn a_press_on_the_panel_over_a_pull_request_is_the_panels() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    app.ask("resize 760 700");
    until(|| !app.scene().contains("\nexplorer-file ") && app.scene().contains("\nbutton panel "));
    app.click("button panel");
    see(&mut app, "\nbutton files ");
    app.click("button files");
    see(&mut app, "\nexplorer-file README.md ");
    let [x, y, width, height] = rect_of(&app.scene(), "explorer-file README.md ");
    let [left, top, wide, high] = rect_of(&app.scene(), "pr page ");
    assert!((left..left + wide).contains(&(x + width / 2)) && (top..top + high).contains(&(y + height / 2)), "{}", app.scene());
    app.click("explorer-file README.md");
    see(&mut app, "\nfile-tab README.md ");
}

/// In a narrow window the list lies over a pull request, a file and a diff
/// as it lies over a Terminal, and the button at its top puts it away.
#[test]
fn in_a_narrow_window_the_list_lies_over_a_pull_request_a_file_and_a_diff() {
    let host = Client::new();
    let mut app = talked_about(&host, &[]);
    std::fs::write(host.0.join("Orbit/draw.rs"), "three\n").unwrap();
    let narrow = |app: &mut App, front: &str| {
        app.ask("resize 460 560");
        until(|| !app.scene().contains("\nworkspace ") && app.scene().contains(front));
        let heading = list_heading(&host, app);
        app.ask("toggle-sidebar");
        assert!(!app.scene().contains("\nworkspace ") && app.scene().contains(front), "{}", app.scene());
        app.ask("resize 1280 800");
        heading
    };
    let pull = narrow(&mut app, "\npr page ");
    app.show_files("file draw.rs");
    app.click("explorer-file draw.rs");
    let file = narrow(&mut app, "\nfiles-lines ");
    app.click("button changes");
    app.click("ship-file 0");
    let diff = narrow(&mut app, "\nchange-line ");
    app.click("tab 1");
    let terminal = narrow(&mut app, "\npane 1 ");
    let behind: Vec<_> = [("a pull request", pull), ("a file", file), ("a diff", diff)].into_iter().filter(|(_, heading)| *heading != terminal).map(|(what, _)| what).collect();
    assert!(behind.is_empty(), "the list is behind {behind:?}");
    app.ask("resize 460 560");
    list_heading(&host, &mut app);
    app.click("button sidebar");
    assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
    // So it does over the pages of the window's middle, which stay: Escape
    // and a press beside it put it away, and one on a row leaves the page.
    for (page, front) in [("command 400", "\ntasks page "), ("command 121", "\npulls page ")] {
        app.ask(page);
        see(&mut app, front);
        app.ask("toggle-sidebar");
        assert!(heading_drawn(&host, &mut app) == terminal, "the list is behind {front}");
        assert!(app.scene().contains(front), "{}", app.scene());
        app.ask("key down 35 0 1b 1b 1b");
        assert!(!app.scene().contains("\nworkspace ") && app.scene().contains(front), "{}", app.scene());
        app.ask("toggle-sidebar");
        app.ask("click 900 700");
        assert!(!app.scene().contains("\nworkspace ") && app.scene().contains(front), "{}", app.scene());
        app.ask("toggle-sidebar");
        app.click("workspace local.Orbit");
        until(|| !app.scene().contains(front));
    }
}

/// A picture pasted while a pull request's page has the keys goes to no
/// Terminal: its path was typed into the one behind the page.
#[test]
fn a_picture_pasted_on_a_pull_requests_page_goes_to_no_terminal_behind_it() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let picture = host.0.join("shot.png");
    app.ask(&format!("frame {}", picture.display()));
    app.ask(&format!("paste-picture {}", picture.display()));
    // What is typed after it stands where the reply was left.
    app.ask("commit , said");
    see(&mut app, " focus text Half a thought, said\n");
    app.click("tab 1");
    until(|| !app.scene().contains("\npr page "));
    app.ask("commit here");
    until(|| host.ok(&["read", "1"]).contains("here"));
    assert!(!host.ok(&["read", "1"]).contains(".png"), "{}", host.ok(&["read", "1"]));
}

/// The keys that edit text do so in the page's fields and in the message of
/// a commit beside them, where a menu has them for what is in front of no
/// field.
#[test]
fn the_keys_of_text_edit_a_reply_and_the_message_beside_it() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    // To the start of what is written, choosing it.
    let to_start = |app: &mut App| if cfg!(target_os = "linux") { send_key(app, 0x73, 0x60000) } else { send_key(app, 0x7e, 0x120000) };
    to_start(&mut app);
    app.ask("commit A whole one");
    until(|| reply(&mut app) == ("A whole one".to_owned(), true));
    app.click("button changes");
    see(&mut app, "\nship message ");
    app.click("ship message");
    app.ask("commit thought");
    see(&mut app, " text thought | ");
    to_start(&mut app);
    app.ask("commit one");
    see(&mut app, " text one | ");
    assert_eq!(reply(&mut app).0, "A whole one", "{}", app.scene());
}

/// The keys of the window that a keyboard's own letters hide from the menus
/// are told by their place over a page and in a field too, as in a Terminal:
/// on a Turkish one ⇧⌘] is typed as Ü, and leads on to the next tab.
#[test]
fn keys_told_by_their_place_lead_on_from_a_page_and_from_a_field_as_from_a_terminal() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let next = |app: &mut App| app.ask("key down 1e 120000 c39c c3bc c39c");
    next(&mut app);
    until(|| !app.scene().contains("\npr page "));
    next(&mut app);
    see(&mut app, "\npr page ");
    app.click("button files");
    see(&mut app, "\nexplorer find ");
    app.click("explorer find");
    see(&mut app, "\nexplorer done ");
    next(&mut app);
    until(|| !app.scene().contains("\npr page "));
    app.ask("command 121");
    see(&mut app, "\npulls page ");
    next(&mut app);
    until(|| !app.scene().contains("\npulls page "));
    see(&mut app, "\npr page ");
    assert_eq!(reply(&mut app).0, "Half a thought", "{}", app.scene());
}

/// The edge of the right panel and the one between a Terminal and the page
/// beside it follow the pointer over the page as well.
#[test]
fn the_edges_beside_a_pull_requests_page_are_dragged_over_it() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let drag = |app: &mut App, from: i32, by: i32| {
        let to = from + by;
        app.at_once(&[format!("mouse down 0 {from} 900"), format!("mouse drag 0 {} 900", from + by / 2), format!("mouse drag 0 {to} 900"), format!("mouse up 0 {to} 900")]);
    };
    let edge = |app: &mut App| rect_of(&app.scene(), "panel right ")[0];
    let was = edge(&mut app);
    drag(&mut app, was, -90);
    until(|| edge(&mut app) == was - 90);
    // Beside the Terminal, wider and less wide.
    app.ask("command 19");
    see(&mut app, "\nfile-divider right ");
    for by in [120, -200] {
        let [x, _, width, _] = rect_of(&app.scene(), "file-divider right ");
        let page = rect_of(&app.scene(), "pr page ")[0];
        drag(&mut app, x + width / 2, by);
        until(|| (rect_of(&app.scene(), "pr page ")[0] - page - by).abs() < 3);
    }
    assert_eq!(reply(&mut app), ("Half a thought".to_owned(), true), "{}", app.scene());
}

/// The words of a reply are chosen by the pointer also where it leaves the
/// page before it is let go, and what is pressed next is pressed.
#[test]
fn what_is_chosen_in_a_reply_goes_on_beside_the_page_and_the_next_press_is_taken() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    assert_eq!(app.dragged_over("pr reply-0"), ["Half a thought", "Half a thought"]);
    let (x, y) = app.center_of("pr tab-files");
    app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
    until(|| !app.scene().contains("\npr reply-0 "));
}

/// A tab dragged off the strip while a pull request is in front joins the
/// Terminal behind its page, which goes behind its own tab at the press.
#[test]
fn a_tab_dragged_from_beside_a_pull_requests_joins_the_terminal_behind_the_page() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let other = terminal_in(&host, "Orbit", "Server");
    see(&mut app, &format!("\ntab {other} "));
    host.ok(&["focus", "1"]);
    app.click("tab 1");
    until(|| !app.scene().contains("\npr page "));
    let [x, y, width, height] = rect_of(&app.scene(), "pane 1 ");
    let pull = app.scene().lines().find(|line| line.starts_with("pull-tab ")).unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
    app.click(&pull);
    see(&mut app, "\npr page ");
    let (from, to) = (app.center_of(&format!("tab {other}")), (x + width - 20, y + height / 2));
    app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
    until(|| !app.scene().contains("\npr page "));
    app.at_once(&[format!("mouse drag 0 {} {}", from.0 + 20, from.1 + 40), format!("mouse drag 0 {} {}", to.0, to.1), format!("mouse up 0 {} {}", to.0, to.1)]);
    until(|| {
        let scene = app.scene();
        ["\npane 1 ".to_owned(), format!("\npane {other} ")].iter().all(|pane| scene.contains(pane.as_str()))
    });
    app.click(&pull);
    until(|| app.scene().contains("\npr page "));
    assert_eq!(reply(&mut app).0, "Half a thought", "{}", app.scene());
}

/// Its tab is of its computer: another one chosen in the computer button's
/// menu comes without it, and back here it is as it was left.
#[test]
fn a_pull_requests_tab_stays_with_its_computer_and_comes_back_with_the_reply_begun() {
    let pair = Pair::new();
    install_in(&pair.here, "gh", GH);
    at_github(&pair.here);
    let folder = pair.here.0.join("Orbit");
    let out = pair.here.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    pair.here.ok(&["focus", "1"]);
    terminal_in(&pair.there, "Harbor", "Shell");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Harbor").is_some());
    see(&mut app, " View #128\n");
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    app.click("pr tab-conversation");
    see(&mut app, "\npr reply-0 ");
    app.click("pr reply-0");
    app.ask("paste Half a thought");
    see(&mut app, " focus text Half a thought\n");
    let pull = front(&app.scene());
    app.menu_from("button computers");
    app.choose("studio");
    see(&mut app, "active-computer studio ");
    assert!(!app.scene().contains("\npr "), "{}", app.scene());
    app.ask("commit for-the-shell");
    until(|| pair.there.ok(&["read", "1"]).contains("for-the-shell"));
    app.still();
    app.menu_from("button computers");
    app.choose(if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" });
    see(&mut app, "active-computer local ");
    app.click(&pull);
    see(&mut app, " text Half a thought\n");
}

/// The background program killed under it, a reply begun is there again once
/// the tabs are back: the window alone holds it.
#[test]
fn a_reply_begun_on_a_pull_request_stands_there_after_the_keeper_was_killed() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1280 800");
    let pull = front(&app.scene());
    super::keeper_ended::kill_keeper(&host);
    let began = std::time::Instant::now();
    while !app.scene().contains("\nended card ") {
        assert!(began.elapsed().as_secs() < 60, "waited {:.1?} for the card: {}", began.elapsed(), app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    app.click("ended ok");
    app.click(&pull);
    see(&mut app, " text Half a thought\n");
}

/// Another computer is disconnected while this one is in front, and there
/// again later: a reply begun on a page of that one waits for it.
#[test]
fn a_reply_begun_on_another_computer_is_there_once_that_is_connected_again() {
    let pair = Pair::new();
    install_in(&pair.there, ".local/bin/gh", GH);
    at_github(&pair.there);
    let out = pair.there.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(pair.there.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    terminal_in(&pair.here, "Atlas", "Notes");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    begin_a_reply(&mut app);
    let pull = front(&app.scene());
    app.back_to("local.Atlas");
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| super::computers::offline(&mut app));
    super::computers::choose_computer(&mut app, "studio");
    see(&mut app, "active-computer studio ");
    app.click(&pull);
    see(&mut app, " text Half a thought\n");
}

/// A stand-in for gh with the open pull requests of team/Orbit, for the
/// page of them all; none is closed or merged, and it knows nothing else.
const LIST_GH: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
input=$(cat)
case "$input" in
    *'pullRequests(states:'*'"states":["OPEN"]'*) cat "$HOME/list" ;;
    *'pullRequests(states:'*) echo '{"data":{"viewer":{"login":"alex"},"repository":{"nameWithOwner":"team/Orbit","pullRequests":{"totalCount":0,"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}}}}' ;;
    *) echo '{"errors":[{"message":"the stand-in does not know this query"}]}' ;;
esac
"#;

/// Two open pull requests of Orbit that wait on alex: one of theirs with a
/// check failed, and one of sam's that asks their review.
fn pull_json(number: u32, title: &str, author: &str, checks: &str, review: &str, asked: bool) -> String {
    let asked = if asked { r#"{"requestedReviewer":{"__typename":"User","login":"alex"}}"# } else { "" };
    format!(
        r#"{{"number":{number},"title":"{title}","url":"https://github.com/team/Orbit/pull/{number}","state":"OPEN","isDraft":false,"createdAt":"2026-12-18T09:00:00Z","updatedAt":"2026-12-19T10:00:00Z","mergedAt":null,"closedAt":null,"additions":4,"deletions":2,"headRefName":"topic-{number}","baseRefName":"main","isCrossRepository":false,"headRepositoryOwner":{{"login":"team"}},"labels":{{"nodes":[]}},"author":{{"login":"{author}"}},"reviewDecision":"{review}","reviewRequests":{{"nodes":[{asked}]}},"commits":{{"nodes":[{{"commit":{{"statusCheckRollup":{{"state":"{checks}"}}}}}}]}}}}"#
    )
}

/// The rectangle a line of the scene that starts so names.
#[track_caller]
fn rect_of(scene: &str, start: &str) -> [i32; 4] {
    let line = scene.lines().find(|line| line.starts_with(start)).unwrap_or_else(|| panic!("no {start}in {scene}"));
    let numbers: Vec<i32> = line[start.len()..].split(' ').take(4).map(|n| n.parse().unwrap_or_else(|_| panic!("{line}"))).collect();
    [numbers[0], numbers[1], numbers[2], numbers[3]]
}

/// The Pull Requests page: its name, when it was read, the search, Refresh
/// and × in one head, the tabs and selects in one row under it, the list
/// under that. Save This View shows while a select narrows the list; the
/// chosen row offers Open with its key; Esc clears the search before it
/// closes the page, and ⌘W and the page's own command close it too.
#[test]
fn the_pull_requests_page_stands_on_one_head_and_esc_clears_its_search_before_it_closes() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
    git(&folder, &host.0, &["init", "-q"]);
    git(&folder, &host.0, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    install_in(&host, "gh", LIST_GH);
    let rows = [pull_json(128, "Draw less", "alex", "FAILURE", "CHANGES_REQUESTED", false), pull_json(119, "Bump the renderer", "sam", "SUCCESS", "REVIEW_REQUIRED", true)];
    let list = format!(
        r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","pullRequests":{{"totalCount":2,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{}]}}}}}}}}"#,
        rows.join(",")
    );
    std::fs::write(host.0.join("list"), list).unwrap();
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    // As wide as the row needs for all its tools; narrower, the row folds
    // them into "Filters", which the page's own tests pin.
    app.ask("resize 1736 1133");
    app.ask("focus in");
    // The page opens once the window knows the computer's projects.
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.ask("command 121");
    see(&mut app, "\npulls row #128 ");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls says ") && line.contains(" Read ")));
    let scene = app.scene();
    // One head, one row of tools under it, the list under that.
    let head = ["pulls title Pull Requests ", "pulls field Filter ", "pulls button Refresh ", "pulls button Close "].map(|start| rect_of(&scene, start));
    let row = ["pulls filter-needs ", "pulls filter-open ", "pulls filter-merged ", "pulls picker-project "].map(|start| rect_of(&scene, start));
    let list = ["pulls group ", "pulls row #119 ", "pulls row #128 "].map(|start| rect_of(&scene, start));
    let bottom = |rects: &[[i32; 4]]| rects.iter().map(|r| r[1] + r[3]).max().unwrap();
    let top = |rects: &[[i32; 4]]| rects.iter().map(|r| r[1]).min().unwrap();
    assert!(bottom(&head) <= top(&row) && bottom(&row) <= top(&list), "{scene}");
    // The name at the left; the search, Refresh and × at the right, in
    // that order; the tabs from the left, the selects at the right.
    let [title, field, refresh, close] = head;
    assert!(title[0] + title[2] <= field[0] && field[0] + field[2] <= refresh[0] && refresh[0] + refresh[2] <= close[0], "{scene}");
    // The selects with no room are in "Filters", after the others.
    let mut selects: Vec<[i32; 4]> = scene.lines().filter(|line| line.starts_with("pulls picker-")).map(|line| rect_of(line, &format!("{} ", line.splitn(3, ' ').take(2).collect::<Vec<_>>().join(" ")))).collect();
    selects.sort();
    let ([needs, open, merged, _], page) = (row, rect_of(&scene, "pulls page "));
    assert!(needs[0] + needs[2] <= open[0] && merged[0] + merged[2] <= selects[0][0], "{scene}");
    assert!(selects.windows(2).all(|two| two[0][0] + two[0][2] <= two[1][0]) && selects.iter().all(|s| s[0] + s[2] <= page[0] + page[2]), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("pulls filter-open ") && line.ends_with(" chosen 2")), "{scene}");
    // The projects read are not named in the head.
    assert!(scene.lines().filter(|line| line.starts_with("pulls says ")).all(|line| !line.contains("Orbit")), "{scene}");
    // Save This View shows while a select narrows the list.
    assert!(!scene.contains("\npulls button Save This View "), "{scene}");
    app.click("pulls picker-project");
    app.choose("Orbit");
    see(&mut app, "\npulls button Save This View ");
    assert!(app.scene().lines().any(|line| line.starts_with("pulls picker-project ") && line.ends_with(" Orbit set")), "{}", app.scene());
    app.click("pulls picker-project");
    app.choose("All Projects");
    until(|| !app.scene().contains("\npulls button Save This View "));
    // ↓ chooses the first that waits on the reader: its actions stand in
    // its row, Open first with its key, and no sentence tells the keys.
    app.ask("key down 7d 0 ef9c81 ef9c81 ef9c81");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls row #119 ") && line.contains(" chosen ")));
    let scene = app.scene();
    let chosen = rect_of(&scene, "pulls row #119 ");
    let actions = ["pulls action Open ", "pulls action Start a Workspace on This Branch ", "pulls action Review ", "pulls action Open on GitHub "].map(|start| rect_of(&scene, start));
    assert!(actions.windows(2).all(|two| two[0][0] + two[0][2] <= two[1][0]), "{scene}");
    assert!(actions.iter().all(|a| a[1] >= chosen[1] && a[1] + a[3] <= chosen[1] + chosen[3]), "{scene}");
    assert!(scene.lines().any(|line| line.starts_with("pulls action Open ") && line.ends_with(" ↩")), "{scene}");
    assert!(scene.lines().filter(|line| line.starts_with("pulls ")).all(|line| !line.contains("Return")), "{scene}");
    // Esc clears the search first, then closes the page.
    app.ask("paste zz");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls field Filter ") && line.ends_with(" zz")));
    app.ask("key down 35 0 1b 1b 1b");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls field Filter ") && !line.ends_with("zz")));
    assert!(app.scene().contains("\npulls page "), "{}", app.scene());
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\npulls page "));
    // ⌘W closes it, and so does its own command.
    for close in ["command 7", "command 121"] {
        app.ask("command 121");
        see(&mut app, "\npulls page ");
        app.ask(close);
        until(|| !app.scene().contains("\npulls page "));
    }
}

/// The stand-in's answer to a change, which it refuses while `refuse` is
/// there.
const REFUSING: &str = "    *mutation*) [ ! -f \"$HOME/refuse\" ] || { : > \"$HOME/refused\"; echo 'GitHub refused it.' >&2; exit 1; }; printf";

/// The page of #128, at GitHub's stand-in that refuses every change while
/// `refuse` is there, with its review's card open and words in it.
fn reviewing(host: &Client) -> App {
    let refusing = GH.replace("    *mutation*) printf", REFUSING);
    assert_ne!(refusing, GH);
    install_in(host, "gh", &refusing);
    at_github(host);
    let folder = host.0.join("Orbit");
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, " View #128\n");
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    app.click("pr review");
    see(&mut app, "\npr review-field ");
    app.ask("paste Reads well.");
    see(&mut app, " focus text Reads well.\n");
    assert!(submits(&app.scene()), "{}", app.scene());
    app
}

/// Whether the review's card offers Submit Review.
fn submits(scene: &str) -> bool {
    scene.lines().any(|line| line.starts_with("pr button ") && line.ends_with(" Submit Review"))
}

/// A review refused: it says why, and the card is back with its words,
/// to send again.
#[test]
fn a_review_refused_keeps_its_words_to_send_again() {
    let host = Client::new();
    let mut app = reviewing(&host);
    std::fs::write(host.0.join("refuse"), "").unwrap();
    app.ask(COMMAND_RETURN);
    see(&mut app, "\npr says ");
    until(|| submits(&app.scene()));
    assert!(app.scene().contains(" text Reads well.\n") && !writes(&host).contains("addPullRequestReview"), "{}", app.scene());
}

/// Words typed on while what was written before them is on its way stay in
/// their field alone once that is taken: GitHub has it, and it is not there
/// to be sent once more.
#[test]
fn words_written_on_after_a_comment_or_a_review_went_stay_without_it() {
    let host = Client::new();
    let mut app = reviewing(&host);
    // What it is asked to do is answered with the page, a second late.
    std::fs::write(host.0.join("slow"), "").unwrap();
    app.at_once(&[COMMAND_RETURN.to_owned(), "commit  One thing more.".to_owned()]);
    until(|| app.scene().lines().any(|line| line.starts_with("pr review-field ") && line.ends_with(" text Reads well. One thing more.")));
    until(|| app.scene().lines().any(|line| line.starts_with("pr review-field ") && line.ends_with(" text One thing more.")));
    until(|| submits(&app.scene()));
    app.click("pr tab-conversation");
    for field in ["pr comment-field", "pr reply-0"] {
        see(&mut app, &format!("\n{field} "));
        app.click(field);
        app.ask("paste Two rows.");
        until(|| app.scene().lines().any(|line| line.starts_with(field) && line.ends_with(" focus text Two rows.")));
        app.at_once(&[COMMAND_RETURN.to_owned(), "commit  Or three?".to_owned()]);
        until(|| app.scene().lines().any(|line| line.starts_with(field) && line.ends_with(" text Two rows. Or three?")));
        until(|| app.scene().lines().any(|line| line.starts_with(field) && line.ends_with(" text Or three?")));
        app.ask(COMMAND_RETURN);
        until(|| app.scene().lines().any(|line| line.starts_with(field) && line.ends_with(" text ")));
    }
    let sent = writes(&host);
    assert_eq!((sent.matches("Reads well.").count(), sent.matches("Two rows.").count(), sent.matches("Or three?").count()), (1, 2, 2), "{sent}");
}

/// A right press on a line of a pull request's diff offers a comment on it,
/// and on a file's head the tick GitHub keeps of it.
#[test]
fn a_right_press_in_a_pull_requests_diff_offers_a_comment_and_the_files_tick() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), "diff --git a/draw.rs b/draw.rs\nindex 5626abf..f719efd 100644\n--- a/draw.rs\n+++ b/draw.rs\n@@ -1 +1,3 @@\n-one\n+two\n+three\n+four\n").unwrap();
    let mut app = talked_about(&host, &[]);
    app.click("pr tab-files");
    see(&mut app, "\nchange-line 3 ");
    assert_eq!(app.menu_of("change-line 3"), ["Copy", "Comment…", "Ask an Agent", "Copy Relative Path"]);
    app.choose("Copy");
    assert_eq!(app.ask("pasteboard").trim(), "ok three");
    app.menu_of("change-line 3");
    app.choose("Comment…");
    see(&mut app, "\npr-files field ");
    app.ask("commit Why three?");
    see(&mut app, " text Why three?\n");
    until(|| app.scene().lines().any(|line| line.starts_with("pr-files note ") && line.ends_with(" Line 2")));
    // GitHub tells that it was viewed.
    let more = std::fs::read_to_string(host.0.join("more")).unwrap();
    let told = more.replace(r#""files":{"nodes":[]}"#, r#""files":{"nodes":[{"path":"draw.rs","additions":3,"deletions":1,"viewerViewedState":"VIEWED"}]}"#);
    assert_ne!(more, told);
    std::fs::write(host.0.join("more"), told).unwrap();
    app.click("pr more");
    app.choose("Refresh");
    let ticked = |app: &mut App| app.scene().lines().any(|line| line.starts_with("change viewed 0 ") && line.ends_with(" ticked"));
    until(|| ticked(&mut app));
    assert_eq!(app.menu_of("change head 0"), ["Viewed", "Copy Relative Path"]);
    app.choose("Viewed");
    until(|| !ticked(&mut app));
    until(|| writes(&host).contains("unmarkFileAsViewed"));
}

/// A comment on a change's head is on the last line of that change, and one
/// on what Git says of a missing newline on the line before it: neither is a
/// line of the file, which GitHub asks for.
#[test]
fn a_comment_on_a_changes_head_is_on_the_last_line_of_that_change() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), "diff --git a/draw.rs b/draw.rs\nindex 5626abf..f719efd 100644\n--- a/draw.rs\n+++ b/draw.rs\n@@ -7 +7,2 @@ fn draw() {\n-one\n+two\n+three\n@@ -20 +21 @@\n-four\n+five\n\\ No newline at end of file\n").unwrap();
    let mut app = talked_about(&host, &[]);
    app.click("pr tab-files");
    for (line, on) in [("change-line 0", " Line 8"), ("change-line 7", " Line 21")] {
        see(&mut app, &format!("\n{line} "));
        app.menu_of(line);
        app.choose("Comment…");
        until(|| app.scene().lines().any(|line| line.starts_with("pr-files note ") && line.ends_with(on)));
        app.click("pr-files cancel");
        until(|| !app.scene().contains("\npr-files field "));
    }
}

/// The buttons under a line's comment act on a press of their own: one that
/// began on the diff, as a choice of lines does, and ends over them puts no
/// words away and sends none. Nor is a comment put away while it is on its
/// way: refused, it is there to be sent again.
#[test]
fn a_lines_comment_is_sent_or_put_away_by_a_press_on_its_own_buttons_alone() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), "diff --git a/draw.rs b/draw.rs\nindex 5626abf..f719efd 100644\n--- a/draw.rs\n+++ b/draw.rs\n@@ -1 +1,3 @@\n-one\n+two\n+three\n+four\n").unwrap();
    let mut app = talked_about(&host, &[]);
    app.click("pr tab-files");
    see(&mut app, "\nchange-line 3 ");
    let middle = |app: &mut App, name: &str| {
        app.still();
        let [x, y, wide, high] = rect_of(&app.scene(), &format!("{name} "));
        (x + wide / 2, y + high / 2)
    };
    let (x, y) = middle(&mut app, "change-line 3");
    app.at_once(&[format!("mouse down 0 {x} {y} 2"), format!("mouse up 0 {x} {y} 2")]);
    see(&mut app, "\npr-files field ");
    app.ask("commit Why four?");
    see(&mut app, " text Why four?\n");
    // Select All is of these words, as of any that are being written.
    app.ask("select-all");
    app.ask("commit Why");
    see(&mut app, " text Why\n");
    app.ask("commit  four?");
    see(&mut app, " text Why four?\n");
    for button in ["cancel", "now", "add"] {
        let (x, y) = middle(&mut app, "change-line 1");
        let (to_x, to_y) = middle(&mut app, &format!("pr-files {button}"));
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse drag 0 {to_x} {to_y}"), format!("mouse up 0 {to_x} {to_y}")]);
        app.still();
        let scene = app.scene();
        assert!(scene.contains(" text Why four?\n") && !scene.contains("Sending…"), "{button}: {scene}");
    }
    assert_eq!(writes(&host), "");
    std::fs::write(host.0.join("refuse"), "").unwrap();
    app.at_once(&["click-on pr-files now".to_owned(), "click-on pr-files cancel".to_owned()]);
    until(|| app.scene().lines().any(|line| line.starts_with("pr-files note ") && line.contains("GitHub did not do it.")));
    assert!(app.scene().contains(" text Why four?\n"), "{}", app.scene());
    std::fs::remove_file(host.0.join("refuse")).unwrap();
    app.click("pr-files now");
    until(|| writes(&host).contains("Why four?"));
    until(|| !app.scene().contains("\npr-files field "));
}

/// A comment on a line the change took away stands under that line, not
/// under the one that has its number now.
#[test]
fn a_comment_on_a_line_that_was_taken_away_stands_under_that_line() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), "diff --git a/draw.rs b/draw.rs\nindex 5626abf..f719efd 100644\n--- a/draw.rs\n+++ b/draw.rs\n@@ -1,5 +1,4 @@\n zero\n-one\n-uno\n+two\n three\n four\n").unwrap();
    let mut app = talked_about(&host, &[]);
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    std::fs::write(host.0.join("page"), page.replace(r#""line":1,"originalLine":1,"#, r#""line":3,"originalLine":3,"diffSide":"LEFT","#)).unwrap();
    app.click("pr more");
    app.ask("context-choose Refresh");
    app.click("pr tab-files");
    see(&mut app, "\npr-files thread ");
    until(|| app.scene().lines().any(|line| line.starts_with("pr-files thread ") && line.contains(" draw.rs:3 old ")));
    app.still();
    let scene = app.scene();
    let y = |name: &str| rect_of(&scene, &format!("{name} "))[1];
    assert!(scene.lines().any(|line| line.starts_with("change-line 3 ") && line.contains("uno")), "{scene}");
    assert!(y("change-line 3") < y("pr-files thread") && y("pr-files thread") < y("change-line 4"), "{scene}");
}

/// A press on the lines a thread is about shows them in the changes of the
/// whole pull request, however far down they are and whatever Files showed
/// before. A line from before the change says so; one the changes no longer
/// have is no button.
#[test]
fn a_press_on_a_threads_lines_shows_them_in_files() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), rows_of("draw.rs", 0, "drawn twice")).unwrap();
    let mut app = talked_about(&host, &[]);
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    let thread_on = |app: &mut App, place: &str| {
        let told = page.replace(r#""isOutdated":false,"path":"draw.rs","line":1,"originalLine":1,"#, place);
        assert_ne!(told, page);
        std::fs::write(host.0.join("page"), told).unwrap();
        app.click("pr more");
        app.ask("context-choose Refresh");
    };
    let place = |app: &mut App, words: &str| until(|| app.scene().lines().any(|line| line.starts_with("pr place-0 ") && line.ends_with(words)));
    let under = |app: &mut App, line: &str| {
        see(app, "\npr-files thread ");
        app.still();
        let scene = app.scene();
        let y = |name: &str| rect_of(&scene, &format!("{name} "))[1];
        assert!(y(line) < y("pr-files thread") && y("pr-files thread") < 1400, "{scene}");
    };
    thread_on(&mut app, r#""isOutdated":false,"path":"draw.rs","line":41,"originalLine":41,"#);
    place(&mut app, " draw.rs:41");
    app.click("pr place-0");
    under(&mut app, "change-line 41");
    // Read again it stays where it is: the press was one.
    app.click("pr tab-conversation");
    thread_on(&mut app, r#""isOutdated":false,"path":"draw.rs","line":55,"originalLine":55,"diffSide":"LEFT","#);
    place(&mut app, " draw.rs:55 before the change");
    app.click("pr place-0");
    under(&mut app, "change-line 56");
    app.click("pr tab-conversation");
    thread_on(&mut app, r#""isOutdated":true,"path":"draw.rs","line":null,"originalLine":41,"#);
    until(|| app.scene().lines().any(|line| line.starts_with("pr thread-0 ") && line.ends_with(" outdated")));
    assert!(!app.scene().contains("\npr place-0 "), "{}", app.scene());
}

/// New commits come while a comment on a line is written: the diff stays
/// where it is, the comment goes along with its line and is sent with the
/// number the line has now; one whose commits came unseen is not sent to
/// another line; and one whose line is gone waits for the next.
#[test]
fn a_comment_being_written_goes_along_with_its_line_as_new_commits_come() {
    let host = Client::new();
    let diff = |added: usize, row: &str| std::fs::write(host.0.join("diff"), rows_of("draw.rs", added, row)).unwrap();
    diff(0, "drawn twice");
    let mut app = talked_about(&host, &[]);
    let first = git(&host.0.join("Orbit"), &host.0, &["rev-parse", "HEAD"]);
    let pushed = |from: &str, to: &str| {
        let page = std::fs::read_to_string(host.0.join("page")).unwrap();
        assert!(page.contains(from));
        std::fs::write(host.0.join("page"), page.replace(from, to)).unwrap();
    };
    let refresh = |app: &mut App| {
        app.click("pr more");
        app.ask("context-choose Refresh");
    };
    let note = |app: &mut App, words: &str| until(|| app.scene().lines().any(|line| line.starts_with("pr-files note ") && line.ends_with(words)));
    comment_far_down(&mut app, "Once is enough.");
    note(&mut app, " Line 41");
    app.still();
    let before = rect_of(&app.scene(), "change-line 41 ")[1];
    // Three lines more above it: the lines in sight stay where they are, and
    // the field stands under the same one.
    let second = "1".repeat(40);
    diff(3, "drawn twice");
    pushed(&first, &second);
    refresh(&mut app);
    note(&mut app, " Line 44");
    app.still();
    let scene = app.scene();
    let after = rect_of(&scene, "change-line 44 ")[1];
    assert!(scene.lines().any(|line| line.starts_with("change-line 44 ") && line.contains(" +drawn twice")), "{scene}");
    assert_eq!(before, after, "{scene}");
    assert!(scene.contains(" text Once is enough.\n"), "{scene}");
    // More come unseen: nothing goes, the diff is read, and the next press
    // sends it where the line is now.
    let third = "2".repeat(40);
    diff(5, "drawn twice");
    pushed(&second, &third);
    app.click("pr-files now");
    note(&mut app, " New commits came. Still this line?");
    assert!(!writes(&host).contains("Once is enough."), "{}", writes(&host));
    until(|| app.scene().lines().any(|line| line.starts_with("change-line 46 ") && line.contains(" +drawn twice")));
    // The line itself goes: its words wait, and go to the next one chosen.
    let fourth = "3".repeat(40);
    diff(5, "");
    pushed(&third, &fourth);
    refresh(&mut app);
    note(&mut app, " This line is gone. Press + on another.");
    assert!(app.scene().lines().any(|line| line.starts_with("pr-files now ") && line.ends_with(" off")), "{}", app.scene());
    // So does the whole file. A line of another that reads the same is not
    // its line: the words wait over what is there now.
    let fifth = "4".repeat(40);
    std::fs::write(host.0.join("diff"), rows_of("other.rs", 0, "drawn twice")).unwrap();
    pushed(&fourth, &fifth);
    refresh(&mut app);
    until(|| app.scene().lines().any(|line| line.starts_with("pr-files field ") && line.contains(" other.rs:")));
    app.still();
    note(&mut app, " This line is gone. Press + on another.");
    let near = app.scene().lines().find(|line| line.starts_with("change-line ") && line.contains(" row 4")).unwrap().to_owned();
    let name: String = near.split(' ').take(2).map(|word| format!("{word} ")).collect();
    press_twice(&mut app, &name);
    note(&mut app, " Line 4");
    app.click("pr-files now");
    until(|| !app.scene().contains("\npr-files field "));
    let sent = writes(&host);
    let said = format!("REST POST repos/team/Orbit/pulls/128/comments\n{{\"body\":\"Once is enough.\",\"commit_id\":\"{fifth}\",\"path\":\"other.rs\",\"line\":4,\"side\":\"RIGHT\"}}");
    assert!(sent.contains(&said) && sent.matches("Once is enough.").count() == 1, "{sent}");
}

/// A file of sixty rows, `added` of them new ones above the second, and one
/// that says `row` after the fortieth.
fn rows_of(path: &str, added: usize, row: &str) -> String {
    let (mut text, mut n) = (String::new(), 0);
    for at in 1..=60 {
        if at == 2 {
            (1..=added).for_each(|k| text += &format!("+added {k}\n"));
            n += added;
        }
        text += &format!(" row {at}\n");
        n += 1;
        if at == 40 && !row.is_empty() {
            text += &format!("+{row}\n");
            n += 1;
        }
    }
    format!("diff --git a/{path} b/{path}\nindex 5626abf..f719efd 100644\n--- a/{path}\n+++ b/{path}\n@@ -1,60 +1,{n} @@\n{text}")
}

fn press_twice(app: &mut App, line: &str) {
    app.still();
    let [x, y, wide, high] = rect_of(&app.scene(), line);
    let (x, y) = (x + wide / 2, y + high / 2);
    app.at_once(&[format!("mouse down 0 {x} {y} 2"), format!("mouse up 0 {x} {y} 2")]);
}

/// Begins a comment on the line that was added, far down the file.
fn comment_far_down(app: &mut App, words: &str) {
    app.click("pr tab-files");
    see(app, "\nchange-line 3 ");
    let [x, y, ..] = rect_of(&app.scene(), "change-line 3 ");
    until(|| {
        app.ask(&format!("wheel {} {} -10", x + 40, y + 10));
        app.scene().lines().any(|line| line.starts_with("change-line ") && line.contains(" +drawn twice"))
    });
    press_twice(app, "change-line 41 ");
    see(app, "\npr-files field ");
    app.ask(&format!("commit {words}"));
}

/// One commit's changes count other lines: no thread and no comment being
/// written stands under them. The diff of all commits comes back where it
/// was, with the words.
#[test]
fn one_commits_changes_show_no_comments_and_all_of_them_come_back_in_place() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), rows_of("draw.rs", 0, "drawn twice")).unwrap();
    std::fs::write(host.0.join("one"), rows_of("draw.rs", 0, "drawn once")).unwrap();
    let mut app = talked_about(&host, &[]);
    // A new file in its place: GitHub's stand-in may be running just now, and
    // on Linux what runs cannot be written.
    let edit = |file: &str, from: &str, to: &str| {
        let (path, next) = (host.0.join(file), host.0.join(format!("{file}.next")));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{text}");
        std::fs::copy(&path, &next).unwrap();
        std::fs::write(&next, text.replace(from, to)).unwrap();
        crate::stand_ins::ready_to_run(&next);
        std::fs::rename(next, path).unwrap();
    };
    edit("gh", "-H) cat \"$HOME/diff\" ;;", "-H) case \"$*\" in */commits/*) cat \"$HOME/one\" ;; *) cat \"$HOME/diff\" ;; esac ;;");
    let commit = format!(r#""commits":{{"nodes":[{{"commit":{{"oid":"{}","messageHeadline":"Draw less","authors":{{"nodes":[{{"user":{{"login":"sam"}}}}]}},"committedDate":"2026-12-19T09:00:00Z"}}}}]}}"#, "a".repeat(40));
    edit("more", r#""commits":{"nodes":[]}"#, &commit);
    app.click("pr more");
    app.ask("context-choose Refresh");
    comment_far_down(&mut app, "Once is enough.");
    app.still();
    let lines = |app: &mut App| -> Vec<String> { app.scene().lines().filter(|line| line.starts_with("change-line ") || line.starts_with("pr-files ")).map(str::to_owned).collect() };
    let before = lines(&mut app);
    app.click("pr tab-commits");
    see(&mut app, "\npr commit-0 ");
    app.click("pr commit-0");
    app.ask("context-choose Show Changes");
    see(&mut app, "\nchange-line 1 ");
    assert!(!app.scene().contains("\npr-files "), "{}", app.scene());
    // What is written on its lines is a note of the person's own, which the
    // list of them leads back to.
    shipping::note_on(&mut app, "row 4", "Why so far up?");
    let [x, y, ..] = rect_of(&app.scene(), "change-line 3 ");
    until(|| {
        app.ask(&format!("wheel {} {} -10", x + 40, y + 10));
        !app.scene().contains("\nchange-note ")
    });
    let row = app.menu_from("notes-head list").remove(0);
    app.choose(&row);
    until(|| app.scene().contains("\nchange-note ") && app.scene().contains("\npr page "));
    // Where the head over them has no room for that list, its "…" has it.
    app.ask("resize 460 560");
    until(|| app.scene().contains("\nchange more ") && !app.scene().contains("\nnotes-head list "));
    assert!(app.menu_from("change more").iter().any(|row| row.starts_with("draw.rs:")));
    app.ask(starting::ESCAPE);
    app.ask("resize 1280 800");
    app.click("pr all-commits");
    until(|| !app.scene().contains("\npr all-commits "));
    app.still();
    assert_eq!(lines(&mut app), before);
    assert!(before.iter().any(|line| line.starts_with("pr-files field ") && line.contains(" text Once is enough.")), "{before:?}");
}

/// The review's card put away, by Esc, by its button or by a press beside it,
/// comes back with the words written in it.
#[test]
fn a_review_put_away_comes_back_with_its_words() {
    let host = Client::new();
    let mut app = reviewing(&host);
    for away in ["key down 35 0 1b 1b 1b", "pr review", "pr tab-checks"] {
        if away.starts_with("key ") {
            app.ask(away);
        } else {
            app.click(away);
        }
        until(|| !app.scene().contains("\npr review-card "));
        app.click("pr review");
        see(&mut app, " focus text Reads well.\n");
    }
}

/// What is written on a pull request's page is this window's alone until it
/// is sent: a quit asks first, with the page in front, behind its tab and
/// with its tab closed, and also where GitHub refused it meanwhile.
#[test]
fn a_quit_asks_before_what_is_written_on_a_pull_requests_page_is_lost() {
    let host = Client::new();
    let mut app = talked_about(&host, &[]);
    see(&mut app, "\npr comment-field ");
    let asks = |app: &mut App| {
        app.ask("command 23");
        see(app, "What you wrote on the page of a pull request and did not send is lost.");
        app.click("quit stay");
        until(|| !app.scene().contains("\nquit "));
    };
    app.click("pr comment-field");
    app.ask("paste Half a thought");
    see(&mut app, " focus text Half a thought\n");
    asks(&mut app);
    let pull = front(&app.scene());
    app.click("tab 1");
    until(|| !app.scene().contains("\npr page "));
    asks(&mut app);
    app.click(&pull);
    see(&mut app, " text Half a thought\n");
    // Sent, and refused behind its tab.
    std::fs::write(host.0.join("refuse"), "").unwrap();
    app.at_once(&["click-on pr comment-send".to_owned(), "click-on tab 1".to_owned()]);
    until(|| !app.scene().contains("\npr page "));
    // A comment on its way is not asked about. Behind its tab the page shows
    // nothing of what came of it: the window has that once it is quiet.
    until(|| host.0.join("refused").exists());
    super::own_window::quiet(&mut app, 1);
    asks(&mut app);
    app.click(&pull);
    see(&mut app, "GitHub did not do it.");
    see(&mut app, " text Half a thought\n");
    // Its tab closed, the page is kept with its words.
    app.click(&pull.replace("pull-tab ", "pull-tab-close "));
    until(|| !app.scene().contains(&format!("\n{pull} ")));
    asks(&mut app);
    app.click("ship pull");
    see(&mut app, " text Half a thought\n");
    // An edit begun and not changed is nothing to lose, and once the
    // comment is sent nothing is.
    std::fs::remove_file(host.0.join("refuse")).unwrap();
    app.click("pr edit");
    see(&mut app, "\npr edit-title ");
    app.click("pr comment-send");
    until(|| writes(&host).contains("Half a thought"));
    until(|| app.scene().lines().any(|line| line.starts_with("pr comment-field ") && line.ends_with(" text ")));
    // Quit is answered by the window's end.
    let _ = std::io::Write::write_all(app.child.stdin.as_mut().unwrap(), b"command 23\n");
    until(|| app.child.try_wait().unwrap().is_some());
}

/// Two pull requests of the list opened one after the other stand in the one
/// tab of their project: what is written on the page of one is not on the
/// other's, and is there again on its own, also where View › Pull Request
/// asks for the one of the branch.
#[test]
fn what_is_written_on_a_pull_request_is_on_no_other_opened_after_it() {
    let host = Client::new();
    at_github(&host);
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    std::fs::write(host.0.join("page119"), page.replace("128", "119").replace("Draw less", "Bump the renderer").replace("PR_1", "PR_2")).unwrap();
    let rows = [pull_json(128, "Draw less", "alex", "FAILURE", "CHANGES_REQUESTED", false), pull_json(119, "Bump the renderer", "sam", "SUCCESS", "REVIEW_REQUIRED", true)];
    let list = format!(
        r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","pullRequests":{{"totalCount":2,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{}]}}}}}}}}"#,
        rows.join(",")
    );
    std::fs::write(host.0.join("list"), list).unwrap();
    let telling = GH.replace("    *viewerDefaultMergeMethod*)", "    *'pullRequests(states:'*) cat \"$HOME/list\" ;;\n    *viewerDefaultMergeMethod*'\"number\":119'*) cat \"$HOME/page119\" ;;\n    *viewerDefaultMergeMethod*)");
    assert_ne!(telling, GH);
    install_in(&host, "gh", &telling);
    let folder = host.0.join("Orbit");
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1736 1133");
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    let open = |app: &mut App, number: u32| {
        app.ask("command 121");
        see(app, &format!("\npulls row #{number} "));
        // A press on the row chosen opens it.
        app.click(&format!("pulls row #{number}"));
        if app.scene().contains("\npulls page ") {
            app.click(&format!("pulls row #{number}"));
        }
        see(app, &format!(" #{number} open\n"));
        app.click("pr tab-conversation");
        see(app, "\npr comment-field ");
    };
    open(&mut app, 128);
    app.click("pr comment-field");
    app.ask("paste Half a thought");
    see(&mut app, " focus text Half a thought\n");
    app.click("pr review");
    app.ask("paste Reads well.");
    see(&mut app, " focus text Reads well.\n");
    app.click("pr review");
    open(&mut app, 119);
    assert!(!app.scene().contains("Half a thought"), "{}", app.scene());
    app.click("pr review");
    see(&mut app, "\npr review-field ");
    assert!(!app.scene().contains("Reads well."), "{}", app.scene());
    app.ask("paste One question.");
    see(&mut app, " focus text One question.\n");
    app.ask(COMMAND_RETURN);
    until(|| writes(&host).contains("One question."));
    assert!(writes(&host).contains("PR_2") && !writes(&host).contains("PR_1"), "{}", writes(&host));
    open(&mut app, 128);
    see(&mut app, " text Half a thought\n");
    app.click("pr review");
    see(&mut app, " focus text Reads well.\n");
    // Asked for by its branch, it is the same page.
    open(&mut app, 119);
    app.ask("command 120");
    see(&mut app, " #128 open\n");
    see(&mut app, " text Half a thought\n");
}

/// The review's card stands over the conversation: a press on its field
/// gives it the keys, not the reply's field behind it.
#[test]
fn a_press_on_the_reviews_words_goes_to_no_field_behind_its_card() {
    let host = Client::new();
    let long = "And one more.\\n".repeat(30);
    let mut app = talked_about(&host, &[("IC_1", "sam", &long)]);
    see(&mut app, "\npr reply-0 ");
    app.click("pr review");
    see(&mut app, "\npr review-field ");
    // Scrolled a line at a time until the reply's field is where the card's is.
    let words = app.place_of("pr review-field");
    until(|| {
        let reply = app.place_of("pr reply-0");
        let behind = reply[1] < words[1] + words[3] / 2;
        if !behind {
            app.ask(&format!("wheel {} {} -1", reply[0] + 20, reply[1] + 20));
        }
        behind
    });
    let (scene, over) = (app.scene(), |a: [i32; 4], b: [i32; 4]| [a[0].max(b[0]), a[1].max(b[1]), (a[0] + a[2]).min(b[0] + b[2]), (a[1] + a[3]).min(b[1] + b[3])]);
    let both = over(rect_of(&scene, "pr review-field "), rect_of(&scene, "pr reply-0 "));
    assert!(both[0] < both[2] && both[1] < both[3], "the reply's field is not behind the card: {scene}");
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {} {}", (both[0] + both[2]) / 2, (both[1] + both[3]) / 2));
    }
    app.ask("commit Reads well.");
    see(&mut app, " focus text Reads well.\n");
    assert!(app.scene().lines().any(|line| line.starts_with("pr review-field ") && line.ends_with(" text Reads well.")), "{}", app.scene());
    assert!(app.scene().lines().any(|line| line.starts_with("pr reply-0 ") && line.ends_with(" text ")), "{}", app.scene());
}

/// A review taken goes once, and its card is put away.
#[test]
fn a_review_taken_went_once_and_its_card_is_put_away() {
    let host = Client::new();
    let mut app = reviewing(&host);
    app.ask(COMMAND_RETURN);
    until(|| writes(&host).contains("addPullRequestReview"));
    until(|| !app.scene().contains("\npr review-card "));
    // ⌘Return once more sends nothing more.
    app.ask(COMMAND_RETURN);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let sent = writes(&host);
    assert!(sent.matches("addPullRequestReview").count() == 1 && sent.contains("Reads well."), "{sent}");
}

/// The page of #128 on its Conversation tab, with these comments under its
/// thread, each by its id, who wrote it and what it says: the stand-in lets
/// alex change and delete theirs, answers a second late while `slow` is
/// there, and refuses every change while `refuse` is.
fn talked_about(host: &Client, comments: &[(&str, &str, &str)]) -> App {
    let telling = GH
        .replace("    *) cat \"$HOME/reply\"", "    *viewerDidAuthor*) cat \"$HOME/more\" ;;\n    *) cat \"$HOME/reply\"")
        .replace("    *mutation*) printf", REFUSING);
    assert!(telling.contains("viewerDidAuthor") && telling.contains(REFUSING));
    install_in(host, "gh", &telling);
    at_github(host);
    comments_are(host, comments);
    let folder = host.0.join("Orbit");
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, " View #128\n");
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    app.click("pr tab-conversation");
    app
}

/// The page's "…" offers the issue the pull request closes, by the line of
/// its own words that says so, and opens it on GitHub with the page left as
/// it is. One that closes none offers none.
#[test]
fn the_issue_a_pull_request_closes_opens_on_github_and_the_page_stays() {
    let host = Client::new();
    let mut app = talked_about(&host, &[]);
    app.click("pr more");
    let menu = app.menu();
    assert!(menu.iter().any(|item| item == "Open on GitHub") && !menu.iter().any(|item| item.starts_with("Open Issue")), "{menu:?}");
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    let said = page.replacen(r#""body":"""#, r#""body":"Draws what changed.\n\nCloses #41""#, 1);
    assert_ne!(said, page);
    std::fs::write(host.0.join("page"), said).unwrap();
    app.choose("Refresh");
    see(&mut app, "Draws what changed.");
    app.click("pr more");
    assert!(app.menu().iter().any(|item| item == "Open Issue #41"), "{}", app.scene());
    app.choose("Open Issue #41");
    until(|| app.ask("links").trim() == "ok https://github.com/team/Orbit/issues/41");
    assert!(app.scene().contains("\npr more "), "{}", app.scene());
}

/// Presses the page's button with these words, once it is there.
#[track_caller]
fn press_words(app: &mut App, words: &str) {
    let mut at = None;
    until(|| {
        at = app.scene().lines().find(|line| line.starts_with("pr button ") && line.ends_with(&format!(" {words}"))).map(str::to_owned);
        at.is_some()
    });
    let place: Vec<i32> = at.unwrap()["pr button ".len()..].split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {} {}", place[0] + place[2] / 2, place[1] + place[3] / 2));
    }
}

/// GitHub's stand-in has these comments on #128 from here on.
fn comments_are(host: &Client, comments: &[(&str, &str, &str)]) {
    let before = std::fs::read_to_string(host.0.join("page")).unwrap();
    let (start, rest) = before.split_once(r#""comments":{"nodes":["#).filter(|(start, _)| start.contains("reviewThreads")).map(|(start, rest)| (start.to_owned(), rest.to_owned())).unwrap();
    // The first is the thread's own.
    let (thread, rest) = rest.split_once(r#""comments":{"nodes":["#).unwrap();
    let (_, end) = rest.split_once(r#"]},"reviews""#).unwrap();
    let said = |(n, (id, who, body)): (usize, &(&str, &str, &str))| format!(r#"{{"id":"{id}","author":{{"__typename":"User","login":"{who}"}},"authorAssociation":"MEMBER","body":"{body}","createdAt":"2026-12-19T09:4{n}:00Z","url":"https://github.com/team/Orbit/pull/128#{id}"}}"#);
    let list: Vec<String> = comments.iter().enumerate().map(said).collect();
    let list = list.join(",");
    std::fs::write(host.0.join("page"), format!(r#"{start}"comments":{{"nodes":[{thread}"comments":{{"nodes":[{list}]}},"reviews"{end}"#)).unwrap();
    let own = |(id, who, _): &(&str, &str, &str)| format!(r#"{{"id":"{id}","viewerDidAuthor":{own},"viewerCanUpdate":{own},"viewerCanDelete":{own},"reactionGroups":[]}}"#, own = *who == "alex");
    let own: Vec<String> = comments.iter().map(own).collect();
    let none = r#"{"nodes":[]}"#;
    let more = format!(
        r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"labels":{none},"pullRequest":{{"id":"PR_1","labels":{none},"reactionGroups":[],"comments":{{"nodes":[{}]}},"reviewThreads":{none},"reviews":{none},"commits":{none},"files":{none},"timelineItems":{none}}}}}}}}}"#,
        own.join(",")
    );
    std::fs::write(host.0.join("more"), more).unwrap();
}

/// The button beside what somebody from outside the repository wrote speaks
/// of as many comments as the line does.
#[test]
fn the_button_beside_one_comment_from_outside_says_it_and_not_them() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let mut app = talked_about(&host, &[("IC_7", "alex", "Seen on an iPad.")]);
    // The Core watches it, as one that was opened from here. Beside one's own
    // comment there is one of somebody from outside, on a line.
    let list = host.ok(&["projects", "list"]);
    let id = list.split_once(r#""id":""#).and_then(|(_, rest)| rest.split_once('"')).unwrap().0.to_owned();
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    // The page has just shown that one, and says so: it would go into what is written here meanwhile.
    until(|| std::fs::read_to_string(&note).is_ok_and(|kept| kept.contains(r#""shown":[""#)));
    std::fs::write(&note, r#"{"version":1,"repo":"team/Orbit","branch":"topic","number":128,"title":"Draw less","url":"https://github.com/team/Orbit/pull/128","state":"open","checks":"failing","failed":[],"conflict":false,"review":"","open":0,"head":"abc","said":[],"seen":1,"watch":true,"told":[],"event":1,"what":"","news":"","streak":0}"#).unwrap();
    std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    let anew = |app: &mut App| {
        app.click("pr more");
        app.ask("context-choose Refresh");
    };
    let button = |app: &mut App| app.scene().lines().find(|line| line.starts_with("pr outside-button ")).unwrap_or_default().to_owned();
    anew(&mut app);
    see(&mut app, " 1 comment comes from someone outside the repository\n");
    assert!(button(&mut app).ends_with(" Read It"), "{}", app.scene());
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    let two = page.replace(r#""login":"alex"},"authorAssociation":"MEMBER""#, r#""login":"eve"},"authorAssociation":"NONE""#);
    assert_ne!(page, two);
    std::fs::write(host.0.join("page"), two).unwrap();
    anew(&mut app);
    see(&mut app, " 2 comments come from people outside the repository\n");
    assert!(button(&mut app).ends_with(" Read Them"), "{}", app.scene());
}

/// One's own comment changed: once GitHub has its new words the field goes,
/// and the comment stands there with them.
#[test]
fn the_field_of_a_comment_being_changed_goes_once_its_new_words_are_saved() {
    let host = Client::new();
    let mut app = talked_about(&host, &[("IC_7", "alex", "Seen on an iPad.")]);
    see(&mut app, "\npr comment-menu-0 ");
    app.click("pr comment-menu-0");
    app.ask("context-choose Edit");
    see(&mut app, " focus text Seen on an iPad.\n");
    app.ask("select-all");
    app.ask("paste Seen on an iPhone too.");
    see(&mut app, " focus text Seen on an iPhone too.\n");
    comments_are(&host, &[("IC_7", "alex", "Seen on an iPhone too.")]);
    app.ask(COMMAND_RETURN);
    until(|| writes(&host).contains("Seen on an iPhone too."));
    until(|| !app.scene().contains("\npr edit-comment "));
    see(&mut app, " alex: Seen on an iPhone too.\n");
    // ⌘Return once more saves nothing more.
    app.ask(COMMAND_RETURN);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(writes(&host).matches("Seen on an iPhone too.").count(), 1);
}

/// What a comment's "…" offers is done to that comment, where the one
/// before it went meanwhile: another of one's own stands in its place then.
#[test]
fn what_a_comments_menu_offers_is_done_to_the_comment_it_opened_for() {
    let host = Client::new();
    let three = [("IC_1", "alex", "First thought."), ("IC_2", "alex", "Second thought."), ("IC_3", "alex", "Third thought.")];
    let mut app = talked_about(&host, &three);
    see(&mut app, "\npr comment-menu-1 ");
    // Read anew, a second late, with the menu open meanwhile.
    std::fs::write(host.0.join("slow"), "").unwrap();
    comments_are(&host, &three[1..]);
    app.click("pr more");
    app.ask("context-choose Refresh");
    app.click("pr comment-menu-1");
    until(|| !app.scene().contains("First thought."));
    app.ask("context-choose Delete…");
    std::fs::remove_file(host.0.join("slow")).unwrap();
    press_words(&mut app, "Delete");
    until(|| writes(&host).contains("deleteIssueComment"));
    assert!(writes(&host).contains(r#""id":"IC_2""#), "{}", writes(&host));
}

/// A reply being written stays in its thread's field as the page is read
/// anew with the thread before it gone.
#[test]
fn a_reply_being_written_stays_its_threads_as_the_one_before_it_goes() {
    let host = Client::new();
    let mut app = talked_about(&host, &[]);
    see(&mut app, "\npr reply-0 ");
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    let (start, rest) = page.split_once(r#""reviewThreads":{"nodes":["#).unwrap();
    let (thread, end) = rest.split_once(r#""comments":{"nodes":[]},"reviews""#).unwrap();
    let thread = thread.trim().strip_suffix("]},").unwrap();
    let others: Vec<String> = [("PRRT_2", "Why three?"), ("PRRT_3", "Why four?")].iter().map(|(id, words)| thread.replace("PRRT_1", id).replace("Why two?", words)).collect();
    let with = |threads: &[&str]| std::fs::write(host.0.join("page"), format!(r#"{start}"reviewThreads":{{"nodes":[{}]}},"comments":{{"nodes":[]}},"reviews"{end}"#, threads.join(","))).unwrap();
    let refresh = |app: &mut App| {
        app.click("pr more");
        app.ask("context-choose Refresh");
    };
    with(&[thread, &others[0], &others[1]]);
    refresh(&mut app);
    see(&mut app, "\npr reply-2 ");
    // From here GitHub answers a second late, as it does when the page looks
    // by itself: the reply is begun meanwhile.
    std::fs::write(host.0.join("slow"), "").unwrap();
    with(&[&others[0], &others[1]]);
    refresh(&mut app);
    app.click("pr reply-1");
    app.ask("paste Three is");
    see(&mut app, " focus text Three is\n");
    until(|| !app.scene().contains("\npr reply-2 "));
    app.ask("commit  one too many.");
    until(|| app.scene().lines().any(|line| line.starts_with("pr reply-0 ") && line.ends_with(" focus text Three is one too many.")));
    app.ask(COMMAND_RETURN);
    until(|| writes(&host).contains("addPullRequestReviewThreadReply"));
    let sent = writes(&host);
    assert!(sent.contains(r#""pullRequestReviewThreadId":"PRRT_2""#) && sent.contains("Three is one too many."), "{sent}");
    // Its thread gone too, the keys go to no other.
    until(|| app.scene().lines().any(|line| line.starts_with("pr reply-0 ") && line.ends_with(" text ")));
    with(&[&others[1]]);
    refresh(&mut app);
    app.click("pr reply-0");
    until(|| !app.scene().contains("\npr reply-1 "));
    app.ask("commit to nobody");
    assert!(!app.scene().contains("to nobody"), "{}", app.scene());
}

/// A workspace renamed from its row with a page beside the Sidebar: what is
/// typed is its name, no task and no search, and Return starts nothing.
#[test]
fn a_name_written_in_the_sidebar_is_the_rows_whatever_page_stands_beside_it() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["projects", "create", first_workspace(&host.ok(&["projects", "list"])), "Search"]);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("local.Search").is_some());
    let rename = |app: &mut App, from: &str, to: &str| {
        app.menu_of(&format!("workspace local.{from}"));
        app.choose("Rename…");
        see(app, "\nrename card ");
        app.ask(&format!("commit {to}"));
        send_key(app, 0x24, 0);
        until(|| app.row(&format!("local.{to}")).is_some() && app.row(&format!("local.{from}")).is_none());
        let scene = app.scene();
        assert_eq!(scene.lines().filter(|line| line.starts_with("workspace local.")).count(), 2, "{scene}");
    };
    app.ask("command 81");
    see(&mut app, "\nnew-workspace page ");
    app.ask("commit Fix the build");
    rename(&mut app, "Search", "Harbor");
    app.ask("command 81");
    until(|| app.scene().lines().any(|line| line.starts_with("new-words field ") && line.ends_with(" text Fix the build")));
    for (command, page, from, to) in [(400, "\ntasks ", "Harbor", "Tide"), (121, "\npulls ", "Tide", "Delta")] {
        app.ask(&format!("command {command}"));
        see(&mut app, page);
        rename(&mut app, from, to);
    }
    // A pull request in its tab stays in front, with the reply begun on it.
    see(&mut app, " View #128\n");
    app.click("ship pull");
    see(&mut app, "\npr check-0 ");
    rename(&mut app, "Delta", "Quay");
    assert!(app.scene().contains("\npr check-0 "), "{}", app.scene());
}

/// New work or a tab from a row's menu comes in front of the page that was
/// open, and what is typed is its own.
#[test]
fn what_a_rows_menu_opens_comes_in_front_of_the_page_that_was_open() {
    let host = Client::new();
    install_in(&host, "gh", GH);
    at_github(&host);
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(host.0.join("Orbit")).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["projects", "create", first_workspace(&host.ok(&["projects", "list"])), "Search"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("local.Search").is_some());
    let from_the_menu = |app: &mut App, item: &str| {
        app.menu_of("workspace local.Search");
        app.choose(item);
    };
    let mut words = String::new();
    for (command, page) in [(400, "\ntasks "), (121, "\npulls ")] {
        app.ask(&format!("command {command}"));
        see(&mut app, page);
        from_the_menu(&mut app, "New Workspace from Here…");
        see(&mut app, "\nnew-workspace page ");
        assert!(!app.scene().contains(page), "{page:?} stays: {}", app.scene());
        app.ask("commit Harbor");
        words += "Harbor";
        until(|| app.scene().lines().any(|line| line.starts_with("new-words field ") && line.ends_with(&format!(" text {words}"))));
        app.ask(&format!("command {command}"));
        see(&mut app, page);
        from_the_menu(&mut app, "New Tab");
        until(|| !app.scene().contains(page) && app.row("local.Search").is_some_and(|row| row.front));
    }
    app.ask("command 81");
    see(&mut app, "\nnew-workspace page ");
    from_the_menu(&mut app, "New Tab");
    until(|| !app.scene().contains("\nnew-workspace page "));
    app.ask("command 81");
    until(|| app.scene().lines().any(|line| line.starts_with("new-words field ") && line.ends_with(&format!(" text {words}"))));
}

/// The Pull Requests page with Orbit's two open pull requests read.
pub(super) fn pulls_of_orbit(host: &Client) -> App {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
    git(&folder, &host.0, &["init", "-q"]);
    git(&folder, &host.0, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    install_in(host, "gh", LIST_GH);
    let rows = [pull_json(128, "Draw less", "alex", "FAILURE", "CHANGES_REQUESTED", false), pull_json(119, "Bump the renderer", "sam", "SUCCESS", "REVIEW_REQUIRED", true)];
    let list = format!(
        r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","pullRequests":{{"totalCount":2,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{}]}}}}}}}}"#,
        rows.join(",")
    );
    std::fs::write(host.0.join("list"), list).unwrap();
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1736 1133");
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.ask("command 121");
    see(&mut app, "\npulls row #128 ");
    app
}

/// The pull requests of both computers are on one page, whichever is in
/// front: one of a repository that both have is there once, one of the other
/// alone says where it is. It opens there, and a workspace on its branch is
/// asked of that computer.
#[test]
fn the_pull_requests_of_every_connected_computer_are_on_one_page() {
    let pair = Pair::new();
    let project = |host: &Client, name: &str| {
        let folder = host.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        git(&folder, &host.0, &["init", "-q"]);
        git(&folder, &host.0, &["remote", "add", "origin", &format!("git@github.com:team/{name}.git")]);
        let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    let list = |name: &str, rows: &[String]| {
        let repository = format!(r#""nameWithOwner":"team/{name}","pullRequests":{{"totalCount":{},"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{}]}}"#, rows.len(), rows.join(","));
        format!(r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{{repository}}}}}}}"#)
    };
    let orbit = list("Orbit", &[pull_json(128, "Draw less", "alex", "FAILURE", "CHANGES_REQUESTED", false), pull_json(119, "Bump the renderer", "sam", "SUCCESS", "REVIEW_REQUIRED", true)]);
    let atlas = list("Atlas", &[pull_json(7, "Maps load at once", "sam", "SUCCESS", "REVIEW_REQUIRED", true).replace("/team/Orbit/", "/team/Atlas/")]);
    for host in [&pair.here, &pair.there] {
        std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
        std::fs::write(host.0.join("list"), &orbit).unwrap();
        std::fs::write(host.0.join("list-of-atlas"), &atlas).unwrap();
        let gh = LIST_GH.replacen("    *'pullRequests(states:'*", "    *'pullRequests(states:'*Atlas*) cat \"$HOME/list-of-atlas\" ;;\n    *Atlas*'pullRequests(states:'*) cat \"$HOME/list-of-atlas\" ;;\n    *'pullRequests(states:'*", 1);
        for place in ["gh", ".local/bin/gh"] {
            install_in(host, place, &gh);
        }
    }
    project(&pair.here, "Orbit");
    project(&pair.there, "Orbit");
    project(&pair.there, "Atlas");
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1736 1133");
    app.ask("focus in");
    until(|| app.row("local.Orbit").is_some() && app.row("studio.Atlas").is_some());
    app.back_to("local.Orbit");
    app.ask("command 121");
    let row = |app: &mut App, number: u32| app.scene().lines().find(|line| line.starts_with(&format!("pulls row #{number} "))).map(str::to_owned);
    until(|| row(&mut app, 7).is_some() && row(&mut app, 128).is_some() && !app.scene().contains(" reading\n"));
    let scene = app.scene();
    assert_eq!(scene.lines().filter(|line| line.starts_with("pulls row ")).count(), 3, "{scene}");
    assert!(row(&mut app, 7).unwrap().contains(" | studio · Atlas") && !row(&mut app, 128).unwrap().contains("studio"), "{scene}");
    // The workspace is asked of the computer that has the project.
    offered_a_workspace(&mut app, 7);
    app.click("pulls start-go");
    see(&mut app, " | topic-7 is not among the project's branches on GitHub.");
    app.click("pulls start-cancel");
    assert!(app.scene().contains("active-computer local "), "{}", app.scene());
    app.click("pulls action Open");
    see(&mut app, "active-computer studio ");
    see(&mut app, "\npr page ");
    until(|| !app.scene().contains("\npulls page "));
    // From there the same list, and this computer's say where they are.
    app.ask("command 121");
    until(|| row(&mut app, 7).is_some() && row(&mut app, 119).is_some());
    assert_eq!(app.scene().lines().filter(|line| line.starts_with("pulls row ")).count(), 3, "{}", app.scene());
}

/// The list read anew, with most of it merged by others meanwhile: what is
/// left stands where one looks, also with the list scrolled to its end.
#[test]
fn the_pull_requests_that_are_left_stand_in_sight_as_the_list_gets_short() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    let few = std::fs::read_to_string(host.0.join("list")).unwrap();
    let rows: Vec<String> = (200..240).map(|n| pull_json(n, "One of many", "sam", "SUCCESS", "REVIEW_REQUIRED", true)).collect();
    let many = few.replacen(r#""nodes":["#, &format!(r#""nodes":[{},"#, rows.join(",")), 1);
    std::fs::write(host.0.join("list"), many).unwrap();
    app.click("pulls button Refresh");
    see(&mut app, "\npulls row #200 ");
    let [x, y, ..] = rect_of(&app.scene(), "pulls row #200 ");
    app.ask(&format!("wheel {} {} -9000", x + 40, y + 10));
    until(|| !app.scene().contains("\npulls row #200 "));
    std::fs::write(host.0.join("list"), few).unwrap();
    app.click("pulls button Refresh");
    see(&mut app, "\npulls row #128 ");
    see(&mut app, "\npulls row #119 ");
}

/// What Show More put to the list stays as it is read anew, and is read
/// anew with it; a page GitHub did not give can be asked for again.
#[test]
fn pull_requests_loaded_by_show_more_stay_as_the_list_is_read_anew() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    let (list, two) = (host.0.join("list"), host.0.join("two"));
    let first = std::fs::read_to_string(&list).unwrap().replace(r#""totalCount":2,"pageInfo":{"hasNextPage":false,"endCursor":null}"#, r#""totalCount":3,"pageInfo":{"hasNextPage":true,"endCursor":"two"}"#);
    assert!(first.contains(r#""endCursor":"two""#), "{first}");
    let second = |title: &str| {
        let row = pull_json(77, title, "sam", "SUCCESS", "REVIEW_REQUIRED", true);
        format!(r#"{{"data":{{"viewer":{{"login":"alex"}},"repository":{{"nameWithOwner":"team/Orbit","pullRequests":{{"totalCount":3,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{row}]}}}}}}}}"#)
    };
    install_in(&host, "gh", &LIST_GH.replacen("    *'pullRequests(states:'*", "    *'pullRequests(states:'*'\"after\":\"two\"'*) cat \"$HOME/two\" ;;\n    *'pullRequests(states:'*", 1));
    std::fs::write(&list, first).unwrap();
    std::fs::write(&two, second("Third of them")).unwrap();
    app.click("pulls button Refresh");
    see(&mut app, " 2 of 3 shown | Show More\n");
    app.click("pulls more");
    see(&mut app, " Third of them | ");
    std::fs::write(&two, second("Third, renamed")).unwrap();
    app.click("pulls button Refresh");
    see(&mut app, " Third, renamed | ");
    std::fs::remove_file(&two).unwrap();
    app.click("pulls button Refresh");
    see(&mut app, " 2 of 3 shown | Show More\n");
    see(&mut app, "\npulls failed ");
    std::fs::write(&two, second("Third, renamed")).unwrap();
    app.click("pulls more");
    see(&mut app, " Third, renamed | ");
    assert!(!app.scene().contains("\npulls failed "), "{}", app.scene());
}

/// A workspace asked for on a pull request's branch and not made says why
/// where the person is by then, though the list was put away meanwhile.
#[test]
fn a_workspace_not_made_on_a_pull_requests_branch_says_why_with_the_list_gone() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    offered_a_workspace(&mut app, 119);
    app.at_once(&["click-on pulls start-go".to_owned(), "command 7".to_owned()]);
    until(|| !app.scene().contains("\npulls page "));
    see(&mut app, " #119 of Orbit: topic-119 is not among the project's branches on GitHub.");
}

/// With its sheet put away meanwhile, why is said over the page in front:
/// the list, or a pull request's. A press on the words puts them away alone.
#[test]
fn a_workspace_not_made_on_a_pull_requests_branch_says_why_over_the_page_in_front() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    let mut on = |number: u32, then: &[&str], page: &str| {
        offered_a_workspace(&mut app, number);
        // Nothing comes of it before the person has gone on.
        assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
        let held = PausedBridge(Some(core.clone()));
        for step in ["click-on pulls start-go", "click-on pulls start-cancel"].iter().chain(then) {
            app.ask(step);
        }
        see(&mut app, page);
        drop(held);
        see(&mut app, &format!(" #{number} of Orbit: topic-{number} is not among the project's branches on GitHub."));
        app.click("opening failed");
        until(|| !app.scene().contains("\nopening failed "));
        assert!(app.scene().contains(page), "{}", app.scene());
    };
    on(119, &[], "\npulls page ");
    on(128, &["click-on pulls action Open"], "\npr page ");
}

/// Presses "Start a Workspace on This Branch" of a pull request, and has it
/// open with a Terminal alone.
pub(super) fn offered_a_workspace(app: &mut App, number: u32) {
    let row = format!("pulls row #{number}");
    app.click(&row);
    until(|| app.scene().lines().any(|line| line.starts_with(&format!("{row} ")) && line.contains(" chosen ")));
    app.click("pulls action Start a Workspace on This Branch");
    see(app, "\npulls start-go ");
    app.click("pulls start-agent");
    app.choose("Terminal Only");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls start-agent ") && line.ends_with(' ')));
}

/// A right press on a pull request's row chooses it, and offers where the
/// pointer is all that its row and its page do with it. Each is done with
/// that one.
#[test]
fn a_right_press_on_a_pull_requests_row_offers_what_can_be_done_with_it() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.still();
    let (x, y) = app.center_of("pulls row #119");
    let menu = app.menu_of("pulls row #119");
    assert_eq!(menu, ["Open", "Start a Workspace on This Branch", "Review", "Add to Chat", "Copy Link", "Open on GitHub"]);
    let scene = app.scene();
    assert!(scene.contains(&format!("\nmenu shown {x} {y} ")), "{x} {y}: {scene}");
    assert!(scene.lines().any(|line| line.starts_with("pulls row #119 ") && line.contains(" chosen ")), "{scene}");
    app.choose("Copy Link");
    until(|| app.ask("pasteboard").trim() == "ok https://github.com/team/Orbit/pull/119");
    see(&mut app, "Copied");
    // Over the buttons of the row chosen too.
    assert_eq!(app.menu_of("pulls action Review"), menu);
    app.choose("Open on GitHub");
    until(|| app.ask("links").trim() == "ok https://github.com/team/Orbit/pull/119");
    assert!(app.scene().contains("\npulls page "), "{}", app.scene());
    app.menu_of("pulls row #128");
    app.choose("Start a Workspace on This Branch");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls start ") && line.ends_with(" #128 topic-128")));
    app.click("pulls start-cancel");
    until(|| !app.scene().contains("\npulls start "));
    app.menu_of("pulls row #119");
    app.choose("Open");
    until(|| !app.scene().contains("\npulls page "));
    see(&mut app, "\npull-tab ");
    assert!(app.scene().lines().any(|line| line.starts_with("pull-tab ") && line.contains("#119")), "{}", app.scene());
}

/// The button that asks for a menu does on a saved view: the right one, and
/// on a Mac the left with Control held.
#[test]
fn a_right_press_on_a_saved_view_offers_its_new_name_and_its_end() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.click("pulls picker-author");
    app.choose("sam");
    save_view(&mut app, "Sams");
    until(|| views_are(&mut app, &["Sams"]));
    app.click("pulls filter-open");
    app.still();
    let (x, y) = app.center_of("pulls view-0");
    let (button, held) = if cfg!(target_os = "macos") { (0, " 1 control") } else { (1, "") };
    app.at_once(&[format!("mouse down {button} {x} {y}{held}"), format!("mouse up {button} {x} {y}{held}")]);
    until(|| !app.menu().is_empty());
    assert_eq!(app.menu(), ["Rename…", "Delete"]);
    app.choose("Delete");
    until(|| views_are(&mut app, &[]));
}

/// What is written in each field of Pull Requests is selected and copied
/// there, by the keys and by the pointer: in a saved view's name, a new
/// workspace's, and what is searched for.
#[test]
fn every_field_of_pull_requests_is_written_in_and_copied_from() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    let write = |app: &mut App, field: &str, words: &str| {
        app.click(field);
        app.ask("select-all");
        type_keys(app, words);
        type_made(app, &host);
        let (start, end) = (format!("{field} "), format!(" {words}é"));
        until(|| app.scene().lines().any(|line| line.starts_with(&start) && line.ends_with(&end)));
        app.ask("select-all");
        assert_eq!(app.ask("copy"), format!("ok {words}é\n"));
        assert_eq!(app.dragged_over(field), [format!("{words}é"), format!("{words}é")], "{field}");
    };
    app.click("pulls picker-author");
    app.choose("sam");
    app.click("pulls button Save This View");
    see(&mut app, "\npulls view-name ");
    write(&mut app, "pulls view-name", "View");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\npulls view-name "));
    offered_a_workspace(&mut app, 119);
    write(&mut app, "pulls start-name", "Workspace");
    app.click("pulls start-cancel");
    until(|| !app.scene().contains("\npulls start "));
    write(&mut app, "pulls field Filter", "Search");
}

/// What is being made of two keys in a comment on a line shows there, and
/// what an input method offers for it stands at that line: not at the
/// Terminal behind the page.
#[test]
fn a_letter_made_of_two_keys_is_typed_in_a_lines_comment() {
    let host = Client::new();
    std::fs::write(host.0.join("diff"), "diff --git a/draw.rs b/draw.rs\nindex 5626abf..f719efd 100644\n--- a/draw.rs\n+++ b/draw.rs\n@@ -1 +1,3 @@\n-one\n+two\n+three\n+four\n").unwrap();
    let mut app = talked_about(&host, &[]);
    app.click("pr tab-files");
    see(&mut app, "\nchange-line 3 ");
    app.menu_of("change-line 3");
    app.choose("Comment…");
    see(&mut app, "\npr-files field ");
    type_keys(&mut app, "Caf");
    type_made(&mut app, &host);
    see(&mut app, " text Café\n");
}

/// A press in the name of a new workspace, and in that of a saved view,
/// puts the caret where it falls.
#[test]
fn a_press_in_a_name_on_the_pull_requests_page_puts_the_caret_there() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    let press_its_start = |app: &mut App, name: &str| {
        app.still();
        let [x, y, _, high] = rect_of(&app.scene(), &format!("{name} "));
        let (x, y) = (x + 6, y + high / 2);
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
    };
    offered_a_workspace(&mut app, 119);
    press_its_start(&mut app, "pulls start-name");
    app.ask("commit My ");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls start-name ") && line.ends_with(" My Review: Bump the renderer")));
    app.click("pulls start-cancel");
    until(|| !app.scene().contains("\npulls start "));
    app.click("pulls picker-author");
    app.choose("sam");
    app.click("pulls button Save This View");
    see(&mut app, "\npulls view-name ");
    press_its_start(&mut app, "pulls view-name");
    app.ask("commit My ");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls view-name ") && line.ends_with(" My sam")));
}

/// Puts Orbit's GitHub in a folder, where it has both branches.
pub(super) fn with_its_branch(host: &Client) {
    let folder = host.0.join("Orbit");
    let there = host.0.join("team/Orbit.git");
    git(&folder, &host.0, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    git(&folder, &host.0, &["clone", "-q", "--bare", folder.to_str().unwrap(), there.to_str().unwrap()]);
    git(&there, &host.0, &["branch", "topic-119"]);
    git(&there, &host.0, &["branch", "topic-128"]);
    git(&folder, &host.0, &["config", "--global", &format!("url.{}.insteadOf", there.display()), "git@github.com:team/Orbit.git"]);
    git(&folder, &host.0, &["fetch", "-q", "origin"]);
}

/// A workspace started on a pull request's branch comes in front as soon as
/// it is there. Its sheet put away meanwhile, the person stays where they
/// are, and finds it in the Sidebar.
#[test]
fn a_workspace_of_a_pull_request_comes_in_front_unless_its_sheet_was_put_away() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    with_its_branch(&host);
    offered_a_workspace(&mut app, 119);
    app.click("pulls start-go");
    until(|| app.row("local.Review:_Bump_the_renderer").is_some_and(|row| row.front));
    assert!(!app.scene().contains("\npulls page "), "{}", app.scene());
    app.ask("command 121");
    see(&mut app, "\npulls row #128 ");
    offered_a_workspace(&mut app, 128);
    app.at_once(&["click-on pulls start-go".to_owned(), "click-on pulls start-cancel".to_owned()]);
    until(|| app.row("local.Draw_less").is_some());
    std::thread::sleep(std::time::Duration::from_millis(500));
    let scene = app.scene();
    assert!(scene.contains("\npulls page ") && !scene.contains("\npulls start "), "{scene}");
    assert!(app.row("local.Draw_less").is_some_and(|row| !row.front), "{scene}");
}

/// A workspace started on a pull request's branch and ready once another
/// computer is in front takes nobody to that one's Terminal of the same
/// number: it waits in the Sidebar, under its own.
#[test]
fn a_workspace_of_a_pull_request_ready_with_another_computer_in_front_opens_nothing_there() {
    let pair = Pair::new();
    let mut app = pulls_of_orbit(&pair.here);
    with_its_branch(&pair.here);
    // Its first Terminal is the second here; studio has two.
    terminal_in(&pair.there, "Harbor", "First");
    terminal_in(&pair.there, "Harbor", "Second");
    pair.there.ok(&["focus", "1"]);
    until(|| app.row("studio.Harbor").is_some());
    offered_a_workspace(&mut app, 119);
    let core = std::fs::read_to_string(pair.here.0.join("r/core.pid")).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    let held = PausedBridge(Some(core));
    app.click("pulls start-go");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls start-go ") && line.contains(" working")));
    app.menu_from("button computers");
    app.choose("studio");
    see(&mut app, "active-computer studio ");
    until(|| front(&app.scene()) == "tab 1");
    drop(held);
    until(|| pair.here.ok(&["projects", "list"]).contains("Bump the renderer"));
    until(|| app.row("local.Review:_Bump_the_renderer").is_some());
    std::thread::sleep(std::time::Duration::from_millis(500));
    let scene = app.scene();
    assert!(scene.contains("active-computer studio ") && front(&scene) == "tab 1", "{scene}");
}

/// Whether the saved views are those named, in their order.
fn views_are(app: &mut App, names: &[&str]) -> bool {
    let scene = app.scene();
    let tabs = scene.lines().filter(|line| line.starts_with("pulls view-") && !line.starts_with("pulls view-name "));
    let shown: Vec<String> = tabs.map(|line| line.rsplit(' ').next().unwrap_or_default().to_owned()).collect();
    shown == names
}

/// Whether the search over the list holds these words.
fn searched(app: &mut App, words: &str) -> bool {
    app.scene().lines().any(|line| line.strip_prefix("pulls field Filter ").and_then(|rest| rest.splitn(5, ' ').nth(4)) == Some(words))
}

/// Saves what the Pull Requests page shows as a view of this name.
fn save_view(app: &mut App, name: &str) {
    app.click("pulls button Save This View");
    see(app, "\npulls view-name ");
    app.ask("select-all");
    app.ask(&format!("commit {name}"));
    app.ask("key down 24 0 0d 0d 0d");
}

#[test]
fn a_saved_view_has_its_search_still_under_its_new_name() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.click("pulls picker-author");
    app.choose("sam");
    app.ask("commit renderer");
    until(|| searched(&mut app, "renderer"));
    save_view(&mut app, "Drawing");
    until(|| views_are(&mut app, &["Drawing"]));
    // The search let go, everything shows again.
    app.ask("key down 35 0 1b 1b 1b");
    until(|| searched(&mut app, ""));
    app.right_click("pulls view-0");
    app.choose("Rename…");
    see(&mut app, "\npulls view-name ");
    app.ask("select-all");
    app.ask("commit Renderer");
    app.ask("key down 24 0 0d 0d 0d");
    until(|| views_are(&mut app, &["Renderer"]));
    // Chosen later, it shows what it did.
    app.ask("key down 35 0 1b 1b 1b");
    until(|| searched(&mut app, ""));
    app.click("pulls view-0");
    until(|| searched(&mut app, "renderer"));
    assert!(std::fs::read_to_string(host.0.join("state/restore.pull-views")).unwrap().contains(r#""renderer""#));
}

/// A view saved, or renamed, to the name of another takes nothing of it: the
/// page says so, and the name can be written anew.
#[test]
fn a_saved_view_never_takes_the_place_of_another_with_its_name() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.click("pulls picker-author");
    app.choose("alex");
    save_view(&mut app, "Mine");
    until(|| views_are(&mut app, &["Mine"]));
    app.click("pulls picker-author");
    app.choose("sam");
    save_view(&mut app, "Mine");
    see(&mut app, "A view is named “Mine” already: give this one another name.");
    assert!(app.scene().contains("\npulls view-name ") && views_are(&mut app, &["Mine"]), "{}", app.scene());
    app.ask("select-all");
    app.ask("commit Theirs");
    app.ask("key down 24 0 0d 0d 0d");
    until(|| views_are(&mut app, &["Mine", "Theirs"]));
    assert!(!app.scene().contains(" already: give this one another name."), "{}", app.scene());
    // Renamed to it, it is refused as well; Esc leaves both as they were.
    app.right_click("pulls view-1");
    app.choose("Rename…");
    see(&mut app, "\npulls view-name ");
    app.ask("select-all");
    app.ask("commit Mine");
    app.ask("key down 24 0 0d 0d 0d");
    see(&mut app, "A view is named “Mine” already: give this one another name.");
    app.ask("key down 35 0 1b 1b 1b");
    until(|| views_are(&mut app, &["Mine", "Theirs"]));
    assert!(!app.scene().contains(" already: give this one another name."), "{}", app.scene());
    let kept = std::fs::read_to_string(host.0.join("state/restore.pull-views")).unwrap();
    assert!(kept.contains(r#""author":"alex""#) && kept.contains(r#""author":"sam""#), "{kept}");
}

/// Rename… on a saved view, then Esc or Cancel, leaves it as it was, in
/// its place; and kept, also where another view is deleted meanwhile.
#[test]
fn a_saved_view_renamed_and_then_cancelled_stays_as_it_was() {
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    // alex's, and alex's of Orbit, saved, each under the name it is
    // offered.
    app.click("pulls picker-author");
    app.choose("alex");
    app.click("pulls button Save This View");
    see(&mut app, "\npulls view-name ");
    app.ask("key down 24 0 0d 0d 0d");
    until(|| views_are(&mut app, &["alex"]));
    app.click("pulls picker-project");
    app.choose("Orbit");
    app.click("pulls button Save This View");
    see(&mut app, "\npulls view-name ");
    app.ask("key down 24 0 0d 0d 0d");
    until(|| views_are(&mut app, &["alex", "Orbit"]));
    // Rename…, then Esc: as it was, in its place.
    app.right_click("pulls view-0");
    app.choose("Rename…");
    see(&mut app, "\npulls view-name ");
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\npulls view-name "));
    assert!(views_are(&mut app, &["alex", "Orbit"]), "{}", app.scene());
    // Rename…, Orbit deleted meanwhile, then Cancel: alex's as it was, on
    // the page and in the file.
    app.right_click("pulls view-0");
    app.choose("Rename…");
    see(&mut app, "\npulls view-name ");
    until(|| views_are(&mut app, &["Orbit"]));
    app.right_click("pulls view-0");
    app.choose("Delete");
    until(|| views_are(&mut app, &[]));
    let kept = std::fs::read_to_string(host.0.join("state/restore.pull-views")).unwrap();
    assert!(kept.contains(r#""name":"alex""#) && !kept.contains("Orbit"), "{kept}");
    app.click("pulls button Cancel");
    until(|| views_are(&mut app, &["alex"]));
}

/// The Pull Requests page in a window opened anew, and the names of its views
/// as their file has them.
fn views_after_a_restart(host: &Client, app: App, size: &str) -> (String, String) {
    drop(app);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask(size);
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.ask("command 121");
    see(&mut app, "\npulls row #128 ");
    let shown: Vec<String> = app.scene().lines().filter(|line| line.starts_with("pulls view-")).map(str::to_owned).collect();
    (shown.join("\n"), String::from_utf8_lossy(&std::fs::read(host.0.join("state/restore.pull-views")).unwrap_or_default()).into_owned())
}

/// The field takes a name of eighty letters. So does what reads it again, also
/// where a letter is more than one byte.
#[test]
fn a_saved_view_with_a_cyrillic_name_is_there_after_a_restart() {
    const NAME: &str = "Ждут моей проверки в проектах Орбита и Атлас";
    let host = Client::new();
    let mut app = pulls_of_orbit(&host);
    app.click("pulls picker-author");
    app.choose("sam");
    save_view(&mut app, NAME);
    until(|| app.scene().lines().any(|line| line.starts_with("pulls view-0 ") && line.ends_with(NAME)));
    let (shown, kept) = views_after_a_restart(&host, app, "resize 1736 1133");
    assert!(shown.contains(NAME), "{} letters, {} bytes. Shown after a restart: {shown:?}. Its file: {kept}", NAME.chars().count(), NAME.len());
}

/// One byte of the file of the saved views is no text. What it has is not
/// written over by the next view that is saved.
#[test]
fn saved_views_that_cannot_be_read_are_not_written_over() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    let mut file = br#"{"version":1,"views":[{"name":"Waiting for me","filter":"review","search":"","project":null,"label":null,"author":null,"sort":"oldest"},{"name":"Sams","filter":"open","search":"renderer","project":null,"label":null,"author":"sam","sort":"ready"},{"name":"X","filter":"open","search":"","sort":"ready"}]}"#.to_vec();
    let at = file.windows(4).position(|four| four == br#":"X""#).unwrap() + 2;
    file[at] = 0xff;
    std::fs::write(host.0.join("state/restore.pull-views"), file).unwrap();
    let mut app = pulls_of_orbit(&host);
    let before: Vec<String> = app.scene().lines().filter(|line| line.starts_with("pulls view-")).map(str::to_owned).collect();
    app.click("pulls picker-author");
    app.choose("sam");
    save_view(&mut app, "New");
    until(|| app.scene().lines().any(|line| line.starts_with("pulls view-") && line.ends_with(" New")));
    let (shown, kept) = views_after_a_restart(&host, app, "resize 1736 1133");
    assert!(kept.contains("Waiting for me") && kept.contains("Sams"), "shown with the bad byte: {before:?}; after one more was saved: {shown:?}; the file: {kept}");
}

/// The page takes one more view whatever their number. So does what reads
/// them again.
#[test]
fn a_thirty_first_saved_view_is_there_after_a_restart() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("state")).unwrap();
    // Each has its tab in a window as wide as that.
    const WIDE: &str = "resize 3800 1133";
    let views: Vec<String> = (1..=30).map(|n| format!(r#"{{"name":"{n}","filter":"open","search":"w{n}","project":null,"label":null,"author":null,"sort":"ready"}}"#)).collect();
    std::fs::write(host.0.join("state/restore.pull-views"), format!(r#"{{"version":1,"views":[{}]}}"#, views.join(","))).unwrap();
    let mut app = pulls_of_orbit(&host);
    app.ask(WIDE);
    see(&mut app, "\npulls picker-author ");
    app.click("pulls picker-author");
    app.choose("sam");
    save_view(&mut app, "One more");
    until(|| String::from_utf8_lossy(&std::fs::read(host.0.join("state/restore.pull-views")).unwrap_or_default()).contains("One more"));
    let here = app.scene().lines().filter(|line| line.starts_with("pulls view-")).count();
    let (shown, kept) = views_after_a_restart(&host, app, WIDE);
    assert!(shown.contains("One more"), "{here} views on the page before, {} after a restart, {} in the file", shown.lines().count(), kept.matches("\"name\"").count());
}
