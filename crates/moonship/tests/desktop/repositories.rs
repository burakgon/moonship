//! A project with several Git repositories in the window: Changes with each
//! of them under its name, the one button that says which it takes, and the
//! diff page that goes on from one to the next. With one repository nothing
//! of it is there.
use super::shipping::{git_in, in_conflict, note_on, panel_of, repository, shell_in};
use super::talking::{open, press};
use super::*;
use std::path::{Path, PathBuf};

#[path = "around.rs"]
mod around;

const RETURN: &str = "key down 24 100000 0d 0d 0d";
const ESCAPE: &str = "key down 35 0 1b 1b 1b";

/// A hook that ends as the test says so (`Both::go_on`), and tells that it
/// has begun (`Both::holds`).
const HOLDS: &str = "#!/bin/sh\n: > \"$HOME/holds\"\nwhile [ ! -e \"$HOME/go-on\" ]; do /bin/sleep 0.05; done\n";

/// An agent that writes the message of a commit: for the server at once, for
/// `web` as the test says so.
const WRITES: &str = r#"#!/bin/sh
[ "$1" = -p ] || exit 0
case "$(cat)" in
    *notes.txt*) says="Draw twice" ;;
    *) says="Say two"; while [ ! -e "$HOME/go-on" ]; do /bin/sleep 0.05; done ;;
esac
printf '{"type":"result","subtype":"success","is_error":false,"result":"%s"}' "$says"
"#;

/// `web`, with a shell in it, and `server` beside it in one project: each on
/// a branch of its own, with a server in a folder.
pub(super) struct Both {
    pub(super) app: App,
    host: Client,
    web: PathBuf,
    server: PathBuf,
}

impl Both {
    pub(super) fn with(prepare: impl FnOnce(&Client, &Path, &Path)) -> Self {
        let host = Client::new();
        let folders = Self::folders(&host, |web| _ = shell_in(&host, web), prepare);
        let app = App::start(&host, &["app", "--control"]);
        Self::shown(app, host, folders)
    }

    /// The same where the login the Terminals were begun in has ended: the
    /// window has a row that leads to starting them again.
    fn past_its_login(prepare: impl FnOnce(&Client, &Path, &Path)) -> Self {
        let home = super::another_login::Home::new();
        let folders = Self::folders(&home.client, |web| home.shell_in(web), prepare);
        let app = home.window_told_later();
        Self::shown(app, home.client, folders)
    }

    /// Makes the two, with `shell` in `web`.
    fn folders(host: &Client, shell: impl FnOnce(&Path), prepare: impl FnOnce(&Client, &Path, &Path)) -> [PathBuf; 2] {
        // Nothing looks at a pull request but what the test does.
        std::fs::create_dir_all(host.0.join("config")).unwrap();
        std::fs::write(host.0.join("config/settings"), "pull-watch = off\n").unwrap();
        let folders @ [web, server] = &["web", "server"].map(|name| {
            let folder = repository(host, name);
            let bare = format!("{name}.git");
            git_in(&host.0, &host.0, &["init", "-q", "--bare", &bare]);
            git_in(&folder, &host.0, &["remote", "add", "origin", host.0.join(&bare).to_str().unwrap()]);
            git_in(&folder, &host.0, &["push", "-q", "origin", "main"]);
            git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
            folder
        });
        shell(web);
        host.ok(&["projects", "add", web.to_str().unwrap()]);
        host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
        prepare(host, web, server);
        host.ok(&["focus", "1"]);
        folders.clone()
    }

    fn shown(mut app: App, host: Client, [web, server]: [PathBuf; 2]) -> Self {
        app.ask("resize 1280 800");
        app.ask("focus in");
        see(&mut app, "\nship-repository 0 ");
        Self { app, host, web, server }
    }

    /// Takes server out of the project, or puts it in, as from elsewhere.
    fn server_is(&self, what: &str) {
        let [web, server] = [&self.web, &self.server].map(|folder| folder.to_str().unwrap());
        self.host.ok(&["projects", "repositories", web, what, server]);
    }

    /// A line of the panel, as it says itself.
    #[track_caller]
    fn says(&mut self, line: &str) {
        let deadline = patience();
        loop {
            let panel = panel_of(&mut self.app);
            if panel.iter().any(|said| said == line) {
                return;
            }
            assert!(std::time::Instant::now() < deadline, "no {line:?} in {panel:#?}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    /// Waits until the button takes a press: not before what it names was
    /// drawn, nor for half a second after it was another repository's.
    #[track_caller]
    fn takes_a_press(&mut self) {
        until(|| self.app.scene().lines().any(|line| line.starts_with("ship panel ") && !line.ends_with(" rests")));
    }

    /// Presses the button once it says this, and has said so for a moment.
    #[track_caller]
    fn press(&mut self, says: &str) {
        self.says(&format!("next {says}"));
        self.takes_a_press();
        self.says(&format!("next {says}"));
        self.app.click("ship next");
    }

    #[track_caller]
    fn write_message(&mut self, words: &str) {
        self.app.click("ship message");
        self.app.ask(&format!("commit {words}"));
    }

    /// The last commit of each, by its first line.
    fn last(&self) -> [String; 2] {
        [&self.web, &self.server].map(|folder| git_in(folder, &self.host.0, &["log", "-1", "--format=%s"]))
    }

    /// All that `changed` leaves is staged in both, and `web` is chosen.
    fn with_all_staged(prepare: impl FnOnce(&Client, &Path, &Path)) -> Self {
        let mut both = Self::with(|host, web, server| {
            changed(host, web, server);
            prepare(host, web, server);
        });
        both.app.click("ship-box 0");
        both.app.click("ship-box 1.0");
        both.says("next Commit 1 File in server");
        both.app.click("ship-box 1");
        both.says("next Commit 2 Files in server");
        both.app.click("ship-repository 0");
        both.says("next Commit 1 File in web");
        both
    }

    /// Words for the other alone, with one more file there to commit after,
    /// and back in the first.
    #[track_caller]
    fn typed_in_server(&mut self, words: &str) {
        // It is there before the look that the press brings: none follows by
        // itself.
        std::fs::write(self.server.join("later.txt"), "of the next one\n").unwrap();
        self.app.click("ship-repository 1");
        self.says("repository 1 server, chosen, 3 files, 3 added, 1 removed | open");
        self.says("next Commit 2 Files in server");
        self.write_message(words);
        self.app.click("ship-repository 0");
        self.says("next Commit 1 File in web");
    }

    /// The same with an agent that writes their messages, and beside them
    /// another project with a Terminal of its own.
    fn with_an_agent() -> Self {
        let mut both = Self::with_all_staged(|host, _, _| {
            install_in(host, ".local/bin/claude", WRITES);
            let notes = repository(host, "notes");
            shell_in(host, &notes);
            host.ok(&["projects", "add", notes.to_str().unwrap()]);
        });
        see(&mut both.app, "\nship write ");
        both
    }

    /// Chooses a row of the menu under the button, once that takes a press.
    #[track_caller]
    fn choose(&mut self, row: &str) {
        self.takes_a_press();
        self.app.menu_from("ship more");
        self.app.choose(row);
    }

    /// Allows the chosen one its own hooks.
    #[track_caller]
    fn allow(&mut self, name: &str) {
        see(&mut self.app, "\nship allow ");
        self.takes_a_press();
        self.app.click("ship allow");
        see(&mut self.app, "\nship question ");
        self.app.click("ship confirm");
        self.says(&format!("programs-allowed Allowed for {name}."));
    }

    /// To the Terminal of a project, which has several repositories or one.
    #[track_caller]
    fn go_to(&mut self, terminal: &str, several: bool) {
        self.host.ok(&["focus", terminal]);
        until(|| self.app.scene().contains("\nship-repository 0 ") == several);
    }

    /// The commit has come to its hook, which holds it there.
    #[track_caller]
    fn holds(&self) {
        until(|| self.host.0.join("holds").exists());
    }

    /// What waits for the test goes on.
    fn go_on(&self) {
        std::fs::write(self.host.0.join("go-on"), "").unwrap();
    }

    /// This one is chosen, and nothing of its merge is in conflict any more.
    #[track_caller]
    fn goes_on(&mut self, name: &str) {
        until(|| {
            let panel = panel_of(&mut self.app);
            let chosen = panel.iter().any(|line| line.starts_with("repository ") && line.contains(&format!(" {name}, chosen,")));
            chosen && panel.iter().any(|line| line.starts_with("continue Continue Merge") && !line.ends_with(" off"))
        });
    }

    /// Where a file stands in the list once that is read, as in "1", or
    /// "0.1" for one of the repository that is not chosen.
    #[track_caller]
    fn file(&mut self, name: &str) -> String {
        let mut at = None;
        until(|| {
            let panel = panel_of(&mut self.app);
            let line = panel.iter().find(|line| line.starts_with("file ") && line.split(' ').any(|word| word == name));
            at = line.and_then(|line| line.split(' ').nth(1)).map(str::to_owned);
            at.is_some()
        });
        at.unwrap()
    }

    /// Another repository than the first is chosen, by itself or by a press.
    #[track_caller]
    fn is_chosen(&mut self, name: &str) {
        until(|| panel_of(&mut self.app).iter().any(|line| line.starts_with("repository ") && line.contains(&format!(" {name}, chosen"))));
    }

    /// Of server a message for its next commit, a reply on the page of its pull
    /// request, and notes.txt, typed in and in front: what that says.
    #[track_caller]
    pub(super) fn with_words_in_server() -> (Self, String) {
        Self::with(with_one_file).words_in_server()
    }

    /// The same where that pull request and that file are there.
    #[track_caller]
    fn words_in_server(mut self) -> (Self, String) {
        self.is_chosen("server");
        self.write_message("Keep the login");
        self.takes_a_press();
        self.app.click("ship pull");
        see(&mut self.app, "\npr tab-conversation ");
        self.app.click("pr tab-conversation");
        see(&mut self.app, "\npr reply-0 ");
        self.app.click("pr reply-0");
        self.app.ask("paste Because of the rows.");
        see(&mut self.app, " text Because of the rows.\n");
        let typed = self.typed_in_notes();
        assert_eq!((labels(&mut self.app), pull_tabs(&mut self.app)), (vec!["notes.txt".to_owned()], vec!["back server #8 Keep the login".to_owned()]));
        (self, typed)
    }

    /// Opens notes.txt of server, which is chosen, and types in it: what the
    /// file says then.
    #[track_caller]
    fn typed_in_notes(&mut self) -> String {
        let at = self.file("notes.txt");
        self.app.menu_of(&format!("ship-file {at}"));
        self.app.choose("Open File");
        until(|| labels(&mut self.app).len() == 1);
        see(&mut self.app, "\nfile code ");
        self.app.click("file code");
        self.app.ask("commit and more");
        until(|| self.app.scene().lines().any(|line| line.starts_with("files-lines ") && line.ends_with(" true")));
        let says = super::along::text(&mut self.app);
        assert!(says.contains("and more"), "{says}");
        says
    }

    /// To the project's page in Settings, at its repositories. With no other
    /// project to add it asks for a folder at once, which is not wanted here.
    #[track_caller]
    pub(super) fn open_its_page(&mut self) {
        self.app.ask("resize 1736 1100");
        self.app.ask("command 349");
        see(&mut self.app, "\nbutton projects-take-out-server ");
        see(&mut self.app, "\nfolders local ");
        self.app.ask(ESCAPE);
        until(|| !self.app.scene().contains("\nfolders local "));
    }

    /// What is written for a commit in the chosen one.
    fn message(&mut self) -> String {
        panel_of(&mut self.app).into_iter().find(|line| line.starts_with("message ")).unwrap_or_default()
    }
}

/// GitHub as each has it: a stand-in that answers by the repository it is
/// asked about.
const GH: &str = r#"#!/bin/sh
case "$1 $2" in
    "auth status") exit 0 ;;
    "api --hostname") echo '{}'; exit 0 ;;
esac
input=$(cat)
case "$input" in *'"name":"server"'*) of=server ;; *) of=web ;; esac
case "$input" in
    *mergePullRequest*) cp "$HOME/$of.merged" "$HOME/$of.page"; echo '{"data":{}}' ;;
    *viewerDefaultMergeMethod*) cat "$HOME/$of.page" ;;
    *) cat "$HOME/$of.reply" ;;
esac
"#;

