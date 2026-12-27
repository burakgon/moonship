//! What begins on the page of new work without a project to begin in: one that
//! is made anew, one that is cloned from a server, a folder that is none yet,
//! and work in no project at all. Bare repositories on this disk stand in for
//! GitHub, by the setting Git has for that, and one of its hooks holds what is
//! sent back for as long as a test needs.
use super::starting::{ESCAPE, RETURN, choose_folder, git, half, half_is, list_rows, new_card, note_of, open_list, orbit, page_line, pick, place, press_row, take, words};
use super::*;

/// The chat's own stand-in for Claude Code.
const CHAT: &str = include_str!("../chat/claude.pl");

fn git_at(host: &Client, folder: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git").arg("-C").arg(folder).env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Repositories at GitHub, for Git on `host`: each with one commit on `main`
/// that has a README.
pub(super) fn github(host: &Client, names: &[&str]) {
    let srv = host.0.join("srv");
    std::fs::create_dir_all(&srv).unwrap();
    // What a repository has is sent once the gate is gone.
    install_in(host, "srv/held", "#!/bin/sh\nwhile [ -e \"$HOME/gate\" ]; do sleep 0.05; done\nexec \"$@\"\n");
    let srv = srv.canonicalize().unwrap();
    let config = format!(
        "[user]\n\tname = Ada\n\temail = ada@example.invalid\n[url \"file://{srv}/\"]\n\tinsteadOf = https://github.com/\n\tinsteadOf = git@github.com:\n[uploadpack]\n\tpackObjectsHook = {srv}/held\n",
        srv = srv.display()
    );
    std::fs::write(host.0.join(".gitconfig"), config).unwrap();
    for name in names {
        let work = host.0.join("made").join(name.replace('/', "-"));
        std::fs::create_dir_all(&work).unwrap();
        std::fs::write(work.join("README"), format!("{name}\n")).unwrap();
        git_at(host, &work, &["init", "-q", "-b", "main"]);
        git_at(host, &work, &["add", "."]);
        git_at(host, &work, &["commit", "-q", "-m", "Begin"]);
        let bare = srv.join(format!("{name}.git"));
        std::fs::create_dir_all(bare.parent().unwrap()).unwrap();
        git_at(host, &host.0, &["clone", "-q", "--bare", work.to_str().unwrap(), bare.to_str().unwrap()]);
    }
}

/// The kind of the page: `existing`, `new` or `none`.
fn kind(app: &mut App) -> String {
    app.scene().lines().filter_map(|line| line.strip_prefix("new-kind ")).find(|line| line.contains(" on ")).and_then(|line| line.split(' ').next()).unwrap_or_default().to_owned()
}

/// How many saved projects and workspaces a computer has, and folders without.
fn listed(host: &Client) -> usize {
    host.ok(&["projects", "list"]).matches(r#"{"id":"#).count()
}

fn page_is_there(app: &mut App) -> bool {
    app.scene().contains("\nnew-workspace page ")
}

/// Puts an address into the list of the page and takes what it leads to.
#[track_caller]
pub(super) fn take_address(app: &mut App, address: &str, name: &str) {
    app.click("chip project");
    see(app, "\nnew-list page ");
    app.ask(&format!("paste {address}"));
    until(|| app.scene().lines().any(|line| line.starts_with("new-list-row 0 ") && line.contains(&format!(" {name}"))));
    app.ask(RETURN);
    until(|| !app.scene().contains("\nnew-list page "));
}

/// A name is all that a new project takes. The folder it gets stands under it
/// as it is typed, the button makes exactly that one, with Git, and two
/// presses make one.
#[test]
fn a_new_project_is_made_where_the_page_shows_it() {
    let host = Client::new();
    github(&host, &[]);
    let mut app = orbit(&host);
    let before = listed(&host);
    new_card(&mut app);
    app.click("new-kind new");
    until(|| kind(&mut app) == "new" && start_says(&mut app) == "next Name It");
    app.ask("commit Hava Durumu");
    until(|| page_line(&mut app, "new-folder page").is_some_and(|line| line.ends_with(" /hava-durumu")) && start_says(&mut app) == "Create");
    let above = page_line(&mut app, "chip way").unwrap().rsplit(' ').next().unwrap().replace('~', host.0.to_str().unwrap());
    let folder = std::path::PathBuf::from(above).join("hava-durumu");
    // To look, to type and to wait make nothing.
    assert!(!folder.exists() && listed(&host) == before);
    app.at_once(&[RETURN.to_owned(), RETURN.to_owned()]);
    until(|| note_of(&mut app) == Some(("plain".into(), "Made just now, empty, with Git.".into())));
    assert_eq!((kind(&mut app).as_str(), page_of(&mut app).as_deref()), ("existing", Some("Hava Durumu")));
    until(|| app.row("local.Hava_Durumu").is_some_and(|row| row.front));
    assert_eq!(git_at(&host, &folder, &["log", "--format=%s"]), "Begin Hava Durumu\n");
    assert_eq!((listed(&host), host.ok(&["layout"]).matches("tab ").count()), (before + 1, 1));
    // What is written now is for it.
    app.ask("commit Read the thermometer");
    app.ask(RETURN);
    until(|| app.row("local.Read_the_thermometer").is_some_and(|row| row.front && row.aside == "Hava Durumu"));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| std::path::Path::new(told.trim()) == folder.canonicalize().unwrap()));
    // Its name is taken from now on, however it is written.
    new_card(&mut app);
    app.click("new-kind new");
    app.ask("select-all");
    app.ask("commit hava durumu");
    until(|| start_says(&mut app) == "next Change the Name");
    assert_eq!(note_of(&mut app), Some(("wrong".into(), "That name is taken.".into())), "{}", app.scene());
}

