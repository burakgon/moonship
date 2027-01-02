//! From what an agent changed to a pull request: the panel at the right,
//! against real repositories, a server in a folder and a stand-in for gh.
use super::*;
use std::path::{Path, PathBuf};

pub(super) const RETURN: &str = "key down 24 100000 0d 0d 0d";
const ESCAPE: &str = "key down 35 0 1b 1b 1b";

/// GitHub's answer is a file. What was asked is one as well.
pub(super) const GH: &str = r#"#!/bin/sh
case "$1 $2" in
    "auth status" | "auth token") [ ! -f "$HOME/signed-out" ] ;;
    *)
        input=$(cat)
        case "$input" in
            *'createPullRequest('*)
                printf '%s\n' "$input" >> "$HOME/writes"
                while [ -f "$HOME/wait" ] || [ -f "$HOME/slow" ]; do sleep 0.05; done
                [ ! -f "$HOME/refuses" ] || exit 1
                # It opens, but the answer is lost and nobody sees it yet.
                [ ! -f "$HOME/lost" ] || { mv "$HOME/after" "$HOME/later"; exit 1; }
                cp "$HOME/after" "$HOME/reply"
                cat "$HOME/created" ;;
            *)
                printf '%s\n' "$input" >> "$HOME/asked"
                while [ -f "$HOME/wait" ]; do sleep 0.05; done
                cat "$HOME/reply"
                [ ! -f "$HOME/later" ] || mv "$HOME/later" "$HOME/reply" ;;
        esac ;;
esac
"#;

struct Ship {
    app: App,
    host: Client,
    folder: PathBuf,
}

pub(super) fn git_in(folder: &Path, home: &Path, args: &[&str]) -> String {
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
pub(super) fn repository(host: &Client, name: &str) -> PathBuf {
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

pub(super) fn shell_in(host: &Client, folder: &Path) -> String {
    let out = host.command(&["open", "--tab", "--", "/bin/sh"]).current_dir(folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// The files open in tabs, the one in front marked with a star, and how many
/// lines that one has with the line its caret is on.
fn open_files(app: &mut App) -> (Vec<String>, String) {
    let scene = app.scene();
    let tabs = scene.lines().filter_map(|line| line.strip_prefix("file-tab ")).map(|line| {
        let words: Vec<&str> = line.split(' ').collect();
        format!("{}{}", if words[5] == "true" { "*" } else { "" }, words[0])
    });
    let lines = scene.lines().find_map(|line| line.strip_prefix("files-lines ")).map(|line| line.split(' ').skip(1).take(2).collect::<Vec<_>>().join(" of "));
    (tabs.collect(), lines.unwrap_or_default())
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
        let app = Self::window(&host);
        Self { app, host, folder }
    }

    fn window(host: &Client) -> App {
        let mut app = App::start(host, &["app", "--control"]);
        app.ask("resize 1280 800");
        app.ask("focus in");
        see(&mut app, "\nship branch ");
        app
    }

    /// Quits as a person does, and opens the next window once `between` is
    /// done.
    fn next_window(&mut self, between: impl FnOnce(&Client)) {
        use std::io::Write;
        writeln!(self.app.child.stdin.as_mut().unwrap(), "quit").unwrap();
        until(|| self.app.child.try_wait().unwrap().is_some());
        between(&self.host);
        self.app = Self::window(&self.host);
    }

    /// How many workspaces have words that wait for the next window.
    fn waiting(&self) -> usize {
        std::fs::read_dir(self.host.0.join("state/commits")).map_or(0, Iterator::count)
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

    /// In one step, as an editor saves: a file that is written in place is empty
    /// for a moment, and the panel looks whenever it likes.
    fn write(&self, path: &str, text: &str) {
        let whole = self.folder.with_extension("saved");
        std::fs::write(&whole, text).unwrap();
        std::fs::rename(whole, self.folder.join(path)).unwrap();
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
        panel_of(&mut self.app)
    }

    /// What is written for a commit, and what of it is selected.
    fn message(&mut self) -> String {
        let panel = self.panel();
        let line = panel.iter().find_map(|line| line.strip_prefix("message ")).unwrap_or_else(|| panic!("no message: {panel:?}"));
        let (selected, text) = line.split_once("text").unwrap();
        // What it says while empty follows the text, after a bar.
        let text = text.trim();
        let text = match text.rfind("| ") {
            Some(at) => text[..at].trim(),
            None => text,
        };
        format!("{selected}{text}").trim().to_owned()
    }

    /// How often the panel asked GitHub of its branch: the page of pull
    /// requests' own reading of the open ones is not the panel's.
    fn asked(&self) -> usize {
        std::fs::read_to_string(self.host.0.join("asked")).map_or(0, |text| text.lines().filter(|line| line.contains("repository(owner:") && !line.contains("states:OPEN") && !line.contains("states:$states")).count())
    }
}

/// What the panel says of itself, a line each, without the places.
pub(super) fn panel_of(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let lines = scene.lines().filter(|line| !line.starts_with("ship panel "));
    lines.filter_map(|line| line.strip_prefix("ship-").or(line.strip_prefix("ship "))).map(|line| {
        let words: Vec<_> = line.split(' ').collect();
        let at = words.windows(4).position(|four| four.iter().all(|word| word.parse::<i32>().is_ok())).unwrap();
        // A row's number is a number too.
        let at = if words.len() > at + 4 && words[at + 4].parse::<i32>().is_ok() && matches!(words[0], "file" | "commit" | "box" | "repository" | "reason" | "settings" | "unread" | "stage-all" | "unstage-all" | "open-diff") { at + 1 } else { at };
        [&words[..at], &words[at + 4..]].concat().join(" ").trim_end().to_owned()
    }).collect()
}

/// `pull` is empty, or its state and its checks.
pub(super) fn github_says(host: &Client, folder: &Path, pull: &str) {
    std::fs::write(host.0.join("reply"), reply(host, folder, &pull_row(host, folder, pull, false))).unwrap();
}

/// What it answers once a pull request is opened there, and from then on.
pub(super) fn github_opens(host: &Client, folder: &Path, draft: bool) {
    let row = pull_row(host, folder, "OPEN PENDING", draft);
    std::fs::write(host.0.join("created"), format!(r#"{{"data":{{"createPullRequest":{{"pullRequest":{row}}}}}}}"#)).unwrap();
    std::fs::write(host.0.join("after"), reply(host, folder, &row)).unwrap();
}

fn pull_row(host: &Client, folder: &Path, pull: &str, draft: bool) -> String {
    let head = git_in(folder, &host.0, &["rev-parse", "topic"]);
    pull.split_once(' ').map_or_else(String::new, |(state, checks)| {
        format!(
            r#"{{"number":128,"url":"https://github.com/team/Orbit/pull/128","title":"Draw less","isCrossRepository":false,"headRefName":"topic","headRefOid":"{head}","baseRefName":"main","state":"{state}","isDraft":{draft},"commits":{{"nodes":[{{"commit":{{"oid":"{head}","statusCheckRollup":{{"state":"{checks}"}}}}}}]}}}}"#
        )
    })
}

fn reply(host: &Client, folder: &Path, row: &str) -> String {
    let hash = |name: &str| git_in(folder, &host.0, &["rev-parse", name]);
    let (head, base) = (hash("topic"), hash("main"));
    format!(
        r#"{{"data":{{"repository":{{"id":"R_1","nameWithOwner":"team/Orbit","viewerPermission":"WRITE","defaultBranchRef":{{"name":"main","target":{{"oid":"{base}"}}}},"base":{{"name":"main","target":{{"oid":"{base}"}}}},"head":{{"name":"topic","target":{{"oid":"{head}"}}}},"pullRequestTemplates":[],"pullRequests":{{"nodes":[{row}],"pageInfo":{{"hasNextPage":false}}}}}}}}}}"#
    )
}

#[test]
fn the_panel_follows_the_branch_the_files_and_the_commits() {
    let mut ship = Ship::new();
    // Nothing to do: the step that would come is dim, with why; the
    // branch's commits under it.
    let has = |panel: &[String], line: &str| panel.iter().any(|said| said == line);
    let panel = ship.panel();
    assert!(has(&panel, "branch topic from main") && has(&panel, "next Commit off") && has(&panel, "reason Nothing to commit."), "{panel:?}");
    ship.write("src/draw.rs", "one\nTWO\nthree\n");
    ship.write("notes.txt", "new\n");
    ship.stir();
    // A reading that began before the files were written can know one alone.
    until(|| has(&ship.panel(), "group CHANGES 2 | Stage All"));
    // One list, each file once with its tick: nothing is staged yet.
    let panel = ship.panel();
    assert!(has(&panel, "group CHANGES 2 | Stage All") && has(&panel, "file 0 A notes.txt +1") && has(&panel, "file 1 M src/draw.rs +2 −1"), "{panel:?}");
    assert!(has(&panel, "box 0 off") && has(&panel, "box 1 off"), "{panel:?}");
    ship.git(&["add", "."]);
    ship.git(&["commit", "-qm", "Draw three"]);
    ship.stir();
    ship.see(" Push Branch\n");
    let panel = ship.panel();
    assert!(has(&panel, "next Push Branch") && panel.iter().any(|line| line.starts_with("commit 0 Draw three | not pushed | Alex")), "{panel:?}");
    // Another branch is another answer, told by the computer itself.
    ship.git(&["switch", "-q", "main"]);
    until(|| ship.panel().contains(&"branch main".to_owned()));
    let panel = ship.panel();
    assert!(has(&panel, "next Commit off") && has(&panel, "reason Nothing to commit. Everything is pushed."), "{panel:?}");
}

/// A shell in a tab that the window has not shown yet changes a file, and
/// nobody tells of it: it shows as that tab comes to the front.
#[test]
fn what_a_shell_did_in_a_tab_not_shown_yet_shows_as_it_comes_to_the_front() {
    let mut ship = Ship::with(|host, folder| drop(shell_in(host, folder)));
    ship.see(" Nothing to commit.\n");
    ship.host.ok(&["write", "2", "echo three >> src/draw.rs\r"]);
    until(|| std::fs::read_to_string(ship.folder.join("src/draw.rs")).unwrap().ends_with("three\n"));
    ship.app.click("tab 2");
    until(|| ship.panel().contains(&"file 0 M src/draw.rs +1".to_owned()));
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
    ship.see("Change the pane | not pushed | Alex  now front\n");
    until(|| ship.app.ask("copy").contains("+only in the commit"));
    // It is one tab, and the Terminal is behind it.
    assert_eq!(ship.app.scene().matches("\nreview-tab ").count(), 1);
    ship.app.click("review-tab-close changes");
    assert!(!ship.app.scene().contains(" front\nship"), "{}", ship.app.scene());
    ship.app.ask("commit still-here");
    until(|| ship.host.ok(&["read", "1"]).contains("still-here"));
}

/// Writes a note on the line of the diff in front that says this.
#[track_caller]
pub(super) fn note_on(app: &mut App, says: &str, words: &str) {
    let mut line = String::new();
    until(|| {
        let scene = app.scene();
        let mut lines = scene.lines().filter_map(|line| line.strip_prefix("change-line ")).filter_map(|line| line.split_once(' '));
        lines.find(|(_, rest)| rest.splitn(5, ' ').nth(4) == Some(says)).inspect(|(at, _)| line = (*at).to_owned()).is_some()
    });
    app.click(&format!("change-line {line}"));
    app.click("change comment");
    app.ask(&format!("commit {words}"));
    app.click("change save");
    until(|| app.scene().lines().any(|line| line.starts_with("change-note ") && line.contains(words)));
}

/// A note in the list leads to the lines it was written on, whatever the diff
/// shows by then: in a commit, of the whole branch, or not committed.
#[test]
fn a_note_leads_to_what_it_was_written_on_while_the_diff_shows_something_else() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("src/pane.rs"), "only in the commit\n").unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Change the pane"]);
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
    });
    let noted = |ship: &mut Ship, words: &str| until(|| ship.app.scene().lines().any(|line| line.starts_with("change-note ") && line.ends_with(words)));
    ship.see("\nship-commit 0 ");
    ship.app.click("ship-commit 0");
    note_on(&mut ship.app, "+only in the commit", "Why only here?");
    ship.app.click("ship-file 0");
    ship.see(" README.md +1 −1 front\n");
    note_on(&mut ship.app, "+two", "Not yet");
    ship.app.menu_from("notes-head list");
    ship.app.choose("pane.rs:1");
    ship.see("Change the pane | not pushed | Alex  now front\n");
    noted(&mut ship, " Why only here?");
    ship.app.menu_from("notes-head list");
    ship.app.choose("README.md:1");
    ship.see(" README.md +1 −1 front\n");
    noted(&mut ship, " Not yet");

    // Where the head has no room for their button, its "…" has the list.
    ship.app.ask("resize 760 700");
    until(|| !ship.app.scene().contains("\nnotes-head list "));
    assert!(ship.app.menu_from("change more").contains(&"Notes…".to_owned()));
    ship.app.choose("Notes…");
    ship.app.choose("pane.rs:1");
    noted(&mut ship, " Why only here?");
    ship.app.ask("resize 1600 900");
    ship.see("\nnotes-head list ");
    assert!(!ship.app.menu_from("change more").contains(&"Notes…".to_owned()));
}

/// Where no agent can write the message it is the person's to write: the
/// button says so, instead of doing nothing, and what is written goes.
#[test]
fn a_commit_without_a_message_asks_for_one_where_no_agent_can_write_it() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        git_in(folder, &host.0, &["add", "."]);
    });
    see(&mut ship.app, " Commit 1 File\n");
    ship.app.click("ship next");
    see(&mut ship.app, " Write a commit message first.\n");
    let last = |ship: &Ship| git_in(&ship.folder, &ship.host.0, &["log", "-1", "--format=%s"]);
    assert_eq!(last(&ship), "Start");
    ship.app.click("ship message");
    ship.app.ask("commit Say it twice");
    ship.app.click("ship next");
    until(|| last(&ship) == "Say it twice");
}

