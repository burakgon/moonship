//! What begins on the page of new work without a project to begin in: one that
//! is made anew, one that is cloned from a server, a folder that is none yet,
//! and work in no project at all. Bare repositories on this disk stand in for
//! GitHub, by the setting Git has for that, and one of its hooks holds what is
//! sent back for as long as a test needs.
use super::shipping::repository;
use super::starting::{ESCAPE, RETURN, choose_folder, git, half, half_is, list_rows, new_card, note_of, open_list, orbit, orbit_by, page_line, pick, place, press_row, signed_in, take, words};
use super::*;

/// Has chats on `host` as a person has them: Claude Code's stand-in is there
/// and signed in, and they find what its Moonship keeps where a person's do.
pub(super) fn chats(host: &Client) {
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(host);
    let usual = host.0.join(".local/state/moonship");
    std::fs::create_dir_all(usual.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(host.0.join("state"), usual).unwrap();
}

pub(super) fn git_at(host: &Client, folder: &std::path::Path, args: &[&str]) -> String {
    let out = Command::new("/usr/bin/git").arg("-C").arg(folder).env_clear().env("PATH", "/usr/bin:/bin").env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").args(args).output().unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Repositories at GitHub, for Git on `host`: each with one commit on `main`
/// that has a README.
pub(super) fn github(host: &Client, names: &[&str]) {
    let srv = host.0.join("srv");
    std::fs::create_dir_all(&srv).unwrap();
    // What a repository has is sent once the gate is gone, and never where
    // the server is broken.
    install_in(host, "srv/held", "#!/bin/sh\nwhile [ -e \"$HOME/gate\" ]; do sleep 0.05; done\n[ -e \"$HOME/broken\" ] && exit 1\nexec \"$@\"\n");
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
    // One that is a project here goes by its name, any other by its owner too.
    until(|| app.scene().lines().any(|line| line.starts_with("new-list-row 0 ") && [" ", "/"].iter().any(|before| line.contains(&format!("{before}{name} |")))));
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
    // A Terminal would be there with it: a chat waits for its first words.
    pick(&mut app, "agent", "As a Chat");
    app.click("new-kind new");
    until(|| kind(&mut app) == "new" && start_says(&mut app) == "next Name It");
    app.ask("commit Hava Durumu");
    until(|| page_line(&mut app, "new-folder page").as_deref() == Some("/hava-durumu") && start_says(&mut app) == "Create");
    let above = page_line(&mut app, "chip way").unwrap().rsplit(' ').next().unwrap().replace('~', host.0.to_str().unwrap());
    let folder = std::path::PathBuf::from(above).join("hava-durumu");
    // To look, to type and to wait make nothing.
    assert!(!folder.exists() && listed(&host) == before);
    // The first leads from the name to the words.
    app.at_once(&[RETURN.to_owned(), RETURN.to_owned(), RETURN.to_owned()]);
    until(|| note_of(&mut app) == Some(("plain".into(), "Made just now, empty, with Git.".into())));
    assert_eq!(kind(&mut app), "existing");
    // It is said to be there before the list has it, which tells its name.
    until(|| page_of(&mut app).as_deref() == Some("Hava Durumu"));
    until(|| app.row("local.Hava_Durumu").is_some_and(|row| row.front));
    assert_eq!(git_at(&host, &folder, &["log", "--format=%s"]), "Begin Hava Durumu\n");
    assert_eq!((listed(&host), host.ok(&["layout"]).matches("tab ").count()), (before + 1, 1));
    // What is written now is for it.
    pick(&mut app, "agent", "In a Terminal");
    app.ask("commit Read the thermometer");
    app.ask(RETURN);
    until(|| app.row("local.Read_the_thermometer").is_some_and(|row| row.front && row.aside == "Hava_Durumu"));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| std::path::Path::new(told.trim()) == folder.canonicalize().unwrap()));
    // Its name is taken from now on, however it is written.
    new_card(&mut app);
    app.click("new-kind new");
    app.ask("select-all");
    app.ask("commit hava durumu");
    until(|| start_says(&mut app) == "next Change the Name");
    assert_eq!(note_of(&mut app), Some(("plain".into(), "That name is taken.".into())), "{}", app.scene());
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
    assert_eq!(page_line(&mut app, "new-folder page").as_deref(), Some("/cicekler"), "{}", app.scene());
    // From the name to the words, and then it starts.
    app.ask(RETURN);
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
    // Of one's projects the one in front is there, and nobody has to choose.
    app.click("new-kind existing");
    until(|| page_of(&mut app).as_deref() == Some("Orbit") && start_says(&mut app) == "Start");
    app.click("new-kind none");
    until(|| kind(&mut app) == "none" && half_is(&mut app, "home", "holds"));
    app.menu_from("new-place another");
    app.choose("Choose Folder…");
    choose_folder(&mut app, "Downloads");
    until(|| half_is(&mut app, "another", "holds"));
    assert_eq!(half(&mut app, "another"), "Downloads | ~/Downloads", "{}", app.scene());
    app.ask("commit Sort them by month");
    app.ask(RETURN);
    until(|| super::agent_row(&mut app, "local.2").is_some_and(|row| row.contains(" front ")));
    until(|| std::fs::read_to_string(host.0.join("told")).is_ok_and(|told| std::path::Path::new(told.trim()) == downloads.canonicalize().unwrap()));
    let saved = |list: &str| list.split_once(r#""temps":["#).map(|(saved, _)| saved.matches(r#"{"id":"#).count());
    assert_eq!(saved(&host.ok(&["projects", "list"])), saved(&before));
    // With work without a project in front it is the one written in last.
    new_card(&mut app);
    until(|| kind(&mut app) == "none" && half_is(&mut app, "another", "holds"));
    app.click("new-kind existing");
    until(|| page_of(&mut app).as_deref() == Some("Orbit") && start_says(&mut app) == "Start");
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
    until(|| page_of(&mut app).as_deref() == Some("Notes"));
    pick(&mut app, "agent", "As a Chat");
    assert_eq!(start_says(&mut app), "Add");
    assert_eq!(note_of(&mut app), Some(("plain".into(), "Not in your projects yet.".into())));
    assert_eq!(listed(&host), before);
    app.ask(ESCAPE);
    until(|| !page_is_there(&mut app));
    assert_eq!(listed(&host), before);
    // The list finds it by its name, and there it is added.
    new_card(&mut app);
    open_list(&mut app);
    app.ask("commit note");
    press_row(&mut app, "Notes");
    pick(&mut app, "agent", "As a Chat");
    until(|| page_of(&mut app).as_deref() == Some("Notes") && start_says(&mut app) == "Add");
    app.ask(RETURN);
    until(|| note_of(&mut app) == Some(("plain".into(), "In your projects now.".into())));
    until(|| app.row("local.Notes").is_some());
    assert_eq!((listed(&host), host.ok(&["layout"]).matches("tab ").count()), (before + 1, 1));
}

/// A folder inside a repository is added as that one: the page asks its
/// computer and says so before anything is pressed.
#[test]
fn a_repository_is_added_in_the_place_of_a_folder_of_it_and_the_page_says_so_first() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::create_dir_all(host.0.join("acme/docs")).unwrap();
    git_at(&host, &host.0.join("acme"), &["init", "-q", "-b", "main"]);
    let before = listed(&host);
    // The window's own list of folders takes a repository as it is reached:
    // this is a folder that Finder or the Dock gives.
    app.ask(&format!("open-path {}", host.0.join("acme/docs").display()));
    until(|| page_of(&mut app).as_deref() == Some("docs") && note_of(&mut app) == Some(("plain".into(), "It is part of acme, and that is what is added.".into())));
    assert!(start_says(&mut app).starts_with("Add") && listed(&host) == before, "{}", app.scene());
    app.ask(RETURN);
    until(|| app.row("local.acme").is_some());
    assert!(listed(&host) == before + 1 && app.row("local.docs").is_none(), "{}", app.scene());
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
    pick(&mut app, "agent", "As a Chat");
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
    until(|| note_of(&mut app) == Some(("plain".into(), "You have it already.".into())) && start_says(&mut app) == "next Switch to It");
    app.ask(RETURN);
    until(|| page_of(&mut app).as_deref() == Some("gum") && page_line(&mut app, "new-folder page").as_deref() == Some("~/gum") && start_says(&mut app) == "Start");
}