/// Puts the GitHub of the repository in `folder` beside it, where it has the
/// branch of its pull request.
fn with_its_github(host: &Client, folder: &Path, name: &str) {
    let there = host.0.join(format!("github/{name}.git"));
    git_in(folder, &host.0, &["clone", "-q", "--bare", folder.to_str().unwrap(), there.to_str().unwrap()]);
    git_in(&there, &host.0, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    git_in(folder, &host.0, &["config", "--global", &format!("url.{}.insteadOf", there.display()), &format!("git@github.com:acme/{name}.git")]);
}

/// The tabs of pull requests, each with whether it is in front.
fn pull_tabs(app: &mut App) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix("pull-tab ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// Where the one branch made for new work begins in a repository.
fn made_from(host: &Client, folder: &Path) -> String {
    git_in(folder, &host.0, &["for-each-ref", "--format=%(objectname)", "refs/heads/ms"])
}

/// A pull request for each from its branch `topic`, as they were last seen:
/// web's checks passed, one of server's failed.
pub(super) fn at_github(host: &Client, web: &Path, server: &Path) {
    pull_of(host, web, "web", 12, "Sign in once", "passing");
    pull_of(host, server, "server", 8, "Keep the login", "failing");
}

/// The same for the repository in `folder`, called `name` there and here.
fn pull_of(host: &Client, folder: &Path, name: &str, number: u64, title: &str, checks: &str) {
    use std::os::unix::fs::PermissionsExt;
    install_in(host, "gh", GH);
    let list = host.ok(&["projects", "list"]);
    std::fs::write(folder.join("README.md"), "two\n").unwrap();
    git_in(folder, &host.0, &["commit", "-qam", title]);
    git_in(folder, &host.0, &["remote", "set-url", "origin", &format!("git@github.com:acme/{name}.git")]);
    git_in(folder, &host.0, &["update-ref", "refs/remotes/origin/topic", "topic"]);
    for (what, told) in ["reply", "page"].into_iter().zip(pull_page::answers(&host.0, folder, &format!("acme/{name}"), number, title)) {
        let told = if checks == "passing" { told.replace("FAILURE", "SUCCESS") } else { told };
        std::fs::write(host.0.join(format!("{name}.{what}")), told).unwrap();
    }
    let at = list.find(&format!(r#"","name":"{name}","at":"#)).unwrap_or_else(|| panic!("no {name} in {list}"));
    let note = host.0.join(format!("state/restore.projects.{}.pull", &list[at - 32..at]));
    std::fs::write(&note, format!(r#"{{"version":1,"repo":"acme/{name}","branch":"topic","number":{number},"title":"{title}","url":"https://github.com/acme/{name}/pull/{number}","state":"open","checks":"{checks}","failed":[],"conflict":false,"review":"","open":0,"head":"abc","said":[],"seen":1,"watch":false,"told":[],"event":1,"what":"","news":"","streak":0}}"#)).unwrap();
    std::fs::set_permissions(&note, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// Each with its pull request, and a new file in server.
fn with_one_file(host: &Client, web: &Path, server: &Path) {
    at_github(host, web, server);
    std::fs::write(server.join("notes.txt"), "new\n").unwrap();
}

/// Nobody opened a pull request yet for what server has on its branch.
fn nothing_open_for_server(host: &Client) {
    let reply = host.0.join("server.reply");
    let told = std::fs::read_to_string(&reply).unwrap();
    let (before, open) = told.split_once(r#""pullRequests":{"nodes":["#).unwrap();
    let (_, after) = open.split_once(r#"],"pageInfo""#).unwrap();
    std::fs::write(&reply, format!(r#"{before}"pullRequests":{{"nodes":[],"pageInfo"{after}"#)).unwrap();
    let mut notes = std::fs::read_dir(host.0.join("state")).unwrap().map(|note| note.unwrap().path());
    let of_server = |note: &PathBuf| note.extension().is_some_and(|of| of == "pull") && std::fs::read_to_string(note).unwrap().contains("acme/server");
    std::fs::remove_file(notes.find(of_server).unwrap()).unwrap();
}

/// The names on the tabs of files, from the left.
fn labels(app: &mut App) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix("file-label ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// A file of `web` and two of `server` that are not committed.
fn changed(_: &Client, web: &Path, server: &Path) {
    std::fs::write(web.join("README.md"), "two\n").unwrap();
    std::fs::write(server.join("src/draw.rs"), "one\nTWO\n").unwrap();
    std::fs::write(server.join("notes.txt"), "new\n").unwrap();
}

#[test]
fn the_button_names_the_repository_it_takes() {
    let mut both = Both::with(changed);
    // Each under its name with its files, the first with changes chosen.
    both.says("repository 0 web, chosen, 1 file, 1 added, 1 removed | open");
    both.says("repository 1 server, 2 files, 2 added, 1 removed | open");
    both.says("next Commit in web off");
    both.says("file 0 M README.md +1 −1");
    both.says("file 1.0 A notes.txt +1");
    // A tick turns in its own repository and chooses that one.
    both.app.click("ship-box 1.1");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.says("repository 0 web, 1 file, 1 added, 1 removed | open");
    until(|| git_in(&both.server, &both.host.0, &["diff", "--cached", "--name-only"]) == "src/draw.rs");
    both.write_message("Draw twice");
    both.press("Commit 1 File in server");
    until(|| both.last()[1] == "Draw twice");
    // Nothing of the other went, and the choice stays where files are left.
    assert_eq!(both.last(), ["Start", "Draw twice"]);
    both.says("next Commit in server off");
    both.says("group Commits since main in server 1 | Open Diff");
    // Its name, pressed, chooses the other: its message and its commits.
    both.app.click("ship-repository 0");
    both.says("next Commit in web off");
    both.says("repository 0 web, chosen, 1 file, 1 added, 1 removed | open");
    // Pressed again it folds, and the button stays.
    both.app.click("ship-repository 0");
    both.says("repository 0 web, chosen, 1 file, 1 added, 1 removed | folded");
    both.says("next Commit in web off");
}

#[test]
fn a_press_on_a_row_never_moves_the_button() {
    let mut both = Both::with(changed);
    both.says("next Commit in web off");
    // The diff of a file of the other one: the page says whose it is.
    both.app.click("ship-file 1.1");
    see(&mut both.app, " M src/draw.rs +1 −1 front\n");
    until(|| both.app.scene().lines().any(|line| line.starts_with("changes ") && line.ends_with(" server · Uncommitted")));
    until(|| both.app.ask("copy").contains("+TWO"));
    both.says("next Commit in web off");
    // Its last row leads on to the one before, in the same tab.
    see(&mut both.app, " Next: web, 1 file\n");
    both.app.click("change next");
    until(|| both.app.scene().lines().any(|line| line.starts_with("changes ") && line.ends_with(" web · Uncommitted")));
    until(|| both.app.ask("copy").contains("+two"));
    assert_eq!(both.app.scene().matches("\nreview-tab ").count(), 1);
    both.says("file 0 M README.md +1 −1 front");
    // The menu of what the page is of begins with the repositories.
    both.app.click("change source");
    until(|| both.app.picks().starts_with(&["[Repositories]", "web | 1 file | held", "server | 2 files", "[Changes in web]", "*Uncommitted | 1 file | held"].map(str::to_owned)));
    both.app.pick("server");
    until(|| both.app.scene().lines().any(|line| line.starts_with("changes ") && line.ends_with(" server · Uncommitted")));
    both.says("next Commit in web off");
}

/// While an agent works the diff in front follows what it does also in one
/// that is not the chosen one, where not even the counts tell of it.
#[test]
fn the_diff_of_another_than_the_chosen_one_goes_with_what_changes_there() {
    let mut both = Both::with(changed);
    both.says("next Commit in web off");
    both.app.click("ship-file 1.1");
    until(|| both.app.ask("copy").contains("+TWO"));
    both.host.ok(&["write", "1", "printf '\\033]7501;state=working:app=claude\\007'; sleep 600\r"]);
    until(|| both.host.ok(&["status"]).contains("working"));
    std::thread::sleep(std::time::Duration::from_millis(500));
    std::fs::write(both.server.join("src/draw.rs"), "one\nTEN\n").unwrap();
    until(|| both.app.ask("copy").contains("+TEN"));
    both.says("repository 1 server, 2 files, 2 added, 1 removed | open");
    both.says("next Commit in web off");
}

/// A file opened from Changes is the one of its own repository, and its tab
/// says which where another file has the same name.
#[test]
fn files_of_one_name_are_told_apart_by_their_repositories() {
    let mut both = Both::with(|_, web, server| {
        std::fs::write(web.join("README.md"), "of web\n").unwrap();
        std::fs::write(server.join("README.md"), "of server\n").unwrap();
    });
    both.says("file 1.0 M README.md +1 −1");
    both.app.menu_of("ship-file 0");
    both.app.choose("Open File");
    until(|| labels(&mut both.app) == ["README.md"]);
    see(&mut both.app, "\nfiles-where web / README.md\n");
    both.app.menu_of("ship-file 1.0");
    both.app.choose("Open File");
    until(|| labels(&mut both.app) == ["web/README.md", "server/README.md"]);
    see(&mut both.app, "\nfiles-where server / README.md\n");
    both.app.ask("command 21");
    until(|| both.app.ask("copy").contains("of server"));
}

/// Visual Studio and many a tool of Windows begin a file with a byte order mark:
/// what changed in it is shown, and the file itself. macOS counted one letter less
/// than the window did, and the App ended, again at each start.
#[test]
fn a_file_that_begins_with_a_byte_order_mark_is_shown_in_changes_and_by_itself() {
    let mut both = Both::with(|_, web, server| {
        std::fs::write(web.join("README.md"), "\u{feff}using Web;\n").unwrap();
        std::fs::write(server.join("README.md"), "\u{feff}using Server;\n").unwrap();
    });
    both.says("file 1.0 M README.md +1 −1");
    both.app.click("ship-file 1.0");
    until(|| both.app.ask("copy").contains("using Server;"));
    both.app.menu_of("ship-file 0");
    both.app.choose("Open File");
    until(|| labels(&mut both.app).contains(&"README.md".to_owned()));
    both.app.ask("command 21");
    until(|| both.app.ask("copy").contains("using Web;"));
}

/// What is not saved in a file of any of its repositories is said before a
/// project goes; and none of its files stays open once it is gone.
#[test]
fn a_file_not_saved_in_any_repository_is_said_before_its_project_goes() {
    let mut both = Both::with(|_, web, server| {
        std::fs::write(web.join("README.md"), "of web\n").unwrap();
        std::fs::write(server.join("README.md"), "of server\n").unwrap();
    });
    both.says("file 1.0 M README.md +1 −1");
    both.app.menu_of("ship-file 1.0");
    both.app.choose("Open File");
    until(|| labels(&mut both.app) == ["README.md"]);
    both.app.ask("commit Draft ");
    until(|| both.app.scene().lines().any(|line| line.starts_with("files-lines ") && line.ends_with(" true")));
    both.app.menu_of("workspace local.web");
    both.app.choose("Remove from Moonship…");
    until(|| both.app.scene().contains("\nremove-project-says Lost 1 open file with changes you did not save.\n"));
    both.app.click("remove-project remove");
    until(|| !both.app.scene().contains("\nworkspace local.web ") && labels(&mut both.app).is_empty());
    assert_eq!(std::fs::read_to_string(both.server.join("README.md")).unwrap(), "of server\n");
}

#[test]
fn after_a_commit_the_next_with_changes_is_chosen_and_a_push_moves_nothing() {
    let mut both = Both::with(changed);
    both.app.click("ship-box 0");
    both.write_message("Say two");
    both.press("Commit 1 File in web");
    // What was done stands by its name, as the button is another's now.
    both.says("said Committed in web.");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.says("next Commit in server off");
    both.says("repository 0 web, No changes, 1 commit to push");
    assert_eq!(both.last(), ["Say two", "Start"]);
    // A push of the first is one press on its name away, and stays there.
    both.app.click("ship-repository 0");
    both.press("Push Branch in web");
    let head = git_in(&both.web, &both.host.0, &["rev-parse", "HEAD"]);
    until(|| std::fs::read_to_string(both.host.0.join("web.git/refs/heads/topic")).is_ok_and(|tip| tip.trim() == head));
    both.says("repository 0 web, chosen, No changes");
    std::thread::sleep(std::time::Duration::from_millis(400));
    both.says("repository 0 web, chosen, No changes");
    assert!(!both.host.0.join("server.git/refs/heads/topic").exists());
}

/// Commit and Push goes on to the next as a commit alone does, and says what
/// happened last.
#[test]
fn a_commit_that_is_pushed_too_says_that_and_the_next_with_changes_is_chosen() {
    let mut both = Both::with(changed);
    both.app.click("ship-box 0");
    both.write_message("Say two");
    both.says("next Commit 1 File in web");
    assert!(both.app.menu_from("ship more").iter().any(|row| row == "Commit and Push"));
    both.app.choose("Commit and Push");
    both.says("said Pushed web.");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.says("repository 0 web, No changes");
    let head = git_in(&both.web, &both.host.0, &["rev-parse", "HEAD"]);
    assert_eq!(std::fs::read_to_string(both.host.0.join("web.git/refs/heads/topic")).unwrap().trim(), head);
}

/// The last commit leaves nothing changed in either: both stand in the list,
/// in the project's order, though the pointer lies on the button still.
#[test]
fn after_the_last_commit_each_repository_is_in_sight() {
    let mut both = Both::with(|_, _, server| std::fs::write(server.join("notes.txt"), "new\n").unwrap());
    both.says("repository 1 server, chosen, 1 file, 1 added | open");
    both.app.click("ship-box 0");
    both.write_message("Write it down");
    both.press("Commit 1 File in server");
    both.says("repository 1 server, chosen, 1 commit to push");
    both.says("repository 0 web");
    both.says("empty No changes since the last commit.");
    both.says("next Push Branch in server");
}

/// The folder of the chosen one goes while it is looked at: what was read of
/// it goes too, and the rest of the window knows. As it comes back so does
/// all of it, with the words written for it.
#[test]
fn a_repository_whose_folder_goes_while_it_is_chosen_is_shown_as_gone() {
    let mut both = Both::with(changed);
    both.app.click("ship-repository 1");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.write_message("Draw it once");
    until(|| along::message(&mut both.app) == "Draw it once");
    let away = both.host.0.join("server-away");
    let stirs = |both: &mut Both| both.host.ok(&["write", "1", "/bin/sleep 0.2\r"]);
    std::fs::rename(&both.server, &away).unwrap();
    stirs(&mut both);
    both.says("empty server: Its folder is not there.");
    both.says("repository 1 server, chosen");
    let panel = panel_of(&mut both.app);
    let of_it = |line: &&String| ["branch ", "message ", "next ", "reason ", "group ", "commit "].iter().any(|what| line.starts_with(what));
    assert_eq!(panel.iter().find(of_it), None, "{panel:#?}");
    // Files has it as gone, and does not try to read it.
    both.app.click("button files");
    until(|| both.app.scene().lines().any(|line| line.starts_with("explorer-root ") && line.contains(" missing")));
    assert!(closing::toasts(&mut both.app).is_empty(), "{}", both.app.scene());
    both.app.click("button changes");
    std::fs::rename(&away, &both.server).unwrap();
    stirs(&mut both);
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    until(|| panel_of(&mut both.app).iter().any(|line| line.starts_with("message ") && line.contains("Draw it once")));
}

/// The first look that finds the folder of a repository gone takes along what
/// was counted in it, also where nothing else goes on: here the one at the
/// repository a press chooses.
#[test]
fn what_was_counted_in_a_repository_goes_with_the_first_look_that_finds_its_folder_gone() {
    let mut both = Both::with(changed);
    both.says("repository 1 server, 2 files, 2 added, 1 removed | open");
    // Whatever is looked at as the window opens is over.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    std::fs::rename(&both.server, both.host.0.join("server-away")).unwrap();
    both.app.click("ship-repository 1");
    both.says("repository 1 server, chosen");
    both.says("empty server: Its folder is not there.");
}

/// What can be done with all of a repository comes up beside its name under
/// a pointer that moves there. A press where none moved is on the name, and
/// so is the next one at the same place.
#[test]
fn a_name_has_its_links_for_a_pointer_and_not_for_a_press() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        git_in(server, &host.0, &["add", "-A"]);
    });
    let links = |app: &mut App| panel_of(app).iter().filter(|line| ["stage-all ", "unstage-all ", "open-diff "].iter().any(|link| line.starts_with(link))).cloned().collect::<Vec<_>>();
    both.says("box 1.1 on");
    both.app.click("ship-repository 1");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.app.click("ship-repository 1");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | folded");
    assert_eq!(links(&mut both.app), [""; 0]);
    let (x, y) = both.app.center_of("ship-repository 0");
    both.app.ask(&format!("mouse move 0 {x} {y}"));
    both.says("stage-all 0 Stage All");
    assert_eq!(links(&mut both.app), ["open-diff 0 Open Diff", "stage-all 0 Stage All"]);
    both.app.click("ship-stage-all 0");
    both.says("repository 0 web, chosen, 1 file, 1 added, 1 removed | open");
    both.says("box 0 on");
    // The diff of all that is not committed there.
    let (x, y) = both.app.center_of("ship-repository 1");
    both.app.ask(&format!("mouse move 0 {x} {y}"));
    both.app.click("ship-open-diff 1");
    until(|| both.app.scene().lines().any(|line| line.starts_with("changes ") && line.ends_with(" server · Uncommitted")));
    both.says("repository 0 web, chosen, 1 file, 1 added, 1 removed | open");
}

#[test]
fn a_commit_in_both_stops_at_the_first_refusal_and_says_so() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        install_in(host, "server/.git/hooks/pre-commit", "#!/bin/sh\necho 'no tabs in here' >&2\nexit 1\n");
    });
    // The hook of the second waits for its yes, which is asked for by name.
    both.app.click("ship-repository 1");
    see(&mut both.app, "\nship allow ");
    // As the button, it takes no press just as its name is another.
    both.takes_a_press();
    // What would run is shown first, and the yes is to that one.
    both.app.click("ship allow");
    see(&mut both.app, "\nship question ");
    let scene = both.app.scene();
    assert!(scene.contains(" confirm Git hooks and helpers of server\n") && scene.contains(" until you allow them for server; "), "{scene}");
    both.app.click("ship confirm");
    both.says("programs-allowed Allowed for server.");
    std::thread::sleep(std::time::Duration::from_millis(600));
    both.app.click("ship-box 0");
    both.app.click("ship-box 1");
    both.says("next Commit 2 Files in server");
    both.app.click("ship-box 0.0");
    both.says("next Commit 1 File in web");
    both.write_message("Two of a kind");
    both.takes_a_press();
    let menu = both.app.menu_from("ship more");
    assert_eq!(menu.last().map(String::as_str), Some("Commit 3 Files in web and server"), "{menu:?}");
    both.app.choose("Commit 3 Files in web and server");
    // The first went; the second says why not, and has the words to go on
    // with.
    both.says("said Committed in web. server was not committed.");
    until(|| panel_of(&mut both.app).iter().any(|line| line.starts_with("reason server: ") && line.contains("no tabs in here")));
    assert_eq!(both.last(), ["Two of a kind", "Start"]);
    both.says("next Commit 2 Files in server");
    std::fs::remove_file(both.server.join(".git/hooks/pre-commit")).unwrap();
    both.press("Commit 2 Files in server");
    until(|| both.last()[1] == "Two of a kind");
}

/// The message in sight goes to each of them, whatever was typed for one
/// alone before: that is in its field again after.
#[test]
fn a_commit_in_both_takes_the_message_in_sight() {
    let mut both = Both::with_all_staged(|_, _, _| {});
    both.typed_in_server("wip, ask Ada");
    both.write_message("Add the login");
    both.choose("Commit 3 Files in web and server");
    both.says("said Committed in web and server.");
    assert_eq!(both.last(), ["Add the login", "Add the login"]);
    // The next with something to commit is chosen.
    both.says("next Commit in server off");
    assert!(both.message().contains("wip, ask Ada"), "{}", both.message());
}

/// One that is refused stays in the field in sight and is in no other. As it
/// is corrected there, each gets it as it is then.
#[test]
fn a_message_for_both_that_was_refused_is_corrected_once() {
    let mut both = Both::with_all_staged(|host, _, _| {
        install_in(host, "web/.git/hooks/commit-msg", "#!/bin/sh\nread -r line < \"$1\"\ncase \"$line\" in *'#12'*) ;; *) echo 'It names no issue.' >&2; exit 1 ;; esac\n");
    });
    both.allow("web");
    both.typed_in_server("wip, ask Ada");
    both.write_message("Add the login");
    both.choose("Commit 3 Files in web and server");
    both.says("said web and server were not committed.");
    assert_eq!(both.last(), ["Start", "Start"]);
    both.app.click("ship-repository 1");
    both.says("next Commit 2 Files in server");
    assert!(both.message().contains("wip, ask Ada"), "{}", both.message());
    both.app.click("ship-repository 0");
    both.says("next Commit 1 File in web");
    assert!(both.message().contains("Add the login"), "{}", both.message());
    both.write_message(" #12 ");
    both.choose("Commit 3 Files in web and server");
    both.says("said Committed in web and server.");
    let [web, server] = both.last();
    assert!(web == server && web.contains("#12"), "{web:?} {server:?}");
    both.says("next Commit in server off");
    assert!(both.message().contains("wip, ask Ada"), "{}", both.message());
}

/// Left empty, the message of each is written by the agent, for what changed
/// there. The step goes on while its person is in another workspace, and what
/// came of it is said as they come back, once.
#[test]
fn a_commit_in_both_has_words_for_each_and_goes_on_while_its_person_is_elsewhere() {
    let mut both = Both::with_an_agent();
    both.choose("Commit 3 Files in web and server");
    both.says("busy Committing…");
    // The words of the first are written as they have left.
    both.go_to("2", false);
    both.go_on();
    until(|| both.last() == ["Say two", "Draw twice"]);
    both.go_to("1", true);
    both.says("said Committed in web and server.");
    // Neither has anything to commit, so the choice stays where it was.
    both.says("next Push Branch in web");
    both.go_to("2", false);
    both.go_to("1", true);
    let panel = panel_of(&mut both.app);
    assert!(!panel.iter().any(|line| line.starts_with("said ")), "{panel:#?}");
}

/// While the agent writes for a commit in one, a commit in the other has its
/// own words written: each goes as those are there, also where its person is
/// in another workspace by then.
#[test]
fn a_commit_that_waits_for_its_words_goes_on_beside_one_in_the_other() {
    let mut both = Both::with_an_agent();
    both.press("Commit 1 File in web");
    both.app.click("ship-repository 1");
    both.says("repository 0 web, 1 file, 1 added, 1 removed | open | Committing…");
    both.press("Commit 2 Files in server");
    until(|| both.last() == ["Start", "Draw twice"]);
    both.go_to("2", false);
    both.go_on();
    until(|| both.last() == ["Say two", "Draw twice"]);
    both.go_to("1", true);
    until(|| panel_of(&mut both.app).iter().filter(|line| line.starts_with("repository ") && line.ends_with(", 1 commit to push")).count() == 2);
    let panel = panel_of(&mut both.app);
    assert!(!panel.iter().any(|line| line.starts_with("reason ")), "{panel:#?}");
}

/// The words of the first are still written as a person looks at the other,
/// whose star writes nothing then: the step for both writes there as well.
#[test]
fn a_commit_in_both_writes_for_the_one_that_is_looked_at_in_its_turn() {
    let mut both = Both::with_an_agent();
    both.choose("Commit 3 Files in web and server");
    both.says("busy Committing…");
    both.app.click("ship-repository 1");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.takes_a_press();
    if both.app.scene().contains("\nship write ") {
        both.app.click("ship write");
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(both.last(), ["Start", "Start"]);
    both.go_on();
    until(|| both.last() == ["Say two", "Draw twice"]);
    both.says("said Committed in web and server.");
}

/// An amend that was left open comes first, in whichever of them it is: a
/// commit in both makes none then and rewrites none. The amend is in sight
/// and says why, and what was written stays.
#[test]
fn a_commit_in_both_waits_for_an_amend_that_is_open_in_one() {
    for (amended, name) in [(1, "server"), (0, "web")] {
        let mut both = Both::with_all_staged(|_, _, _| {});
        let first = both.last();
        both.write_message("In both");
        if amended == 1 {
            both.app.click("ship-repository 1");
            both.says("next Commit 2 Files in server");
        }
        both.choose("Amend Last Commit…");
        both.says(&format!("next Amend Last Commit in {name}"));
        // Pressed in front of either.
        both.app.click("ship-repository 0");
        both.says(if amended == 1 { "next Commit 1 File in web" } else { "next Amend Last Commit in web" });
        both.choose("Commit 3 Files in web and server");
        both.says(&format!("reason {name}: Finish or cancel the amend first."));
        both.says(&format!("next Amend Last Commit in {name}"));
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(both.last(), first, "{name}");
        both.app.ask(ESCAPE);
        both.says(if amended == 1 { "next Commit 2 Files in server" } else { "next Commit 1 File in web" });
        both.app.click("ship-repository 0");
        both.says("next Commit 1 File in web");
        assert!(both.message().contains("In both"), "{name}: {}", both.message());
        both.choose("Commit 3 Files in web and server");
        both.says("said Committed in web and server.");
        assert_eq!(both.last(), ["In both", "In both"], "{name}");
        for folder in [&both.web, &both.server] {
            assert_eq!(git_in(folder, &both.host.0, &["log", "--format=%s"]), "In both\nStart", "{name}");
        }
    }
}

/// Files are ticked also in the one that commits just then, for the commit
/// after it: the step goes on in the other all the same.
#[test]
fn a_file_ticked_where_a_commit_in_both_is_at_it_stops_nothing() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        std::fs::write(web.join("later.txt"), "of the next one\n").unwrap();
        install_in(host, "web/.git/hooks/pre-commit", HOLDS);
    });
    both.allow("web");
    both.app.click("ship-box 1.0");
    both.says("next Commit 1 File in server");
    let now = both.file("README.md");
    both.app.click(&format!("ship-box {now}"));
    both.says("next Commit 1 File in web");
    both.write_message("In both");
    both.choose("Commit 2 Files in web and server");
    both.says("busy Committing…");
    both.holds();
    let later = both.file("later.txt");
    // It waits for the commit, and is taken once that has gone.
    both.app.click(&format!("ship-box {later}"));
    both.go_on();
    until(|| both.last() == ["In both", "In both"]);
    both.says("said Committed in web and server.");
    both.app.click("ship-repository 0");
    both.says("next Commit 1 File in web");
    assert_eq!(git_in(&both.web, &both.host.0, &["show", "--format=", "--name-only", "HEAD"]), "README.md");
    assert_eq!(git_in(&both.web, &both.host.0, &["diff", "--cached", "--name-only"]), "later.txt");
}

/// One that is taken out of the project meanwhile has no commit. That is said
/// too, with one repository left.
#[test]
fn a_commit_in_both_says_so_where_the_other_was_taken_out() {
    let mut both = Both::with_all_staged(|host, _, _| install_in(host, "web/.git/hooks/pre-commit", HOLDS));
    both.allow("web");
    both.write_message("In both");
    both.choose("Commit 3 Files in web and server");
    both.holds();
    both.host.ok(&["projects", "repositories", both.web.to_str().unwrap(), "remove", both.server.to_str().unwrap()]);
    until(|| !both.app.scene().contains("\nship-repository "));
    both.go_on();
    both.says("notice Committed in web. server was not committed: it is not in the project any more.");
    assert_eq!(both.last(), ["In both", "Start"]);
}

/// One that has nothing staged any more as its turn comes is passed by. That
/// is said, and the words written for both are in its field.
#[test]
fn a_commit_in_both_says_which_it_passed_by_and_why() {
    let mut both = Both::with_all_staged(|host, _, _| {
        install_in(host, "web/.git/hooks/pre-commit", "#!/bin/sh\nunset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE\ngit -C ../server reset -q\n");
    });
    both.allow("web");
    both.write_message("In both");
    both.choose("Commit 3 Files in web and server");
    both.says("said Committed in web. server was not committed: nothing is staged there any more.");
    // It is what is left to do, so it is chosen.
    both.says("next Commit in server off");
    assert_eq!(both.last(), ["In both", "Start"]);
    assert!(both.message().contains("In both"), "{}", both.message());
}

/// Where Git began to wait in one of them meanwhile, as in a merge that an
/// agent began, a commit in several stops there and says so as that one's row
/// does. The message is there for the next of those that are left.
#[test]
fn a_commit_in_several_stops_where_a_merge_began_meanwhile() {
    let mut both = Both::with_all_staged(|host, web, _| {
        let docs = repository(host, "docs");
        git_in(&docs, &host.0, &["switch", "-q", "-c", "topic"]);
        std::fs::write(docs.join("README.md"), "two\n").unwrap();
        git_in(&docs, &host.0, &["add", "README.md"]);
        host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", docs.to_str().unwrap()]);
        install_in(host, "web/.git/hooks/pre-commit", "#!/bin/sh\nunset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE\ngit -C ../server rev-parse HEAD > ../server/.git/MERGE_HEAD\n");
    });
    both.allow("web");
    both.write_message("In all");
    both.choose("Commit 4 Files in 3 Repositories");
    both.says("said Committed in web. server and docs were not committed: Merging in server.");
    both.is_chosen("server");
    both.says("continue Continue Merge in server");
    assert_eq!(both.last(), ["In all", "Start"]);
    both.app.click("ship-repository 2");
    both.is_chosen("docs");
    both.says("next Commit 1 File in docs");
    assert!(both.message().contains("In all"), "{}", both.message());
}

/// A push in both that asks before it goes in the second says over its
/// question what was pushed, and no more once that is answered.
#[test]
fn a_push_in_both_says_what_went_before_it_asks_in_the_other() {
    let mut both = Both::with(|host, web, server| {
        for folder in [web, server] {
            std::fs::write(folder.join("README.md"), "two\n").unwrap();
            git_in(folder, &host.0, &["commit", "-qam", "Say two"]);
        }
        install_in(host, "server/.git/hooks/pre-push", "#!/bin/sh\nexit 0\n");
    });
    both.app.click("ship-repository 1");
    see(&mut both.app, "\nship allow ");
    both.allow("server");
    both.says("repository 1 server, chosen, 1 commit to push");
    both.choose("Push web and server");
    both.says("said Pushed web. server was not pushed.");
    both.says("hooks Pushing server to origin/topic runs its hooks.");
    let pushed = |both: &Both, name: &str| git_in(&both.host.0, &both.host.0, &["-C", &format!("{name}.git"), "branch", "--list", "topic"]);
    assert_eq!([pushed(&both, "web"), pushed(&both, "server")], ["topic", ""]);
    both.app.click("ship push");
    until(|| pushed(&both, "server") == "topic");
    until(|| !panel_of(&mut both.app).iter().any(|line| line.starts_with("said ") || line.starts_with("hooks ")));
}

/// While one commits a person goes on in the other: its files are ticked,
/// and as the commit has gone they stay where they are, also back in the
/// first one.
#[test]
fn files_are_ticked_in_the_other_while_one_commits() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        install_in(host, "web/.git/hooks/pre-commit", HOLDS);
    });
    see(&mut both.app, "\nship allow ");
    both.app.click("ship-box 0");
    both.write_message("Say two");
    // A commit asks as well, for the one that it goes to.
    both.press("Commit 1 File in web");
    see(&mut both.app, "\nship question ");
    let scene = both.app.scene();
    assert!(scene.contains(" Run this repository’s hooks for this commit in web?\n") && scene.contains("they run at each commit in web until"), "{scene}");
    both.app.click("ship confirm");
    both.says("busy Committing…");
    both.app.click("ship-box 1.1");
    both.says("next Commit 1 File in server");
    both.says("repository 0 web, 1 file, 1 added, 1 removed | open | Committing…");
    both.go_on();
    both.says("said Committed in web.");
    both.says("repository 0 web, No changes, 1 commit to push");
    both.says("next Commit 1 File in server");
    both.app.click("ship-repository 0");
    both.says("next Push Branch in web");
    std::thread::sleep(std::time::Duration::from_millis(600));
    both.says("next Push Branch in web");
    assert_eq!(both.last(), ["Say two", "Start"]);
}

/// What is done in one chooses it, by a row's menu and by the yes to a
/// question as by its tick: the button is for that one then.
#[test]
fn what_is_done_in_the_other_from_a_menu_chooses_it() {
    let mut both = Both::with(changed);
    both.app.click("ship-box 0");
    both.says("next Commit 1 File in web");
    let row = both.file("notes.txt");
    assert!(row.starts_with("1."), "{row}");
    for (item, next) in [("Stage", "Commit 1 File in server"), ("Unstage", "Commit in server off"), ("Discard Changes…", "Commit in server off"), ("Undo", "Commit in server off")] {
        if item == "Undo" {
            // Over the list no press counts just as the name is another.
            both.takes_a_press();
            both.app.click("ship undo");
        } else {
            both.app.menu_of(&format!("ship-file {row}"));
            both.app.choose(item);
        }
        if item.ends_with('…') {
            see(&mut both.app, "\nship question ");
            both.app.click("ship confirm");
            until(|| !both.server.join("notes.txt").exists());
        }
        both.says(&format!("next {next}"));
        both.app.click("ship-repository 0");
        both.says("next Commit 1 File in web");
    }
    until(|| both.server.join("notes.txt").exists());
}

/// Return goes on with the merge of the one that was settled just before,
/// also where that was done from its row's menu, and asked about first.
#[test]
fn return_goes_on_with_the_merge_that_was_settled_last() {
    let merging = |folder: &Path| folder.join(".git/MERGE_HEAD").exists();
    for item in ["Take main", "Mark Resolved"] {
        let mut both = Both::with(|host, web, server| [web, server].into_iter().for_each(|folder| in_conflict(host, folder)));
        both.app.menu_of("ship-file 0");
        both.app.choose("Take topic");
        both.goes_on("web");
        both.app.menu_of("ship-file 1.0");
        both.app.choose(item);
        if item == "Mark Resolved" {
            see(&mut both.app, "\nship question ");
            both.app.click("ship confirm");
        }
        both.goes_on("server");
        both.takes_a_press();
        both.app.ask(&RETURN.replace(" 100000 ", " 0 "));
        until(|| !merging(&both.server));
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(merging(&both.web), "{item}");
    }
}

#[test]
fn words_typed_for_one_are_there_after_the_other() {
    let mut both = Both::with(changed);
    let typed = |both: &mut Both| panel_of(&mut both.app).into_iter().find(|line| line.starts_with("message ")).unwrap();
    both.write_message("Half a thought");
    until(|| typed(&mut both).contains("Half a thought"));
    both.app.click("ship-repository 1");
    both.says("next Commit in server off");
    assert!(!typed(&mut both).contains("Half a thought"));
    both.write_message("Another one");
    both.app.click("ship-repository 0");
    both.says("next Commit in web off");
    assert!(typed(&mut both).contains("Half a thought"));
    // Return in the message is the button's: with nothing staged it commits
    // nothing in either.
    both.app.click("ship message");
    both.app.ask(RETURN);
    both.app.click("ship-repository 1");
    until(|| typed(&mut both).contains("Another one"));
    assert_eq!(both.last(), ["Start", "Start"]);
}

/// A folder without Git that holds repositories: they are there by
/// themselves, and one that goes is said by its name.
#[test]
fn a_folder_of_repositories_shows_each_and_says_which_one_is_gone() {
    let host = Client::new();
    let [api, web] = ["acme/api", "acme/web"].map(|name| repository(&host, name));
    let acme = host.0.join("acme");
    std::fs::write(web.join("README.md"), "two\n").unwrap();
    let acme = acme.to_str().unwrap();
    host.ok(&["projects", "add", acme]);
    // One that was only found there goes by itself once it is gone. This one
    // a person put in.
    for change in ["remove", "add"] {
        host.ok(&["projects", "repositories", acme, change, api.to_str().unwrap()]);
    }
    shell_in(&host, Path::new(acme));
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    let says = |app: &mut App, line: &str| until(|| panel_of(app).iter().any(|said| said == line));
    // The first with changes is chosen, the others stand under it.
    says(&mut app, "repository 1 web, chosen, 1 file, 1 added, 1 removed | open");
    says(&mut app, "repository 0 api, No changes");
    says(&mut app, "next Commit on New Branch in web off");
    std::fs::rename(&api, host.0.join("api-away")).unwrap();
    host.ok(&["write", "1", "/bin/sleep 0.2\r"]);
    says(&mut app, "repository 0 api, Its folder is not there");
    // It has no step but the way to where it is taken out.
    app.click("ship-settings 0");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-part repositories ") && line.contains(" chosen") && line.ends_with(" | Repositories 2")));
}

/// A scheduled task there works on a new branch in each, as in any project
/// in Git: its page does not say that it has the only copy.
#[test]
fn a_task_in_a_folder_of_repositories_starts_a_new_workspace_each_run() {
    let host = Client::new();
    for name in ["acme/api", "acme/web"] {
        repository(&host, name);
    }
    let acme = host.0.join("acme");
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    shell_in(&host, &acme);
    host.ok(&["tasks", "add", "Nightly", "--when", "daily 22:00", "--words", "Look at what changed.", "--project", acme.to_str().unwrap()]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\nworkspace local.acme ");
    app.ask("command 400");
    app.click("tasks row Nightly");
    until(|| app.scene().lines().any(|line| line.starts_with("tasks fact Where and Who ") && line.contains(" acme · a new workspace each run · ")));
    assert!(!app.scene().contains("not in Git"), "{}", app.scene());
}

/// With one repository the window is as it always was: the same words and,
/// to the pixel, the same picture, whether the project ever had another.
#[test]
fn a_project_of_one_repository_looks_as_it_did() {
    let host = Client::new();
    let [web, server] = ["web", "server"].map(|name| repository(&host, name));
    git_in(&web, &host.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(web.join("README.md"), "two\n").unwrap();
    let (root, other) = (web.to_str().unwrap(), server.to_str().unwrap());
    host.ok(&["projects", "add", root]);
    shell_in(&host, &web);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\nship-file 0 ");
    let panel = panel_of(&mut app);
    assert!(panel.contains(&"next Commit off".to_owned()) && panel.contains(&"group CHANGES 1 | Stage All".to_owned()), "{panel:?}");
    assert!(!panel.iter().any(|line| line.contains(" in web") || line.starts_with("repository ")), "{panel:?}");
    let menu = app.menu_from("ship more");
    assert!(!menu.iter().any(|row| row.contains("web")), "{menu:?}");
    app.ask("key down 35 0 1b 1b 1b");
    let picture = |app: &mut App, name: &str| {
        app.ask("mouse move 0 640 700");
        app.still();
        let path = host.0.join(name);
        app.ask(&format!("frame {}", path.display()));
        std::fs::read(path).unwrap()
    };
    let before = picture(&mut app, "before.png");
    host.ok(&["projects", "repositories", root, "add", other]);
    see(&mut app, "\nship-repository 1 ");
    assert_ne!(picture(&mut app, "two.png"), before);
    host.ok(&["projects", "repositories", root, "remove", other]);
    until(|| !app.scene().contains("\nship-repository "));
    see(&mut app, "\nship-file 0 ");
    assert_eq!(panel_of(&mut app), panel);
    assert!(picture(&mut app, "after.png") == before, "with one repository again the window looks otherwise than before");
}

/// A turn of a chat that changed files in two repositories: the button under
/// the answer has the sum and says where, the page of the turn goes on from
/// the one to the other, and going back takes the files of both back, which
/// the question says by their names.
#[test]
fn a_turn_is_seen_in_each_repository_it_changed_and_goes_back_in_both() {
    let host = Client::new();
    install_in(&host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    // A program in a Terminal finds what Moonship keeps where it is by
    // itself.
    std::fs::create_dir_all(host.0.join(".local/state")).unwrap();
    std::os::unix::fs::symlink(host.0.join("state"), host.0.join(".local/state/moonship")).unwrap();
    let [web, server] = ["web", "server"].map(|name| {
        let folder = repository(&host, name);
        std::fs::write(folder.join("notes.txt"), "as committed\n").unwrap();
        git_in(&folder, &host.0, &["add", "-A"]);
        git_in(&folder, &host.0, &["commit", "-q", "-m", "Notes"]);
        folder.canonicalize().unwrap()
    });
    let trusted = [&web, &server].map(|folder| format!(r#""{}":{{"hasTrustDialogAccepted":true}}"#, folder.display())).join(",");
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{{trusted}}}}}"#)).unwrap();
    host.ok(&["projects", "add", web.to_str().unwrap()]);
    host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
    let chat = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--agent", "claude"]).current_dir(&web).output().unwrap();
    assert!(chat.status.success(), "{chat:?}");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    app.ask("commit writes notes.txt one, ../server/notes.txt one, ../server/new.txt made");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, " 3 files in web and server +3 −2\n");
    let scene = app.scene();
    let turn = scene.lines().find(|line| line.starts_with("talk-changes ")).unwrap().split(' ').nth(1).unwrap().to_owned();
    let page = |app: &mut App, title: &str, words: &str| {
        until(|| app.scene().lines().any(|line| line.starts_with("changes ") && line.ends_with(&format!(" {title}"))));
        until(|| app.ask("copy").contains(words));
    };
    app.click(&format!("talk-changes {turn}"));
    page(&mut app, "web · Turn 1", "+one");
    see(&mut app, " Next: server, 2 files\n");
    app.click("change next");
    page(&mut app, "server · Turn 1", "+made");
    see(&mut app, " Next: web, 1 file\n");
    app.click("change source");
    let rows = ["web | 1 file", "server | 2 files | held", "[Changes in server]"].map(str::to_owned);
    until(|| app.picks().windows(rows.len()).any(|some| some == rows));
    app.ask("key down 35 0 1b 1b 1b");
    // Back in the chat: before the message, with the files of both.
    app.click(&format!("tab {}", String::from_utf8(chat.stdout).unwrap().trim()));
    see(&mut app, "\ntalk-composer ");
    let message = app.scene().lines().find(|line| line.starts_with("talk-said ")).unwrap().split(' ').nth(1).unwrap().to_owned();
    let [x, y, width, height] = rect_of(&app.scene(), &format!("talk-said {message} "));
    app.ask(&format!("mouse move 0 {} {}", x + width / 2, y + height / 2));
    app.click(&format!("talk-under {message}/edit"));
    see(&mut app, "\ntakeback helpers-off ");
    let question = app.scene().replace('⏎', " ");
    assert!(question.contains("The files can go back too, in web and server.") && question.contains(" Also take the files back (yours in web included)\n"), "{question}");
    app.click("takeback helpers-off");
    see(&mut app, "\ntakeback helpers-on ");
    app.click("takeback keep");
    until(|| app.scene().replace('⏎', " ").contains("The files were taken back too, in web and server."));
    let notes = |folder: &Path| std::fs::read_to_string(folder.join("notes.txt")).unwrap();
    assert_eq!((notes(&web).as_str(), notes(&server).as_str(), server.join("new.txt").exists()), ("as committed\n", "as committed\n", false));
}

/// Every pull request goes by the name of its repository: in Changes, in
/// the list's tip, on its tab, on the page of them all; and the page of one
/// leads to the one that goes with it.
#[test]
fn each_repository_has_its_pull_request_with_a_tab_and_a_page_of_its_own() {
    let mut both = Both::with(|host, web, server| {
        at_github(host, web, server);
        terminal_in(host, "Atlas", "Notes");
    });
    // That nothing changed is said once, for both.
    both.says("empty No changes since the last commit.");
    both.says("repository 0 web, chosen, #12 Checks passed");
    both.says("repository 1 server, #8 Checks failing");
    assert!(!both.app.scene().contains("Nothing to commit"), "{}", both.app.scene());
    let (x, y) = both.app.center_of("workspace local.web");
    both.app.ask(&format!("mouse move 0 {x} {y}"));
    until(|| both.app.ask("tip").contains("web #12 Checks passed · server #8 Checks failing"));
    // The panel's line is of the one chosen.
    both.app.click("ship pull");
    see(&mut both.app, "\npr beside ");
    until(|| pull_tabs(&mut both.app) == ["front web #12 Sign in once"]);
    assert!(both.app.scene().contains(" Goes with acme/server#8.\n"), "{}", both.app.scene());
    both.app.click("pr beside-button");
    until(|| pull_tabs(&mut both.app) == ["back web #12 Sign in once", "front server #8 Keep the login"]);
    see(&mut both.app, " Goes with acme/web#12.\n");
    // The page of them all has each under its repository, and leads to the
    // tab that is there.
    both.app.ask("command 121");
    see(&mut both.app, "\npulls row #12 ");
    see(&mut both.app, "\npulls row #8 ");
    both.app.click("pulls row #12");
    see(&mut both.app, "\npulls action Open ");
    both.app.click("pulls action Open");
    until(|| pull_tabs(&mut both.app) == ["front web #12 Sign in once", "back server #8 Keep the login"]);
    // Both go along to a window of the project's own, and back.
    let holds = own_window::project(&both.host, "web");
    along::round_trip(&mut both.app, &holds);
    let own = own_window::open(&mut both.app, &holds);
    until(|| pull_tabs(&mut both.app).is_empty());
    own_window::within(&mut both.app, own, |app| {
        app.ask("focus in");
        until(|| pull_tabs(app) == ["front web #12 Sign in once", "back server #8 Keep the login"]);
        app.click("pr beside-button");
        until(|| pull_tabs(app) == ["back web #12 Sign in once", "front server #8 Keep the login"]);
    });
    along::give_back(&mut both.app, own, |app| app.back_to("local.web"));
    until(|| pull_tabs(&mut both.app) == ["back web #12 Sign in once", "front server #8 Keep the login"]);
    // Both come back with the window, each to its own page. Where the other
    // window was there for a second it was kept, and so is its end.
    let Both { app, host, .. } = both;
    until(|| super::closing::kept(&host, "windows").is_empty());
    drop(app);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| pull_tabs(&mut app).iter().any(|tab| tab == "back server #8"));
    let tab = app.scene().lines().find(|line| line.starts_with("pull-tab ") && line.ends_with(" server #8")).and_then(|line| line.split(' ').nth(1).map(str::to_owned)).unwrap();
    app.click(&format!("pull-tab {tab}"));
    until(|| pull_tabs(&mut app).iter().any(|tab| tab == "front server #8 Keep the login"));
}

/// Work started on the pull request of one repository goes on from its
/// branch there, and begins in the others as any new work does.
#[test]
fn work_on_the_pull_request_of_one_repository_begins_at_its_branch_there_alone() {
    let mut both = Both::with(|host, web, server| {
        at_github(host, web, server);
        with_its_github(host, web, "web");
        with_its_github(host, server, "server");
    });
    let app = &mut both.app;
    app.ask("command 121");
    see(app, "\npulls row #8 ");
    pull_page::offered_a_workspace(app, 8);
    app.click("pulls start-go");
    until(|| app.row("local.Review:_Keep_the_login").is_some_and(|row| row.front));
    let tip = |folder: &Path, branch: &str| git_in(folder, &both.host.0, &["rev-parse", branch]);
    assert_eq!(made_from(&both.host, &both.server), tip(&both.server, "topic"));
    assert_eq!(made_from(&both.host, &both.web), tip(&both.web, "main"));
}

/// The page of new work with its details open, one line for each tick,
/// starting point and sentence of the card, without its places.
fn details(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let line = |line: &str| {
        let (what, rest) = ["new-tick ", "new-from-of ", "new-tick-why ", "new-setup ", "new-beside "].into_iter().find_map(|what| Some((what.trim_end(), line.strip_prefix(what)?)))?;
        let (which, rest) = rest.split_once(' ')?;
        let says = rest.splitn(5, ' ').nth(4)?;
        Some(if which == "page" { format!("{what} {says}") } else { format!("{what} {which} {says}") })
    };
    scene.lines().filter_map(line).collect()
}

/// New work in a project with several repositories: each half says which it
/// is about, the details have a tick and a starting point for each, and the
/// branch is made in those that are ticked, in each from where it starts.
#[test]
fn a_new_branch_is_made_in_every_repository_that_is_ticked() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        install_in(host, ".local/bin/claude", starting::AGENT);
        git_in(server, &host.0, &["commit", "-qam", "Draw twice"]);
    });
    let app = &mut both.app;
    starting::new_card(app);
    until(|| starting::half(app, "folder") == "Project Folder | On topic in web and server, with your 2 uncommitted files");
    until(|| starting::half(app, "branch") == "New Branch | From main, in web and server");
    starting::options(app);
    until(|| details(app).len() >= 5);
    assert_eq!(details(app), ["new-tick 0 on fixed web", "new-from-of 0 from main", "new-tick 1 on server", "new-from-of 1 from main", "new-setup Nothing runs first ·"]);
    // The project's own stays; the other goes and comes back.
    app.click("new-tick 0");
    app.click("new-tick 1");
    until(|| starting::place(app) == "New Branch | Named after your task, from main, in web alone");
    app.click("new-tick 1");
    until(|| starting::place(app) == "New Branch | Named after your task, from main, in web and server");
    // Each has a list of its own to start from.
    app.click("new-from-of 1");
    see(app, "picker card ");
    app.ask("commit topic");
    app.pick("topic");
    until(|| starting::place(app) == "New Branch | Named after your task, from main in web, topic in server");
    app.ask(starting::ESCAPE);
    app.ask("commit Keep the login");
    app.ask(starting::RETURN);
    until(|| app.row("local.Keep_the_login").is_some_and(|row| row.front));
    let tip = |folder: &Path, branch: &str| git_in(folder, &both.host.0, &["rev-parse", branch]);
    until(|| [&both.web, &both.server].iter().all(|folder| git_in(folder, &both.host.0, &["branch", "--list", "ms/keep-the-login"]).contains("ms/keep-the-login")));
    assert_eq!(tip(&both.web, "ms/keep-the-login"), tip(&both.web, "main"));
    assert_eq!(tip(&both.server, "ms/keep-the-login"), tip(&both.server, "topic"));
    // The next goes on from the branch each has there.
    app.menu_of("workspace local.Keep_the_login");
    app.choose("New Workspace from Here…");
    see(app, "new-workspace page ");
    until(|| starting::place(app) == "New Branch | Named after your task, from ms/keep-the-login, in web and server");
}

