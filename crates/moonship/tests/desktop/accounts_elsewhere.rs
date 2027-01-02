//! Accounts of this computer set up on another from the Agents page, and
//! each signed in there once, by the agent's own program in a Terminal the
//! page shows: what goes along and what stays, one sign-in after another,
//! and what is left where it is closed in the middle. The stand-ins ask as
//! Claude Code and Codex do; no real program and no login is in it.
use super::versions::{guarded, line, open_page};
use super::*;

const CLAUDE: &str = include_str!("signing/claude.sh");
const CODEX: &str = include_str!("signing/codex.sh");

/// A key as a profile may hold one: in nothing that is told, drawn or sent
/// but where the person ticks it.
const KEY: &str = "sk-ant-api03-nobody-may-see-this";

/// This computer's profiles: Claude Code's own, Work with settings, a
/// proxy, a key and a path of this computer, Agency, and a Codex.
const PROFILES: &str = "[claude]\nname = Personal\ncolour = blue\n\n\
[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = orange\nmodel = claude-opus-5-5\neffort = high\narguments = --chrome\nfallback = claude\nenvironment = HTTPS_PROXY=http://proxy.example.com:3128 ANTHROPIC_API_KEY=sk-ant-api03-nobody-may-see-this SSL_CERT_FILE=/opt/work/ca.pem\n\n\
[claude@agency]\nname = Agency\nhome = ~/.claude-agency\ncolour = purple\n\n\
[codex]\nname = Studio\ncolour = green\n";

/// `host` with both agents, its profiles, and who is signed in to each
/// home of theirs.
pub(super) fn furnish(host: &Client, profiles: &str, signed_in: &[(&str, &str)]) {
    install_in(host, ".local/bin/claude", CLAUDE);
    install_in(host, ".local/bin/codex", CODEX);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/profiles"), profiles).unwrap();
    for (home, who) in signed_in {
        std::fs::create_dir_all(host.0.join(home)).unwrap();
        std::fs::write(host.0.join(home).join("signed-in"), format!("{who}\n")).unwrap();
    }
}

