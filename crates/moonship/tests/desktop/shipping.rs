//! From what an agent changed to a pull request: the panel at the right,
//! against real repositories, a server in a folder and a stand-in for gh.
use super::*;
use std::path::{Path, PathBuf};

const RETURN: &str = "key down 24 100000 0d 0d 0d";
const ESCAPE: &str = "key down 35 0 1b 1b 1b";

/// GitHub's answer is a file. What was asked is one as well.
const GH: &str = r#"#!/bin/sh
case "$1 $2" in
    "auth status") [ ! -f "$HOME/signed-out" ] ;;
    *) cat >> "$HOME/asked"; echo >> "$HOME/asked"; while [ -f "$HOME/wait" ]; do sleep 0.05; done; cat "$HOME/reply" ;;
esac
"#;

struct Ship {
    app: App,
    host: Client,
    folder: PathBuf,
}

fn git_in(folder: &Path, home: &Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git")
        .current_dir(folder)
        .env_clear()
        .env("HOME", home)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// A repository with three files and a shell in it, and somebody who can
/// commit.
fn repository(host: &Client, name: &str) -> PathBuf {
    let folder = host.0.join(name);
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(host.0.join(".gitconfig"), "[user]\nname = Alex\nemail = alex@example.invalid\n[init]\ndefaultBranch = main\n").unwrap();
    git_in(&folder, &host.0, &["init", "-q"]);
    for (path, text) in [("README.md", "one\n"), ("src/draw.rs", "one\ntwo\n"), ("src/pane.rs", "one\n")] {
        std::fs::write(folder.join(path), text).unwrap();
    }
    git_in(&folder, &host.0, &["add", "."]);
    git_in(&folder, &host.0, &["commit", "-qm", "Start"]);
    folder
}

fn shell_in(host: &Client, folder: &Path) -> String {
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

impl Ship {
    /// On a branch of its own, with a server in a folder.
    fn new() -> Self {
        Self::with(|_, _| {})
    }

    fn with(prepare: impl FnOnce(&Client, &Path)) -> Self {
        let host = Client::new();
        install_in(&host, "gh", GH);
        let folder = repository(&host, "Orbit");
        git_in(&host.0, &host.0, &["init", "-q", "--bare", "server.git"]);
        git_in(&folder, &host.0, &["remote", "add", "origin", host.0.join("server.git").to_str().unwrap()]);
        git_in(&folder, &host.0, &["push", "-q", "origin", "main"]);
        git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
        shell_in(&host, &folder);
        prepare(&host, &folder);
        host.ok(&["focus", "1"]);
        let mut app = App::start(&host, &["app", "--control"]);
        app.ask("resize 1280 800");
        app.ask("focus in");
        see(&mut app, "\nship-branch ");
        Self { app, host, folder }
    }

    /// The same at github.com, where everything is pushed, and what that
    /// tells of it.
    fn at_github(pull: &str) -> Self {
        Self::with(|host, folder| {
            std::fs::write(folder.join("src/draw.rs"), "one\n").unwrap();
            git_in(folder, &host.0, &["commit", "-qam", "Draw less"]);
            git_in(folder, &host.0, &["remote", "set-url", "origin", "git@github.com:team/Orbit.git"]);
            git_in(folder, &host.0, &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
            github_says(host, folder, pull);
        })
    }

    fn git(&self, args: &[&str]) -> String {
        git_in(&self.folder, &self.host.0, args)
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.folder.join(path), text).unwrap();
    }

    /// A command runs in the shell and ends.
    fn stir(&self) {
        self.host.ok(&["write", "1", "/bin/sleep 0.2\r"]);
    }

    #[track_caller]
    fn see(&mut self, what: &str) {
        see(&mut self.app, what);
    }

    /// What the panel says of itself, a line each.
    fn panel(&mut self) -> Vec<String> {
        self.app.scene().lines().filter_map(|line| line.strip_prefix("ship-")).map(|line| {
            let words: Vec<_> = line.split(' ').collect();
            let at = words.windows(4).position(|four| four.iter().all(|word| word.parse::<i32>().is_ok())).unwrap();
            // A row's number is a number too.
            let at = if words.len() > at + 4 && words[at + 4].parse::<i32>().is_ok() && matches!(words[0], "file" | "commit" | "box") { at + 1 } else { at };
            [&words[..at], &words[at + 4..]].concat().join(" ")
        }).collect()
    }

    fn message(&mut self) -> String {
        self.panel().into_iter().find_map(|line| line.strip_prefix("message").map(|text| text.trim().to_owned())).expect("a message")
    }

    fn asked(&self) -> usize {
        std::fs::read_to_string(self.host.0.join("asked")).map_or(0, |text| text.lines().filter(|line| line.contains("repository(owner:")).count())
    }
}

/// `pull` is empty, or its state and its checks.
fn github_says(host: &Client, folder: &Path, pull: &str) {
    let hash = |name: &str| git_in(folder, &host.0, &["rev-parse", name]);
    let (head, base) = (hash("topic"), hash("main"));
    let row = pull.split_once(' ').map_or_else(String::new, |(state, checks)| {
        format!(
            r#"{{"number":128,"url":"https://github.com/team/Orbit/pull/128","title":"Draw less","isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main","state":"{state}","isDraft":false,"commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"{checks}"}}}}}}]}}}}"#
        )
    });
    let reply = format!(
        r#"{{"data":{{"repository":{{"id":"R_1","nameWithOwner":"team/Orbit","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},"base":{{"name":"main","target":{{"oid":"{base}"}}}},"head":{{"name":"topic","target":{{"oid":"{head}"}}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[{row}],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#
    );
    std::fs::write(host.0.join("reply"), reply).unwrap();
}

#[test]
fn the_panel_follows_the_branch_the_files_and_the_commits() {
    let mut ship = Ship::new();
    assert_eq!(ship.panel(), ["branch topic from main", "empty No changes"]);
    ship.write("src/draw.rs", "one\nTWO\nthree\n");
    ship.write("notes.txt", "new\n");
    ship.stir();
    ship.see(" A notes.txt +1\n");
    assert_eq!(ship.panel(), [
        "branch topic from main", "next Commit 2 files…", "more Other steps", "files 2 files +3 −1", "file 0 A notes.txt +1", "file 1 M src/draw.rs +2 −1",
    ]);
    ship.git(&["add", "."]);
    ship.git(&["commit", "-qm", "Draw three"]);
    ship.stir();
    ship.see(" Push 1 commit\n");
    assert_eq!(ship.panel(), ["branch topic from main", "next Push 1 commit", "more Other steps", "commits 1 commit since main +3 −1", "commit 0 Draw three | now"]);
    // Another branch is another answer, told by the computer itself.
    ship.git(&["switch", "-q", "main"]);
    ship.see("\nship-empty ");
    assert_eq!(ship.panel(), ["branch main", "empty No changes"]);
}

#[test]
fn a_press_opens_the_diff_of_a_file_or_a_commit_and_marks_its_row() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("src/pane.rs"), "only in the commit\n").unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Change the pane"]);
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::write(folder.join("src/draw.rs"), "one\nonly on disk\n").unwrap();
    });
    ship.see("\nship-file 1 ");
    ship.app.click("ship-file 1");
    ship.see(" src/draw.rs +1 −1 front\n");
    until(|| ship.app.ask("copy").contains("+only on disk"));
    assert!(!ship.app.ask("copy").contains("only in the commit"));
    ship.app.click("ship-file 0");
    ship.see(" README.md +1 −1 front\n");
    assert!(!ship.app.scene().contains("src/draw.rs +1 −1 front"));
    ship.app.click("ship-commit 0");
    ship.see("Change the pane | now front\n");
    until(|| ship.app.ask("copy").contains("+only in the commit"));
    // It is one tab, and the Terminal is behind it.
    assert_eq!(ship.app.scene().matches("\nreview-tab ").count(), 1);
    ship.app.click("review-tab-close changes");
    assert!(!ship.app.scene().contains(" front\nship"), "{}", ship.app.scene());
    ship.app.ask("commit still-here");
    until(|| ship.host.ok(&["read", "1"]).contains("still-here"));
}

