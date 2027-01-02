//! Drive the native window through the same pointer and keyboard path as a user.
use super::*;

#[path = "agents_page.rs"]
mod agents_page;
#[path = "agent_picker.rs"]
mod agent_picker;
#[path = "along.rs"]
mod along;
#[path = "another_login.rs"]
mod another_login;
#[path = "attention.rs"]
mod attention;
#[path = "carried.rs"]
mod carried;
#[path = "carrying_on.rs"]
mod carrying_on;
#[path = "chat_failures.rs"]
mod chat_failures;
#[path = "crossing.rs"]
mod crossing;
#[path = "cut_off.rs"]
mod cut_off;
#[path = "chat_reading.rs"]
mod chat_reading;
#[path = "beginning.rs"]
mod beginning;
#[path = "behind.rs"]
mod behind;
#[path = "bell.rs"]
mod bell;
#[path = "by_ear.rs"]
mod by_ear;
#[path = "by_keyboard.rs"]
mod by_keyboard;
#[path = "closing.rs"]
mod closing;
#[path = "code_blocks.rs"]
mod code_blocks;
#[path = "computers.rs"]
mod computers;
#[path = "computers_card.rs"]
mod computers_card;
#[path = "conversations.rs"]
mod conversations;
#[path = "starting.rs"]
mod starting;
#[path = "drawings.rs"]
mod drawings;
#[path = "drawn.rs"]
mod drawn;
#[path = "dropping.rs"]
mod dropping;
#[path = "earlier.rs"]
mod earlier;
#[path = "editing.rs"]
mod editing;
#[path = "failed_action.rs"]
mod failed_action;
#[path = "field.rs"]
mod field;
#[path = "foot.rs"]
mod foot;
#[path = "going_back.rs"]
mod going_back;
#[path = "handing.rs"]
mod handing;
#[path = "going_over.rs"]
mod going_over;
#[path = "heard_by.rs"]
mod heard_by;
#[path = "keeper_by_chance.rs"]
mod keeper_by_chance;
#[path = "keeper_ended.rs"]
mod keeper_ended;
#[path = "keys.rs"]
mod keys;
#[path = "light.rs"]
mod light;
#[path = "links.rs"]
mod links;
#[path = "wanted.rs"]
mod wanted;
#[path = "mcp_servers.rs"]
mod mcp_servers;
#[path = "same_place.rs"]
mod same_place;
#[path = "setting_up.rs"]
mod setting_up;
#[path = "setting_up_pictures.rs"]
mod setting_up_pictures;
#[path = "sleeping.rs"]
mod sleeping;
#[path = "snapping.rs"]
mod snapping;
#[path = "goes_with.rs"]
mod goes_with;
#[path = "sleeping_pictures.rs"]
mod sleeping_pictures;
#[path = "list.rs"]
mod list;
#[path = "list_pictures.rs"]
mod list_pictures;
#[path = "mcp_everywhere.rs"]
mod mcp_everywhere;
#[path = "mcp_page.rs"]
mod mcp_page;
#[path = "menus.rs"]
mod menus;
#[path = "named_files.rs"]
mod named_files;
#[path = "over_chat.rs"]
mod over_chat;
#[path = "named_rows.rs"]
mod named_rows;
#[path = "new_work_page.rs"]
mod new_work_page;
#[path = "new_work_pictures.rs"]
mod new_work_pictures;
#[path = "one_press.rs"]
mod one_press;
#[path = "one_press_pictures.rs"]
mod one_press_pictures;
#[path = "onward.rs"]
mod onward;
#[path = "recents.rs"]
mod recents;
#[path = "row_drops.rs"]
mod row_drops;
#[path = "stands.rs"]
mod stands;
#[path = "opening.rs"]
mod opening;
#[path = "over_settings.rs"]
mod over_settings;
#[path = "own_window.rs"]
mod own_window;
#[path = "pages.rs"]
mod pages;
#[path = "pages_elsewhere.rs"]
mod pages_elsewhere;
#[path = "page_profiles.rs"]
mod page_profiles;
#[path = "ports.rs"]
mod ports;
#[path = "page_keys.rs"]
mod page_keys;
#[path = "parity.rs"]
mod parity;
#[path = "placing.rs"]
mod placing;
#[path = "plan_notes.rs"]
mod plan_notes;
#[path = "projects_page.rs"]
mod projects_page;
#[path = "reading.rs"]
mod reading;
#[path = "read_aloud.rs"]
mod read_aloud;
#[path = "readable.rs"]
mod readable;
#[path = "chat_pulls.rs"]
mod chat_pulls;
#[path = "chat_pictures.rs"]
mod chat_pictures;
#[path = "pull_page.rs"]
mod pull_page;
#[path = "repositories.rs"]
mod repositories;
#[path = "repositories_pictures.rs"]
mod repositories_pictures;
#[path = "resuming.rs"]
mod resuming;
#[path = "return_to_work.rs"]
mod return_to_work;
#[path = "said.rs"]
mod said;
#[path = "said_into.rs"]
mod said_into;
#[path = "said_elsewhere.rs"]
mod said_elsewhere;
#[path = "said_to_cards.rs"]
mod said_to_cards;
#[path = "said_pictures.rs"]
mod said_pictures;
#[path = "search.rs"]
mod search;
#[path = "scheduling.rs"]
mod scheduling;
#[path = "secrets.rs"]
mod secrets;
#[path = "waits.rs"]
mod waits;
#[path = "helpers_ask.rs"]
mod helpers_ask;
#[path = "send_key.rs"]
mod send_key;
#[path = "server_asks.rs"]
mod server_asks;
#[path = "servers.rs"]
mod servers;
#[path = "shipping.rs"]
mod shipping;
#[path = "network_asks.rs"]
mod network_asks;
#[path = "network_page.rs"]
#[cfg(debug_assertions)]
mod network_page;
#[path = "network_pictures.rs"]
#[cfg(debug_assertions)]
mod network_pictures;
#[path = "new_tab.rs"]
mod new_tab;
#[path = "tabs.rs"]
mod tabs;
#[path = "usage_card.rs"]
mod usage_card;
#[path = "talking.rs"]
mod talking;
pub(crate) use talking::Followed;
#[path = "telling.rs"]
mod telling;
#[path = "temp.rs"]
mod temp;
#[path = "text_size.rs"]
mod text_size;
#[path = "turn_files.rs"]
mod turn_files;
#[path = "turning.rs"]
mod turning;
#[cfg(target_os = "linux")]
#[path = "unread.rs"]
mod unread;
#[path = "unread_projects.rs"]
mod unread_projects;
#[path = "updated.rs"]
mod updated;
#[path = "updates_page.rs"]
mod updates_page;
#[path = "upkeep.rs"]
mod upkeep;
#[path = "versions.rs"]
mod versions;
mod accounts_elsewhere;
mod agents_updates;
mod agents_updates_pictures;
#[path = "window_buttons.rs"]
mod window_buttons;
#[path = "welcome.rs"]
mod welcome;
#[path = "what_ran.rs"]
mod what_ran;

