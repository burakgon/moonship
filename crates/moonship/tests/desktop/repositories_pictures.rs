//! Pictures of a project with several Git repositories in each of its
//! states, in a light and a dark look and at the widths windows have, with
//! what the seam says of each beside it. Made by hand, on a Mac as on
//! Linux, to be looked at.
use super::repositories::{Both, at_github, work_of};
use super::shipping::{git_in, note_on, repository, shell_in};
use super::starting::{self, options};
use super::*;
use std::path::{Path, PathBuf};

/// Narrow, as most have it, and wide.
const SIZES: [(u32, u32); 3] = [(640, 700), (1200, 800), (1600, 1000)];
const USUAL: [(u32, u32); 1] = [(1200, 800)];

/// Where they go and which are asked for: all, or those whose name has one
/// of the words of `PAGE_ONLY`.
struct Pictures {
    folder: PathBuf,
    only: Option<String>,
}

impl Pictures {
    fn new() -> Self {
        let folder = PathBuf::from(std::env::var("PAGE_PICTURES").expect("PAGE_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, only: std::env::var("PAGE_ONLY").ok() }
    }

    fn take(&self, app: &mut App, name: &str, sizes: &[(u32, u32)]) {
        if self.only.as_ref().is_some_and(|only| !only.split(',').any(|word| name.contains(word))) {
            return;
        }
        let beside = ["changes", "commit", "files", "pull-changes"].iter().any(|of| name.starts_with(of));
        for (width, height) in sizes {
            app.ask(&format!("resize {width} {height}"));
            if beside {
                open_panel(app);
            }
            for theme in ["dark", "light"] {
                // The computer's own look comes back a moment later and
                // chooses its theme: this one is chosen after it.
                app.ask(&format!("appearance {theme}"));
                std::thread::sleep(std::time::Duration::from_millis(500));
                app.ask(&format!("theme {theme}"));
                std::thread::sleep(std::time::Duration::from_millis(300));
                app.still();
                let path = self.folder.join(format!("{name}-{width}-{theme}"));
                app.ask(&format!("frame {}.png", path.display()));
                std::fs::write(path.with_extension("txt"), app.scene()).unwrap();
            }
        }
        app.ask("resize 1200 800");
        app.still();
    }
}

/// A repository that joins while a chat goes on: what the chat says above the
/// message that has it, and after a no.
#[test]
#[ignore = "pictures, by hand"]
fn pictures_of_one_that_joins() {
    let pictures = Pictures::new();
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    std::fs::create_dir_all(host.0.join(".local/state")).unwrap();
    std::os::unix::fs::symlink(host.0.join("state"), host.0.join(".local/state/moonship")).unwrap();
    let all = ["web", "server", "docs", "ui"].map(|name| repository(&host, name).canonicalize().unwrap());
    let trust = |count: usize| {
        let trusted = all[..count].iter().map(|folder| format!(r#""{}":{{"hasTrustDialogAccepted":true}}"#, folder.display())).collect::<Vec<_>>().join(",");
        std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{trusted}}}}}"#)).unwrap();
    };
    let web = all[0].to_str().unwrap().to_owned();
    let add = |at: usize| host.ok(&["projects", "repositories", &web, "add", all[at].to_str().unwrap()]);
    trust(3);
    host.ok(&["projects", "add", &web]);
    add(1);
    let chat = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--agent", "claude"]).current_dir(&all[0]).output().unwrap();
    assert!(chat.status.success(), "{chat:?}");
    let mut app = super::talking::open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    let says = |app: &mut App, words: &str| {
        app.ask(&format!("commit {words}"));
        super::talking::press(app, 0x24, 0, ["\r"; 3]);
    };
    says(&mut app, "Keep people signed in");
    until(|| app.scene().contains("You said: Keep people signed in"));
    add(2);
    says(&mut app, "And say so in the docs");
    until(|| app.scene().contains("You said: And say so in the docs"));
    pictures.take(&mut app, "joins", &SIZES);
    add(3);
    says(&mut app, "And in the ui");
    see(&mut app, "\ntalk-card choice-deny ");
    pictures.take(&mut app, "joins-asks", &USUAL);
    app.click("talk-card choice-deny");
    until(|| app.scene().contains("did not get the message"));
    pictures.take(&mut app, "joins-not", &SIZES);
}

/// The panel beside the card, or over it where there is no room beside it.
fn open_panel(app: &mut App) {
    if !app.scene().contains("\npanel ") {
        app.click("button panel");
    }
}

