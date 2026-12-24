//! The watcher of pull requests looks in a process of its own: what GitHub
//! answers can end that process, never the Core.
use super::*;

/// GitHub CLI as a broken connection or a broken GitHub would answer: JSON
/// cut short, nothing at all, a line of 200 KB, one after the other, or the
/// one that `answer` names. Who asked is written down with what it got.
const RUBBISH_GH: &str = r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
cat > /dev/null
n=$(cat "$HOME/looks" 2>/dev/null || echo 0)
n=$((n + 1))
echo "$n" > "$HOME/looks"
mode=$((n % 3))
[ -f "$HOME/answer" ] && mode=$(cat "$HOME/answer")
echo "$PPID $mode" >> "$HOME/answered"
case $mode in
    1) printf '{"data":{"repository":{"pullRequest":{"id":"PR_1","number":12,"title":"Sea' ;;
    2) ;;
    0) head -c 200000 /dev/zero | tr '\000' '{' ;;
esac
"#;

/// A workspace of `host` on a branch at GitHub, whose pull request was seen
/// before with the eye open, and a Terminal there: the Core that `program`
/// starts here looks at it every second. Its id, and the note of what was
/// seen.
fn looked_at(host: &Host, program: &std::path::Path) -> (String, PathBuf) {
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git(&folder, &["switch", "-c", "topic"]);
    host.install("bin/gh", RUBBISH_GH);
    let like = host.command(&["projects", "add", folder.to_str().unwrap()]);
    let mut add = Command::new(program);
    add.args(like.get_args()).current_dir(&host.0).env_clear().envs(like.get_envs().filter_map(|(name, value)| Some((name, value?))));
    let added = add.env("MOONSHIP_PULL_WATCH", "1").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let id = field(std::str::from_utf8(&added.stdout).unwrap(), "id").to_owned();
    // A look with an answer would write it anew.
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    std::fs::write(&note, SEEN).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    // A workspace is looked at while it has a Terminal.
    host.ok(&["projects", "open", &id]);
    (id, note)
}

/// What was seen before.
const SEEN: &str = r#"{"version":1,"repo":"team/Orbit","branch":"topic","number":12,"title":"Search","url":"https://github.com/team/Orbit/pull/12","state":"open","checks":"failing","failed":["CI / test"],"conflict":false,"review":"","open":0,"head":"abc","said":[],"seen":1,"watch":true,"told":[],"event":3,"what":"failing","news":"","streak":0}"#;

/// How often `RUBBISH_GH` was asked.
fn looks(host: &Host) -> u32 {
    std::fs::read_to_string(host.0.join("looks")).ok().and_then(|n| n.trim().parse().ok()).unwrap_or(0)
}