/// With words the chat is there from the press on. What is written while the
/// repository comes waits in it, Stop gives all of it back to the page, and
/// the next press goes on to the question about the folder and to the agent.
#[test]
fn words_wait_in_the_chat_of_a_clone_and_come_back_with_stop() {
    let host = Client::new();
    github(&host, &["charm/gum"]);
    let mut app = orbit(&host);
    chats(&host);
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
    // New Work out of it is about that very repository, and leads back.
    new_card(&mut app);
    until(|| page_of(&mut app).as_deref() == Some("gum") && start_says(&mut app) == "next Go to It");
    app.ask(RETURN);
    until(|| !page_is_there(&mut app) && waiting(&mut app) == ["Read the README"]);
    assert!(!page_is_there(&mut app), "{}", app.scene());
    app.ask("commit Then run the tests");
    app.ask(RETURN);
    until(|| waiting(&mut app) == ["Read the README", "Then run the tests"]);
    // What was not sent yet is in the field as the clone is stopped.
    app.ask("commit And tell me");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" And tell me")));
    // What the agent was told so far.
    let told_it = || std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default().lines().any(|line| line.starts_with("turn "));
    let stop = app.scene().lines().find_map(|line| line.strip_prefix("talk-told-button ")).map(|line| line.split(' ').next().unwrap().to_owned()).unwrap();
    app.click(&format!("talk-told-button {stop}"));
    // The page has it all again, on that repository.
    until(|| page_is_there(&mut app) && words(&mut app) == "Read the README⏎⏎Then run the tests⏎⏎And tell me");
    assert_eq!((page_of(&mut app).as_deref(), start_says(&mut app).as_str()), (Some("gum"), "Clone & Start"), "{}", app.scene());
    until(|| !host.ok(&["layout"]).contains("tab 2"));
    assert!(!told_it());
    std::fs::remove_file(host.0.join("gate")).unwrap();
    app.ask(RETURN);
    see(&mut app, "\ntalk-card choice-trust ");
    assert!(told(&mut app, "Cloned charm/gum") && !told_it(), "{}", app.scene());
    // A press only counts once the card has been there for a moment.
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.click("talk-card choice-trust");
    until(|| answered(&mut app));
    until(|| app.row("local.Read_the_README").is_some_and(|row| row.front && row.aside == "gum"));
}