/// Each says its name and the branch it starts from as wholly in a narrow
/// window as in a wide one, there under the label of them all, and the page
/// scrolls down to the foot of the card and no further.
#[test]
fn a_narrow_window_has_room_for_each_repository_and_where_it_starts() {
    let mut both = Both::with(|host, _, _| install_in(host, ".local/bin/claude", starting::AGENT));
    let app = &mut both.app;
    starting::new_card(app);
    starting::options(app);
    until(|| details(app).len() >= 5);
    let places = |app: &mut App| ["new-options page ", "new-tick 1 ", "new-from-of 1 "].map(|what| rect_of(&app.scene(), what));
    let [card, tick, from] = places(app);
    assert!(tick[0] > card[0] + 200, "beside the label: {card:?} {tick:?}");
    app.ask("resize 640 700");
    app.ask("wheel 900 300 -80");
    app.still();
    let [narrow, under, starts] = places(app);
    assert!(narrow[2] < card[2] && under[0] < narrow[0] + 40, "under the label: {narrow:?} {under:?}");
    assert_eq!(starts[2], from[2], "as wide as it was");
    let floor = rect_of(&app.scene(), "card window ");
    let below = floor[1] + floor[3] - narrow[1] - narrow[3];
    assert!((24..=40).contains(&below), "{below} under the card's foot");
}

