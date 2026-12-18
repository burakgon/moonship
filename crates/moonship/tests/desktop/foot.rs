//! The bar at the bottom of the window: Computers and Settings where the
//! Sidebar's foot had them, and after the Sidebar's edge what the plan of
//! each profile of the computer in front has left. Stand-ins tell it.
use super::*;
use crate::made_up::{agent, claude};

/// Claude Code as the window asks it what its plan has left: `USED` of its
/// week, as the profile's environment says, and a line in `plans-asked`
/// each time it is asked.
const PLAN: &str = r#"#!/bin/sh
echo "${USED-none}" >> "$HOME/plans-asked"
resets=$(/bin/date -u -v+2d '+%Y-%m-%dT06:00:00+00:00')
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}' ;;
    *'"get_usage"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"five_hour":null,"limits":[{"kind":"weekly_all","group":"weekly","percent":'"$USED"',"resets_at":"'"$resets"'","scope":null,"is_active":true},{"kind":"weekly_scoped","group":"weekly","percent":41,"resets_at":"'"$resets"'","scope":{"model":{"display_name":"Opus"}},"is_active":false}]}}}}' ;;
  esac
done
"#;

/// A profile of Claude Code whose plan has `used` of its week used.
fn plan(home: &Client, id: &str, name: &str, used: u32) -> String {
    format!("[claude@{id}]\nname = {name}\nprogram = {}\nenvironment = USED={used}\n\n", home.0.join("plan").display())
}

/// Claude Code and Codex on `home`, these profiles, and a Terminal in
/// Orbit.
fn computer(home: &Client, profiles: &str) {
    claude(&home.0);
    agent(&home.0, "codex");
    install_in(home, "plan", PLAN);
    std::fs::create_dir_all(home.0.join("config")).unwrap();
    std::fs::write(home.0.join("config/profiles"), profiles).unwrap();
    terminal_in(home, "Orbit", "Shell");
}

/// Work with most left, Low under a quarter, Out with nothing, and Gone,
/// whose folder is not there: signed out.
fn four(home: &Client) -> String {
    let gone = format!("[claude@gone]\nname = Gone\nhome = ~/.claude-gone\nprogram = {}\n", home.0.join("plan").display());
    plan(home, "work", "Work", 19) + &plan(home, "low", "Low", 88) + &plan(home, "out", "Out", 100) + &gone
}

/// A window of this computer, 1280 by 800, the key window as `key` says.
fn window(host: &Client, key: bool) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && app.scene().contains("\npane 1 "));
    if key {
        app.ask("focus in");
    }
    app
}

/// The chips, as the seam says them: their names, rects and words.
fn chips(app: &mut App) -> Vec<(String, [i32; 4], String)> {
    app.scene()
        .lines()
        .filter_map(|line| line.strip_prefix("foot-plan "))
        .map(|line| {
            let words: Vec<&str> = line.splitn(6, ' ').collect();
            let rect = [1, 2, 3, 4].map(|at| words[at].parse().unwrap());
            (words[0].to_owned(), rect, words[5].to_owned())
        })
        .collect()
}

/// The rect of the bar, `foot`, or of its last chip, `foot-more`: lines
/// that name no one thing.
fn rect(scene: &str, kind: &str) -> [i32; 4] {
    let line = scene.lines().find_map(|line| line.strip_prefix(kind)?.strip_prefix(' ')).unwrap_or_else(|| panic!("no {kind} in:\n{scene}"));
    let words: Vec<i32> = line.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    [words[0], words[1], words[2], words[3]]
}

/// How often a plan was asked what it has left.
fn asked(home: &Client) -> usize {
    std::fs::read_to_string(home.0.join("plans-asked")).unwrap_or_default().lines().count()
}

/// The tip under the pointer at the middle of `rect`.
fn tip_of(app: &mut App, [x, y, w, h]: [i32; 4]) -> String {
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    app.ask("tip").trim().strip_prefix("ok").unwrap_or_default().trim().replace("\\n", "\n")
}