/// A clone that fails while its chat is all that is open gives its page back
/// by itself: with why, and with everything that was written for it, also what
/// was not sent.
#[test]
fn a_clone_that_fails_gives_its_page_back_with_why_and_with_all_that_was_written() {
    let host = Client::new();
    let folder = repository(&host, "Orbit");
    host.ok(&["projects", "add", folder.to_str().unwrap()]);
    github(&host, &["charm/gum"]);
    chats(&host);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1736 1100");
    until(|| app.row("local.Orbit").is_some() && page_is_there(&mut app));
    std::fs::write(host.0.join("gate"), "").unwrap();
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    until(|| start_says(&mut app) == "Clone & Start");
    app.ask(RETURN);
    let told = |app: &mut App, says: &str| app.scene().lines().any(|line| line.starts_with("talk-told ") && line.contains(says));
    until(|| told(&mut app, "Cloning charm/gum") && !page_is_there(&mut app));
    app.ask("commit And tell me");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" And tell me")));
    std::fs::write(host.0.join("broken"), "").unwrap();
    std::fs::remove_file(host.0.join("gate")).unwrap();
    until(|| page_is_there(&mut app) && words(&mut app) == "Read the README⏎⏎And tell me");
    assert_eq!((page_of(&mut app).as_deref(), start_says(&mut app).as_str()), (Some("gum"), "Clone & Start"), "{}", app.scene());
    assert!(note_of(&mut app).is_some_and(|(how, says)| how == "failed" && says.starts_with("Couldn’t clone it")), "{}", app.scene());
    // Nothing of it is on its way any more, and the next press goes.
    until(|| !app.scene().contains("\ncoming local.gum "));
    std::fs::remove_file(host.0.join("broken")).unwrap();
    app.ask(RETURN);
    see(&mut app, "\ntalk-card choice-trust ");
}