/// Work goes into the project's own repository alone once the other's tick
/// was taken off, and the next page has the ticks as they were left.
#[test]
fn a_tick_that_was_taken_off_stays_off_for_the_projects_next_work() {
    let mut both = Both::with(|host, _, _| install_in(host, ".local/bin/claude", starting::AGENT));
    let app = &mut both.app;
    starting::new_card(app);
    starting::options(app);
    until(|| details(app).len() >= 5);
    app.click("new-tick 1");
    app.ask(starting::ESCAPE);
    app.ask("commit Sign in once");
    app.ask(starting::RETURN);
    until(|| app.row("local.Sign_in_once").is_some_and(|row| row.front));
    assert!(git_in(&both.web, &both.host.0, &["branch", "--list", "ms/sign-in-once"]).contains("ms/sign-in-once"));
    assert_eq!(git_in(&both.server, &both.host.0, &["branch", "--list", "ms/sign-in-once"]), "");
    app.click("workspace local.web");
    starting::new_card(app);
    app.click("new-place branch");
    until(|| starting::place(app) == "New Branch | Named after your task, from main, in web alone");
}

/// Where the worktrees of a piece of work stand, by the name its branch has.
pub(super) fn work_of(host: &Client, label: &str) -> PathBuf {
    let place = host.0.join("Moonship Workspaces");
    let projects = std::fs::read_dir(&place).unwrap_or_else(|why| panic!("{}: {why}", place.display()));
    let mut works = projects.flatten().map(|project| project.path().join(label)).filter(|work| work.is_dir());
    works.next().unwrap_or_else(|| panic!("no {label} in {}", place.display()))
}

