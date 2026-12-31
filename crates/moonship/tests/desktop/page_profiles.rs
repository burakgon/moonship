//! The profile a page is in, from the button over it: another one in one
//! press, those of the person's own browsers among them, and which agents may
//! use each. What an agent has of it is asked as agents ask, in their own
//! Terminals.
use super::pages::pages;
use super::pages_elsewhere::Agent;
use super::*;

/// Presses the button of the profile that the first page is in: its row key,
/// and what the menu has.
fn press_profile(app: &mut App) -> (String, Vec<String>) {
    let key = pages(app).remove(0).0;
    let menu = app.menu_from(&format!("button {key}.page-profile"));
    (key, menu)
}

/// The profile the first page is in, by its id.
fn profile(app: &mut App) -> String {
    let scene = app.scene();
    scene.lines().find_map(|line| line.strip_prefix("browser-page ")?.split_once(" profile=")?.1.split(' ').next()).unwrap_or_default().to_owned()
}

/// Waits for what the window says at its corner, and presses what it offers,
/// at its end.
#[track_caller]
fn press_offer(app: &mut App, says: &str, offers: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("toast 0 ") && line.ends_with(&format!(" {says} | {offers}"))));
    let [x, y, width, height] = rect_of(&app.scene(), "toast 0 ");
    app.ask(&format!("click {} {}", x + width - 60, y + height / 2));
}

/// A page goes from profile to profile in its place. The agent that opened it
/// goes on with it by its number, and has it no more in one that is the
/// person's alone: it reads no title and no address then, and hears where it
/// can work. The window offers to let it in, and it goes on.
#[test]
fn a_page_goes_into_another_profile_with_one_press_and_an_agent_has_it_where_that_is_open_to_it() {
    let host = Client::new();
    let agent = Agent::of(&host, "Orbit");
    host.ok(&["write", &agent.id, "printf '\\033]7501;state=idle:app=claude\\033\\\\'\r"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Orbit").is_some());
    // The Core says which agent asks: the window answers this one itself.
    until(|| agent.browser("profiles").0);
    let (number, _) = agent.opens("http://localhost:3000/flights");
    until(|| pages(&mut app).len() == 1);
    app.click("tab-browser strip");
    until(|| profile(&mut app) == "default");

    let (key, menu) = press_profile(&mut app);
    assert_eq!(menu[..4], ["Default", "Private", "New Profile", "Browser Profiles…"], "{menu:?}");
    app.choose("Private");
    until(|| profile(&mut app) == "private");
    press_profile(&mut app);
    app.choose("New Profile");
    until(|| profile(&mut app).starts_with('p') && profile(&mut app) != "private");
    until(|| app.scene().lines().any(|line| line.starts_with("toast 0 ") && line.ends_with(" The page is in New Profile now. | Name It")));
    let own = profile(&mut app);
    assert_eq!(pages(&mut app).remove(0).0, key);
    // That offer goes as the page goes on.
    press_profile(&mut app);
    app.choose("Private");
    until(|| profile(&mut app) == "private");
    assert!(!app.scene().contains("Name It"), "{}", app.scene());
    press_profile(&mut app);
    app.choose("New Profile");
    until(|| profile(&mut app) == own);
    assert_eq!(agent.told(&format!("text {number}")).split(' ').nth(1), Some("text"));

    press_profile(&mut app);
    app.choose("Only You");
    until(|| !agent.browser(&format!("text {number}")).0);
    let why = agent.refused(&format!("text {number}"));
    assert_eq!(
        why.strip_prefix("That page is not yours. "),
        Some("New Profile is a browser profile the user keeps for others. Work in Default and Private: moonship browser open --profile NAME <url>. If the task needs New Profile, tell the user why: they choose under Agents in Settings > Browser."),
        "{why}"
    );
    let list = agent.told("list");
    assert!(list.contains("\"profile\":\"New Profile\",\"allowed\":false") && !list.contains("flights"), "{list}");
    assert!(agent.refused("open --profile 'New Profile' http://localhost:3000/").starts_with("New Profile is a browser profile the user keeps for others."));
    let (other, _) = agent.opens("http://localhost:3000/docs");
    until(|| pages(&mut app).len() == 2);
    assert!(agent.browser(&format!("text {other}")).0);

    press_offer(&mut app, "Claude Code wants to use a page in the browser profile New Profile.", "Allow");
    until(|| agent.browser(&format!("text {number}")).0);
    assert_eq!(profile(&mut app), own);
}

/// The profiles of the person's Chrome stand in the same menu. The first time
/// one is chosen the window says what comes of it, and it is there with its
/// sign-ins: for the person alone, until they say otherwise. From then on it is
/// one of the profiles here.
#[test]
fn a_profile_of_the_persons_chrome_is_used_in_a_page_once_they_said_so_and_no_agent_has_it() {
    let host = Client::new();
    let theirs = host.0.join("browsers");
    let chrome = theirs.join(if cfg!(target_os = "macos") { "Library/Application Support/Google/Chrome" } else { ".config/google-chrome" });
    for folder in ["Default", "Profile 1"] {
        std::fs::create_dir_all(chrome.join(folder)).unwrap();
        std::fs::write(chrome.join(folder).join("Cookies"), include_bytes!("../../src/cookies/fixtures/chrome-cookies")).unwrap();
    }
    std::fs::write(chrome.join("Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Ada"},"Profile 1":{"name":"Work"}}}}"#).unwrap();
    std::fs::create_dir_all(theirs.join("Keychain")).unwrap();
    std::fs::write(theirs.join("Keychain/Chrome Safe Storage"), "lab-password").unwrap();
    let agent = Agent::of(&host, "Orbit");
    host.ok(&["write", &agent.id, "printf '\\033]7501;state=idle:app=claude\\033\\\\'\r"]);
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_BROWSER_HOME", &theirs));
    app.ask("page on");
    app.ask("resize 1600 900");
    until(|| app.row("local.Orbit").is_some());
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1 && profile(&mut app) == "default");

    let (_, menu) = press_profile(&mut app);
    assert_eq!(menu[..4], ["Default", "Private", "Chrome · Ada", "Chrome · Work"], "{menu:?}");
    app.choose("Chrome · Work");
    see(&mut app, "Use Chrome · Work in Moonship?");
    app.click("browser-bring cancel");
    until(|| !app.scene().contains("\nbrowser-bring "));
    assert_eq!(profile(&mut app), "default");

    press_profile(&mut app);
    app.choose("Chrome · Work");
    see(&mut app, "\nbrowser-bring bring ");
    app.click("browser-bring bring");
    until(|| profile(&mut app).starts_with('p'));
    until(|| app.scene().lines().any(|line| line.starts_with("toast 0 ") && line.contains(" The page is in Chrome · Work now, with its sign-ins.")));
    let (_, menu) = press_profile(&mut app);
    assert_eq!(menu[..5], ["Default", "Chrome · Work", "Private", "Chrome · Ada", "Bring Sign-ins from Chrome Again"], "{menu:?}");
    app.ask("key down 53 0 1b 1b 1b");

    until(|| agent.browser("profiles").0);
    let told = agent.told("profiles");
    assert!(told.contains("\"name\":\"Chrome · Work\",\"allowed\":false"), "{told}");
    assert!(agent.refused("open --profile 'Chrome · Work' http://localhost:3000/").starts_with("Chrome · Work is a browser profile the user keeps for others."));
}