/// With words it is one press: the project, the agent in it and what it is
/// told. Nothing is typed twice, and nothing of it is left on the page.
#[test]
fn a_start_makes_its_project_first_and_goes_into_it() {
    let host = Client::new();
    github(&host, &[]);
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("commit Count the petals");
    app.click("new-kind new");
    // The words go along from one kind to another.
    until(|| kind(&mut app) == "new" && words(&mut app) == "Count the petals");
    app.ask("commit Çiçekler");
    until(|| start_says(&mut app) == "Create & Start");
    assert!(page_line(&mut app, "new-folder page").unwrap().ends_with(" /cicekler"), "{}", app.scene());
    app.ask(RETURN);
    until(|| app.row("local.Count_the_petals").is_some_and(|row| row.front && row.aside == "Çiçekler"));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| told.trim().ends_with("/cicekler")));
    until(|| host.ok(&["read", "2"]).contains("told Count the petals"));
    assert!(!page_is_there(&mut app), "{}", app.scene());
    new_card(&mut app);
    app.click("new-kind new");
    until(|| kind(&mut app) == "new" && start_says(&mut app) == "next Name It");
    assert_eq!(words(&mut app), "", "{}", app.scene());
}

/// Work without a project goes into the folder that was chosen for it, and
/// nothing of it is among the projects.
#[test]
fn work_without_a_project_goes_into_another_folder_and_adds_none() {
    let host = Client::new();
    let mut app = orbit(&host);
    let downloads = host.0.join("Downloads");
    std::fs::create_dir(&downloads).unwrap();
    let before = host.ok(&["projects", "list"]);
    // Its key opens the page there, whatever is in front.
    app.ask("command 350");
    until(|| kind(&mut app) == "none" && half_is(&mut app, "home", "holds"));
    assert_eq!(place(&mut app), "Home Folder | Your own files. Changes can’t be taken back");
    app.click("new-place another");
    choose_folder(&mut app, "Downloads");
    until(|| half_is(&mut app, "another", "holds"));
    assert_eq!(half(&mut app, "another"), "Downloads | ~", "{}", app.scene());
    app.ask("commit Sort them by month");
    app.ask(RETURN);
    until(|| super::agent_row(&mut app, "local.2").is_some_and(|row| row.contains(" front ")));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| std::path::Path::new(told.trim()) == downloads.canonicalize().unwrap()));
    let saved = |list: &str| list.split_once(r#""temps":["#).map(|(saved, _)| saved.matches(r#"{"id":"#).count());
    assert_eq!(saved(&host.ok(&["projects", "list"])), saved(&before));
}