/// Before a piece of work goes, its card says what each repository loses and
/// what is kept of it, and counts a file open and not saved in any of them.
#[test]
fn the_card_of_a_deletion_says_what_each_repository_loses_and_keeps() {
    let mut both = Both::with(|host, web, server| {
        std::fs::write(server.join(".git/info/exclude"), ".env\n").unwrap();
        let list = host.ok(&["projects", "list"]);
        host.ok(&["projects", "create", first_workspace(&list), "Fix login"]);
        let work = work_of(host, "fix-login");
        std::fs::write(work.join("web/README.md"), "half\n").unwrap();
        git_in(&work.join("web"), &host.0, &["commit", "-qam", "Half done"]);
        std::fs::write(work.join("server/README.md"), "of server\n").unwrap();
        std::fs::write(work.join("server/.env"), "KEY=1\n").unwrap();
        assert!(web.join("README.md").is_file());
    });
    let work = work_of(&both.host, "fix-login");
    both.app.click("workspace local.Fix_login");
    // The one with files that are not committed is the one chosen.
    both.says("file 0 M README.md +1 −1");
    both.app.menu_of("ship-file 0");
    both.app.choose("Open File");
    until(|| labels(&mut both.app) == ["README.md"]);
    both.app.ask("commit Draft ");
    until(|| both.app.scene().lines().any(|line| line.starts_with("files-lines ") && line.ends_with(" true")));
    let app = &mut both.app;
    app.menu_of("workspace local.Fix_login");
    app.choose("Delete…");
    see(app, "\ndelete card ");
    until(|| !app.scene().lines().any(|line| line.starts_with("delete confirm ") && line.ends_with(" off")));
    let scene = app.scene();
    let says: Vec<&str> = scene.lines().filter_map(|line| line.strip_prefix("delete-says ")).collect();
    assert_eq!(says, [
        "Lost Lost for good, as Git ignores them: server/.env.",
        "Lost 1 open file with changes you did not save.",
        "Plain Their folders go. server’s branch ms/fix-login goes too; web’s stays: 1 commit is nowhere else.",
        "Plain 1 uncommitted file of server is kept in Git’s stash.",
        "Plain Its tab closes.",
    ]);
    app.click("delete confirm");
    until(|| app.row("local.Fix_login").is_none() && !work.exists());
    until(|| labels(app).is_empty());
    let branches = |folder: &Path| git_in(folder, &both.host.0, &["branch", "--list", "ms/*"]);
    assert!(branches(&both.web).contains("ms/fix-login") && !branches(&both.server).contains("ms/fix-login"));
    assert!(git_in(&both.server, &both.host.0, &["stash", "list"]).contains("Fix login"));
}

/// Whether the open menu has the submenu "Add Repository".
fn adds_a_repository(app: &mut App) -> bool {
    app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" sub Add Repository"))
}