/// The files a repository here has beside its first three, with their lines.
const FILES: [(&str, usize); 6] = [("src/auth/session.rs", 48), ("src/auth/token.rs", 24), ("src/routes/login.rs", 36), ("src/routes/logout.rs", 12), ("tests/login.rs", 60), ("package.json", 20)];

fn lines(count: usize, says: &str) -> String {
    (1..=count).map(|n| format!("    let step_{n} = {says}({n});\n")).collect()
}

/// A repository with a history and a server of its own, on a branch.
fn made(host: &Client, name: &str) -> PathBuf {
    let folder = repository(host, name);
    for (file, count) in FILES {
        std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
        std::fs::write(folder.join(file), lines(count, "next")).unwrap();
    }
    git_in(&folder, &host.0, &["add", "-A"]);
    git_in(&folder, &host.0, &["commit", "-qm", "Sign in with a token"]);
    let bare = format!("{}.git", name.replace('/', "-"));
    git_in(&host.0, &host.0, &["init", "-q", "--bare", &bare]);
    git_in(&folder, &host.0, &["remote", "add", "origin", host.0.join(&bare).to_str().unwrap()]);
    git_in(&folder, &host.0, &["push", "-q", "origin", "main"]);
    git_in(&folder, &host.0, &["switch", "-q", "-c", "ms/fix-login"]);
    git_in(&folder, &host.0, &["push", "-q", "-u", "origin", "ms/fix-login"]);
    folder
}

/// Changes the first `count` files of a repository, and commits nothing.
fn change(folder: &Path, count: usize) {
    for (nth, (file, of)) in FILES.iter().take(count).enumerate() {
        let kept: String = lines(*of, "next").lines().skip(1 + nth).map(|line| format!("{line}\n")).collect();
        std::fs::write(folder.join(file), format!("{}{kept}", lines(4 + 3 * nth, "retry"))).unwrap();
    }
}

fn commit(host: &Client, folder: &Path, message: &str) {
    git_in(folder, &host.0, &["commit", "-qam", message]);
}

/// A project of repositories with these names, the first its own, with a
/// shell in it.
fn project(host: &Client, names: &[&str]) -> Vec<PathBuf> {
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "pull-watch = off\n").unwrap();
    let folders: Vec<PathBuf> = names.iter().map(|name| made(host, name)).collect();
    shell_in(host, &folders[0]);
    let own = folders[0].to_str().unwrap();
    host.ok(&["projects", "add", own]);
    for other in &folders[1..] {
        host.ok(&["projects", "repositories", own, "add", other.to_str().unwrap()]);
    }
    host.ok(&["focus", "1"]);
    folders
}

fn window(host: &Client, waits: &str) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1200 800");
    app.ask("focus in");
    see(&mut app, "\nworkspace local.");
    open_panel(&mut app);
    see(&mut app, waits);
    app
}

