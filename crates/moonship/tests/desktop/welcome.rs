//! The Welcome page leads a computer without an agent to one: from the
//! agent picker's "Set Up an Agent…" to its agents, whose install runs in a
//! Terminal the person sees. Stand-ins take the makers' lines' places
//! (`MOONSHIP_AGENT_INSTALLS`, as every test's commands set it): nothing
//! here installs anything or reaches the network.
use super::*;

/// Claude Code's installer as it stands in: it puts a Claude Code where
/// the real one goes, which tells its version and nothing of a plan.
const INSTALLER: &str = "#!/bin/sh\necho Installed.\nmkdir -p \"$HOME/.local/bin\"\nprintf '#!/bin/sh\\necho \"2.1.352 (Claude Code)\"\\n' > \"$HOME/.local/bin/claude.new\"\nchmod +x \"$HOME/.local/bin/claude.new\"\nmv \"$HOME/.local/bin/claude.new\" \"$HOME/.local/bin/claude\"\n";

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

#[test]
fn an_agent_installs_from_the_picker_in_a_terminal_named_for_it_and_the_page_comes_back_with_it_ready() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    crate::stand_ins::program(&host.lab().join("installs/install-claude"), INSTALLER);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains("\npane 1 "));
    // None found: the picker says so, and leads to the page in one press.
    app.new_tab();
    see(&mut app, "\nbutton picker-set-up ");
    app.click("button picker-set-up");
    see(&mut app, "\nwelcome-page ");
    assert!(line(&mut app, "welcome-step agents ").ends_with(" open shown"), "{}", app.scene());
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());
    // Installed by its stand-in, in a Terminal of its own name.
    see(&mut app, "\nwelcome-button install-claude ");
    app.click("welcome-button install-claude");
    see(&mut app, " Install Claude Code\n");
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