#[test]
fn a_right_click_on_a_file_offers_its_diff_itself_and_its_path() {
    let mut ship = Ship::with(|_, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::remove_file(folder.join("src/pane.rs")).unwrap();
    });
    ship.see("\nship-file 1 ");
    let reveal = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };
    // What it does with the change, what it copies, where it opens, and
    // last what loses the change, which is red.
    assert_eq!(ship.app.menu_of("ship-file 0"), ["Open Diff", "Open File", "Stage", "Copy Relative Path", "Copy Path", reveal, "Discard Changes…"]);
    assert!(ship.app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" danger Discard Changes…")), "{}", ship.app.scene());
    ship.app.choose("Copy Path");
    assert!(ship.app.ask("pasteboard").contains("/Orbit/README.md"));
    // It has the keys from then on, also where a message was being written.
    ship.app.click("ship message");
    ship.app.ask("commit Say it");
    ship.app.right_click("ship-file 0");
    ship.app.choose("Open File");
    ship.see("\nfile-tab README.md ");
    let all = |ship: &mut Ship| {
        ship.app.ask("select-all");
        ship.app.ask("copy").trim_end().to_owned()
    };
    until(|| all(&mut ship) == "ok two\\n");
    ship.app.ask("commit three");
    assert_eq!((all(&mut ship).as_str(), ship.message().as_str()), ("ok three", "Say it"));
    // One that is gone can only be compared and brought back: it is
    // nowhere to be shown, and nothing is lost.
    assert_eq!(ship.app.menu_of("ship-file 1"), ["Open Diff", "Stage", "Copy Relative Path", "Copy Path", "Restore File…"]);
    assert!(!ship.app.scene().contains(" danger "), "{}", ship.app.scene());
    ship.app.choose("Open Diff");
    ship.see(" D src/pane.rs −1 front\n");
}

/// Work without a project in a folder of a repository has the repository's
/// changes, named from its top, and so is the path of one of them.
#[test]
fn the_path_of_a_changed_file_is_right_without_a_project_in_a_folder_of_its_repository() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("src/pane.rs"), "two\n").unwrap());
    ship.host.ok(&["projects", "temp", ship.folder.join("src").to_str().unwrap()]);
    let temp = |ship: &mut Ship, says: &str| ship.app.scene().lines().any(|line| line.starts_with("temp local.src ") && line.contains(says));
    until(|| temp(&mut ship, ""));
    ship.host.ok(&["focus", "2"]);
    until(|| temp(&mut ship, " front "));
    ship.see("\nship-file 0 ");
    ship.app.menu_of("ship-file 0");
    ship.app.choose("Copy Path");
    let copied = ship.app.ask("pasteboard");
    assert!(copied.contains("/Orbit/src/pane.rs"), "{copied}");
}

/// Each changed file opens in a tab of its own, one after the other, though
/// the tree of the files is out of sight: the one opened before stays there.
#[test]
fn a_changed_file_opens_beside_the_one_opened_before_it() {
    let mut ship = Ship::with(|_, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::write(folder.join("src/draw.rs"), "one\n").unwrap();
    });
    let open = |ship: &mut Ship, row: &str| {
        ship.app.menu_of(row);
        ship.app.choose("Open File");
    };
    ship.see("\nship-file 1 ");
    open(&mut ship, "ship-file 0");
    until(|| open_files(&mut ship.app).0 == ["*README.md"]);
    open(&mut ship, "ship-file 1");
    until(|| open_files(&mut ship.app).0 == ["README.md", "*src/draw.rs"]);
    // And one that is open is gone back to.
    open(&mut ship, "ship-file 0");
    until(|| open_files(&mut ship.app).0 == ["*README.md", "src/draw.rs"]);
}

/// The shell of the project's tab went into another project, which has a
/// file of the same name. A changed file opens from the project it changed
/// in, through a tab that stands there, and where none does it says so:
/// never the other project's file.
#[test]
fn a_changed_file_never_opens_from_the_project_its_shell_went_to() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "one\ntwo\n").unwrap();
        std::fs::write(repository(host, "Atlas").join("README.md"), "one\ntwo\nthree\nfour\n").unwrap();
    });
    let open = |ship: &mut Ship| {
        ship.app.menu_of("ship-file 0");
        ship.app.choose("Open File");
    };
    ship.see("\nship-file 0 ");
    ship.host.ok(&["write", "1", "cd ../Atlas\r"]);
    until(|| ship.app.scene().lines().any(|line| line.starts_with("workspace local.Orbit ") && line.ends_with("/Atlas")));
    open(&mut ship);
    ship.see("\nfile-opening-says The project’s Terminal is in another folder now. Open a new tab in the project to open its files.\n");
    assert!(open_files(&mut ship.app).1.is_empty(), "{}", ship.app.scene());
    ship.app.ask(ESCAPE);
    until(|| !ship.app.scene().contains("\nfile-opening "));
    // Another tab of the project, and it opens through that one.
    shell_in(&ship.host, &ship.folder);
    ship.host.ok(&["focus", "1"]);
    until(|| ship.app.scene().contains("\nship-file 0 ") && ship.app.scene().contains("\ntab 2 "));
    open(&mut ship);
    until(|| open_files(&mut ship.app).1 == "1 of 3");
}

/// A commit's menu is at the pointer where a right press asked for it, and
/// under the commit's "…" where that was pressed. The branches to pick it
/// onto are offered at its "…", which is lit while they are.
#[test]
fn a_commits_menu_is_where_it_was_asked_for() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("src/draw.rs"), "one\n").unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Draw less"]);
    });
    ship.see("\nship-commit 0 ");
    let rows = ["Show Changes", "Copy Hash", "Copy Message", "Revert…", "Cherry-Pick onto…", "Check Out This Commit…"];
    assert_eq!(ship.app.menu_of("ship-commit 0"), rows);
    let (_, y) = ship.app.center_of("ship-commit 0");
    let scene = ship.app.scene();
    let menu = rect_of(&scene, "menu shown ");
    assert!((menu[1] == y || menu[1] + menu[3] == y) && !scene.contains("\nmenu-from "), "{y} {scene}");
    // The "…" is in sight while the pointer is on its row.
    ship.app.ask(ESCAPE);
    until(|| !ship.app.scene().contains("\nmenu shown "));
    let (x, y) = ship.app.center_of("ship-commit 0");
    ship.app.ask(&format!("mouse move 0 {x} {y}"));
    assert_eq!(ship.app.menu_from("ship-commit-menu 0"), rows);
    let dots = ship.app.place_of("ship-commit-menu 0").map(|n| n.to_string()).join(" ");
    ship.app.choose("Cherry-Pick onto…");
    until(|| ship.app.menu() == ["main"]);
    ship.see(&format!("\nmenu-from {dots} lit\n"));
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
    ship.see(" CHANGES 61 ");
}

#[test]
fn a_workspace_without_git_says_so_and_each_keeps_its_own() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::create_dir(host.0.join("Plain")).unwrap();
        shell_in(host, &host.0.join("Plain"));
    });
    ship.see("\nship-file 0 ");
    ship.app.back_to("local.Plain");
    ship.see(" This folder is not a Git repository yet.\n");
    assert_eq!(ship.panel(), ["empty This folder is not a Git repository yet.", "then Make It a Git Repository"]);
    // The last answer is there with the click, before a new one can be.
    ship.app.back_to("local.Orbit");
    assert!(ship.panel().contains(&"file 0 M README.md +1 −1".to_owned()), "{:?}", ship.panel());
}

#[test]
fn a_closed_panel_tells_the_lines_and_never_asks_github() {
    let mut ship = Ship::at_github("OPEN PENDING");
    ship.see("\nship pull ");
    let asked = ship.asked();
    // Which branch it is stands there in words: at the head of the changes,
    // in the button once they are closed, and at the head of the files.
    let says = |scene: &str, line: &str| scene.lines().find_map(|told| told.strip_prefix(line)).unwrap_or_else(|| panic!("{line}: {scene}")).splitn(5, ' ').nth(4).unwrap_or_default().to_owned();
    let branch = says(&ship.app.scene(), "ship branch ").split(' ').next().unwrap().to_owned();
    assert_eq!(says(&ship.app.scene(), "button panel "), "");
    ship.app.ask("command 67");
    let scene = ship.app.scene();
    assert!(!scene.contains("\nship") && !scene.contains("\npanel "), "{scene}");
    assert_eq!(says(&scene, "button panel "), format!("on {branch}"));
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
    let scene = ship.app.scene();
    assert!(!scene.contains("\nship") && says(&scene, "files head ").ends_with(&format!(" on {branch}")), "{scene}");
    ship.app.ask("command 67");
    assert!(ship.app.scene().contains("\nship branch "));
    // What is pushed while it is closed is asked about once somebody looks.
    ship.app.ask("command 67");
    ship.git(&["commit", "-qam", "Draw more"]);
    ship.git(&["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    ship.stir();
    until(|| !ship.app.scene().lines().any(|line| line.starts_with("button panel ") && line.ends_with(" +2")));
    std::thread::sleep(std::time::Duration::from_millis(600));
    let before = ship.asked();
    assert_eq!(before, asked);
    ship.app.ask("command 67");
    until(|| ship.asked() > before);
}

#[test]
fn an_agent_keeps_eighty_columns_until_the_panel_is_asked_for() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("README.md"), "two\n").unwrap());
    ship.see("\nship-file 0 ");
    ship.app.ask("resize 1100 700");
    let scene = ship.app.scene();
    assert!(!scene.contains("\npanel ") && scene.contains("\nbutton panel "), "{scene}");
    assert!(scene.contains(" +1 −1\n"), "the button tells the lines: {scene}");
    ship.app.ask("command 67");
    let [_, _, width, _] = rect_of(&ship.app.scene(), "card window ");
    assert!(ship.app.scene().contains("\npanel right ") && width >= 2 * 420, "{}", ship.app.scene());
    ship.app.ask("resize 860 700");
    assert!(!ship.app.scene().contains("\npanel "), "{}", ship.app.scene());
    ship.app.ask("resize 1100 700");
    assert!(ship.app.scene().contains("\npanel right "), "{}", ship.app.scene());
    ship.app.ask("command 67");
    ship.app.ask("resize 1600 900");
    assert!(!ship.app.scene().contains("\npanel "), "closed by hand it stays away: {}", ship.app.scene());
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
    // The same for a file from its other side.
    ship.app.click("button panel");
    ship.app.click("button files");
    ship.see("\nexplorer-file README.md ");
    ship.app.click("explorer-file README.md");
    ship.see("\nfiles-lines ");
    let scene = ship.app.scene();
    assert!(!scene.contains("\npanel ") && !scene.contains("\nchanges "), "{scene}");
}

#[test]
fn a_commit_takes_what_is_staged_and_the_next_step_is_there_at_once() {
    let mut ship = Ship::with(|_, folder| {
        for name in ["README.md", "src/draw.rs", "notes.txt"] {
            std::fs::write(folder.join(name), "two\n").unwrap();
        }
    });
    // Nothing staged: Commit is dim, with nothing said under it.
    ship.see(" Commit off\n");
    assert!(!ship.panel().iter().any(|line| line.starts_with("reason ")), "{:?}", ship.panel());
    // Two of three staged, one from its menu and one by its tick, one
    // after the other.
    for (at, staged) in [(0, 1), (2, 2)] {
        if at == 0 {
            ship.app.right_click("ship-file 0");
            ship.app.choose("Stage");
        } else {
            ship.app.click("ship-box 2");
        }
        // The tick and the next action must arrive together.
        until(|| {
            let panel = ship.panel();
            let ready = panel.contains(&format!("box {at} on"));
            assert!(!ready || !panel.iter().any(|line| line.starts_with("busy Staging")), "{panel:?}");
            ready
        });
        assert_eq!(ship.git(&["diff", "--cached", "--name-only"]), if staged == 1 { "README.md" } else { "README.md\nsrc/draw.rs" });
    }
    until(|| ship.panel().iter().any(|line| line == "next Commit 2 Files"));
    let panel = ship.panel();
    assert!(panel.contains(&"group CHANGES 3 | Stage All".to_owned()) && panel.contains(&"box 1 off".to_owned()), "{panel:?}");
    // A tick that is on takes its file out, and on again puts it back.
    ship.app.click("ship-box 2");
    until(|| ship.panel().iter().any(|line| line == "next Commit 1 File"));
    assert_eq!(ship.git(&["diff", "--cached", "--name-only"]), "README.md");
    ship.app.click("ship-box 2");
    until(|| ship.panel().iter().any(|line| line == "next Commit 2 Files"));
    ship.app.click("ship message");
    ship.app.ask("commit Draw twice");
    for _ in 0..2 {
        ship.app.ask("key down 24 0 0d 0d 0d");
    }
    ship.app.ask("commit Both files of it.");
    ship.app.ask(RETURN);
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Draw twice")));
    let panel = ship.panel();
    assert!(panel.contains(&"next Commit off".to_owned()) && panel.contains(&"file 0 A notes.txt +1".to_owned()), "{panel:?}");
    assert_eq!(ship.git(&["log", "-1", "--format=%an|%B"]), "Alex|Draw twice\n\nBoth files of it.");
    assert_eq!(ship.git(&["show", "--format=", "--name-only", "HEAD"]), "README.md\nsrc/draw.rs");
    assert!(ship.host.ok(&["read", "1"]).lines().all(|line| !line.contains("Draw twice")), "the shell got the message");
    ship.app.click("ship stage-all");
    ship.see(" Commit 1 File\n");
    // Everything in the commit whole: the head takes it all out instead.
    assert!(ship.panel().contains(&"group CHANGES 1 | Unstage All".to_owned()), "{:?}", ship.panel());
    ship.app.click("ship message");
    ship.app.ask("commit Notes");
    ship.app.ask(RETURN);
    ship.see(" Push Branch\n");
}