/// Whoever has gone on to something else is not taken away from it: the row
/// says what came of the clone, and its address gives back what was written.
#[test]
fn a_clone_that_fails_behind_another_page_leaves_that_and_its_address_gives_the_words_back() {
    let host = Client::new();
    github(&host, &["charm/gum"]);
    let mut app = orbit(&host);
    chats(&host);
    std::fs::write(host.0.join("gate"), "").unwrap();
    new_card(&mut app);
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    until(|| start_says(&mut app) == "Clone & Start");
    app.ask(RETURN);
    until(|| app.scene().lines().any(|line| line.starts_with("talk-told ") && line.contains("Cloning charm/gum")));
    new_card(&mut app);
    take(&mut app, "Orbit");
    app.ask("commit Something else");
    std::fs::write(host.0.join("broken"), "").unwrap();
    std::fs::remove_file(host.0.join("gate")).unwrap();
    until(|| app.scene().lines().any(|line| line.starts_with("coming local.gum ") && line.contains(" failed | ")));
    assert_eq!((page_of(&mut app).as_deref(), words(&mut app).as_str()), (Some("Orbit"), "Something else"), "{}", app.scene());
    // What stands on the page goes along to it, behind what was written.
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    until(|| page_of(&mut app).as_deref() == Some("gum") && words(&mut app) == "Read the README⏎⏎Something else");
    assert!(note_of(&mut app).is_some_and(|(how, says)| how == "failed" && says.starts_with("Couldn’t clone it")), "{}", app.scene());
    until(|| !app.scene().contains("\ncoming local.gum "));
}

/// It says so under the bell too. A press there leads to the page it was
/// begun on, with all that was written for it, as its row in the list does.
#[test]
fn the_news_of_a_clone_that_failed_leads_to_its_page() {
    let host = Client::new();
    github(&host, &["charm/gum"]);
    let mut app = orbit(&host);
    chats(&host);
    std::fs::write(host.0.join("gate"), "").unwrap();
    new_card(&mut app);
    take_address(&mut app, "https://github.com/charm/gum", "gum");
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    until(|| start_says(&mut app) == "Clone & Start");
    app.ask(RETURN);
    until(|| app.scene().lines().any(|line| line.starts_with("talk-told ") && line.contains("Cloning charm/gum")));
    app.back_to("local.Orbit");
    see(&mut app, "\npane 1 ");
    std::fs::write(host.0.join("broken"), "").unwrap();
    std::fs::remove_file(host.0.join("gate")).unwrap();
    until(|| app.scene().lines().any(|line| line.starts_with("coming local.gum ") && line.contains(" failed | ")));
    until(|| app.scene().lines().any(|line| line.starts_with("button bell ") && line.ends_with("Notifications 1")));
    assert!(!page_is_there(&mut app), "{}", app.scene());
    app.click("button bell");
    until(|| app.scene().lines().any(|line| line.starts_with("bell-row 0 ") && line.contains("Couldn’t clone gum")));
    app.click("bell-row 0");
    until(|| page_is_there(&mut app) && words(&mut app) == "Read the README");
    assert_eq!(page_of(&mut app).as_deref(), Some("gum"), "{}", app.scene());
    assert!(note_of(&mut app).is_some_and(|(how, says)| how == "failed" && says.starts_with("Couldn’t clone it")), "{}", app.scene());
    assert!(!app.scene().contains("This workspace is gone."), "{}", app.scene());
}