/// Both computers: here four accounts, there Claude Code's own alone,
/// which is the same account.
pub(super) fn two() -> Pair {
    let pair = Pair::new();
    furnish(&pair.here, PROFILES, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example"), (".claude-agency", "studio@agency.example"), (".codex", "alex@example.com")]);
    furnish(&pair.there, "[claude]\nname = Personal\ncolour = blue\n", &[(".claude", "alex@example.com")]);
    pair
}

/// A window here on both.
pub(super) fn on_both(pair: &Pair) -> App {
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    let path = format!("{}:/usr/bin:/bin", pair.here.0.display());
    let mut app = App::launch(guarded(&mut pair.here.command(&["app", "--control"])).env("PATH", path));
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    app
}

/// What the row of an account on the card says, and how it is marked: `on |
/// Claude Code · Work | …`.
pub(super) fn row(app: &mut App, id: &str) -> String {
    let line = line(app, &format!("agents-elsewhere-row {id} "));
    line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()
}

/// Waits until it does.
#[track_caller]
pub(super) fn row_so(app: &mut App, id: &str, so: impl Fn(&str) -> bool) -> String {
    let deadline = patience();
    loop {
        let now = row(app, id);
        if so(&now) {
            return now;
        }
        assert!(std::time::Instant::now() < deadline, "{id} stays {now:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Presses the quiet line of the other computer's page.
#[track_caller]
fn press_line(app: &mut App) {
    open_page(app);
    app.click("agents-tab studio");
    see(app, "\nagents-lacking | ");
    app.click("button agents-elsewhere-add-them");
    see(app, "\nagents-elsewhere ");
}

/// Opens the card so, with what each account's variables are read.
#[track_caller]
pub(super) fn open_card(app: &mut App) {
    press_line(app);
    row_so(app, "claude@work", |now| now.contains("ANTHROPIC_API_KEY"));
}

/// The pages the window opened in the person's browser.
pub(super) fn pages(app: &mut App) -> Vec<String> {
    app.ask("links").trim_start_matches("ok ").replace("\\n", "\n").lines().filter(|page| !page.is_empty()).map(str::to_owned).collect()
}

/// The code that the page shows, pasted, and Return.
pub(super) fn paste_code(app: &mut App, code: &str) {
    app.ask(&format!("paste {code}"));
    send_key(app, 0x24, 0);
}

/// What each sign-in on `host` was begun with.
fn begun(host: &Client) -> Vec<String> {
    std::fs::read_to_string(host.0.join("sign-ins")).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn accounts_missing_there_are_added_with_one_press_and_signed_in_to_one_after_another() {
    let pair = two();
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!("\nagents-lacking | 3 accounts of {here} are not on studio.\n"));
    app.click("button agents-elsewhere-add-them");
    let said = row_so(&mut app, "claude@work", |now| now.contains("ANTHROPIC_API_KEY"));
    assert!(said.starts_with("on | Claude Code · Work | alex@northwind.example | "), "{said}");
    assert!(said.ends_with(&format!(" | Copy ANTHROPIC_API_KEY to studio too | Stays on {here}")) && said.contains(&format!("SSL_CERT_FILE stays: it is a path on {here}.")), "{said}");
    assert!(row(&mut app, "claude").starts_with("there | Claude Code · Personal | alex@example.com | Already there"), "{}", app.scene());
    see(&mut app, "\nbutton agents-elsewhere-add ");
    assert!(line(&mut app, "button agents-elsewhere-add ").ends_with(" | Add 3 Accounts"), "{}", app.scene());
    app.click("button agents-elsewhere-add");
    // The first: its page opens here by itself, once, with the address.
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    until(|| pages(&mut app).len() == 1);
    assert!(pages(&mut app)[0].starts_with("https://claude.ai/oauth/authorize?") && pages(&mut app)[0].ends_with("login_hint=alex%40northwind.example"), "{:?}", pages(&mut app));
    assert_eq!(begun(&pair.there), ["claude-work auth login --email alex@northwind.example browser=true"]);
    paste_code(&mut app, "right#state");
    row_so(&mut app, "claude@work", |now| now == "updated | Work | Signed in as alex@northwind.example");
    // The next begins by itself; the third is Codex, the other way round.
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    until(|| pages(&mut app).len() == 2);
    paste_code(&mut app, "right#state");
    row_so(&mut app, "codex", |now| now.starts_with("asks | "));
    until(|| pages(&mut app).len() == 3);
    assert_eq!(pages(&mut app)[2], "https://auth.openai.com/codex/device");
    std::fs::write(pair.there.0.join("typed"), "").unwrap();
    see(&mut app, "\nbutton agents-elsewhere-done ");
    assert!(app.scene().contains(" | 3 Accounts Are Ready on studio\n"), "{}", app.scene());
    app.click("button agents-elsewhere-done");
    see(&mut app, "\nagents-account studio.claude@work ");
    // The key is in nothing that went there; what went is all of the rest.
    let there = std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap();
    assert!(!there.contains("sk-ant") && !there.contains("ANTHROPIC_API_KEY") && !there.contains("SSL_CERT_FILE"), "{there}");
    for holds in ["name = Work", "colour = orange", "model = claude-opus-5-5", "effort = high", "arguments = --chrome", "HTTPS_PROXY=http://proxy.example.com:3128", "fallback = claude", "name = Agency", "name = Studio"] {
        assert!(there.contains(holds), "{holds} is not in {there}");
    }
    assert!(!app.scene().contains(KEY));
}

/// The variable by which Claude Code asks for nothing, even where its option
/// alone leaves it asking.
const ASKS_NOTHING: &str = "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS";

/// An account with a home of its own that is set up to work without asking,
/// as the profiles file has it, with what `more` sets.
fn asks_nothing(slug: &str, name: &str, more: &str) -> String {
    format!("\n[claude@{slug}]\nname = {name}\nhome = ~/.config/moonship/homes/claude-{slug}\n{more}arguments = --dangerously-skip-permissions\nenvironment = {ASKS_NOTHING}=1\n")
}

/// The card names the option and the variable before anything goes, and a
/// start on the other computer has both.
#[test]
fn accounts_that_work_without_asking_do_so_there_too() {
    let pair = Pair::new();
    let accounts = [("claude@b", "B", "alex@northwind.example"), ("claude@c", "C", "studio@agency.example")];
    let here = format!("[claude]\nname = Personal\n{}{}", asks_nothing("b", "B", ""), asks_nothing("c", "C", ""));
    furnish(&pair.here, &here, &[(".claude", "alex@example.com"), (".config/moonship/homes/claude-b", accounts[0].2), (".config/moonship/homes/claude-c", accounts[1].2)]);
    furnish(&pair.there, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
    let mut app = on_both(&pair);
    press_line(&mut app);
    for (id, name, who) in accounts {
        row_so(&mut app, id, |now| now == format!("on | Claude Code · {name} | {who} | --dangerously-skip-permissions · {ASKS_NOTHING}"));
    }
    // In a narrow window too, where the name is wider than the card.
    app.ask("resize 480 760");
    for (id, name, who) in accounts {
        row_so(&mut app, id, |now| now.starts_with(&format!("on | {name} | {who} | ")) && now.replace(" | ", "").ends_with(&format!("--dangerously-skip-permissions ·{ASKS_NOTHING}")));
    }
    app.ask("resize 1280 800");
    app.click("button agents-elsewhere-add");
    for (id, ..) in accounts {
        row_so(&mut app, id, |now| now.starts_with("asks | "));
        paste_code(&mut app, "right#state");
        row_so(&mut app, id, |now| now.starts_with("updated | "));
    }
    let there = profiles_of(&pair.there);
    for says in ["arguments = --dangerously-skip-permissions\n".to_owned(), format!("environment = {ASKS_NOTHING}=1\n")] {
        assert_eq!(there.matches(&says).count(), 2, "{says} in {there}");
    }
    for (id, ..) in accounts {
        pair.there.ok(&["open", "--", id]);
        let started = || std::fs::read_to_string(pair.there.0.join("starts")).unwrap_or_default();
        let home = id.replace('@', "-");
        until(|| started().lines().any(|start| start.starts_with(&format!("{home} ")) && start.contains(" --dangerously-skip-permissions ") && start.ends_with(" asks-nothing=1")));
    }
}

/// A narrow window's list has no room for the line: the "…" of that
/// computer's page offers what it says.
#[test]
fn in_a_narrow_window_the_menu_of_the_page_adds_the_accounts() {
    let pair = two();
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, "\nagents-lacking | ");
    app.ask("resize 480 760");
    until(|| !app.scene().contains("\nagents-lacking "));
    let add = format!("Add Accounts of {}…", if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" });
    let menu = app.menu_from("button agents-more studio");
    assert!(menu.contains(&add), "{menu:?}");
    app.choose(&add);
    see(&mut app, "\nagents-elsewhere ");
    see(&mut app, " | Add 3 Accounts\n");
}

/// Opens the card for one account from the menu of its row.
#[track_caller]
fn use_elsewhere(app: &mut App, id: &str) {
    open_page(app);
    let (computer, id) = id.split_once('.').unwrap();
    app.click(&format!("agents-tab {computer}"));
    let menu = app.menu_of(&format!("agents-account {computer}.{id}"));
    assert!(menu.iter().any(|row| row == "Use on Another Computer…"), "{menu:?}");
    app.choose("Use on Another Computer…");
    see(app, "\nagents-elsewhere ");
}

/// Whether a file under `folder` holds `words`: its path.
fn holding(folder: &std::path::Path, words: &str) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => found.extend(holding(&path, words)),
            Ok(kind) if kind.is_file() && std::fs::read(&path).is_ok_and(|bytes| bytes.windows(words.len()).any(|part| part == words.as_bytes())) => found.push(path),
            _ => {}
        }
    }
    found
}

fn profiles_of(host: &Client) -> String {
    std::fs::read_to_string(host.0.join("config/profiles")).unwrap_or_default()
}

fn this() -> &'static str {
    if cfg!(target_os = "macos") { "this Mac" } else { "this computer" }
}

#[test]
fn a_key_goes_to_the_other_computer_only_where_its_own_tick_is_set() {
    let pair = two();
    let mut app = on_both(&pair);
    use_elsewhere(&mut app, "local.claude@work");
    let stays = format!(" | Copy ANTHROPIC_API_KEY to studio too | Stays on {}", this());
    // Opened for one, that one alone is ticked.
    row_so(&mut app, "claude@work", |now| now.starts_with("on | ") && now.ends_with(&stays));
    assert!(row(&mut app, "claude@agency").starts_with("off | "), "{}", app.scene());
    app.click("button agents-elsewhere-key claude@work ANTHROPIC_API_KEY");
    row_so(&mut app, "claude@work", |now| now.ends_with(" | Copy ANTHROPIC_API_KEY to studio too"));
    app.click("button agents-elsewhere-key claude@work ANTHROPIC_API_KEY");
    row_so(&mut app, "claude@work", |now| now.ends_with(&stays));
    app.click("button agents-elsewhere-key claude@work ANTHROPIC_API_KEY");
    row_so(&mut app, "claude@work", |now| now.ends_with(" | Copy ANTHROPIC_API_KEY to studio too"));
    app.click("button agents-elsewhere-add");
    until(|| profiles_of(&pair.there).contains("name = Work"));
    assert!(profiles_of(&pair.there).contains(&format!("ANTHROPIC_API_KEY={KEY}")), "{}", profiles_of(&pair.there));
    assert!(!profiles_of(&pair.there).contains("name = Agency"));
    see(&mut app, "\nagents-elsewhere-cells ");
    // Its value is where the two profiles are, and nowhere else.
    assert!(!app.scene().contains(KEY));
    let mut held = [holding(&pair.here.0, KEY), holding(&pair.there.0, KEY)].concat();
    held.sort();
    let mut two = vec![pair.here.0.join("config/profiles"), pair.there.0.join("config/profiles")];
    two.sort();
    assert_eq!(held, two);
}

#[test]
fn an_account_that_is_there_already_is_left_alone_but_for_the_settings_that_are_asked_for() {
    let pair = Pair::new();
    let here = "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = orange\nmodel = claude-opus-5-5\nenvironment = HTTPS_PROXY=http://proxy.example.com:3128 ANTHROPIC_API_KEY=lab-key-of-here\n";
    let there = "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-there\ncolour = teal\nmodel = claude-sonnet-5\narguments = --verbose\nenvironment = NOTE=mine\n";
    furnish(&pair.here, here, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example")]);
    furnish(&pair.there, there, &[(".claude", "alex@example.com"), (".claude-there", "alex@northwind.example")]);
    let mut app = on_both(&pair);
    // Nothing of here is missing there: its page says nothing of it.
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, "\nagents-account studio.claude@work ");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!app.scene().contains("\nagents-lacking "), "{}", app.scene());
    use_elsewhere(&mut app, "local.claude@work");
    let said = row_so(&mut app, "claude@work", |now| now.starts_with("there | ") && now.contains(" | Orange · Opus 5.5 · HTTPS_PROXY | There now: Teal · Sonnet 5 · --verbose · NOTE"));
    assert!(said.contains(" | Already there") && !said.contains("ANTHROPIC_API_KEY"), "{said}");
    see(&mut app, &format!(" | They are all on studio already. One that is set differently there can take the settings of {}.\n", this()));
    // One that is as it is here has nothing to be asked.
    assert_eq!(row(&mut app, "claude"), "there | Claude Code · Personal | alex@example.com | Already there");
    assert!(line(&mut app, "button agents-elsewhere-take claude@work ").contains(" off"), "{}", app.scene());
    assert!(line(&mut app, "button agents-elsewhere-add ").contains(" dim "), "{}", app.scene());
    assert_eq!(profiles_of(&pair.there), there);
    app.click("button agents-elsewhere-take claude@work");
    see(&mut app, " | Change 1 Account\n");
    assert!(row(&mut app, "claude@work").ends_with(&format!(" | Copy ANTHROPIC_API_KEY to studio too | Stays on {}", this())), "{}", app.scene());
    app.click("button agents-elsewhere-add");
    see(&mut app, "\nbutton agents-elsewhere-done ");
    row_so(&mut app, "claude@work", |now| now == format!("updated | Work | alex@northwind.example | Has the settings of {} now", this()));
    let now = profiles_of(&pair.there);
    // What is set here, that nothing is set where nothing is here, and what
    // is its own there: its login and a variable this computer has not.
    for holds in ["colour = orange", "model = claude-opus-5-5", "HTTPS_PROXY=http://proxy.example.com:3128", "NOTE=mine", "home = ~/.claude-there"] {
        assert!(now.contains(holds), "{holds} is not in {now}");
    }
    assert!(!now.contains("--verbose") && !now.contains("claude-sonnet-5") && !now.contains("ANTHROPIC_API_KEY"), "{now}");
    assert!(begun(&pair.there).is_empty());
    // Once they are the same there is nothing left to take.
    app.click("button agents-elsewhere-done");
    use_elsewhere(&mut app, "local.claude@work");
    see(&mut app, " | They are all on studio already. There is nothing to add.\n");
    assert_eq!(row(&mut app, "claude@work"), "there | Claude Code · Work | alex@northwind.example | Already there");
}