#[test]
fn what_was_typed_waits_for_its_workspace_and_keys_go_where_they_belong() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::create_dir(host.0.join("Plain")).unwrap();
        shell_in(host, &host.0.join("Plain"));
    });
    ship.see("\nship message ");
    ship.app.click("ship message");
    ship.app.ask("commit Half a thought");
    assert_eq!(ship.message(), "Half a thought");
    // Esc leaves the message: the keys go to the Terminal again.
    ship.app.ask(ESCAPE);
    ship.app.ask("commit to-the-shell");
    until(|| ship.host.ok(&["read", "1"]).contains("to-the-shell"));
    assert_eq!(ship.message(), "Half a thought");
    ship.app.back_to("local.Plain");
    ship.see(" not a Git repository yet.\n");
    ship.app.back_to("local.Orbit");
    ship.see("\nship message ");
    assert_eq!(ship.message(), "Half a thought");
    ship.app.click("ship message");
    ship.app.ask("commit , finished");
    assert_eq!(ship.message(), "Half a thought, finished");
    // A press beside the panel takes the keys there. The message stays.
    ship.app.click("pane 1");
    ship.app.ask("commit again");
    until(|| ship.host.ok(&["read", "1"]).contains("to-the-shellagain"));
    assert_eq!(ship.message(), "Half a thought, finished");
    ship.app.click("ship message");
    ship.app.ask("select-all");
    assert_eq!(ship.app.ask("copy").trim_end(), "ok Half a thought, finished");
    // Characters a Turkish keyboard has behind Option, or AltGr. On a U.S.
    // one Option is Alt.
    if cfg!(target_os = "macos") {
        ship.app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
        ship.app.ask("key down 1a 80000 7b 37 2f");
    } else {
        ship.app.ask("commit {");
    }
    assert_eq!(ship.message(), "{");
    assert!(!ship.host.ok(&["read", "1"]).contains("thought"));
}

/// In a project's own folder on its default branch a commit does as the
/// settings say: a branch first, asked with the tick off, or just the
/// commit, with nothing asked.
#[test]
fn a_commit_on_the_default_branch_asks_about_a_branch_unless_it_is_to_just_commit() {
    for (said, tick) in [("branch", Some("on")), ("ask", Some("off")), ("commit", None)] {
        let mut ship = Ship::with(|host, folder| {
            std::fs::create_dir_all(host.0.join("config")).unwrap();
            std::fs::write(host.0.join("config/settings"), format!("on-default-branch = {said}\n")).unwrap();
            git_in(folder, &host.0, &["switch", "-q", "main"]);
            std::fs::write(folder.join("README.md"), "two\n").unwrap();
            git_in(folder, &host.0, &["add", "README.md"]);
        });
        ship.see(if said == "branch" { " Commit on New Branch\n" } else { " Commit 1 File\n" });
        let panel = ship.panel();
        let asked = panel.iter().find_map(|line| line.strip_prefix("branch-first Make a branch first "));
        assert_eq!(asked, tick, "{said}: {panel:?}");
        assert!(panel.contains(&"on-default You are on main.".to_owned()), "{said}: {panel:?}");
        assert_eq!(panel.iter().any(|line| line.starts_with("new-branch ")), said == "branch", "{said}: {panel:?}");
        if tick.is_none() {
            ship.app.click("ship message");
            ship.app.ask("select-all");
            ship.app.ask("commit Say two");
            ship.app.ask(RETURN);
            until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Say two |")));
            assert_eq!(ship.git(&["log", "-1", "--format=%s", "main"]), "Say two");
            assert_eq!(ship.git(&["branch", "--show-current"]), "main");
        }
    }
}

#[test]
fn the_first_commit_of_a_workspace_goes_by_its_name_and_only_what_is_staged_is_chosen() {
    let mut ship = Ship::new();
    let id = first_workspace(&ship.host.ok(&["projects", "list"])).to_owned();
    ship.host.ok(&["projects", "create", &id, "Draw faster"]);
    ship.host.ok(&["focus", "2"]);
    until(|| ship.app.row("local.Draw_faster").is_some_and(|row| row.front));
    // From the project's default branch, whatever is checked out there.
    ship.see(" ms/draw-faster from main\n");
    let list = ship.host.ok(&["projects", "list"]);
    let folder = list.split("\"folder\":\"").find(|part| part.contains("draw-faster")).unwrap().split('"').next().unwrap().to_owned();
    let folder = PathBuf::from(folder);
    for name in ["README.md", "src/draw.rs"] {
        std::fs::write(folder.join(name), "two\n").unwrap();
    }
    git_in(&folder, &ship.host.0, &["add", "src/draw.rs"]);
    std::fs::write(folder.join("src/draw.rs"), "three\n").unwrap();
    ship.host.ok(&["write", "2", "/bin/sleep 0.1\r"]);
    // What was staged in part is staged, the rest is not.
    ship.see(" Commit 1 File\n");
    ship.see(" text Draw faster ");
    assert_eq!(ship.message(), "selected@0-11 Draw faster");
    // One row each: the file staged in part has the dash.
    let panel = ship.panel();
    assert!(panel.contains(&"group CHANGES 2 | Stage All".to_owned()) && panel.contains(&"box 0 off".to_owned()) && panel.contains(&"box 1 part".to_owned()), "{panel:?}");
    // Typing takes the place of the proposal.
    ship.app.click("ship message");
    ship.app.ask("select-all");
    ship.app.ask("commit Draw much faster");
    assert_eq!(ship.message(), "Draw much faster");
    ship.app.ask(RETURN);
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Draw much faster |")));
    assert_eq!(git_in(&folder, &ship.host.0, &["show", "HEAD:src/draw.rs"]), "two", "what was staged of it");
    assert_eq!(git_in(&folder, &ship.host.0, &["log", "-1", "--format=%s"]), "Draw much faster");
    // A name of one word, as a branch's is, is no message: the field is
    // left empty and says who writes it then.
    ship.host.ok(&["projects", "create", &id, "tidy"]);
    ship.host.ok(&["focus", "3"]);
    until(|| ship.app.row("local.tidy").is_some_and(|row| row.front));
    let list = ship.host.ok(&["projects", "list"]);
    let folder = list.split("\"folder\":\"").find(|part| part.split('"').next().is_some_and(|f| f.ends_with("/tidy"))).unwrap().split('"').next().unwrap().to_owned();
    std::fs::write(Path::new(&folder).join("README.md"), "three\n").unwrap();
    git_in(Path::new(&folder), &ship.host.0, &["add", "README.md"]);
    ship.host.ok(&["write", "3", "/bin/sleep 0.1\r"]);
    ship.see(" Commit 1 File\n");
    assert_eq!(ship.message(), "");
}

#[test]
fn a_commit_goes_through_while_an_agent_stages_and_a_hook_that_refuses_keeps_the_message() {
    let mut ship = Ship::with(|_, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        std::fs::write(folder.join("src/draw.rs"), "two\n").unwrap();
    });
    ship.see("\nship-file 1 ");
    ship.app.right_click("ship-file 1");
    ship.app.choose("Stage");
    ship.see(" Commit 1 File\n");
    ship.app.click("ship message");
    ship.app.ask("commit Both");
    // The key of the preview is for another index now.
    std::thread::sleep(std::time::Duration::from_millis(400));
    ship.git(&["add", "README.md"]);
    ship.app.ask(RETURN);
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Both |")));
    assert_eq!(ship.git(&["show", "--format=", "--name-only", "HEAD"]), "README.md\nsrc/draw.rs");

    install_in(&ship.host, "Orbit/.git/hooks/pre-commit", "#!/bin/sh\nexit 1\n");
    ship.write("README.md", "three\n");
    ship.stir();
    // A hook of the Git folder runs once the window allows it.
    ship.see("\nship allow ");
    ship.app.click("ship allow");
    ship.see("\nship programs-allowed ");
    ship.app.click("ship stage-all");
    ship.see(" Commit 1 File\n");
    ship.app.click("ship message");
    ship.app.ask("commit Refused");
    ship.app.ask(RETURN);
    ship.see("\nship reason ");
    let panel = ship.panel();
    assert!(panel.iter().any(|line| line.starts_with("reason Git did not confirm a commit.") || line.starts_with("reason A hook stopped the commit")), "{panel:?}");
    assert_eq!(ship.message(), "Refused");
    assert_eq!(ship.git(&["log", "-1", "--format=%s"]), "Both");
    std::fs::remove_file(ship.folder.join(".git/hooks/pre-commit")).unwrap();
    ship.app.click("ship message");
    ship.app.ask(RETURN);
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Refused |")));
}

/// The keys on the button do what the button does: the repository's own
/// hooks are asked about first. What a hook then says stays, though the
/// answer that allowed it is read right after.
#[test]
fn return_in_the_message_asks_about_the_hooks_first_and_what_a_hook_says_stays() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        install_in(host, "Orbit/.git/hooks/pre-commit", "#!/bin/sh\necho 'no tabs in here' >&2\nexit 1\n");
    });
    ship.see("\nship allow ");
    ship.app.click("ship stage-all");
    ship.see(" Commit 1 File\n");
    ship.app.click("ship message");
    ship.app.ask("commit Two");
    ship.app.ask(RETURN);
    ship.see("\nship question ");
    assert_eq!(ship.git(&["log", "-1", "--format=%s"]), "Start");
    ship.app.click("ship confirm");
    ship.see("no tabs in here");
    // The files change and are read again: it is said still, with the
    // message to try again with.
    ship.write("notes.txt", "new\n");
    ship.stir();
    ship.see(" A notes.txt +1\n");
    assert!(ship.app.scene().contains("no tabs in here"), "{}", ship.app.scene());
    assert_eq!((ship.message().as_str(), ship.git(&["log", "-1", "--format=%s"]).as_str()), ("Two", "Start"));
}

/// Commit and Push is two steps: the message goes with the first, and what
/// stopped the second is said over what is left to do.
#[test]
fn a_push_refused_after_its_commit_is_said_and_the_message_does_not_come_back() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        // The server takes nothing, by a hook of its own: a push over the
        // network, which asks nothing here.
        install_in(host, "server.git/hooks/pre-receive", "#!/bin/sh\nexit 1\n");
    });
    ship.see("\nship-file 0 ");
    ship.app.click("ship stage-all");
    ship.see(" Commit 1 File\n");
    ship.app.click("ship message");
    ship.app.ask("commit Two");
    let menu = ship.app.menu_from("ship more");
    assert!(menu.iter().any(|row| row == "Commit and Push"), "{menu:?}");
    ship.app.choose("Commit and Push");
    // A server in a folder runs its hook on this computer: it is told first,
    // with the commit made and its message gone.
    ship.see("\nship hooks ");
    assert_eq!(ship.git(&["log", "-1", "--format=%s"]), "Two");
    ship.app.click("ship push");
    ship.see(" Check push access, hooks and passwordless Git sign-in");
    ship.see(" Push Branch\n");
    assert!(ship.panel().iter().any(|line| line.starts_with("commit 0 Two |")), "{:?}", ship.panel());
    ship.write("notes.txt", "new\n");
    ship.stir();
    ship.see(" A notes.txt +1\n");
    assert_eq!(ship.message(), "");
}

/// Ticks pressed one after the other, faster than Git takes them, all
/// count.
#[test]
fn ticks_pressed_one_after_the_other_all_go_into_the_commit() {
    let mut ship = Ship::with(|_, folder| {
        for name in ["README.md", "src/draw.rs", "notes.txt"] {
            std::fs::write(folder.join(name), "two\n").unwrap();
        }
    });
    ship.see("\nship-box 2 ");
    ship.app.at_once(&["ship-box 0", "ship-box 1", "ship-box 2"].map(|what| format!("click-on {what}")));
    ship.see(" Commit 3 Files\n");
    assert_eq!(ship.git(&["diff", "--cached", "--name-only"]).lines().count(), 3);
}

/// An amend is of the commit it was opened on: with another there by then,
/// made by an agent in the shell, it is put away, and the message for the
/// next commit is there as it was.
#[test]
fn an_amend_closes_where_another_commit_came_and_gives_the_message_back() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Mine"]);
        std::fs::write(folder.join("src/draw.rs"), "two\n").unwrap();
    });
    ship.see("\nship message ");
    ship.app.click("ship message");
    ship.app.ask("commit For the next");
    let menu = ship.app.menu_from("ship more");
    let amend = menu.iter().find(|row| row.starts_with("Amend")).unwrap_or_else(|| panic!("{menu:?}")).clone();
    ship.app.choose(&amend);
    until(|| ship.message() != "For the next");
    ship.git(&["commit", "-q", "--allow-empty", "-m", "Theirs"]);
    ship.stir();
    ship.see("The last commit is another one now");
    until(|| ship.message() == "For the next");
    assert_eq!(ship.git(&["log", "-1", "--format=%s"]), "Theirs");
}

/// What is written for a commit is there again in the next window, also once
/// the Terminals began anew. It goes with its commit.
#[test]
fn a_message_outlives_the_window_and_goes_with_its_commit() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("README.md"), "two\n").unwrap());
    ship.see("\nship message ");
    ship.app.click("ship message");
    ship.app.ask("commit Draw less");
    ship.next_window(|host| drop(host.ok(&["shutdown"])));
    ship.see("\nship message ");
    assert_eq!(ship.message(), "Draw less");
    ship.app.click("ship stage-all");
    ship.see(" Commit 1 File\n");
    ship.app.click("ship message");
    ship.app.ask(RETURN);
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Draw less |")));
    // The list can name the commit before its answer is there.
    until(|| ship.waiting() == 0);
    ship.write("README.md", "three\n");
    ship.next_window(|_| {});
    ship.see("\nship message ");
    assert_eq!(ship.message(), "");
}

