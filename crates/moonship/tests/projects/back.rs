//! Work without a project over a restart of the computer: what an agent has a
//! conversation in comes back with all its tabs, each in its own folder and in
//! no other, and a shell alone does not.
use super::made_up::{agent, claude, started};
use super::temps::{saved, temps};
use super::wrote;
use super::*;
use std::path::Path;

const CODEX: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";

/// The row without a project in `folder`, from its id on.
fn row(host: &Host, folder: &Path) -> Option<String> {
    let list = host.ok(&["projects", "list"]);
    let of = format!(r#""folder":{:?}"#, folder.to_str().unwrap());
    temps(&list).split(r#"{"id":""#).find(|row| row.contains(&of)).map(str::to_owned)
}

fn id(row: &str) -> &str {
    row.split('"').next().unwrap()
}

fn terminals(row: &str) -> Vec<String> {
    let ids = row.split_once(r#""terminals":["#).unwrap().1.split_once(']').unwrap().0;
    ids.split(',').filter(|id| !id.is_empty()).map(str::to_owned).collect()
}

fn comes_back(row: &Option<String>) -> bool {
    row.as_ref().is_some_and(|row| row.contains(r#""saved":true"#))
}

/// Three folders without a project: in the first a chat and a shell beside it,
/// in the second an agent in its own program, in the third a shell.
fn begun(host: &Host) -> [PathBuf; 3] {
    claude(&host.0);
    agent(&host.0, "codex");
    let folders = ["Notes", "Letters", "Scratch"].map(|name| host.0.join(name));
    folders.iter().for_each(|folder| std::fs::create_dir(folder).unwrap());
    let [notes, letters, scratch] = folders.each_ref().map(|folder| folder.to_str().unwrap());
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{notes:?}:{{"hasTrustDialogAccepted":true}}}}}}"#)).unwrap();
    let made = host.ok(&["projects", "temp", notes, "--agent", "chat:claude", "--task", "Write it down"]);
    host.ok(&["projects", "open", field(&made, "id")]);
    host.ok(&["projects", "temp", letters]);
    host.ok(&["write", "3", &format!("'{}' resume {CODEX}\r", host.0.join(".local/bin/codex").display())]);
    host.ok(&["projects", "temp", scratch]);
    until(|| comes_back(&row(host, &folders[0])) && comes_back(&row(host, &folders[1])));
    assert!(row(host, &folders[2]).is_some_and(|row| !row.contains(r#""saved""#)));
    until(|| read(host, "1").contains("Write it down"));
    folders
}

/// What was said in chat `id`: nothing while it is not there yet.
pub(super) fn read(host: &Host, id: &str) -> String {
    String::from_utf8_lossy(&host.run(&["chat", "read", id]).stdout).into_owned()
}

/// How often the agent's own program was started there.
fn resumed(host: &Host, folder: &Path) -> usize {
    started(&host.0).matches(&format!("codex resume {CODEX} in {}\n", folder.display())).count()
}

#[test]
fn a_conversation_without_a_project_comes_back_after_a_restart_with_its_tabs_and_a_shell_alone_does_not() {
    let host = Host::new();
    let [notes, letters, scratch] = begun(&host);
    let before = [&notes, &letters].map(|folder| id(&row(&host, folder).unwrap()).to_owned());
    let of_row = |id: &str| wrote::at(&host, wrote::WORKSPACE, id).map(|(wrote, _)| wrote);
    let times = before.each_ref().map(|id| of_row(id));
    assert!(times.iter().all(Option::is_some), "{times:?}");
    // Once more at once, before any of them told how it goes on: what came
    // back a moment ago comes back again.
    for turn in 1..=3 {
        host.ok(&["shutdown"]);
        // Until its tabs are there it stands in the list without any, and
        // nothing of it is saved.
        for (folder, before) in [&notes, &letters].into_iter().zip(&before) {
            let row = row(&host, folder).unwrap_or_else(|| panic!("{turn}: no {}", folder.display()));
            assert!(id(&row) == before && terminals(&row).is_empty() && row.contains(r#""saved":true"#), "{turn}: {row}");
        }
        assert!(row(&host, &scratch).is_none(), "{turn}");
        assert_eq!(host.ok(&["restore"]).lines().count(), 3, "{turn}");
        assert_eq!([&notes, &letters].map(|folder| terminals(&row(&host, folder).unwrap()).len()), [2, 1], "{turn}");
    }
    let list = host.ok(&["projects", "list"]);
    assert!(saved(&list).contains(r#""workspaces":[]"#) && !host.0.join("state/restore.projects").exists(), "{list}");
    assert_eq!(before.each_ref().map(|id| of_row(id)), times);
    // Each in its own folder, in its own conversation.
    until(|| resumed(&host, &letters) >= 2);
    let [chat, shell] = terminals(&row(&host, &notes).unwrap()).try_into().unwrap();
    until(|| read(&host, &chat).contains("Write it down"));
    host.ok(&["write", &shell, "pwd\r"]);
    until(|| host.ok(&["read", &shell]).contains(notes.to_str().unwrap()));
    host.ok(&["chat", "send", &chat, "And the rest"]);
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    until(|| log().contains("turn And the rest"));
    // With its last tab it goes for good.
    for terminal in [&chat, &shell] {
        host.ok(&["close", terminal]);
    }
    assert!(row(&host, &notes).is_none());
    host.ok(&["shutdown"]);
    assert_eq!(host.ok(&["restore"]).lines().count(), 1);
    assert!(row(&host, &notes).is_none() && row(&host, &letters).is_some());
}

/// As a drive that is not there when the computer has started again.
#[test]
fn a_conversation_whose_folder_is_away_says_so_and_goes_on_in_no_other() {
    let host = Host::new();
    let [notes, letters, _] = begun(&host);
    host.ok(&["shutdown"]);
    let away = |folder: &Path| folder.with_extension("away");
    for folder in [&notes, &letters] {
        std::fs::rename(folder, away(folder)).unwrap();
    }
    let before = started(&host.0);
    let not_woken = |id: &str| host.ok(&["status"]).lines().any(|line| line.starts_with(&format!("{id}\tasleep\t")) && line.ends_with("\tIt did not wake: Its folder is no longer there."));
    let mut back = [String::new(), String::new()];
    for turn in 1..=2 {
        // The shell beside the chat has nothing to come back for.
        assert_eq!(host.ok(&["restore"]).lines().count(), 2, "{turn}");
        back = [&notes, &letters].map(|folder| {
            let row = row(&host, folder).unwrap_or_else(|| panic!("{turn}: no {}", folder.display()));
            assert!(row.contains(r#""missing":true"#) && row.contains(r#""saved":true"#), "{turn}: {row}");
            let [terminal] = terminals(&row).try_into().unwrap();
            terminal
        });
        let [chat, codex] = &back;
        until(|| read(&host, chat).contains("Write it down"));
        assert!(not_woken(codex), "{turn}: {}", host.ok(&["status"]));
        assert_eq!(started(&host.0), before, "{turn}");
        if turn == 1 {
            host.ok(&["shutdown"]);
        }
    }
    let [chat, codex] = back;
    // Asked to go on, each says it again.
    host.ok(&["chat", "send", &chat, "And the rest"]);
    until(|| read(&host, &chat).contains("Its folder is not there"));
    host.run(&["wake", &codex]);
    until(|| not_woken(&codex));
    assert_eq!(started(&host.0), before);
    assert!(host.ok(&["projects", "list"]).contains(r#""workspaces":[]"#));
    // Once it is there again they go on.
    for folder in [&notes, &letters] {
        std::fs::rename(away(folder), folder).unwrap();
    }
    host.ok(&["wake", &codex]);
    until(|| resumed(&host, &letters) == 2);
    host.ok(&["chat", "send", &chat, "Now it is there"]);
    until(|| std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default().contains("turn Now it is there"));
    until(|| row(&host, &notes).is_some_and(|row| !row.contains("missing")));
}

#[test]
fn an_agent_whose_drive_is_away_goes_on_in_no_other_folder() {
    let host = Host::new();
    agent(&host.0, "codex");
    let folder = host.0.join("External");
    std::fs::create_dir(&folder).unwrap();
    let added = host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let opened = host.ok(&["projects", "open", field(&added, "id")]);
    let tab = integer(&opened, "terminal").to_string();
    host.ok(&["write", &tab, &format!("'{}' resume {CODEX}\r", host.0.join(".local/bin/codex").display())]);
    let saved = || std::fs::read(host.0.join("state/restore")).unwrap().windows(CODEX.len()).any(|s| s == CODEX.as_bytes());
    until(|| resumed(&host, &folder) == 1 && saved());
    host.ok(&["shutdown"]);
    std::fs::rename(&folder, host.0.join("away")).unwrap();
    let id = host.ok(&["restore"]);
    assert!(!id.is_empty());
    until(|| started(&host.0).lines().count() > 1 || host.ok(&["status"]).contains("\tasleep\t") || !saved());
    let log = started(&host.0);
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(saved(), "the agent is no longer in the saved layout");
}