/// A folder of this computer that is no project is chosen on the page with
/// ⌘O, and one by its button: whoever only looked at it added nothing.
#[test]
fn a_folder_is_a_project_once_the_page_adds_it() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::create_dir(host.0.join("Notes")).unwrap();
    let before = listed(&host);
    app.ask("command 69"); // Open Folder…
    choose_folder(&mut app, "Notes");
    until(|| page_of(&mut app).as_deref() == Some("Notes") && start_says(&mut app) == "Add");
    assert_eq!(note_of(&mut app), Some(("plain".into(), "Not in your projects yet.".into())));
    assert_eq!(listed(&host), before);
    app.ask(ESCAPE);
    until(|| !page_is_there(&mut app));
    assert_eq!(listed(&host), before);
    // It is among what the list has, and there it is added.
    new_card(&mut app);
    take(&mut app, "Notes");
    until(|| page_of(&mut app).as_deref() == Some("Notes") && start_says(&mut app) == "Add");
    app.ask(RETURN);
    until(|| note_of(&mut app) == Some(("plain".into(), "In your projects now.".into())));
    until(|| app.row("local.Notes").is_some());
    assert_eq!((listed(&host), host.ok(&["layout"]).matches("tab ").count()), (before + 1, 1));
}

/// A repository is cloned with nothing for an agent to do: the page stays,
/// says how far it is and stops it. What was stopped left nothing, and the
/// next press begins anew.
#[test]
fn a_repository_is_cloned_on_the_page_and_stop_leaves_nothing_of_it() {
    let host = Client::new();
    github(&host, &["charm/gum"]);
    let mut app = orbit(&host);
    std::fs::write(host.0.join("gate"), "").unwrap();
    let before = listed(&host);
    new_card(&mut app);
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    until(|| start_says(&mut app) == "Clone" && note_of(&mut app) == Some(("plain".into(), "From charm/gum".into())));
    let above = page_line(&mut app, "chip way").unwrap().rsplit(' ').next().unwrap().replace('~', host.0.to_str().unwrap());
    let folder = std::path::PathBuf::from(above).join("gum");
    app.ask(RETURN);
    see(&mut app, "\nnew-progress page ");
    assert!(note_of(&mut app).is_some_and(|(_, says)| says == "Cloning…") && page_is_there(&mut app), "{}", app.scene());
    // It is in the list from the press on.
    until(|| app.scene().lines().any(|line| line.starts_with("coming local.gum ")));
    app.click("new-link 0"); // Stop
    until(|| start_says(&mut app) == "Clone" && !app.scene().contains("\nnew-progress page ") && !app.scene().contains("\ncoming local.gum "));
    assert_eq!((page_of(&mut app).as_deref(), listed(&host), folder.exists()), (Some("gum"), before, false), "{}", app.scene());
    std::fs::remove_file(host.0.join("gate")).unwrap();
    app.ask(RETURN);
    until(|| note_of(&mut app) == Some(("plain".into(), "Cloned just now.".into())));
    until(|| app.row("local.gum").is_some_and(|row| row.front));
    assert_eq!(std::fs::read_to_string(folder.join("README")).unwrap(), "charm/gum\n");
    assert_eq!((listed(&host), host.ok(&["layout"]).matches("tab ").count()), (before + 1, 1));
    // The address leads to what is there from now on.
    app.ask(ESCAPE);
    new_card(&mut app);
    take_address(&mut app, "git@github.com:charm/gum.git", "gum");
    until(|| page_of(&mut app).as_deref() == Some("gum") && start_says(&mut app).ends_with("Start"));
}

