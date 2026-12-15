use super::*;

#[test]
fn a_link_belongs_only_to_the_origin_and_moving_its_card_never_contacts_github() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    host.install("bin/gh", "#!/bin/sh\necho unexpected >> \"$HOME/network\"\nexit 1\n");
    let card = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let id = field(&card, "id");
    for invalid in [
        "other/Orbit#5",
        "team/Orbit#0",
        "team/Orbit#-1",
        "team/Orbit#5?x",
        "#5",
        "https://github.com/team/Orbit/issues/5",
    ] {
        assert!(!host.run(&["projects", "link", id, invalid]).status.success(), "{invalid}");
    }
    let linked = host.ok(&["projects", "link", id, "team/Orbit#5"]);
    assert_eq!(linked, card.replace(r#""issue":"""#, r#""issue":"team/Orbit#5""#));
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["projects", "move", id, "done"]), linked.replace("doing", "done"));
    git(&folder, &["remote", "set-url", "origin", "https://github.com.example/team/Orbit.git"]);
    assert!(!host.run(&["projects", "link", id, "team/Orbit#6"]).status.success());
    assert_eq!(host.ok(&["projects", "link", id, ""]), card.replace("doing", "done"));
    assert!(!host.0.join("network").exists());
}

#[test]
fn github_tasks_come_from_the_chosen_computer_and_distinguish_issues_and_pull_requests() {
    let (there, here) = (Host::new(), Host::new());
    let (_, id) = there.with_github();
    here.install("bin/gh", "#!/bin/sh\nexit 1\n");
    here.bridge_to(&there);
    let reply = here.ok(&["--on", "studio", "projects", "github", &id]);
    assert_eq!(reply, there.ok(&["projects", "github", &id]));
    assert_eq!(
        reply,
        concat!(
            r#"{"version":1,"repo":"team/Orbit","items":["#,
            r#"{"number":5,"kind":"issue","title":"Keep the first workspace","url":"https://github.com/team/Orbit/issues/5","state":"open","author":"scout"},"#,
            r#"{"number":2,"kind":"issue","title":"Review the notes","url":"https://github.com/team/Orbit/issues/2","state":"closed","author":""},"#,
            r#"{"number":8,"kind":"pr","title":"Group worktrees","url":"https://github.com/team/Orbit/pull/8","state":"draft","author":"kaya"},"#,
            r#"{"number":4,"kind":"pr","title":"Make cards smaller","url":"https://github.com/team/Orbit/pull/4","state":"merged","author":"kaya"}]}"#
        )
    );
}