#[test]
fn a_push_is_made_with_one_press_and_one_refused_says_why() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\n").unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Mine"]);
    });
    ship.see(" Push Branch\n");
    ship.app.click("ship next");
    let head = ship.git(&["rev-parse", "HEAD"]);
    until(|| std::fs::read_to_string(ship.host.0.join("server.git/refs/heads/topic")).is_ok_and(|tip| tip.trim() == head));
    ship.see(" Open the pull request on your Git server in a browser.\n");
    // What would come is dim: this computer opens none there.
    assert!(ship.panel().contains(&"next Open Pull Request off".to_owned()), "{:?}", ship.panel());
    // The server does not take the next one.
    install_in(&ship.host, "server.git/hooks/pre-receive", "#!/bin/sh\nsleep 0.3\nexit 1\n");
    ship.write("README.md", "three\n");
    ship.git(&["commit", "-qam", "Theirs"]);
    ship.stir();
    ship.see(" Push Branch\n");
    ship.app.click("ship next");
    // Its hook runs on this computer, so it is told before.
    ship.see("\nship hooks ");
    ship.app.click("ship cancel");
    ship.see(" Push Branch\n");
    ship.app.click("ship next");
    ship.see("\nship hooks ");
    ship.app.click("ship push");
    ship.see("\nship busy ");
    assert!(ship.panel().contains(&"busy Pushing…".to_owned()), "{:?}", ship.panel());
    ship.see(" Check push access, hooks and passwordless Git sign-in");
    assert!(ship.panel().contains(&"next Push Branch".to_owned()), "{:?}", ship.panel());
    // It stays said though the files change, and goes with the next try.
    ship.write("notes.txt", "new\n");
    ship.stir();
    ship.see(" A notes.txt +1\n");
    assert!(ship.app.scene().contains(" Check push access"), "{}", ship.app.scene());
}

#[test]
fn the_button_follows_the_pull_request_on_github() {
    let mut ship = Ship::at_github("");
    ship.see(" Open Pull Request…\n");
    assert_eq!(ship.asked(), 1);
    // Somebody opens it elsewhere. Coming back within a minute asks nothing.
    github_says(&ship.host, &ship.folder, "OPEN FAILURE");
    ship.app.ask("focus out");
    ship.app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!(ship.asked(), 1);
    // The other steps of the branch are there, Refresh last; no pull request.
    let menu = ship.app.menu_from("ship more");
    assert!(menu.last().is_some_and(|last| last == "Refresh") && !menu.iter().any(|item| item.starts_with("View")), "{menu:?}");
    ship.app.choose("Refresh");
    ship.see(" View #128\n");
    assert!(ship.panel().contains(&"pull #128 Open | Checks failing".to_owned()), "{:?}", ship.panel());
    // View, and the number, open its page in the window, not in a browser:
    // a tab of the workspace, which its cross closes and Esc does not
    // (0.31).
    for opens in ["ship next", "ship pull"] {
        ship.app.click(opens);
        see(&mut ship.app, "\npr page ");
        see(&mut ship.app, "\npull-tab ");
        ship.app.ask(ESCAPE);
        assert!(ship.app.scene().contains("\npr page "), "{}", ship.app.scene());
        let scene = ship.app.scene();
        let tab = scene.lines().find_map(|line| line.strip_prefix("pull-tab-close ")).and_then(|rest| rest.split(' ').next()).unwrap_or_default().to_owned();
        ship.app.click(&format!("pull-tab-close {tab}"));
        until(|| !ship.app.scene().contains("\npr page ") && !ship.app.scene().contains("\npull-tab "));
    }
    assert_eq!(ship.app.ask("links").matches("https://github.com/team/Orbit/pull/128").count(), 0);
    // A file to commit comes first. The pull request stays in the menu.
    ship.write("README.md", "two\n");
    ship.stir();
    ship.see(" Commit off\n");
    assert!(ship.panel().contains(&"pull #128 Open | Checks failing".to_owned()), "{:?}", ship.panel());
    let menu = ship.app.menu_from("ship more");
    assert!(menu.contains(&"View #128".to_owned()), "{menu:?}");
    // What throws the files' changes away is last, after a rule and red.
    assert_eq!(menu[menu.len() - 2..], ["Refresh", "Discard All Changes…"]);
    assert!(ship.app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" danger Discard All Changes…")), "{}", ship.app.scene());
    ship.git(&["checkout", "-q", "README.md"]);
    ship.stir();
    ship.see(" View #128\n");
    // Not signed in: what is known stays, with the reason.
    std::fs::write(ship.host.0.join("signed-out"), "").unwrap();
    ship.app.click("ship more");
    ship.app.choose("Refresh");
    ship.see("gh auth login");
    assert!(ship.panel().contains(&"next View #128".to_owned()), "{:?}", ship.panel());
}

/// A discard offers its Undo with the name of what was kept, and none where
/// nothing was left to keep: a file that was taken out of the index alone.
#[test]
fn a_discard_offers_undo_for_what_it_kept_and_none_where_it_kept_nothing() {
    let mut ship = Ship::new();
    let discards = |ship: &mut Ship, says: &str| {
        ship.stir();
        ship.see("\nship-file 0 ");
        ship.app.click("ship more");
        ship.app.choose("Discard All Changes…");
        ship.see("\nship question ");
        ship.app.click("ship confirm");
        ship.see(says);
        until(|| !ship.app.scene().contains("\nship-file 0 "));
    };
    ship.git(&["rm", "-q", "--cached", "README.md"]);
    discards(&mut ship, "Discarded 1 file.");
    let scene = ship.app.scene();
    assert!(!scene.contains("\nship undo ") && !scene.contains("\nship kept "), "{scene}");
    assert_eq!(ship.git(&["status", "--porcelain"]), "");
    ship.write("README.md", "two\n");
    discards(&mut ship, "\nship undo ");
    ship.see("Kept in Git’s stash as “Discarded from ");
    ship.app.click("ship undo");
    ship.see("Brought back 1 file.");
    assert_eq!(std::fs::read_to_string(ship.folder.join("README.md")).unwrap(), "two\n");
}

/// The question names the files; an agent that writes another one while it
/// stands does not take the yes away. One of those it names, written again,
/// does.
#[test]
fn a_discard_goes_through_while_an_agent_writes_another_file() {
    let mut ship = Ship::new();
    // The question is about what the list shows, so the file is in it first.
    let asks = |ship: &mut Ship| {
        ship.stir();
        ship.see(" M README.md +");
        ship.app.click("ship more");
        ship.app.choose("Discard All Changes…");
        ship.see("\nship question ");
    };
    let read = |ship: &Ship| std::fs::read_to_string(ship.folder.join("README.md")).unwrap();
    ship.write("README.md", "two\n");
    asks(&mut ship);
    ship.write("agent.txt", "at work\n");
    ship.app.click("ship confirm");
    ship.see("\nship undo ");
    assert_eq!((read(&ship).as_str(), ship.git(&["status", "--porcelain"]).as_str()), ("one\n", "?? agent.txt"));
    until(|| !ship.app.scene().contains(" M README.md +"));
    ship.write("README.md", "three\n");
    asks(&mut ship);
    ship.write("README.md", "four, by an agent\n");
    ship.app.click("ship confirm");
    ship.see("The workspace or Git changed since the preview.");
    assert_eq!(read(&ship), "four, by an agent\n");
}

#[test]
fn a_merged_workspace_is_deleted_from_the_button() {
    let mut ship = Ship::at_github("MERGED SUCCESS");
    // The project's own folder is nothing to delete.
    see(&mut ship.app, "\nship pull ");
    assert!(!ship.panel().iter().any(|line| line.starts_with("next Delete")), "{:?}", ship.panel());
    let home = ship.host.0.clone();
    ship.git(&["switch", "-q", "main"]);
    let id = first_workspace(&ship.host.ok(&["projects", "list"])).to_owned();
    ship.host.ok(&["projects", "create", &id, "Draw faster"]);
    let list = ship.host.ok(&["projects", "list"]);
    let folder = PathBuf::from(list.split("\"folder\":\"").find(|part| part.contains("draw-faster")).unwrap().split('"').next().unwrap());
    git_in(&folder, &home, &["merge", "-q", "--ff-only", "topic"]);
    git_in(&folder, &home, &["update-ref", "refs/remotes/origin/ms/draw-faster", "HEAD"]);
    let reply = std::fs::read_to_string(home.join("reply")).unwrap().replace("topic", "ms/draw-faster");
    std::fs::write(home.join("reply"), reply).unwrap();
    ship.host.ok(&["focus", "2"]);
    ship.see(" Delete Workspace…\n");
    assert!(ship.panel().iter().any(|line| line.starts_with("pull #128 Merged")), "{:?}", ship.panel());
    ship.app.click("ship next");
    see(&mut ship.app, "\ndelete card ");
    see(&mut ship.app, "\ndelete confirm ");
    until(|| ship.app.scene().lines().any(|line| line.starts_with("delete-says ") && !line.contains("Looking at")));
    ship.app.ask(RETURN.replace(" 100000 ", " 0 ").as_str());
    until(|| !folder.exists());
    until(|| ship.app.row("local.Draw_faster").is_none());
    until(|| !ship.git(&["branch"]).contains("draw-faster"));
}

#[test]
fn a_push_made_in_the_shell_is_followed_and_asked_about_at_github() {
    let mut ship = Ship::at_github("");
    ship.see(" Open Pull Request…\n");
    ship.write("README.md", "two\n");
    ship.git(&["commit", "-qam", "More"]);
    ship.stir();
    ship.see(" Push Branch\n");
    let asked = ship.asked();
    std::fs::write(ship.host.0.join("wait"), "").unwrap();
    ship.git(&["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    github_says(&ship.host, &ship.folder, "OPEN PENDING");
    ship.stir();
    ship.see(" Checking GitHub…\n");
    std::fs::remove_file(ship.host.0.join("wait")).unwrap();
    ship.see(" #128 Open | Checks running\n");
    assert!(ship.panel().contains(&"next View #128".to_owned()), "{:?}", ship.panel());
    assert_eq!(ship.asked(), asked + 1);
}

#[test]
fn an_offline_computer_keeps_its_last_answer_and_takes_no_step() {
    let pair = Pair::new();
    let folder = repository(&pair.there, "Orbit");
    git_in(&folder, &pair.there.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("README.md"), "two\n").unwrap();
    shell_in(&pair.there, &folder);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, " Commit off\n");
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio is not connected\n");
    let scene = app.scene();
    assert!(scene.contains(" M README.md +1 −1\n") && scene.contains("\nship off ") && !scene.contains("\nship next "), "{scene}");
    std::fs::write(folder.join("notes.txt"), "new\n").unwrap();
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, " A notes.txt +1\n");
    see(&mut app, " Commit off\n");
    assert!(!app.scene().contains("\nship away "), "{}", app.scene());
}

/// The heads and the lines of the files on the diff's page, with their
/// signs, as they are one under the other.
fn diff(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let line = |line: &str| {
        // "change-line 2 x y w h words", "change-line 1:2 …" of the second
        // file, "change head 0 x y w h words".
        let rest = line.strip_prefix("change-line ").or(line.strip_prefix("change head "))?;
        Some(rest.splitn(6, ' ').last()?.to_owned())
    };
    scene.lines().filter_map(line).collect()
}

#[test]
fn a_diff_is_of_all_that_changed_in_a_file_and_follows_what_is_written() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "two\nstaged\n").unwrap();
        git_in(folder, &host.0, &["add", "README.md"]);
        std::fs::write(folder.join("README.md"), "two\nstaged\non disk\n").unwrap();
        std::fs::write(folder.join("notes.txt"), "new\n").unwrap();
    });
    // Leave room for the search field even with both navigation buttons.
    ship.app.ask("resize 1736 1133");
    ship.see("\nship-file 1 ");
    ship.app.click("ship-file 0");
    see(&mut ship.app, " +on disk\n");
    see(&mut ship.app, " +new\n");
    // Each file comes once, one under the other, in the order the panel
    // has them (0.31: the diff is one page).
    assert_eq!(diff(&mut ship.app), ["M README.md +3 −1", "−one", "+two", "+staged", "+on disk", "A notes.txt new file +1", "+new"]);
    // It goes on being written, and nobody presses anything. What is in
    // view stays until the newer is there.
    ship.write("README.md", "two\nstaged\non disk\nand more\n");
    ship.stir();
    until(|| {
        let scene = ship.app.scene();
        for part in ["\nchange more ", "\nchange source ", "\nchange summary ", " +staged\n", " README.md +"] {
            assert!(scene.contains(part), "{part} was gone for a moment: {scene}");
        }
        scene.contains(" +and more\n")
    });
    // All is committed elsewhere.
    ship.git(&["add", "."]);
    ship.git(&["commit", "-qm", "Both"]);
    ship.stir();
    see(&mut ship.app, " Nothing is changed and not committed. Changes show here as soon as a file is edited.\n");
    // The panel can still list Start at row zero when the diff refreshes.
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Both |")));
    ship.app.click("ship-commit 0");
    until(|| diff(&mut ship.app).iter().any(|line| line == "M README.md +4 −1"));
    // The arrows go from file to file.
    ship.app.ask("key down 7c 0 - - -");
    see(&mut ship.app, " +new\n");
    ship.app.ask("key down 7b 0 - - -");
    see(&mut ship.app, " +and more\n");
}