/// What is written on the page of a repository while it is cloned waits for
/// it when the page is put away: on the project's page once that is there,
/// and on the repository's again where nothing came of it.
#[test]
fn what_was_written_while_a_repository_is_cloned_is_there_when_it_came_and_when_it_failed() {
    let host = Client::new();
    github(&host, &["charm/gum", "charm/glow"]);
    let mut app = orbit(&host);
    for (name, comes) in [("gum", true), ("glow", false)] {
        std::fs::write(host.0.join("gate"), "").unwrap();
        new_card(&mut app);
        take_address(&mut app, &format!("https://github.com/charm/{name}"), name);
        pick(&mut app, "agent", "As a Chat");
        until(|| start_says(&mut app) == "Clone");
        app.ask(RETURN);
        see(&mut app, "\nnew-progress page ");
        app.ask(&format!("commit Read {name}"));
        app.ask(ESCAPE);
        until(|| !page_is_there(&mut app));
        if !comes {
            std::fs::write(host.0.join("broken"), "").unwrap();
        }
        std::fs::remove_file(host.0.join("gate")).unwrap();
        if comes {
            until(|| app.row(&format!("local.{name}")).is_some());
            app.click(&format!("project-new local.{name}"));
        } else {
            until(|| app.scene().lines().any(|line| line.starts_with(&format!("coming local.{name} ")) && line.contains(" failed | ")));
            app.click(&format!("coming local.{name}"));
        }
        until(|| page_of(&mut app).as_deref() == Some(name) && words(&mut app) == format!("Read {name}"));
        app.ask(ESCAPE);
        until(|| !page_is_there(&mut app));
    }
}

/// A project of this computer goes to another one by its address. What Git
/// has not got stays here and is said before; a file with a key in it goes
/// along where its tick is set as the folder is trusted. Return may be pressed
/// before that computer said where its projects go: it waits for that.
#[test]
fn what_stayed_behind_goes_along_with_the_yes_to_the_folder() {
    let pair = Pair::new();
    let gate = pair.here.lab().join("places.held");
    std::fs::write(&gate, "").unwrap();
    let mut app = orbit_by(&pair.here, pair.here.command(&["app", "--control"]).env("MOONSHIP_TEST_PLACES_GATE", &gate));
    git(&pair.here, &["remote", "set-url", "origin", "https://github.com/charm/gum.git"]);
    std::fs::write(pair.here.0.join("Orbit/.gitignore"), ".env\n").unwrap();
    std::fs::write(pair.here.0.join("Orbit/.env"), "KEY=apricot\n").unwrap();
    std::fs::write(pair.here.0.join("Orbit/notes.md"), "not committed\n").unwrap();
    github(&pair.there, &["charm/gum"]);
    chats(&pair.there);
    terminal_in(&pair.there, "Lantern", "Far shell");
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.row("studio.Lantern").is_some());
    new_card(&mut app);
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    app.menu_from("chip computer");
    app.choose("studio");
    let here = if cfg!(target_os = "macos") { "This Mac" } else { "this computer" };
    until(|| start_says(&mut app).starts_with("Clone") && note_of(&mut app).is_some_and(|(_, says)| says == format!("1 commit, 2 changed files and .env stay on {here}.")));
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    app.ask(RETURN);
    until(|| start_says(&mut app) == "next Starting…");
    // It says nothing, and is asked once more with the next press.
    std::fs::write(&gate, "none").unwrap();
    until(|| note_of(&mut app).is_some_and(|(_, says)| says == "studio did not answer. Try again."));
    assert!(start_says(&mut app).starts_with("Clone"), "{}", app.scene());
    std::fs::write(&gate, "").unwrap();
    app.ask(RETURN);
    until(|| start_says(&mut app) == "next Starting…");
    std::fs::remove_file(&gate).unwrap();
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

