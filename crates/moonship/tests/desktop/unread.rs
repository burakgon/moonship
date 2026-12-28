//! Conversations marked as unread, and rows no rule marks as Done.
use super::closing::{press_offer, toasts};
use super::list::{chosen, git, press_with_command, two_workspaces};
use super::onward::talk;
use super::own_window::main_window;
use super::*;

const UNREAD: &str = "command 311";

fn at(items: &[String], item: &str) -> usize {
    items.iter().position(|it| it == item).unwrap_or_else(|| panic!("no {item} in {items:?}"))
}

/// Marked by its key it is unread under the eyes of who marked it, as an
/// answer nobody read is, and read once they open it again. Its row's menu
/// says which way it goes.
#[test]
fn one_marked_as_unread_waits_until_it_is_opened_again() {
    let host = Client::new();
    let (first, second) = (talk(&host, "Atlas", "First look"), talk(&host, "Orbit", "Second look"));
    let mut app = main_window(&host, &second);
    let (one, two) = (format!("local.{first}"), format!("local.{second}"));
    agent_reads(&mut app, &two, "quiet front now Second look | Ready");
    app.ask(UNREAD);
    agent_reads(&mut app, &two, "done front now Second look | Ready");
    // Every other window and every phone is told so by its computer.
    until(|| host.ok(&["layout"]).contains(&format!("unseen {second}\n")));
    app.still();
    agent_reads(&mut app, &two, "done front now Second look | Ready");
    assert!(toasts(&mut app).is_empty(), "{}", app.scene());
    app.click(&format!("agent {one}"));
    see(&mut app, &format!("\npane {first} "));
    app.still();
    agent_reads(&mut app, &two, "done back now Second look | Ready");
    app.click(&format!("agent {two}"));
    agent_reads(&mut app, &two, "quiet front now Second look | Ready");
    until(|| !host.ok(&["layout"]).contains("unseen "));
    // A press on its row opens it too while it is in front.
    app.ask(UNREAD);
    agent_reads(&mut app, &two, "done front now Second look | Ready");
    app.click(&format!("agent {two}"));
    agent_reads(&mut app, &two, "quiet front now Second look | Ready");
    // By the menu of its row, and back.
    let menu = app.menu_of(&format!("agent {one}"));
    assert_eq!(at(&menu, "Mark as Unread"), at(&menu, "Mark as Done") + 1, "{menu:?}");
    app.choose("Mark as Unread");
    agent_reads(&mut app, &one, "done back now First look | Ready");
    assert!(app.menu_of(&format!("agent {one}")).contains(&"Mark as Read".to_owned()));
    app.choose("Mark as Read");
    agent_reads(&mut app, &one, "quiet back now First look | Ready");
    // One that asks says that: there is no such item, and the key says why.
    host.ok(&["write", &second, "\r"]);
    agent_reads(&mut app, &two, "waiting front now Second look | Which port?");
    assert!(!app.menu_of(&format!("agent {two}")).iter().any(|item| item.contains("read")), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    app.ask(UNREAD);
    until(|| toasts(&mut app).iter().any(|toast| toast.starts_with("Only a conversation at rest can be marked as unread.")));
}

/// Several at once, one of another computer among them, and one of the
/// several of a branch, whose menu has nothing else of its branch's.
#[test]
fn several_are_marked_as_unread_together_and_one_of_a_branch_by_itself() {
    let pair = Pair::new();
    let (first, there) = (talk(&pair.here, "Orbit", "First look"), talk(&pair.there, "Comet", "Look there"));
    git(&pair.here, "Orbit", &["init", "-q", "-b", "main"]);
    git(&pair.here, "Orbit", &["commit", "-q", "--allow-empty", "-m", "First"]);
    git(&pair.here, "Orbit", &["worktree", "add", "-q", "-b", "Flaky", "../Flaky"]);
    pair.here.ok(&["projects", "add", pair.here.0.join("Flaky").to_str().unwrap()]);
    let (left, right) = (talk(&pair.here, "Flaky", "Left one"), talk(&pair.here, "Flaky", "Right one"));
    let mut app = main_window(&pair.here, &first);
    let (one, other) = (format!("local.{first}"), format!("studio.{there}"));
    agent_reads(&mut app, &other, "quiet back now Look there | Ready");
    for (row, all) in [(&one, "1"), (&other, "2")] {
        press_with_command(&mut app, &format!("agent {row}"));
        until(|| chosen(&mut app).as_deref() == Some(all));
    }
    app.click("button list-chosen-more");
    until(|| app.menu().first().is_some_and(|item| item == "Mark 2 Rows as Unread"));
    app.choose("Mark 2 Rows as Unread");
    agent_reads(&mut app, &other, "done back now Look there | Ready");
    agent_reads(&mut app, &one, "done front now First look | Ready");
    until(|| pair.there.ok(&["layout"]).contains(&format!("unseen {there}\n")));
    assert!(chosen(&mut app).is_none(), "{}", app.scene());
    let row = format!("agent local.{left}");
    let menu = app.menu_of(&row);
    assert!(menu.contains(&"Mark as Unread".to_owned()) && !menu.contains(&"Mark as Done".to_owned()), "{menu:?}");
    app.choose("Mark as Unread");
    until(|| agent_row(&mut app, &format!("local.{left}")).is_some_and(|row| row.starts_with("done ")));
    assert!(agent_row(&mut app, &format!("local.{right}")).is_some_and(|row| row.starts_with("quiet ")), "{}", app.scene());
}

/// The row of a branch, which its merged pull request marks as Done, has a
/// tick in its menu that keeps it from that, and Undo. The row of a
/// conversation has none while no rule could mark it.
#[test]
fn a_row_that_stays_until_its_person_is_done_with_it_has_a_tick_in_its_menu() {
    const KEPT: &str = "Never Mark as Done by Itself";
    let host = Client::new();
    two_workspaces(&host);
    let talks = talk(&host, "Atlas", "First look");
    let mut app = main_window(&host, &talks);
    until(|| app.row("local.Search").is_some());
    let ticked = |app: &mut App, row: &str| {
        app.menu_of(row);
        let scene = app.scene();
        send_key(app, 0x35, 0);
        until(|| !app.scene().contains("\nmenu shown "));
        scene.lines().find(|line| line.starts_with("menu-row ") && line.ends_with(KEPT)).map(|line| line.contains(" ticked "))
    };
    assert_eq!(ticked(&mut app, &format!("agent local.{talks}")), None, "{}", app.scene());
    let row = "workspace local.Search";
    until(|| ticked(&mut app, row) == Some(false));
    app.menu_of(row);
    app.choose(KEPT);
    until(|| toasts(&mut app) == ["Only you mark Search as Done | Undo"]);
    until(|| host.ok(&["list", "rows"]).contains(r#""kept":[""#));
    until(|| ticked(&mut app, row) == Some(true));
    press_offer(&mut app);
    until(|| !host.ok(&["list", "rows"]).contains("kept"));
    until(|| ticked(&mut app, row) == Some(false));
    // A press on the tick takes it away as well.
    for kept in [true, false] {
        app.menu_of(row);
        app.choose(KEPT);
        until(|| ticked(&mut app, row) == Some(kept));
    }
}

/// The chat of a conversation that is out of the list says so over its field
/// while its agent rests, with the way back.
#[test]
fn a_chat_put_away_says_so_over_its_field_and_brings_its_row_back() {
    let host = Client::new();
    let id = talking::play(&host, talking::DONE);
    let mut app = talking::open(&host);
    let row = format!("local.{id}");
    see(&mut app, "\ntalk-text i5 ");
    until(|| agent_row(&mut app, &row).is_some());
    let says = |app: &mut App| {
        let scene = app.scene();
        let words = scene.lines().find(|line| line.starts_with("talk-notice ") && line.contains(" put-away | ")).map(|line| line.split_once(" | ").unwrap().1.to_owned());
        let button = scene.lines().find_map(|line| line.strip_prefix("talk-dock bring-back ")).map(|line| line.splitn(5, ' ').nth(4).unwrap().to_owned());
        words.zip(button)
    };
    assert_eq!(says(&mut app), None);
    host.ok(&["list", "done", &id, "merged"]);
    until(|| says(&mut app) == Some(("Done when its pull request was merged".into(), "Mark as Not Done".into())));
    app.click("talk-dock bring-back");
    until(|| says(&mut app).is_none() && agent_row(&mut app, &row).is_some());
    assert_eq!(toasts(&mut app).len(), 1, "{}", app.scene());
    host.ok(&["list", "snooze", &id, "+86400"]);
    until(|| says(&mut app).is_some_and(|(words, button)| words.starts_with("Snoozed until Tomorrow ") && button == "Bring Back Now"));
    app.click("talk-dock bring-back");
    until(|| says(&mut app).is_none() && !host.ok(&["list", "rows"]).contains("snoozed"));
}
