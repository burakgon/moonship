//! Moonship on every connected computer is brought up to date with one press:
//! at the head of their list, in the Sidebar, in Search and on the command
//! line. Each computer is a home of its own, and what each comes to on the
//! way is held there by a file.
use super::accounts_elsewhere::furnish;
use super::agents_updates::{all_offered, goes_so, hold, in_all, let_go};
use super::computers_card::{line, saved, says};
use super::own_window::{open, project, within};
use super::placing::{earlier, leads, left, program, reaches, servers, window};
use super::versions::{codex, guarded, open_page};
use super::*;
use std::time::{Duration, Instant};

const VERSION: &str = version!();

/// This computer, and others with the number of a Terminal in each that has a
/// program at work.
pub(super) struct Several {
    pub(super) here: Client,
    there: Vec<(&'static str, Client, String)>,
}

impl Several {
    /// These are connected, and each has an older Moonship.
    pub(super) fn behind(names: &[&'static str]) -> Self {
        let here = Client::new();
        let there = names.iter().map(|name| {
            let there = Client::new();
            leads(&here.0.join(format!("ssh-{name}")), &there, "Linux x86_64");
            let id = earlier(&there);
            (*name, there, id)
        });
        let lab = Self { there: there.collect(), here };
        // Each is reached by its name.
        let ssh = r#"host=""; seen=""
for word; do [ -n "$seen" ] && [ -z "$host" ] && host="$word"; [ "$word" = -- ] && seen=1; done
exec "HERE/ssh-${host#*@}" "$@""#;
        program(&lab.here.0.join("ssh"), &ssh.replace("HERE", lab.here.0.to_str().unwrap()));
        servers(&lab.here);
        lab.here.ok(&["open", "--", "cat"]);
        for name in names {
            lab.here.ok(&["bridge", "add", name, &format!("ada@{name}")]);
            assert_eq!(lab.run(&["bridge", "connect", name]).0, Some(0));
        }
        lab
    }

    /// The same, and each serves this one as `version` did.
    pub(super) fn earlier(names: &[&'static str], version: &str) -> Self {
        let lab = Self::behind(names);
        let ([ask, tell], bin) = (Pair::as_of(version), env!("CARGO_BIN_EXE_moonship"));
        for name in names {
            let there = lab.there(name).0.join(".local/lib/moonship/bin/moonship");
            program(&there, &format!("[ \"$1\" = --version ] && echo Moonship {version}.0 && exit\n[ \"$1 $2\" = \"bridge serve\" ] || exec '{bin}' \"$@\"\n{ask}'{bin}' \"$@\"{tell}"));
            assert_eq!(lab.run(&["bridge", "reconnect", name]).0, Some(0));
        }
        lab
    }

    /// A command here: how it ended, and what it said, line by line.
    fn run(&self, args: &[&str]) -> (Option<i32>, Vec<String>, String) {
        let out = reaches(&self.here, args).output().unwrap();
        (out.status.code(), String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect(), String::from_utf8(out.stderr).unwrap())
    }

    pub(super) fn there(&self, name: &str) -> &Client {
        &self.there.iter().find(|(other, ..)| *other == name).unwrap().1
    }

    /// Whether this file is on that computer, which makes its way another.
    pub(super) fn has(&self, name: &str, file: &str, is: bool) {
        let file = self.there(name).0.join(file);
        if is { std::fs::write(file, "").unwrap() } else { std::fs::remove_file(file).unwrap() }
    }

    /// Which Moonship that computer has.
    fn version(&self, name: &str) -> String {
        let there = self.there(name);
        let out = Command::new(there.0.join(".local/bin/moonship")).arg("--version").env("HOME", &there.0).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().trim_start_matches("Moonship ").to_owned()
    }

    /// The program that was at work there before goes on in its Terminal.
    fn goes_on(&self, name: &str) {
        let (_, there, id) = self.there.iter().find(|(other, ..)| *other == name).unwrap();
        there.ok(&["write", id, "yes\r"]);
        until(|| there.ok(&["read", id]).contains("still here: yes"));
    }
}

/// The Agents page updates an older Moonship where it says what that leaves
/// out, tells it there to the end, and has its agents then, with no other
/// press.
#[test]
fn the_agents_page_updates_an_older_moonship_where_it_leaves_it_out() {
    // Of a version that opens a Terminal for each update.
    let lab = Several::earlier(&["studio"], "0.42");
    for home in [&lab.here, lab.there("studio")] {
        codex(&home.0, "0.178.0", "0.179.0");
        hold(home, "codex");
    }
    let mut app = App::launch(guarded(&mut reaches(&lab.here, &["app", "--control"])));
    app.ask("resize 1280 800");
    see(&mut app, "\npane ");
    open_page(&mut app);
    all_offered(&mut app, "Update 1 Agent");
    app.click("button agents-update-all local");
    see(&mut app, " | studio has an older Moonship and is left out.\n");
    lab.has("studio", "holds", true);
    app.click("button agents-update-moonship studio");
    see(&mut app, " | Moonship on studio · Installing… ");
    assert!(!app.scene().contains("\nbutton agents-update-moonship "), "{}", app.scene());
    // It is told to its end, also once the agents here are through.
    let_go(&lab.here, "codex");
    until(|| in_all(&mut app).starts_with("updated | Codex is updated to 0.179.0 on "));
    see(&mut app, " | Moonship on studio · Installing… ");
    lab.has("studio", "holds", false);
    until(|| !app.scene().contains("\nagents-going-note "));
    assert_eq!(lab.version("studio"), VERSION);
    // Its agents are among those that one press updates, on the page.
    all_offered(&mut app, "Update 1 Agent on studio");
    app.click("button agents-update-all local");
    goes_so(&mut app, "studio.codex", "turns | Codex | 0.178.0 → 0.179.0 | Updating to 0.179.0…");
    let_go(lab.there("studio"), "codex");
    until(|| in_all(&mut app).starts_with("updated | Codex is updated to 0.179.0 on studio | "));
}

/// So does the line that says which accounts a computer lacks, where those
/// can go there only after that; and then it leads to them.
#[test]
fn the_line_of_the_accounts_that_a_computer_lacks_updates_its_moonship_first() {
    let lab = Several::earlier(&["studio"], "0.42");
    let personal = "[claude]\nname = Personal\n";
    furnish(&lab.here, &format!("{personal}\n[claude@work]\nname = Work\nhome = ~/.claude-work\n"), &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example")]);
    furnish(lab.there("studio"), personal, &[(".claude", "alex@example.com")]);
    let mut app = App::launch(guarded(&mut reaches(&lab.here, &["app", "--control"])));
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\npane ");
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, " is not on studio. Update Moonship there first.\n");
    lab.has("studio", "holds", true);
    app.click("button agents-elsewhere-add-them");
    see(&mut app, " | Moonship on studio · Installing… ");
    let button = line(&mut app, "button agents-elsewhere-add-them");
    assert!(button.contains(" dim") && button.ends_with(" | Update Moonship"), "{button}");
    lab.has("studio", "holds", false);
    see(&mut app, " | Add It…\n");
    until(|| !app.scene().contains("\nagents-going-note "));
    assert_eq!(lab.version("studio"), VERSION);
}

/// What the Sidebar's line about the others says, once it says that.
#[track_caller]
pub(super) fn tells(app: &mut App, words: &str) {
    let wanted = format!(" {words}");
    let deadline = patience();
    loop {
        let scene = app.scene();
        let line = scene.lines().find(|line| line.starts_with("button others ")).unwrap_or_default();
        if line.splitn(7, ' ').nth(6).is_some_and(|said| format!(" {said}") == wanted) {
            return;
        }
        assert!(Instant::now() < deadline, "the Sidebar never said {words:?}, but {line:?}: {scene}");
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// It says nothing of them.
#[track_caller]
fn tells_nothing(app: &mut App) {
    let scene = app.scene();
    assert!(!scene.contains("\nbutton others "), "{scene}");
}

/// The words on the button of a computer's row.
fn button(app: &mut App, name: &str) -> String {
    line(app, &format!("computers-button {name}")).splitn(7, ' ').nth(6).unwrap_or_default().to_owned()
}

#[test]
fn one_press_over_the_list_updates_every_connected_computer_that_has_an_older_moonship() {
    let lab = Several::behind(&["attic", "box", "studio"]);
    // One that is not connected is none of them.
    lab.here.ok(&["bridge", "add", "barn", "ada@barn"]);
    let mut app = window(&lab.here);
    app.ask("computers");
    says(&mut app, "computers-update-all", "Update 3 Computers");
    for (name, ..) in &lab.there {
        assert_eq!(button(&mut app, name), "Update");
        lab.has(name, "holds", true);
    }
    app.click("computers-update-all");
    // Each row tells its own way, and nothing offers them once more.
    for (name, ..) in &lab.there {
        says(&mut app, &format!("computers-row {name}"), "Installing… ");
        assert_eq!(button(&mut app, name), "Cancel");
    }
    tells(&mut app, "Updating 1 of 3 computers…");
    // The button stays where it was, so that no other comes under the
    // pointer that pressed it, and a second press does nothing.
    let stays = |app: &mut App, words: &str| {
        let all = line(app, "computers-update-all");
        assert!(all.ends_with(&format!(" dim {words}")), "{all}");
    };
    stays(&mut app, "Updating 1 of 3…");
    app.click("computers-update-all");
    assert_eq!(button(&mut app, "box"), "Cancel");
    // It goes on with the page closed, and a press on what tells of it opens
    // that again.
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("computers card "));
    lab.has("box", "holds", false);
    tells(&mut app, "Updating 2 of 3 computers…");
    app.click("button others");
    says(&mut app, "computers-row box", "online | box | Online · ada@box");
    stays(&mut app, "Updating 2 of 3…");
    lab.has("attic", "holds", false);
    lab.has("studio", "holds", false);
    tells(&mut app, "3 computers are updated");
    for (name, ..) in &lab.there {
        says(&mut app, &format!("computers-row {name}"), &format!("online | {name} | Online · ada@{name}"));
        assert_eq!(button(&mut app, name), "Disconnect");
        assert_eq!((lab.version(name), left(lab.there(name))), (VERSION.to_owned(), ["moonship", "moonship-0.5.0"].map(str::to_owned).to_vec()));
        lab.goes_on(name);
    }
    until(|| !app.scene().contains("\ncomputers-update-all "));
    // It goes by itself, and nothing was done to the one that is away.
    until(|| !app.scene().contains("\nbutton others "));
    assert!(saved(&lab.here).contains("barn\tada@barn\toffline"), "{}", saved(&lab.here));
}

#[test]
fn one_behind_has_its_update_on_its_row_and_the_sidebar_names_it() {
    let lab = Several::behind(&["studio"]);
    terminal_in(&lab.here, "Orbit", "Shell");
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update studio · {VERSION}"));
    // A window that holds one project has no part in that.
    let own = open(&mut app, &project(&lab.here, "Orbit"));
    std::thread::sleep(Duration::from_millis(4000));
    within(&mut app, own, tells_nothing);
    app.ask("computers");
    says(&mut app, "computers-row studio", "Online · Moonship 0.5.0 · ada@studio");
    assert_eq!(button(&mut app, "studio"), "Update");
    assert!(!app.scene().contains("\ncomputers-update-all "), "{}", app.scene());
    lab.has("studio", "holds", true);
    app.click("computers-button studio");
    tells(&mut app, "Updating studio…");
    lab.has("studio", "holds", false);
    tells(&mut app, "studio is updated");
    until(|| !app.scene().contains("\nbutton others "));
    assert_eq!(lab.version("studio"), VERSION);
}

#[test]
fn one_that_was_not_updated_says_why_on_its_row_and_the_others_are() {
    let lab = Several::behind(&["attic", "box", "studio"]);
    let full = lab.there("box").0.join("bin/gzip");
    program(&full, "head -c 10\necho gzip: write error: No space left on device >&2\nexit 1");
    let mut app = window(&lab.here);
    // From where the person is, with no page open.
    tells(&mut app, &format!("Update 3 Computers · {VERSION}"));
    app.click("button others");
    tells(&mut app, "box was not updated");
    // No notice says it once more.
    assert!(!app.scene().contains("\ntoast "), "{}", app.scene());
    assert_eq!(["attic", "box", "studio"].map(|name| lab.version(name)), [VERSION, "0.5.0", VERSION]);
    // It leads to the row that says why, with the way to try it again.
    app.click("button others");
    says(&mut app, "computers-row box", " marked | box | There is no room for Moonship on box. It needs 60 MB.");
    assert_eq!(button(&mut app, "box"), "Try Again");
    assert!(!app.scene().contains("\ncomputers-update-all "), "{}", app.scene());
    std::fs::remove_file(full).unwrap();
    app.click("computers-button box");
    tells(&mut app, "box is updated");
    assert_eq!(lab.version("box"), VERSION);
    lab.goes_on("box");
}

/// The Moonship that was there stays until the new one is whole: a way that
/// breaks, and a window that ends on the way, leave no half of it.
#[test]
fn a_way_that_breaks_midway_leaves_the_moonship_that_was_there() {
    let lab = Several::behind(&["attic", "studio"]);
    lab.has("attic", "cut", true);
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update 2 Computers · {VERSION}"));
    app.click("button others");
    tells(&mut app, "attic was not updated");
    assert_eq!((lab.version("attic"), left(lab.there("attic"))), ("0.5.0".to_owned(), vec!["moonship".to_owned()]));
    assert_eq!(lab.version("studio"), VERSION);
    app.click("button others");
    let broke = "The connection to attic broke on the way. The Moonship that was there goes on.";
    says(&mut app, "computers-row attic", broke);
    // With the Sidebar put away and no page open a notice says it.
    lab.has("attic", "holds", true);
    app.click("computers-button attic");
    says(&mut app, "computers-row attic", "Installing… ");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("computers card "));
    app.click("button sidebar");
    lab.has("attic", "holds", false);
    let noticed = |app: &mut App| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains(broke));
    until(|| noticed(&mut app));
    app.click("button sidebar");
    tells(&mut app, "attic was not updated");
    // The window ends while it is on the way once more.
    lab.has("attic", "cut", false);
    lab.has("attic", "holds", true);
    app.click("button others");
    app.click("computers-button attic");
    says(&mut app, "computers-row attic", "Installing… ");
    until(|| left(lab.there("attic")) != ["moonship"]);
    drop(app);
    lab.has("attic", "holds", false);
    until(|| left(lab.there("attic")) == ["moonship"]);
    assert_eq!(lab.version("attic"), "0.5.0");
    lab.goes_on("attic");
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update attic · {VERSION}"));
    app.click("button others");
    tells(&mut app, "attic is updated");
    assert_eq!(lab.version("attic"), VERSION);
}

#[test]
fn four_go_at_once_and_the_others_wait_for_their_turn() {
    let names = ["attic", "barn", "box", "loft", "studio"];
    let lab = Several::behind(&names);
    names.iter().for_each(|name| lab.has(name, "holds", true));
    let mut app = window(&lab.here);
    app.ask("computers");
    says(&mut app, "computers-update-all", "Update 5 Computers");
    app.click("computers-update-all");
    let stands = |app: &mut App, words: &str| names.into_iter().filter(|name| line(app, &format!("computers-row {name}")).contains(words)).collect::<Vec<_>>();
    until(|| stands(&mut app, "Installing… ").len() == 4);
    let waits = stands(&mut app, "Waits for its turn");
    assert_eq!(waits.len(), 1, "{}", app.scene());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(stands(&mut app, "Waits for its turn"), waits);
    // The last row may stand under the card's edge, where a press is one beside it.
    if waits[0] == names[4] {
        let [x, y, w, h] = rect_of(&app.scene(), "computers-row attic ");
        app.ask(&format!("wheel {} {} -40", x + w / 2, y + h / 2));
        let edge = |app: &mut App| rect_of(&app.scene(), "computers-button studio ")[1];
        let mut before = 0;
        until(|| {
            std::thread::sleep(Duration::from_millis(80));
            let now = edge(&mut app);
            std::mem::replace(&mut before, now) == now
        });
    }
    // One that waits has not begun: it is stopped at once, and stays as it was.
    app.click(&format!("computers-button {}", waits[0]));
    says(&mut app, &format!("computers-row {}", waits[0]), "online");
    tells(&mut app, "Updating 1 of 4 computers…");
    app.click(&format!("computers-button {}", waits[0]));
    says(&mut app, &format!("computers-row {}", waits[0]), "Waits for its turn");
    let first = names.into_iter().find(|name| *name != waits[0]).unwrap();
    lab.has(first, "holds", false);
    says(&mut app, &format!("computers-row {}", waits[0]), "Installing… ");
    names.into_iter().filter(|name| *name != first).for_each(|name| lab.has(name, "holds", false));
    tells(&mut app, "5 computers are updated");
    assert!(names.iter().all(|name| lab.version(name) == VERSION));
}

#[test]
fn cancel_leaves_a_computer_connected_with_the_moonship_that_it_has() {
    let lab = Several::behind(&["studio"]);
    lab.has("studio", "holds", true);
    let mut app = window(&lab.here);
    app.ask("computers");
    says(&mut app, "computers-row studio", "Online · Moonship 0.5.0 · ada@studio");
    app.click("computers-button studio");
    says(&mut app, "computers-row studio", "Installing… ");
    let link = || std::fs::read_dir(lab.here.0.join("r")).unwrap().flatten().map(|file| file.path()).filter(|file| file.extension().is_some_and(|end| end == "lock") && file.file_name().unwrap().to_string_lossy().starts_with('b')).map(|lock| std::fs::read_to_string(lock).unwrap()).collect::<Vec<_>>();
    let before = link();
    app.click("computers-button studio");
    // Neither away for a moment nor failed.
    says(&mut app, "computers-row studio", "online | studio | Online · Moonship 0.5.0 · ada@studio");
    assert_eq!(button(&mut app, "studio"), "Update");
    std::thread::sleep(Duration::from_millis(1200));
    assert!(saved(&lab.here).contains("studio\tada@studio\tonline"), "{}", saved(&lab.here));
    assert_eq!(link(), before, "it is the very link");
    until(|| left(lab.there("studio")) == ["moonship"]);
    assert_eq!(lab.version("studio"), "0.5.0");
    // Disconnect disconnects it all the same while it is updated.
    app.click("computers-button studio");
    says(&mut app, "computers-row studio", "Installing… ");
    app.click("computers-more studio");
    app.choose("Disconnect");
    says(&mut app, "computers-row studio", "offline | studio | ");
    assert_eq!(lab.version("studio"), "0.5.0");
}

#[test]
fn what_is_put_away_in_the_sidebar_is_not_offered_again_for_this_version() {
    let lab = Several::behind(&["attic", "studio"]);
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update 2 Computers · {VERSION}"));
    app.click("button others-away");
    until(|| !app.scene().contains("\nbutton others "));
    // Nor at the next start; the list of them has it still.
    drop(app);
    let mut app = window(&lab.here);
    app.ask("computers");
    says(&mut app, "computers-update-all", "Update 2 Computers");
    std::thread::sleep(Duration::from_millis(4500));
    tells_nothing(&mut app);
    drop(app);
    // The next version offers it anew.
    std::fs::write(lab.here.0.join("state/computers-put-away"), "0.1.0").unwrap();
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update 2 Computers · {VERSION}"));
}

/// One that is away is not counted, and is as soon as it is back.
#[test]
fn a_computer_that_connects_later_is_offered_then() {
    let lab = Several::behind(&["attic", "studio"]);
    lab.has("attic", "away", true);
    assert_eq!(lab.run(&["bridge", "disconnect", "attic"]).0, Some(0));
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update studio · {VERSION}"));
    lab.has("attic", "away", false);
    app.ask("computers");
    app.click("computers-button attic");
    tells(&mut app, &format!("Update 2 Computers · {VERSION}"));
    // It says nothing of one that goes.
    app.click("computers-more attic");
    app.choose("Disconnect");
    tells(&mut app, &format!("Update studio · {VERSION}"));
}

#[test]
fn search_offers_the_same_press() {
    let lab = Several::behind(&["attic", "studio"]);
    let mut app = window(&lab.here);
    app.ask("computers");
    says(&mut app, "computers-update-all", "Update 2 Computers");
    app.ask("command 57");
    app.ask("commit update 2 comp");
    app.pick("Update 2 Computers");
    tells(&mut app, "2 computers are updated");
    assert_eq!(["attic", "studio"].map(|name| lab.version(name)), [VERSION, VERSION]);
}

#[test]
fn the_command_line_updates_every_connected_one_and_says_how_each_goes() {
    let lab = Several::behind(&["attic", "box", "studio"]);
    lab.here.ok(&["bridge", "add", "barn", "ada@barn"]);
    let full = lab.there("box").0.join("bin/gzip");
    program(&full, "head -c 10\necho gzip: write error: No space left on device >&2\nexit 1");
    let (code, mut said, refused) = lab.run(&["bridge", "install", "--all"]);
    said.sort();
    let goes = |name: &str| [format!("{name}: connecting…"), format!("{name}: has Moonship {VERSION}"), format!("{name}: installing…"), format!("{name}: looking…")];
    let wanted: Vec<String> = goes("attic").into_iter().chain(["box: installing…".to_owned(), "box: looking…".to_owned()]).chain(goes("studio")).collect();
    assert_eq!(said, wanted, "{refused}");
    assert_eq!(refused, "barn is not connected and is left out.\nbox: There is no room for Moonship on box. It needs 60 MB.\nmoonship: One computer was not updated.\n");
    assert_eq!(code, Some(1));
    std::fs::remove_file(full).unwrap();
    let (code, said, refused) = lab.run(&["bridge", "install", "--all"]);
    assert_eq!((code, said.last().unwrap().as_str()), (Some(0), format!("box: has Moonship {VERSION}").as_str()), "{refused}");
    // Once more there is nothing to do.
    let (code, said, _) = lab.run(&["bridge", "install", "--all"]);
    assert_eq!((code, said), (Some(0), vec![format!("No connected computer has a Moonship older than {VERSION}.")]));
}

/// Only a person puts Moonship on another computer: a program in a Terminal,
/// as an agent is one, is refused both words.
#[test]
fn a_program_in_a_terminal_puts_moonship_nowhere() {
    let lab = Several::behind(&["studio"]);
    let bin = env!("CARGO_BIN_EXE_moonship");
    for what in ["studio", "--all"] {
        let id = lab.here.ok(&["open", "--", "sh", "-c", &format!("'{bin}' bridge install {what}; echo \"ends $?\"; cat")]).trim().to_owned();
        until(|| lab.here.ok(&["read", &id]).contains("ends 1"));
        // A Terminal breaks a line wherever it ends.
        let whole = |words: &str| words.split_whitespace().collect::<String>();
        let said = lab.here.ok(&["read", &id]);
        assert!(whole(&said).contains(&whole("so nothing there can put Moonship on another computer, or update it there.")), "{said}");
    }
    assert_eq!(lab.version("studio"), "0.5.0");
}

/// Who types in a Terminal over there goes on typing: the next link is there
/// before the one in use goes, and its Core gives way with nothing lost.
#[test]
fn what_is_typed_there_while_its_moonship_is_updated_arrives() {
    let lab = Several::behind(&["studio"]);
    let there = lab.there("studio");
    let id = there.ok(&["open", "--", "sh", "-c", "stty raw -echo; echo ready; exec cat > \"$HOME/typed\""]).trim().to_owned();
    until(|| there.ok(&["read", &id]).contains("ready"));
    let mut app = window(&lab.here);
    tells(&mut app, &format!("Update studio · {VERSION}"));
    // It is called as the folder these tests were built in.
    let row = app.scene().lines().find_map(|line| line.strip_prefix("workspace studio.")?.split(' ').next().map(str::to_owned)).unwrap();
    app.click(&format!("workspace studio.{row}"));
    see(&mut app, "active-computer studio ");
    app.click(&format!("tab {id}"));
    see(&mut app, &format!("\npane {id} "));
    // A new connection takes its time, as over a real way.
    lab.has("studio", "far", true);
    app.click("button others");
    // Word after word, until a while after it is through.
    let (mut typed, mut over) = (Vec::new(), None);
    while over.is_none_or(|over: Instant| over.elapsed() < Duration::from_millis(1500)) {
        typed.push(Instant::now());
        app.ask(&format!("commit {:04} ", typed.len()));
        std::thread::sleep(Duration::from_millis(10));
        if over.is_none() && app.scene().contains(" studio is updated\n") {
            over = Some(Instant::now());
        }
        assert!(typed.len() < 6000, "{}", app.scene());
    }
    let last = format!("{:04} ", typed.len());
    let read = || std::fs::read_to_string(there.0.join("typed")).unwrap();
    until(|| read().ends_with(&last));
    let came = read();
    let lost: Vec<usize> = (1..=typed.len()).filter(|n| !came.contains(&format!("{n:04} "))).collect();
    let spans = lost.iter().map(|n| (typed[*n - 1] - typed[0]).as_millis()).collect::<Vec<_>>();
    eprintln!("typed {} words in {} ms, lost {}: {spans:?}", typed.len(), typed[0].elapsed().as_millis(), lost.len());
    assert!(lost.is_empty(), "of {} words these were lost: {lost:?}", typed.len());
    assert_eq!(lab.version("studio"), VERSION);
}

/// The same by a command, and the next try comes to its end.
#[test]
fn a_way_that_breaks_under_a_command_leaves_what_was_there_and_the_next_try_ends_well() {
    let lab = Several::behind(&["studio"]);
    lab.has("studio", "cut", true);
    let (code, _, why) = lab.run(&["bridge", "install", "--all"]);
    assert_eq!((code, lab.version("studio"), left(lab.there("studio"))), (Some(1), "0.5.0".to_owned(), vec!["moonship".to_owned()]), "{why}");
    lab.has("studio", "cut", false);
    let (code, _, why) = lab.run(&["bridge", "install", "--all"]);
    assert_eq!((code, lab.version("studio")), (Some(0), VERSION.to_owned()), "{why}");
    lab.goes_on("studio");
}
