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
