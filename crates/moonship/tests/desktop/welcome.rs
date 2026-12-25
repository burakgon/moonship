//! The Welcome page leads a computer without an agent to one: from the
//! agent picker's "Add an Agent…" to its agents, whose install the row
//! tells to its end. Stand-ins take the makers' lines' places
//! (`MOONSHIP_AGENT_INSTALLS`, as every test's commands set it): nothing
//! here installs anything or reaches the network.
use super::talking::press;
use super::*;

/// Claude Code's installer as it stands in: it puts a Claude Code where
/// the real one goes, which tells its version and nothing of a plan. It
/// waits, asks and fails as files in its home say.
const INSTALLER: &str = "#!/bin/sh\nwhile [ -e \"$HOME/install-waits\" ]; do sleep 0.05; done\nif [ -e \"$HOME/install-asks\" ]; then printf 'Install it here? [y/N] '; read answer; [ \"$answer\" = y ] || exit 1; fi\nif [ -e \"$HOME/install-fails\" ]; then echo 'curl: (6) Could not resolve host: claude.ai'; exit 6; fi\necho Installed.\nmkdir -p \"$HOME/.local/bin\"\nprintf '#!/bin/sh\\necho \"2.1.352 (Claude Code)\"\\n' > \"$HOME/.local/bin/claude.new\"\nchmod +x \"$HOME/.local/bin/claude.new\"\nmv \"$HOME/.local/bin/claude.new\" \"$HOME/.local/bin/claude\"\n";

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// A window with a Terminal, over it the page the picker leads to, which has
/// found no agent; Claude Code installs by its stand-in.
fn at_the_page(host: &Client) -> App {
    terminal_in(host, "Orbit", "Shell");
    crate::stand_ins::program(&host.lab().join("installs/install-claude"), INSTALLER);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane 1 "));
    // None found: the picker says so, and leads to the page in one press.
    app.new_tab();
    see(&mut app, "\nbutton picker-set-up ");
    app.click("button picker-set-up");
    see(&mut app, "\nwelcome-page ");
    see(&mut app, "\nwelcome-button install-claude ");
    app
}

#[test]
fn an_agent_installs_in_the_page_whose_row_tells_it_to_its_end_and_nothing_opens_for_it() {
    let host = Client::new();
    std::fs::write(host.0.join("install-waits"), "").unwrap();
    let mut app = at_the_page(&host);
    assert!(line(&mut app, "welcome-step agents ").ends_with(" open shown"), "{}", app.scene());
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());
    let before = host.ok(&["layout"]);
    app.click("welcome-button install-claude");
    see(&mut app, "\nwelcome-says Claude Code: Installing…\n");
    assert!(!app.scene().contains("\nwelcome-button install-claude "), "{}", app.scene());
    assert_eq!(host.ok(&["layout"]), before);
    // The person looks at another step meanwhile, and is left there.
    app.click("welcome-step look");
    std::fs::remove_file(host.0.join("install-waits")).unwrap();
    until(|| line(&mut app, "welcome-step agents ").ends_with(" done"));
    assert!(line(&mut app, "welcome-step look ").ends_with(" shown"), "{}", app.scene());
    app.click("welcome-step agents");
    see(&mut app, "\nwelcome-says Claude Code: 2.1.352");
    see(&mut app, "\nwelcome-says ✓ Ready\n");
    assert_eq!(host.ok(&["layout"]), before);
}