/// A window here whose computers tell where their projects go once the file is
/// gone, on the page of Orbit, which is from GitHub; and studio, with one
/// project, connected.
fn held_back(pair: &Pair) -> (App, std::path::PathBuf) {
    let gate = pair.here.lab().join("places.held");
    std::fs::write(&gate, "").unwrap();
    let mut app = orbit_by(&pair.here, pair.here.command(&["app", "--control"]).env("MOONSHIP_TEST_PLACES_GATE", &gate));
    git(&pair.here, &["remote", "set-url", "origin", "https://github.com/charm/gum.git"]);
    github(&pair.there, &["charm/gum"]);
    chats(&pair.there);
    terminal_in(&pair.there, "Lantern", "Far shell");
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.row("studio.Lantern").is_some());
    app.click("project-new local.Orbit");
    until(|| page_of(&mut app).as_deref() == Some("Orbit"));
    (app, gate)
}

/// A new project waits for that as a clone does: its name will do, and is not
/// asked for again.
#[test]
fn a_new_project_waits_for_the_computer_that_has_not_said_where_it_goes() {
    let pair = Pair::new();
    let (mut app, gate) = held_back(&pair);
    let before = listed(&pair.there);
    pick(&mut app, "agent", "As a Chat");
    app.click("new-kind new");
    until(|| kind(&mut app) == "new" && start_says(&mut app) == "next Name It");
    app.ask("commit Kite");
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app) == "Create");
    assert_eq!(note_of(&mut app), Some(("plain".into(), "A new folder, empty, with Git.".into())), "{}", app.scene());
    app.click("button start");
    until(|| start_says(&mut app) == "next Creating…");
    assert_eq!(listed(&pair.there), before);
    std::fs::remove_file(&gate).unwrap();
    until(|| note_of(&mut app) == Some(("plain".into(), "Made just now, empty, with Git.".into())));
    until(|| app.row("studio.Kite").is_some());
    assert_eq!(listed(&pair.there), before + 1);
}

/// What that computer tells may be that it has the repository already: no
/// second one is cloned for a press that did not know, and the page says so.
#[test]
fn a_press_that_waited_clones_nothing_that_is_there_already() {
    let pair = Pair::new();
    let (mut app, gate) = held_back(&pair);
    git_at(&pair.there, &pair.there.0, &["clone", "-q", "https://github.com/charm/gum", "mine"]);
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app).starts_with("Clone"));
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    app.ask(RETURN);
    until(|| start_says(&mut app) == "next Starting…");
    std::fs::remove_file(&gate).unwrap();
    until(|| start_says(&mut app) != "next Starting…");
    assert_eq!((start_says(&mut app).as_str(), note_of(&mut app)), ("next Switch to It", Some(("plain".into(), "You have it on studio.".into()))), "{}", app.scene());
    assert_eq!(words(&mut app), "Read the README");
    assert!(!pair.there.0.join("gum").exists());
}

/// Whoever writes on is not through: what is half-written does not start, and
/// waits for the next press.
#[test]
fn a_press_that_waits_is_taken_back_by_whoever_writes_on() {
    let pair = Pair::new();
    let (mut app, gate) = held_back(&pair);
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app).starts_with("Clone"));
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    app.ask(RETURN);
    until(|| start_says(&mut app) == "next Starting…");
    app.ask("commit  and th");
    std::fs::remove_file(&gate).unwrap();
    until(|| start_says(&mut app) != "next Starting…");
    std::thread::sleep(std::time::Duration::from_millis(700));
    assert_eq!((start_says(&mut app).as_str(), words(&mut app).as_str()), ("Clone & Start", "Read the README and th"), "{}", app.scene());
    app.ask("commit en the license");
    app.ask(RETURN);
    until(|| app.scene().lines().any(|line| line.starts_with("talk-") && line.contains("Read the README and then the license")));
}

