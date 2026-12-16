//! A saved workspace through the same Projects calls as any client.
use super::*;

#[test]
fn bridge_push_requires_the_same_destination_tip_hooks_and_workspace() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    let server = there.0.join("remote.git");
    git(&repo, &["init", "--bare", "-q", server.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", server.to_str().unwrap()]);
    git(&repo, &["branch", "private"]);
    git(&repo, &["config", "push.default", "matching"]);
    git(&repo, &["config", "remote.origin.push", "refs/heads/private"]);
    let card = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&card, "id");
    here.bridge_to(&there);
    let preview = || here.ok(&["--on", "studio", "projects", "push", id]);
    let first = preview();
    assert_eq!(first, there.ok(&["projects", "push", id]));
    assert_eq!(field(&first, "destination"), server.to_str().unwrap());
    assert_eq!(field(&first, "target"), "main");
    assert!(first.contains(r#""setUpstream":true"#));
    let refuse = |plan: &str| {
        here.fails(&["--on", "studio", "projects", "push", id, field(plan, "key")]);
        assert!(!server.join("refs/heads/main").exists());
    };
    git(&repo, &["commit", "--allow-empty", "-m", "Changed"]);
    refuse(&first);
    let second = preview();
    there.install("Orbit/.git/hooks/pre-push", "#!/bin/sh\nexit 0\n");
    refuse(&second);
    let third = preview();
    assert!(third.contains(r#""hooks":true"#));
    let other = there.0.join("other.git");
    git(&repo, &["init", "--bare", "-q", other.to_str().unwrap()]);
    git(&repo, &["config", "remote.origin.pushurl", other.to_str().unwrap()]);
    refuse(&third);
    git(&repo, &["config", "--unset", "remote.origin.pushurl"]);
    let plan = preview();
    assert_eq!(field(&plan, "key").len(), 64);
    let result = here.ok(&["--on", "studio", "projects", "push", id, field(&plan, "key")]);
    assert_eq!(field(&result, "message"), "Pushed to origin/main.");
    assert!(!server.join("refs/heads/private").exists());
    assert_eq!(std::fs::read(server.join("refs/heads/main")).unwrap(), std::fs::read(repo.join(".git/refs/heads/main")).unwrap());
    assert!(preview().contains(r#""setUpstream":false"#));
}

#[test]
fn ask_cannot_confirm_a_push_here_or_over_a_bridge() {
    let (there, here) = (Host::new(), Host::new());
    let parent = here.ok(&["open", "--", "cat"]);
    here.bridge_to(&there);
    let prepare = |host: &Host| {
        let repo = host.0.join("Shipping");
        git(&host.0, &["init", "-q", "-b", "main", "Shipping"]);
        git(&repo, &["commit", "--allow-empty", "-m", "Base"]);
        let server = host.0.join("server.git");
        git(&repo, &["init", "--bare", "-q", server.to_str().unwrap()]);
        git(&repo, &["remote", "add", "origin", server.to_str().unwrap()]);
        let list = host.ok(&["projects", "add", repo.to_str().unwrap()]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains("Shipping")).unwrap();
        let id = &row[..32];
        format!("projects push {id} {}", field(&host.ok(&["projects", "push", id]), "key"))
    };
    here.install(".config/moonship/agents/local", &format!(r#"#!/bin/sh
cat >/dev/null
unset MOONSHIP_TURN MOONSHIP_TERMINAL MOONSHIP_MODE
"$MOONSHIP_EXE" {} 2>&1
MOONSHIP_SETTINGS="$HOME/config/settings" "$MOONSHIP_EXE" --on studio {} 2>&1
echo done
"#, prepare(&here), prepare(&there)));
    let messages = here.ok(&["ask", "--parent", &parent, "local", "Check the branch"]);
    assert_eq!(messages.matches("Open Projects in the App or a shell").count(), 2, "{messages}");
    for host in [&here, &there] {
        assert!(!host.0.join("server.git/refs/heads/main").exists(), "{messages}");
    }
}

#[test]
fn commit_staged_files_on_a_saved_workspace_without_a_terminal() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    git(&repo, &["config", "user.name", "Test"]);
    git(&repo, &["config", "user.email", "test@example.invalid"]);
    let card = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&card, "id");
    here.bridge_to(&there);
    let preview = || here.ok(&["--on", "studio", "projects", "commit", id]);
    std::fs::write(repo.join("notes"), "one\n").unwrap();
    git(&repo, &["add", "notes"]);
    let first = preview();
    assert!(first.contains(r#""paths":["notes"]"#));
    std::fs::write(repo.join("notes"), "two\n").unwrap();
    git(&repo, &["add", "notes"]);
    here.fails(&["--on", "studio", "projects", "commit", id, field(&first, "key"), "Notes"]);
    let current = preview();
    std::fs::write(repo.join("notes"), "three\n").unwrap();
    let args = ["--on", "studio", "projects", "commit", id, field(&current, "key"), "Notes"];
    assert_eq!(field(&here.ok(&args), "message"), "Committed on main.");
    here.fails(&args);
    assert!(there.ok(&["layout"]).is_empty());
    git(&repo, &["diff", "--cached", "--exit-code"]);
}

#[test]
fn local_step_counts_each_path_once_and_remembers_the_chosen_start() {
    let host = Host::new();
    let main = host.repo();
    git(&main, &["remote", "add", "origin", "https://github.com/team/Orbit.git"]);
    let source = field(&host.ok(&["projects", "add", main.to_str().unwrap()]), "id").to_owned();
    host.install("bin/gh", "#!/bin/sh\ntouch \"$HOME/network\"\nexit 1\n");
    git(&main, &["switch", "-c", "release"]);
    std::fs::write(main.join("notes"), "old\n").unwrap();
    git(&main, &["add", "notes"]);
    git(&main, &["commit", "-m", "Release"]);
    git(&main, &["switch", "main"]);
    let bases = host.ok(&["projects", "bases", &source]);
    let key = bases.split_once(r#""name":"release""#).unwrap().0.rsplit_once(r#""key":""#).unwrap().1;
    host.ok(&["projects", "create", &source, "Sidebar review", "--base", &key[..64]]);
    let folder = PathBuf::from(field(&bases, "destination")).join("sidebar-review");
    let list = host.ok(&["projects", "list"]);
    let id = &list.split(r#"{"id":""#).find(|row| row.contains("Sidebar review")).unwrap()[..32];
    let read = || host.ok(&["projects", "ship", id]);
    let initial = read();
    assert_eq!(field(&initial, "branch"), "ms/sidebar-review");
    assert_eq!(field(&initial, "base"), "release");
    assert_eq!(integer(&initial, "ahead"), 0);
    assert_eq!(field(&initial, "next"), "none");
    git(&folder, &["commit", "--allow-empty", "-m", "One"]);
    let ready = read();
    assert_eq!(field(&ready, "next"), "push");
    assert_eq!(integer(&ready, "ahead"), 1);
    assert!(ready.contains(r#""published":false"#) && ready.contains(r#""refresh":true"#));
    std::fs::write(folder.join("notes"), "first\n").unwrap();
    git(&folder, &["add", "notes"]);
    std::fs::write(folder.join("notes"), "second\nthird\n").unwrap();
    std::fs::write(folder.join("new"), "one\ntwo").unwrap();
    std::fs::write(folder.join("binary"), b"a\0b\n").unwrap();
    let dirty = read();
    assert_eq!(field(&dirty, "next"), "commit");
    assert_eq!(integer(&dirty, "files"), 3);
    assert_eq!(integer(&dirty, "added"), 4);
    assert_eq!(integer(&dirty, "removed"), 1);
    assert!(!host.0.join("network").exists());
}

#[test]
fn status_explains_plain_unborn_missing_remote_busy_and_other_servers() {
    let host = Host::new();
    let plain = host.ok(&["projects", "add", "~"]);
    let id = field(&plain, "id");
    let read = || host.ok(&["projects", "ship", id]);
    assert!(field(&read(), "reason").contains("git init"));
    git(&host.0, &["init", "-q", "-b", "main"]);
    std::fs::write(host.0.join(".gitignore"), "r/\nstate/\n").unwrap();
    git(&host.0, &["add", ".gitignore"]);
    let first = read();
    assert_eq!(field(&first, "next"), "commit", "{first}");
    assert_eq!(integer(&first, "added"), 2);
    git(&host.0, &["commit", "-m", "Start"]);
    assert!(field(&read(), "reason").contains("remote"));
    git(&host.0, &["remote", "add", "origin", "https://example.invalid/team/Orbit"]);
    assert_eq!(field(&read(), "next"), "push");
    git(&host.0, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let published = read();
    assert_eq!(field(&published, "next"), "none");
    assert!(field(&published, "reason").contains("server"));
    assert!(published.contains(r#""refresh":false"#));
    std::fs::write(host.0.join(".git/MERGE_HEAD"), "busy").unwrap();
    std::fs::write(host.0.join("changes"), "work\n").unwrap();
    let busy = read();
    assert_eq!(field(&busy, "next"), "none");
    assert!(field(&busy, "reason").contains("Finish"));
    assert_eq!(integer(&busy, "files"), 1);
}

struct Topic {
    host: Host,
    folder: PathBuf,
    id: String,
    tip: String,
    base: String,
}

impl Topic {
    fn new() -> Self {
        let host = Host::new();
        let folder = host.repo();
        git(&folder, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
        git(&folder, &["switch", "-c", "topic"]);
        git(&folder, &["commit", "--allow-empty", "-m", "Fix the search bar"]);
        let id = field(&host.ok(&["projects", "add", folder.to_str().unwrap()]), "id").into();
        let hash = |branch: &str| std::fs::read_to_string(folder.join(".git/refs/heads").join(branch)).unwrap().trim().to_owned();
        let (tip, base) = (hash("topic"), hash("main"));
        host.install("bin/gh", include_str!("ship-gh"));
        Self { host, folder, id, tip, base }
    }

    fn refresh(&self) -> String {
        self.host.ok(&["projects", "ship", &self.id, "--refresh"])
    }

    fn reply(&self, pulls: &str) -> String {
        let text = format!(r#"{{"data":{{"repository":{{
          "id":"R_123","nameWithOwner":"team/Orbit","viewerPermission":"WRITE",
          "defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},
          "base":{{"name":"main","target":{{"oid":"{base}"}}}},
          "head":{{"name":"topic","target":{{"oid":"{head}"}}}},
          "pullRequestTemplates":[],
          "pullRequests":{{"nodes":[{pulls}],"pageInfo":{{"hasNextPage":false}}}}
        }}}}}}"#, base = self.base, head = self.tip);
        self.save(&text);
        text
    }

    fn save(&self, text: &str) {
        std::fs::write(self.host.0.join("reply"), text).unwrap();
    }

    fn pr(&self, state: &str, check: &str) -> String {
        format!(r#"{{"number":12,"url":"https://github.com/team/Orbit/pull/12","title":"Search",
        "isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main",
        "state":"{state}","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}",
        "statusCheckRollup":{{"state":"{check}"}}}}}}]}}}}"#, head = self.tip)
    }
}

#[test]
fn github_updates_only_the_branch_in_this_repository_and_keeps_git_on_failure() {
    let t = Topic::new();
    t.reply("");
    assert_eq!(field(&t.refresh(), "next"), "open");
    for (state, check, expected) in [("OPEN", "PENDING", "running"), ("OPEN", "FAILURE", "failing"), ("CLOSED", "SUCCESS", "passing")] {
        let pull = t.pr(state, check);
        let fork = pull.replace("false", "true").replace("Search", "Someone else");
        t.reply(&format!("{fork},{pull}"));
        let view = t.refresh();
        assert_eq!(field(&view, "next"), "view", "{view}");
        assert!(view.contains(r#""published":true"#) && view.contains(r#""checked":true"#));
        assert_eq!(field(&view, "title"), "Search");
        assert_eq!(field(&view, "state"), state.to_lowercase());
        assert_eq!(field(&view, "checks"), expected);
        assert_eq!(integer(&view, "ahead"), 0);
        assert_eq!(integer(&view, "number"), 12);
    }
    t.reply(&t.pr("OPEN", "PENDING").replace(r#""isDraft":false"#, r#""isDraft":true"#));
    assert_eq!(field(&t.refresh(), "state"), "draft");
    t.reply(&t.pr("OPEN", "SUCCESS").replace("team/Orbit/pull/12", "someone/else/pull/12"));
    let blocked = t.refresh();
    assert!(blocked.contains(r#""pr":null"#) && !blocked.contains("someone"));
    let denied = t.reply("");
    t.save(&denied.replace("WRITE", "READ").replace(
        &format!(r#""head":{{"name":"topic","target":{{"oid":"{}"}}}}"#, t.tip), r#""head":null"#));
    let denied = t.refresh();
    assert!(field(&denied, "reason").contains("access"), "{denied}");
    std::fs::write(t.host.0.join("signed-out"), "").unwrap();
    let offline = t.refresh();
    assert!(field(&offline, "reason").contains("gh auth login") && !offline.contains("private-account"));
    assert_eq!(field(&offline, "branch"), "topic");
    assert_eq!(integer(&offline, "ahead"), 1);
    assert!(offline.contains(r#""checked":false"#));
}

#[test]
fn a_slow_lookup_leaves_the_bridge_free_and_cannot_hide_new_edits() {
    use std::process::Stdio;
    let t = Topic::new();
    t.reply(&t.pr("MERGED", "SUCCESS"));
    let here = Host::new();
    here.bridge_to(&t.host);
    let wait = t.host.0.join("wait");
    std::fs::write(&wait, "").unwrap();
    let args = ["--on", "studio", "projects", "ship", &t.id, "--refresh"];
    let pending = here.command(&args).stdout(Stdio::piped()).spawn().unwrap();
    until(|| t.host.0.join("read").exists());
    std::fs::write(t.folder.join("new"), "work\n").unwrap();
    let local = here.ok(&args[..5]);
    assert_eq!(field(&local, "next"), "commit");
    assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(&t.id));
    std::fs::remove_file(wait).unwrap();
    let full = String::from_utf8(pending.wait_with_output().unwrap().stdout).unwrap();
    assert_eq!(field(&full, "next"), "commit", "{full}");
    assert_eq!(field(&full, "state"), "merged");
    assert!(full.contains(r#""checked":true"#));
}

#[test]
fn the_form_offers_the_workspace_name_commits_and_template_and_confirms_a_draft_once() {
    let t = Topic::new();
    let here = Host::new();
    here.bridge_to(&t.host);
    t.host.ok(&["projects", "share", &t.id, "Search in files"]);
    let list = t.host.ok(&["projects", "list"]);
    let id = &list.split(r#"{"id":""#).find(|row| row.contains("Search in files")).unwrap()[..32];
    let empty = t.reply("");
    let template = empty.replace(r#""pullRequestTemplates":[]"#,
        r###""pullRequestTemplates":[{"filename":"pull_request_template.md","body":"## Tests\n- [ ] Tried it"}]"###);
    t.save(&template);
    let preview = || here.ok(&["--on", "studio", "projects", "pr", id]);
    let first = preview();
    assert_eq!(field(&first, "title"), "Search in files");
    assert!(first.contains("## Tests") && first.contains("Fix the search bar"));
    assert_eq!(field(&first, "base"), "main");
    let key = field(&first, "key");
    let body = "One\n\n$HOME $(touch unsafe) \"quote\"";
    let mut confirm = ["--on", "studio", "projects", "pr", id, key, "draft", "New title", body];
    for (i, bad) in [(5, ""), (6, "true"), (7, "\n"), (7, "x\ny"), (8, &"x".repeat(24577))] {
        let mut invalid = confirm;
        invalid[i] = bad;
        here.fails(&invalid);
    }
    t.save(&empty);
    here.fails(&confirm);
    t.save(&template.replace(&t.tip, &t.base));
    here.fails(&confirm);
    assert!(!t.host.0.join("writes").exists());
    let draft = t.pr("OPEN", "PENDING").replace("Search", "New title").replace(r#""isDraft":false"#, r#""isDraft":true"#);
    let after = t.reply(&draft);
    std::fs::write(t.host.0.join("after"), after).unwrap();
    std::fs::write(t.host.0.join("created"), format!(r#"{{"data":{{"createPullRequest":{{"pullRequest":{draft}}}}}}}"#)).unwrap();
    t.save(&template);
    let result = here.ok(&confirm);
    assert!(result.contains(r#""created":true"#), "{result}");
    assert_eq!(field(&result, "state"), "draft");
    assert_eq!(field(&result, "title"), "New title");
    assert!(preview().contains(r#""created":false"#));
    assert!(here.ok(&confirm).contains(r#""created":false"#));
    confirm[4] = &t.id;
    assert!(here.ok(&confirm).contains(r#""created":false"#));
    let writes = std::fs::read_to_string(t.host.0.join("writes")).unwrap();
    assert_eq!(writes.lines().count(), 1);
    for part in [r#""headRefName":"topic""#, r#""baseRefName":"main""#, r#""draft":true"#, r#""title":"New title""#,
        r#""repositoryId":"R_123""#, r#"One\u000a\u000a$HOME $(touch unsafe) \"quote\""#] {
        assert!(writes.contains(part), "{writes}");
    }
    assert!(!t.folder.join("unsafe").exists());
}

#[test]
fn a_lost_reply_never_repeats_the_write_even_if_the_read_is_stale() {
    let t = Topic::new();
    let empty = t.reply("");
    let preview = t.host.ok(&["projects", "pr", &t.id]);
    assert_eq!(field(&preview, "title"), "Fix the search bar");
    std::fs::write(t.host.0.join("after"), empty).unwrap();
    std::fs::write(t.host.0.join("lost"), "").unwrap();
    let args = ["projects", "pr", &t.id, field(&preview, "key"), "ready", "Reviewed", ""];
    t.host.fails(&args);
    t.host.fails(&args);
    t.reply(&t.pr("OPEN", "PENDING"));
    let existing = t.host.ok(&args);
    assert!(existing.contains(r#""created":false"#));
    assert_eq!(integer(&existing, "number"), 12);
    let writes = std::fs::read_to_string(t.host.0.join("writes")).unwrap();
    assert_eq!(writes.lines().count(), 1);
    assert!(writes.contains(r#""draft":false"#));
}

impl Topic {
    fn worktree() -> Self {
        let mut t = Self::new();
        git(&t.folder, &["switch", "main"]);
        t.host.ok(&["projects", "create", &t.id, "Find"]);
        let list = t.host.ok(&["projects", "list"]);
        let row = list.split(r#"{"id":""#).find(|row| row.contains("ms/find")).unwrap();
        t.id = row[..32].into();
        let work = PathBuf::from(field(row, "folder"));
        std::fs::write(work.join("notes"), "search\n").unwrap();
        git(&work, &["add", "notes"]);
        git(&work, &["commit", "-m", "Search"]);
        t.tip = std::fs::read_to_string(t.folder.join(".git/refs/heads/ms/find")).unwrap().trim().into();
        // A squash on main has the same files but a different object ID.
        git(&t.folder, &["merge", "--squash", "ms/find"]);
        git(&t.folder, &["commit", "-m", "Search (#12)"]);
        t.base = std::fs::read_to_string(t.folder.join(".git/refs/heads/main")).unwrap().trim().into();
        t.folder = work;
        let reply = t.reply(&t.pr("MERGED", "SUCCESS")).replace("topic", "ms/find");
        t.save(&reply.replace(&format!(r#""head":{{"name":"ms/find","target":{{"oid":"{}"}}}}"#, t.tip), r#""head":null"#));
        t
    }

    fn plan(&self) -> String {
        self.host.ok(&["projects", "delete", &self.id])
    }
}

#[test]
fn a_verified_squash_keeps_deletion_offline_after_pruning_the_remote_branch() {
    let t = Topic::worktree();
    assert_eq!(integer(&t.plan(), "commits"), 1);
    let here = Host::new();
    here.bridge_to(&t.host);
    git(&t.folder, &["update-ref", "refs/remotes/origin/ms/find", "HEAD"]);
    let merged = here.ok(&["--on", "studio", "projects", "ship", &t.id, "--refresh"]);
    assert_eq!(field(&merged, "next"), "delete", "{merged}");
    assert!(merged.contains(r#""published":false"#));
    git(&t.folder, &["update-ref", "-d", "refs/remotes/origin/ms/find"]);
    t.host.install("bin/gh", "#!/bin/sh\ntouch \"$HOME/unexpected\"\nexit 1\n");
    let plan = t.plan();
    assert_eq!(integer(&plan, "commits"), 0, "{plan}");
    let result = t.host.ok(&["projects", "delete", &t.id, field(&plan, "key")]);
    assert_eq!(field(&result, "branch"), "");
    assert!(!t.folder.exists());
    assert!(!t.host.0.join("Orbit/.git/refs/heads/ms/find").exists());
    assert!(!t.host.0.join("unexpected").exists());
}

#[test]
fn merge_evidence_never_promotes_an_old_confirmation_or_covers_a_new_commit() {
    let t = Topic::worktree();
    let old = t.plan();
    let reply = std::fs::read_to_string(t.host.0.join("reply")).unwrap();
    for wrong in [
        reply.replace(&t.tip, &t.base),
        reply.replace("MERGED", "CLOSED"),
        reply.replace("ms/find", "ms/fork"),
        reply.replace(r#""isCrossRepository":false"#, r#""isCrossRepository":true"#),
        reply.replace(&format!(r#""oid":"{}""#, t.tip), &format!(r#""oid":"{}""#, t.base)),
    ] {
        t.save(&wrong);
        assert_ne!(field(&t.refresh(), "next"), "delete");
        assert_eq!(integer(&t.plan(), "commits"), 1);
    }
    t.save(&reply);
    assert_eq!(field(&t.refresh(), "next"), "delete");
    t.host.fails(&["projects", "delete", &t.id, field(&old, "key")]);
    let current = t.plan();
    assert_eq!(integer(&current, "commits"), 0);
    git(&t.folder, &["remote", "set-url", "origin", "git@github.com:another/Orbit.git"]);
    assert_eq!(integer(&t.plan(), "commits"), 1);
    git(&t.folder, &["remote", "set-url", "origin", "git@github.com:team/Orbit.git"]);
    git(&t.folder, &["commit", "--allow-empty", "-m", "More work"]);
    t.host.fails(&["projects", "delete", &t.id, field(&current, "key")]);
    let plan = t.plan();
    assert_eq!(integer(&plan, "commits"), 2);
    let kept = t.host.ok(&["projects", "delete", &t.id, field(&plan, "key")]);
    assert_eq!(field(&kept, "branch"), "ms/find");
    assert!(t.host.0.join("Orbit/.git/refs/heads/ms/find").exists());
}

#[test]
fn only_refresh_uses_the_host_login_to_find_gh_and_its_account() {
    let t = Topic::new();
    let here = Host::new();
    t.reply("");
    std::fs::remove_file(t.host.0.join("bin/gh")).unwrap();
    t.host.install("tools/gh", &include_str!("ship-gh").replace("set -eu", r#"set -eu
[ "$GH_TOKEN" = test-token ] && [ -z "${OTHER_LOGIN_VALUE-}" ] || exit 1"#));
    t.host.install("zsh", r#"#!/bin/sh
touch "$HOME/login"
export GH_TOKEN=test-token GH_REPO=ignored GIT_DIR=invalid OTHER_LOGIN_VALUE=private
export PATH="$HOME/tools:/usr/bin:/bin"
exec /bin/sh -c "$4"
"#);
    let shell = t.host.0.join("zsh");
    here.bridge_with_shell(&t.host, shell.to_str().unwrap(), "/usr/bin:/bin");
    let args = ["--on", "studio", "projects", "ship", &t.id, "--refresh"];
    let local = here.ok(&args[..5]);
    assert_eq!(field(&local, "next"), "push");
    assert!(!t.host.0.join("login").exists());
    let result = here.ok(&args);
    assert_eq!(field(&result, "next"), "open", "{result}");
    assert!(!result.contains("test-token"));
}

#[test]
fn missing_gh_and_a_denied_push_help_without_showing_credentials() {
    let t = Topic::new();
    std::fs::remove_file(t.host.0.join("bin/gh")).unwrap();
    let output = t.host.command(&["projects", "ship", &t.id, "--refresh"])
        .env("SHELL", "/bin/false").env("PATH", t.host.0.join("empty")).output().unwrap();
    assert!(output.status.success());
    let status = String::from_utf8(output.stdout).unwrap();
    assert!(field(&status, "reason").contains("Install GitHub CLI"));
    assert_eq!(field(&status, "next"), "push");
    let server = t.host.0.join("server.git");
    git(&t.folder, &["init", "--bare", "-q", server.to_str().unwrap()]);
    git(&t.folder, &["remote", "set-url", "origin", server.to_str().unwrap()]);
    t.host.install("Orbit/.git/hooks/pre-push", r#"#!/bin/sh
set -eu
[ "$GIT_TERMINAL_PROMPT" = 0 ] && [ "$GIT_ASKPASS" = /usr/bin/false ] || exit 2
[ "$SSH_ASKPASS_REQUIRE" = never ] && [ "$GCM_INTERACTIVE" = never ] || exit 2
case "$GIT_SSH_COMMAND" in *BatchMode=yes*) ;; *) exit 2 ;; esac
echo private-diagnostic >&2
touch "$HOME/denied"
exit 1
"#);
    let here = Host::new();
    here.bridge_to(&t.host);
    let preview = here.ok(&["--on", "studio", "projects", "push", &t.id]);
    assert!(!t.host.0.join("denied").exists());
    let error = here.fails(&["--on", "studio", "projects", "push", &t.id, field(&preview, "key")]);
    assert!(t.host.0.join("denied").exists());
    assert!(!error.contains("private") && error.contains("passwordless"), "{error}");
    assert!(!server.join("refs/heads/topic").exists());
}

#[test]
fn a_missing_local_base_never_silently_retargets_a_pull_request() {
    let t = Topic::new();
    git(&t.folder, &["branch", "release", "main"]);
    let bases = t.host.ok(&["projects", "bases", &t.id]);
    let key = bases.split_once(r#""name":"release""#).unwrap().0.rsplit_once(r#""key":""#).unwrap().1;
    t.host.ok(&["projects", "create", &t.id, "Search", "--base", &key[..64]]);
    let list = t.host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains("ms/search")).unwrap();
    let id = &row[..32];
    let folder = PathBuf::from(field(row, "folder"));
    git(&folder, &["merge", "--ff-only", "topic"]);
    git(&t.folder, &["branch", "-m", "release", "other"]);
    let reply = t.reply("").replace("topic", "ms/search")
        .replace(r#""base":{"name":"main""#, r#""base":{"name":"release""#);
    t.save(&reply);
    let form = t.host.ok(&["projects", "pr", id]);
    assert_eq!(field(&form, "base"), "release");
    assert_eq!(field(&form, "title"), "Search");
    let local = t.host.ok(&["projects", "ship", id]);
    assert_eq!(field(&local, "base"), "release");
    assert_eq!(integer(&local, "ahead"), 1);
}

#[test]
fn no_pull_request_is_offered_when_the_base_already_contains_every_commit() {
    let mut t = Topic::new();
    git(&t.folder, &["switch", "main"]);
    git(&t.folder, &["merge", "--ff-only", "topic"]);
    git(&t.folder, &["commit", "--allow-empty", "-m", "Next task"]);
    git(&t.folder, &["switch", "topic"]);
    t.base = std::fs::read_to_string(t.folder.join(".git/refs/heads/main")).unwrap().trim().into();
    t.reply("");
    let reviewed = t.refresh();
    assert_eq!(field(&reviewed, "next"), "none");
    assert!(reviewed.contains(r#""published":true"#));
    t.host.fails(&["projects", "pr", &t.id]);
    assert!(!t.host.0.join("writes").exists());
}

#[test]
fn large_new_files_are_counted_once_and_incomplete_line_totals_are_explicit() {
    let t = Topic::new();
    let path = t.folder.join("data");
    std::fs::write(&path, "A\nB").unwrap();
    let status = || t.host.ok(&["projects", "ship", &t.id]);
    let small = status();
    assert!(small.contains(r#""linesComplete":true"#));
    assert_eq!(integer(&small, "added"), 2);
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(1 << 30).unwrap();
    std::fs::write(t.folder.join("other"), "C\n").unwrap();
    let large = status();
    assert_eq!(integer(&large, "files"), 2);
    assert_eq!(integer(&large, "added"), 1);
    assert!(large.contains(r#""linesComplete":false"#));
    assert_eq!(field(&large, "next"), "commit");
}

#[test]
fn a_newer_unfetched_base_does_not_block_the_first_push() {
    let t = Topic::new();
    let reply = t.reply("")
        .replace(&t.base, "1111111111111111111111111111111111111111")
        .replace(&format!(r#""head":{{"name":"topic","target":{{"oid":"{}"}}}}"#, t.tip), r#""head":null"#);
    t.save(&reply);
    let status = t.refresh();
    assert_eq!(field(&status, "next"), "push", "{status}");
    assert_eq!(integer(&status, "ahead"), 1);
    assert!(status.contains(r#""published":false"#));
    // An unknown tip on the destination itself needs a fetch.
    t.save(&reply.replace(r#""head":null"#, r#""head":{"name":"topic","target":{"oid":"2222222222222222222222222222222222222222"}}"#));
    let changed = t.refresh();
    assert_eq!(field(&changed, "next"), "none", "{changed}");
    assert!(field(&changed, "reason").contains("remote"));
}