/// What GitHub said last of a pull request from the branch it is on.
fn pull(host: &Client, name: &str, number: u32, title: &str, checks: &str) {
    use std::os::unix::fs::PermissionsExt;
    let list = host.ok(&["projects", "list"]);
    let at = list.find(&format!(r#"","name":"{name}","at":"#)).unwrap_or_else(|| panic!("no {name} in {list}"));
    let note = host.0.join(format!("state/restore.projects.{}.pull", &list[at - 32..at]));
    std::fs::write(&note, format!(r#"{{"version":1,"repo":"acme/{name}","branch":"ms/fix-login","number":{number},"title":"{title}","url":"https://github.com/acme/{name}/pull/{number}","state":"open","checks":"{checks}","failed":[],"conflict":false,"review":"","open":0,"head":"abc","said":[],"seen":1,"watch":false,"told":[],"event":1,"what":"","news":"","streak":0}}"#)).unwrap();
    std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// Goes over "Add Repository" in the menu that is open, so that what it has
/// opens beside it.
fn over_add(app: &mut App) {
    let scene = app.scene();
    let row = scene.lines().find_map(|line| line.strip_prefix("menu-row ")?.strip_suffix(" sub Add Repository")).and_then(|rest| rest.split(' ').next()).expect("Add Repository");
    let (x, y) = app.center_of(&format!("menu-row {row}"));
    app.ask(&format!("mouse move 0 {x} {y}"));
    see(app, "\nsub-menu-row ");
}

/// Changes with one repository, with two and with four.
#[test]
#[ignore]
fn pictures_of_changes() {
    let pictures = Pictures::new();
    // One, as it always was.
    let host = Client::new();
    let folders = project(&host, &["web"]);
    change(&folders[0], 3);
    let mut app = window(&host, "\nship-file 2 ");
    pictures.take(&mut app, "changes-one", &SIZES);
    drop(app);
    // Two: each with files, one with a commit to push.
    let host = Client::new();
    let folders = project(&host, &["web", "server"]);
    change(&folders[1], 2);
    commit(&host, &folders[1], "Refuse a token that is too old");
    change(&folders[1], 4);
    change(&folders[0], 3);
    let mut app = window(&host, "\nship-repository 1 ");
    see(&mut app, "\nship-file 1.1 ");
    std::thread::sleep(std::time::Duration::from_millis(700));
    pictures.take(&mut app, "changes-two", &SIZES);
    app.click("ship message");
    app.ask("commit Keep people signed in over a restart");
    pictures.take(&mut app, "changes-two-message", &USUAL);
    let (x, y) = app.center_of("ship-repository 1");
    app.ask(&format!("mouse move 0 {x} {y}"));
    pictures.take(&mut app, "changes-two-over", &USUAL);
    app.menu_from("ship more");
    pictures.take(&mut app, "changes-two-more", &USUAL);
    app.ask(starting::ESCAPE);
    app.click("ship-repository 1");
    see(&mut app, " in server");
    pictures.take(&mut app, "changes-two-second", &USUAL);
    drop(app);
    // Nothing is left.
    let host = Client::new();
    project(&host, &["web", "server"]);
    let mut app = window(&host, "\nship-repository 1 ");
    pictures.take(&mut app, "changes-none", &SIZES);
    drop(app);
    // Four: one with files, one that has a conflict, one with only a commit
    // to push, one with nothing; three of them with a pull request.
    let host = Client::new();
    let folders = project(&host, &["web", "server", "ui", "docs"]);
    change(&folders[0], 2);
    change(&folders[2], 1);
    commit(&host, &folders[2], "A button with room for its name");
    git_in(&folders[1], &host.0, &["switch", "-q", "main"]);
    std::fs::write(folders[1].join("src/auth/token.rs"), "one of them\n").unwrap();
    commit(&host, &folders[1], "Another token");
    git_in(&folders[1], &host.0, &["switch", "-q", "ms/fix-login"]);
    std::fs::write(folders[1].join("src/auth/token.rs"), "the other\n").unwrap();
    commit(&host, &folders[1], "A token of its own");
    let merge = std::process::Command::new("/usr/bin/git").current_dir(&folders[1]).env("HOME", &host.0).args(["merge", "-q", "main"]).output().unwrap();
    assert!(!merge.status.success());
    for (name, number, title, checks) in [("web", 12, "Sign in once", "passing"), ("server", 8, "Keep the login", "failing"), ("ui", 31, "Longer names", "running")] {
        pull(&host, name, number, title, checks);
    }
    let mut app = window(&host, "\nship-repository 3 ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut app, "changes-four", &SIZES);
    app.click("ship-repository 0");
    see(&mut app, " in web");
    pictures.take(&mut app, "changes-four-web", &USUAL);
}

/// Changes with many repositories, with long names and with Turkish ones,
/// and where one is not there.
#[test]
#[ignore]
fn pictures_of_many_repositories() {
    let pictures = Pictures::new();
    let host = Client::new();
    let names = ["web", "server", "ui", "docs", "billing", "search", "mailer", "images", "workers", "gateway", "ops", "design-tokens"];
    let folders = project(&host, &names);
    for (at, count) in [(0, 3), (1, 6), (4, 2), (7, 1), (9, 4)] {
        change(&folders[at], count);
    }
    change(&folders[2], 2);
    commit(&host, &folders[2], "Tokens for the dark look");
    let mut app = window(&host, "\nship-repository 0 ");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    pictures.take(&mut app, "changes-twelve", &SIZES);
    drop(app);
    let host = Client::new();
    let folders = project(&host, &["customer-portal-frontend", "customer-notifications-service", "infrastructure-as-code"]);
    change(&folders[0], 3);
    change(&folders[1], 2);
    commit(&host, &folders[1], "One");
    change(&folders[1], 4);
    pull(&host, "customer-notifications-service", 1284, "Tell people of a new sign-in", "failing");
    let mut app = window(&host, "\nship-repository 1 ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut app, "changes-long", &SIZES);
    drop(app);
    let host = Client::new();
    let folders = project(&host, &["müşteri-paneli", "ödeme-servisi", "İstanbul-şubesi-uygulaması"]);
    change(&folders[0], 2);
    change(&folders[1], 1);
    change(&folders[2], 3);
    let mut app = window(&host, "\nship-repository 2 ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut app, "changes-turkish", &SIZES);
    drop(app);
    // One whose folder went.
    let host = Client::new();
    let folders = project(&host, &["web", "server"]);
    change(&folders[0], 1);
    std::fs::rename(&folders[1], host.0.join("server-away")).unwrap();
    let mut app = window(&host, "\nship-repository 1 ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut app, "changes-missing", &SIZES);
    drop(app);
    // More in one folder than are taken by themselves.
    let host = Client::new();
    for name in ["api", "web", "ui", "docs", "jobs", "mail", "maps", "ops", "auth"] {
        repository(&host, &format!("acme/{name}"));
    }
    let acme = host.0.join("acme");
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    shell_in(&host, &acme);
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "Choose Repositories…");
    pictures.take(&mut app, "changes-too-many", &USUAL);
}

/// A commit in both that stops halfway: before it the second waits for its
/// own hook to be allowed, after it the first says it is committed, and the
/// second why it is not.
#[test]
#[ignore]
fn pictures_of_a_commit_in_both() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = project(&host, &["web", "server"]);
    change(&folders[0], 2);
    change(&folders[1], 3);
    for folder in &folders {
        git_in(folder, &host.0, &["add", "-A"]);
    }
    install_in(&host, "server/.git/hooks/pre-commit", "#!/bin/sh\necho 'src/auth/session.rs:3: unused variable step_3' >&2\nexit 1\n");
    let mut app = window(&host, "\nship-repository 1 ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut app, "commit-waits", &USUAL);
    app.click("ship-repository 1");
    see(&mut app, "\nship allow ");
    std::thread::sleep(std::time::Duration::from_millis(600));
    pictures.take(&mut app, "commit-allow", &SIZES);
    app.click("ship allow");
    see(&mut app, "\nship question ");
    pictures.take(&mut app, "commit-allow-asks", &USUAL);
    app.click("ship confirm");
    until(|| !app.scene().contains("\nship allow "));
    app.click("ship-repository 0");
    see(&mut app, " Commit 2 Files in web");
    app.click("ship message");
    app.ask("commit Keep people signed in over a restart");
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.menu_from("ship more");
    app.choose("Commit 5 Files in web and server");
    see(&mut app, "unused variable");
    pictures.take(&mut app, "commit-refused", &SIZES);
}

/// A commit in three that stops in the second, where a merge began meanwhile.
#[test]
#[ignore]
fn pictures_of_a_commit_that_stops_where_git_waits() {
    let pictures = Pictures::new();
    let host = Client::new();
    for folder in project(&host, &["web", "server", "docs"]) {
        change(&folder, 2);
        git_in(&folder, &host.0, &["add", "-A"]);
    }
    install_in(&host, "web/.git/hooks/pre-commit", "#!/bin/sh\nunset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE\ngit -C ../server rev-parse HEAD > ../server/.git/MERGE_HEAD\n");
    let mut app = window(&host, "\nship-repository 2 ");
    see(&mut app, "\nship allow ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    app.click("ship allow");
    see(&mut app, "\nship question ");
    app.click("ship confirm");
    until(|| !app.scene().contains("\nship allow "));
    app.click("ship message");
    app.ask("commit Keep people signed in over a restart");
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.menu_from("ship more");
    app.choose("Commit 6 Files in 3 Repositories");
    see(&mut app, "Merging in server.");
    pictures.take(&mut app, "commit-stops", &USUAL);
}

/// Two whose long names begin and end alike.
#[test]
#[ignore]
fn pictures_of_two_long_names_that_are_alike() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = project(&host, &["web", "customer-notifications-service", "customer-payments-service"]);
    change(&folders[1], 2);
    change(&folders[2], 3);
    let mut app = window(&host, "\nship-repository 2 ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut app, "changes-alike", &SIZES);
}

/// What × names before a repository leaves its project.
#[test]
#[ignore]
fn pictures_of_what_goes_with_a_repository() {
    let pictures = Pictures::new();
    let (mut both, _) = Both::with_words_in_server();
    both.open_its_page();
    both.app.click("button projects-take-out-server");
    see(&mut both.app, "A reply not sent on #8.");
    pictures.take(&mut both.app, "settings-unsaved", &USUAL);
}

/// The diff page: the chip with the repository, its menu, and the row at its
/// end that leads to the next.
#[test]
#[ignore]
fn pictures_of_the_diff_page() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = project(&host, &["web", "server"]);
    change(&folders[0], 1);
    change(&folders[1], 2);
    let mut app = window(&host, "\nship-file 0 ");
    app.click("ship-file 0");
    see(&mut app, "\nchange next ");
    pictures.take(&mut app, "diff", &SIZES);
    app.click("change source");
    see(&mut app, "\npick-head ");
    pictures.take(&mut app, "diff-source", &USUAL);
}

/// Notes on lines of two repositories: the head that counts them, their list
/// under the repositories' names, and what sends them.
#[test]
#[ignore]
fn pictures_of_the_notes_of_several() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = project(&host, &["web", "server"]);
    change(&folders[0], 2);
    change(&folders[1], 1);
    let mut app = window(&host, "\nship-file 0 ");
    let notes = [("ship-file 0", 2, "Why four times?"), ("ship-file 1", 6, "The same as in the session"), ("ship-file 1.0", 2, "The server has to refuse it too")];
    for (row, step, words) in notes {
        app.click(row);
        see(&mut app, "\nchange-line ");
        note_on(&mut app, &format!("+    let step_{step} = retry({step});"), words);
    }
    pictures.take(&mut app, "notes-head", &SIZES);
    app.menu_from("change more");
    pictures.take(&mut app, "notes-more", &USUAL);
    app.choose("Notes…");
    pictures.take(&mut app, "notes-list", &USUAL);
}

/// New work: each half, the details with two, four and nine repositories,
/// and the list of what one starts from.
#[test]
#[ignore]
fn pictures_of_new_work_in_several() {
    let pictures = Pictures::new();
    for (name, names) in [("two", vec!["web", "server"]), ("four", vec!["web", "server", "customer-notifications-service", "docs"]), ("nine", vec!["web", "server", "ui", "docs", "jobs", "mail", "maps", "ops", "auth"])] {
        let host = Client::new();
        install_in(&host, ".local/bin/claude", starting::AGENT);
        install_in(&host, ".local/bin/codex", starting::AGENT);
        let folders = project(&host, &names);
        change(&folders[0], 2);
        git_in(&folders[1], &host.0, &["branch", "develop"]);
        let mut app = window(&host, "\nship-repository 0 ");
        starting::new_card(&mut app);
        until(|| starting::half(&mut app, "branch").starts_with("New Branch | From main"));
        app.ask("commit Keep people signed in over a restart, in the browser and on the server");
        pictures.take(&mut app, &format!("work-{name}-folder"), if name == "two" { &SIZES } else { &USUAL });
        options(&mut app);
        see(&mut app, "\nnew-tick 1 ");
        pictures.take(&mut app, &format!("work-{name}-details"), &SIZES);
        if name == "two" {
            app.click("new-from-of 1");
            see(&mut app, "picker card ");
            pictures.take(&mut app, "work-two-from", &USUAL);
            app.ask("commit develop");
            app.pick("develop");
            until(|| starting::place(&mut app).contains("develop in server"));
            pictures.take(&mut app, "work-two-bases", &USUAL);
            app.click("new-tick 1");
            until(|| starting::place(&mut app).contains("in web alone"));
            pictures.take(&mut app, "work-two-alone", &USUAL);
        }
    }
    // A folder without Git, with files beside its repositories; one of them
    // has no commit yet.
    let host = Client::new();
    install_in(&host, ".local/bin/claude", starting::AGENT);
    for name in ["acme/api", "acme/web"] {
        made(&host, name);
    }
    let acme = host.0.join("acme");
    std::fs::write(acme.join("compose.yaml"), "services: {}\n").unwrap();
    std::fs::create_dir_all(acme.join("notes")).unwrap();
    git_in(&acme.join("notes"), &host.0, &["init", "-q"]);
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    shell_in(&host, &acme);
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "\nship-repository 1 ");
    starting::new_card(&mut app);
    options(&mut app);
    see(&mut app, "\nnew-tick 1 ");
    pictures.take(&mut app, "work-beside", &SIZES);
}

/// The page of a project in Settings: its repositories, and the setup, Git
/// hooks and starting point of each.
#[test]
#[ignore]
fn pictures_of_the_repositories_in_settings() {
    let pictures = Pictures::new();
    let wide = [(700, 700), (1200, 800), (1600, 1000)];
    let host = Client::new();
    project(&host, &["web"]);
    let mut app = window(&host, "\nworkspace local.web ");
    app.ask("settings projects");
    app.click("projects-row web");
    see(&mut app, "\nprojects-part new-work ");
    pictures.take(&mut app, "settings-one", &wide);
    drop(app);
    let host = Client::new();
    let folders = project(&host, &["web", "server", "customer-notifications-service"]);
    for name in ["docs", "ui"] {
        let folder = repository(&host, name);
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    std::fs::rename(&folders[2], host.0.join("away")).unwrap();
    repository(&host, "web/vendor/engine");
    let mut app = window(&host, "\nship-repository 1 ");
    app.ask("command 349");
    until(|| app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" docs")));
    pictures.take(&mut app, "settings-add", &USUAL);
    app.ask(starting::ESCAPE);
    app.click("ship-settings 2");
    see(&mut app, "\nbutton projects-take-out-server ");
    pictures.take(&mut app, "settings-repositories", &wide);
    app.click("button projects-take-out-server");
    until(|| app.scene().contains("Take it out of this project?"));
    pictures.take(&mut app, "settings-take-out", &USUAL);
    for part in ["setup", "git-hooks", "new-work"] {
        app.click(&format!("projects-part {part}"));
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("projects-part {part} ")) && line.contains(" chosen")));
        std::thread::sleep(std::time::Duration::from_millis(600));
        pictures.take(&mut app, &format!("settings-{part}"), &wide);
    }
}

/// Files with the repositories as its first rows, and what Find file and
/// Search find in all of them.
#[test]
#[ignore]
fn pictures_of_files_in_several() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = project(&host, &["web"]);
    change(&folders[0], 2);
    let mut app = window(&host, "\nship-file 0 ");
    app.click("button files");
    see(&mut app, "\nexplorer-file ");
    pictures.take(&mut app, "files-one", &USUAL);
    drop(app);
    let host = Client::new();
    let folders = project(&host, &["web", "server", "customer-notifications-service", "docs"]);
    change(&folders[0], 2);
    change(&folders[1], 3);
    std::fs::rename(&folders[3], host.0.join("away")).unwrap();
    let mut app = window(&host, "\nship-repository 1 ");
    app.click("button files");
    see(&mut app, "\nexplorer-root web open");
    until(|| app.scene().contains("\nexplorer-root server folded changed"));
    pictures.take(&mut app, "files-four", &SIZES);
    app.click("explorer-folder server");
    see(&mut app, "\nexplorer-root server open");
    app.click("explorer-folder server/src");
    app.click("explorer-folder server/src/auth");
    until(|| app.scene().contains("\nexplorer-status server/src/auth/token.rs "));
    app.click("explorer-file server/src/auth/token.rs");
    see(&mut app, "\nfiles-lines ");
    pictures.take(&mut app, "files-open", &SIZES);
    app.menu_of("explorer-folder server");
    pictures.take(&mut app, "files-menu", &USUAL);
    app.ask(starting::ESCAPE);
    app.click("explorer find");
    app.ask("commit log");
    see(&mut app, "\nexplorer-result server/");
    pictures.take(&mut app, "files-find", &USUAL);
    app.ask(starting::ESCAPE);
    app.ask(starting::ESCAPE);
    app.search("login");
    until(|| app.picks().iter().any(|row| row.contains("server/")));
    pictures.take(&mut app, "search-files", &USUAL);
    drop(app);
    let host = Client::new();
    for name in ["acme/api", "acme/web"] {
        made(&host, name);
    }
    let acme = host.0.join("acme");
    std::fs::write(acme.join("compose.yaml"), "services: {}\n").unwrap();
    std::fs::write(acme.join("README.md"), "Both\n").unwrap();
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    shell_in(&host, &acme);
    host.ok(&["focus", "1"]);
    let mut app = window(&host, "\nship-repository 1 ");
    app.click("button files");
    see(&mut app, "\nexplorer-file compose.yaml ");
    pictures.take(&mut app, "files-beside", &USUAL);
}

/// Where a repository is added: a project's menu, a piece of work's, and
/// Search; and what a deletion says of each.
#[test]
#[ignore]
fn pictures_of_the_ways_in_and_out() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = project(&host, &["web", "server", "ui"]);
    for name in ["docs", "infrastructure-as-code", "acme/web"] {
        let folder = repository(&host, name);
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    let list = host.ok(&["projects", "list"]);
    let web = first_workspace(&list);
    host.ok(&["projects", "create", web, "Keep the login"]);
    host.ok(&["projects", "create", web, "Refuse old tokens", "--repositories", web]);
    let work = work_of(&host, "keep-the-login");
    std::fs::write(folders[1].join(".git/info/exclude"), ".env\nnode_modules\n").unwrap();
    std::fs::write(work.join("server/.env"), "KEY=1\n").unwrap();
    change(&work.join("web"), 2);
    commit(&host, &work.join("web"), "Half of it");
    change(&work.join("server"), 3);
    change(&work.join("ui"), 1);
    let mut app = window(&host, "\nworkspace local.Keep_the_login ");
    // Two projects are called web: the row says which folder it is in.
    let web = app.scene().lines().find(|line| line.ends_with(" | ~/web")).unwrap().split(' ').take(2).collect::<Vec<_>>().join(" ");
    until(|| app.menu_of(&web).iter().any(|item| item == "docs"));
    over_add(&mut app);
    pictures.take(&mut app, "in-project", &USUAL);
    app.ask(starting::ESCAPE);
    until(|| app.menu_of("workspace local.Refuse_old_tokens").iter().any(|item| item == "server"));
    over_add(&mut app);
    pictures.take(&mut app, "in-work", &USUAL);
    app.ask(starting::ESCAPE);
    app.search("repository");
    until(|| app.picks().iter().any(|row| row.contains("Add Repository")));
    pictures.take(&mut app, "in-search", &USUAL);
    app.ask(starting::ESCAPE);
    app.ask(starting::ESCAPE);
    app.click("workspace local.Keep_the_login");
    see(&mut app, "\nship-repository 2 ");
    app.menu_of("workspace local.Keep_the_login");
    app.choose("Delete…");
    see(&mut app, "\ndelete card ");
    until(|| !app.scene().lines().any(|line| line.starts_with("delete confirm ") && line.ends_with(" off")));
    pictures.take(&mut app, "out-delete", &[(700, 700), (1200, 800)]);
}

/// A pull request of each: the tab, the page that leads to the other, and
/// the page of them all.
#[test]
#[ignore]
fn pictures_of_the_pull_requests_of_several() {
    let pictures = Pictures::new();
    let mut both = Both::with(at_github);
    let app = &mut both.app;
    pictures.take(app, "pull-changes", &SIZES);
    app.click("ship pull");
    see(app, "\npr beside ");
    pictures.take(app, "pull-page", &SIZES);
    app.click("pr beside-button");
    see(app, " Goes with acme/web#12.\n");
    app.ask("command 121");
    see(app, "\npulls row #8 ");
    pictures.take(app, "pull-all", &[(700, 700), (1200, 800)]);
}

/// A turn that changed files in two repositories, the question before going
/// back, and the card that asks for the folders.
#[test]
#[ignore]
fn pictures_of_a_turn_in_several() {
    let pictures = Pictures::new();
    for trusts in [true, false] {
        let host = Client::new();
        let folders = chats_of_both(&host, trusts);
        chat_in(&host, &folders[0]);
        let mut app = talking::open(&host);
        app.ask("focus in");
        see(&mut app, "\ntalk-composer ");
        app.ask("commit writes notes.txt one, ../server/notes.txt one, ../server/new.txt made");
        app.ask(starting::RETURN);
        if !trusts {
            see(&mut app, "Do you trust these folders?");
            pictures.take(&mut app, "turn-trust", &SIZES);
            continue;
        }
        see(&mut app, " 3 files in web and server +3 −2\n");
        pictures.take(&mut app, "turn", &SIZES);
        edit_from(&mut app, 0);
        see(&mut app, "\ntakeback helpers-off ");
        pictures.take(&mut app, "turn-back", &SIZES);
    }
}

/// A chat goes back where another agent worked in one of the repositories
/// meanwhile: under the turn, in the question before it and in the note after.
#[test]
#[ignore]
fn pictures_of_what_goes_back_in_several() {
    let pictures = Pictures::new();
    let host = Client::new();
    let folders = chats_of_both(&host, true);
    let [own, theirs] = [0, 1].map(|at| chat_in(&host, &folders[at]));
    let mut app = talking::open(&host);
    app.ask("focus in");
    let says = |app: &mut App, terminal: &str, words: &str| {
        app.click(&format!("agent local.{terminal}"));
        see(app, "\ntalk-composer ");
        std::thread::sleep(std::time::Duration::from_millis(400));
        app.ask(&format!("commit {words}"));
        app.ask(starting::RETURN);
    };
    says(&mut app, &own, "writes notes.txt one, ../server/notes.txt one");
    see(&mut app, " 2 files in web and server ");
    says(&mut app, &own, "wait here");
    see(&mut app, "\ntalk-dock stop ");
    says(&mut app, &theirs, "writes notes.txt theirs, more.txt theirs");
    see(&mut app, "\ntalk-changes ");
    app.click(&format!("agent local.{own}"));
    see(&mut app, "\ntalk-dock stop ");
    app.click("talk-dock stop");
    until(|| !app.scene().contains("\ntalk-dock stop "));
    std::thread::sleep(std::time::Duration::from_millis(1500));
    pictures.take(&mut app, "back-turns", &USUAL);
    for (at, name) in ["back-first", "back-second"].into_iter().enumerate() {
        edit_from(&mut app, at);
        see(&mut app, "\ntakeback helpers-off ");
        pictures.take(&mut app, name, &USUAL);
        if at == 0 {
            app.click("takeback cancel");
            until(|| !app.scene().contains("\ntakeback "));
        }
    }
    app.click("takeback helpers-off");
    see(&mut app, "\ntakeback helpers-on ");
    app.click("takeback keep");
    see(&mut app, "\ntalk-note-button back-");
    pictures.take(&mut app, "back-note", &USUAL);
}

/// web and server as one project of an agent that is played, which trusts
/// them or not.
fn chats_of_both(host: &Client, trusts: bool) -> Vec<PathBuf> {
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    std::fs::create_dir_all(host.0.join(".local/state")).unwrap();
    std::os::unix::fs::symlink(host.0.join("state"), host.0.join(".local/state/moonship")).unwrap();
    let folders: Vec<PathBuf> = ["web", "server"].map(|name| {
        let folder = repository(host, name);
        std::fs::write(folder.join("notes.txt"), "as committed\n").unwrap();
        git_in(&folder, &host.0, &["add", "-A"]);
        git_in(&folder, &host.0, &["commit", "-q", "-m", "Notes"]);
        folder.canonicalize().unwrap()
    }).into();
    if trusts {
        let trusted: Vec<String> = folders.iter().map(|folder| format!(r#""{}":{{"hasTrustDialogAccepted":true}}"#, folder.display())).collect();
        std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{}}}}}"#, trusted.join(","))).unwrap();
    }
    host.ok(&["projects", "add", folders[0].to_str().unwrap()]);
    host.ok(&["projects", "repositories", folders[0].to_str().unwrap(), "add", folders[1].to_str().unwrap()]);
    folders
}