/// A project gets a repository from its own menu: one of the projects of
/// that computer by a press on its name, or one whose folder is chosen. What
/// is no repository is said where the folder was chosen, and Undo takes one
/// out again.
#[test]
fn a_repository_goes_into_a_project_from_its_menu_and_out_again_with_undo() {
    let host = Client::new();
    let [web, server, _] = ["web", "server", "docs"].map(|name| repository(&host, name));
    for folder in [&web, &server] {
        shell_in(&host, folder);
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
    }
    std::fs::create_dir_all(host.0.join("notes")).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    let has = |names: &[&str]| {
        let told = host.ok(&["projects", "repositories", web.to_str().unwrap()]);
        let told: Vec<&str> = told.split(r#""name":""#).skip(1).map(|rest| rest.split('"').next().unwrap()).collect();
        told == names
    };
    see(&mut app, "\nworkspace local.web ");
    until(|| app.menu_of("workspace local.web").iter().any(|item| item == "server"));
    app.choose("server");
    until(|| has(&["web", "server"]));
    until(|| closing::toasts(&mut app) == ["server was added. | Undo"]);
    // It is offered no more, and the project it is of itself stays.
    until(|| !app.menu_of("workspace local.web").iter().any(|item| item == "server"));
    app.ask(starting::ESCAPE);
    assert!(app.row("local.server").is_some());
    closing::press_offer(&mut app);
    until(|| has(&["web"]));
    // Any other by its folder, which stays to be chosen where it was wrong.
    until(|| app.menu_of("workspace local.web").iter().any(|item| item == "Choose Folder…"));
    app.choose("Choose Folder…");
    see(&mut app, "\nfolders local ");
    let folders = |app: &mut App, says: &str| app.scene().lines().any(|line| line.starts_with("folders local ") && line.ends_with(says));
    app.pick("notes");
    until(|| folders(&mut app, "/notes"));
    app.click("button pick-done");
    until(|| folders(&mut app, " There is no Git repository in this folder."));
    // ← goes up from it.
    send_key(&mut app, 0x7b, 0);
    app.pick("docs");
    until(|| has(&["web", "docs"]) && !app.scene().contains("\nfolders "));
    // The system's own panel is gone as it answers: there it is said below.
    until(|| app.menu_of("workspace local.web").iter().any(|item| item == "Choose Folder…"));
    app.choose("Choose Folder…");
    app.ask(&format!("agents-folder {}", host.0.join("notes").display()));
    until(|| app.scene().lines().any(|line| line.starts_with("opening failed ") && line.ends_with(" There is no Git repository in this folder.")));
    assert!(has(&["web", "docs"]) && !app.scene().contains("\nfolders "));
}

/// An agent in a Terminal of `folder`, which says itself that it is there.
fn agent_there(host: &Client, folder: &Path, name: &str) {
    let says = format!("printf '\\033]7501;state=done:app={name}\\007'; read x");
    let out = host.command(&["open", "--tab", "--", "sh", "-c", &says]).current_dir(folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// A piece of work gets one more repository of its project from its own
/// menu, on the branch it has; the menu offers those it lacks, and nothing
/// where it has them all.
#[test]
fn a_piece_of_work_gets_another_repository_of_its_project() {
    let mut both = Both::with(|host, _, _| {
        let list = host.ok(&["projects", "list"]);
        let web = first_workspace(&list);
        host.ok(&["projects", "create", web, "Fix login", "--repositories", web]);
    });
    let work = work_of(&both.host, "fix-login");
    // One takes the folder as it starts; the other takes none, and tells
    // nothing of how it is either.
    agent_there(&both.host, &work.join("web"), "claude");
    install_in(&both.host, "bin/kimi", "#!/bin/sh\nread x\n");
    let kimi = both.host.0.join("bin/kimi");
    let opened = both.host.command(&["open", "--tab", "--", kimi.to_str().unwrap()]).current_dir(work.join("web")).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let app = &mut both.app;
    until(|| app.scene().lines().any(|line| line.starts_with("workspace local.Fix_login ") && line.contains(" done ")));
    both.host.ok(&["focus", String::from_utf8(opened.stdout).unwrap().trim()]);
    until(|| app.scene().lines().any(|line| line.starts_with("tab ") && line.to_lowercase().ends_with(" front kimi")));
    until(|| app.menu_of("workspace local.Fix_login").iter().any(|item| item == "server"));
    assert!(adds_a_repository(app), "{}", app.scene());
    app.choose("server");
    // Nobody tells the agent that runs there: what does is said with it.
    until(|| closing::toasts(app) == ["server was added. Tell Kimi where it is: ../server. Start Claude Code again to give it the folder."]);
    assert_eq!(git_in(&work.join("server"), &both.host.0, &["branch", "--show-current"]), "ms/fix-login");
    until(|| app.menu_of("workspace local.Fix_login").iter().all(|item| item != "server"));
    assert!(!adds_a_repository(app), "{}", app.scene());
    app.ask(starting::ESCAPE);
    // Changes shows it with the other at once.
    app.click("workspace local.Fix_login");
    until(|| panel_of(app).iter().any(|line| line.starts_with("repository 1 server")));
}

/// The page of a project in Settings has its repositories: "Add Repository…"
/// of the menu bar opens what it could have there, × takes one out at the
/// second press, with Undo, and the setup and the start of new work are each
/// repository's own.
#[test]
fn the_page_of_a_project_has_its_repositories_and_what_is_each_ones_own() {
    let mut both = Both::with(|host, _, server| {
        let docs = repository(host, "docs");
        host.ok(&["projects", "add", docs.to_str().unwrap()]);
        git_in(server, &host.0, &["branch", "develop"]);
    });
    let has = |host: &Client, web: &Path, names: &[&str]| {
        let told = host.ok(&["projects", "repositories", web.to_str().unwrap()]);
        told.split(r#""name":""#).skip(1).map(|rest| rest.split('"').next().unwrap()).eq(names.iter().copied())
    };
    let (app, host, web, server) = (&mut both.app, &both.host, &both.web, &both.server);
    let says = |app: &mut App, words: &str| until(|| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.ends_with(&format!(" | {words}"))));
    app.ask("resize 1736 1100");
    until(|| app.row("local.docs").is_some());
    // The menu bar's command is for the project in front, and has its menu
    // open under the button once the page has read what is there.
    app.ask("command 349");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-part repositories ") && line.contains(" chosen") && line.ends_with(" | Repositories 2")));
    until(|| app.scene().lines().any(|line| line.starts_with("menu-row ") && line.ends_with(" docs")));
    app.choose("docs");
    until(|| has(host, web, &["web", "server", "docs"]));
    see(app, "\nbutton projects-take-out-docs ");
    assert!(!app.scene().contains("\nbutton projects-take-out-web "), "{}", app.scene());
    // × asks first; the disk keeps what it took out, and Undo has it back.
    app.click("button projects-take-out-docs");
    says(app, "Take it out of this project? Press × again. Nothing on the disk changes.");
    assert!(has(host, web, &["web", "server", "docs"]));
    app.click("button projects-take-out-docs");
    until(|| has(host, web, &["web", "server"]));
    until(|| !app.scene().contains("\nbutton projects-take-out-docs "));
    until(|| closing::toasts(app).iter().any(|words| words == "docs was taken out. Nothing was deleted. | Undo"));
    closing::press_offer(app);
    until(|| has(host, web, &["web", "server", "docs"]));
    see(app, "\nbutton projects-take-out-docs ");
    // What is typed under server's name is server's setup.
    app.click("projects-part setup");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-field setup-1 ")));
    app.click("projects-field setup-1");
    type_keys(app, "make deps");
    app.click("projects-part new-work");
    until(|| host.ok(&["projects", "setup", server.to_str().unwrap()]).contains("make deps"));
    assert!(!host.ok(&["projects", "setup", web.to_str().unwrap()]).contains("make deps"));
    // And so is the branch its new work starts from.
    until(|| app.scene().lines().any(|line| line.starts_with("projects-select start-1 ") && line.contains("(its default)")));
    app.click("projects-select start-1");
    app.choose("develop");
    until(|| host.ok(&["projects", "settings", server.to_str().unwrap()]).contains(r#""start":"develop""#));
    assert!(!host.ok(&["projects", "settings", web.to_str().unwrap()]).contains(r#""start":"develop""#));
    says(app, "Set for server");
}

/// What is open of a repository goes from sight as that is taken out of its
/// project, and nothing of it stands under another's name. The question says
/// what of it is not saved or not sent, and Undo has all back as it was.
#[test]
fn what_is_open_of_a_repository_that_is_taken_out_is_back_with_it() {
    let (mut both, typed) = Both::with_words_in_server();
    both.open_its_page();
    let says = |app: &mut App, words: &str| until(|| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.ends_with(&format!(" | {words}"))));
    both.app.click("button projects-take-out-server");
    says(&mut both.app, "Take it out of this project? Press × again. Nothing on the disk changes.");
    says(&mut both.app, "1 open file with changes you did not save. A reply not sent on #8.");
    both.app.click("button projects-take-out-server");
    until(|| closing::toasts(&mut both.app).iter().any(|words| words == "server was taken out. Nothing was deleted. | Undo"));
    both.app.ask(ESCAPE);
    until(|| !both.app.scene().contains("\nprojects page "));
    until(|| labels(&mut both.app).is_empty() && pull_tabs(&mut both.app).is_empty());
    let scene = both.app.scene();
    assert!(!scene.contains("\nfiles-lines ") && !scene.contains("\npr "), "{scene}");
    // Back with Undo, each has its tab, and what was written there.
    closing::press_offer(&mut both.app);
    until(|| labels(&mut both.app) == ["notes.txt"] && pull_tabs(&mut both.app) == ["back server #8 Keep the login"]);
    both.is_chosen("server");
    until(|| both.message().contains("Keep the login"));
    both.app.click("pull-tab pull1");
    see(&mut both.app, " text Because of the rows.\n");
    both.app.click("file-tab server/notes.txt");
    see(&mut both.app, "\nfiles-lines ");
    assert_eq!(super::along::text(&mut both.app), typed);
}

/// The question knows of a file that is open in another window too, and that
/// window has it again with Undo.
#[test]
fn a_repository_is_taken_out_with_what_is_open_of_it_in_another_window() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        terminal_in(host, "Atlas", "Notes");
    });
    let own = own_window::open(&mut both.app, &own_window::project(&both.host, "web"));
    let main = std::mem::replace(&mut both.app.window, own);
    both.app.click("ship-repository 1");
    both.is_chosen("server");
    let typed = both.typed_in_notes();
    both.app.window = main;
    let app = &mut both.app;
    app.ask("focus in");
    app.ask("resize 1736 1100");
    app.ask("settings projects");
    see(app, "\nprojects-row web ");
    app.click("projects-row web");
    see(app, "\nprojects-part repositories ");
    app.click("projects-part repositories");
    app.click("button projects-take-out-server");
    until(|| app.scene().lines().any(|line| line.starts_with("projects-says ") && line.ends_with(" | 1 open file with changes you did not save.")));
    app.click("button projects-take-out-server");
    until(|| closing::toasts(app).iter().any(|words| words == "server was taken out. Nothing was deleted. | Undo"));
    own_window::within(app, own, |app| until(|| labels(app).is_empty() && !app.scene().contains("\nfiles-lines ")));
    closing::press_offer(app);
    own_window::within(app, own, |app| {
        until(|| labels(app) == ["notes.txt"]);
        app.click("file-tab server/notes.txt");
        see(app, "\nfiles-lines ");
        assert_eq!(super::along::text(app), typed);
    });
}

/// What is open of a repository that is out goes along with its project, as a
/// window of its own opens for that and as it closes: a file and a reply have
/// their tabs there once the repository is back, with what was written.
#[test]
fn what_is_open_of_a_repository_that_is_out_goes_along_with_its_project() {
    let (mut both, typed) = Both::with_words_in_server();
    terminal_in(&both.host, "Atlas", "Notes");
    let nothing_of_it = |app: &mut App| labels(app).is_empty() && pull_tabs(app).is_empty();
    let is_back = |both: &mut Both| {
        until(|| labels(&mut both.app) == ["notes.txt"] && pull_tabs(&mut both.app) == ["back server #8 Keep the login"]);
        both.is_chosen("server");
        until(|| both.message().contains("Keep the login"));
        both.app.click("pull-tab pull1");
        see(&mut both.app, " text Because of the rows.\n");
        both.app.click("file-tab server/notes.txt");
        see(&mut both.app, "\nfiles-lines ");
        assert_eq!(super::along::text(&mut both.app), typed);
    };
    both.server_is("remove");
    until(|| nothing_of_it(&mut both.app));
    let own = own_window::open(&mut both.app, &own_window::project(&both.host, "web"));
    both.server_is("add");
    let main = std::mem::replace(&mut both.app.window, own);
    is_back(&mut both);
    assert!(own_window::within(&mut both.app, main, nothing_of_it));
    // The same way back to the main window, which did not see it taken out
    // this time.
    both.server_is("remove");
    until(|| nothing_of_it(&mut both.app));
    assert_eq!(both.app.ask("quit").trim(), "ok");
    both.app.window = main;
    until(|| own_window::numbers(&mut both.app) == [main]);
    both.server_is("add");
    both.host.ok(&["focus", "1"]);
    is_back(&mut both);
}

/// The same of what is written for a pull request that is not open yet.
#[test]
fn a_pull_request_begun_in_a_repository_that_is_out_goes_along_with_its_project() {
    let mut both = Both::with(|host, web, server| {
        at_github(host, web, server);
        nothing_open_for_server(host);
        terminal_in(host, "Atlas", "Notes");
    });
    let card = |both: &mut Both| {
        both.app.click("ship-repository 1");
        both.is_chosen("server");
        both.press("Open Pull Request in server…");
        see(&mut both.app, " focus text Keep the login");
        super::shipping::request(&mut both.app)
    };
    let begun = "title focus text Keep the login open".to_owned();
    card(&mut both);
    both.app.ask("commit  open");
    let says = super::shipping::request(&mut both.app);
    assert!(says.contains(&begun), "{says:?}");
    press(&mut both.app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !both.app.scene().contains("\nrequest "));
    let gone = |app: &mut App| !panel_of(app).iter().any(|line| line.starts_with("repository 1 "));
    both.server_is("remove");
    until(|| gone(&mut both.app));
    let own = own_window::open(&mut both.app, &own_window::project(&both.host, "web"));
    both.server_is("add");
    both.app.window = own;
    both.app.ask("focus in");
    let says = card(&mut both);
    assert!(says.contains(&begun), "{says:?}");
}

/// A window goes over to the next background program of its computer, whose
/// list of projects does not say what was taken out before: what is open of
/// that waits all the same.
#[test]
fn what_is_written_for_a_repository_that_is_out_outlives_the_background_program() {
    let (mut both, typed) = Both::with_words_in_server();
    both.server_is("remove");
    until(|| labels(&mut both.app).is_empty() && pull_tabs(&mut both.app).is_empty());
    super::keeper_ended::kill_keeper(&both.host);
    see(&mut both.app, "\nended card ");
    both.app.click("ended ok");
    until(|| !both.app.scene().contains("\nended card ") && both.app.row("local.web").is_some_and(|row| row.terminal != "0"));
    std::thread::sleep(std::time::Duration::from_millis(600));
    both.server_is("add");
    until(|| labels(&mut both.app) == ["notes.txt"] && pull_tabs(&mut both.app) == ["back server #8 Keep the login"]);
    both.app.click("pull-tab pull1");
    see(&mut both.app, " text Because of the rows.\n");
    both.app.click("file-tab server/notes.txt");
    see(&mut both.app, "\nfiles-lines ");
    assert_eq!(super::along::text(&mut both.app), typed);
}

/// A reply that is not sent holds up what begins Moonship anew, as an update
/// does, also while the repository it is about is out of its project: nobody
/// is to lose it without a word. A quit says so too.
#[test]
fn a_reply_on_a_repository_that_is_out_holds_a_restart_up_and_a_quit_asks() {
    let (mut both, _) = Both::past_its_login(with_one_file).words_in_server();
    let holds_up = |app: &mut App| {
        app.click("button notice");
        see(app, "\nagain card ");
        let held = app.scene().contains("\nagain-says Failed Save edits and finish drafts first.");
        app.click("again later");
        until(|| !app.scene().contains("\nagain card "));
        held
    };
    both.server_is("remove");
    until(|| labels(&mut both.app).is_empty() && pull_tabs(&mut both.app).is_empty());
    assert!(holds_up(&mut both.app), "a restart would lose it");
    both.app.ask("command 23");
    see(&mut both.app, "What you wrote on the page of a pull request and did not send is lost.");
    both.app.click("quit stay");
    until(|| !both.app.scene().contains("\nquit "));
    // Nothing is held up by what is kept on the disk, nor once the reply is
    // gone: the file is typed in still.
    both.server_is("add");
    until(|| !pull_tabs(&mut both.app).is_empty());
    both.app.click("pull-tab pull1");
    see(&mut both.app, " text Because of the rows.\n");
    both.app.click("pr reply-0");
    both.app.ask("select-all");
    press(&mut both.app, 0x33, 0, ["\u{7f}"; 3]);
    until(|| !both.app.scene().contains(" text Because of the rows.\n"));
    both.server_is("remove");
    until(|| labels(&mut both.app).is_empty() && pull_tabs(&mut both.app).is_empty());
    assert!(!holds_up(&mut both.app), "there is nothing to lose");
}

/// A save that comes too late, as its repository was taken out of the project
/// meanwhile, is said not to be done. That is over once the repository is
/// back: the file has its words, and nothing is wrong with it.
#[test]
fn a_file_of_a_repository_that_goes_while_it_is_saved_is_back_as_it_was_typed() {
    it_goes_while_it_is_saved(false);
}

/// The same where the line broke the save off: whether that was made is not
/// known then, and is not passed over as the file goes from sight.
#[test]
fn a_file_of_a_repository_that_goes_while_its_save_is_lost_is_said_to_be_maybe_not_saved() {
    it_goes_while_it_is_saved(true);
}

fn it_goes_while_it_is_saved(lost: bool) {
    let pair = Pair::new();
    let there = &pair.there;
    let [web, server] = ["web", "server"].map(|name| {
        let folder = repository(there, name);
        git_in(&folder, &there.0, &["switch", "-q", "-c", "topic"]);
        folder
    });
    shell_in(there, &web);
    there.ok(&["projects", "add", web.to_str().unwrap()]);
    let server_is = |what: &str| there.ok(&["projects", "repositories", web.to_str().unwrap(), what, server.to_str().unwrap()]);
    server_is("add");
    std::fs::write(server.join("notes.txt"), "new\n").unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\nship-repository 1 ");
    let row = |app: &mut App| panel_of(app).iter().find_map(|line| Some(line.strip_prefix("file ")?.split_once(" A notes.txt")?.0.to_owned()));
    until(|| row(&mut app).is_some());
    let at = row(&mut app).unwrap();
    app.menu_of(&format!("ship-file {at}"));
    app.choose("Open File");
    see(&mut app, "\nfile code ");
    app.click("file code");
    app.ask("commit and more");
    until(|| app.scene().lines().any(|line| line.starts_with("files-lines ") && line.ends_with(" true")));
    let typed = super::along::text(&mut app);
    let lines = || std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count();
    let before = lines();
    let slow = pause_bridge(&pair);
    app.ask("key down 1 100000 73 73 53");
    see(&mut app, "\nfiles-busy");
    server_is("remove");
    // A line that says nothing for some seconds is given up. Where that was
    // before the repository went, the file may have been looked at on a new
    // one, and seen not to be saved.
    let early = lines() > before;
    until(|| !lost || lines() > before);
    drop(slow);
    let mut said = None;
    until(|| {
        said = closing::toasts(&mut app).into_iter().find(|words| words.starts_with("notes.txt "));
        said.is_some()
    });
    let unsure = said.as_deref() == Some("notes.txt may not be saved. Its repository was taken out of the project.");
    if unsure {
        assert!(lines() > before, "the line was not lost");
    } else {
        assert_eq!((said.as_deref(), lost && !early), (Some("notes.txt is not saved. Its repository was taken out of the project."), false));
    }
    until(|| labels(&mut app).is_empty());
    assert_eq!(std::fs::read_to_string(server.join("notes.txt")).unwrap(), "new\n");
    server_is("add");
    until(|| labels(&mut app) == ["notes.txt"]);
    app.click("file-tab server/notes.txt");
    see(&mut app, "\nfiles-lines ");
    assert_eq!(super::along::text(&mut app), typed);
    std::thread::sleep(std::time::Duration::from_millis(400));
    // It can be saved again once it has been looked at.
    see(&mut app, "\nfile save ");
    let scene = app.scene();
    let wrong: Vec<&str> = scene.lines().filter(|line| line.starts_with("files-error ")).collect();
    assert!(wrong.is_empty() || unsure && wrong == ["files-error Unknown"], "{scene}");
    // And it can be saved. Of one that was lost the first press may look at
    // the file, and says so.
    let saved = || std::fs::read_to_string(server.join("notes.txt")).unwrap().contains("and more");
    app.click("file save");
    until(|| saved() || unsure && app.scene().contains("\nfiles-notice Your changes are still here.\n"));
    if !saved() {
        app.click("file save");
    }
    until(saved);
}

/// A repository that was taken out can be a project by itself: a file of it
/// that was open opens there, with what was typed in it.
#[test]
fn a_file_of_a_repository_that_was_taken_out_opens_where_that_is_a_project() {
    let mut both = Both::with(changed);
    both.app.click("ship-repository 1");
    both.is_chosen("server");
    let typed = both.typed_in_notes();
    let [web, server] = [&both.web, &both.server].map(|folder| folder.to_str().unwrap().to_owned());
    both.host.ok(&["projects", "repositories", &web, "remove", &server]);
    until(|| labels(&mut both.app).is_empty() && !both.app.scene().contains("\nfiles-lines "));
    both.host.ok(&["projects", "add", &server]);
    until(|| both.app.row("local.server").is_some());
    both.app.click("workspace local.server");
    see(&mut both.app, "\nnew-workspace page ");
    both.app.click("button panel");
    until(|| panel_of(&mut both.app).iter().any(|line| line.starts_with("file ") && line.contains(" notes.txt")));
    let at = both.file("notes.txt");
    both.app.menu_of(&format!("ship-file {at}"));
    both.app.choose("Open File");
    until(|| labels(&mut both.app) == ["notes.txt"]);
    see(&mut both.app, "\nfiles-lines ");
    assert_eq!(super::along::text(&mut both.app), typed);
    // It can be saved there.
    both.app.click("file save");
    until(|| std::fs::read_to_string(both.server.join("notes.txt")).unwrap().contains("and more"));
}

/// A quit asks nothing of a file whose repository was taken out: that was
/// said before it went. What was typed is kept, and is in the file as it is
/// opened once the repository is back.
#[test]
fn a_quit_keeps_what_was_typed_in_a_repository_that_was_taken_out() {
    let mut both = Both::with(changed);
    both.app.click("ship-repository 1");
    both.is_chosen("server");
    let typed = both.typed_in_notes();
    let [web, server] = [&both.web, &both.server].map(|folder| folder.to_str().unwrap().to_owned());
    both.host.ok(&["projects", "repositories", &web, "remove", &server]);
    until(|| labels(&mut both.app).is_empty() && !both.app.scene().contains("\nfiles-lines "));
    std::io::Write::write_all(both.app.child.stdin.as_mut().unwrap(), b"command 23\n").unwrap();
    until(|| both.app.child.try_wait().unwrap().is_some());
    both.host.ok(&["projects", "repositories", &web, "add", &server]);
    both.app = App::start(&both.host, &["app", "--control"]);
    both.app.ask("resize 1280 800");
    both.app.ask("focus in");
    until(|| panel_of(&mut both.app).iter().any(|line| line.starts_with("file ") && line.contains(" notes.txt")));
    let at = both.file("notes.txt");
    both.app.menu_of(&format!("ship-file {at}"));
    both.app.choose("Open File");
    until(|| labels(&mut both.app).len() == 1);
    until(|| super::along::text(&mut both.app) == typed);
}

/// The rows of the tree from the top, a folder with "/" behind its name.
fn tree(app: &mut App) -> Vec<String> {
    let of = |line: &str| {
        let (rest, end) = line.strip_prefix("explorer-folder ").map(|rest| (rest, "/")).or_else(|| line.strip_prefix("explorer-file ").map(|rest| (rest, "")))?;
        Some(format!("{}{end}", rest.split(' ').next()?))
    };
    app.scene().lines().filter_map(of).collect()
}

/// Files has each repository as a folder at its top, with the one chosen in
/// Changes open; what is opened, made, renamed or found there is that one's.
#[test]
fn the_files_of_each_repository_stand_under_its_name() {
    let mut both = Both::with(changed);
    both.says("next Commit in web off");
    let (app, server) = (&mut both.app, &both.server);
    app.click("button files");
    until(|| tree(app) == ["web/", "web/src/", "web/README.md", "server/"]);
    // One that is folded is not read, and has the dot of a folder with
    // changes.
    see(app, "\nexplorer-root web open\n");
    see(app, "\nexplorer-root server folded changed\n");
    until(|| app.scene().lines().any(|line| line.starts_with("explorer-status web/README.md ") && line.ends_with(" M")));
    app.click("explorer-folder server");
    until(|| tree(app).contains(&"server/notes.txt".to_owned()));
    see(app, "\nexplorer-root server open\n");
    until(|| app.scene().lines().any(|line| line.starts_with("explorer-status server/notes.txt ") && line.ends_with(" ?")));
    let (x, y) = app.center_of("explorer-folder server");
    app.ask(&format!("mouse move 0 {x} {y}"));
    until(|| app.ask("tip").contains(server.to_str().unwrap()));
    // A file there opens as one of that repository, beside the same shell.
    app.click("explorer-file server/README.md");
    until(|| labels(app) == ["README.md"]);
    app.click("explorer-file web/README.md");
    until(|| labels(app) == ["server/README.md", "web/README.md"]);
    // Its own menu makes files in it; its name and its place are not the
    // tree's to change.
    let menu = app.menu_of("explorer-folder server");
    assert!(!menu.iter().any(|item| ["Rename…", "Duplicate", "Copy Relative Path", "Move to Trash"].contains(&item.as_str())), "{menu:?}");
    app.choose("New File…");
    see(app, "\nfiles tree-name ");
    type_keys(app, "todo.txt");
    app.ask(starting::RETURN);
    until(|| server.join("todo.txt").is_file());
    until(|| labels(app).contains(&"todo.txt".to_owned()));
    until(|| tree(app).contains(&"server/todo.txt".to_owned()));
    app.menu_of("explorer-file server/todo.txt");
    app.choose("Rename…");
    see(app, "\nfiles tree-name ");
    app.ask("command 21");
    type_keys(app, "done.txt");
    app.ask(starting::RETURN);
    until(|| server.join("done.txt").is_file() && !server.join("todo.txt").exists());
    // The tab went with the file.
    until(|| labels(app).contains(&"done.txt".to_owned()));
    until(|| tree(app).contains(&"server/done.txt".to_owned()));
    // Find file looks in all of them, and in one from its menu.
    let found = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("explorer-result ")?.split(' ').next().map(str::to_owned)).collect::<Vec<_>>();
    app.click("explorer find");
    app.ask("commit draw");
    until(|| found(app) == ["web/src/draw.rs", "server/src/draw.rs"]);
    app.ask("key down 7d 0 ef9c81 ef9c81 ef9c81");
    app.ask(starting::RETURN);
    until(|| labels(app).contains(&"draw.rs".to_owned()));
    see(app, "\nexplorer-file server/src/draw.rs ");
    app.menu_of("explorer-folder server");
    app.choose("Find in Folder");
    app.ask("commit readme");
    until(|| found(app) == ["server/README.md"]);
    app.ask("key down 35 0 1b 1b 1b");
    // Everything closes: first what is in them, then they.
    app.menu_from("files tree-more");
    app.choose("Collapse All Folders");
    until(|| tree(app).contains(&"web/src/".to_owned()) && !tree(app).contains(&"server/src/draw.rs".to_owned()));
    app.menu_from("files tree-more");
    app.choose("Collapse All Folders");
    until(|| tree(app) == ["web/", "server/"]);
}

/// Of a folder that holds repositories the tree has those, and then the files
/// that lie beside them, wherever in it the Terminal works.
#[test]
fn files_beside_the_repositories_of_a_folder_stand_under_them() {
    let host = Client::new();
    let [api, _] = ["acme/api", "acme/web"].map(|name| repository(&host, name));
    let acme = host.0.join("acme");
    std::fs::write(acme.join("notes.md"), "for both\n").unwrap();
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    shell_in(&host, &acme);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\nship-repository 0 ");
    app.click("button files");
    until(|| tree(&mut app) == ["api/", "api/src/", "api/README.md", "web/", "notes.md"]);
    // The shell goes into one of them: the tree stays, and so do its files.
    host.ok(&["write", "1", &format!("cd {}\r", api.display())]);
    app.click("explorer-file notes.md");
    until(|| labels(&mut app) == ["notes.md"]);
    see(&mut app, "\nfiles-lines ");
    assert_eq!(tree(&mut app), ["api/", "api/src/", "api/README.md", "web/", "notes.md"]);
    // Something new with nothing chosen goes beside them.
    app.menu_of("explorer-file notes.md");
    app.choose("New File…");
    see(&mut app, "\nfiles tree-name ");
    type_keys(&mut app, "plan.md");
    app.ask(starting::RETURN);
    until(|| acme.join("plan.md").is_file());
    until(|| tree(&mut app) == ["api/", "api/src/", "api/README.md", "web/", "notes.md", "plan.md"]);
}

/// Search and "@" in a chat find the files of every repository of the
/// workspace: those of the one that is worked in first, the others by the
/// name of theirs, or by the way there an agent takes; one that was opened
/// a moment ago before them all.
#[test]
fn search_and_an_at_sign_find_the_files_of_every_repository() {
    let mut both = Both::with(|host, web, _| {
        let script = host.0.join("chat.jsonl");
        std::fs::write(&script, talking::DONE).unwrap();
        let chat = host.command(&["open", "--tab", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]).current_dir(web).output().unwrap();
        assert!(chat.status.success(), "{chat:?}");
    });
    let app = &mut both.app;
    app.search("draw");
    until(|| {
        let files: Vec<String> = app.picks().into_iter().map(|row| row.trim_start_matches('*').to_owned()).filter(|row| row.starts_with("draw.rs")).collect();
        files == ["draw.rs | web/src", "draw.rs | server/src"]
    });
    app.pick("draw.rs | server/src");
    until(|| labels(app) == ["draw.rs"]);
    until(|| app.scene().lines().any(|line| line.starts_with("files-lines ")));
    assert!(app.scene().lines().any(|line| line.starts_with("changes ") || line.starts_with("file-line 1 ")), "{}", app.scene());
    app.click("tab 2");
    see(app, "\ntalk-composer ");
    app.click("talk-composer");
    app.ask("commit @draw");
    until(|| offered(app, "talk-dock menu-") == ["draw.rs | ../server/src", "draw.rs | src"]);
}

/// Lines added to a chat name their file by the way there from where its agent
/// works: the path alone would be taken for one of that repository.
#[test]
fn lines_added_to_a_chat_name_the_way_to_their_file() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        let script = host.0.join("chat.jsonl");
        std::fs::write(&script, talking::DONE).unwrap();
        let chat = host.command(&["open", "--tab", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]).current_dir(web).output().unwrap();
        assert!(chat.status.success(), "{chat:?}");
    });
    let quoted = |app: &mut App| -> Vec<String> {
        app.scene().lines().filter(|line| line.starts_with("write-quote ")).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).collect()
    };
    both.app.click("tab 2");
    see(&mut both.app, "\ntalk-composer ");
    // Of the diff of the one that is not chosen.
    both.app.click("ship-file 1.1");
    let line = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("change-line ")).find(|line| line.ends_with("TWO")).map(|line| line.split(' ').next().unwrap().to_owned());
    until(|| line(&mut both.app).is_some());
    let at = line(&mut both.app).unwrap();
    both.app.click(&format!("change-line {at}"));
    both.app.ask("command 160");
    until(|| !quoted(&mut both.app).is_empty());
    assert_eq!(quoted(&mut both.app), ["../server/src/draw.rs#2 | 1 lines"]);
    // Of its file, and of one where the agent works.
    for (row, file) in [("ship-file 1.1", "draw.rs"), ("ship-file 0", "README.md")] {
        let before = quoted(&mut both.app).len();
        both.app.menu_of(row);
        both.app.choose("Open File");
        until(|| labels(&mut both.app).iter().any(|label| label.ends_with(file)));
        see(&mut both.app, "\nfile code ");
        until(|| both.app.scene().lines().any(|line| line.starts_with("files-lines ")));
        both.app.click("file code");
        both.app.ask("select-all");
        both.app.ask("command 160");
        until(|| quoted(&mut both.app).len() == before + 1);
    }
    assert_eq!(quoted(&mut both.app)[1..], ["../server/src/draw.rs:1-2 | 2 lines", "README.md:1 | 1 lines"]);
}