/// Each change of a file goes into the commit by itself and comes out of it
/// by itself, also once others of its file are in it.
#[test]
fn each_change_of_a_file_is_staged_and_taken_out_again_by_itself() {
    let mut ship = Ship::with(|host, folder| {
        let text: String = (1..=60).map(|n| format!("line {n}\n")).collect();
        std::fs::write(folder.join("README.md"), &text).unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Long"]);
        // One line another, one added, one taken out.
        let text = text.replace("line 5\n", "line five\n").replace("line 29\n", "line 29\nnew\n").replace("line 50\n", "");
        std::fs::write(folder.join("README.md"), text).unwrap();
    });
    ship.app.ask("resize 1736 1133");
    ship.see("\nship-file 0 ");
    ship.app.click("ship-file 0");
    // What each change's head offers, from the first to the last.
    let offers = |ship: &mut Ship| -> Vec<(String, String)> {
        let scene = ship.app.scene();
        let heads = scene.lines().filter(|line| line.starts_with("change stage-change ") || line.starts_with("change unstage-change "));
        heads.map(|line| (line.split(' ').take(4).collect::<Vec<_>>().join(" "), line.splitn(9, ' ').last().unwrap().to_owned())).collect()
    };
    let words = |ship: &mut Ship| offers(ship).into_iter().map(|(_, words)| words).collect::<Vec<_>>();
    let press = |ship: &mut Ship, which: usize| {
        let name = offers(ship)[which].0.clone();
        ship.app.click(&name);
    };
    let staged = |ship: &Ship| -> Vec<String> {
        let patch = ship.git(&["diff", "--cached", "--unified=0"]);
        patch.lines().filter(|line| line.starts_with(['+', '-']) && !line.starts_with("+++") && !line.starts_with("---")).map(str::to_owned).collect()
    };
    let (stage, unstage) = ("Stage Change", "Unstage Change");
    until(|| words(&mut ship) == [stage, stage, stage]);
    press(&mut ship, 1);
    until(|| words(&mut ship) == [stage, unstage, stage]);
    assert_eq!(staged(&ship), ["+new"]);
    press(&mut ship, 2);
    until(|| words(&mut ship) == [stage, unstage, unstage]);
    assert_eq!(staged(&ship), ["+new", "-line 50"]);
    press(&mut ship, 1);
    until(|| words(&mut ship) == [stage, stage, unstage]);
    assert_eq!(staged(&ship), ["-line 50"]);
    for which in [1, 0] {
        press(&mut ship, which);
        until(|| words(&mut ship)[which] == unstage);
    }
    until(|| ship.app.scene().contains("\nchange unstage-file 0 "));
    assert_eq!(staged(&ship), ["-line 5", "+line five", "+new", "-line 50"]);
    press(&mut ship, 0);
    until(|| words(&mut ship) == [stage, unstage, unstage]);
    assert_eq!(staged(&ship), ["+new", "-line 50"]);
    // Nothing of the folder was touched, and the panel says no step failed.
    assert!(ship.git(&["diff", "HEAD"]).contains("+line five"));
    assert!(!ship.app.scene().contains("\nship trouble "), "{}", ship.app.scene());
}

/// A right press on a line of a diff offers what can be done with the lines
/// chosen, where it is one of them, else with itself, which it chooses; and
/// what can be done with the change it is in, and with its file. One on a
/// file's head, or on its row at the left, offers what the panel does.
#[test]
fn a_right_press_in_a_diff_offers_what_can_be_done_with_its_lines_and_its_files() {
    let mut ship = Ship::with(|host, folder| {
        let text: String = (1..=60).map(|n| format!("line {n}\n")).collect();
        std::fs::write(folder.join("README.md"), &text).unwrap();
        git_in(folder, &host.0, &["commit", "-qam", "Long"]);
        std::fs::write(folder.join("README.md"), text.replace("line 5\n", "line five\n").replace("line 29\n", "line 29\nnew\nnewer\n")).unwrap();
        std::fs::write(folder.join("src/draw.rs"), "one\n").unwrap();
    });
    ship.app.ask("resize 1736 1133");
    ship.see("\nship-file 1 ");
    ship.app.click("ship-file 0");
    ship.see(" −two\n");
    // The line with these words, by the name the scene has for it.
    let named = |ship: &mut Ship, words: &str| {
        let scene = ship.app.scene();
        let line = scene.lines().find(|line| line.starts_with("change-line ") && line.trim_end_matches(" | chosen").ends_with(words)).unwrap_or_else(|| panic!("no {words}: {scene}"));
        line.split(' ').take(2).collect::<Vec<_>>().join(" ")
    };
    let chosen = |ship: &mut Ship| -> Vec<String> {
        let scene = ship.app.scene();
        let lines = scene.lines().filter(|line| line.starts_with("change-line ")).filter_map(|line| line.strip_suffix(" | chosen"));
        lines.map(|line| line.splitn(7, ' ').last().unwrap().to_owned()).collect()
    };
    let staged = |ship: &Ship| ship.git(&["diff", "--cached", "--unified=0"]).lines().filter(|line| line.starts_with("+n") || line.starts_with("+line")).map(str::to_owned).collect::<Vec<_>>();
    let new = named(&mut ship, " +new");
    let offers = |change: &'static str, file: &'static str| ["Copy", "Add Note…", "Ask an Agent", change, file, "Open File", "Copy Relative Path", "Copy Path"];
    assert_eq!(ship.app.menu_of(&new), offers("Stage Change", "Stage File"));
    assert_eq!(chosen(&mut ship), ["+new"]);
    // The change it is in, and no other of its file.
    ship.app.choose("Stage Change");
    until(|| staged(&ship) == ["+new", "+newer"]);
    until(|| ship.app.scene().contains("\nchange unstage-change "));
    // Two lines are chosen: they stay so.
    ship.app.click(&new);
    let (from, to) = (ship.app.center_of(&new), named(&mut ship, " +newer"));
    let to = ship.app.center_of(&to);
    ship.app.at_once(&[format!("mouse down 0 {} {}", from.0, from.1), format!("mouse drag 0 {} {}", to.0, to.1), format!("mouse up 0 {} {}", to.0, to.1)]);
    until(|| chosen(&mut ship) == ["+new", "+newer"]);
    assert_eq!(ship.app.menu_of(&new), offers("Unstage Change", "Stage File"));
    ship.app.choose("Copy");
    assert_eq!(ship.app.ask("pasteboard").trim_end(), "ok new\\nnewer");
    assert_eq!(chosen(&mut ship), ["+new", "+newer"]);
    // One beside them is chosen in their place.
    let five = named(&mut ship, " +line five");
    ship.app.menu_of(&five);
    assert_eq!(chosen(&mut ship), ["+line five"]);
    ship.app.choose("Add Note…");
    ship.see("\nchange body ");
    ship.app.ask("commit Why a word?");
    // It ends that note, as any press beside it does, and what was written
    // is kept.
    let last = named(&mut ship, " −two");
    ship.app.menu_of(&last);
    ship.see("\nchange-note 0 ");
    ship.app.choose("Copy Relative Path");
    assert_eq!(ship.app.ask("pasteboard").trim(), "ok src/draw.rs");
    // A file's head and its row have the menu the panel has for it.
    let panel = ship.app.menu_of("ship-file 1");
    assert!(panel.contains(&"Discard Changes…".to_owned()), "{panel:?}");
    for place in ["change head 1", "change file 1"] {
        assert_eq!(ship.app.menu_of(place), panel, "{place}");
    }
    ship.app.choose("Stage");
    until(|| ship.git(&["diff", "--cached", "--name-only"]).contains("src/draw.rs"));
    let five = named(&mut ship, " +line five");
    ship.app.menu_of(&five);
    ship.app.choose("Open File");
    ship.see("\nfile-tab README.md ");
    // Of a commit nothing is staged.
    ship.git(&["commit", "-qam", "Both"]);
    ship.stir();
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Both |")));
    ship.app.click("ship-commit 0");
    ship.see(" +line five\n");
    let of_file = ["Open File", "Copy Relative Path", "Copy Path"];
    assert_eq!(ship.app.menu_of("change head 0"), of_file);
    let five = named(&mut ship, " +line five");
    assert_eq!(ship.app.menu_of(&five), ["Copy", "Add Note…", "Ask an Agent", "Open File", "Copy Relative Path", "Copy Path"]);
}

/// "N unchanged lines" reads that file whole and no other: the page keeps
/// its shape, and the next file still shows its changes alone.
#[test]
fn unchanged_lines_open_their_own_file_whole_and_no_other() {
    let long = |first: &str, last: &str| format!("{first}\n{}{last}\n", (2..30).map(|n| format!("line {n}\n")).collect::<String>());
    let mut ship = Ship::with(|host, folder| {
        for path in ["README.md", "src/draw.rs"] {
            std::fs::write(folder.join(path), long("one", "end")).unwrap();
        }
        git_in(folder, &host.0, &["add", "."]);
        git_in(folder, &host.0, &["commit", "-qm", "Long"]);
        for path in ["README.md", "src/draw.rs"] {
            std::fs::write(folder.join(path), long("first", "last")).unwrap();
        }
    });
    ship.see("\nship-file 1 ");
    ship.app.click("ship-file 0");
    see(&mut ship.app, "\nchange unfold 1 ");
    let scene = ship.app.scene();
    let unfold = scene.lines().find(|line| line.starts_with("change unfold 0 ")).unwrap();
    assert!(unfold.ends_with(" unchanged lines"), "{unfold}");
    assert!(!diff(&mut ship.app).iter().any(|line| line == "line 15"), "{scene}");
    let seam: Vec<_> = unfold.split(' ').take(4).collect();
    ship.app.click(&seam.join(" "));
    until(|| diff(&mut ship.app).iter().any(|line| line == "line 15"));
    assert!(!ship.app.scene().contains("\nchange unfold 0 "), "{}", ship.app.scene());
    // The next file still shows its changes alone.
    ship.app.ask("key down 7c 0 - - -");
    see(&mut ship.app, "\nchange unfold 1 ");
}

#[test]
fn notes_on_several_files_wait_for_each_other_and_find_their_lines_again() {
    let mut ship = Ship::with(|_, folder| {
        std::fs::write(folder.join("README.md"), "two\nthree\n").unwrap();
        std::fs::write(folder.join("src/draw.rs"), "one\ntwo\nthree\n").unwrap();
    });
    ship.see("\nship-file 1 ");
    ship.app.click("ship-file 0");
    see(&mut ship.app, " +three\n");
    let line = ship.app.scene().lines().find(|line| line.ends_with(" +three")).unwrap().split(' ').nth(1).unwrap().to_owned();
    ship.app.click(&format!("change-line {line}"));
    assert_eq!(ship.app.ask("copy").trim_end(), "ok three");
    ship.app.ask("key down 24 0 0d 0d 0d");
    ship.app.ask("commit Three");
    ship.app.ask("key down 24 20000 0d 0d 0d");
    ship.app.ask("commit of what?");
    // A press beside it keeps it.
    ship.app.click("ship-file 1");
    see(&mut ship.app, " src/draw.rs +1\n");
    ship.app.click("ship-file 0");
    see(&mut ship.app, " README.md +2 −1\n");
    see(&mut ship.app, " Three⏎of what?\n");
    // ⌘↩ adds it (0.31).
    ship.app.ask("key down 24 100000 0d 0d 0d");
    see(&mut ship.app, " Send 1 Note to");
    // An agent writes above it.
    ship.write("README.md", "more\ntwo\nthree\n");
    ship.stir();
    see(&mut ship.app, " +more\n");
    assert_eq!(ship.app.menu_from("change more"), ["Split", "Word Wrap", "Hide Whitespace", "Whole File", "Expand All", "Collapse All", "Hide File List", "Next Change", "Previous Change", "Find in All Files", "Copy Patch", "Copy Path", "Delete Note"]);
    ship.app.choose("Delete Note");
    assert!(!ship.app.scene().contains("change-note"), "{}", ship.app.scene());
    ship.app.click("change more");
    ship.app.choose("Bring Back the Note");
    see(&mut ship.app, "\nchange-note 0 ");
    // Closed and opened again it still has it.
    ship.app.click("review-tab-close changes");
    ship.app.click("ship-file 0");
    see(&mut ship.app, "\nchange-note 0 ");
}

#[test]
fn find_goes_through_every_file_that_changed_also_past_one_without_lines() {
    let mut ship = Ship::with(|_, folder| {
        std::fs::write(folder.join("A.bin"), [0, 1, 2, 0]).unwrap();
        std::fs::write(folder.join("README.md"), "Active here\nand ACTIVE there\n").unwrap();
        std::fs::write(folder.join("src/draw.rs"), "one\ntwo\nactive()\n").unwrap();
    });
    // Leave room for the search field even with both navigation buttons.
    ship.app.ask("resize 1736 1133");
    ship.see("\nship-file 2 ");
    ship.app.click("ship-file 0");
    see(&mut ship.app, " This file has no lines to show.\n");
    ship.app.ask("command 8");
    ship.app.ask("commit active");
    see(&mut ship.app, " active | 1 of 3 · 2 files\n");
    // The match is in sight, in its file, and the panel marks that.
    see(&mut ship.app, " +Active here\n");
    assert!(ship.panel().iter().any(|line| line.starts_with("file 1 ") && line.ends_with(" front")), "{:?}", ship.panel());
    ship.app.ask("find-next");
    ship.app.ask("find-next");
    see(&mut ship.app, " active | 3 of 3 · 2 files\n");
    see(&mut ship.app, " +active()\n");
    ship.app.ask("find-next");
    see(&mut ship.app, " active | 1 of 3 · 2 files\n");
    ship.app.ask("select-all");
    ship.app.ask("commit nowhere");
    see(&mut ship.app, " nowhere | No match\n");
    ship.app.ask(ESCAPE);
    assert!(!ship.app.scene().contains(" nowhere | "), "{}", ship.app.scene());
    assert_eq!(ship.host.ok(&["read", "1"]).matches("active").count(), 0);
}

