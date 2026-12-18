use super::*;
use std::fs;
use std::io::Write;
use std::process::Stdio;

const RECORD: &str = r#"#!/bin/sh
set -eu
printf '%s\0' "$@" >> "$HOME/$MOONSHIP_TERMINAL.args"
pwd > "$HOME/$MOONSHIP_TERMINAL.ready"
exec /bin/cat
"#;

fn recorded(host: &Host, terminal: u64) -> String {
    until(|| host.0.join(format!("{terminal}.ready")).is_file());
    fs::read_to_string(host.0.join(format!("{terminal}.args"))).unwrap()
}

#[test]
fn each_interactive_agent_gets_one_literal_first_message_on_its_computer() {
    let (here, there) = (Host::new(), Host::new());
    let repo = there.repo();
    let source = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    let agents = ["claude", "codex", "opencode", "pi", "agy"];
    for name in agents {
        there.install(&format!("bin/{name}"), RECORD);
    }
    there.install(".config/moonship/agents/custom", RECORD);
    here.bridge_to(&there);
    let list = here.ok(&["--on", "studio", "projects", "list"]);
    assert!(list.contains(r#""workspaceTasks":true"#), "{list}");
    assert!(list.contains(r#""taskAgents":["claude","codex","opencode","pi","agy"]"#), "{list}");
    let choices = here.ok(&["--on", "studio", "projects", "bases", id]);
    assert!(choices.contains(r#""agents":["claude","codex","opencode","pi","agy"]"#), "{choices}");
    for (i, agent) in agents.iter().enumerate() {
        let command = if i % 2 == 0 { "create" } else { "share" };
        let task = "--help 'quote' \"$HOME\" $(touch escaped)\n/second 🪐\n";
        let reply = here.ok(&["--on", "studio", "projects", command, id, agent, "--task", task, "--agent", agent]);
        let n = integer(&reply, "terminal");
        let expected = match *agent {
            "opencode" => format!("--prompt={task}\0"),
            "agy" => format!("--prompt-interactive={task}\0"),
            _ => format!("--\0{task}\0"),
        };
        assert_eq!(recorded(&there, n), expected, "{agent}");
        assert_eq!(field(&reply, "name"), *agent);
    }
    let pi = here.ok(&["--on", "studio", "projects", "share", id, "Read", "--agent", "pi", "--task", "@notes"]);
    assert_eq!(recorded(&there, integer(&pi, "terminal")), "--\0 @notes\0");
    // Only the local CLI interprets a dash as stdin. On the wire it is the message.
    let mut child = here.command(&["--on", "studio", "projects", "share", id, "Dash", "--agent", "codex", "--task", "-"])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"-").unwrap();
    let answer = child.wait_with_output().unwrap();
    assert!(answer.status.success());
    assert_eq!(recorded(&there, integer(&String::from_utf8(answer.stdout).unwrap(), "terminal")), "--\0-\0");
    assert_eq!(here.ok(&["layout"]), "");
    assert!(!there.ok(&["projects", "list"]).contains("escaped"));
    assert!(!repo.join("escaped").exists());
}

#[test]
fn stdin_and_a_lost_reply_never_send_the_task_again_after_handoff_or_restore() {
    let host = Host::new();
    host.install("bin/codex", RECORD);
    let source = host.ok(&["projects", "add", "~"]);
    let id = field(&source, "id");
    let task = format!("/review\n{}\n", "x".repeat(16375));
    assert_eq!(task.len(), 16384);
    let mut command = host.command(&["projects", "share", id, "Inspect", "--agent", "codex", "--task", "-"]);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(task.as_bytes()).unwrap();
    assert!(child.wait_with_output().unwrap().status.success());
    assert_eq!(recorded(&host, 1), format!("--\0{task}\0"));
    // The worker goes away immediately after submitting the launch.
    let exe = host.0.join("bin/codex");
    drop(host.worker(&["share", id, "Another", "codex", exe.to_str().unwrap(), "second task"]));
    assert_eq!(recorded(&host, 2), "--\0second task\0");
    host.ok(&["handoff"]);
    assert!(host.ok(&["projects", "list"]).contains("Another"));
    host.ok(&["shutdown"]);
    for entry in fs::read_dir(host.0.join("state")).unwrap().flatten() {
        let bytes = fs::read(entry.path()).unwrap();
        assert!(!bytes.windows(7).any(|w| w == b"/review" || w == b"second "));
    }
    host.ok(&["restore"]);
    for n in ["1", "2"] {
        host.ok(&["write", n, "echo re''stored\r"]);
        until(|| host.ok(&["read", n]).contains("restored"));
    }
    assert_eq!(recorded(&host, 1), format!("--\0{task}\0"));
    assert_eq!(recorded(&host, 2), "--\0second task\0");
    assert!(!host.0.join("3.args").exists());
}

#[test]
fn a_new_workspace_starts_a_profile_with_its_model_and_first_words_and_keeps_no_task() {
    let host = Host::new();
    host.install("bin/claude", RECORD);
    let (_, id) = host.saved_repo();
    let file = host.0.join("config/profiles");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "[claude@work]\narguments = --chrome\n").unwrap();
    // What cannot start leaves no workspace: a profile that is not there,
    // an agent that is not installed, a model said in no agent's words.
    for args in [
        &["--agent", "agent:claude@gone", "--task", "test"][..],
        &["--agent", "agent:codex", "--task", "test"],
        &["--agent", "chat:claude@gone", "--task", "test"],
        &["--agent", "agent:claude@work", "--model", "a b", "--task", "test"],
        // No model is said of an agent, with no effort beside it, and once.
        &["--model", "", "--task", "test"],
        &["--agent", "agent:claude@work", "--model", "", "--effort", "high", "--task", "test"],
        &["--agent", "agent:claude@work", "--model", "", "--model", "fable", "--task", "test"],
        &["--agent", "agent:claude@work", "--model", "fable", "--effort", "", "--task", "test"],
    ] {
        for command in ["create", "share"] {
            host.fails(&[&["projects", command, &id, "Review"][..], args].concat());
        }
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), "[claude@work]\narguments = --chrome\n");
    assert!(!host.0.join("Moonship Workspaces").exists());
    // The profile as it is set up, the model and effort of this start, and
    // the first words in the agent's own.
    for (n, command) in ["create", "share"].into_iter().enumerate() {
        let reply = host.ok(&["projects", command, &id, &format!("Fix {n}"), "--agent", "agent:claude@work", "--model", "fable", "--effort", "high", "--task", "--fix the build"]);
        let terminal = integer(&reply, "terminal");
        assert_eq!(recorded(&host, terminal), "--chrome\0--model\0fable\0--effort\0high\0--\0--fix the build\0");
    }
    // Which are the profile's from then on; the Terminals run in it.
    assert_eq!(fs::read_to_string(&file).unwrap(), "[claude@work]\narguments = --chrome\nmodel = fable\neffort = high\n");
    let layout = host.ok(&["layout"]);
    assert_eq!(layout.lines().filter(|line| line.starts_with("profile ") && line.ends_with(" claude@work")).count(), 2, "{layout}");
    // A start that says none goes on with them.
    let reply = host.ok(&["projects", "share", &id, "Go on", "--agent", "agent:claude@work", "--task", "go on"]);
    assert_eq!(recorded(&host, integer(&reply, "terminal")), "--chrome\0--model\0fable\0--effort\0high\0--\0go on\0");
    // No model, said on purpose, is the agent's own choice again: it is
    // told neither, and the profile forgets both once the Terminal is
    // there. One that cannot start leaves the profile as it was.
    host.fails(&["projects", "create", &id, "Review", "--agent", "agent:claude@work", "--model", "", "--task", &"x".repeat(16385)]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "[claude@work]\narguments = --chrome\nmodel = fable\neffort = high\n");
    for (n, command) in ["create", "share"].into_iter().enumerate() {
        let reply = host.ok(&["projects", command, &id, &format!("As it is {n}"), "--agent", "agent:claude@work", "--model", "", "--task", "--as it is"]);
        assert_eq!(recorded(&host, integer(&reply, "terminal")), "--chrome\0--\0--as it is\0");
        assert_eq!(fs::read_to_string(&file).unwrap(), "[claude@work]\narguments = --chrome\n");
        host.ok(&["profiles", "set", "claude@work", "model", "fable"]);
    }
    host.ok(&["profiles", "set", "claude@work", "model"]);
    // An agent named as it is installed has nothing to forget.
    let reply = host.ok(&["projects", "share", &id, "Plain", "--agent", "claude", "--model", "", "--task", "plain"]);
    assert_eq!(recorded(&host, integer(&reply, "terminal")), "--\0plain\0");
    // The first words are not kept for a restore.
    host.ok(&["shutdown"]);
    for entry in fs::read_dir(host.0.join("state")).unwrap().flatten() {
        assert!(!fs::read(entry.path()).unwrap().windows(9).any(|w| w == b"fix the b"), "{entry:?}");
    }
}

#[test]
fn a_new_workspace_starts_with_the_arguments_of_this_start_after_the_accounts_own() {
    let host = Host::new();
    host.install("bin/claude", RECORD);
    host.install("bin/codex", RECORD);
    let (_, id) = host.saved_repo();
    let file = host.0.join("config/profiles");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let profiles = "[claude@work]\narguments = --chrome\nmodel = opus\n";
    fs::write(&file, profiles).unwrap();
    // What a tab's start refuses is refused here in the same words, and
    // so is a line no agent gets: before anything is made.
    let before = host.ok(&["projects", "list"]);
    for (agent, line, why) in [
        ("agent:claude@work", "--add-dir 'open", "arguments has a quote or a backslash left open"),
        ("agent:claude@work", "--resume abc", "--resume picks the conversation, which Moonship does: leave it out"),
        ("agent:claude@work", "fix it", "arguments are options, as --chrome"),
        ("chat:codex", "--search", "A chat with Codex takes no arguments: open it in a Terminal to use them."),
        ("claude", "--verbose", "in Moonship's words"),
        ("", "--verbose", "Use projects"),
    ] {
        for command in ["create", "share"] {
            let mut args = vec!["projects", command, &id, "Review", "--arguments", line, "--task", "Look"];
            if !agent.is_empty() {
                args.extend(["--agent", agent]);
            }
            let said = host.fails(&args);
            assert!(said.contains(why), "{command} {agent} {line:?}: {said}");
        }
    }
    assert!(!host.0.join("Moonship Workspaces").exists());
    assert_eq!(host.ok(&["projects", "list"]), before);
    // The account's own arguments, this start's after them, then the model
    // and effort of this start and the first words.
    for (n, command) in ["create", "share"].into_iter().enumerate() {
        let reply = host.ok(&["projects", command, &id, &format!("Fix {n}"), "--agent", "agent:claude@work", "--model", "fable", "--effort", "high", "--arguments", " --verbose --add-dir '/a b' ", "--task", "Fix it"]);
        assert_eq!(recorded(&host, integer(&reply, "terminal")), "--chrome\0--verbose\0--add-dir\0/a b\0--model\0fable\0--effort\0high\0--\0Fix it\0", "{command}");
    }
    // With no model said, the profile's: it forgets none, and keeps no
    // arguments of a start. Without first words too.
    fs::write(&file, profiles).unwrap();
    for (n, command) in ["create", "share"].into_iter().enumerate() {
        let reply = host.ok(&["projects", command, &id, &format!("Plain {n}"), "--agent", "agent:claude@work", "--arguments", "--verbose"]);
        assert_eq!(recorded(&host, integer(&reply, "terminal")), "--chrome\0--verbose\0--model\0opus\0", "{command}");
        assert_eq!(fs::read_to_string(&file).unwrap(), profiles);
    }
    // No model on purpose, with them: the agent's own choice again.
    let reply = host.ok(&["projects", "share", &id, "Own", "--agent", "agent:claude@work", "--model", "", "--arguments", "--verbose", "--task", "go"]);
    assert_eq!(recorded(&host, integer(&reply, "terminal")), "--chrome\0--verbose\0--\0go\0");
    assert_eq!(fs::read_to_string(&file).unwrap(), "[claude@work]\narguments = --chrome\n");
}

#[test]
fn a_chat_of_a_new_workspace_takes_the_arguments_of_this_start_as_a_chats_tab_does() {
    let host = Host::new();
    host.install("bin/claude", include_str!("../chat/claude.pl"));
    let repo = host.repo();
    fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, repo.canonicalize().unwrap().display())).unwrap();
    let id = field(&host.ok(&["projects", "add", repo.to_str().unwrap()]), "id").to_owned();
    fs::create_dir_all(host.0.join("config")).unwrap();
    fs::write(host.0.join("config/profiles"), "[claude@work]\narguments = --chrome\n").unwrap();
    let argv = || fs::read_to_string(host.0.join("claude.log")).unwrap_or_default().lines().filter(|line| line.starts_with("argv ")).map(str::to_owned).collect::<Vec<_>>();
    // An account of its own, and the agent's own: as a chat's tab is
    // started with the same words.
    for (n, (command, agent, own)) in [("create", "chat:claude@work", true), ("share", "chat:claude", false)].into_iter().enumerate() {
        let reply = host.ok(&["projects", command, &id, &format!("Talk {n}"), "--agent", agent, "--arguments", "--add-dir '/a b'", "--task", "Count the frames"]);
        integer(&reply, "terminal");
        until(|| argv().len() > n);
        let line = &argv()[n];
        assert!(line.contains(" --add-dir /a b") && line.starts_with("argv --chrome ") == own, "{agent}: {line}");
        assert_eq!(line.matches("--add-dir").count(), 1, "{line}");
    }
}

#[test]
fn an_invalid_first_message_or_program_never_leaves_a_workspace() {
    let host = Host::new();
    host.install("bin/codex", RECORD);
    host.install(".config/moonship/agents/custom", RECORD);
    let repo = host.repo();
    let source = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    for command in ["create", "share"] {
        for args in [
            &["--task", "test"][..],
            &["--task", "test", "--agent", "custom"],
            &["--task", "test", "--agent", "pi"],
            &["--task", "  \n", "--agent", "codex"],
            &["--task", &"x".repeat(16385), "--agent", "codex"],
            &["--task", "test", "--agent", "codex", "--task", "again"],
        ] {
            host.fails(&[&["projects", command, id, "Review"][..], args].concat());
        }
    }
    // A new CLI can find a different installation than a running Core.
    // They must agree before even the destination parent is made.
    host.install("other/codex", RECORD);
    for command in ["create", "share"] {
        let out = host.command(&["projects", command, id, "Review", "--agent", "codex", "--task", "test"])
            .env("PATH", format!("{}/other:/usr/bin:/bin", host.0.display())).output().unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("agent"));
    }
    assert_eq!(host.core(&["share", id, "Review", "codex", "/bin/sh", "test"])[0], 4);
    assert_eq!(host.core(&["share", id, "Review", "codex", host.0.join("bin/codex").to_str().unwrap(), "a\0b"])[0], 4);
    assert_eq!(host.ok(&["projects", "list"]), source);
    assert_eq!(host.ok(&["layout"]), "");
    assert!(!host.0.join("Moonship Workspaces").exists());
}