#[test]
fn the_bar_says_what_each_plan_has_left_in_its_tone_and_a_press_opens_the_agents_card() {
    let host = Client::new();
    computer(&host, &four(&host));
    let mut app = window(&host, true);
    until(|| chips(&mut app).len() == 3);
    let chips = chips(&mut app);
    let said: Vec<(&str, &str)> = chips.iter().map(|(id, _, words)| (id.as_str(), words.as_str())).collect();
    // In the list's order; the signed out one has none, and neither have
    // the stand-ins of the agents as installed, which tell nothing of it.
    assert_eq!(said, [("local.claude@work", "plain Work 81%"), ("local.claude@low", "waiting Low 12%"), ("local.claude@out", "failed Out 0%")]);
    let scene = app.scene();
    // One line along the bottom, 30 points high; the buttons on it where
    // the Sidebar's foot had them, the chips 12 points after its edge.
    let foot = rect(&scene, "foot");
    assert_eq!(foot, [0, 1600 - 60, 2560, 60]);
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    assert!(scene.contains(" Computers\n") && scene.contains(" Settings\n"), "{scene}");
    assert_eq!((computers[1], computers[3], settings[1], settings[2], settings[3]), (1544, 52, 1544, 52, 52));
    assert!(computers[2] > 300, "{scene}");
    // The work's card begins at the Sidebar's edge, and ends above the bar
    // as far from it as it was from the window's edge.
    let card = rect_of(&scene, "card window ");
    assert_eq!(chips[0].1[0] + 14, card[0] + 24, "{scene}");
    assert_eq!(card[1] + card[3], foot[1] - 12, "{scene}");
    // Under the pointer, the row of the start card in words.
    assert_eq!(tip_of(&mut app, chips[0].1), "Claude Code · Work: Week 81% left · Opus week 59% left");
    // Where the row says when it resets, so does the tip: under a quarter.
    let tip = tip_of(&mut app, chips[1].1);
    assert!(tip.starts_with("Claude Code · Low: Week 12% left · resets ") && tip.ends_with(" · Opus week 59% left"), "{tip}");
    assert!(tip_of(&mut app, chips[2].1).starts_with("Claude Code · Out: Week used up · resets "));
    assert_eq!(tip_of(&mut app, computers), "Connect computers and phones");
    // A press opens the Agents card.
    app.click("foot-plan local.claude@low");
    see(&mut app, "\nagents card ");
}

#[test]
fn only_the_key_window_asks_and_not_again_before_what_it_has_is_five_minutes_old() {
    let host = Client::new();
    computer(&host, &plan(&host, "work", "Work", 19));
    let mut app = window(&host, false);
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(asked(&host), 0);
    assert!(chips(&mut app).is_empty());
    app.ask("focus in");
    until(|| chips(&mut app).len() == 1);
    assert_eq!(asked(&host), 1);
    // Away and back: what it has is new enough.
    app.ask("focus out");
    app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(asked(&host), 1);
}

#[test]
fn with_the_bar_off_the_sidebars_foot_is_as_it_was_and_nothing_is_asked() {
    let host = Client::new();
    computer(&host, &four(&host));
    std::fs::write(host.0.join("config/settings"), "bar = off\n").unwrap();
    let mut app = window(&host, true);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let scene = app.scene();
    assert!(!scene.contains("\nfoot") && asked(&host) == 0, "{scene}");
    // As in 0.25: on the Sidebar's own foot, 24 points above the window's
    // edge, and the cards down to that edge.
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    assert_eq!((computers[1] + computers[3] / 2, settings[1] + settings[3] / 2, settings[2]), (1600 - 48, 1600 - 48, 60));
    let card = rect_of(&scene, "card window ");
    assert_eq!(card[1] + card[3], 1600 - 12, "{scene}");
    // Turned on, it is there at once, and asks.
    std::fs::write(host.0.join("config/settings"), "bar = on\n").unwrap();
    until(|| chips(&mut app).len() == 3);
    assert_eq!(rect_of(&app.scene(), "button settings ")[1], 1544);
}