/// What the menu of an "@" offers: each file with its folder.
fn offered(app: &mut App, menu: &str) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix(menu)).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// On the page of new work an "@" names files by the way its agent will go
/// there: in the project's own folders as they stand on the disk, and on a
/// new branch as they will stand in the folder of the work.
#[test]
fn an_at_sign_on_the_page_of_new_work_names_the_files_of_every_repository_it_takes() {
    let mut both = Both::with(|host, web, _| {
        install_in(host, ".local/bin/claude", starting::AGENT);
        let tools = repository(host, "code/deep/tools");
        host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", tools.to_str().unwrap()]);
    });
    let app = &mut both.app;
    starting::new_card(app);
    until(|| starting::half(app, "branch") == "New Branch | From main, in web, server and tools");
    assert!(starting::half_is(app, "folder", "holds"));
    app.ask("commit Look at @draw");
    until(|| offered(app, "new-menu ") == ["draw.rs | src", "draw.rs | ../server/src", "draw.rs | ../code/deep/tools/src"]);
    app.ask(starting::ESCAPE);
    app.click("new-place branch");
    for _ in "@draw".chars() {
        press(app, 0x33, 0, ["\u{7f}"; 3]);
    }
    app.ask("commit @draw.");
    until(|| offered(app, "new-menu ") == ["draw.rs | src", "draw.rs | ../tools/src", "draw.rs | ../server/src"]);
    press(app, 0x7d, 0, ["\u{f701}"; 3]);
    press(app, 0x7d, 0, ["\u{f701}"; 3]);
    app.ask(starting::RETURN);
    assert_eq!(starting::words(app), "Look at @../server/src/draw.rs ");
    // One that gets no branch has no files there.
    starting::options(app);
    app.click("new-tick 1");
    app.ask(starting::ESCAPE);
    app.ask("commit and @draw");
    until(|| offered(app, "new-menu ") == ["draw.rs | src", "draw.rs | ../tools/src"]);
}

/// A folder without Git that holds one repository, `acme/web`, and a file
/// beside that: its project, with a shell in it, and the window.
fn one_in_a_folder(prepare: impl FnOnce(&Client, &Path)) -> (Client, PathBuf, App) {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "pull-watch = off\n").unwrap();
    install_in(&host, ".local/bin/claude", starting::AGENT);
    let web = repository(&host, "acme/web");
    let acme = host.0.join("acme");
    std::fs::write(acme.join("drawing.md"), "of the folder\n").unwrap();
    host.ok(&["projects", "add", acme.to_str().unwrap()]);
    shell_in(&host, &acme);
    prepare(&host, &web);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\nworkspace local.acme ");
    (host, web, app)
}

/// The one repository of such a folder goes without its name in Changes, as
/// there is no other, and still what is opened, listed and found is where it
/// lies, beside what the folder has itself.
#[test]
fn the_files_of_the_one_repository_in_a_folder_are_read_where_it_lies() {
    let (host, web, mut app) = one_in_a_folder(|host, web| {
        std::fs::write(web.join("README.md"), "of web\n").unwrap();
        let script = host.0.join("chat.jsonl");
        std::fs::write(&script, talking::DONE).unwrap();
        let chat = host.command(&["open", "--tab", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]).current_dir(web.parent().unwrap()).output().unwrap();
        assert!(chat.status.success(), "{chat:?}");
    });
    let app = &mut app;
    until(|| panel_of(app).iter().any(|line| line == "file 0 M README.md +1 −1"));
    assert!(panel_of(app).iter().all(|line| !line.contains("web")), "{:#?}", panel_of(app));
    app.menu_of("ship-file 0");
    app.choose("Open File");
    until(|| labels(app) == ["README.md"]);
    app.ask("command 21");
    until(|| app.ask("copy").contains("of web"));
    // Its folder stands in the tree with the letters of its files.
    app.click("button files");
    until(|| tree(app) == ["web/", "web/src/", "web/README.md", "drawing.md"]);
    until(|| app.scene().lines().any(|line| line.starts_with("explorer-status web/README.md ") && line.ends_with(" M")));
    app.search("draw");
    until(|| {
        let files: Vec<String> = app.picks().into_iter().map(|row| row.trim_start_matches('*').to_owned()).filter(|row| row.starts_with("draw")).collect();
        files == ["draw.rs | web/src", "drawing.md"]
    });
    app.pick("draw.rs | web/src");
    until(|| labels(app).contains(&"draw.rs".to_owned()));
    // An agent of the folder starts above it, and is told where that is
    // which it is asked about.
    app.click("tab 2");
    see(app, "\ntalk-composer ");
    app.click("button changes");
    app.menu_of("ship-commit 0");
    app.choose("Ask Claude Code to Explain It");
    let about = format!("This is about the repository web, in {}.", web.display());
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.contains(&about)));
    app.ask("commit  @draw");
    until(|| offered(app, "talk-dock menu-") == ["draw.rs | web/src", "drawing.md"]);
    drop(host);
}

/// New work there says nothing of repositories either; an "@" names its files
/// and those that go along, and the branch is made in it.
#[test]
fn new_work_in_a_folder_of_one_repository_has_that_and_what_lies_beside_it() {
    let (host, _, mut app) = one_in_a_folder(|_, _| {});
    let app = &mut app;
    starting::new_card(app);
    until(|| starting::half(app, "branch") == "New Branch | From main, in a folder of its own");
    for half in ["folder", "branch"] {
        app.click(&format!("new-place {half}"));
        app.ask("commit @draw");
        until(|| offered(app, "new-menu ") == ["draw.rs | web/src", "drawing.md"]);
        app.ask(starting::RETURN);
    }
    assert_eq!(starting::words(app), "@web/src/draw.rs @web/src/draw.rs ");
    app.ask("command 21");
    app.ask("commit Sketch the login");
    app.ask(starting::RETURN);
    until(|| app.row("local.Sketch_the_login").is_some_and(|row| row.front));
    let work = work_of(&host, "sketch-the-login");
    assert_eq!(git_in(&work.join("web"), &host.0, &["branch", "--show-current"]), "ms/sketch-the-login");
    assert!(work.join("drawing.md").is_file());
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| Path::new(told.trim()) == work.canonicalize().unwrap()));
    // Where no tab of it is open its row leads to the page, for more in the
    // folder it has and on its branch.
    let terminal = app.row("local.Sketch_the_login").unwrap().terminal;
    host.ok(&["close", &terminal]);
    until(|| app.row("local.Sketch_the_login").is_some_and(|row| row.terminal == "0"));
    app.click("workspace local.Sketch_the_login");
    until(|| starting::half(app, "work") == "Sketch the login | On ms/sketch-the-login, in the folder it already has");
}

/// Its pull request has one page, in a tab without a name before the number,
/// from wherever it is opened: Changes knows whose it is by the repository,
/// and its computer tells news of it by the workspace. Work goes on from its
/// branch.
#[test]
fn the_pull_request_of_the_one_repository_in_a_folder_has_one_page_and_work_goes_on_from_it() {
    let (host, web, mut app) = one_in_a_folder(|host, web| {
        git_in(&host.0, &host.0, &["init", "-q", "--bare", "web.git"]);
        git_in(web, &host.0, &["remote", "add", "origin", host.0.join("web.git").to_str().unwrap()]);
        git_in(web, &host.0, &["switch", "-q", "-c", "topic"]);
        pull_of(host, web, "web", 12, "Sign in once", "failing");
    });
    let app = &mut app;
    until(|| panel_of(app).iter().any(|line| line.contains("#12")));
    app.click("ship pull");
    until(|| pull_tabs(app) == ["front #12 Sign in once"]);
    app.click("tab 1");
    until(|| pull_tabs(app) == ["back #12 Sign in once"]);
    let list = host.ok(&["projects", "list"]);
    host.ok(&["list", "notify", "checks", "Checks failed", "test failed", first_workspace(&list), "1", "https://github.com/acme/web/pull/12", "Checks failed"]);
    same_place::press_in_bell(app, "#12", "test failed");
    see(app, "\npr check-0 ");
    until(|| pull_tabs(app) == ["front #12 Sign in once"]);
    with_its_github(&host, &web, "web");
    app.ask("command 121");
    see(app, "\npulls row #12 ");
    pull_page::offered_a_workspace(app, 12);
    app.click("pulls start-go");
    until(|| app.row("local.Review:_Sign_in_once").is_some_and(|row| row.front));
    assert_eq!(made_from(&host, &web), git_in(&web, &host.0, &["rev-parse", "topic"]));
}