#[test]
fn a_right_click_on_a_file_offers_its_diff_itself_and_its_path() {
    let mut ship = Ship::with(|_, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::remove_file(folder.join("src/pane.rs")).unwrap();
    });
    ship.see("\nship-file 1 ");
    assert_eq!(ship.app.menu_of("ship-file 0"), ["Open Diff", "Open File", "Copy Path"]);
    ship.app.choose("Copy Path");
    assert!(ship.app.ask("pasteboard").contains("/Orbit/README.md"));
    ship.app.right_click("ship-file 0");
    ship.app.choose("Open File");
    ship.see("\nfile-tab README.md ");
    // One that is gone can only be compared.
    assert_eq!(ship.app.menu_of("ship-file 1"), ["Open Diff", "Copy Path"]);
    ship.app.choose("Open Diff");
    ship.see(" D src/pane.rs −1 front\n");
}

#[test]
fn nothing_blinks_while_an_agent_writes() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("README.md"), "two\n").unwrap());
    ship.see("\nship-file 0 ");
    ship.host.ok(&["write", "1", "printf '\\033]7501;state=working:app=claude\\007'\r"]);
    until(|| ship.app.row("local.Orbit").is_some_and(|row| row.state == "working"));
    // Nothing is pressed and nothing ends: an agent in sight is enough.
    for n in 0..60 {
        ship.write(&format!("src/new_{n:02}.rs"), "x\n");
        let panel = ship.panel();
        assert!(panel.iter().any(|line| line.starts_with("next Commit ")) && panel.iter().any(|line| line == "file 0 M README.md +1 −1"), "{panel:?}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    ship.see(" 61 files ");
}

#[test]
fn a_workspace_without_git_says_so_and_each_keeps_its_own() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::create_dir(host.0.join("Plain")).unwrap();
        shell_in(host, &host.0.join("Plain"));
    });
    ship.see("\nship-file 0 ");
    ship.app.click("workspace local.Plain");
    ship.see(" This folder has no Git repository.\n");
    assert_eq!(ship.panel().len(), 1);
    // The last answer is there with the click, before a new one can be.
    ship.app.click("workspace local.Orbit");
    assert!(ship.panel().contains(&"file 0 M README.md +1 −1".to_owned()), "{:?}", ship.panel());
}