#[test]
fn a_commit_and_the_branch_are_read_on_the_computer_they_are_on() {
    let pair = Pair::new();
    for (host, text) in [(&pair.here, "here\n"), (&pair.there, "there\n")] {
        let folder = repository(host, "Orbit");
        git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
        std::fs::write(folder.join("README.md"), text).unwrap();
        git_in(&folder, &host.0, &["commit", "-qam", "First"]);
        std::fs::write(folder.join("src/draw.rs"), "one\ntwo\nthree\n").unwrap();
        git_in(&folder, &host.0, &["commit", "-qam", "Second"]);
        std::fs::write(folder.join("README.md"), "draft\n").unwrap();
        shell_in(host, &folder);
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\nship-commit 1 ");
    app.click("ship-commit 1");
    see(&mut app, " +there\n");
    assert_eq!(diff(&mut app), ["M README.md +1 −1", "−one", "+there"]);
    app.click("change-line 2");
    app.click("change comment");
    app.ask("commit Why this word?");
    // ⌘↩ adds it (0.31).
    app.ask("key down 24 100000 0d 0d 0d");
    app.click("ship open-diff");
    see(&mut app, " 2 files against ");
    assert!(!app.scene().contains("draft") && !app.scene().contains("change-note"), "{}", app.scene());
    app.ask("command 7");
    // From the note back to what it is about.
    app.click("ship-commit 1");
    see(&mut app, " Why this word?\n");
}

#[test]
fn the_letters_in_the_tree_follow_what_happens_in_the_workspace() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("README.md"), "two\n").unwrap());
    ship.see("\nship-file 0 ");
    ship.app.click("button files");
    let told = |ship: &mut Ship| ship.app.scene().lines().filter_map(|line| line.strip_prefix("explorer-status ")).map(|line| format!("{} {}", line.split(' ').next().unwrap(), line.rsplit(' ').next().unwrap())).collect::<Vec<_>>();
    until(|| told(&mut ship) == ["README.md M"]);
    ship.git(&["add", "README.md"]);
    ship.write("notes.txt", "new\n");
    ship.git(&["commit", "-qm", "Two"]);
    ship.stir();
    // The tree lists the folder again, less often where that takes long, and
    // at once as one comes back to the window.
    let comes_to = |ship: &mut Ship, wanted: &[&str]| until(|| {
        let there = told(ship) == wanted;
        if !there {
            ship.app.ask("focus out");
            ship.app.ask("focus in");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        there
    });
    // A file never added shows as new.
    comes_to(&mut ship, &["notes.txt ?"]);
    ship.write("src/draw.rs", "two\n");
    ship.stir();
    ship.app.click("explorer-folder src");
    comes_to(&mut ship, &["src/draw.rs M", "notes.txt ?"]);
}

/// What the card for a pull request says of itself, a line each.
pub(super) fn request(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("request ")).map(|line| {
        let words: Vec<_> = line.split(' ').collect();
        format!("{} {}", words[0], words[5..].join(" ")).trim_end().to_owned()
    }).collect()
}

#[test]
fn a_pull_request_opens_with_the_words_the_user_left_and_the_button_goes_on() {
    let mut ship = Ship::at_github("");
    github_opens(&ship.host, &ship.folder, true);
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    // The card is there at once. The words come from the commits.
    let card = request(&mut ship.app);
    assert!(card.contains(&"repo team/Orbit".to_owned()) && card.contains(&"base into main".to_owned()), "{card:?}");
    see(&mut ship.app, " text - Draw less\n");
    assert!(request(&mut ship.app).contains(&"title focus text Draw less".to_owned()), "{:?}", request(&mut ship.app));
    ship.app.ask("commit , please");
    ship.app.ask("key down 24 0 0d 0d 0d");
    ship.app.ask("select-all");
    ship.app.ask("commit It drew what nobody saw.");
    ship.app.ask("key down 24 0 0d 0d 0d");
    ship.app.ask("commit Now it does not.");
    ship.app.click("request draft");
    let card = request(&mut ship.app);
    assert!(card.contains(&"title text Draw less, please".to_owned()) && card.contains(&"draft focus on".to_owned()), "{card:?}");
    std::fs::write(ship.host.0.join("wait"), "").unwrap();
    ship.app.ask(RETURN);
    ship.app.ask(RETURN);
    see(&mut ship.app, " Opening… off\n");
    ship.app.ask("commit too late");
    std::fs::remove_file(ship.host.0.join("wait")).unwrap();
    ship.see(" View #128\n");
    // The list has its mark at once, neither when the computer looks at GitHub
    // next nor when the window asks the computer next.
    let opened = std::time::Instant::now();
    see(&mut ship.app, " #128 draft Checks_running\n");
    assert!(opened.elapsed() < std::time::Duration::from_secs(19), "after {:?}", opened.elapsed());
    assert!(!ship.app.scene().contains("\nrequest "), "{}", ship.app.scene());
    assert!(ship.panel().contains(&"pull #128 Draft | Checks running".to_owned()), "{:?}", ship.panel());
    let writes = std::fs::read_to_string(ship.host.0.join("writes")).unwrap();
    assert_eq!(writes.matches("createPullRequest(").count(), 1);
    for part in [r#""draft":true"#, r#""title":"Draw less, please""#, r#"It drew what nobody saw.\u000aNow it does not.""#, r#""baseRefName":"main""#] {
        assert!(writes.contains(part), "no {part} in {writes}");
    }
    assert!(!ship.host.ok(&["read", "1"]).contains("please") && !ship.host.ok(&["read", "1"]).contains("late"));
}

#[test]
fn a_pull_request_that_is_refused_keeps_its_words_and_is_never_opened_twice() {
    let mut ship = Ship::at_github("");
    github_opens(&ship.host, &ship.folder, false);
    std::fs::write(ship.host.0.join("refuses"), "").unwrap();
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    ship.app.ask("commit  faster");
    ship.app.click("request open");
    see(&mut ship.app, "\nrequest note ");
    let card = request(&mut ship.app);
    assert!(card.contains(&"title focus text Draw less faster".to_owned()) && card.contains(&"open Open Pull Request".to_owned()), "{card:?}");
    assert!(card.contains(&"note GitHub didn’t answer. Nothing is sent twice: try again.".to_owned()), "{card:?}");
    // Closed and opened again it is as it was.
    ship.app.ask(ESCAPE);
    assert!(!ship.app.scene().contains("\nrequest "));
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    assert!(request(&mut ship.app).contains(&"title focus text Draw less faster".to_owned()), "{:?}", request(&mut ship.app));
    // It had been opened after all, or by somebody else.
    github_says(&ship.host, &ship.folder, "OPEN SUCCESS");
    ship.app.ask(RETURN);
    ship.see(" View #128\n");
    assert!(!ship.app.scene().contains("\nrequest "), "{}", ship.app.scene());
    assert_eq!(std::fs::read_to_string(ship.host.0.join("writes")).unwrap().matches("createPullRequest(").count(), 1);
}

/// What is written for a pull request is there again in the next window until
/// it is open, also where its card stood open as Moonship was quit.
#[test]
fn the_words_of_a_pull_request_outlive_the_window_until_it_is_open() {
    let mut ship = Ship::at_github("");
    github_opens(&ship.host, &ship.folder, false);
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    ship.app.ask("commit  faster");
    ship.next_window(|_| {});
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    assert!(request(&mut ship.app).contains(&"title focus text Draw less faster".to_owned()), "{:?}", request(&mut ship.app));
    ship.app.ask(RETURN);
    ship.see(" View #128\n");
    assert_eq!(ship.waiting(), 0);
}