/// A pull request that is merged on its page is merged in its row at once,
/// also while another repository is the chosen one.
#[test]
fn a_pull_request_merged_on_its_page_is_merged_in_changes() {
    let mut both = Both::with(|host, web, server| {
        at_github(host, web, server);
        let open = std::fs::read_to_string(host.0.join("web.page")).unwrap();
        std::fs::write(host.0.join("web.merged"), open.replace(r#""state":"OPEN""#, r#""state":"MERGED""#)).unwrap();
    });
    both.says("repository 0 web, chosen, #12 Checks passed");
    both.app.click("ship pull");
    see(&mut both.app, "\npr merge ");
    both.app.click("ship-repository 1");
    both.is_chosen("server");
    both.app.click("pr merge");
    see(&mut both.app, "\npr cancel ");
    std::thread::sleep(std::time::Duration::from_millis(700));
    both.app.click("pr merge");
    both.says("repository 0 web, #12 Merged");
    until(|| both.app.scene().lines().any(|line| line.starts_with("pr-mark ") && line.contains(" #12 merged ")));
}

/// The window that has a workspace has the pull requests of all of its
/// repositories: what is pressed in the main one for the second, in Pull
/// Requests or on news that its computer tells by that one's own id, opens
/// there. Muted, the workspace has no news of any of them.
#[test]
fn the_pull_request_of_the_second_opens_in_the_window_that_has_the_workspace() {
    let mut both = Both::with(|host, web, server| {
        at_github(host, web, server);
        terminal_in(host, "Atlas", "Notes");
        std::fs::write(host.0.join("config/settings"), "pull-watch = off\nring-checks = sound\n").unwrap();
    });
    both.says("repository 1 server, #8 Checks failing");
    let list = both.host.ok(&["projects", "list"]);
    let at = list.find(r#"","name":"server","at":"#).unwrap();
    let server = &list[at - 32..at];
    let (app, host) = (&mut both.app, &both.host);
    let news = |title: &str| drop(host.ok(&["list", "notify", "checks", title, "server: test failed", server, "0", "https://github.com/acme/server/pull/8", title]));
    assert_eq!(own_window::rings(app, true, || news("One")).0.len(), 1);
    host.ok(&["list", "mute", first_workspace(&list), "on"]);
    until(|| own_window::rings(app, false, || news("Two")).0.is_empty());

    let own = own_window::open(app, &own_window::project(host, "web"));
    let there = |app: &mut App| own_window::within(app, own, pull_tabs);
    let is_there = |app: &mut App| {
        until(|| matches!(&there(app)[..], [tab] if tab.starts_with("front server #8")));
        assert!(pull_tabs(app).is_empty() && !app.scene().contains("\npr page "), "{}", app.scene());
        own_window::within(app, own, |app| app.click("tab 1"));
        until(|| matches!(&there(app)[..], [tab] if tab.starts_with("back server #8")));
    };
    app.ask("focus in");
    app.ask("command 121");
    see(app, "\npulls row #8 ");
    app.click("pulls row #8");
    see(app, "\npulls action Open ");
    app.click("pulls action Open");
    is_there(app);
    app.ask("focus in");
    app.click("button bell");
    until(|| app.scene().lines().any(|line| line.starts_with("bell-row 0 ") && line.contains(" | server #8 ")));
    app.click("bell-row 0");
    is_there(app);
}

/// Two repositories whose names are cut say which is which wherever they
/// stand: on the button and over the commits.
#[test]
fn two_long_names_that_are_alike_are_told_apart_in_changes() {
    const NAMES: [(&str, &str); 2] = [("customer-notifications-service", "customer-not…"), ("customer-payments-service", "customer-pay…")];
    let mut both = Both::with(|host, web, _| {
        for (name, _) in NAMES {
            let folder = repository(host, name);
            git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
            std::fs::write(folder.join("README.md"), "two\n").unwrap();
            git_in(&folder, &host.0, &["add", "README.md"]);
            host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", folder.to_str().unwrap()]);
        }
    });
    let mut said = Vec::new();
    for (at, (name, cut)) in (2..).zip(NAMES) {
        see(&mut both.app, &format!("\nship-repository {at} "));
        std::thread::sleep(std::time::Duration::from_millis(600));
        both.app.click(&format!("ship-repository {at}"));
        both.is_chosen(name);
        until(|| panel_of(&mut both.app).iter().any(|line| line.starts_with("next Commit") && line.contains(cut)));
        until(|| panel_of(&mut both.app).iter().any(|line| line.starts_with("group Commits") && line.contains(cut)));
        said.push(panel_of(&mut both.app).into_iter().filter(|line| line.starts_with("next ") || line.starts_with("group ")).collect::<Vec<_>>());
    }
    assert!(said[0].iter().zip(&said[1]).all(|(one, other)| one != other), "{said:#?}");
}

/// What the diff in front is of: its repository, and what of that.
fn diff_of(app: &mut App) -> String {
    let said = |line: &str| line.strip_prefix("changes ")?.splitn(6, ' ').nth(5).map(str::to_owned);
    app.scene().lines().find_map(said).unwrap_or_default()
}

/// What a person began in the repositories of a project is in a window of its
/// own as it was here, and back in the main one as that closes: which one is
/// chosen and folded, what is ticked, the words for each one's commit, the
/// diff in front, what is open in their files and what is not saved there.
#[test]
fn what_is_begun_in_each_repository_goes_along_to_a_window_of_its_own_and_back() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        terminal_in(host, "Atlas", "Notes");
    });
    let holds = own_window::project(&both.host, "web");
    let app = &mut both.app;
    app.click("button files");
    until(|| tree(app).contains(&"web/README.md".to_owned()));
    app.click("explorer-folder web");
    app.click("explorer-folder server");
    until(|| tree(app).contains(&"server/notes.txt".to_owned()));
    app.click("explorer-file server/notes.txt");
    until(|| labels(app) == ["notes.txt"]);
    app.ask("commit re");
    until(|| along::text(app) == "renew");
    let files = tree(app);
    assert_eq!(files[..2], ["web/", "server/"]);
    along::round_trip(app, &holds);
    app.click("button changes");
    see(app, "\nship message ");
    both.write_message("Say it in web");
    both.app.click("ship-box 1.1");
    both.says("next Commit 1 File in server");
    both.write_message("Say it in server");
    both.app.click("ship-file 1");
    until(|| diff_of(&mut both.app) == "server · Uncommitted");
    along::round_trip(&mut both.app, &holds);

    let own = own_window::open(&mut both.app, &holds);
    until(|| panel_of(&mut both.app).iter().all(|line| !line.contains("server")));
    let main = std::mem::replace(&mut both.app.window, own);
    both.app.ask("focus in");
    both.says("repository 1 server, chosen, 2 files, 2 added, 1 removed | open");
    both.says("next Commit 1 File in server");
    assert_eq!((along::message(&mut both.app), diff_of(&mut both.app)), ("Say it in server".into(), "server · Uncommitted".into()));
    both.app.click("ship-repository 0");
    both.says("next Commit in web off");
    assert_eq!(along::message(&mut both.app), "Say it in web");
    both.app.click("ship message");
    both.app.ask("commit , finished");
    both.app.click("button files");
    until(|| tree(&mut both.app) == files);
    both.app.click("file-tab server/notes.txt");
    until(|| along::text(&mut both.app) == "renew");
    assert_eq!(std::fs::read_to_string(both.server.join("notes.txt")).unwrap(), "new\n");
    press(&mut both.app, 1, along::PRIMARY, ["s", "s", "S"]);
    until(|| std::fs::read_to_string(both.server.join("notes.txt")).unwrap() == "renew\n");
    both.app.click("button changes");
    see(&mut both.app, "\nship-file 1.1 ");
    both.app.click("ship-file 1.1");
    // The diff goes on from one to the other there.
    both.app.click("change source");
    both.app.pick("web");
    until(|| diff_of(&mut both.app) == "web · Uncommitted");
    both.app.window = main;
    along::give_back(&mut both.app, own, |app| app.back_to("local.web"));
    both.says("repository 0 web, chosen, 1 file, 1 added, 1 removed | open");
    until(|| along::message(&mut both.app) == "Say it in web, finished");
    until(|| diff_of(&mut both.app) == "web · Uncommitted");
    both.app.click("ship-repository 1");
    both.says("next Commit 1 File in server");
    assert_eq!(along::message(&mut both.app), "Say it in server");
}

/// A commit in both is on its way as its window closes: it goes on in the
/// second one, and the main window has what came of it.
#[test]
fn a_commit_in_both_goes_on_as_its_window_closes() {
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        git_in(web, &host.0, &["add", "-A"]);
        git_in(server, &host.0, &["add", "-A"]);
        install_in(host, "web/.git/hooks/pre-commit", HOLDS);
        terminal_in(host, "Atlas", "Notes");
    });
    see(&mut both.app, "\nship allow ");
    both.app.click("ship allow");
    see(&mut both.app, "\nship question ");
    both.app.click("ship confirm");
    until(|| !both.app.scene().contains("\nship allow "));
    let own = own_window::open(&mut both.app, &along::workspace(&both.host, "web"));
    let main = std::mem::replace(&mut both.app.window, own);
    both.app.ask("focus in");
    both.says("next Commit 1 File in web");
    both.write_message("Say two");
    both.app.menu_from("ship more");
    both.app.choose("Commit 3 Files in web and server");
    both.says("busy Committing…");
    both.app.window = main;
    along::give_back(&mut both.app, own, |app| app.back_to("local.web"));
    both.go_on();
    both.says("said Committed in web and server.");
    assert_eq!(both.last(), ["Say two", "Say two"]);
}

/// What the page of new work takes along to a window of the project's own:
/// which repositories are ticked, where each starts, and the words. It
/// starts there in those alone.
#[test]
fn the_repositories_new_work_takes_go_along_with_what_is_written_for_it() {
    let mut both = Both::with(|host, _, _| {
        install_in(host, ".local/bin/claude", starting::AGENT);
        terminal_in(host, "Atlas", "Notes");
    });
    let holds = own_window::project(&both.host, "web");
    let app = &mut both.app;
    starting::new_card(app);
    starting::options(app);
    until(|| details(app).len() >= 5);
    app.click("new-from-of 0");
    see(app, "picker card ");
    app.ask("commit topic");
    app.pick("topic");
    until(|| starting::place(app) == "New Branch | Named after your task, from topic in web, main in server");
    app.click("new-tick 1");
    until(|| starting::place(app) == "New Branch | Named after your task, from topic, in web alone");
    app.ask(starting::ESCAPE);
    app.ask("commit Sign in");
    along::round_trip(app, &holds);
    let own = own_window::open(app, &holds);
    assert!(!app.scene().contains("new-workspace page "));
    app.window = own;
    app.ask("focus in");
    until(|| starting::place(app) == "New Branch | ms/sign-in from topic, in web alone");
    assert_eq!(starting::words(app), "Sign in");
    app.ask("commit  once");
    app.ask(starting::RETURN);
    until(|| app.row("local.Sign_in_once").is_some_and(|row| row.front));
    assert_eq!(made_from(&both.host, &both.web), git_in(&both.web, &both.host.0, &["rev-parse", "topic"]));
    assert_eq!(made_from(&both.host, &both.server), "");
}

/// One that is being added as its window closes is told of in the main one,
/// where Undo takes it out again.
#[test]
fn a_repository_added_as_its_window_closes_is_told_of_in_the_main_one() {
    let host = Client::new();
    let [web, server] = ["web", "server"].map(|name| repository(&host, name));
    let [_, beside] = [&web, &server].map(|folder| {
        host.ok(&["projects", "add", folder.to_str().unwrap()]);
        shell_in(&host, folder)
    });
    let has = || host.ok(&["projects", "repositories", web.to_str().unwrap()]).matches(r#""name":""#).count();
    let mut app = own_window::main_window(&host, &beside);
    let own = own_window::open(&mut app, &own_window::project(&host, "web"));
    own_window::within(&mut app, own, |app| until(|| app.menu_of("workspace local.web").iter().any(|item| item == "server")));
    app.at_once(&[format!("window {own} context-choose server"), format!("window {own} quit")]);
    until(|| own_window::numbers(&mut app) == [1]);
    until(|| closing::toasts(&mut app) == ["server was added. | Undo"]);
    assert_eq!(has(), 2);
    closing::press_offer(&mut app);
    until(|| has() == 1);
}

/// What the menu in sight has, from its top: a name over rows, a row, what
/// stands under its name and at its end.
fn listed(app: &mut App) -> Vec<String> {
    let part = |line: &str| {
        let (kind, rest) = line.strip_prefix("menu-")?.split_once(' ')?;
        let before = match kind {
            "caption" | "row" | "aside" => 5,
            "line" => 1,
            _ => return None,
        };
        rest.splitn(before + 1, ' ').nth(before).map(str::to_owned)
    };
    app.scene().lines().filter_map(part).collect()
}

/// Opens the list of notes from the head of what is in front.
fn list_notes(app: &mut App, head: &str) -> Vec<String> {
    app.menu_from(head);
    listed(app)
}

/// Presses what stands at the end of a row of the menu in sight.
fn press_aside(app: &mut App, row: &str) {
    let scene = app.scene();
    let at = scene.lines().filter_map(|line| line.strip_prefix("menu-row ")).find(|line| line.ends_with(&format!(" {row}"))).and_then(|line| line.split(' ').next()).unwrap();
    app.click(&format!("menu-aside {at}"));
}

/// What a person writes over the changes of both, and over their files, is
/// one list: counted together wherever it is looked at, each note under the
/// name of its repository, and given to an agent once, with where its files
/// are. Each is kept, resolved and marked where its file is.
#[test]
fn notes_over_both_repositories_are_one_list_and_go_to_an_agent_at_once() {
    let mut codex = String::new();
    let mut both = Both::with(|host, web, server| {
        changed(host, web, server);
        install_in(host, ".local/bin/codex", handing::AGENT);
        codex = handing::agent_in(host, web, "Codex", "idle");
    });
    let over = [("web", &both.web), ("server", &both.server)].map(|(name, folder)| format!("The repository {name}, in {}:", folder.display()));
    let app = &mut both.app;
    app.click("ship-file 0");
    note_on(app, "+two", "Say it in web");
    see(app, " Send 1 Note to Codex\n");
    app.click("ship-file 1.1");
    until(|| diff_of(app) == "server · Uncommitted");
    note_on(app, "+TWO", "Say it in server");
    see(app, " Send 2 Notes to Codex\n");
    let [web, server] = [["web", "README.md:1", "Say it in web", "Resolve"], ["server", "draw.rs:2", "Say it in server", "Resolve"]];
    assert_eq!(list_notes(app, "notes-head list"), [&["Notes (2) · not sent yet"][..], &web, &server].concat());
    // A row leads to the diff its note is on, whose own menu deletes those of
    // that page alone and says so.
    app.choose("README.md:1");
    until(|| diff_of(app) == "web · Uncommitted");
    until(|| app.scene().lines().any(|line| line.starts_with("change-note ") && line.ends_with(" Say it in web")));
    assert_eq!(app.menu_from("change more").last().map(String::as_str), Some("Delete Note in web"));
    // The other's is resolved from there, and that taken back.
    list_notes(app, "notes-head list");
    press_aside(app, "draw.rs:2");
    see(app, " Send 1 Note to Codex\n");
    assert_eq!(list_notes(app, "notes-head list"), [&["Notes (1) · not sent yet"][..], &web, &["1 resolved", "Show"]].concat());
    press_aside(app, "1 resolved");
    let gone = ["server", "draw.rs:2", "Say it in server · not sent", "Unresolve"];
    until(|| listed(app) == [&["Notes (1) · not sent yet"][..], &web, &gone].concat());
    press_aside(app, "draw.rs:2");
    see(app, " Send 2 Notes to Codex\n");

    // Both have a file of this name, and a note on it.
    for (name, words) in [("web", "In the pane of web"), ("server", "In that of server")] {
        app.search("pane");
        app.pick(&format!("pane.rs | {name}/src"));
        see(app, "\nfile-line 1 ");
        until(|| handing::file_notes(app).is_empty());
        handing::file_note(app, 1, words);
    }
    see(app, " Send 4 Notes to Codex\n");
    let rows = list_notes(app, "file noteslist");
    assert_eq!(rows.iter().filter(|row| ["web", "server", "pane.rs:1"].contains(&row.as_str())).collect::<Vec<_>>(), ["web", "pane.rs:1", "server", "pane.rs:1"], "{rows:?}");
    app.choose("pane.rs:1");
    until(|| handing::file_notes(app) == ["1-1 open In the pane of web"]);

    app.click("file notessend");
    let wanted = [&over[0], "1. README.md#1", "Say it in web", "2. src/pane.rs#1", "In the pane of web", &over[1], "3. src/draw.rs#2", "Say it in server", "4. src/pane.rs#1", "In that of server"];
    handing::takes(app, &both.host, &codex, &wanted);
    // All of them wait again after Undo, and go again.
    until(|| handing::sent_card(app).is_some());
    assert_eq!(handing::sent_card(app).as_deref(), Some("4 notes added to the message"));
    app.click("button notes-sent-undo");
    app.ask("review-changes");
    see(app, " Send 4 Notes to Codex\n");
    app.click("notes-head send");
    let given = handing::pasted(&both.host, &codex, 2);
    assert!(wanted.iter().all(|words| given.matches(words).count() == 2), "{given:?}");
    app.ask("review-changes");
    see(app, " Notes 4\n");
    assert!(!app.scene().contains("\nnotes-head send "), "{}", app.scene());
    assert_eq!(list_notes(app, "notes-head list")[..2], ["Notes (4) · all sent", "web"]);
}
