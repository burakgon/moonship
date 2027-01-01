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
    until(|| filled(&host.0.join(format!("{terminal}.ready"))));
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

/// The same without a project: in the very folder it is asked for, on the
/// computer that has it, and one more tab where something is there already.
#[test]
fn work_without_a_project_starts_with_its_agent_its_model_and_its_first_words() {
    let (here, there) = (Host::new(), Host::new());
    for name in ["claude", "codex"] {
        there.install(&format!("bin/{name}"), RECORD);
    }
    here.bridge_to(&there);
    let notes = there.0.join("Notes");
    fs::create_dir(&notes).unwrap();
    let temp = |words: &[&str]| here.ok(&[&["--on", "studio", "projects", "temp"], words].concat());
    let folder = |answer: &str| fs::read_to_string(there.0.join(format!("{}.ready", integer(answer, "terminal")))).unwrap().trim_end().to_owned();
    let first = temp(&[notes.to_str().unwrap(), "--agent", "claude", "--model", "fable", "--effort", "high", "--task", "--sort them"]);
    assert_eq!(first, format!(r#"{{"version":1,"terminal":1,"id":"{}"}}"#, field(&first, "id")));
    assert_eq!(recorded(&there, 1), "--model\0fable\0--effort\0high\0--\0--sort them\0");
    assert_eq!(folder(&first), notes.to_str().unwrap());
    // Its words from the standard input, and with no folder in the home.
    let read = |words: &[&str]| {
        let mut child = here.command(&[&["--on", "studio", "projects", "temp"], words].concat()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(b"and those").unwrap();
        let answer = child.wait_with_output().unwrap();
        assert!(answer.status.success());
        String::from_utf8(answer.stdout).unwrap()
    };
    let second = read(&["~/Notes", "--agent", "codex", "--task", "-"]);
    assert_eq!(field(&second, "id"), field(&first, "id"));
    assert_eq!((recorded(&there, 2).as_str(), folder(&second).as_str()), ("--\0and those\0", notes.to_str().unwrap()));
    let home = read(&["--agent", "codex", "--task", "-"]);
    assert_eq!((recorded(&there, 3).as_str(), folder(&home).as_str()), ("--\0and those\0", there.0.to_str().unwrap()));
    let list = there.ok(&["projects", "list"]);
    assert!(list.contains(r#""workspaces":[]"#) && super::temps::temps(&list).contains(r#""terminals":[1,2]"#) && super::temps::temps(&list).contains(r#""terminals":[3]"#), "{list}");
    // What cannot start leaves nothing behind.
    let other = there.0.join("Other");
    fs::create_dir(&other).unwrap();
    for words in [&["--agent", "pi"][..], &["--agent", "claude", "--model", "a b"], &["--task", "test"], &["--agent", "codex", "--base", &"a".repeat(64)], &["--agent"], &["--name", "Sort"]] {
        there.fails(&[&["projects", "temp", other.to_str().unwrap()], words].concat());
    }
    assert_eq!(there.core(&["temp", other.to_str().unwrap(), "codex", "/bin/sh", "test"])[0], 4);
    assert_eq!(there.ok(&["projects", "list"]), list);
    assert_eq!(here.ok(&["layout"]), "");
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
fn a_new_workspace_starts_a_profile_with_the_model_and_effort_of_that_start_alone_and_its_first_words_and_keeps_no_task() {
    let host = Host::new();
    host.install("bin/claude", RECORD);
    let (_, id) = host.saved_repo();
    let file = host.0.join("config/profiles");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let as_set_up = "[claude@work]\narguments = --chrome\n";
    fs::write(&file, as_set_up).unwrap();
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
    assert_eq!(fs::read_to_string(&file).unwrap(), as_set_up);
    assert!(!host.0.join("Moonship Workspaces").exists());
    // The profile as it is set up, the model and effort of this start, and
    // the first words in the agent's own.
    for (n, command) in ["create", "share"].into_iter().enumerate() {
        let reply = host.ok(&["projects", command, &id, &format!("Fix {n}"), "--agent", "agent:claude@work", "--model", "fable", "--effort", "high", "--task", "--fix the build"]);
        let terminal = integer(&reply, "terminal");
        assert_eq!(recorded(&host, terminal), "--chrome\0--model\0fable\0--effort\0high\0--\0--fix the build\0");
    }
    // Which are of those starts alone; the Terminals run in the profile.
    assert_eq!(fs::read_to_string(&file).unwrap(), as_set_up);
    let layout = host.ok(&["layout"]);
    assert_eq!(layout.lines().filter(|line| line.starts_with("profile ") && line.ends_with(" claude@work")).count(), 2, "{layout}");
    // The next, which says none, starts as the profile is set up.
    let reply = host.ok(&["projects", "share", &id, "Go on", "--agent", "agent:claude@work", "--task", "go on"]);
    assert_eq!(recorded(&host, integer(&reply, "terminal")), "--chrome\0--\0go on\0");
    // One that has a model of its own starts with it, whatever another
    // start was told; and no model, said on purpose, is the agent's own
    // choice for that start, and leaves the profile its own too.
    host.ok(&["profiles", "set", "claude@work", "model", "fable"]);
    let with_its_own = "[claude@work]\narguments = --chrome\nmodel = fable\n";
    assert_eq!(fs::read_to_string(&file).unwrap(), with_its_own);
    for (n, command) in ["create", "share"].into_iter().enumerate() {
        for (name, said, told) in [("Quick", &["--model", "haiku"][..], "--model\0haiku\0"), ("As it is", &["--model", ""], ""), ("As set up", &[], "--model\0fable\0")] {
            let reply = host.ok(&[&["projects", command, &id, &format!("{name} {n}"), "--agent", "agent:claude@work"][..], said, &["--task", "--as it is"]].concat());
            assert_eq!(recorded(&host, integer(&reply, "terminal")), format!("--chrome\0{told}--\0--as it is\0"), "{command} {name}");
            assert_eq!(fs::read_to_string(&file).unwrap(), with_its_own, "{command} {name}");
        }
    }
    // An agent named as it is installed gets no lines of its own by it.
    let reply = host.ok(&["projects", "share", &id, "Plain", "--agent", "agent:claude", "--model", "opus", "--task", "plain"]);
    assert_eq!(recorded(&host, integer(&reply, "terminal")), "--model\0opus\0--\0plain\0");
    let reply = host.ok(&["projects", "share", &id, "Plain Too", "--agent", "claude", "--model", "", "--task", "plain"]);
    assert_eq!(recorded(&host, integer(&reply, "terminal")), "--\0plain\0");
    assert_eq!(fs::read_to_string(&file).unwrap(), with_its_own);
    // The first words are not kept for a restore.
    host.ok(&["shutdown"]);
    let mut left = vec![host.0.join("state")];
    while let Some(at) = left.pop() {
        if at.is_dir() {
            left.extend(fs::read_dir(&at).unwrap().flatten().map(|entry| entry.path()));
        } else {
            assert!(!fs::read(&at).unwrap().windows(9).any(|w| w == b"fix the b"), "{at:?}");
        }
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
    watcher.next_revision(first);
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
    // That name is one that a person gave it from now on.
    let root = there.ok(&["projects", "rename", main, "My checkout"]);
    let given = [r#""name":"main""#, r#""name":"My checkout""#].map(|name| root.split_once(name).or(closed.split_once(name)).unwrap());
    assert_eq!(given[1].1.replacen(r#","named":true"#, "", 1), given[0].1);
    assert_eq!(given[1].0, given[0].0);
}

/// A list calls work by the title its conversation has, but where a person
/// said what it is called: which of the two a name is, is told with it.
#[test]
fn the_list_says_which_names_a_person_gave_and_which_a_task_did() {
    let host = Host::new();
    host.install("bin/pi", RECORD);
    let repo = host.repo();
    let source = host.ok(&["projects", "add", repo.to_str().unwrap()]);
    let id = field(&source, "id");
    let given = || -> Vec<String> {
        let list = host.ok(&["projects", "list"]);
        list.split(r#"{"id":"#).filter(|row| row.contains(r#""named":true"#)).map(|row| field(row, "name").to_owned()).collect()
    };
    let begun: Vec<String> = ["create", "share"].map(|how| field(&host.ok(&["projects", how, id, "", "--agent", "pi", "--task", "Improve search"]), "name").to_owned()).into();
    assert_eq!(begun, ["Improve search", "Improve search 2"]);
    assert!(given().is_empty());
    host.ok(&["projects", "create", id, "Faster", "--agent", "pi", "--task", "Improve search"]);
    host.ok(&["projects", "share", id, "Beside it"]);
    assert_eq!(given(), ["Faster", "Beside it"]);
    // One named anew; and all of it is so with the next version of Moonship.
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":"#).find(|row| row.contains(r#""name":"Improve search""#)).unwrap();
    host.ok(&["projects", "rename", row.split('"').nth(1).unwrap(), "Search as you type"]);
    host.ok(&["handoff"]);
    assert_eq!(given(), ["Search as you type", "Faster", "Beside it"]);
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

#[test]
fn the_branches_come_with_how_many_files_of_the_projects_own_folder_are_not_committed() {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    let told = |list: &str| list.rsplit_once(r#","changed":"#).map(|(_, rest)| rest.trim_end_matches('}').to_owned());
    assert_eq!(told(&host.ok(&["projects", "bases", &id])).as_deref(), Some("0"));
    // One changed twice, in the index and after, is one; new files count,
    // each of a new folder too, and what Git ignores does not.
    fs::write(repo.join("README"), "one\n").unwrap();
    git(&repo, &["add", "README"]);
    fs::write(repo.join("README"), "two\n").unwrap();
    fs::create_dir(repo.join("notes")).unwrap();
    fs::write(repo.join("notes/a"), "a").unwrap();
    fs::write(repo.join("notes/b"), "b").unwrap();
    fs::write(repo.join(".git/info/exclude"), "left-out\n").unwrap();
    fs::write(repo.join("left-out"), "x").unwrap();
    assert_eq!(told(&host.ok(&["projects", "bases", &id])).as_deref(), Some("3"));
}

pub(super) fn remote(host: &Host) -> (PathBuf, String) {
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

/// What `projects bases` says of each branch it lists, by its name.
fn said_of<'a>(choices: &'a str, branch: &str) -> &'a str {
    let base = choices.split(r#"{"key":"#).skip(1).find(|base| field(base, "name") == branch).unwrap_or_else(|| panic!("no {branch} in {choices}"));
    field(base, "detail")
}

#[test]
fn a_workspace_made_from_no_base_of_ones_own_starts_from_the_projects_usual_branch_whatever_is_checked_out() {
    let host = Host::new();
    let (repo, id) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let tip = |branch: &str| fs::read_to_string(repo.join(".git/refs/heads").join(branch)).unwrap().trim().to_owned();
    let bases = |id: &str| host.ok(&["projects", "bases", id]);
    let made = |id: &str, name: &str, args: &[&str]| field(&host.ok(&[&["projects", "create", id, name][..], args].concat()), "head").to_owned();
    // The usual one, checked out: the first of them, which says so.
    let choices = bases(&id);
    assert_eq!((said_of(&choices, "main"), field(choices.split_once(r#""bases":["#).unwrap().1, "name")), ("Current branch", "main"));
    assert_eq!(made(&id, "First", &[]), tip("main"));
    // Another one is, half done: new work starts from main all the same,
    // and the list says which that is.
    git(&repo, &["switch", "-qc", "half-done"]);
    git(&repo, &["commit", "-qm", "Half done", "--allow-empty"]);
    assert_eq!((said_of(&bases(&id), "half-done"), said_of(&bases(&id), "main")), ("Current branch", "Default branch"));
    assert_eq!(made(&id, "Second", &[]), tip("main"));
    // The branch the project's settings start new work from comes first, by
    // whichever of its workspaces it is asked.
    git(&repo, &["branch", "-q", "release", "main"]);
    git(&repo, &["switch", "-q", "release"]);
    git(&repo, &["commit", "-qm", "Release", "--allow-empty"]);
    git(&repo, &["switch", "-q", "half-done"]);
    host.ok(&["projects", "settings", root, "start", "release"]);
    let list = host.ok(&["projects", "list"]);
    let own = list.split(r#"{"id":""#).find(|row| row.contains(r#""branch":"ms/first""#)).and_then(|row| row.split('"').next()).unwrap();
    for (id, name) in [(id.as_str(), "Third"), (own, "Fourth")] {
        let choices = bases(id);
        assert_eq!((said_of(&choices, "release"), choices.matches("Default branch").count()), ("Default branch", 1), "{choices}");
        assert_eq!(made(id, name, &[]), tip("release"), "{name}");
    }
    // One said is that one, as before; and so is a commit.
    let choices = bases(&id);
    assert_eq!(made(&id, "Fifth", &["--base", field(&choices, "key")]), tip("half-done"));
    assert_eq!(made(&id, "Sixth", &["--commit", &tip("half-done")]), tip("half-done"));
}

#[test]
fn from_no_base_of_ones_own_the_newest_of_a_branch_on_the_server_is_taken() {
    let host = Host::new();
    let (repo, id) = remote(&host);
    let other = host.0.join("Other");
    git(&repo, &["clone", "-q", "../remote.git", other.to_str().unwrap()]);
    git(&other, &["commit", "-qm", "Advance only on the server", "--allow-empty"]);
    git(&other, &["push", "-q", "origin", "main"]);
    let newest = fs::read_to_string(other.join(".git/refs/heads/main")).unwrap();
    let chosen = fs::read_to_string(repo.join(".git/refs/heads/main")).unwrap();
    git(&repo, &["switch", "-qc", "half-done"]);
    // A commit said is that commit, however far the server has gone on.
    let made = host.ok(&["projects", "create", &id, "Exact", "--commit", chosen.trim()]);
    assert_eq!((field(&made, "head"), field(&made, "baseStatus")), (chosen.trim(), "local"), "{made}");
    assert_eq!(fs::read_to_string(repo.join(".git/refs/heads/ms/exact")).unwrap(), chosen);
    let made = host.ok(&["projects", "create", &id, "Fresh"]);
    assert_eq!((field(&made, "head"), field(&made, "baseStatus")), (newest.trim(), "fetched"), "{made}");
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

#[test]
fn a_branch_named_by_a_person_and_a_commit_make_a_workspace_that_is_kept_also_from_another_computer() {
    let (here, there) = (Host::new(), Host::new());
    let (repo, id) = there.saved_repo();
    git(&repo, &["commit", "--quiet", "--allow-empty", "-m", "Second"]);
    let first = git_out(&repo, &["rev-parse", "HEAD~1"]);
    here.bridge_to(&there);
    // Its newest commits, for Start from.
    let commits = here.ok(&["--on", "studio", "projects", "commits", &id]);
    assert!(commits.contains(r#""subject":"Second""#) && commits.contains(&first), "{commits}");
    // A name, a branch of a person's own and a commit: the workspace is
    // kept with exactly those, though its branch says nothing of its name.
    let reply = here.ok(&["--on", "studio", "projects", "create", &id, "Fix the cart", "--commit", &first[..8], "--branch", "fix/41-cart"]);
    assert_eq!(field(&reply, "name"), "Fix the cart");
    let list = there.ok(&["projects", "list"]);
    assert!(list.contains(r#""branch":"fix/41-cart""#) && list.contains(r#""name":"Fix the cart""#), "{list}");
    assert_eq!(git_out(&repo, &["rev-parse", "fix/41-cart"]), first);
    // What is not a branch's name or not a commit here is refused in words,
    // and nothing is made.
    let refused = here.fails(&["--on", "studio", "projects", "create", &id, "Odd", "--branch", "a..b"]);
    assert!(refused.contains("cannot name a branch"), "{refused}");
    let missing = here.fails(&["--on", "studio", "projects", "create", &id, "Odd", "--commit", "deadbeef"]);
    assert!(missing.contains("No commit deadbeef"), "{missing}");
    assert!(!there.ok(&["projects", "list"]).contains("Odd"));
}

fn git_out(folder: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new(crate::which::git()).current_dir(folder).args(args).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}