#[test]
fn a_closed_panel_tells_the_lines_and_never_asks_github() {
    let mut ship = Ship::at_github("OPEN PENDING");
    ship.see("\nship-pull ");
    let asked = ship.asked();
    ship.app.ask("command 67");
    let scene = ship.app.scene();
    assert!(!scene.contains("\nship") && !scene.contains("\npanel "), "{scene}");
    ship.write("src/draw.rs", "one\ntwo\nthree\n");
    ship.stir();
    until(|| ship.app.scene().lines().any(|line| line.starts_with("button panel ") && line.ends_with(" +2")));
    assert_eq!(ship.asked(), asked);
    ship.app.click("button panel");
    assert!(ship.panel().contains(&"file 0 M src/draw.rs +2".to_owned()), "{:?}", ship.panel());
    ship.app.ask("command 67");
    assert!(!ship.app.scene().contains("\npanel "));
    // From the files it turns to the changes first.
    ship.app.ask("command 67");
    ship.app.click("button files");
    assert!(!ship.app.scene().contains("\nship"));
    ship.app.ask("command 67");
    assert!(ship.app.scene().contains("\nship-branch "));
}

#[test]
fn a_narrow_window_lays_the_panel_over_the_card() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("README.md"), "two\n").unwrap());
    ship.see("\nship-file 0 ");
    ship.app.ask("resize 620 700");
    let scene = ship.app.scene();
    assert!(!scene.contains("\npanel ") && scene.contains("\nbutton panel "), "{scene}");
    let pane = rect_of(&scene, "pane 1 ");
    ship.app.click("button panel");
    let scene = ship.app.scene();
    assert!(scene.contains("\npanel over "), "{scene}");
    assert_eq!(rect_of(&scene, "pane 1 "), pane, "the program's window stays as it is");
    // A press beside it puts it away and does nothing else.
    let [x, ..] = rect_of(&scene, "panel over ");
    ship.app.ask(&format!("click {} 400", x - 30));
    assert!(!ship.app.scene().contains("\npanel "));
    ship.app.ask("command 67");
    ship.app.click("ship-file 0");
    ship.see("\nreview-tab changes ");
    assert!(!ship.app.scene().contains("\npanel "));
    until(|| ship.app.ask("copy").contains("+two"));
}