#[test]
fn changing_a_github_issue_needs_current_scope_kind_state_and_confirmation() {
    let (there, here) = (Host::new(), Host::new());
    let (folder, id) = there.with_github();
    here.bridge_to(&there);
    let initial = there.ok(&["projects", "github", &id]);
    let change = ["--on", "studio", "projects", "github-state", &id, "team/Orbit", "issue", "5", "closed", "confirm"];
    for (part, bad) in [(9, "no"), (6, "pr"), (7, "8"), (7, "--help"), (8, "merged"), (5, "other/Repo")] {
        let mut invalid = change;
        invalid[part] = bad;
        assert!(!here.run(&invalid).status.success(), "{invalid:?}");
    }
    assert!(!here.run(&change[..9]).status.success());
    git(&folder, &["remote", "set-url", "origin", "git@github.com:other/Orbit.git"]);
    assert!(!here.run(&change).status.success());
    git(&folder, &["remote", "set-url", "origin", "git@github.com:team/Orbit.git"]);
    assert_eq!(there.ok(&["projects", "github", &id]), initial);
    assert_eq!(here.ok(&change), r#"{"version":1}"#);
    assert_eq!(there.ok(&["projects", "github", &id]), initial.replacen(r#""state":"open""#, r#""state":"closed""#, 1));
    assert!(!here.run(&change).status.success(), "stale confirmation accepted");
    there.ok(&["projects", "github-state", &id, "team/Orbit", "issue", "5", "open", "confirm"]);
    assert_eq!(there.ok(&["projects", "github", &id]), initial);
}

#[test]
fn tasks_explain_sign_in_installation_and_invalid_responses_without_leaking_provider_diagnostics() {
    let host = Host::new();
    let plain = host.ok(&["projects", "add", host.0.to_str().unwrap()]);
    assert!(host.fails(&["projects", "github", field(&plain, "id")]).contains("github.com origin"));
    let host = Host::new();
    let (_, id) = host.with_github();
    let args = ["projects", "github", &id];
    let missing = host.command(&args).env("PATH", host.0.join("empty")).output().unwrap();
    assert!(
        !missing.status.success() && String::from_utf8_lossy(&missing.stderr).contains("Install GitHub CLI"),
        "{missing:?}"
    );
    host.install("bin/gh", "#!/bin/sh\necho 'private account error' >&2\nexit 1\n");
    let error = host.fails(&args);
    assert!(error.contains("gh auth login") && !error.contains("private"));
    host.install("bin/gh", "#!/bin/sh\necho '[]'\n");
    assert_eq!(host.ok(&args), r#"{"version":1,"repo":"team/Orbit","items":[]}"#);
    for url in [
        "https://github.com.evil.test/team/Orbit/issues/5",
        "https://github.com/team/Orbit/issues/4",
        "https://github.com/team/Orbit/pull/5",
        "https://github.com/team/Orbit/issues/5",
    ] {
        let item = format!(r#"{{"number":5,"url":"{url}","state":"OPEN","title":"private title","author":null}}"#);
        host.install(
            "bin/gh",
            &format!("#!/bin/sh\nif [ \"$1\" = issue ]; then echo '[{item},{item}]'; else echo '[]'; fi\n"),
        );
        let error = host.fails(&args);
        assert!(error.contains("verify") && !error.contains("private"), "{error}");
    }
}

#[test]
fn a_slow_github_read_rechecks_the_origin_and_leaves_the_bridge_interactive() {
    use std::process::Stdio;
    let (there, here) = (Host::new(), Host::new());
    let (folder, id) = there.with_github();
    let slow = include_str!("gh").replace(
        r#""issue list")"#,
        r#""issue list")
            : > "$HOME/requested"
            while [ ! -f "$HOME/ready" ]; do sleep 0.05; done
            "#,
    );
    there.install("bin/gh", &slow);
    here.bridge_to(&there);
    there.ok(&["projects", "open", &id]);
    let pending = here
        .command(&["--on", "studio", "projects", "github", &id])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    until(|| there.0.join("requested").exists());
    here.ok(&["--on", "studio", "write", "1", "echo still-''interactive\r"]);
    until(|| here.ok(&["--on", "studio", "read", "1"]).contains("still-interactive"));
    git(&folder, &["remote", "set-url", "origin", "https://github.com/team/Elsewhere.git"]);
    std::fs::write(there.0.join("ready"), "").unwrap();
    let result = pending.wait_with_output().unwrap();
    assert!(!result.status.success() && result.stdout.is_empty());
    assert!(String::from_utf8(result.stderr).unwrap().contains("Refresh Tasks"));
}

#[test]
fn github_uses_the_hosts_credential_but_disables_prompts_pagers_and_telemetry() {
    let host = Host::new();
    let (_, id) = host.with_github();
    host.install(
        "bin/gh",
        r#"#!/bin/sh
set -eu
[ "$PWD" = / ]
[ "$GH_HOST" = github.com ]
[ "$GH_PROMPT_DISABLED" = 1 ]
[ "$GH_TELEMETRY" = 0 ]
[ "$GH_TOKEN" = fixture-value ]
[ -z "${GH_REPO-}${GH_FORCE_TTY-}${GH_DEBUG-}${GH_PAGER-}${GH_REFRESH_LOG_PATH-}" ]
[ -z "${MOONSHIP_RUNTIME_DIR-}${GIT_DIR-}${OSC7577_TOKEN-}" ]
echo "[]"
"#,
    );
    let out = host
        .command(&["projects", "github", &id])
        .env("GH_TOKEN", "fixture-value")
        .env("GH_HOST", "unexpected.test")
        .env("GH_DEBUG", "api")
        .env("GH_TELEMETRY", "log")
        .env("GH_REPO", "other/repo")
        .env("GH_FORCE_TTY", "1")
        .env("GH_PAGER", "unexpected")
        .env("GH_REFRESH_LOG_PATH", "unexpected")
        .env("GIT_DIR", "elsewhere")
        .env("OSC7577_TOKEN", "fixture")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim_end(), r#"{"version":1,"repo":"team/Orbit","items":[]}"#);
}

#[test]
fn a_bridge_bounds_parallel_github_lookups_and_keeps_the_local_board_available() {
    use std::process::Stdio;
    let (there, here) = (Host::new(), Host::new());
    let (_, id) = there.with_github();
    there.install(
        "bin/gh",
        r#"#!/bin/sh
set -eu
if [ "$1" = auth ]; then
    : > "$HOME/started.$$"
    if [ -e "$HOME/started-fifth" ]; then exit 0; fi
    while [ ! -f "$HOME/continue" ]; do sleep 0.05; done
fi
echo "[]"
"#,
    );
    here.bridge_to(&there);
    let args = ["--on", "studio", "projects", "github", &id];
    let requests: Vec<_> =
        (0..4).map(|_| here.command(&args).stderr(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap()).collect();
    until(|| {
        std::fs::read_dir(&there.0)
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with("started."))
            .count()
            == 4
    });
    std::fs::write(there.0.join("started-fifth"), "").unwrap();
    let fifth = here.run(&args);
    let moved = here.ok(&["--on", "studio", "projects", "move", &id, "review"]);
    std::fs::write(there.0.join("continue"), "").unwrap();
    for child in requests {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }
    assert!(moved.contains(r#""stage":"review""#));
    assert!(!fifth.status.success() && String::from_utf8_lossy(&fifth.stderr).contains("busy"));
    assert!(here.ok(&args).contains(r#""items":[]"#));
}

#[test]
fn losing_a_github_confirmation_never_repeats_the_write_or_prints_provider_errors() {
    let (there, here) = (Host::new(), Host::new());
    let (_, id) = there.with_github();
    let script = include_str!("gh").replace(
        r#": > "$bin/5.closed" "#,
        r#"echo closed >> "$bin/5.closed"; echo "private account diagnostic" >&2; exit 1 "#,
    );
    there.install("bin/gh", &script);
    here.bridge_to(&there);
    let args = ["--on", "studio", "projects", "github-state", &id, "team/Orbit", "issue", "5", "closed", "confirm"];
    let error = here.fails(&args);
    assert!(error.contains("Refresh GitHub") && !error.contains("private"), "{error}");
    let refreshed = here.ok(&["--on", "studio", "projects", "github", &id]);
    assert_eq!(field(&refreshed, "state"), "closed");
    here.fails(&args);
    assert_eq!(std::fs::read_to_string(there.0.join("bin/5.closed")).unwrap(), "closed\n");
}