#[test]
fn with_the_sidebar_hidden_the_buttons_stay_at_the_bars_start_and_a_narrow_window_folds_the_chips() {
    let host = Client::new();
    let five = four(&host) + &plan(&host, "team", "Team", 52) + &plan(&host, "spare", "Spare", 70);
    computer(&host, &five);
    let mut app = window(&host, true);
    until(|| chips(&mut app).len() == 5);
    app.click("button sidebar");
    until(|| !app.scene().contains("\nedge sidebar "));
    let scene = app.scene();
    let (computers, settings) = (rect_of(&scene, "button computers "), rect_of(&scene, "button settings "));
    // Each a square on the bar, Computers its sign alone, with its tip.
    assert_eq!((computers, settings), ([30, 1544, 52, 52], [90, 1544, 52, 52]));
    assert_eq!(tip_of(&mut app, computers), "Connect computers and phones");
    assert_eq!(chips(&mut app)[0].1[0] + 14, settings[0] + settings[2] + 24);
    // Too narrow for all: those with most left go into the last chip
    // first, which tells of each, and opens the Agents card.
    app.click("button sidebar");
    see(&mut app, "\nedge sidebar ");
    app.ask("resize 640 560");
    see(&mut app, "\nfoot-more ");
    let standing: Vec<String> = chips(&mut app).into_iter().map(|(id, ..)| id).collect();
    assert!(["out", "low"].iter().all(|id| standing.contains(&format!("local.claude@{id}"))) && !standing.contains(&"local.claude@work".to_owned()), "{standing:?}");
    let more = rect(&app.scene(), "foot-more");
    assert!(more[0] + more[2] - 14 <= 1280 - 24, "{}", app.scene());
    let folded = app.scene().lines().find_map(|line| line.strip_prefix("foot-more ")).unwrap().rsplit(' ').next().unwrap().to_owned();
    assert_eq!(folded, format!("+{}", 5 - standing.len()));
    let tip = tip_of(&mut app, more);
    assert!(tip.lines().count() == 5 - standing.len() && tip.lines().any(|line| line.starts_with("Claude Code · Work: Week 81% left")), "{tip}");
    app.click("foot-more");
    see(&mut app, "\nagents card ");
    // Under 520 points, none at all; the buttons stay.
    app.ask("resize 500 560");
    until(|| !app.scene().contains("\nfoot-plan ") && !app.scene().contains("\nfoot-more "));
    assert!(app.scene().contains("\nbutton settings "));
}

#[test]
fn a_computer_brought_in_front_shows_its_plans_in_place_of_those_of_the_one_before() {
    let pair = Pair::new();
    computer(&pair.here, &plan(&pair.here, "work", "Work", 19));
    computer(&pair.there, &plan(&pair.there, "lab", "Lab", 88));
    let mut app = window(&pair.here, true);
    until(|| app.row("studio.Orbit").is_some());
    let shown = |app: &mut App| chips(app).into_iter().map(|(id, _, words)| format!("{id} {words}")).collect::<Vec<_>>();
    until(|| shown(&mut app) == ["local.claude@work plain Work 81%"]);
    app.click("workspace studio.Orbit");
    see(&mut app, "active-computer studio ");
    until(|| shown(&mut app) == ["studio.claude@lab waiting Lab 12%"]);
    app.click("workspace local.Orbit");
    see(&mut app, "active-computer local ");
    until(|| shown(&mut app) == ["local.claude@work plain Work 81%"]);
    // Each was asked once: back within five minutes, what was read stands.
    assert_eq!((asked(&pair.here), asked(&pair.there)), (1, 1));
}

#[test]
fn another_computer_in_front_shows_its_own_plans_and_one_of_before_none() {
    let pair = Pair::new();
    computer(&pair.there, &plan(&pair.there, "work", "Work", 19));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("focus in");
    until(|| chips(&mut app).len() == 1);
    assert_eq!(chips(&mut app)[0].0, "studio.claude@work");
    assert_eq!(asked(&pair.there), 1);
    drop(app);

    let pair = Pair::earlier("0.24");
    computer(&pair.there, &plan(&pair.there, "work", "Work", 19));
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.ask("focus in");
    std::thread::sleep(std::time::Duration::from_millis(800));
    // Its bar, with no chips; it was asked nothing of profiles or plans.
    let scene = app.scene();
    assert!(scene.contains("\nfoot ") && !scene.contains("\nfoot-plan ") && !scene.contains("\nfoot-more "), "{scene}");
    assert!(!pair.here.0.join("asked-of-earlier").exists() && asked(&pair.there) == 0);
}