#[test]
fn a_pull_request_opens_though_others_went_on_with_its_base() {
    let mut ship = Ship::at_github("");
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    ship.app.ask("commit  now");
    let theirs = ship.git(&["commit-tree", "main^{tree}", "-p", "main", "-m", "Theirs"]);
    ship.git(&["update-ref", "refs/heads/main", theirs.trim()]);
    github_says(&ship.host, &ship.folder, "");
    github_opens(&ship.host, &ship.folder, false);
    ship.app.ask(RETURN);
    ship.see(" View #128\n");
    let writes = std::fs::read_to_string(ship.host.0.join("writes")).unwrap();
    assert!(writes.matches("createPullRequest(").count() == 1 && writes.contains(r#""title":"Draw less now""#), "{writes}");
}

#[test]
fn a_pull_request_whose_answer_is_lost_is_found_without_a_press() {
    let mut ship = Ship::at_github("");
    github_opens(&ship.host, &ship.folder, false);
    std::fs::write(ship.host.0.join("lost"), "").unwrap();
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    ship.app.click("request open");
    ship.see(" View #128\n");
    assert!(!ship.app.scene().contains("\nrequest "), "{}", ship.app.scene());
    assert_eq!(std::fs::read_to_string(ship.host.0.join("writes")).unwrap().matches("createPullRequest(").count(), 1);
}

#[test]
fn a_pull_request_on_another_computer_outlives_the_connection() {
    let pair = Pair::new();
    let there = &pair.there;
    install_in(there, ".local/bin/gh", GH);
    let folder = repository(there, "Orbit");
    git_in(&folder, &there.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("src/draw.rs"), "one\n").unwrap();
    git_in(&folder, &there.0, &["commit", "-qam", "Draw less"]);
    git_in(&folder, &there.0, &["remote", "add", "origin", "git@github.com:team/Orbit.git"]);
    git_in(&folder, &there.0, &["update-ref", "refs/remotes/origin/topic", "HEAD"]);
    github_says(there, &folder, "");
    github_opens(there, &folder, false);
    shell_in(there, &folder);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, " Open Pull Request…\n");
    app.click("ship next");
    see(&mut app, " text - Draw less\n");
    app.ask("commit  from afar");
    std::fs::write(there.0.join("slow"), "").unwrap();
    app.ask(RETURN);
    until(|| there.0.join("writes").exists());
    // It opens over there, and nobody here is told.
    pair.run(&["bridge", "disconnect", "studio"]);
    see(&mut app, " studio is not connected.\n");
    see(&mut app, " Open Pull Request off\n");
    std::fs::remove_file(there.0.join("slow")).unwrap();
    until(|| std::fs::read_to_string(there.0.join("reply")).unwrap().contains("pull/128"));
    pair.run(&["bridge", "connect", "studio"]);
    see(&mut app, " The connection broke off. Nothing is sent twice: try again.\n");
    let card = request(&mut app);
    assert!(card.contains(&"title focus text Draw less from afar".to_owned()) && card.contains(&"open Open Pull Request".to_owned()), "{card:?}");
    app.ask(RETURN);
    see(&mut app, " View #128\n");
    assert!(!app.scene().contains("\nrequest "), "{}", app.scene());
    let writes = std::fs::read_to_string(there.0.join("writes")).unwrap();
    assert!(writes.matches("createPullRequest(").count() == 1 && writes.contains(r#""title":"Draw less from afar""#), "{writes}");
}

#[test]
fn a_card_closed_on_its_way_still_opens_its_pull_request() {
    let mut ship = Ship::at_github("");
    github_opens(&ship.host, &ship.folder, false);
    ship.see(" Open Pull Request…\n");
    ship.app.click("ship next");
    see(&mut ship.app, " text - Draw less\n");
    ship.app.ask("commit , really");
    std::fs::write(ship.host.0.join("wait"), "").unwrap();
    ship.app.ask(RETURN);
    see(&mut ship.app, " Opening… off\n");
    ship.app.ask(ESCAPE);
    assert!(!ship.app.scene().contains("\nrequest "));
    ship.app.ask("commit typed-on");
    until(|| ship.host.ok(&["read", "1"]).contains("typed-on"));
    // Who comes back to it finds the same one, still on its way.
    ship.app.click("ship next");
    let card = request(&mut ship.app);
    assert!(card.contains(&"title focus text Draw less, really".to_owned()) && card.contains(&"open Opening… off".to_owned()), "{card:?}");
    ship.app.ask(ESCAPE);
    std::fs::remove_file(ship.host.0.join("wait")).unwrap();
    ship.see(" View #128\n");
    assert!(std::fs::read_to_string(ship.host.0.join("writes")).unwrap().contains("Draw less, really"));
}

#[test]
fn a_form_that_cannot_be_had_says_why_and_is_asked_for_again() {
    let mut ship = Ship::at_github("");
    ship.see(" Open Pull Request…\n");
    std::fs::write(ship.host.0.join("signed-out"), "").unwrap();
    ship.app.click("ship next");
    see(&mut ship.app, "\nrequest note ");
    let card = request(&mut ship.app);
    assert!(card.iter().any(|line| line.contains("gh auth login")) && card.contains(&"open Try Again".to_owned()), "{card:?}");
    // What it says names what can be pressed here.
    std::fs::remove_file(ship.host.0.join("signed-out")).unwrap();
    let reply = std::fs::read(ship.host.0.join("reply")).unwrap();
    std::fs::write(ship.host.0.join("reply"), "nothing of use").unwrap();
    ship.app.click("request open");
    see(&mut ship.app, " Check the repository and try again to verify the pull request.\n");
    std::fs::write(ship.host.0.join("reply"), reply).unwrap();
    ship.app.click("request open");
    see(&mut ship.app, " text - Draw less\n");
    assert!(request(&mut ship.app).contains(&"open Open Pull Request".to_owned()), "{:?}", request(&mut ship.app));
    // A press beside it puts it away, and a diff that was open is back.
    ship.app.click("button settings");
    assert!(!ship.app.scene().contains("\nrequest "), "{}", ship.app.scene());
}

#[test]
fn a_replace_takes_no_commit_that_came_while_it_was_asked_about() {
    let mut ship = Ship::new();
    ship.write("README.md", "two\n");
    ship.git(&["commit", "-qam", "Two"]);
    ship.git(&["push", "-q", "-u", "origin", "topic"]);
    ship.git(&["commit", "--amend", "-qm", "Two, better"]);
    ship.stir();
    ship.see(" Push and Replace Remote Branch…\n");
    ship.app.click("ship next");
    ship.see("\nship question ");
    // Somebody pushes meanwhile, and a fetch sees it before the press.
    let server = ship.host.0.join("server.git");
    git_in(&ship.host.0, &ship.host.0, &["clone", "-q", "-b", "topic", server.to_str().unwrap(), "teammate"]);
    let teammate = ship.host.0.join("teammate");
    std::fs::write(teammate.join("theirs.txt"), "theirs\n").unwrap();
    git_in(&teammate, &ship.host.0, &["add", "theirs.txt"]);
    git_in(&teammate, &ship.host.0, &["commit", "-qm", "Theirs"]);
    git_in(&teammate, &ship.host.0, &["push", "-q", "origin", "topic"]);
    let theirs = git_in(&teammate, &ship.host.0, &["rev-parse", "HEAD"]);
    ship.git(&["fetch", "-q", "origin"]);
    ship.app.click("ship confirm");
    ship.see("changed while you were asked");
    assert_eq!(git_in(&server, &ship.host.0, &["rev-parse", "topic"]), theirs);
}

#[test]
fn command_d_puts_the_pull_request_in_front_beside_the_terminal_and_makes_no_terminal() {
    let mut ship = Ship::at_github("");
    ship.see(" Open Pull Request…\n");
    github_says(&ship.host, &ship.folder, "OPEN FAILURE");
    ship.app.click("ship more");
    ship.app.choose("Refresh");
    ship.see(" View #128\n");
    ship.app.click("ship pull");
    see(&mut ship.app, "\npull-tab ");
    let layout = ship.host.ok(&["layout"]);
    // Its tab's menu: to the right of the Terminal; below it is no place
    // for one, and that is not offered.
    let menu = ship.app.menu_of("pull-tab pull1");
    assert_eq!(menu, ["Move to Right Split", "Close"]);
    ship.app.choose("Move to Right Split");
    see(&mut ship.app, "\nfile-divider right ");
    assert!(ship.app.scene().contains("\npr page "), "the pull request is what stands beside");
    assert_eq!(ship.host.ok(&["layout"]), layout);
    // Beside the Terminal it only goes back: a pull request never stands
    // below one.
    assert_eq!(ship.app.menu_of("pull-tab pull1"), ["Move Back to Tabs", "Close"]);
    ship.app.choose("Move Back to Tabs");
    until(|| !ship.app.scene().contains("\nfile-divider right "));
    assert!(ship.app.scene().contains("\npr page "), "{}", ship.app.scene());
    // ⌘D, as the Panes menu's Split Right sends it: the pull request goes
    // beside the session's Terminal, and no Terminal is split off.
    ship.app.ask("new-pane-right");
    see(&mut ship.app, "\nfile-divider right ");
    assert_eq!(ship.host.ok(&["layout"]), layout);
    // ⇧⌘D cannot put it below: nothing happens.
    ship.app.ask("new-pane-below");
    assert_eq!(ship.host.ok(&["layout"]), layout);
}

/// A repository beside Orbit with one file changed, and a shell in it:
/// another workspace.
fn atlas(host: &Client) -> String {
    let folder = repository(host, "Atlas");
    std::fs::write(folder.join("src/pane.rs"), "atlas\n").unwrap();
    shell_in(host, &folder)
}

/// A command of a file's alone says so with a diff in front, which has
/// nothing for it; one the diff has does not.
#[test]
fn a_files_command_with_a_diff_in_front_says_to_open_a_file() {
    let mut ship = Ship::with(|_, folder| std::fs::write(folder.join("README.md"), "orbit\n").unwrap());
    ship.app.click("ship-file 0");
    see(&mut ship.app, " M README.md +1 −1\n");
    // The words of the newest notice.
    let said = |app: &mut App| app.scene().lines().rfind(|line| line.starts_with("toast ")).map(|line| line.splitn(7, ' ').nth(6).unwrap().to_owned());
    ship.app.ask("command 327");
    ship.app.still();
    assert_eq!(said(&mut ship.app), None, "{}", ship.app.scene());
    for command in [322, 323, 326, 329, 330] {
        // Another notice first, so that each command is seen to say its own.
        ship.app.ask("command 24");
        until(|| said(&mut ship.app).as_deref() == Some("No agent waits."));
        ship.app.ask(&format!("command {command}"));
        // A chat has things to go to as well.
        let says = if command == 329 { "Open a file or a chat first." } else { "Open a file first." };
        until(|| said(&mut ship.app).as_deref() == Some(says));
        assert!(ship.app.scene().contains(" M README.md +1 −1\n"), "{command}: {}", ship.app.scene());
    }
}

/// A diff page is its workspace's: with another workspace in front, its
/// files are never shown under that one's name, and come back with their
/// own workspace (0.31).
#[test]
fn a_diff_stays_with_its_workspace_and_never_shows_under_another() {
    let mut ship = Ship::with(|host, folder| {
        std::fs::write(folder.join("README.md"), "orbit\n").unwrap();
        atlas(host);
    });
    ship.app.click("ship-file 0");
    see(&mut ship.app, " M README.md +1 −1\n");
    assert!(ship.app.scene().contains("\nreview-tab changes "), "{}", ship.app.scene());
    // Atlas in front, as a notification or `moonship focus` brings it (by
    // the Core, not by a press in the list): no diff of Orbit stands there.
    ship.host.ok(&["focus", "2"]);
    see(&mut ship.app, " M src/pane.rs +1 −1\n");
    let scene = ship.app.scene();
    assert!(!scene.contains(" M README.md +1 −1\n") && !scene.contains("\nreview-tab changes ") && !scene.contains("\nchanges "), "{scene}");
    // Orbit again: its diff is in its tabs.
    ship.host.ok(&["focus", "1"]);
    see(&mut ship.app, "\nreview-tab changes ");
    ship.app.click("review-tab changes");
    see(&mut ship.app, " M README.md +1 −1\n");
}

/// A merge of main into the branch that stopped at README.md.
pub(super) fn in_conflict(host: &Client, folder: &Path) {
    std::fs::write(folder.join("README.md"), "topic\n").unwrap();
    git_in(folder, &host.0, &["commit", "-qam", "Topic"]);
    git_in(folder, &host.0, &["switch", "-q", "main"]);
    std::fs::write(folder.join("README.md"), "main\n").unwrap();
    std::fs::write(folder.join("src/draw.rs"), "one\nmain\n").unwrap();
    git_in(folder, &host.0, &["commit", "-qam", "Main"]);
    git_in(folder, &host.0, &["switch", "-q", "topic"]);
    let merged = Command::new("/usr/bin/git").current_dir(folder).env_clear().env("HOME", &host.0).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1").args(["merge", "-q", "main"]).output().unwrap();
    assert!(!merged.status.success(), "a conflict");
}

/// The same with every kind of file: texts and a picture both sides
/// changed, one that main deleted, and one each side renamed its own way.
fn in_every_conflict(host: &Client, folder: &Path) {
    // Line 20 of a longer text, as `end` has it.
    let orbit = |end: &str| (1..=30).map(|n| if n == 20 { format!("orbit {end}\n") } else { format!("line {n}\n") }).collect::<String>();
    let git = |args: &[&str]| git_in(folder, &host.0, args);
    let photo = |end: &str| [include_bytes!("photo.jpg").as_slice(), end.as_bytes()].concat();
    git(&["switch", "-q", "main"]);
    std::fs::write(folder.join("photo.jpg"), photo("0")).unwrap();
    std::fs::write(folder.join("notes.txt"), (1..9).map(|n| format!("note {n}\n")).collect::<String>()).unwrap();
    std::fs::write(folder.join("src/orbit.rs"), orbit("one")).unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "A photo and notes"]);
    git(&["switch", "-q", "topic"]);
    git(&["merge", "-q", "--ff-only", "main"]);
    std::fs::write(folder.join("photo.jpg"), photo("")).unwrap();
    std::fs::write(folder.join("src/pane.rs"), "one\ntopic\n").unwrap();
    std::fs::write(folder.join("src/orbit.rs"), orbit("topic")).unwrap();
    git(&["mv", "notes.txt", "notes-topic.txt"]);
    git(&["commit", "-qam", "Topic's own"]);
    git(&["switch", "-q", "main"]);
    std::fs::write(folder.join("photo.jpg"), photo("1")).unwrap();
    std::fs::write(folder.join("src/orbit.rs"), orbit("main")).unwrap();
    git(&["rm", "-q", "src/pane.rs"]);
    git(&["mv", "notes.txt", "notes-main.txt"]);
    git(&["commit", "-qam", "Main's own"]);
    git(&["switch", "-q", "topic"]);
    in_conflict(host, folder);
}

/// A rebase onto main of two commits, that stops at each: README.md is in
/// conflict both times, draw.rs at the second.
fn in_a_rebase(host: &Client, folder: &Path) {
    let commit = |readme: &str, draw: &str, message: &str| {
        std::fs::write(folder.join("README.md"), readme).unwrap();
        std::fs::write(folder.join("src/draw.rs"), draw).unwrap();
        git_in(folder, &host.0, &["commit", "-qam", message]);
    };
    commit("first\n", "one\ntwo\n", "First");
    commit("second\n", "one\nsecond\n", "Second");
    git_in(folder, &host.0, &["switch", "-q", "main"]);
    commit("main\n", "one\nmain\n", "Main");
    git_in(folder, &host.0, &["switch", "-q", "topic"]);
    let rebased = Command::new("/usr/bin/git").current_dir(folder).env_clear().env("HOME", &host.0).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1").args(["rebase", "-q", "main"]).output().unwrap();
    assert!(!rebased.status.success(), "a conflict");
}

/// The seam of a file's row in the panel, once it is listed there: what
/// Git waits in can be read a moment before its files are.
#[track_caller]
fn row_of(ship: &mut Ship, path: &str) -> String {
    let mut row = None;
    until(|| {
        row = ship.app.scene().lines().find(|line| line.starts_with("ship-file ") && line.split(' ').nth(7) == Some(path)).map(str::to_owned);
        row.is_some()
    });
    format!("ship-file {}", row.unwrap().split(' ').nth(1).unwrap())
}

/// Presses a file's row on its name: the ways to settle it stand at the
/// row's right.
#[track_caller]
fn open_on_name(ship: &mut Ship, path: &str) {
    let row = row_of(ship, path);
    let [x, y, _, height] = rect_of(&ship.app.scene(), &format!("{row} "));
    ship.app.ask(&format!("click {} {}", x + height * 3 / 2, y + height / 2));
}

/// What the right press on a file's row offers.
#[track_caller]
fn menu_on(ship: &mut Ship, path: &str) -> Vec<String> {
    let row = row_of(ship, path);
    let menu = ship.app.menu_of(&row);
    assert!(!menu.is_empty(), "no menu of {path}");
    // It is put away by no key, as one goes on to the page in front.
    ship.app.ask("focus out");
    ship.app.ask("focus in");
    menu
}

/// A press on a file in conflict opens the file as it is in the folder,
/// where it is resolved: never a diff, which Git has none of for a picture
/// or for a file the other side deleted. The right press offers a diff only
/// where there is one, and a file no side has any more opens nothing.
#[test]
fn a_press_on_a_file_in_conflict_opens_the_file_itself_and_never_an_empty_diff() {
    let mut ship = Ship::with(in_every_conflict);
    ship.see(" U src/pane.rs ");
    open_on_name(&mut ship, "README.md");
    until(|| open_files(&mut ship.app).0 == ["*README.md"]);
    until(|| ship.panel().iter().any(|line| line.starts_with("file ") && line.contains(" U README.md ") && line.ends_with(" front")));
    let menu = menu_on(&mut ship, "README.md");
    assert_eq!(menu[..2], ["Open Diff", "Open File"], "{menu:?}");
    // It opens at the first of Git's markers.
    open_on_name(&mut ship, "src/orbit.rs");
    until(|| {
        let (tabs, lines) = open_files(&mut ship.app);
        tabs.contains(&"*src/orbit.rs".to_owned()) && lines == "20 of 35"
    });
    // The picture shows as the folder has it.
    open_on_name(&mut ship, "photo.jpg");
    see(&mut ship.app, "\nfiles seen picture ");
    let menu = menu_on(&mut ship, "photo.jpg");
    assert!(menu[0] == "Open File" && !menu.iter().any(|row| row == "Open Diff"), "{menu:?}");
    // Main deleted it: what the branch has of it.
    open_on_name(&mut ship, "src/pane.rs");
    until(|| open_files(&mut ship.app).0.contains(&"*src/pane.rs".to_owned()));
    let menu = menu_on(&mut ship, "src/pane.rs");
    assert!(menu[0] == "Open File" && !menu.iter().any(|row| row == "Open Diff"), "{menu:?}");
    // Each side renamed it: the old name is nowhere, the new ones are.
    let before = open_files(&mut ship.app);
    let menu = menu_on(&mut ship, "notes.txt");
    assert!(!menu.iter().any(|row| row == "Open Diff" || row == "Open File") && menu.iter().any(|row| row == "Delete It"), "{menu:?}");
    open_on_name(&mut ship, "notes.txt");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = ship.app.scene();
    assert_eq!(open_files(&mut ship.app), before, "{scene}");
    assert!(!scene.contains("\nchanges ") && !scene.contains("\nreview-tab "), "{scene}");
    open_on_name(&mut ship, "notes-main.txt");
    until(|| open_files(&mut ship.app).0.contains(&"*notes-main.txt".to_owned()));
    // The diff Git has of one stands on the page of every other file's.
    let row = row_of(&mut ship, "README.md");
    ship.app.menu_of(&row);
    ship.app.ask("context-choose Open Diff");
    until(|| ship.app.scene().lines().any(|line| line.starts_with("change head ") && line.contains(" U README.md +")));
}

/// A file open since before the merge goes to its conflict once what Git
/// wrote into it is read, and a press on its row leaves the caret in the
/// conflict it is in.
#[test]
fn a_file_open_since_before_a_merge_is_shown_at_its_conflict() {
    let mut ship = Ship::with(|host, folder| {
        in_every_conflict(host, folder);
        git_in(folder, &host.0, &["merge", "--abort"]);
    });
    ship.app.search("orbit.rs");
    ship.app.pick("orbit.rs | src");
    until(|| open_files(&mut ship.app) == (vec!["*src/orbit.rs".to_owned()], "1 of 31".to_owned()));
    assert!(!Command::new("/usr/bin/git").current_dir(&ship.folder).env_clear().env("HOME", &ship.host.0).args(["merge", "-q", "main"]).status().unwrap().success());
    ship.stir();
    ship.see("\nship paused ");
    open_on_name(&mut ship, "src/orbit.rs");
    until(|| open_files(&mut ship.app).1 == "20 of 35");
    // Two lines down, still in it: the row leaves it there.
    send_key(&mut ship.app, 0x7d, 0);
    send_key(&mut ship.app, 0x7d, 0);
    until(|| open_files(&mut ship.app).1 == "22 of 35");
    open_on_name(&mut ship, "src/orbit.rs");
    send_key(&mut ship.app, 0x7e, 0);
    until(|| open_files(&mut ship.app).1 == "21 of 35");
}

/// A rebase stops at one commit after the other, with no branch out: what a
/// row opens at its second stop is that stop's, the file of the first stop
/// again and another beside it, and it is saved there.
#[test]
fn a_file_in_conflict_opens_at_every_stop_of_a_rebase() {
    let mut ship = Ship::with(in_a_rebase);
    let resolve = |ship: &mut Ship, path: &str, lines: &str, left: &str| {
        open_on_name(ship, path);
        until(|| {
            let (tabs, at) = open_files(&mut ship.app);
            tabs.contains(&format!("*{path}")) && at == lines
        });
        ship.app.ask("select-all");
        type_keys(&mut ship.app, "both");
        ship.app.ask("key down 1 100000 73 73 53");
        until(|| ship.panel().iter().any(|line| line == left));
    };
    ship.see(" Rebasing onto main (1 of 2)\n");
    resolve(&mut ship, "README.md", "1 of 6", "continue Continue Rebase");
    ship.app.click("ship continue");
    ship.see(" Rebasing onto main (2 of 2)\n");
    resolve(&mut ship, "src/draw.rs", "2 of 7", "conflicts 1 file is in conflict");
    resolve(&mut ship, "README.md", "1 of 6", "continue Continue Rebase");
    ship.app.click("ship continue");
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Second |")));
    assert!(!ship.app.scene().contains("\nship paused "), "{}", ship.app.scene());
    assert_eq!(ship.git(&["show", "topic:README.md", "topic:src/draw.rs"]), "bothboth");
}

/// Another branch is checked out under a file that is only read: it goes on
/// as that branch has it, and the next file opens beside it. What was typed
/// in one is of the branch it was typed on: it stays, and is not taken along.
#[test]
fn an_open_file_follows_the_branch_and_what_was_typed_does_not() {
    let mut ship = Ship::new();
    let open = |ship: &mut Ship, path: &str| {
        menu_on(ship, path);
        ship.app.choose("Open File");
    };
    ship.app.search("README.md");
    ship.app.pick("README.md");
    until(|| open_files(&mut ship.app) == (vec!["*README.md".to_owned()], "1 of 2".to_owned()));
    ship.git(&["switch", "-qc", "next"]);
    ship.write("README.md", "one\ntwo\nthree\n");
    ship.write("src/draw.rs", "one\n");
    ship.write("src/pane.rs", "two\n");
    ship.stir();
    ship.see(" M src/pane.rs ");
    open(&mut ship, "src/draw.rs");
    until(|| open_files(&mut ship.app).0 == ["README.md", "*src/draw.rs"]);
    ship.app.click("file-tab README.md");
    until(|| open_files(&mut ship.app).1 == "1 of 4");
    // Typed on this branch, and another one is checked out.
    type_keys(&mut ship.app, "x");
    ship.git(&["switch", "-qc", "last"]);
    open(&mut ship, "src/pane.rs");
    ship.see("\nfiles-error Changed");
    assert_eq!(open_files(&mut ship.app).0, ["*README.md", "src/draw.rs"]);
    assert_eq!(std::fs::read_to_string(ship.folder.join("README.md")).unwrap(), "one\ntwo\nthree\n");
}

/// A file whose markers were taken out by hand is resolved as soon as it is
/// saved, and Continue takes it. Undo asks first, as what was written goes,
/// and puts Git's markers back.
#[test]
fn a_file_resolved_by_hand_says_so_once_saved_and_undo_asks_before_the_markers_come_back() {
    let mut ship = Ship::with(in_conflict);
    ship.see("\nship paused ");
    open_on_name(&mut ship, "README.md");
    until(|| open_files(&mut ship.app).0 == ["*README.md"]);
    ship.app.ask("select-all");
    type_keys(&mut ship.app, "both");
    let has = |panel: &[String], line: &str| panel.iter().any(|said| said == line);
    assert!(has(&ship.panel(), "conflicts 1 file is in conflict"), "it is not saved yet");
    ship.app.ask("key down 1 100000 73 73 53");
    until(|| has(&ship.panel(), "continue Continue Merge"));
    let panel = ship.panel();
    assert!(panel.iter().any(|line| line.starts_with("file ") && line.contains(" U README.md Resolved")) && has(&panel, "conflicts Nothing is in conflict"), "{panel:?}");
    assert!(panel.iter().any(|line| line.starts_with("unsettle ") && line.ends_with(" Undo")) && !panel.iter().any(|line| line.starts_with("take ")), "{panel:?}");
    let undo = |ship: &mut Ship| {
        let row = row_of(ship, "README.md").replace("ship-file", "ship-unsettle");
        ship.app.click(&row);
        ship.see("Undo the resolution of “README.md”?");
    };
    undo(&mut ship);
    ship.see("Git’s markers come back, and what was written in it to resolve the conflict is lost.");
    ship.app.click("ship cancel");
    assert_eq!(std::fs::read_to_string(ship.folder.join("README.md")).unwrap(), "both");
    until(|| has(&ship.panel(), "continue Continue Merge"));
    undo(&mut ship);
    ship.app.click("ship confirm");
    until(|| has(&ship.panel(), "conflicts 1 file is in conflict"));
    let text = std::fs::read_to_string(ship.folder.join("README.md")).unwrap();
    assert!(text.contains("<<<<<<< ") && text.contains("topic\n") && text.contains("main\n"), "{text}");
}

/// Mark Resolved says what goes in: Git's markers where a text holds them,
/// else the file as it is in the folder.
#[test]
fn mark_resolved_asks_about_the_markers_only_where_there_are_any() {
    let mut ship = Ship::with(in_every_conflict);
    ship.see(" U src/pane.rs ");
    for (path, title, line) in [
        ("README.md", "“README.md” still has Git’s markers. Mark it as resolved?", "The markers are committed as they are."),
        ("photo.jpg", "Mark “photo.jpg” as resolved?", "It goes in as it is in the folder."),
    ] {
        let menu = menu_on(&mut ship, path);
        assert!(menu.iter().any(|row| row == "Mark Resolved"), "{menu:?}");
        ship.app.choose("Mark Resolved");
        ship.see(title);
        ship.see(line);
        ship.app.click("ship confirm");
        until(|| !ship.panel().iter().any(|line| line.starts_with("file ") && line.contains(&format!(" U {path} "))));
    }
    // A file only one side has asks nothing: Undo brings all of it back.
    let row = row_of(&mut ship, "notes-topic.txt").replace("ship-file ", "ship-take ");
    let chips = ship.panel();
    let keep = format!("{row} keep");
    if chips.iter().any(|line| line.starts_with(&keep["ship-".len()..])) {
        ship.app.click(&keep);
    } else {
        ship.app.click(&format!("{row} resolve"));
        ship.app.choose("Keep the File");
    }
    until(|| ship.panel().iter().any(|line| line.starts_with("file ") && line.contains(" notes-topic.txt Kept the file")));
    assert!(!ship.app.scene().contains("\nship question "), "{}", ship.app.scene());
}

/// Return is Continue's right after what was done in the panel, and the
/// Terminal's after a press or a key there.
#[test]
fn return_goes_on_with_a_merge_only_right_after_what_was_done_in_the_panel() {
    let plain = RETURN.replace(" 100000 ", " 0 ");
    let mut ship = Ship::with(in_conflict);
    ship.see("\nship paused ");
    let merged = |ship: &Ship| !ship.folder.join(".git/MERGE_HEAD").exists();
    // Something is still in conflict: nothing goes on.
    ship.app.click("ship paused");
    ship.app.ask(&plain);
    ship.app.click("ship-take 0 ours");
    until(|| ship.panel().iter().any(|line| line == "continue Continue Merge"));
    // The Terminal is pressed: Return is for it.
    let [x, y, width, height] = rect_of(&ship.app.scene(), "ship paused ");
    ship.app.ask(&format!("click {} {}", x - width, y + height * 6));
    ship.app.ask(&plain);
    // A key for it ends it as well, after a press in the panel.
    ship.app.click("ship paused");
    type_keys(&mut ship.app, "x");
    ship.app.ask(&plain);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!merged(&ship), "{}", ship.app.scene());
    ship.app.click("ship paused");
    ship.app.ask(&plain);
    until(|| merged(&ship));
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Merge branch 'main' into topic |")));
}