/// The page goes to the window of the project that is chosen on it while its
/// press waits: its button is for the next press there.
#[test]
fn a_page_that_goes_to_another_window_leaves_the_press_that_waits() {
    use super::own_window::{open, project, within};
    let pair = Pair::new();
    let (mut app, gate) = held_back(&pair);
    app.menu_from("chip computer");
    app.choose("studio");
    until(|| start_says(&mut app).starts_with("Clone"));
    pick(&mut app, "agent", "As a Chat");
    app.ask("commit Read the README");
    app.ask(RETURN);
    until(|| start_says(&mut app) == "next Starting…");
    let lantern = open(&mut app, &project(&pair.there, "Lantern"));
    take(&mut app, "Lantern");
    within(&mut app, lantern, |app| {
        until(|| page_is_there(app) && words(app) == "Read the README");
        until(|| start_says(app) == "Start");
    });
    assert!(!page_is_there(&mut app), "{}", app.scene());
    std::fs::remove_file(&gate).unwrap();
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

/// Work without a project begins on a computer: that is its name, which opens
/// all of them, with a press and with the keys, and never the list of
/// projects. A folder is opened on the computer that is chosen, without
/// asking which.
#[test]
fn work_without_a_project_begins_on_the_computer_that_is_its_name() {
    let pair = Pair::new();
    terminal_in(&pair.there, "Lantern", "Far shell");
    let mut app = orbit(&pair.here);
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.row("studio.Lantern").is_some());
    app.ask("command 350");
    until(|| kind(&mut app) == "none");
    assert!(app.menu_from("chip computer").iter().any(|row| row.starts_with("studio")), "{}", app.scene());
    app.choose("studio");
    let name = |app: &mut App| app.scene().lines().find_map(|line| line.strip_prefix("chip computer ")).and_then(|line| line.rsplit(' ').next()).unwrap_or_default().to_owned();
    until(|| kind(&mut app) == "none" && name(&mut app) == "studio");
    // Letters with the keys on it are words, and Return opens the menu.
    let on_it = |app: &mut App| app.scene().lines().any(|line| line.starts_with("chip computer ") && line.contains(" focus "));
    for _ in 0..12 {
        if on_it(&mut app) {
            break;
        }
        app.ask("key down 30 0 09 09 09");
    }
    assert!(on_it(&mut app), "{}", app.scene());
    app.ask(RETURN);
    see(&mut app, "\nmenu-from ");
    // The menu goes as something is written.
    app.ask("commit Sort them");
    until(|| !app.scene().contains("\nmenu shown "));
    assert_eq!((words(&mut app).as_str(), app.scene().contains("\nnew-list page ")), ("Sort them", false), "{}", app.scene());
    // A new project stays on that computer, and so does the folder that is
    // there already.
    app.click("new-kind new");
    until(|| kind(&mut app) == "new" && name(&mut app) == "studio");
    app.click("new-under 0");
    see(&mut app, "\nfolders studio ");
}

/// One's own repositories come through GitHub's own program: where a computer
/// has none, the list says that in the place of a sign-in.
#[test]
fn a_computer_without_githubs_program_says_so_where_the_sign_in_would_be() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    open_list(&mut app);
    press_row(&mut app, "Clone Repository…");
    // On a Mac Homebrew has it, and it is looked for there.
    let has = ["/usr/bin/gh", "/opt/homebrew/bin/gh", "/usr/local/bin/gh"].iter().any(|at| std::path::Path::new(at).exists());
    see(&mut app, "\nnew-list-none page ");
    let says = app.scene().lines().find(|line| line.starts_with("new-list-none page ")).unwrap().to_owned();
    assert_eq!(says.contains("Paste a repository’s address. Install GitHub CLI (gh) on This "), !has, "{says}");
    assert_eq!(list_rows(&mut app).contains(&"Sign In to GitHub…".to_owned()), has, "{}", app.scene());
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