#[test]
fn an_install_that_fails_says_why_in_its_row_and_shows_what_was_printed() {
    let host = Client::new();
    std::fs::write(host.0.join("install-fails"), "").unwrap();
    let mut app = at_the_page(&host);
    app.click("welcome-button install-claude");
    see(&mut app, "\nwelcome-says Claude Code: The network could not be reached. Check the connection, then try again.\n");
    assert!(line(&mut app, "welcome-button install-claude ").ends_with(" Try Again"), "{}", app.scene());
    // What it printed is on the Agents page.
    app.click("welcome-button output-claude");
    see(&mut app, "\nagents page ");
    until(|| line(&mut app, "agents-printed local.claude ").contains("curl: (6) Could not resolve host: claude.ai"));
    std::fs::remove_file(host.0.join("install-fails")).unwrap();
    app.click("button agents-update-again local.claude");
    until(|| app.scene().lines().any(|line| line.starts_with("agents-going ") && line.contains(" updated | Claude Code is installed | ")));
    see(&mut app, "\nagents-account local.claude ");
    // The Welcome page stood behind it, unseen, and is there again after it.
    assert!(!app.scene().contains("\nwelcome-page "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\nwelcome-page ");
    see(&mut app, "\nwelcome-says ✓ Ready\n");
    assert!(!app.scene().contains("\nagents page "), "{}", app.scene());
}

#[test]
fn an_install_that_asks_is_answered_in_its_terminal_and_the_page_comes_back_with_it_ready() {
    let host = Client::new();
    std::fs::write(host.0.join("install-asks"), "").unwrap();
    let mut app = at_the_page(&host);
    app.click("welcome-button install-claude");
    see(&mut app, "\nwelcome-says Claude Code: It asks “Install it here? [y/N]”\n");
    app.click("welcome-button answer-claude");
    until(|| !app.scene().contains("\nwelcome-page ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(" front Install Claude Code")));
    see(&mut app, "Install it here? [y/N]");
    app.ask("commit y");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    until(|| host.0.join(".local/bin/claude").exists());
    // Once it ended, the page is back on its agents, with Claude Code ready.
    see(&mut app, "\nwelcome-says Claude Code: 2.1.352");
    see(&mut app, "\nwelcome-says ✓ Ready\n");
    assert!(line(&mut app, "welcome-step agents ").ends_with(" done shown"), "{}", app.scene());
}

/// Droid as it stands in: it tells its version and does nothing else.
const DROID: &str = "#!/bin/sh\necho 0.30.1\n";

#[test]
fn more_agents_open_by_themselves_where_one_is_found_and_each_missing_one_shows_its_makers_line() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    install_in(&host, ".local/bin/droid", DROID);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane 1 "));
    app.ask("command 360");
    see(&mut app, "\nwelcome-page ");
    // Droid is here, so the fold is open by itself: Droid with its version,
    // its sign-in not told, as nothing but --version ran.
    see(&mut app, "\nwelcome-says Droid: 0.30.1 · ");
    assert!(line(&mut app, "welcome-says Droid: ").ends_with(" · Its sign-in shows when it starts"), "{}", app.scene());
    assert!(line(&mut app, "welcome-button more-agents ").ends_with(" More agents open"), "{}", app.scene());
    // A missing one shows its makers' own line and installs in a Terminal.
    see(&mut app, "\nwelcome-says Kimi: curl -fsSL https://code.kimi.com/kimi-code/install.sh | bash\n");
    see(&mut app, "\nwelcome-says Gemini CLI: npm install -g @google/gemini-cli\n");
    assert!(app.scene().contains("\nwelcome-button install-kimi ") && app.scene().contains("\nwelcome-button install-gemini "), "{}", app.scene());
    // An npm line says what it needs before the press.
    assert!(app.scene().contains(" need npm, which comes with Node.js. Auggie's line needs Node.js 22 or later."), "{}", app.scene());
    // Closed, the six are out of sight; open again, back.
    app.click("welcome-button more-agents");
    until(|| line(&mut app, "welcome-button more-agents ").ends_with(" More agents") && !app.scene().contains("\nwelcome-button install-kimi "));
    assert!(!app.scene().contains("Auggie's line needs"), "{}", app.scene());
    app.click("welcome-button more-agents");
    see(&mut app, "\nwelcome-button install-kimi ");
}

/// The page as a person sees it: how much is done, each step and button
/// where it is and what it says.
#[cfg(all(debug_assertions, target_os = "linux"))]
fn page(app: &mut App) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with("welcome-")).map(str::to_owned).collect()
}

/// What the window runs of its own, by process number.
#[cfg(all(debug_assertions, target_os = "linux"))]
fn children(app: &App) -> Vec<String> {
    let out = std::process::Command::new("ps").args(["-o", "pid=,args=", "--ppid", &app.child.id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect()
}

#[test]
fn add_a_computer_on_the_first_start_page_opens_the_form_over_it_and_esc_leaves_the_page_as_it_was() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane 1 "));
    app.ask("command 360");
    see(&mut app, "\nwelcome-page ");
    app.click("welcome-step devices");
    see(&mut app, "\nwelcome-button add-computer ");
    let page = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("welcome-")).map(str::to_owned).collect::<Vec<_>>();
    let before = page(&mut app);
    app.click("welcome-button add-computer");
    // The form, over the page of the computers and phones, where the new one
    // will stand.
    see(&mut app, "\ncomputers-field address ");
    assert!(line(&mut app, "computers card").ends_with(" add"), "{}", app.scene());
    // Esc leaves the form, then Settings, and this page is as it was.
    send_key(&mut app, 0x35, 0);
    until(|| line(&mut app, "computers card").ends_with(" list"));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\ncomputers card "));
    assert!(!app.scene().contains("\nsetting card "), "{}", app.scene());
    see(&mut app, "\nwelcome-page ");
    assert_eq!(page(&mut app), before);
}

// Never on a Mac: there the press may bring the system's question about
// the local network, which no test may raise.
#[cfg(all(debug_assertions, target_os = "linux"))]
#[test]
fn connect_a_phone_on_the_first_start_page_shows_the_code_and_esc_leads_back_to_the_page_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    // An ssh that would tell of any computer dialed.
    let ssh = host.0.join("ssh");
    std::fs::write(&ssh, format!("#!/bin/sh\necho \"$@\" >> '{}'\nexit 255\n", host.0.join("dialed").display())).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
    // The card a phone scans, as the window tests stand it in: no address
    // or key of this computer is read.
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_TEST_PHONE_CARD", "example"));
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane 1 "));
    app.ask("command 360");
    see(&mut app, "\nwelcome-page ");
    app.click("welcome-step devices");
    see(&mut app, "\nwelcome-button connect-phone ");
    let (before, tabs, running) = (page(&mut app), host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), children(&app));
    app.click("welcome-button connect-phone");
    // The card of the page of the computers and phones: the code to scan and
    // the steps that say what to do with it.
    see(&mut app, "\ncomputers-code ");
    let scene = app.scene();
    assert!(scene.contains("\ncomputers card ") && line(&mut app, "computers card").ends_with(" phone"), "{scene}");
    assert!(line(&mut app, "computers-says").contains(" Connect a Phone | Open Moonship on your phone. Choose Scan a Code, "), "{scene}");
    assert!(line(&mut app, "computers-network").ends_with(" Local network"), "{scene}");
    assert!(!scene.contains("192.0.2.") && !scene.contains("SHA256:"), "{scene}");
    // Esc leaves the card, then Settings, and this page is as it was. Its
    // Devices step is not done, as no phone was connected, and Start Working
    // is still the way past it.
    send_key(&mut app, 0x35, 0);
    until(|| line(&mut app, "computers card").ends_with(" list"));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\ncomputers card "));
    see(&mut app, "\nwelcome-page ");
    assert!(line(&mut app, "welcome-step devices").ends_with(" open shown"), "{}", app.scene());
    assert!(line(&mut app, "welcome-button next").ends_with(" Start Working"), "{}", app.scene());
    assert_eq!(page(&mut app), before);
    // Nothing it started outlives it: no Terminal, no process, no dial.
    assert_eq!(host.ok(&["layout"]).lines().filter(|line| line.starts_with("tab ")).count(), tabs);
    // One the window ran for a moment, as a read of Git, has ended too.
    until(|| children(&app).iter().all(|child| running.contains(child)));
    assert!(!host.0.join("dialed").exists(), "{}", std::fs::read_to_string(host.0.join("dialed")).unwrap_or_default());
}