/// The rectangle of the card of a list in front, as the scene tells it.
#[track_caller]
fn list_card(app: &mut App) -> [i32; 4] {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("picker card ")).unwrap_or_else(|| panic!("no list in\n{scene}"));
    let mut numbers = line.split(' ').map(|n| n.parse().unwrap());
    std::array::from_fn(|_| numbers.next().unwrap())
}

/// Whether the window's own ground shows outside the two lower corners of
/// the card everything is worked on in, where `part` of it is drawn over:
/// read from a frame, in the gap under the card and in the corner.
fn corners_are_round(app: &mut App, host: &Client, [x, y, width, height]: [i32; 4]) -> [bool; 2] {
    app.still();
    let frame = host.0.join("corners.png");
    app.ask(&format!("frame {}", frame.display()));
    let (wide, _, pixels) = ::desktop::png::read(&frame).unwrap();
    let at = |x: i32, y: i32| {
        let at = (y as usize * wide + x as usize) * 4;
        pixels[at..at + 4].to_vec()
    };
    let bottom = y + height;
    assert_ne!(at(x + width / 2, bottom - 4), at(x + width / 2, bottom + 6), "the card and the window look the same");
    [(x, -6), (x + width - 1, 6)].map(|(edge, out)| at(edge, bottom - 1) == at(edge + out, bottom + 6))
}