/// Waits until it was asked `times` times.
#[track_caller]
fn looked(host: &Host, times: u32) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(40);
    while looks(host) < times {
        assert!(std::time::Instant::now() < end, "the watcher asked GitHub {} times", looks(host));
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[test]
fn rubbish_from_github_leaves_the_core_answering_and_the_note_as_it_was() {
    let host = Host::new();
    let (id, note) = looked_at(&host, std::path::Path::new(env!("CARGO_BIN_EXE_moonship")));
    // The Core that ran then runs after: one its Keeper started anew would
    // answer as well, with every client cut off meanwhile.
    let core = || std::fs::read_to_string(host.0.join("r/core.pid")).unwrap();
    let running = core();
    looked(&host, 4);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(core(), running);
    assert!(list.contains(&id), "{list}");
    assert_eq!(std::fs::read_to_string(&note).unwrap(), SEEN);
    let pulls = host.ok(&["projects", "pulls"]);
    assert!(pulls.contains(r#""number":12"#), "{pulls}");
    // A look of its own against each answer ends with a code, never by a
    // signal: one that died so every two minutes would leave a crash
    // report on the computer each time.
    for mode in ["1", "2", "0"] {
        std::fs::write(host.0.join("answer"), mode).unwrap();
        let mut look = host.command(&["projects", "pull-watch", "--once"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        let pid = look.id();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let status = loop {
            if let Some(status) = look.try_wait().unwrap() {
                break status;
            }
            if std::time::Instant::now() > end {
                let _ = look.kill();
                panic!("the look of answer {mode} did not end");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        };
        assert!(status.code().is_some(), "the look of answer {mode} ended by {status:?}");
        let answered = std::fs::read_to_string(host.0.join("answered")).unwrap();
        assert!(answered.lines().any(|line| line == format!("{pid} {mode}")), "the look {pid} never asked GitHub: {answered}");
    }
    assert_eq!(std::fs::read_to_string(&note).unwrap(), SEEN);
}

/// An update on Linux puts another folder where the Core's program lies and
/// deletes that one: until the Core goes over to the new version, its looks
/// are that one's.
#[cfg(target_os = "linux")]
#[test]
fn a_core_of_before_an_update_goes_on_looking() {
    let host = Host::new();
    let (installed, new, old) = (host.0.join("installed"), host.0.join("new"), host.0.join("old"));
    for folder in [&installed, &new] {
        std::fs::create_dir(folder).unwrap();
        let (ours, there) = (env!("CARGO_BIN_EXE_moonship"), folder.join("moonship"));
        std::fs::hard_link(ours, &there).or_else(|_| std::fs::copy(ours, &there).map(drop)).unwrap();
    }
    looked_at(&host, &installed.join("moonship"));
    looked(&host, 1);
    std::fs::rename(&installed, &old).unwrap();
    std::fs::rename(&new, &installed).unwrap();
    std::fs::remove_dir_all(&old).unwrap();
    // One may have begun before.
    let before = looks(&host);
    looked(&host, before + 3);
}

/// What GitHub answers for pull request #12: a check that failed, whose log
/// the watcher reads before it tells.
const FAILING_PAGE: &str = r#"{"data":{"viewer":{"login":"alex"},"repository":{"nameWithOwner":"team/Orbit","pullRequest":{"id":"PR_1","number":12,"title":"Search","url":"https://github.com/team/Orbit/pull/12","state":"OPEN","isDraft":false,"headRefName":"topic","headRefOid":"0123456789abcdef0123456789abcdef01234567","baseRefName":"main","mergeable":"MERGEABLE","commits":{"nodes":[{"commit":{"oid":"0123456789abcdef0123456789abcdef01234567","statusCheckRollup":{"state":"FAILURE","contexts":{"nodes":[{"__typename":"CheckRun","databaseId":4711,"name":"test","status":"COMPLETED","conclusion":"FAILURE","startedAt":"2026-12-19T10:00:00Z","completedAt":"2026-12-19T10:01:40Z","detailsUrl":null,"isRequired":true,"checkSuite":null}]}}}}]}}}}}"#;

/// Up to 0.41 a pull request that somebody looked at by its number was noted
/// as the one of the workspace it was opened from: of a proposal by someone
/// else to the project came the news that it conflicts, after every push.
#[test]
fn a_pull_request_of_another_branch_is_no_news_of_the_workspace() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    let id = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").to_owned();
    // What `main` has at GitHub, asked by the branch, and #12 by its number.
    let conflicts = FAILING_PAGE.replace("MERGEABLE", "CONFLICTING");
    host.install(
        "bin/gh",
        &format!(
            r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
case "$(cat)" in
    *'"branch":'*) echo branch >> "$HOME/calls"; cat "$HOME/branch" ;;
    *'"number":12'*) echo page >> "$HOME/calls"; printf '%s' '{conflicts}' ;;
esac
"#
        ),
    );
    std::fs::write(host.0.join("branch"), r#"{"data":{"repository":{"pullRequests":{"nodes":[]}}}}"#).unwrap();
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    let noted = |state: &str| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(note.parent().unwrap()).unwrap();
        std::fs::write(&note, format!(r#"{{"version":1,"repo":"team/Orbit","branch":"main","number":12,"title":"Search","url":"https://github.com/team/Orbit/pull/12","state":"{state}","checks":"","failed":[],"conflict":false,"review":"","open":0,"head":"","said":[],"seen":1,"watch":false,"told":[],"event":22,"what":"conflict","news":"","streak":0}}"#)).unwrap();
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    // While it is open, and one that is over, which is asked for once.
    for state in ["open", "merged"] {
        noted(state);
        assert!(host.ok(&["projects", "pulls"]).contains(r#""number":12"#));
        host.ok(&["projects", "pull-watch", "--once"]);
        assert!(!note.exists(), "{state}: {}", std::fs::read_to_string(&note).unwrap());
        assert_eq!(host.ok(&["projects", "pulls"]).trim(), r#"{"version":1,"pulls":[]}"#);
        let bell = host.ok(&["notifications"]);
        assert!(!bell.contains("conflicts"), "{state}: {bell}");
    }
    // The person may look at it here: it is shown, and nothing is noted.
    let page = host.ok(&["projects", "pull-page", &id, "12"]);
    assert!(page.contains(r#""number":12"#) && page.contains(r#""mergeable":"no""#) && !page.contains(r#""watch""#), "{page}");
    assert!(!note.exists());
    // Also where the note of before is there still, as until the first look.
    noted("open");
    let page = host.ok(&["projects", "pull-page", &id, "12"]);
    assert!(page.contains(r#""number":12"#) && !page.contains(r#""watch""#) && !note.exists(), "{page}");
    // One of its own branch is noted, and what comes of it is told.
    git(&folder, &["switch", "-qc", "topic"]);
    std::fs::write(host.0.join("branch"), r#"{"data":{"repository":{"pullRequests":{"nodes":[{"number":12,"state":"OPEN","isCrossRepository":false,"headRefName":"topic"}]}}}}"#).unwrap();
    host.ok(&["projects", "pull-watch", "--once"]);
    let own = std::fs::read_to_string(&note).unwrap();
    assert!(own.contains(r#""branch":"topic""#) && own.contains(r#""conflict":true"#), "{own}");
}

/// The person closes the eye while the watcher reads a failed check's log:
/// the agent is not told, and the eye stays closed.
#[test]
fn an_eye_closed_during_a_look_tells_nothing_and_stays_closed() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git(&folder, &["switch", "-c", "topic"]);
    // The workspace's Terminal says it holds an idle agent.
    write_lab_program(
        &host.lab().join("shell/sh"),
        "#!/bin/sh\n[ -t 1 ] && printf '\\033]7501;state=idle:app=test-agent\\007'\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n",
    );
    let added = host.command(&["projects", "add", folder.to_str().unwrap()]).env("MOONSHIP_PULL_WATCH", "1").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let id = field(std::str::from_utf8(&added.stdout).unwrap(), "id").to_owned();
    host.install(
        "bin/gh",
        &format!(
            r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
case "$*" in
    *graphql*) cat > /dev/null; echo page >> "$HOME/calls"; printf '%s' '{FAILING_PAGE}' ;;
    *jobs/4711/logs*) echo log >> "$HOME/calls"; /usr/bin/env -i HOME='{dir}' PATH='{dir}/bin:/usr/bin:/bin' TMPDIR='{dir}' MOONSHIP_RUNTIME_DIR='{dir}/r' MOONSHIP_RESTORE='{dir}/state/restore' MOONSHIP_SETTINGS='{dir}/config/settings' '{bin}' projects pull-watch {id} off > '{dir}/off' 2>&1; echo 'error: the test failed' ;;
    *) echo '{{}}' ;;
esac
"#,
            bin = env!("CARGO_BIN_EXE_moonship"),
            // GitHub CLI runs with no variable of Moonship's: the person's
            // own Core is never asked.
            dir = host.0.display()
        ),
    );
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    std::fs::write(&note, r#"{"version":1,"repo":"team/Orbit","branch":"topic","number":12,"title":"Search","url":"https://github.com/team/Orbit/pull/12","state":"open","checks":"passing","failed":[],"conflict":false,"review":"","open":0,"head":"0123456789abcdef0123456789abcdef01234567","said":[],"seen":1,"watch":true,"told":[],"event":0,"what":"","news":"","streak":0}"#).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    host.ok(&["projects", "open", &id]);
    // The look that read the log is over once the next one asks for the page.
    let calls = || std::fs::read_to_string(host.0.join("calls")).unwrap_or_default();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !calls().split_once("log\n").is_some_and(|(_, after)| after.contains("page")) {
        assert!(std::time::Instant::now() < end, "the watcher asked GitHub for: {:?}", calls());
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(std::fs::read_to_string(host.0.join("off")).unwrap().trim(), r#"{"version":1,"watch":false,"tell":"off","own":true}"#);
    let after = std::fs::read_to_string(&note).unwrap();
    // Nothing was told, and nothing was tried: a try where no chat is
    // would be noted as untold and missed.
    assert!(after.contains(r#""watch":false"#) && after.contains(r#""told":[]"#), "{after}");
    assert!(after.contains(r#""untold":"""#) && after.contains(r#""missed":[]"#), "{after}");
    assert!(after.contains(r#""checks":"failing""#), "the look was noted: {after}");
    // And what it saw is in the bell's list of the computer, which every
    // window rings.
    let bell = host.ok(&["notifications"]);
    assert!(bell.contains("Checks failed"), "{bell}");
}

/// A turn of the agent's chat begins while the watcher reads a failed
/// check's log, as when the person sends something meanwhile: what the
/// watcher tells waits in the conversation under its own name, where the
/// person sees it, nothing goes into the turn under way, and the page holds
/// no note of it. The words go once the turn is over.
#[test]
fn what_the_watcher_tells_during_a_turn_waits_in_the_conversation_and_nothing_is_steered_into_it() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git(&folder, &["switch", "-c", "topic"]);
    // Claude Code's stand-in, whose own record trusts the repository.
    host.install("bin/claude", include_str!("../chat/claude.pl"));
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, folder.display())).unwrap();
    // The test looks by itself: the Core's clock does not.
    let added = host.command(&["projects", "add", folder.to_str().unwrap()]).env("MOONSHIP_PULL_WATCH", "off").output().unwrap();
    assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
    let id = field(std::str::from_utf8(&added.stdout).unwrap(), "id").to_owned();
    // The workspace's Terminal holds a chat with Claude Code.
    let opened = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--agent", "claude"]).current_dir(&folder).output().unwrap();
    let terminal = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""terminals":[{terminal}]"#)), "{}", host.ok(&["projects", "list"]));
    let read = || String::from_utf8_lossy(&host.run(&["chat", "read", &terminal, "--json"]).stdout).into_owned();
    // The watcher tells an agent that is free: once the chat has started
    // Claude Code, it is idle.
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !host.ok(&["status"]).contains(&format!("{terminal}\tidle\t")) {
        assert!(std::time::Instant::now() < end, "{}\n{}", host.ok(&["status"]), host.ok(&["read", &terminal]));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    // GitHub CLI, asked for the log, has the person's words start a turn
    // that goes on until something is sent into it.
    host.install(
        "bin/gh",
        &format!(
            r#"#!/bin/sh
[ "$1 $2" = "auth status" ] && exit 0
case "$*" in
    *graphql*) cat > /dev/null; printf '%s' '{FAILING_PAGE}' ;;
    *jobs/4711/logs*)
        if [ ! -f "$HOME/turned" ]; then
            : > "$HOME/turned"
            /usr/bin/env -i HOME='{dir}' PATH='{dir}/bin:/usr/bin:/bin' TMPDIR='{dir}' MOONSHIP_RUNTIME_DIR='{dir}/r' MOONSHIP_RESTORE='{dir}/state/restore' MOONSHIP_SETTINGS='{dir}/config/settings' '{bin}' chat send {terminal} 'wait for me' > "$HOME/turned" 2>&1
            i=0; until grep -q '^turn wait for me' "$HOME/claude.log" 2>/dev/null || [ $i -ge 100 ]; do sleep 0.1; i=$((i + 1)); done
        fi
        echo 'error: the test failed' ;;
    *) echo '{{}}' ;;
esac
"#,
            bin = env!("CARGO_BIN_EXE_moonship"),
            dir = host.0.display()
        ),
    );
    let note = host.0.join(format!("state/restore.projects.{id}.pull"));
    std::fs::create_dir_all(note.parent().unwrap()).unwrap();
    std::fs::write(&note, r#"{"version":1,"repo":"team/Orbit","branch":"topic","number":12,"title":"Search","url":"https://github.com/team/Orbit/pull/12","state":"open","checks":"passing","failed":[],"conflict":false,"review":"","open":0,"head":"0123456789abcdef0123456789abcdef01234567","said":[],"seen":1,"watch":true,"told":[],"event":0,"what":"","news":"","streak":0}"#).unwrap();
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let mut look = host.command(&["projects", "pull-watch", "--once"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while look.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > end {
            let _ = look.kill();
            panic!("the look did not end");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    let turned = std::fs::read_to_string(host.0.join("turned")).unwrap_or_else(|_| "the log was never asked for".into());
    assert!(log().contains("turn wait for me"), "{turned}\n{}\n{}", host.ok(&["status"]), log());
    // The words wait in the conversation, under the watcher's name.
    let items = read();
    let words = items.lines().find(|l| l.contains("Checks failed on pull request #12 (\u{201c}Search\u{201d})")).unwrap_or_else(|| panic!("{items}"));
    assert!(words.contains(r#""by":"Pull requests""#) && words.contains(r#""state":"waiting""#), "{words}");
    // Nothing went into the turn under way.
    assert!(!log().contains("steer") && !log().contains("Checks failed"), "{}", log());
    // Told, as words in the conversation are: no note on the page, which
    // would hand them over again, and no notification that the agent was
    // not told.
    let after = std::fs::read_to_string(&note).unwrap();
    assert!(after.contains(r#""told":["checks:0123456789abcdef0123456789abcdef01234567:"#) && after.contains(r#""untold":"""#), "{after}");
    assert!(after.contains(r#""missed":[]"#), "{after}");
    let page = host.ok(&["projects", "pulls"]);
    assert!(!page.contains("Waiting in") && !page.contains("not told"), "{page}");
    assert!(!host.ok(&["notifications"]).contains("not told"));
    // Words sent into the turn end it; the watcher's go after it.
    host.ok(&["chat", "send", &terminal, "now go on"]);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !log().contains("turn Pull request #12: ") {
        assert!(std::time::Instant::now() < end, "{}\n{}", log(), read());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let log = log();
    assert!(log.find("steer now now go on").is_some_and(|steer| log.find("turn Pull request #12: ").is_some_and(|turn| steer < turn)), "{log}");
}