/// With words the chat is there from the press on. What is written while the
/// repository comes waits in it, Stop gives all of it back to the page, and
/// the next press goes on to the question about the folder and to the agent.
#[test]
fn words_wait_in_the_chat_of_a_clone_and_come_back_with_stop() {
    let host = Client::new();
    github(&host, &["charm/gum"]);
    let mut app = orbit(&host);
    install_in(&host, ".local/bin/claude", CHAT);
    std::fs::write(host.0.join("gate"), "").unwrap();
    new_card(&mut app);
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    until(|| start_says(&mut app) == "Clone & Start");
    app.ask(RETURN);
    let told = |app: &mut App, says: &str| app.scene().lines().any(|line| line.starts_with("talk-told ") && line.contains(says));
    let answered = |app: &mut App| app.scene().lines().any(|line| line.starts_with("talk-text ") && line.contains("You said: Read the README"));
    let waiting = |app: &mut App| -> Vec<String> { app.scene().lines().filter_map(|line| line.strip_prefix("talk-waiting ")).map(|line| line.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect() };
    until(|| told(&mut app, "Cloning charm/gum") && waiting(&mut app) == ["Read the README"]);
    assert!(!page_is_there(&mut app), "{}", app.scene());
    app.ask("commit Then run the tests");
    app.ask(RETURN);
    until(|| waiting(&mut app) == ["Read the README", "Then run the tests"]);
    let stop = app.scene().lines().find_map(|line| line.strip_prefix("talk-told-button ")).map(|line| line.split(' ').next().unwrap().to_owned()).unwrap();
    app.click(&format!("talk-told-button {stop}"));
    // The page has it all again, on that repository.
    until(|| page_is_there(&mut app) && words(&mut app) == "Read the README⏎⏎Then run the tests");
    assert_eq!((page_of(&mut app).as_deref(), start_says(&mut app).as_str()), (Some("gum"), "Clone & Start"), "{}", app.scene());
    until(|| !host.ok(&["layout"]).contains("tab 2"));
    assert!(!host.0.join("claude.log").exists());
    std::fs::remove_file(host.0.join("gate")).unwrap();
    app.ask(RETURN);
    see(&mut app, "\ntalk-card choice-trust ");
    assert!(told(&mut app, "Cloned charm/gum") && !host.0.join("claude.log").exists(), "{}", app.scene());
    // A press only counts once the card has been there for a moment.
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click("talk-card choice-trust");
    until(|| answered(&mut app));
    until(|| app.row("local.Read_the_README").is_some_and(|row| row.front && row.aside == "gum"));
}

/// A project of this computer goes to another one by its address. What Git
/// has not got stays here and is said before; a file with a key in it goes
/// along where its tick is set as the folder is trusted.
#[test]
fn what_stayed_behind_goes_along_with_the_yes_to_the_folder() {
    let pair = Pair::new();
    let mut app = orbit(&pair.here);
    git(&pair.here, &["remote", "set-url", "origin", "https://github.com/charm/gum.git"]);
    std::fs::write(pair.here.0.join("Orbit/.gitignore"), ".env\n").unwrap();
    std::fs::write(pair.here.0.join("Orbit/.env"), "KEY=apricot\n").unwrap();
    std::fs::write(pair.here.0.join("Orbit/notes.md"), "not committed\n").unwrap();
    github(&pair.there, &["charm/gum"]);
    install_in(&pair.there, ".local/bin/claude", CHAT);
    terminal_in(&pair.there, "Lantern", "Far shell");
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.row("studio.Lantern").is_some());
    new_card(&mut app);
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app) == "Clone" && note_of(&mut app).is_some_and(|(_, says)| says.contains(".env") && says.contains("uncommitted")));
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    app.ask(RETURN);
    see(&mut app, "\ntalk-card tick-1 ");
    let there = pair.there.ok(&["projects", "list"]);
    let folder = std::path::PathBuf::from(there.split(r#""folder":""#).find(|part| part.contains("charm") || part.split('"').next().is_some_and(|folder| folder.ends_with("/gum") || folder.ends_with("/orbit"))).unwrap().split('"').next().unwrap());
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click("talk-card tick-1");
    app.click("talk-card choice-trust");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-text ") && line.contains("You said: Read the README")));
    assert_eq!(std::fs::read_to_string(folder.join(".env")).unwrap(), "KEY=apricot\n");
    assert!(git_at(&pair.there, &folder, &["status", "--porcelain"]).is_empty());
    assert!(!folder.join("notes.md").exists());
}

/// The list under the name of the page has the keys while it is open, and
/// gives them back where they were. A press beside it, as on the button, only
/// shuts it: nothing starts behind an open list.
#[test]
fn the_list_of_the_page_has_the_keys_and_gives_them_back_where_they_were() {
    const TAB: &str = "key down 30 0 09 09 09";
    let host = Client::new();
    terminal_in(&host, "Atlas", "Shell");
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("commit Fix the build");
    let open = |app: &mut App| app.scene().contains("\nnew-list page ");
    let typed = |app: &mut App| app.scene().lines().find_map(|line| line.strip_prefix("new-list-field ")).and_then(|line| line.split_once(" text ")).map(|(_, text)| text.split(" | ").next().unwrap().to_owned());
    for _ in 0..12 {
        if app.scene().lines().any(|line| line.starts_with("chip project ") && line.contains(" focus ")) {
            break;
        }
        app.ask(TAB);
    }
    // Letters on the name begin the search, and Tab stays in it.
    app.ask("commit atl");
    assert_eq!((open(&mut app), typed(&mut app).as_deref()), (true, Some("atl")), "{}", app.scene());
    app.ask(TAB);
    app.ask("commit a");
    assert_eq!(typed(&mut app).as_deref(), Some("atla"));
    app.ask(ESCAPE);
    assert!(!open(&mut app) && app.scene().lines().any(|line| line.starts_with("chip project ") && line.contains(" focus ")), "{}", app.scene());
    // From repositories alone Esc is one step back, and then it is shut.
    open_list(&mut app);
    press_row(&mut app, "Clone Repository…");
    until(|| list_rows(&mut app).contains(&"All Projects".to_owned()));
    app.ask(ESCAPE);
    assert!(open(&mut app) && list_rows(&mut app).contains(&"Clone Repository…".to_owned()), "{}", app.scene());
    app.ask(ESCAPE);
    assert!(!open(&mut app));
    open_list(&mut app);
    app.click("button start");
    assert!(!open(&mut app) && page_is_there(&mut app) && host.ok(&["layout"]).matches("tab ").count() == 2, "{}", app.scene());
    // Nothing found, Return makes nothing.
    open_list(&mut app);
    app.ask("commit nowhere");
    app.ask(RETURN);
    assert!(open(&mut app) && app.scene().lines().any(|line| line.starts_with("new-list-none ") && line.contains("Nothing found for “nowhere”.")), "{}", app.scene());
    // One is taken by the arrows and Return, with the words.
    app.ask("select-all");
    app.ask("commit atl");
    app.ask(RETURN);
    assert_eq!((open(&mut app), page_of(&mut app).as_deref(), words(&mut app).as_str()), (false, Some("Atlas"), "Fix the build"), "{}", app.scene());
}

/// A computer whose Moonship is of before knows none of this: that is said on
/// the page before anything is pressed, and what is there works as it did.
#[test]
fn a_computer_of_before_says_on_the_page_what_it_does_not_know() {
    let pair = Pair::earlier("0.42");
    terminal_in(&pair.there, "Atlas", "There");
    let mut app = orbit(&pair.here);
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.row("studio.Atlas").is_some());
    new_card(&mut app);
    app.click("new-kind new");
    app.ask("commit Weather");
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app) == "next Update It");
    assert_eq!(note_of(&mut app).map(|(_, says)| says), Some("studio has an older Moonship.".into()), "{}", app.scene());
    app.click("new-kind existing");
    take(&mut app, "Atlas");
    until(|| page_of(&mut app).as_deref() == Some("Atlas") && start_says(&mut app) == "Start");
}