#[test]
fn the_host_names_a_task_once_across_shared_and_separate_folders() {
    let (here, there) = (Host::new(), Host::new());
    there.install("bin/pi", RECORD);
    let repo = there.repo();
    git(&repo, &["branch", "ms/review-the-sidebar"]);
    git(&repo, &["branch", "ms/logs/research"]);
    let source = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    here.bridge_to(&there);
    let task = "\n\tReview  the\tSidebar\u{202e}\nPrivate details";
    let run = |command: &str, task: &str| {
        let answer = here.ok(&["--on", "studio", "projects", command, id, "", "--agent", "pi", "--task", task]);
        assert_eq!(recorded(&there, integer(&answer, "terminal")), format!("--\0{task}\0"));
        field(&answer, "name").to_owned()
    };
    assert_eq!(run("create", task), "Review the Sidebar 2");
    assert_eq!(run("share", task), "Review the Sidebar");
    assert_eq!(run("share", task), "Review the Sidebar 3");
    assert_eq!(run("create", task), "Review the Sidebar 4");
    assert_eq!(run("create", "Logs"), "Logs 2");
    let choices = there.ok(&["projects", "bases", id]);
    assert!(!PathBuf::from(field(&choices, "destination")).join("logs").exists());
    assert_eq!(run("create", "🛰️"), "Task");
    assert_eq!(run("share", "Review the branch before publishing tomorrow morning"), "Review the branch before publishing");
    let long = "東京".repeat(100);
    let first = run("create", &long);
    let second = run("create", &long);
    assert!(long.starts_with(&first) && first.len() <= 58);
    assert_eq!(second, format!("{first} 2"));
    let saved = there.ok(&["projects", "list"]);
    assert!(saved.contains(r#""branch":"ms/review-the-sidebar-4""#));
    assert!(!saved.contains("Private details"));
    there.ok(&["handoff"]);
    assert_eq!(there.ok(&["projects", "list"]), saved);
}

#[test]
fn explicit_shares_can_still_reuse_a_title_in_another_folder_of_the_project() {
    let host = Host::new();
    host.install("bin/pi", RECORD);
    let repo = host.repo();
    let main = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&main, "id");
    host.ok(&["projects", "create", id, "Separate"]);
    let list = host.ok(&["projects", "list"]);
    let linked = field(list.split_once(id).unwrap().1, "id");
    for folder in [id, linked] {
        host.ok(&["projects", "share", folder, "Notes"]);
        host.fails(&["projects", "share", folder, "notes"]);
    }
    let automatic = host.ok(&["projects", "share", id, "", "--task", "Notes", "--agent", "pi"]);
    assert_eq!(field(&automatic, "name"), "Notes 2");
}

#[test]
fn simultaneous_workers_choose_different_names_before_starting_their_agents() {
    let host = Host::new();
    host.install("bin/codex", RECORD);
    let repo = host.repo();
    let source = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    let mut children = Vec::new();
    for command in ["create", "share", "create", "share"] {
        children.push(host.command(&["projects", command, id, "", "--agent", "codex", "--task", "Improve search"])
            .stdout(Stdio::piped()).spawn().unwrap());
    }
    let mut names = Vec::new();
    for child in children {
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        names.push(field(&String::from_utf8(out.stdout).unwrap(), "name").to_owned());
    }
    names.sort();
    assert_eq!(names, ["Improve search", "Improve search 2", "Improve search 3", "Improve search 4"]);
}

#[test]
fn rename_wakes_other_viewers_and_only_changes_the_saved_name() {
    let (here, there) = (Host::new(), Host::new());
    let repo = there.repo();
    let source = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let main = field(&source, "id");
    there.ok(&["projects", "create", main, "Search work"]);
    there.ok(&["projects", "share", main, "Notes"]);
    here.bridge_to(&there);
    let before = here.ok(&["--on", "studio", "projects", "list"]);
    let id = field(before.split_once(main).unwrap().1, "id");
    let notes = field(before.split_once(id).unwrap().1, "id");
    let mut watcher = here.client(19, &[]);
    let first = watcher.projects_revision();
    let after = there.ok(&["projects", "rename", id, "Fix İstanbul search"]);
    assert_ne!(first, watcher.projects_revision());
    assert_eq!(after, before.replace("Search work", "Fix İstanbul search"));
    assert_eq!(after, here.ok(&["--on", "studio", "projects", "list"]));
    assert!(after.contains(r#""branch":"ms/search-work""#));
    let both = here.ok(&["--on", "studio", "projects", "rename", notes, "Review"]);
    assert_eq!(both, after.replace("Notes", "Review"));
    for name in ["", "  ", "x\ny", "x\u{202e}y", "review", "MAIN", &"ç".repeat(257)] {
        there.fails(&["projects", "rename", id, name]);
    }
    there.ok(&["handoff"]);
    assert_eq!(both, there.ok(&["projects", "list"]));
    there.ok(&["close", "1"]);
    let closed = there.ok(&["projects", "rename", id, "Search work"]);
    assert_eq!(closed, both.replace("Fix İstanbul search", "Search work").replace("[1]", "[]"));
    let root = there.ok(&["projects", "rename", main, "My checkout"]);
    assert_eq!(root, closed.replacen(r#""name":"main""#, r#""name":"My checkout""#, 1));
}

#[test]
fn ignored_files_are_selected_from_the_main_checkout_before_the_agent_runs() {
    let host = Host::new();
    let repo = host.repo();
    fs::write(repo.join(".gitignore"), ".env*\nlocal/\n*.key\n").unwrap();
    fs::write(repo.join(".worktreeinclude"), "# dependencies\n/.env*\n!.env.private\nlocal/**/*.key\nplain\ntracked\n").unwrap();
    fs::write(repo.join("tracked"), "initial").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "Configuration"]);
    fs::create_dir_all(repo.join("local/a b")).unwrap();
    fs::create_dir(repo.join("sub")).unwrap();
    for path in [".env", ".env.private", "sub/.env", "plain", "tracked", "local/a b/api.key", "local/other", "other.key"] {
        fs::write(repo.join(path), path).unwrap();
    }
    let linked = host.0.join("Linked");
    git(&repo, &["worktree", "add", "-b", "linked", linked.to_str().unwrap()]);
    let source = host.ok(&["projects", "add", linked.to_str().unwrap()]);
    let id = field(&source, "id");
    host.install("bin/codex", r#"#!/bin/sh
set -eu
test "$(cat .env)" = .env
test "$(cat 'local/a b/api.key')" = 'local/a b/api.key'
echo ready > "$HOME/checked"
exec /bin/cat
"#);
    let reply = host.ok(&["projects", "create", id, "Test", "--agent", "codex", "--task", "Check the config"]);
    let destination = PathBuf::from(field(&host.ok(&["projects", "bases", id]), "destination")).join("test");
    assert_eq!(fs::read_to_string(destination.join(".env")).unwrap(), ".env");
    assert!(!reply.contains("warning"), "{reply}");
    until(|| host.0.join("checked").exists());
    assert_eq!(fs::read_to_string(destination.join("tracked")).unwrap(), "initial");
    for name in [".env.private", "sub/.env", "plain", "local/other", "other.key"] {
        assert!(!destination.join(name).exists(), "{name}");
    }
}

#[test]
fn without_a_worktreeinclude_the_ignored_env_files_come_along_but_none_from_an_ignored_folder() {
    let host = Host::new();
    let repo = host.repo();
    fs::write(repo.join(".gitignore"), ".env*\n.dev.vars\nnode_modules/\n.envrc\n").unwrap();
    fs::write(repo.join(".env.example"), "tracked").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "Ignore env files"]);
    fs::create_dir_all(repo.join("apps/web")).unwrap();
    fs::create_dir_all(repo.join("node_modules/pkg")).unwrap();
    for path in [".env", ".env.local", "apps/web/.env.production", "apps/web/.dev.vars", ".envrc", "node_modules/pkg/.env", ".environment"] {
        fs::write(repo.join(path), path).unwrap();
    }
    let source = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    let reply = host.ok(&["projects", "create", id, "Env"]);
    assert!(!reply.contains("warning"), "{reply}");
    let destination = PathBuf::from(field(&host.ok(&["projects", "bases", id]), "destination")).join("env");
    for path in [".env", ".env.local", "apps/web/.env.production", "apps/web/.dev.vars"] {
        assert_eq!(fs::read_to_string(destination.join(path)).unwrap(), path);
    }
    // direnv would stop at .envrc; nothing comes from inside an ignored
    // folder; a name that only begins so is another file.
    for path in [".envrc", "node_modules/pkg/.env", ".environment"] {
        assert!(!destination.join(path).exists(), "{path}");
    }
    assert_eq!(fs::read_to_string(destination.join(".env.example")).unwrap(), "tracked");
    // An empty .worktreeinclude means: nothing.
    fs::write(repo.join(".worktreeinclude"), "").unwrap();
    host.ok(&["projects", "create", id, "Bare"]);
    let bare = PathBuf::from(field(&host.ok(&["projects", "bases", id]), "destination")).join("bare");
    assert!(bare.exists() && !bare.join(".env").exists());
}

#[test]
fn a_copy_problem_is_reported_without_following_links_overwriting_or_losing_the_workspace() {
    use std::os::unix::fs::symlink;
    let host = Host::new();
    let repo = host.repo();
    let outside = host.0.join("Private");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("private"), "secret").unwrap();
    fs::write(repo.join(".gitignore"), ".env*\nconfig/\n").unwrap();
    fs::write(repo.join(".worktreeinclude"), ".env*\nconfig/\n").unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-qm", "Config"]);
    git(&repo, &["switch", "-qc", "other"]);
    symlink(&outside, repo.join("config")).unwrap();
    fs::write(repo.join(".env.test"), "keep").unwrap();
    git(&repo, &["add", "-f", ".env.test", "config"]);
    git(&repo, &["commit", "-qm", "Tracked in other checkout"]);
    git(&repo, &["switch", "-q", "main"]);
    fs::create_dir(repo.join("config")).unwrap();
    fs::write(repo.join("config/token"), "private").unwrap();
    fs::write(repo.join(".env.test"), "never").unwrap();
    fs::write(repo.join(".env"), "safe").unwrap();
    symlink(outside.join("private"), repo.join(".env.link")).unwrap();
    let source = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    let choices = host.ok(&["projects", "bases", id]);
    let other = choices.split_once(r#""name":"other""#).unwrap().0.rsplit_once(r#""key":""#).unwrap().1;
    let result = host.ok(&["projects", "create", id, "Work", "--base", other.split('"').next().unwrap()]);
    assert!(result.contains(r#""warning":"Some ignored files could not be copied. Check .worktreeinclude.""#), "{result}");
    let dest = PathBuf::from(field(&choices, "destination")).join("work");
    assert!(!outside.join("token").exists());
    assert!(!dest.join(".env.link").exists());
    assert_eq!(fs::read_to_string(dest.join(".env.test")).unwrap(), "keep");
    assert_eq!(fs::read_to_string(dest.join(".env")).unwrap(), "safe");
    fs::remove_file(repo.join(".worktreeinclude")).unwrap();
    symlink(outside.join("private"), repo.join(".worktreeinclude")).unwrap();
    let result = host.ok(&["projects", "create", id, "Again"]);
    assert!(result.contains("warning"), "{result}");
    assert!(!PathBuf::from(field(&choices, "destination")).join("again/.env").exists());
    assert!(host.ok(&["projects", "list"]).contains(r#""name":"Again""#));
}

fn remote(host: &Host) -> (PathBuf, String) {
    let repo = host.repo();
    let bare = host.0.join("remote.git");
    git(&repo, &["clone", "-q", "--bare", ".", bare.to_str().unwrap()]);
    git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);
    git(&repo, &["fetch", "-q", "origin"]);
    let card = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    (repo, field(&card, "id").to_owned())
}

fn remote_key(choices: &str) -> &str {
    let before = choices.split_once(r#""name":"origin/main""#).unwrap().0;
    before.rsplit_once(r#""key":""#).unwrap().1.split('"').next().unwrap()
}

#[test]
fn latest_requests_the_server_tip_only_on_create_and_the_key_still_pins_the_preview() {
    let (here, there) = (Host::new(), Host::new());
    let (repo, id) = remote(&there);
    let oid = |name: &str| fs::read_to_string(repo.join(".git/refs").join(name)).unwrap().trim().to_owned();
    let original = oid("heads/main");
    let other = there.0.join("Other");
    git(&repo, &["clone", "-q", "../remote.git", other.to_str().unwrap()]);
    fs::write(other.join("new"), "remote change").unwrap();
    git(&other, &["add", "new"]);
    git(&other, &["commit", "-qm", "Advance only on server"]);
    git(&other, &["push", "-q", "origin", "main"]);
    let latest = fs::read_to_string(other.join(".git/refs/heads/main")).unwrap();
    here.bridge_to(&there);
    let on = |args: &[&str]| here.ok(&[&["--on", "studio", "projects"], args].concat());
    let choices = on(&["bases", &id]);
    assert_eq!(oid("remotes/origin/main"), original);
    let key = remote_key(&choices);
    let pinned = on(&["create", &id, "Pinned", "--base", key]);
    assert_eq!(oid("heads/ms/pinned"), original);
    assert_eq!(field(&pinned, "head"), original);
    assert_eq!(field(&pinned, "baseStatus"), "local");
    let fresh = on(&["create", &id, "Fresh", "--latest", key]);
    assert_eq!(field(&fresh, "head"), latest.trim());
    assert_eq!(field(&fresh, "baseStatus"), "fetched");
    assert_eq!(oid("heads/ms/fresh"), latest.trim());
    assert_eq!(oid("heads/main"), original);
    assert_eq!(oid("remotes/origin/main"), latest.trim());
    assert!(!repo.join("new").exists());
    let error = there.fails(&["projects", "create", &id, "Stale", "--base", key]);
    assert!(error.contains("changed"), "{error}");
    there.fails(&["projects", "create", &id, "Both", "--base", key, "--latest", key]);
    assert!(!repo.join(".git/refs/heads/ms/both").exists());
}

#[test]
fn a_missing_or_slow_remote_uses_the_cached_commit_without_a_prompt() {
    let host = Host::new();
    let (repo, id) = remote(&host);
    let cached = fs::read_to_string(repo.join(".git/refs/heads/main")).unwrap();
    let choices = host.ok(&["projects", "bases", &id]);
    let key = remote_key(&choices);
    let create = |name| {
        let start = std::time::Instant::now();
        let result = host.ok(&["projects", "create", &id, name, "--latest", key]);
        assert!(start.elapsed().as_secs() < 6, "slow fallback");
        assert_eq!(field(&result, "baseStatus"), "cached");
        assert_eq!(field(&result, "head"), cached.trim());
    };
    host.install("bin/slow", r#"#!/bin/sh
set -eu
test "$GIT_TERMINAL_PROMPT" = 0
test "$SSH_ASKPASS_REQUIRE" = never
test "$GIT_ASKPASS" = /usr/bin/false
case "$GIT_SSH_COMMAND" in *BatchMode=yes*) ;; *) exit 1 ;; esac
echo reached > "$HOME/started"
sleep 10
echo leaked > "$HOME/escaped"
"#);
    git(&repo, &["config", "remote.origin.uploadpack", host.0.join("bin/slow").to_str().unwrap()]);
    host.ok(&["projects", "bases", &id]);
    host.ok(&["projects", "create", &id, "Local", "--latest", field(&choices, "key")]);
    host.fails(&["projects", "create", &id, "Absent", "--latest", key, "--agent", "none"]);
    assert!(!host.0.join("started").exists());
    create("Slow");
    assert!(host.0.join("started").exists());
    git(&repo, &["config", "--unset", "remote.origin.uploadpack"]);
    fs::rename(host.0.join("remote.git"), host.0.join("away")).unwrap();
    create("Offline");
    assert!(!host.0.join("escaped").exists());
}

#[test]
fn a_chat_named_as_the_agent_starts_with_its_first_words_once_and_one_not_offered_is_refused() {
    let (here, there) = (Host::new(), Host::new());
    there.install("bin/claude", include_str!("../chat/claude.pl"));
    there.install("bin/codex", RECORD);
    let repo = there.repo();
    // Claude Code's own record trusts the repository, and so its worktrees.
    std::fs::write(there.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, repo.canonicalize().unwrap().display())).unwrap();
    let source = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    here.bridge_to(&there);
    // Those installed: Antigravity is not there.
    let list = here.ok(&["--on", "studio", "projects", "list"]);
    assert!(list.contains(r#""chatAgents":["claude","codex"]"#), "{list}");
    let said = |terminal: u64, words: &str| {
        let mut read = String::new();
        until(|| {
            read = there.run(&["chat", "read", &terminal.to_string(), "--json"]).stdout.iter().map(|&b| b as char).collect();
            read.contains("You said: ")
        });
        assert_eq!(read.matches(r#""kind":"user""#).count(), 1, "{read}");
        assert!(read.contains(&format!(r#""text":"{words}""#)), "{read}");
        read
    };
    // A new workspace there, its first words the chat's first message.
    let created = here.ok(&["--on", "studio", "projects", "create", id, "", "--agent", "chat:claude", "--task", "Count the frames"]);
    let terminal = integer(&created, "terminal");
    said(terminal, "Count the frames");
    assert!(there.ok(&["layout"]).contains(&format!("chat {terminal} ")));
    // The same slot asked for again opens nothing and sends nothing.
    let bases = there.ok(&["projects", "bases", id]);
    let folder = PathBuf::from(field(&bases, "destination")).join("count-the-frames");
    let again = there.core(&["open-created", id, folder.to_str().unwrap(), "", "chat:claude", "chat:claude", "Count the frames", "Count the frames"]);
    assert_eq!(again[0], 4);
    std::thread::sleep(std::time::Duration::from_millis(300));
    said(terminal, "Count the frames");
    // Words that are a dash are the words, not a request to read them.
    let dash = String::from_utf8_lossy(&there.core(&["share", id, "Dash", "chat:claude", "chat:claude", "-"])).into_owned();
    let dash = dash.split_once(r#""terminal":"#).unwrap().1.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    said(dash, "-");
    // Shared here, without words; and `+` in a workspace, one word.
    let shared = there.ok(&["projects", "share", id, "Talk", "--agent", "chat:claude"]);
    let talk = integer(&shared, "terminal");
    until(|| there.run(&["chat", "read", &talk.to_string()]).status.success());
    let plus = here.ok(&["--on", "studio", "open", "--", "chat:claude"]);
    until(|| there.run(&["chat", "read", plus.trim()]).status.success());
    // Not offered: refused in plain words, nothing made.
    let before = there.ok(&["projects", "list"]);
    for agent in ["chat:antigravity", "chat:pi", "chat:nobody"] {
        let why = here.fails(&["--on", "studio", "projects", "share", id, "", "--agent", agent, "--task", "Hello"]);
        assert!(why.contains("chat"), "{agent}: {why}");
        there.fails(&["projects", "create", id, "Elsewhere", "--agent", agent]);
    }
    assert!(here.fails(&["--on", "studio", "open", "--", "chat:antigravity"]).contains("Antigravity is not installed on this computer"));
    assert_eq!(there.ok(&["projects", "list"]), before);
}

#[test]
fn each_agent_is_told_the_model_and_effort_chosen_by_its_own_flags_on_its_computer() {
    let (here, there) = (Host::new(), Host::new());
    let repo = there.repo();
    let source = there.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    for name in ["claude", "codex", "opencode", "pi", "agy"] {
        there.install(&format!("bin/{name}"), RECORD);
    }
    here.bridge_to(&there);
    let list = here.ok(&["--on", "studio", "projects", "list"]);
    assert!(list.contains(r#""agentModels":true"#), "{list}");
    // As each agent's own command line takes them, before the first words.
    let told = [
        ("claude", "claude-haiku-5-5", "high", "--model\0claude-haiku-5-5\0--effort\0high\0"),
        ("codex", "gpt-6", "low", "--model\0gpt-6\0-c\0model_reasoning_effort=\"low\"\0"),
        ("pi", "anthropic/claude-haiku-5-5", "minimal", "--model\0anthropic/claude-haiku-5-5\0--thinking\0minimal\0"),
        ("opencode", "anthropic/claude-haiku-5-5", "", "--model\0anthropic/claude-haiku-5-5\0"),
        ("agy", "gemini-4-neon-xhigh", "xhigh", "--model\0gemini-4-neon-xhigh\0--effort\0xhigh\0"),
    ];
    for (i, (agent, model, effort, flags)) in told.into_iter().enumerate() {
        let command = if i % 2 == 0 { "create" } else { "share" };
        let mut args = vec!["--on", "studio", "projects", command, id, agent, "--agent", agent, "--model", model, "--task", "Fix it"];
        if !effort.is_empty() {
            args.extend(["--effort", effort]);
        }
        let n = integer(&here.ok(&args), "terminal");
        let task = match agent {
            "opencode" => "--prompt=Fix it\0",
            "agy" => "--prompt-interactive=Fix it\0",
            _ => "--\0Fix it\0",
        };
        assert_eq!(recorded(&there, n), format!("{flags}{task}"), "{agent}");
    }
    // Without first words too.
    let plain = here.ok(&["--on", "studio", "projects", "share", id, "Plain", "--agent", "claude", "--model", "claude-haiku-5-5"]);
    assert_eq!(recorded(&there, integer(&plain, "terminal")), "--model\0claude-haiku-5-5\0");
    // A model is a name from its list: never a flag, nor words, nor an
    // effort without a model or one that is no level.
    let layout = there.ok(&["layout"]);
    for bad in [
        &["--agent", "claude", "--model", "--dangerously-skip-permissions"][..],
        &["--agent", "claude", "--model", "two words"],
        &["--agent", "claude", "--effort", "high"],
        &["--agent", "claude", "--model", "claude-haiku-5-5", "--effort", "loud"],
        &["--model", "claude-haiku-5-5"],
    ] {
        let mut args = vec!["--on", "studio", "projects", "share", id, "Refused"];
        args.extend(bad);
        assert!(here.fails(&args).contains("--model MODEL"), "{bad:?}");
    }
    assert_eq!(there.ok(&["layout"]), layout);
}