#[test]
fn an_account_that_is_added_changes_nothing_of_one_that_is_there() {
    let pair = Pair::new();
    let here = "[claude]\nname = Personal\nmodel = claude-opus-5-5\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = orange\n";
    let there = "[claude]\nname = Personal\nmodel = claude-sonnet-5\n";
    furnish(&pair.here, here, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example")]);
    furnish(&pair.there, there, &[(".claude", "alex@example.com")]);
    let mut app = on_both(&pair);
    press_line(&mut app);
    row_so(&mut app, "claude", |now| now.contains(" | Already there | Take ") && now.ends_with(" | There now: Sonnet 5"));
    see(&mut app, " | Add 1 Account\n");
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    let now = profiles_of(&pair.there);
    assert!(now.starts_with(there) && now.contains("[claude@work]"), "{now}");
}

/// The other way round: an account of another computer, for this one.
#[test]
fn an_account_of_another_computer_is_set_up_and_signed_in_to_on_this_one() {
    let pair = Pair::new();
    furnish(&pair.here, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
    let theirs = format!("[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = orange\nenvironment = ANTHROPIC_API_KEY={KEY}\n");
    furnish(&pair.there, &theirs, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example")]);
    let mut app = on_both(&pair);
    use_elsewhere(&mut app, "studio.claude@work");
    // Whose it is there is read a moment after the rest, and it is signed in to
    // with that here.
    let said = row_so(&mut app, "claude@work", |now| now.contains("ANTHROPIC_API_KEY") && now.contains("alex@northwind.example"));
    assert!(said.ends_with(&format!(" | Orange | Copy ANTHROPIC_API_KEY to {} too | Stays on studio", this())), "{said}");
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    until(|| pages(&mut app).len() == 1);
    assert_eq!(begun(&pair.here), ["claude-work auth login --email alex@northwind.example browser=true"]);
    assert!(begun(&pair.there).is_empty());
    paste_code(&mut app, "right#state");
    see(&mut app, "\nbutton agents-elsewhere-done ");
    let title = if cfg!(target_os = "macos") { "This Mac" } else { "This Computer" };
    assert!(app.scene().contains(&format!(" | 1 Account Is Ready on {title}\n")), "{}", app.scene());
    app.click("button agents-elsewhere-done");
    see(&mut app, "\nagents-account local.claude@work ");
    assert!(!profiles_of(&pair.here).contains("ANTHROPIC_API_KEY"), "{}", profiles_of(&pair.here));
}

#[test]
fn an_account_whose_name_somebody_else_has_there_is_added_by_its_address() {
    let pair = Pair::new();
    // Here two profiles of one account, the second on the first's sign-in,
    // one whose name is another person's there, and one nobody is signed in
    // to: that is no account that is missing.
    let here = "[claude]\nname = Personal\n\n[claude@haiku]\nname = Haiku\nmodel = haiku\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\n\n[claude@spare]\nname = Spare\nhome = ~/.claude-spare\n";
    furnish(&pair.here, here, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example")]);
    furnish(&pair.there, "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-there\n", &[(".claude", "alex@example.com"), (".claude-there", "kim@elsewhere.example")]);
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, &format!("\nagents-lacking | 2 accounts of {} are not on studio.\n", this()));
    app.click("button agents-elsewhere-add-them");
    row_so(&mut app, "claude@work", |now| now.contains("Work on studio is signed in as kim@elsewhere.example. This one is added as alex@northwind.example."));
    assert!(row(&mut app, "claude").contains("Already there"), "{}", app.scene());
    row_so(&mut app, "claude@spare", |now| now == "off | Claude Code · Spare | Not signed in here");
    app.click("button agents-elsewhere-add");
    // The one that signs in with another has no sign-in of its own.
    row_so(&mut app, "claude@haiku", |now| now.starts_with("updated | Haiku | "));
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    paste_code(&mut app, "right#state");
    see(&mut app, " | 2 Accounts Are Ready on studio\n");
    let now = profiles_of(&pair.there);
    assert!(now.contains("name = alex@northwind.example") && now.contains("home = ~/.claude-there") && now.contains("model = haiku"), "{now}");
    assert_eq!(begun(&pair.there).len(), 1);
    // Who was signed in there still is.
    assert_eq!(std::fs::read_to_string(pair.there.0.join(".claude-there/signed-in")).unwrap(), "kim@elsewhere.example\n");
}

#[test]
fn another_address_than_here_is_said_before_it_goes_on() {
    let pair = two();
    std::fs::write(pair.there.0.join("authorizes"), "kim@elsewhere.example\n").unwrap();
    let mut app = on_both(&pair);
    open_card(&mut app);
    app.click("button agents-elsewhere-tick codex");
    row_so(&mut app, "codex", |now| now.starts_with("off | "));
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    paste_code(&mut app, "right#state");
    let said = format!("Signed in as kim@elsewhere.example. On {} it is alex@northwind.example.", this());
    row_so(&mut app, "claude@work", |now| now.contains(&said));
    std::thread::sleep(std::time::Duration::from_millis(600));
    // Nothing goes on by itself, and nothing is tried again.
    assert!(row(&mut app, "claude@agency").starts_with("waits | "), "{}", app.scene());
    assert_eq!((begun(&pair.there).len(), pages(&mut app).len()), (1, 1));
    // Again, with the right one; then the next, where the other is kept.
    std::fs::remove_file(pair.there.0.join("authorizes")).unwrap();
    app.click("button agents-elsewhere-again claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | ") && now.contains("Authorize"));
    std::fs::write(pair.there.0.join("authorizes"), "kim@elsewhere.example\n").unwrap();
    until(|| pages(&mut app).len() == 2);
    paste_code(&mut app, "right#state");
    row_so(&mut app, "claude@work", |now| now.contains(&said));
    app.click("button agents-elsewhere-keep claude@work");
    row_so(&mut app, "claude@work", |now| now == "updated | Work | Signed in as kim@elsewhere.example");
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    assert_eq!(begun(&pair.there).len(), 3);
}

#[test]
fn a_sign_in_that_fails_is_tried_again_only_as_it_is_pressed_for() {
    let pair = two();
    let mut app = on_both(&pair);
    use_elsewhere(&mut app, "local.claude@agency");
    row_so(&mut app, "claude@agency", |now| now.starts_with("on | "));
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    paste_code(&mut app, "wrong#state");
    let said = row_so(&mut app, "claude@agency", |now| now.starts_with("failed | "));
    // In the words of its program, and none of the code.
    assert!(said.contains("Claude Code said: Login failed: Request failed with status code 400.") && !app.scene().contains("wrong#"), "{said}");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert_eq!((begun(&pair.there).len(), pages(&mut app).len()), (1, 1), "{said}");
    app.click("button agents-elsewhere-again claude@agency");
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    until(|| begun(&pair.there).len() == 2);
    paste_code(&mut app, "right#state");
    see(&mut app, " | 1 Account Is Ready on studio\n");
}

#[test]
fn a_sign_in_that_is_skipped_waits_for_its_person_and_the_next_begins() {
    let pair = two();
    let mut app = on_both(&pair);
    open_card(&mut app);
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    app.click("button agents-elsewhere-skip claude@work");
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    assert_eq!(row(&mut app, "claude@work"), "waits | Work | alex@northwind.example | Not signed in");
    paste_code(&mut app, "right#state");
    row_so(&mut app, "codex", |now| now.starts_with("asks | "));
    see(&mut app, "\nagents-elsewhere-foot | The accounts are on studio already. Sign in to this one whenever you like.\n");
    app.click("button agents-elsewhere-skip codex");
    see(&mut app, " | 1 Account Is Ready on studio | 2 not signed in\n");
    // Taken up again, still in the card.
    app.click("button agents-elsewhere-again claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    until(|| pages(&mut app).len() == 4);
    paste_code(&mut app, "right#state");
    see(&mut app, " | 2 Accounts Are Ready on studio | 1 not signed in\n");
}

#[test]
fn closed_in_the_middle_what_was_added_stands_and_its_sign_in_has_ended() {
    let pair = two();
    let mut app = on_both(&pair);
    open_card(&mut app);
    // What any list of its computer has.
    let lists = || ["layout", "agents", "status"].map(|list| pair.there.ok(&[list]));
    let before = lists();
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    let asks = || {
        let ran = Command::new("pgrep").args(["-f", "claude auth login --email alex@northwind.example"]).output().unwrap().stdout;
        String::from_utf8(ran).unwrap().lines().filter(|pid| std::fs::read(format!("/proc/{pid}/environ")).is_ok_and(|env| String::from_utf8_lossy(&env).contains(&*pair.there.0.to_string_lossy()))).count()
    };
    if cfg!(target_os = "linux") {
        until(|| asks() == 1);
    }
    see(&mut app, "\nagents-elsewhere-foot | The accounts are on studio already. Sign in to the rest whenever you like.\n");
    // No list and no count has its Terminal.
    assert_eq!(lists(), before);
    app.click("button agents-elsewhere-later");
    see(&mut app, "\nagents-account studio.claude@work ");
    assert!(!app.scene().contains("\nagents-elsewhere "), "{}", app.scene());
    for (id, name) in [("claude@work", "Work"), ("claude@agency", "Agency"), ("codex", "Studio")] {
        assert!(app.scene().contains(&format!("\nagents-account studio.{id} ")), "{id}: {}", app.scene());
        assert!(profiles_of(&pair.there).contains(&format!("name = {name}")));
    }
    until(|| line(&mut app, "agents-account studio.claude@work ").contains("Not signed in"));
    until(|| asks() == 0);
    // Opened again, they are there and lack their sign-ins alone.
    use_elsewhere(&mut app, "local.claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("on | ") && now.contains("Not signed in there"));
    see(&mut app, " | Sign In to 1 Account\n");
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    paste_code(&mut app, "right#state");
    see(&mut app, " | 1 Account Is Ready on studio\n");
    assert_eq!(profiles_of(&pair.there).matches("name = Work").count(), 1);
}

#[test]
fn a_sign_in_goes_on_where_it_was_once_a_lost_computer_is_back() {
    let pair = two();
    let mut app = on_both(&pair);
    use_elsewhere(&mut app, "local.claude@work");
    row_so(&mut app, "claude@work", |now| now.contains("ANTHROPIC_API_KEY"));
    let lists = || ["layout", "agents", "status"].map(|list| pair.there.ok(&[list]));
    let before = lists();
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    let gate = super::computers::cut_off(&mut app, &pair);
    row_so(&mut app, "claude@work", |now| now.contains("studio is not connected. It goes on once it is back."));
    std::fs::write(gate, []).unwrap();
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    // The Core there gives way to another, as when Moonship is updated: it
    // is in no list of that one either.
    pair.there.ok(&["handoff"]);
    assert_eq!(lists(), before);
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    // The same one: nothing was begun again, and no page opened twice.
    paste_code(&mut app, "right#state");
    see(&mut app, " | 1 Account Is Ready on studio\n");
    assert_eq!((begun(&pair.there).len(), pages(&mut app).len()), (1, 1));
}

/// A computer that is away for longer is connected anew, by another way.
/// The sign-in went on there meanwhile, to its end or not.
#[test]
fn a_sign_in_is_seen_by_the_new_way_where_its_computer_was_connected_anew() {
    let pair = two();
    let mut app = on_both(&pair);
    open_card(&mut app);
    app.click("button agents-elsewhere-tick codex");
    row_so(&mut app, "codex", |now| now.starts_with("off | "));
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    let away = |app: &mut App, id: &str| {
        pair.here.ok(&["bridge", "disconnect", "studio"]);
        // Given up by the window, and the card says the same of it still.
        until(|| super::computers::offline(app));
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(row(app, id).split(" | ").last(), Some("studio is not connected. It goes on once it is back."));
    };
    let back = || drop(pair.run(&["bridge", "connect", "studio"]));
    away(&mut app, "claude@work");
    back();
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | ") && now.contains("Then paste the code here."));
    assert_eq!((begun(&pair.there).len(), pages(&mut app).len()), (1, 1));
    paste_code(&mut app, "right#state");
    row_so(&mut app, "claude@work", |now| now == "updated | Work | Signed in as alex@northwind.example");
    // The next came through while nobody here could hear it.
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    let terminal = line(&mut app, "agents-elsewhere-cells studio ").split(' ').nth(2).unwrap().to_owned();
    away(&mut app, "claude@agency");
    pair.there.ok(&["write", &terminal, "right#state\r"]);
    until(|| pair.there.0.join(".config/moonship/homes/claude-agency/signed-in").exists());
    back();
    see(&mut app, " | 2 Accounts Are Ready on studio\n");
    row_so(&mut app, "claude@agency", |now| now == "updated | Agency | Signed in as studio@agency.example");
    assert_eq!((begun(&pair.there).len(), pages(&mut app).len()), (2, 2));
}

#[test]
fn a_page_of_nobody_known_opens_only_as_it_is_pressed_for() {
    let pair = two();
    std::fs::write(pair.there.0.join("other-page"), "https://sign-in.example/authorize?login_hint=alex").unwrap();
    let mut app = on_both(&pair);
    use_elsewhere(&mut app, "local.claude@agency");
    row_so(&mut app, "claude@agency", |now| now.starts_with("on | "));
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@agency", |now| now.contains("The page below is at an address Moonship does not know."));
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert!(pages(&mut app).is_empty());
    app.click("button agents-elsewhere-page");
    until(|| pages(&mut app) == ["https://sign-in.example/authorize?login_hint=alex"]);
}

/// The card at its one sign-in, with the code on the clipboard that its page
/// showed.
fn asked_for_the_code(app: &mut App) {
    use_elsewhere(app, "local.claude@agency");
    row_so(app, "claude@agency", |now| now.starts_with("on | "));
    // Nothing takes it here.
    app.ask("paste right#state");
    app.click("button agents-elsewhere-add");
    row_so(app, "claude@agency", |now| now.starts_with("asks | "));
    until(|| pages(app).len() == 1);
}

/// Where the card shows the lines of its Terminal.
fn cells(app: &mut App) -> [i32; 4] {
    let line = line(app, "agents-elsewhere-cells studio ");
    let mut numbers = line.split(' ').skip(3).map(|n| n.parse().unwrap());
    std::array::from_fn(|_| numbers.next().unwrap())
}

#[test]
fn the_address_in_the_card_opens_with_the_key_that_opens_a_link_in_every_terminal() {
    let pair = two();
    let mut app = on_both(&pair);
    asked_for_the_code(&mut app);
    let held = if cfg!(target_os = "linux") { "control" } else { "command" };
    let [x, y, _, high] = cells(&mut app);
    // Its lines from the first.
    let link = (y + 6..y + high).step_by(12).find(|y| {
        app.ask(&format!("click {} {y} 0 {held}", x + 60));
        pages(&mut app).len() == 2
    });
    let link = link.unwrap_or_else(|| panic!("nothing opened: {}", app.scene()));
    assert_eq!(pages(&mut app)[0], pages(&mut app)[1]);
    // Pressed alone it is the Terminal's, as anywhere.
    app.ask(&format!("click {} {link} 0", x + 60));
    assert_eq!(pages(&mut app).len(), 2);
}

/// In other Terminals the key is their program's.
#[cfg(target_os = "linux")]
#[test]
fn control_and_v_paste_the_code_into_the_card() {
    let pair = two();
    let mut app = on_both(&pair);
    asked_for_the_code(&mut app);
    super::keys::key(&mut app, 0x9, 1 << 18, "v");
    send_key(&mut app, 0x24, 0);
    see(&mut app, " | 1 Account Is Ready on studio\n");
}

#[test]
fn the_menu_of_the_cards_terminal_pastes_into_it() {
    let pair = two();
    let mut app = on_both(&pair);
    asked_for_the_code(&mut app);
    super::dropping::clipboard_waits(&mut app);
    // The keys are not the Terminal's: what is pasted from its menu is.
    send_key(&mut app, 0x35, 0);
    until(|| !line(&mut app, "button agents-elsewhere-terminal ").contains(" focused "));
    let [x, y, wide, high] = cells(&mut app);
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 1 {} {}", x + wide - 20, y + high - 10));
    }
    super::links::press_row(&mut app, "", "Paste");
    send_key(&mut app, 0x24, 0);
    super::dropping::clipboard_answers(&mut app);
    see(&mut app, " | 1 Account Is Ready on studio\n");
}

#[test]
fn search_leads_to_the_card_and_a_computer_of_before_is_updated_first() {
    let pair = Pair::earlier("0.42");
    furnish(&pair.here, PROFILES, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example"), (".claude-agency", "studio@agency.example"), (".codex", "alex@example.com")]);
    furnish(&pair.there, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, &format!("\nagents-lacking | 3 accounts of {} are not on studio. Update Moonship there first.\n", this()));
    assert!(line(&mut app, "button agents-elsewhere-add-them ").ends_with(" | Update Moonship"), "{}", app.scene());
    let menu = app.menu_from("button agents-more studio");
    assert!(menu.iter().any(|row| row == "Update Moonship on studio"), "{menu:?}");
    drop(app);
    let pair = two();
    let mut app = on_both(&pair);
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch everything ");
    app.ask("commit account another computer");
    until(|| app.picks().iter().any(|row| row.trim_start_matches('*').starts_with("Use an Account on Another Computer…")));
    send_key(&mut app, 0x24, 0);
    see(&mut app, "\nagents-elsewhere ");
    see(&mut app, " | Add 3 Accounts\n");
}

/// Sign In… of an account on another computer leads to the same card, so
/// that its page opens here; and so does Sign In Again…, as who was signed
/// in to it before.
#[test]
fn signing_in_to_an_account_on_another_computer_opens_its_page_here() {
    let pair = Pair::new();
    furnish(&pair.here, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
    furnish(&pair.there, "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\n", &[(".claude", "alex@example.com")]);
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, "\nbutton agents-row-sign-in studio.claude@work ");
    let before = pair.there.ok(&["layout"]);
    app.click("button agents-row-sign-in studio.claude@work");
    row_so(&mut app, "claude@work", |now| now == "asks | Work | In your browser, press Authorize. Then paste the code here.");
    until(|| pages(&mut app).len() == 1);
    std::fs::write(pair.there.0.join("authorizes"), "alex@northwind.example\n").unwrap();
    assert!(line(&mut app, "button agents-elsewhere-later ").ends_with(" | Cancel"), "{}", app.scene());
    paste_code(&mut app, "right#state");
    see(&mut app, " | 1 Account Is Ready on studio\n");
    app.click("button agents-elsewhere-done");
    // The page is at the account; again, with its address.
    see(&mut app, "\nbutton agents-sign-in studio.claude@work ");
    let who = "alex@northwind.example";
    see(&mut app, who);
    std::fs::write(pair.there.0.join("authorizes"), "kim@elsewhere.example\n").unwrap();
    app.click("button agents-sign-in studio.claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | ") && now.contains("Authorize"));
    until(|| pages(&mut app).len() == 2);
    assert_eq!(begun(&pair.there)[1], format!(".claude-work auth login --email {who} browser=true"));
    paste_code(&mut app, "right#state");
    row_so(&mut app, "claude@work", |now| now.contains(&format!("Signed in as kim@elsewhere.example. Before, it was {who}.")));
    app.click("button agents-elsewhere-keep claude@work");
    see(&mut app, " | 1 Account Is Ready on studio\n");
    // Nothing of here went there, nor was a Terminal of it opened.
    assert_eq!(profiles_of(&pair.there).matches("name = ").count(), 2);
    assert_eq!(pair.there.ok(&["layout"]), before);
}

/// So does Sign In… of the usage card, once that computer has told that it
/// can; one whose Moonship is of before has a Terminal opened there, as
/// ever.
#[test]
fn the_usage_cards_sign_in_asks_its_computer_first_and_one_of_before_opens_a_terminal() {
    for (pair, can) in [(Pair::new(), true), (Pair::earlier("0.42"), false)] {
        furnish(&pair.here, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
        furnish(&pair.there, "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\n", &[(".claude", "alex@example.com")]);
        let mut app = on_both(&pair);
        app.back_to("studio.Orbit");
        see(&mut app, "\nfoot-account ");
        let account = line(&mut app, "foot-account ").split(' ').nth(1).unwrap().to_owned();
        app.click(&format!("foot-account {account}"));
        see(&mut app, "\nbutton usage-sign-in studio.claude@work ");
        let before = pair.there.ok(&["layout"]);
        app.click("button usage-sign-in studio.claude@work");
        if can {
            row_so(&mut app, "claude@work", |now| now == "asks | Work | In your browser, press Authorize. Then paste the code here.");
            until(|| pages(&mut app).len() == 1);
            assert_eq!(pair.there.ok(&["layout"]), before);
        } else {
            until(|| pair.there.ok(&["layout"]) != before);
            assert!(!app.scene().contains("\nagents-elsewhere ") && pages(&mut app).is_empty(), "{}", app.scene());
        }
    }
}

/// So has one whose Moonship is this one while an update left its Core of
/// before behind: it is asked for nothing it does not know.
#[test]
fn a_core_left_behind_there_by_an_update_has_the_sign_in_in_a_terminal() {
    let pair = Pair::new();
    furnish(&pair.here, "[claude]\nname = Personal\n\n[claude@agency]\nname = Agency\nhome = ~/.claude-agency\n", &[(".claude", "alex@example.com"), (".claude-agency", "studio@agency.example")]);
    furnish(&pair.there, "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\n", &[(".claude", "alex@example.com")]);
    pair.there.ok(&["projects", "list"]);
    super::own_window::core_of_before(&pair.there);
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, &format!("\nagents-lacking | 1 account of {} is not on studio. Update Moonship there first.\n", this()));
    see(&mut app, "\nbutton agents-row-sign-in studio.claude@work ");
    let before = pair.there.ok(&["layout"]);
    app.click("button agents-row-sign-in studio.claude@work");
    until(|| pair.there.ok(&["layout"]) != before);
    assert!(!app.scene().contains("\nagents-elsewhere ") && pages(&mut app).is_empty(), "{}", app.scene());
}

/// So does Return on the new work page with an account of another computer
/// that is signed out: what is written waits there, and once the card was
/// left the page says no more that a sign-in goes on.
#[test]
fn return_on_the_new_work_page_opens_the_sign_in_of_another_computer_here() {
    use super::starting::{chip, new_card, note_of, words};
    let pair = Pair::new();
    furnish(&pair.here, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
    furnish(&pair.there, "", &[]);
    github_fixture(&pair.there);
    let mut app = on_both(&pair);
    app.back_to("studio.Orbit");
    new_card(&mut app);
    until(|| chip(&mut app, "agent") == "Claude Code | Sign in");
    app.ask("commit Fix the login");
    let waits = "Not signed in. Your words wait here.";
    until(|| note_of(&mut app).is_some_and(|(_, says)| says == waits));
    let before = pair.there.ok(&["layout"]);
    send_key(&mut app, 0x24, 0);
    row_so(&mut app, "claude", |now| now.starts_with("asks | "));
    until(|| pages(&mut app).len() == 1);
    assert_eq!(pair.there.ok(&["layout"]), before);
    app.click("button agents-elsewhere-later");
    app.back_to("studio.Orbit");
    new_card(&mut app);
    assert_eq!(words(&mut app), "Fix the login");
    until(|| note_of(&mut app).is_some_and(|(_, says)| says == waits));
}

/// Each computer tells by itself what became of a plan it uses. One used on
/// two rings once, by whatever name each has it, and as the computer in
/// front told it; two accounts of one name ring each.
#[test]
fn news_of_a_plan_used_on_two_computers_ring_once() {
    use super::own_window::{keys_to, open, project, rings};
    let pair = Pair::new();
    let profiles = |work: &str| format!("[claude]\nname = Personal\n\n[claude@work]\nname = {work}\nhome = ~/.claude-work\n\n[claude@side]\nname = Side\nhome = ~/.claude-side\n");
    furnish(&pair.here, &profiles("Work"), &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example"), (".claude-side", "alex@side.example")]);
    furnish(&pair.there, &profiles("Job"), &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example"), (".claude-side", "kim@elsewhere.example")]);
    std::fs::write(pair.here.0.join("config/settings"), "ring-renewed = sound system\nring-resets = sound system\nagent-updates = off\n").unwrap();
    terminal_in(&pair.there, "Orbit", "Shell");
    terminal_in(&pair.here, "Orbit", "Shell");
    // What came before the window stands in the bell's list and rings not.
    pair.here.ok(&["list", "notify", "renewed", "Claude Code · Work can work again", "Its week renewed.", "", "0", "", "before"]);
    let mut app = App::notified(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("notify-auth granted");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    open(&mut app, &project(&pair.there, "Orbit"));
    app.back_to("local.Orbit");
    // The page asks every account who it is.
    open_page(&mut app);
    for (computer, of) in [("local", "claude@side"), ("studio", "claude@side"), ("local", "claude@work"), ("studio", "claude@work")] {
        app.click(&format!("agents-tab {computer}"));
        see(&mut app, &format!("\nagents-account {computer}.{of} "));
        until(|| line(&mut app, &format!("agents-account {computer}.{of} ")).contains(" | Max"));
    }
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\npane ");
    keys_to(&mut app, None);
    until(|| line(&mut app, "button bell ").contains("Notifications 1"));
    assert_eq!(app.ask("notifications").trim(), "ok");
    let mut told = |host: &Client, comes: bool, kind: &str, title: &str| {
        let before = app.ask("notifications-removed").len();
        let (sounds, posted) = rings(&mut app, comes, || drop(host.ok(&["list", "notify", kind, title, "Its week renewed.", "", "0", "", title])));
        assert!(sounds.is_empty(), "{sounds:?}");
        (posted.iter().map(|line| if line.ends_with('*') { "sounds" } else { "silent" }).collect::<Vec<_>>(), app.ask("notifications-removed").len() > before)
    };
    assert_eq!(told(&pair.here, true, "renewed", "Claude Code · Work can work again"), (vec!["sounds"], false));
    assert_eq!(told(&pair.there, false, "renewed", "Claude Code · Job can work again"), (vec![], false));
    // Two accounts, though of one name.
    assert_eq!(told(&pair.here, true, "renewed", "Claude Code · Side can work again"), (vec!["sounds"], false));
    assert_eq!(told(&pair.there, true, "renewed", "Claude Code · Side can work again"), (vec!["sounds"], false));
    // Whose it is nobody knows here: by its words.
    assert_eq!(told(&pair.here, true, "resets", "A banked reset of Codex ends today at 18:00"), (vec!["sounds"], false));
    assert_eq!(told(&pair.there, false, "resets", "A banked reset of Codex ends today at 18:00"), (vec![], false));
    // The computer in front tells it later: that one stays.
    assert_eq!(told(&pair.there, true, "resets", "A banked reset of Claude Code · Personal ends today at 18:00"), (vec!["sounds"], false));
    assert_eq!(told(&pair.here, true, "resets", "A banked reset of Claude Code · Personal ends today at 18:00"), (vec!["silent"], true));
}

/// Noon, `days` from today by this computer's clock, in seconds since 1970,
/// and that day as the page says it: "24 January".
fn day(days: i64) -> (u64, String) {
    let told = |args: &[&str]| String::from_utf8(Command::new("date").args(args).output().unwrap().stdout).unwrap().trim().to_owned();
    let noon = told(&["+%H:%M:%S"]).split(':').map(|part| part.parse::<i64>().unwrap()).zip([3600, 60, 1]).map(|(n, of)| n * of).sum::<i64>();
    let at = told(&["+%s"]).parse::<i64>().unwrap() - noon + 43_200 + days * 86_400;
    let whole = |format: &str| if cfg!(target_os = "macos") { told(&["-r", &at.to_string(), format]) } else { told(&["-d", &format!("@{at}"), format]) };
    (at as u64, format!("{} {}", whole("+%d").trim_start_matches('0'), ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][whole("+%m").parse::<usize>().unwrap() - 1]))
}

/// What the agent's program tells of its login's end is on the account's
/// page, and on its row in the last days of it; the usage card says that
/// what an account has left there is the plan's it has here.
#[test]
fn an_account_says_until_when_it_is_signed_in_and_that_its_plan_is_the_one_of_here() {
    let pair = two();
    let ends = |host: &Client, home: &str, at: u64| std::fs::write(host.0.join(home).join("ends"), at.to_string()).unwrap();
    let ((later, later_day), (soon, soon_day)) = (day(20), day(2));
    ends(&pair.here, ".claude", later);
    ends(&pair.here, ".claude-work", soon);
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab local");
    app.click("agents-account local.claude");
    see(&mut app, &format!("Signed in until {later_day}"));
    app.click("agents-account local.claude@work");
    see(&mut app, &format!("This sign-in ends on {soon_day}. Sign in again before then."));
    assert!(line(&mut app, "agents-account local.claude@work ").contains(&format!("Sign-in ends {soon_day}")), "{}", app.scene());
    assert!(!line(&mut app, "agents-account local.claude ").contains("Sign-in ends"), "{}", app.scene());
    // One that tells none says nothing of it.
    app.click("agents-account local.claude@agency");
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(!app.scene().contains("Signed in until"), "{}", app.scene());
    // Asked once for each, though the page asks what is left again.
    app.click("agents-tab studio");
    app.click("agents-tab local");
    std::thread::sleep(std::time::Duration::from_millis(600));
    let asked = std::fs::read_to_string(pair.here.0.join("statuses")).unwrap();
    assert_eq!(asked.lines().filter(|home| *home == ".claude-work").count(), 1, "{asked}");
    // The usage card, of the other computer.
    app.back_to("studio.Orbit");
    see(&mut app, "\nfoot-account ");
    let account = line(&mut app, "foot-account ").split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("foot-account {account}"));
    see(&mut app, "\nusage popover ");
    see(&mut app, &format!(" | Claude Code · Personal | Max · Same plan as on {}\n", this()));
}

/// Pictures of the card, each with what the seam says of it beside it:
/// made by hand on Linux, to be looked at.
#[test]
#[ignore = "takes pictures: ACCOUNTS_PICTURES=FOLDER cargo test --test bridges -- --ignored accounts_elsewhere"]
fn pictures_of_accounts_that_go_to_another_computer() {
    let folder = std::path::PathBuf::from(std::env::var_os("ACCOUNTS_PICTURES").expect("ACCOUNTS_PICTURES"));
    std::fs::create_dir_all(&folder).unwrap();
    let take = |app: &mut App, name: &str| {
        for size in ["1280 800", "760 760", "480 760"] {
            app.ask(&format!("resize {size}"));
            std::thread::sleep(std::time::Duration::from_millis(400));
            for theme in ["dark", "light"] {
                app.ask(&format!("appearance {theme}"));
                std::thread::sleep(std::time::Duration::from_millis(350));
                app.ask(&format!("theme {theme}"));
                std::thread::sleep(std::time::Duration::from_millis(250));
                let name = format!("{name}-{}-{theme}", size.split(' ').next().unwrap());
                app.ask(&format!("frame {}", folder.join(format!("{name}.png")).display()));
                std::fs::write(folder.join(format!("{name}.txt")), app.scene()).unwrap();
            }
        }
        app.ask("resize 1280 800");
        std::thread::sleep(std::time::Duration::from_millis(300));
    };
    let pair = two();
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, "\nagents-lacking | ");
    take(&mut app, "01-line");
    app.click("button agents-elsewhere-add-them");
    row_so(&mut app, "claude@work", |now| now.contains("ANTHROPIC_API_KEY"));
    take(&mut app, "02-choosing");
    app.click("button agents-elsewhere-add");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    take(&mut app, "03-signing");
    std::fs::write(pair.there.0.join("authorizes"), "alex@example.com\n").unwrap();
    paste_code(&mut app, "right#state");
    row_so(&mut app, "claude@work", |now| now.contains("Signed in as alex@example.com."));
    take(&mut app, "04-another");
    std::fs::remove_file(pair.there.0.join("authorizes")).unwrap();
    app.click("button agents-elsewhere-again claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | ") && now.contains("Authorize"));
    paste_code(&mut app, "wrong#state");
    row_so(&mut app, "claude@work", |now| now.starts_with("failed | "));
    take(&mut app, "05-ended");
    app.click("button agents-elsewhere-again claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    paste_code(&mut app, "right#state");
    row_so(&mut app, "claude@agency", |now| now.starts_with("asks | "));
    paste_code(&mut app, "right#state");
    row_so(&mut app, "codex", |now| now.starts_with("asks | "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    take(&mut app, "06-codex");
    std::fs::write(pair.there.0.join("typed"), "").unwrap();
    see(&mut app, "\nbutton agents-elsewhere-done ");
    take(&mut app, "07-done");
    app.click("button agents-elsewhere-done");
    see(&mut app, "\nagents-account studio.claude@work ");
    take(&mut app, "08-after");
    drop(app);
    // One that is there and set otherwise, and its sign-in anew; logins that
    // end; the usage card; and a computer whose Moonship is of before.
    let pair = Pair::new();
    let logins = [(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example")];
    let here = "[claude]\nname = Personal\ncolour = blue\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = orange\nmodel = claude-opus-5-5\neffort = high\nenvironment = HTTPS_PROXY=http://proxy.example.com:3128 ANTHROPIC_API_KEY=lab-key-of-here\n";
    furnish(&pair.here, here, &logins);
    furnish(&pair.there, "[claude]\nname = Personal\ncolour = blue\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = teal\nmodel = claude-sonnet-5\narguments = --verbose\n", &logins);
    for (home, days) in [(".claude", 20), (".claude-work", 2)] {
        std::fs::write(pair.here.0.join(home).join("ends"), day(days).0.to_string()).unwrap();
    }
    let mut app = on_both(&pair);
    use_elsewhere(&mut app, "local.claude@work");
    see(&mut app, "\nbutton agents-elsewhere-take claude@work ");
    app.click("button agents-elsewhere-take claude@work");
    see(&mut app, "Copy ANTHROPIC_API_KEY to studio too");
    take(&mut app, "09-settings");
    app.click("button agents-elsewhere-cancel");
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "This sign-in ends on ");
    take(&mut app, "10-ends");
    app.click("agents-tab studio");
    app.click("agents-account studio.claude@work");
    see(&mut app, "\nbutton agents-sign-in studio.claude@work ");
    app.click("button agents-sign-in studio.claude@work");
    row_so(&mut app, "claude@work", |now| now.starts_with("asks | "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    take(&mut app, "11-again");
    app.click("button agents-elsewhere-later");
    app.back_to("studio.Orbit");
    see(&mut app, "\nfoot-account ");
    let account = line(&mut app, "foot-account ").split(' ').nth(1).unwrap().to_owned();
    app.click(&format!("foot-account {account}"));
    see(&mut app, " | Max · Same plan as on ");
    take(&mut app, "12-usage");
    drop(app);
    let pair = Pair::earlier("0.42");
    furnish(&pair.here, PROFILES, &[(".claude", "alex@example.com"), (".claude-work", "alex@northwind.example"), (".claude-agency", "studio@agency.example"), (".codex", "alex@example.com")]);
    furnish(&pair.there, "[claude]\nname = Personal\n", &[(".claude", "alex@example.com")]);
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, "\nagents-lacking | ");
    take(&mut app, "13-earlier");
    drop(app);
    // Updates of its agents over the list, and what is missing under it.
    let pair = two();
    std::fs::remove_file(pair.there.0.join(".local/bin/codex")).unwrap();
    super::versions::codex(&pair.there.0, "0.178.0", "0.179.0");
    crate::stand_ins::pi_by_npm(&pair.there.0, "1.9.0", "1.10.0");
    std::fs::write(pair.there.0.join("update-waits"), "").unwrap();
    let mut app = on_both(&pair);
    open_page(&mut app);
    app.click("agents-tab studio");
    see(&mut app, "\nagents-lacking | 2 accounts of ");
    until(|| app.scene().lines().any(|line| line.starts_with("button agents-update-all ") && line.contains("Update 2 Agents")));
    app.click("button agents-update-all studio");
    see(&mut app, "\nagents-going ");
    std::thread::sleep(std::time::Duration::from_millis(800));
    take(&mut app, "14-updating");
    drop(app);
    // Accounts that work without asking, which the card says of each.
    let pair = Pair::new();
    let here = ["[claude]\nname = Personal\ncolour = blue\n", &asks_nothing("b", "B", "colour = orange\nmodel = claude-opus-5-5\neffort = high\n"), &asks_nothing("c", "C", "colour = purple\n"), &asks_nothing("d", "D", "")].concat();
    let homes = ["b", "c", "d"].map(|slug| (format!(".config/moonship/homes/claude-{slug}"), format!("{slug}@northwind.example")));
    furnish(&pair.here, &here, &[&[(".claude", "alex@example.com")][..], &homes.iter().map(|(home, who)| (home.as_str(), who.as_str())).collect::<Vec<_>>()].concat());
    furnish(&pair.there, "[claude]\nname = Personal\ncolour = blue\n", &[(".claude", "alex@example.com")]);
    let mut app = on_both(&pair);
    press_line(&mut app);
    row_so(&mut app, "claude@d", |now| now.contains(ASKS_NOTHING));
    take(&mut app, "15-asks-nothing");
}