/// A chat in this folder: its Terminal.
fn chat_in(host: &Client, folder: &Path) -> String {
    let chat = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--agent", "claude"]).current_dir(folder).output().unwrap();
    assert!(chat.status.success(), "{chat:?}");
    String::from_utf8(chat.stdout).unwrap().trim().to_owned()
}

/// Presses "Edit from Here" of one of the person's messages, the first is 0.
#[track_caller]
fn edit_from(app: &mut App, at: usize) {
    let scene = app.scene();
    let message = scene.lines().filter(|line| line.starts_with("talk-said ")).nth(at).unwrap_or_else(|| panic!("no message {at} in {scene}")).split(' ').nth(1).unwrap().to_owned();
    let [x, y, width, height] = rect_of(&scene, &format!("talk-said {message} "));
    app.ask(&format!("mouse move 0 {} {}", x + width / 2, y + height / 2));
    app.click(&format!("talk-under {message}/edit"));
}

/// A repository that is taken out with a file open that is typed in and a
/// reply that is not sent, and is put back.
#[test]
#[ignore]
fn pictures_of_a_repository_that_is_out_and_back() {
    let pictures = Pictures::new();
    let (mut both, _) = Both::with_words_in_server();
    pictures.take(&mut both.app, "out-1-open", &USUAL);
    both.open_its_page();
    both.app.click("button projects-take-out-server");
    see(&mut both.app, "A reply not sent on #8.");
    both.app.click("button projects-take-out-server");
    until(|| !closing::toasts(&mut both.app).is_empty());
    both.app.ask(starting::ESCAPE);
    until(|| !both.app.scene().contains("\nprojects page "));
    pictures.take(&mut both.app, "out-2-out", &USUAL);
    closing::press_offer(&mut both.app);
    see(&mut both.app, "\nfile-tab server/notes.txt ");
    std::thread::sleep(std::time::Duration::from_millis(900));
    pictures.take(&mut both.app, "out-3-back", &USUAL);
    both.app.click("file-tab server/notes.txt");
    see(&mut both.app, "\nfiles-lines ");
    pictures.take(&mut both.app, "out-4-file", &USUAL);
}