/// How tall Search's card `width` wide is with its field and its row of
/// tabs over `rows`, or over the window's empty state, three rows high,
/// that says there are none: its width, 620 points, tells its scale. It has
/// no foot.
fn list_height(width: i32, rows: usize, heads: usize) -> i32 {
    let scale = f64::from(width) / 620.;
    let px = |n: f64| (n * scale).round() as i32;
    let list = if rows == 0 { px(36.) + px(72.) } else { rows as i32 * px(36.) + heads as i32 * px(26.) };
    px(54.) + px(40.) + 2 * px(8.) + list
}

fn first_workspace(list: &str) -> &str {
    list.split_once("\"workspaces\":[{\"id\":\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

/// The project the page for new work stands on, if that is in front.
fn page_of(app: &mut App) -> Option<String> {
    let scene = app.scene();
    let on = scene.lines().find_map(|line| line.strip_prefix("chip project ")).filter(|_| scene.contains("\nnew-workspace page "))?;
    Some(on.splitn(5, ' ').nth(4).unwrap_or_default().to_owned())
}

/// What the button of that page says it does; before it "next " where that is
/// what has to be done first.
#[track_caller]
fn start_says(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("button start ")).unwrap_or_else(|| panic!("no page: {scene}"));
    let says = line.splitn(5, ' ').nth(4).unwrap_or_default();
    says.strip_prefix("focus ").unwrap_or(says).to_owned()
}

/// What is written on that page.
#[track_caller]
fn page_words(app: &mut App) -> String {
    let scene = app.scene();
    let field = scene.lines().find_map(|line| line.strip_prefix("new-words field ")).unwrap_or_else(|| panic!("no page: {scene}"));
    field.split_once(" text ").unwrap().1.to_owned()
}

/// Takes out the list of a narrow window: its Search, which is the same
/// whatever is in front, as it is drawn then.
#[track_caller]
fn list_heading(host: &Client, app: &mut App) -> Vec<u8> {
    app.click("button sidebar");
    heading_drawn(host, app)
}

/// The same of the list as it is out.
#[track_caller]
fn heading_drawn(host: &Client, app: &mut App) -> Vec<u8> {
    let frame = host.0.join("list.png");
    see(app, "\nbutton search ");
    let [x, y, width, height] = rect_of(&app.scene(), "button search ").map(|side| side as usize);
    app.ask(&format!("frame {}", frame.display()));
    let (wide, _, rgba) = ::desktop::png::read(&frame).unwrap();
    (y..y + height).flat_map(|y| rgba[(y * wide + x) * 4..][..width * 4].to_vec()).collect()
}

fn terminal_in(host: &Client, folder: &str, title: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let output = host.command(&["open", "--", "cat"]).current_dir(path).output().unwrap();
    assert!(output.status.success());
    let id = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    host.ok(&["rename", &id, title]);
    id
}

/// An agent in a tab of its folder, that says what it does and, at each line
/// typed to it, the next: a Status, a word for it and a title.
fn agent_in(host: &Client, folder: &str, says: &[(&str, &str, &str)]) -> String {
    agent_after(host, folder, says, "read x")
}

/// The same, whose next comes after what this waits for.
fn agent_after(host: &Client, folder: &str, says: &[(&str, &str, &str)], waits: &str) -> String {
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let base64 = |text: &str| {
        let out = Command::new("/bin/sh").args(["-c", "printf %s \"$1\" | base64", "sh", text]).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let lines = says.iter().map(|(state, word, title)| format!(r"printf '\033]0;{title}\007\033]7501;state={state}:app=codex:msg={}\007'", base64(word)));
    let script = lines.collect::<Vec<_>>().join(&format!("; {waits}; ")) + "; read x";
    let output = host.command(&["open", "--tab", "--", "sh", "-c", &script]).current_dir(path).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// The row of an agent in the list, after its place: its state, whether it
/// is in front, since when, its name and what it says.
fn agent_row(app: &mut App, name: &str) -> Option<String> {
    let scene = app.scene();
    let line = scene.lines().find_map(|line| line.strip_prefix("agent ")?.strip_prefix(name)?.strip_prefix(' '))?;
    Some(line.splitn(5, ' ').nth(4).unwrap().to_owned())
}

#[track_caller]
fn agent_reads(app: &mut App, name: &str, wanted: &str) {
    let deadline = patience();
    while agent_row(app, name).as_deref() != Some(wanted) {
        assert!(std::time::Instant::now() < deadline, "{name} is no {wanted:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

// Terminal rows wrap at the active window's width. Check the actual
// directory instead of looking for part of an absolute path on one row.
fn assert_terminal_folder(host: &Client, id: &str, folder: &str) {
    let receipt = host.0.join("working-directory");
    let _ = std::fs::remove_file(&receipt);
    host.ok(&["write", id, "pwd -P > \"$HOME/working-directory\"\r"]);
    until(|| std::fs::read_to_string(&receipt).is_ok_and(|s| s.ends_with('\n')));
    let actual = std::fs::read_to_string(receipt).unwrap();
    assert_eq!(
        std::path::Path::new(actual.trim_end()),
        host.0.join(folder).canonicalize().unwrap()
    );
}

/// Puts a program there whole, over the one that is there: a window or its
/// computer may look for it, or run it, at any moment.
fn install_in(home: &Client, relative: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let (path, made) = (home.0.join(relative), home.0.join(format!("{relative}.made")));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&made, script).unwrap();
    std::fs::set_permissions(&made, std::fs::Permissions::from_mode(0o700)).unwrap();
    crate::stand_ins::ready_to_run(&made);
    std::fs::rename(&made, &path).unwrap();
}

/// A Git project with an origin on GitHub, and a Terminal in it. The gh the
/// host finds is a stand-in that knows nothing: no test asks GitHub.
fn github_fixture(host: &Client) {
    let dir = host.0.join("Orbit");
    std::fs::create_dir_all(&dir).unwrap();
    for args in [
        &["init", "-b", "main"][..],
        &["remote", "add", "origin", "https://github.com/team/Orbit.git"],
    ] {
        let result = Command::new("git")
            .args(args)
            .current_dir(&dir)
            .env("HOME", &host.0)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(result.status.success(), "{result:?}");
    }
    install_in(host, "gh", "#!/bin/sh\nexit 1\n");
    // Start the host with the stand-in first, even on a machine with a
    // system gh.
    let out = host
        .command(&["open", "--", "cat"])
        .current_dir(dir)
        .env("PATH", format!("{}:/usr/bin:/bin", host.0.display()))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
}

const FOLDER_WINDOW: &str = if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in File Manager" };

/// Presses the key of Find on this system, or the same with Shift, which is
/// nobody's: on Linux also as its menus would show a Mac's.
fn press_find(app: &mut App, shift: bool) {
    const SHIFT: usize = 1 << 17;
    const CONTROL: usize = 1 << 18;
    const OPTION: usize = 1 << 19;
    const COMMAND: usize = 1 << 20;
    let held: &[usize] = match (shift, cfg!(target_os = "linux")) {
        (false, false) => &[COMMAND],
        (false, true) => &[CONTROL | SHIFT],
        (true, false) => &[COMMAND | SHIFT],
        (true, true) => &[COMMAND | SHIFT, CONTROL | SHIFT | OPTION],
    };
    for held in held {
        for kind in ["down", "up"] {
            app.ask(&format!("key {kind} 3 {held:x} 66 66 46"));
        }
    }
}

/// Another Terminal of a project, behind the one in front.
fn another(host: &Client, title: &str) -> String {
    let front = host.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("focus ").map(str::to_owned));
    let id = terminal_in(host, "Orbit", title);
    if let Some(front) = front {
        host.ok(&["focus", &front]);
    }
    id
}

/// Two Terminals in one project, the first one in front, and a file open
/// over it with words that are not saved.
fn with_a_draft(host: &Client) -> App {
    github_fixture(host);
    std::fs::write(host.0.join("Orbit/notes.txt"), "Kept\n").unwrap();
    host.ok(&["focus", "1"]);
    another(host, "Server");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1460 840");
    see(&mut app, "\ntab 2 ");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "file-line 1 ");
    app.ask("commit Draft ");
    see(&mut app, "files-lines 1 1 2 true");
    app
}

/// The draft is as it was left, in front or in its tab.
#[track_caller]
fn keeps_the_draft(host: &Client, app: &mut App) {
    app.click("file-tab notes.txt");
    see(app, "files-lines ");
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim(), "ok Draft Kept\\n");
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/notes.txt")).unwrap(), "Kept\n");
}

#[test]
fn a_folder_still_opens_after_the_last_terminal_of_another_computer_was_closed() {
    let pair = Pair::new();
    let terminal = terminal_in(&pair.there, "Orbit", "Notes");
    std::fs::create_dir(pair.there.0.join("Atlas")).unwrap();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1240 700");
    until(|| app.row("studio.Orbit").is_some() && app.scene().contains("\npane 1 "));
    pair.there.ok(&["close", &terminal]);
    until(|| !app.scene().contains("\npane ") && app.row("studio.Orbit").is_some());
    // The page stands where nothing is shown; a folder opened from the list
    // is what it is on, and a project once its button is pressed, which
    // opens a shell there where no agent is chosen.
    see(&mut app, "new-workspace page ");
    app.click("open-folder studio");
    see(&mut app, "folders studio ");
    app.ask("commit Atlas");
    app.pick("Atlas");
    until(|| app.scene().lines().any(|line| line.starts_with("folders studio ") && line.ends_with("/Atlas")));
    app.click("button pick-done");
    until(|| page_of(&mut app).as_deref() == Some("Atlas") && start_says(&mut app) == "Add & Start");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(app.row("studio.Atlas").is_none() && !app.scene().contains("\npane ") && !pair.there.ok(&["layout"]).contains("tab "), "{}", app.scene());
    app.click("button start");
    until(|| app.row("studio.Atlas").is_some_and(|row| row.front && row.terminal == "2") && app.scene().contains("\npane 2 "));
    assert_terminal_folder(&pair.there, "2", "Atlas");
    assert!(!pair.here.ok(&["layout"]).contains("tab "));
}

#[test]
fn a_start_after_everything_was_closed_opens_nothing_and_leads_to_the_work_there_was() {
    let host = Client::new();
    let id = terminal_in(&host, "Orbit", "Closed");
    host.ok(&["close", &id]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1100 680");
    until(|| app.row("local.Orbit").is_some());
    // Long enough for a shell that nobody asked for to appear.
    std::thread::sleep(std::time::Duration::from_millis(400));
    let scene = app.scene();
    assert!(!scene.contains("\npane ") && !host.ok(&["layout"]).contains("tab "), "{scene}");
    // The page stands where nothing is shown, on the only project, also
    // where there is no room for the list beside the work. With nothing
    // behind it, Escape leaves it there; so does a folder not chosen.
    for size in ["1100 680", "389 620"] {
        app.ask(&format!("resize {size}"));
        until(|| app.scene().lines().any(|line| line.starts_with("chip project ") && line.ends_with(" Orbit")));
        send_key(&mut app, 0x35, 0);
        starting::take(&mut app, "Open Folder…");
        see(&mut app, "folders local ");
        send_key(&mut app, 0x35, 0);
        until(|| !app.scene().contains("folders local "));
        assert!(app.scene().lines().any(|line| line.starts_with("chip project ") && line.ends_with(" Orbit")), "{}", app.scene());
    }
    assert!(app.row("local.Orbit").is_none(), "{}", app.scene());
    // So does its row in the list, and a shell opens once it is asked for.
    app.click("button sidebar");
    app.click("workspace local.Orbit");
    until(|| app.row("local.Orbit").is_none() && page_of(&mut app).as_deref() == Some("Orbit"));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!app.scene().contains("\npane ") && !host.ok(&["layout"]).contains("tab "), "{}", app.scene());
    app.click("button sidebar");
    app.menu_of("workspace local.Orbit");
    app.choose("New Tab");
    see(&mut app, "\npane 2 ");
    assert_terminal_folder(&host, "2", "Orbit");
    assert_eq!(host.ok(&["projects", "list"]).matches("\"project\":").count(), 1);
}