/// A merge that stopped at a conflict: the panel says what is left and
/// hands it to an agent in blue, Continue dim beside Abort. Once the last
/// file is taken, Continue Merge is the blue, and it goes on.
#[test]
fn a_paused_merge_says_what_is_left_and_continue_is_the_blue_once_nothing_is() {
    let mut ship = Ship::with(in_conflict);
    ship.see("\nship paused ");
    let panel = ship.panel();
    let has = |panel: &[String], line: &str| panel.iter().any(|said| said == line);
    assert!(has(&panel, "paused Merging main") && has(&panel, "conflicts 1 file is in conflict"), "{panel:?}");
    assert!(panel.iter().any(|line| line.starts_with("hand Ask ") && line.ends_with(" to Resolve the Conflicts")), "{panel:?}");
    assert!(has(&panel, "continue Continue Merge off") && has(&panel, "abort Abort Merge"), "{panel:?}");
    // The branch's whole file: the row says so, with the way back.
    ship.app.click("ship-take 0 ours");
    until(|| has(&ship.panel(), "continue Continue Merge"));
    let panel = ship.panel();
    assert!(has(&panel, "conflicts Nothing is in conflict") && !panel.iter().any(|line| line.starts_with("hand ")), "{panel:?}");
    assert!(panel.iter().any(|line| line.starts_with("file ") && line.contains(" README.md Took topic")), "{panel:?}");
    // In conflict again with both sides, then the other's.
    ship.app.click("ship-unsettle 0");
    until(|| has(&ship.panel(), "conflicts 1 file is in conflict"));
    ship.app.click("ship-take 0 theirs");
    until(|| has(&ship.panel(), "continue Continue Merge"));
    // It goes on: the merge is committed with Git's own message.
    ship.app.click("ship continue");
    until(|| ship.panel().iter().any(|line| line.starts_with("commit 0 Merge branch 'main' into topic |")));
    assert!(!ship.app.scene().contains("\nship paused "), "{}", ship.app.scene());
    assert_eq!(ship.git(&["show", "HEAD:README.md"]), "main");
}

/// A list longer than the panel ends at its edges: nothing of it is drawn
/// over Commit, nor over the bar at the window's bottom, however far it is
/// gone through.
#[test]
fn a_long_list_of_changes_stays_between_commit_and_the_foot_as_it_is_gone_through() {
    let mut ship = Ship::with(|_, folder| {
        for n in 0..60 {
            std::fs::write(folder.join(format!("src/part-{n:02}.txt")), "new\n").unwrap();
        }
    });
    ship.see("\nship-file 9 ");
    let scene = ship.app.scene();
    let [x, top, width, _] = rect_of(&scene, "ship group ");
    let foot = rect_of(&scene, "foot bar ");
    let list = [x + width / 2, top + 200];
    let frame = ship.host.0.join("list.png");
    let drawn = |ship: &mut Ship| {
        ship.app.ask(&format!("frame {}", frame.display()));
        let (wide, _, rgba) = ::desktop::png::read(&frame).unwrap();
        let part = |from: i32, to: i32| (from..to).flat_map(|y| rgba[(y as usize * wide + x as usize) * 4..][..width as usize * 4].to_vec()).collect::<Vec<u8>>();
        [part(0, top), part(foot[1] + 2, foot[1] + foot[3])]
    };
    let before = drawn(&mut ship);
    for _ in 0..3 {
        let was = ship.app.scene();
        ship.app.ask(&format!("wheel {} {} -1", list[0], list[1]));
        until(|| ship.app.scene() != was);
        let now = drawn(&mut ship);
        assert!(now[0] == before[0], "drawn over what is above the list");
        assert!(now[1] == before[1], "drawn over the foot");
    }
}

/// Settings takes the window's middle whole while a diff page or a file in
/// conflict stands: nothing of it is in sight or takes a key under it, and
/// it is there again as it was once Settings goes (0.31).
#[test]
fn settings_over_a_diff_or_a_file_in_conflict_draws_whole_and_gives_them_back() {
    let mut ship = Ship::with(in_conflict);
    // The file in conflict, with words typed in it.
    ship.see("\nship-file 0 ");
    open_on_name(&mut ship, "README.md");
    until(|| open_files(&mut ship.app).0 == ["*README.md"]);
    ship.app.ask("select-all");
    ship.app.ask("commit topic and more");
    see(&mut ship.app, "\nfiles-lines 1 1 1 true\n");
    // Settings opened at a section, as a project's menu and the seam open
    // it: no command, so the page is not set aside first.
    for section in ["projects", "general"] {
        ship.app.ask(&format!("settings {section}"));
        see(&mut ship.app, "\nsetting card ");
        let scene = ship.app.scene();
        assert!(!scene.contains("\nfiles") && !scene.contains("\nchanges ") && !scene.contains("\nchange-"), "{scene}");
        // A key under Settings is not the page's.
        ship.app.ask("commit typed into settings");
        ship.app.ask(ESCAPE);
        see(&mut ship.app, "\nfiles-lines 1 1 1 true\n");
    }
    ship.app.ask("key down 1 100000 73 73 53");
    see(&mut ship.app, "\nfiles-lines 1 1 1 false\n");
    assert_eq!(std::fs::read_to_string(ship.folder.join("README.md")).unwrap(), "topic and more");
    // The diff page of a file the merge brought, the same.
    ship.app.ask(ESCAPE);
    ship.app.ask("review-changes");
    see(&mut ship.app, "\nchanges ");
    ship.app.ask("settings projects");
    see(&mut ship.app, "\nsetting card ");
    assert!(!ship.app.scene().contains("\nchanges "), "{}", ship.app.scene());
    ship.app.ask(ESCAPE);
    see(&mut ship.app, "\nchanges ");
}
