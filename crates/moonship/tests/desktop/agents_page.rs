//! The Agents page and the usage popover over the bar: a sheet with a tab
//! for each computer, the accounts of the chosen one, and what the chosen
//! account has left, how it signs in, what it starts with and its version;
//! every change goes to its own computer. Stand-ins take the agents'
//! places, a folder the addresses' that tell the newest versions, and a
//! clock the test sets the page's.
use super::*;
use crate::stand_ins::{link, program, release, updatable};
use std::path::Path;

const TAB: u16 = 0x30;
const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;
const DELETE: u16 = 0x33;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;
const SHIFT: usize = 0x20000;
const FIVE: &str = " | 5 hours | ";

/// Claude Code's plan as its stand-in tells it, with Opus 5.5 and Sonnet 5
/// as the models it lists: five hours with 90% left
/// that start anew at `five`, a week with `USED` of it used and an Opus
/// week with 94% left that start anew at `week`.
fn plan(five: u64, week: u64) -> String {
    let at = |seconds: u64| format!("@{seconds}");
    let iso = |seconds: u64| format!("$(/bin/date -u -r {seconds} '+%Y-%m-%dT%H:%M:%S+00:00' 2>/dev/null || /bin/date -u -d {} '+%Y-%m-%dT%H:%M:%S+00:00')", at(seconds));
    format!(
        r#"#!/bin/sh
# What it has used may be told anew in a file, as a later reading.
[ -f "$HOME/used-now" ] && USED=$(cat "$HOME/used-now")
echo "${{USED-none}}" >> "$HOME/plans-asked"
five={}; week={}
# Its Opus week tells when it starts anew unless NO_RESET says not.
if [ -n "$NO_RESET" ]; then opus=null; else opus="\"$week\""; fi
# Who is signed in: another address in a folder of its own.
who=someone; [ -n "$CLAUDE_CONFIG_DIR" ] && who=work
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{{"type":"control_response","response":{{"subtype":"success","request_id":"init","response":{{"account":{{"email":"'"$who"'@example.com","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}},"models":[{{"value":"default","resolvedModel":"claude-opus-5-5"}},{{"value":"opus","resolvedModel":"claude-opus-5-5","displayName":"Opus 5.5","supportedEffortLevels":["low","medium","high","xhigh","max"]}},{{"value":"sonnet","resolvedModel":"claude-sonnet-5","displayName":"Sonnet 5","supportedEffortLevels":["low","medium","high"]}}]}}}}}}' ;;
    *'"get_usage"'*) echo '{{"type":"control_response","response":{{"subtype":"success","request_id":"usage","response":{{"subscription_type":"max","rate_limits_available":true,"rate_limits":{{"five_hour":null,"limits":[{{"kind":"five_hour","group":"session","percent":10,"resets_at":"'"$five"'","scope":null,"is_active":false}},{{"kind":"weekly_all","group":"weekly","percent":'"$USED"',"resets_at":"'"$week"'","scope":null,"is_active":true}},{{"kind":"weekly_scoped","group":"weekly","percent":6,"resets_at":'"$opus"',"scope":{{"model":{{"display_name":"Opus"}}}},"is_active":false}}]}}}}}}}}' ;;
  esac
done
"#,
        iso(five),
        iso(week)
    )
}

/// Codex's `app-server`: a plan with five hours all left and a week with
/// 59% left.
fn codex_server(five: u64, week: u64) -> String {
    format!(
        r#"#!/bin/sh
[ "$1" = app-server ] || exit 3
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{{"id":1,"result":{{"userAgent":"stand-in"}}}}' ;;
    *'"account/read"'*) echo '{{"id":4,"result":{{"account":{{"type":"chatgpt","email":"codex@example.com","planType":"plus"}},"requiresOpenaiAuth":true}}}}' ;;
    *'"account/rateLimits/read"'*) echo '{{"id":2,"result":{{"rateLimits":{{"limitId":"codex","planType":"plus","primary":{{"usedPercent":0,"windowDurationMins":300,"resetsAt":{five}}},"secondary":{{"usedPercent":41,"windowDurationMins":10080,"resetsAt":{week}}}}}}}}}' ;;
    *'"getAuthStatus"'*) echo '{{"id":3,"result":{{"authMethod":null,"authToken":null,"requiresOpenaiAuth":true}}}}' ;;
  esac
done
"#
    )
}

/// Antigravity, signed out: it lists no model and tells no plan.
const AGY: &str = "#!/bin/sh\ncase \"$1\" in --version) echo 1.6.0; exit 0;; models) exit 1;; usage) echo 'Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.' >&2; exit 1;; esac\nexec cat\n";

/// The lab on `home`, as the clock says `now`: Claude Code's Personal 12%
/// left and Work 81%, both current; Codex 59% and behind, which Moonship updates;
/// Pi on its own key and behind, whose command is the person's; Antigravity
/// signed out; OpenCode not installed.
fn lab(home: &Path, now: u64) {
    // In 2 h 48 m, and the Sunday after at 06:00 UTC.
    let five = now + 2 * 3600 + 48 * 60;
    let days = now / 86_400;
    let sunday = (days + 7 - (days + 4) % 7) * 86_400 + 6 * 3600;
    program(&home.join("plan.sh"), &plan(five, sunday));
    let claude = home.join(".local/share/claude/versions/2.1.352");
    updatable(&claude, "2.1.352 (Claude Code)", "2.1.352", "2.1.352", &format!("exec /bin/sh '{}' \"$@\"", home.join("plan.sh").display()));
    link(&home.join(".local/bin/claude"), &claude);
    release(&home.join("releases"), "downloads.claude.ai/claude-code-releases/latest", "2.1.352\n");
    program(&home.join("codex-server.sh"), &codex_server(now + 4 * 3600 + 24 * 60, sunday + 4 * 86_400 + 16 * 3600));
    let folder = "0.178.0-aarch64-apple-darwin";
    let codex = home.join(format!(".codex/packages/standalone/releases/{folder}/bin/codex"));
    updatable(&codex, "codex-cli 0.178.0", "0.178.0", "0.179.0", &format!("exec /bin/sh '{}' \"$@\"", home.join("codex-server.sh").display()));
    link(&home.join(".codex/packages/standalone/current"), Path::new(&format!("releases/{folder}")));
    link(&home.join(".local/bin/codex"), &home.join(".codex/packages/standalone/current/bin/codex"));
    release(&home.join("releases"), "releases.openai.com/codex/channels/latest", r#"{"tag_name":"rust-v0.179.0","name":"0.179.0","assets":[]}"#);
    let pi = home.join("npm/lib/node_modules/@earendil-works/pi-coding-agent/dist/cli.js");
    program(&pi, "#!/bin/sh\n[ \"$1\" = --version ] && echo 1.9.0\n");
    link(&home.join(".local/bin/pi"), &pi);
    release(&home.join("releases"), "registry.npmjs.org/@earendil-works/pi-coding-agent/latest", r#"{"name":"@earendil-works/pi-coding-agent","version":"1.10.0"}"#);
    program(&home.join(".local/bin/agy"), AGY);
    std::fs::create_dir_all(home.join(".config/moonship/homes/claude-work")).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    let profiles = "[claude]\nname = Personal\nenvironment = USED=88\n\n[claude@work]\nname = Work\nhome = ~/.config/moonship/homes/claude-work\nenvironment = USED=19\nmodel = claude-opus-5-5\neffort = high\narguments = --chrome\n";
    std::fs::write(home.join("config/profiles"), profiles).unwrap();
}

/// `command`, which reaches no network: any address it asks fails.
fn guarded(command: &mut std::process::Command) -> &mut std::process::Command {
    for proxy in ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
        command.env(proxy, "http://127.0.0.1:9");
    }
    command.env_remove("no_proxy").env_remove("NO_PROXY")
}

/// A window on this computer, the key window, its page's clock at `now`,
/// with a Terminal in Orbit in front.
fn window(host: &Client, now: u64, size: (u32, u32)) -> App {
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let out = guarded(&mut host.command(&["open", "--", "cat"])).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    app.ask(&format!("resize {} {}", size.0, size.1));
    app.ask(&format!("clock {now}"));
    until(|| app.scene().contains("\npane 1 "));
    app.ask("focus in");
    app
}

/// Now, as the page's clock is set: a few minutes on, so that what was read
/// is a few minutes old.
fn clock() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() + 4 * 60 + 10
}

/// The line of the window's scene that begins so.
fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// Waits for the line that begins so to end so.
#[track_caller]
fn reads(app: &mut App, start: &str, end: &str) {
    let deadline = patience();
    while !line(app, start).ends_with(end) {
        assert!(std::time::Instant::now() < deadline, "{start}… never ends with {end:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Waits for a line that begins so and has `has` in it.
#[track_caller]
fn holds(app: &mut App, start: &str, has: &str) {
    let deadline = patience();
    while !lines(app, start).iter().any(|line| line.contains(has)) {
        assert!(std::time::Instant::now() < deadline, "{start}… never holds {has:?}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// The lines of the scene that begin so.
fn lines(app: &mut App, start: &str) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with(start)).map(str::to_owned).collect()
}

/// The profiles file of a computer.
fn profiles_file(home: &Path) -> String {
    std::fs::read_to_string(home.join("config/profiles")).unwrap_or_default()
}

/// Opens the page from the settings, as Set Up Agents does.
#[track_caller]
fn open_page(app: &mut App) {
    app.ask("settings");
    app.settings_to_agents();
    see(app, "\nagents page ");
}

/// Waits for the lab to be read: the account on the bar with its limits.
#[track_caller]
fn read_lab(app: &mut App) {
    let deadline = patience();
    while lines(app, "foot-account ").is_empty() || lines(app, "foot-limit ").is_empty() {
        assert!(std::time::Instant::now() < deadline, "{}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Opens the usage card from the bar's account (0.31), and waits for every
/// account's reading in it.
#[track_caller]
fn open_card(app: &mut App) {
    let account = lines(app, "foot-account ").first().and_then(|line| line.split(' ').nth(1).map(str::to_owned)).unwrap_or_default();
    app.click(&format!("foot-account {account}"));
    see(app, "\nusage popover ");
}

/// Saves a frame and what the seam said of it, as `name`.
fn picture(app: &mut App, dir: &Path, name: &str) {
    std::thread::sleep(std::time::Duration::from_millis(250));
    let frame = dir.join(format!("{name}.png"));
    app.ask(&format!("frame {}", frame.display()));
    std::fs::write(dir.join(format!("{name}.txt")), app.scene()).unwrap();
}

/// The pictures of the page in the lab, in the theme `AGENTS_THEME` names,
/// into the folder `AGENTS_PICTURES` names: none in a suite.
#[test]
#[ignore]
fn pictures_of_the_agents_page_and_the_usage_popover() {
    let dir = std::path::PathBuf::from(std::env::var("AGENTS_PICTURES").expect("AGENTS_PICTURES"));
    let theme = std::env::var("AGENTS_THEME").unwrap_or_else(|_| "oled".into());
    std::fs::create_dir_all(&dir).unwrap();
    let pair = Pair::new();
    let now = clock();
    lab(&pair.here.0, now);
    // Another computer, studio, with Claude Code.
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Ingest", "Shell");
    std::fs::write(pair.here.0.join("config/settings"), format!("theme = {theme}\n")).unwrap();
    let mut app = window(&pair.here, now, (1360, 850));
    read_lab(&mut app);
    let named = |name: &str| format!("{theme}-{name}");
    // The popover over the bar, from Claude Code's chip.
    open_card(&mut app);
    holds(&mut app, "usage-out local.pi ", "tells no limits");
    picture(&mut app, &dir, &named("usage"));
    // The page, from Work's block.
    app.click("usage-block local.claude@work");
    see(&mut app, "\nagents page ");
    holds(&mut app, "agents-version local.claude@work ", "Up to date");
    picture(&mut app, &dir, &named("agents-reading"));
    app.click("agents-account local.codex");
    holds(&mut app, "agents-version local.codex ", "0.179.0 is out");
    picture(&mut app, &dir, &named("agents-update"));
    app.click("agents-account local.agy");
    see(&mut app, "\nbutton agents-sign-in local.agy ");
    picture(&mut app, &dir, &named("agents-signed-out"));
    app.click("agents-account local.pi");
    holds(&mut app, "agents-says local.pi ", "own key");
    picture(&mut app, &dir, &named("agents-own-key"));
    app.click("agents-missing local.opencode");
    picture(&mut app, &dir, &named("agents-not-installed"));
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    // The detail with two variables, while its program is changed, and a
    // program refused.
    to_variables(&mut app);
    app.click("agents-field env-name +");
    app.ask("commit HTTPS_PROXY");
    send_key(&mut app, RETURN, 0);
    app.ask("commit http://proxy:3128");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    settled(&mut app);
    picture(&mut app, &dir, &named("agents-variables"));
    wheel_detail(&mut app, 40);
    app.click("button agents-change-program local.claude@work");
    app.ask("command 21");
    app.ask("commit ~/bin/claude-nightly");
    picture(&mut app, &dir, &named("agents-program"));
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents-refused local.claude@work ");
    picture(&mut app, &dir, &named("agents-program-refused"));
    send_key(&mut app, ESCAPE, 0);
    // What a computer refuses, under its field.
    until(|| !app.scene().contains("\nagents-field program "));
    app.click("agents-field arguments");
    app.ask("command 21");
    app.ask("commit --resume x");
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents-refused local.claude@work ");
    picture(&mut app, &dir, &named("agents-refused"));
    // The form that makes a profile: empty, filled as the mock-up draws
    // it, with a sign-in of its own, and after Duplicate….
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    see(&mut app, "\nagents-new ");
    picture(&mut app, &dir, &named("agents-form-empty"));
    app.ask("commit Nightly");
    app.click("agents-field new-program");
    app.ask("commit ~/bin/claude-nightly");
    app.click("agents-field new-arguments");
    app.ask("commit --verbose");
    app.click("agents-field add");
    picture(&mut app, &dir, &named("agents-form-filled"));
    // Its program is not there: refused under its field, nothing made.
    app.click("button agents-form-add local.claude@work");
    holds(&mut app, "agents-refused local.claude@work ", " | Nothing to run at ~/bin/claude-nightly");
    picture(&mut app, &dir, &named("agents-form-refused"));
    app.click("button agents-new-sign-in local.own");
    holds(&mut app, "button agents-form-add ", " | Add and Sign In…");
    picture(&mut app, &dir, &named("agents-form-own"));
    app.click("button agents-new-sign-in local.folder");
    app.ask("commit ~/.claude-work");
    holds(&mut app, "button agents-form-add ", " | Add Profile");
    picture(&mut app, &dir, &named("agents-form-folder"));
    // Esc once on a form half filled: it asks.
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-says local.", " | Esc again leaves it, and what was typed.");
    picture(&mut app, &dir, &named("agents-form-escape"));
    // A variable being typed in the form's empty row.
    to_variables(&mut app);
    app.click("agents-field env-name +");
    holds(&mut app, "agents-field env-name + ", " focused");
    app.ask("commit HTTPS_PROXY");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " focused");
    app.ask("commit http://proxy:3128");
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " | http://proxy:3128");
    picture(&mut app, &dir, &named("agents-form-variable"));
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    // Codex chosen, whose usual sign-in has no name of its own, and Pi,
    // which has no sign-in of its own.
    app.click("button agents-new-agent local.codex");
    holds(&mut app, "button agents-new-agent local.codex ", " chosen ");
    picture(&mut app, &dir, &named("agents-form-codex"));
    app.click("button agents-new-agent local.pi");
    holds(&mut app, "button agents-new-agent local.pi ", " chosen ");
    picture(&mut app, &dir, &named("agents-form-pi"));
    leave_form(&mut app);
    app.click("agents-account local.claude@work");
    settled(&mut app);
    app.click("button agents-duplicate local.claude@work");
    see(&mut app, "\nagents-form add ");
    picture(&mut app, &dir, &named("agents-form-duplicate"));
    leave_form(&mut app);
    // Another computer's tab.
    if app.scene().contains("\nagents-tab studio ") {
        app.click("agents-tab studio");
        holds(&mut app, "agents-tab studio ", " chosen ");
        holds(&mut app, "agents-account studio.claude ", "Max");
        picture(&mut app, &dir, &named("agents-studio"));
    }
    // A window 700 points wide.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    app.ask("resize 700 850");
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    picture(&mut app, &dir, &named("agents-700"));
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    app.ask("commit Nightly");
    picture(&mut app, &dir, &named("agents-form-700"));
    app.click("button agents-new-sign-in local.folder");
    picture(&mut app, &dir, &named("agents-form-700-folder"));
    leave_form(&mut app);
    send_key(&mut app, ESCAPE, 0);
    app.ask("resize 1360 850");
    until(|| !app.scene().contains("\nagents page "));
    picture(&mut app, &dir, &named("bar"));
    // Right after Add and Sign In…: the page goes, and the agent starts in
    // a Terminal to sign in, as Sign in… starts it.
    open_page(&mut app);
    settled(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-new ");
    app.ask("commit Solo");
    app.click("button agents-new-sign-in local.own");
    let add = line(&mut app, "button agents-form-add ");
    assert!(add.ends_with(" | Add and Sign In…"), "{add}");
    app.click(&add.split(' ').take(3).collect::<Vec<_>>().join(" "));
    until(|| !app.scene().contains("\nagents page "));
    std::thread::sleep(std::time::Duration::from_millis(500));
    picture(&mut app, &dir, &named("agents-signing-in"));
    drop(app);
    // The form on a computer of before 0.27.
    let pair = Pair::earlier("0.26");
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Ingest", "Shell");
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), format!("theme = {theme}\n")).unwrap();
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude ", " | Claude Code | ");
    app.click("button agents-add studio");
    see(&mut app, "\nagents-form add studio ");
    app.ask("commit Remote");
    picture(&mut app, &dir, &named("agents-form-earlier"));
}

/// What of the page holds the focus: its kind and its name.
fn focus_of(app: &mut App) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|line| (line.starts_with("agents-") || line.starts_with("button agents-")) && line.split(" | ").next().is_some_and(|head| head.ends_with(" focused") || head.contains(" focused "))).unwrap_or_default();
    let words: Vec<&str> = line.trim_start_matches("button ").split(' ').take(2).collect();
    words.join(" ")
}

/// Leaves the form: Esc asks once where something was typed.
#[track_caller]
fn leave_form(app: &mut App) {
    for _ in 0..3 {
        if !app.scene().contains("\nagents-form add ") {
            return;
        }
        send_key(app, ESCAPE, 0);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    until(|| !app.scene().contains("\nagents-form add "));
}

/// Waits until no change of the page is on its way, so that the next is
/// taken: while one is, its account's controls take none; and until the
/// plan of one of the lab's accounts is told, which moves what is under it.
#[track_caller]
fn settled(app: &mut App) {
    let deadline = patience();
    let asked = |line: &str| ["claude", "claude@work", "codex"].iter().any(|id| line == format!("agents-says local.{id} | Asking what is left…"));
    let busy = |line: &str| (line.starts_with("agents-") || line.starts_with("button agents-")) && (line.contains(" sending") || line.contains(" held") || asked(line));
    while app.scene().lines().any(busy) {
        assert!(std::time::Instant::now() < deadline, "a change never arrives: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A form of a new profile left with something in it, by a press on a row,
/// on another section or on Settings' ×, is there again with New Profile…,
/// till Esc or Cancel lets go of it: only these say what goes.
#[test]
fn a_new_profiles_form_that_is_left_is_there_again_with_new_profile() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    let filled = |app: &mut App, name: &str| {
        app.click("button agents-add local");
        see(app, "\nagents-form add local ");
        holds(app, "agents-field add ", &format!(" | {name}"));
        assert!(line(app, "agents-field new-arguments ").ends_with(" | --verbose"), "{}", app.scene());
    };
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add local ");
    app.ask("commit Nightly");
    wheel_detail(&mut app, -40);
    app.click("agents-field new-arguments");
    app.ask("commit --verbose");
    app.click("agents-account local.codex");
    see(&mut app, "\nagents-detail local.codex ");
    filled(&mut app, "Nightly");
    app.click("setting section-general");
    until(|| !app.scene().contains("\nagents page "));
    app.settings_to_agents();
    see(&mut app, "\nagents page ");
    assert!(!app.scene().contains("\nagents-form add "), "{}", app.scene());
    filled(&mut app, "Nightly");
    // Another one, made like a profile there is, does not take its place.
    app.click("agents-account local.claude@work");
    app.click("button agents-duplicate local.claude@work");
    holds(&mut app, "agents-field add ", " | Work 2");
    app.click("agents-account local.codex");
    app.click("setting close");
    until(|| !app.scene().contains("\nsetting card "));
    open_page(&mut app);
    filled(&mut app, "Nightly");
    leave_form(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add local ");
    assert!(line(&mut app, "agents-field new-arguments ").ends_with(" | "), "{}", app.scene());
}

/// Esc on a New Profile form with something in it says first that another
/// leaves it. Written on at the keyboard, it says so again before anything
/// goes.
#[test]
fn a_form_written_on_after_esc_says_again_that_the_next_one_leaves_it() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    settled(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add local ");
    let said = "Esc again leaves it, and what was typed.";
    for words in ["Night", "ly"] {
        type_keys(&mut app, words);
        until(|| !app.scene().contains(said));
        send_key(&mut app, ESCAPE, 0);
        until(|| app.scene().contains(said));
    }
    holds(&mut app, "agents-field add ", " | Nightly");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-form add "));
}

/// A right press on a profile's row chooses it and offers what its page has
/// a button for; on an agent that is not installed it offers nothing.
#[test]
fn a_right_press_on_a_profiles_row_offers_what_its_page_has_a_button_for() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    for (row, button) in [("codex", "update"), ("pi", "copy"), ("agy", "sign-in"), ("claude@work", "remove")] {
        app.click(&format!("agents-account local.{row}"));
        see(&mut app, &format!("\nbutton agents-{button} local.{row} "));
    }
    for (row, offers) in [("codex", &["Update", "Sign In Again…", "Duplicate…"][..]), ("pi", &["Copy Command", "Sign In Again…", "Duplicate…"]), ("agy", &["Sign In…", "Duplicate…"]), ("claude@work", &["Sign In Again…", "Duplicate…", "Remove…"])] {
        app.right_click(&format!("agents-account local.{row}"));
        until(|| app.menu() == offers);
        assert!(line(&mut app, &format!("agents-account local.{row} ")).contains(" chosen"), "{}", app.scene());
    }
    app.right_click("agents-account local.pi");
    until(|| app.menu().iter().any(|item| item == "Copy Command"));
    app.choose("Copy Command");
    until(|| app.ask("pasteboard").contains("pi-coding-agent"));
    app.right_click("agents-account local.claude@work");
    until(|| app.menu().iter().any(|item| item == "Remove…"));
    app.choose("Remove…");
    see(&mut app, "\nbutton agents-remove-yes ");
    // A press on its row again asks no more.
    app.right_click("agents-account local.claude@work");
    until(|| app.menu().iter().any(|item| item == "Duplicate…"));
    app.choose("Duplicate…");
    holds(&mut app, "agents-field add ", " | Work 2");
    app.right_click("agents-missing local.opencode");
    app.still();
    assert!(app.menu().is_empty() && app.scene().contains("\nagents-form add "), "{}", app.scene());
}

/// Writes `value` in place of what Arguments has, and keeps it with
/// Return.
fn keep_arguments(app: &mut App, value: &str) {
    settled(app);
    app.click("agents-field arguments");
    app.ask("command 21");
    app.ask(&format!("commit {value}"));
    send_key(app, RETURN, 0);
}

/// The windows of `profile` the page shows, as the seam tells them: what
/// each has left, its pace where it has one, and when it starts anew.
fn windows(app: &mut App, start: &str) -> Vec<String> {
    // The page's have a place; the popover's not.
    let skip = if start.starts_with("agents-") { 6 } else { 2 };
    lines(app, start).into_iter().map(|line| line.splitn(skip + 1, ' ').nth(skip).unwrap_or_default().to_owned()).collect()
}

#[test]
fn the_popover_tells_each_account_with_a_reading_and_a_block_opens_the_page_on_that_account() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    // From the bar's account, the one new work starts with here: a block
    // for each account that tells what is left, that one lit; a line for
    // each with nothing to show (0.31).
    open_card(&mut app);
    // The one signed out has a row of its own with Sign In… (0.30).
    holds(&mut app, "usage-out local.pi ", " | tells no limits");
    holds(&mut app, "button usage-sign-in local.agy ", " | Sign In…");
    // Each is read on its own, and has its block once it is.
    until(|| lines(&mut app, "usage-block ").len() == 3);
    let blocks: Vec<String> = lines(&mut app, "usage-block ").into_iter().map(|line| {
        let words: Vec<&str> = line.split(' ').collect();
        format!("{}{}", words[1], if line.contains(" pressed") { " pressed" } else { "" })
    }).collect();
    assert_eq!(blocks, ["local.claude pressed", "local.claude@work", "local.codex"], "{}", app.scene());
    assert!(line(&mut app, "usage-block local.claude ").ends_with(" | Claude Code · Personal | Max"), "{}", app.scene());
    assert!(line(&mut app, "usage-block local.codex ").ends_with(" | Codex | Plus"), "{}", app.scene());
    // Each window as the page says it, with its pace by the clock.
    let work = windows(&mut app, "usage-window local.claude@work ");
    assert_eq!(work.len(), 3, "{work:?}");
    assert!(work[0].starts_with("plain pace 0.56 | 5 hours | 90% left | resets "), "{work:?}");
    assert!(work[1].contains(" | Week | 81% left | resets ") && work[2].contains(" | Opus week | 94% left | resets "), "{work:?}");
    let personal = windows(&mut app, "usage-window local.claude ");
    assert!(personal[1].starts_with("low pace ") && personal[1].contains(" | Week | 12% left | "), "{personal:?}");
    // A press on a block opens the page on that account, and the popover
    // goes.
    app.click("usage-block local.codex");
    see(&mut app, "\nagents page ");
    assert!(!app.scene().contains("\nusage popover "), "{}", app.scene());
    holds(&mut app, "agents-account local.codex ", " chosen update | Codex | Plus · 0.178.0 → 0.179.0 | plain 59%");
    // Its windows, by the clock the test sets: an hour on, an hour less
    // of the five is left to come.
    until(|| windows(&mut app, "agents-window local.codex ").first().is_some_and(|five| five.starts_with("plain pace 0.88") && five.contains(FIVE)));
    app.ask(&format!("clock {}", now + 3600));
    until(|| windows(&mut app, "agents-window local.codex ").first().is_some_and(|five| five.starts_with("plain pace 0.68") && five.contains(" | resets ")));
    // Esc closes it.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    // Esc closes the popover, and so does a press outside it.
    open_card(&mut app);
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nusage popover "));
    open_card(&mut app);
    app.ask("click 40 40");
    until(|| !app.scene().contains("\nusage popover "));
    // Agents… opens the page.
    open_card(&mut app);
    app.click("button usage-agents");
    see(&mut app, "\nagents page ");
}

#[test]
fn a_reading_two_profiles_share_is_one_chip_and_one_block_and_each_keeps_its_row() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    // Nightly signs in as Work does, with Work's variables: one reading of
    // one plan, whatever program it runs.
    let mut profiles = profiles_file(&host.0);
    profiles.push_str("\n[claude@nightly]\nname = Nightly\nhome = ~/.config/moonship/homes/claude-work\nenvironment = USED=19\n");
    std::fs::write(host.0.join("config/profiles"), profiles).unwrap();
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_card(&mut app);
    until(|| lines(&mut app, "usage-block ").len() == 3);
    let blocks: Vec<String> = lines(&mut app, "usage-block ").into_iter().map(|line| line.split(' ').nth(1).unwrap_or_default().to_owned()).collect();
    assert_eq!(blocks, ["local.claude", "local.claude@work", "local.codex"], "{}", app.scene());
    assert!(line(&mut app, "usage-block local.claude@work ").ends_with(" | Claude Code · Work | Max"), "{}", app.scene());
    // The list keeps a row for each, with the plan it reads.
    app.click("button usage-agents");
    see(&mut app, "\nagents page ");
    holds(&mut app, "agents-account local.claude@nightly ", " | Claude Code · Nightly | ");
    holds(&mut app, "agents-account local.claude@work ", " | Claude Code · Work | ");
}

#[test]
fn a_page_opened_before_the_window_has_read_the_computers_list_asks_it_and_shows_its_profiles() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    // Its list asked for and not yet told: the page opens at once.
    let mut app = App::launch(guarded(&mut host.command(&["app", "--control"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())));
    app.ask("resize 1360 850");
    app.ask(&format!("clock {now}"));
    app.ask("agents-arguments claude@work");
    see(&mut app, "\nagents page ");
    holds(&mut app, "agents-account local.claude@work ", " | Claude Code · Work | ");
    holds(&mut app, "agents-account local.claude ", " | Claude Code · Personal | Max");
    assert!(!app.scene().contains("\nagents-earlier "), "{}", app.scene());
}

#[test]
fn a_window_that_tells_no_reset_shows_no_pace_and_one_that_does_shows_it_by_the_clock() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    std::fs::write(host.0.join("config/profiles"), "[claude]\nenvironment = USED=50 NO_RESET=1\n").unwrap();
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    until(|| windows(&mut app, "agents-window local.claude ").len() == 3);
    let shown = windows(&mut app, "agents-window local.claude ");
    // By the clock, as every place says it (0.30).
    assert!(shown[0].starts_with("plain pace 0.56 | 5 hours | 90% left | resets "), "{shown:?}");
    assert!(shown[1].starts_with("plain pace ") && shown[1].contains(" | Week | 50% left | resets "), "{shown:?}");
    assert_eq!(shown[2], "plain | Opus week | 94% left", "{shown:?}");
    // When its five hours are past, they show none left to come.
    app.ask(&format!("clock {}", now + 6 * 3600));
    until(|| windows(&mut app, "agents-window local.claude ").first().is_some_and(|five| five.starts_with("plain pace 0.00 | 5 hours")));
}

#[test]
fn each_change_goes_to_the_computer_in_the_words_of_profiles_and_the_page_shows_its_answer() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    // Its model by the name the agent lists, and its effort.
    holds(&mut app, "agents-select model ", " | Opus 5.5");
    holds(&mut app, "agents-select effort ", " | High");
    settled(&mut app);
    assert_eq!(app.menu_from("agents-select model"), ["Default", "Opus 5.5", "Sonnet 5"], "{}", app.scene());
    app.choose("Sonnet 5");
    until(|| profiles_file(&host.0).contains("\nmodel = claude-sonnet-5\n"));
    holds(&mut app, "agents-select model ", " | Sonnet 5");
    assert!(profiles_file(&host.0).contains("\neffort = high\n"), "{}", profiles_file(&host.0));
    // Sonnet 5 has no Max: its efforts are its own.
    settled(&mut app);
    assert!(app.menu_from("agents-select effort").ends_with(&["Low".to_owned(), "Medium".to_owned(), "High".to_owned()]), "{:?}", app.menu());
    app.choose("Low");
    until(|| profiles_file(&host.0).contains("\neffort = low\n"));
    holds(&mut app, "agents-select effort ", " | Low");
    // Back to Opus, whose efforts have Low too: it stays.
    settled(&mut app);
    app.click("agents-select model");
    app.choose("Opus 5.5");
    until(|| profiles_file(&host.0).contains("\nmodel = claude-opus-5-5\n"));
    assert!(profiles_file(&host.0).contains("\neffort = low\n"), "{}", profiles_file(&host.0));
    // What it may do unasked stands in its arguments, before those it has;
    // an agent that is not told it has no such choice.
    holds(&mut app, "agents-select access ", " | Default");
    settled(&mut app);
    assert_eq!(app.menu_from("agents-select access"), ["Default", "Ask Before Edits", "Accept Edits", "Auto", "Full Access"], "{}", app.scene());
    app.choose("Full Access");
    until(|| profiles_file(&host.0).contains("\narguments = --dangerously-skip-permissions --chrome\n"));
    holds(&mut app, "agents-select access ", " | Full Access");
    holds(&mut app, "agents-field arguments ", " | --dangerously-skip-permissions --chrome");
    settled(&mut app);
    app.menu_from("agents-select access");
    app.choose("Default");
    until(|| profiles_file(&host.0).contains("\narguments = --chrome\n"));
    app.click("agents-account local.pi");
    see(&mut app, "\nagents-detail local.pi ");
    assert!(!app.scene().contains("\nagents-select access "), "{}", app.scene());
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    // A name the computer keeps; one it refuses stands under the field in
    // its words, and the field has what it had.
    settled(&mut app);
    app.click("agents-field name");
    app.ask("command 21");
    app.ask("commit Çalışma");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nname = Çalışma\n"));
    holds(&mut app, "agents-account local.claude@work ", " | Claude Code · Çalışma | ");
    settled(&mut app);
    app.click("agents-field name");
    app.ask("command 21");
    app.ask(&format!("commit {}", "x".repeat(41)));
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-refused local.claude@work ", "Name is at most 40 characters");
    // Since 0.28 the field keeps what was typed, to be put right; Esc
    // gives back what it held.
    holds(&mut app, "agents-field name ", &format!(" | {}", "x".repeat(41)));
    assert!(profiles_file(&host.0).contains("\nname = Çalışma\n"), "{}", profiles_file(&host.0));
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-field name ", " | Çalışma");
    // Arguments are kept as the field is left, too.
    settled(&mut app);
    app.click("agents-field arguments");
    app.ask("command 21");
    app.ask("commit --chrome --verbose");
    app.click("agents-account local.claude@work");
    until(|| profiles_file(&host.0).contains("\narguments = --chrome --verbose\n"));
    // Typed as a Turkish Q keyboard sends them: { } and $ with Option, and
    // ^ with its dead key.
    app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
    settled(&mut app);
    app.click("agents-field arguments");
    app.ask("command 21");
    app.ask("commit --append-system-prompt=");
    for (code, typed, base) in [(0x1a, "{", "7"), (0x15, "$", "4"), (0x1d, "}", "0")] {
        for kind in ["down", "up"] {
            let hex = |s: &str| s.bytes().map(|b| format!("{b:02x}")).collect::<String>();
            app.ask(&format!("key {kind} {code:x} {:x} {} {} {}", 1 << 19, hex(typed), hex(base), hex(base)));
        }
    }
    app.ask("mark 1 ^");
    app.ask("commit ^");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\narguments = --append-system-prompt={$}^\n"));
    holds(&mut app, "agents-field arguments ", " | --append-system-prompt={$}^");
    keep_arguments(&mut app, "--chrome --verbose");
    until(|| profiles_file(&host.0).contains("\narguments = --chrome --verbose\n"));
    // Esc puts back what the field had, and leaves it, before the page.
    settled(&mut app);
    app.click("agents-field arguments");
    app.ask("commit  --typo");
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-field arguments ", " | --chrome --verbose");
    assert!(app.scene().contains("\nagents page "), "{}", app.scene());
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!profiles_file(&host.0).contains("typo"), "{}", profiles_file(&host.0));
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
}

/// What was refused of one profile stays with that profile: the one chosen
/// next shows what it has itself, and the first, chosen again, what was
/// typed for it, to be put right. It showed the other's name and arguments,
/// and a press in the field and out of it kept them there.
#[test]
fn what_is_refused_of_one_profile_is_there_again_with_it_and_never_what_another_has() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    std::fs::write(host.0.join("config/profiles"), profiles_file(&host.0) + "\n[claude@home]\nname = Home\narguments = --verbose\n").unwrap();
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    let long = "x".repeat(41);
    for (field, typed, why, others) in [("name", long.as_str(), "Name is at most 40 characters", "Home"), ("arguments", "--append-system-prompt \"Be brief", "quote", "--verbose")] {
        settled(&mut app);
        app.click(&format!("agents-field {field}"));
        app.ask("command 21");
        app.ask(&format!("commit {typed}"));
        send_key(&mut app, RETURN, 0);
        holds(&mut app, "agents-refused local.claude@work ", why);
        app.click("agents-account local.claude@home");
        see(&mut app, "\nagents-detail local.claude@home ");
        reads(&mut app, &format!("agents-field {field} "), &format!(" | {others}"));
        assert!(!app.scene().contains("\nagents-refused "), "{}", app.scene());
        app.click("agents-account local.claude@work");
        see(&mut app, "\nagents-detail local.claude@work ");
        reads(&mut app, &format!("agents-field {field} "), &format!(" | {typed}"));
        holds(&mut app, "agents-refused local.claude@work ", why);
        // Into the field and out of it: what it has is still its own.
        app.click(&format!("agents-field {field}"));
        app.click("agents-account local.claude@home");
        see(&mut app, "\nagents-detail local.claude@home ");
        app.click("agents-account local.claude@work");
        see(&mut app, "\nagents-detail local.claude@work ");
        app.click(&format!("agents-field {field}"));
        send_key(&mut app, ESCAPE, 0);
        until(|| !app.scene().contains("\nagents-refused "));
    }
    settled(&mut app);
    let file = profiles_file(&host.0);
    assert!(file.contains("\nname = Work\n") && file.contains("\narguments = --chrome\n"), "{file}");
}

#[test]
fn the_keys_go_through_the_list_and_the_detail_and_return_presses() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    holds(&mut app, "agents-account local.claude ", " chosen");
    see(&mut app, "\nbutton agents-set-up-all ");
    // Down and up through the list, the missing ones too.
    send_key(&mut app, DOWN, 0);
    holds(&mut app, "agents-account local.claude@work ", " chosen");
    for _ in 0..5 {
        send_key(&mut app, DOWN, 0);
    }
    holds(&mut app, "agents-missing local.opencode ", " chosen");
    send_key(&mut app, DOWN, 0);
    holds(&mut app, "agents-missing local.opencode ", " chosen");
    for _ in 0..4 {
        send_key(&mut app, UP, 0);
    }
    holds(&mut app, "agents-account local.claude@work ", " chosen");
    // Tab goes through the detail; its first is the name, whose words are
    // chosen, so that what is typed takes their place.
    send_key(&mut app, TAB, 0);
    holds(&mut app, "agents-focus ", "field");
    holds(&mut app, "agents-field name ", " focused");
    app.ask("commit Ofis");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nname = Ofis\n"));
    // Shift-Tab from the first goes round to the last: what the foot of the
    // list offers, and before it Remove.
    settled(&mut app);
    send_key(&mut app, TAB, SHIFT);
    holds(&mut app, "button agents-set-up-all ", " focused");
    send_key(&mut app, TAB, SHIFT);
    holds(&mut app, "button agents-remove local.claude@work ", " focused");
    // Return presses what has the focus: Remove asks first, Cancel first.
    send_key(&mut app, RETURN, 0);
    see(&mut app, "\nagents-question remove local.claude@work ");
    holds(&mut app, "button agents-remove-no ", " focused");
    send_key(&mut app, RETURN, 0);
    until(|| !app.scene().contains("\nagents-question "));
    assert!(profiles_file(&host.0).contains("[claude@work]"), "{}", profiles_file(&host.0));
    // To its own sign-in and back, by Tab and Return.
    let mut pressed = false;
    for _ in 0..12 {
        send_key(&mut app, TAB, 0);
        if line(&mut app, "button agents-shared-login ").contains(" focused") {
            send_key(&mut app, RETURN, 0);
            pressed = true;
            break;
        }
    }
    assert!(pressed, "{}", app.scene());
    until(|| !profiles_file(&host.0).contains("homes/claude-work"));
    // Esc closes the page, and the keys go back to the Terminal.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
}

#[test]
fn each_version_says_its_state_and_an_update_under_an_agent_at_work_asks_nothing() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    // Each state of a version, at the top of the detail.
    let state = |app: &mut App, pick: &str, start: &str| {
        app.click(&format!("{start} {pick}"));
        let deadline = patience();
        loop {
            let said = line(app, &format!("agents-version {pick} "));
            if !said.is_empty() || std::time::Instant::now() > deadline {
                break said.split_once(" | ").map(|(_, said)| said.to_owned()).unwrap_or_default();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    };
    until(|| line(&mut app, "agents-account local.codex ").contains(" update "));
    assert_eq!(state(&mut app, "local.claude", "agents-account"), "2.1.352 | Up to date");
    assert_eq!(state(&mut app, "local.codex", "agents-account"), "0.178.0 | 0.179.0 is out");
    see(&mut app, "\nbutton agents-update local.codex ");
    assert_eq!(state(&mut app, "local.pi", "agents-account"), "1.9.0 | 1.10.0 is out");
    see(&mut app, "\nbutton agents-copy local.pi ");
    assert!(!app.scene().contains("\nbutton agents-update local.pi "), "{}", app.scene());
    app.click("agents-missing local.opencode");
    let place = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    see(&mut app, &format!("\nagents-says local.opencode | OpenCode is not installed on {place}."));
    assert_eq!(state(&mut app, "local.opencode", "agents-missing"), " | not installed");
    // Update 1 Agent: Codex alone, for Pi's command is the person's.
    reads(&mut app, "button agents-update-all local ", " | Update 1 Agent");
    // A Codex at work: its updater lays the new version beside the old one,
    // so nothing is asked and nothing waited for.
    let script = "printf '\\033]7501;state=working:app=codex\\007'; exec cat";
    let out = guarded(&mut host.command(&["open", "--", "/bin/sh", "-c", script])).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    until(|| host.ok(&["status"]).lines().any(|line| line.contains("\tworking\t-\tcodex\t")));
    let before = tabs(&host);
    app.click("button agents-update-all local");
    until(|| line(&mut app, "agents-account local.codex ").contains(" · 0.179.0 | "));
    assert_eq!(tabs(&host), before);
    assert!(!app.scene().contains("\nupdate card "), "{}", app.scene());
    see(&mut app, "\nagents page ");
}

/// The place a line of the seam gives: its first four numbers.
#[track_caller]
fn place(line: &str) -> [i32; 4] {
    let words: Vec<&str> = line.split(' ').collect();
    let at = (0..words.len().saturating_sub(3)).find(|&at| words[at..at + 4].iter().all(|word| word.parse::<i32>().is_ok())).unwrap_or_else(|| panic!("no place in {line:?}"));
    std::array::from_fn(|i| words[at + i].parse().unwrap())
}

/// The ids of the Terminals of `host`.
fn tabs(host: &Client) -> Vec<String> {
    host.ok(&["layout"]).lines().filter_map(|line| line.strip_prefix("tab ")).map(str::to_owned).collect()
}

/// The Terminal a press on `button` opens on `host`: the page goes, and
/// it opens in front, named `name`, among the Terminals of the workspace
/// in front, which keep theirs.
#[track_caller]
fn opened(app: &mut App, host: &Client, button: &str, name: &str) -> String {
    let before = tabs(host);
    app.click(button);
    until(|| tabs(host).len() == before.len() + 1);
    let id = tabs(host).into_iter().find(|id| !before.contains(id)).unwrap();
    until(|| !app.scene().contains("\nagents page ") && app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(&format!(" front {name}"))));
    assert!(host.ok(&["layout"]).lines().any(|line| line == format!("focus {id}")), "{}", host.ok(&["layout"]));
    id
}

/// Whether the window's tab strip has a tab named `name`.
fn in_strip(app: &mut App, name: &str) -> bool {
    app.scene().lines().any(|line| line.starts_with("tab ") && line.ends_with(&format!(" {name}")))
}

#[test]
fn the_sign_in_reads_its_sentence_over_two_buttons_side_by_side_and_its_folder_under_them() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    // In the words of the form, with who is signed in there, as Claude
    // Code tells it with the reading, where the row has room for it.
    see(&mut app, "\nagents-says local.claude@work | Signs in separately · work@example.com\n");
    let again = place(&line(&mut app, "button agents-sign-in local.claude@work "));
    let back = place(&line(&mut app, "button agents-shared-login local.claude@work "));
    assert!(line(&mut app, "button agents-sign-in local.claude@work ").ends_with(" | Sign In Again…"), "{}", app.scene());
    assert!(line(&mut app, "button agents-shared-login local.claude@work ").ends_with(" | Share Personal's sign-in"), "{}", app.scene());
    // Side by side under the sentence, Sign In Again… first.
    assert!(again[1] == back[1] && again[0] + again[2] < back[0], "{again:?} {back:?}");
    // The folder under them.
    let says: Vec<String> = lines(&mut app, "agents-says local.claude@work ");
    let sentence = says.iter().position(|said| said.ends_with(" | Signs in separately · work@example.com")).unwrap();
    assert!(says[sentence + 1].ends_with("/claude-work"), "{says:?}");
    // In the detail alone: not in the list, the bar or its popover.
    let elsewhere: Vec<String> = app.scene().lines().filter(|line| line.contains("@example.com") && !line.starts_with("agents-says local.claude@work ")).map(str::to_owned).collect();
    assert!(elsewhere.is_empty(), "{elsewhere:?}");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    open_card(&mut app);
    holds(&mut app, "usage-block local.claude@work ", " | Claude Code · Work | Max");
    assert!(!app.scene().contains("@example.com"), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nusage popover "));
    open_page(&mut app);
    // One that shares the usual sign-in has no folder, and one way to its own.
    app.click("agents-account local.claude");
    see(&mut app, "\nagents-detail local.claude ");
    see(&mut app, "\nbutton agents-own-login local.claude ");
    assert!(line(&mut app, "button agents-own-login local.claude ").ends_with(" | Sign In Separately…"), "{}", app.scene());
    assert!(!lines(&mut app, "agents-says local.claude ").iter().any(|said| said.contains("/homes/")), "{}", app.scene());
    // In a window 700 points wide the folder keeps its last parts.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    app.ask("resize 700 850");
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-says local.claude@work ", "/claude-work");
    // The sentence still says who is signed in, on as many lines as its
    // letters need (Linux's are wider), and the buttons stay under it: side
    // by side where both have room, else one under the other.
    let deadline = patience();
    loop {
        let said: Vec<String> = lines(&mut app, "agents-says local.claude@work ")
            .iter()
            .filter_map(|line| line.split_once(" | ").map(|(_, words)| words.to_owned()))
            .collect();
        let said = said.join(" ");
        if said.contains("Signs in separately") && said.contains("work@example.com") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "never says who is signed in: {said:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let [again, back] = ["agents-sign-in", "agents-shared-login"].map(|button| place(&line(&mut app, &format!("button {button} local.claude@work "))));
    let page = place(&line(&mut app, "agents page "));
    let beside = again[1] == back[1] && again[0] + again[2] < back[0];
    let under = again[0] == back[0] && again[1] + again[3] < back[1] && again[0] + again[2] + 20 + back[2] > page[0] + page[2] - 44;
    assert!(beside || under, "{again:?} {back:?} {page:?}");
    assert!(back[0] + back[2] <= page[0] + page[2] - 44, "{back:?} {page:?}");
}

#[test]
fn sign_in_again_opens_the_accounts_agent_in_front_in_the_workspace_one_works_in_and_the_page_goes() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nbutton agents-sign-in local.claude@work ");
    let id = opened(&mut app, &host, "button agents-sign-in local.claude@work", "Claude Code · Work");
    // Beside the Terminal of Orbit, the workspace in front.
    until(|| in_strip(&mut app, "cat"));
    // It is Work's agent: what it is asked it tells of Work's plan.
    host.ok(&["write", &id, "\"get_usage\"\r"]);
    let deadline = patience();
    while !host.ok(&["read", &id]).contains("\"percent\":19") {
        assert!(std::time::Instant::now() < deadline, "{}", host.ok(&["read", &id]));
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn a_rows_sign_in_opens_the_agent_on_its_own_computer_in_front_and_the_page_goes() {
    let pair = Pair::new();
    let now = clock();
    lab(&pair.here.0, now);
    // studio, whose Antigravity is not signed in, with a Terminal in Ingest.
    install_in(&pair.there, ".local/bin/agy", AGY);
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    // This Mac's first, then studio's.
    see(&mut app, "\nbutton agents-row-sign-in local.agy ");
    opened(&mut app, &pair.here, "button agents-row-sign-in local.agy", "Antigravity");
    until(|| in_strip(&mut app, "cat"));
    open_page(&mut app);
    see(&mut app, "\nagents-tab studio ");
    app.click("agents-tab studio");
    holds(&mut app, "agents-tab studio ", " chosen ");
    see(&mut app, "\nbutton agents-row-sign-in studio.agy ");
    let here = tabs(&pair.here);
    let id = opened(&mut app, &pair.there, "button agents-row-sign-in studio.agy", "Antigravity");
    assert_eq!(tabs(&pair.here), here);
    // In front, beside the Shell of Ingest, studio's workspace.
    until(|| in_strip(&mut app, "Shell"));
    assert!(!in_strip(&mut app, "cat"), "{}", app.scene());
    assert!(!id.is_empty());
}

/// The Core of a computer, stopped where it is until this goes: what is
/// sent to it waits.
struct Held(String);

impl Held {
    fn core(host: &Client) -> Self {
        let pid = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
        assert!(std::process::Command::new("kill").args(["-STOP", &pid]).status().unwrap().success());
        Held(pid)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = std::process::Command::new("kill").args(["-CONT", &self.0]).status();
    }
}

#[test]
fn while_a_change_is_on_its_way_its_accounts_controls_take_no_other_and_other_accounts_still_do() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-select model ", " | Opus 5.5");
    app.click("agents-select model");
    assert_eq!(app.menu(), ["Default", "Opus 5.5", "Sonnet 5"], "{}", app.scene());
    let held = Held::core(&host);
    app.choose("Sonnet 5");
    holds(&mut app, "agents-select model ", " sending | Sonnet 5");
    // Work's other controls are held, and take nothing.
    for start in ["agents-select effort ", "agents-field name ", "agents-field arguments ", "button agents-shared-login local.claude@work ", "button agents-remove local.claude@work "] {
        assert!(line(&mut app, start).contains(" held"), "{start}: {}", app.scene());
    }
    app.click("agents-select effort");
    assert!(app.menu().is_empty(), "{}", app.scene());
    app.click("button agents-remove local.claude@work");
    assert!(!app.scene().contains("\nagents-question "), "{}", app.scene());
    app.click("agents-field name");
    assert!(!line(&mut app, "agents-field name ").contains(" focused"), "{}", app.scene());
    app.click("button agents-shared-login local.claude@work");
    // Nothing of it is said to be wrong.
    assert!(!app.scene().contains("\nagents-refused "), "{}", app.scene());
    holds(&mut app, "agents-field name ", " | Work");
    // Personal's take a change still, which goes after Work's.
    app.click("agents-account local.claude");
    see(&mut app, "\nagents-detail local.claude ");
    assert!(!line(&mut app, "agents-select model ").contains(" held"), "{}", app.scene());
    app.click("agents-select model");
    assert_eq!(app.menu(), ["Default", "Opus 5.5", "Sonnet 5"], "{}", app.scene());
    app.choose("Opus 5.5");
    holds(&mut app, "agents-select model ", " sending | Opus 5.5");
    drop(held);
    // Both arrive, and nothing else: Work keeps its name, home and effort.
    let section = |id: &str| profiles_file(&host.0).split("\n[").find(|part| part.trim_start_matches('[').starts_with(&format!("{id}]"))).unwrap_or_default().to_owned();
    until(|| section("claude").contains("\nmodel = claude-opus-5-5"));
    until(|| section("claude@work").contains("\nmodel = claude-sonnet-5"));
    let work = section("claude@work");
    assert!(work.contains("\nname = Work\n") && work.contains("\nhome = ~/.config/moonship/homes/claude-work\n") && work.contains("\neffort = high"), "{work}");
    // Answered, Work's take changes again.
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-select model ", " | Sonnet 5");
    assert!(!line(&mut app, "agents-select effort ").contains(" held"), "{}", app.scene());
    app.click("agents-select effort");
    assert!(!app.menu().is_empty(), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
}

/// What was typed for a profile of one computer stays there, its refusal
/// with it: the first profile of another computer's list had it in its own
/// field, and a press there and out of it ran that program.
#[test]
fn what_is_typed_for_a_profile_of_one_computer_is_never_in_a_field_of_anothers() {
    let pair = Pair::new();
    let now = clock();
    lab(&pair.here.0, now);
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-tab studio ");
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nbutton agents-change-program local.claude@work ");
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    app.ask("command 21");
    app.ask("commit nightly/claude");
    send_key(&mut app, RETURN, 0);
    let refused = |app: &mut App| line(app, "agents-refused local.claude@work ").contains("Program is a full path");
    until(|| refused(&mut app));
    app.click("agents-tab studio");
    holds(&mut app, "agents-tab studio ", " chosen ");
    see(&mut app, "\nagents-detail studio.claude ");
    see(&mut app, "\nbutton agents-change-program studio.claude ");
    assert!(!app.scene().contains("\nagents-field program "), "{}", app.scene());
    // Back at the first one, its field is open with it, to be put right.
    app.click("agents-tab local");
    holds(&mut app, "agents-tab local ", " chosen ");
    app.click("agents-account local.claude@work");
    reads(&mut app, "agents-field program ", " | nightly/claude");
    assert!(refused(&mut app), "{}", app.scene());
    app.click("agents-field program");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-field program "));
    assert!(!refused(&mut app), "{}", app.scene());
}

/// The words of a profile's fields are chosen by the pointer held over them,
/// and a press in a value longer than its field, once that was left, goes to
/// the letter it falls on.
#[test]
fn the_fields_of_a_profile_are_chosen_from_by_the_pointer_and_pressed_where_it_falls() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    settled(&mut app);
    for field in ["agents-field name", "agents-field arguments"] {
        app.click(field);
        app.ask("command 21");
        app.ask("commit Alpha beta");
        assert_eq!(app.dragged_over(field), ["Alpha beta", "Alpha beta"], "{field}");
        send_key(&mut app, ESCAPE, 0);
    }
    let long: String = (10..40).map(|n| format!("/part{n}")).collect();
    to_variables(&mut app);
    app.click("agents-field env-name +");
    app.ask("commit SOURCES");
    send_key(&mut app, TAB, 0);
    app.ask(&format!("commit {long}"));
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains(&format!("SOURCES={long}")));
    let field = "agents-field env-value SOURCES";
    let end = format!(" | {long}");
    holds(&mut app, &format!("{field} "), &end);
    settled(&mut app);
    // It is shown from its beginning: twice as far in it are twice as many
    // letters.
    let mut letters_before = |along: i32| {
        // A press goes to the letters that were drawn last.
        maybe_save_frame(&mut app, &host.0, "drawn");
        let [x, y, width, height] = app.place_of(field);
        let (x, y) = (x + 20 + (width - 40) * along / 8, y + height / 2);
        app.at_once(&[format!("mouse down 0 {x} {y}"), format!("mouse up 0 {x} {y}")]);
        type_keys(&mut app, "_");
        holds(&mut app, &format!("{field} "), "_");
        let at = line(&mut app, &format!("{field} ")).rsplit_once(" | ").unwrap().1.find('_').unwrap();
        send_key(&mut app, ESCAPE, 0);
        holds(&mut app, &format!("{field} "), &end);
        at
    };
    let (first, second) = (letters_before(2), letters_before(4));
    assert!(first > 4 && second.abs_diff(2 * first) <= 1, "{first} {second}");
}

/// A field of a profile stays under the pointer that pressed it as what its
/// plan has left comes over it, a moment after the page opened: it went down
/// just then, and the next press met what had come in its place.
#[test]
fn a_field_stays_where_it_was_pressed_as_what_the_plan_has_left_comes_over_it() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    // What the plan has left is told once the file is there.
    let plan = host.0.join("plan.sh");
    let told = std::fs::read_to_string(&plan).unwrap();
    std::fs::write(&plan, told.replacen("while IFS=", "while [ ! -f \"$HOME/tell\" ]; do sleep 0.05; done\nwhile IFS=", 1)).unwrap();
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    let field = |app: &mut App| place(&line(app, "agents-field arguments "));
    let [x, y, width, height] = field(&mut app);
    let (x, y) = (x + width / 2, y + height / 2);
    app.ask(&format!("click {x} {y}"));
    app.ask("commit  --verbose");
    assert!(lines(&mut app, "agents-window ").is_empty(), "{}", app.scene());
    let was = field(&mut app);
    std::fs::write(host.0.join("tell"), "").unwrap();
    see(&mut app, "\nagents-window local.claude@work ");
    assert_eq!(field(&mut app), was, "{}", app.scene());
    // Left, and its profile chosen anew, they stand over it in sight.
    send_key(&mut app, ESCAPE, 0);
    app.click("agents-account local.codex");
    see(&mut app, "\nagents-detail local.codex ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-window local.claude@work ");
    let ([_, top, ..], [_, under, ..]) = (place(&line(&mut app, "agents-window local.claude@work ")), field(&mut app));
    let [_, page, ..] = place(&line(&mut app, "agents page "));
    assert!(page < top && top < under && under > was[1], "{}", app.scene());
}

/// What Paste .env… found while one profile shows is that one's to take: it
/// stood under the variables of the one chosen next, whose Add put a key
/// there.
#[test]
fn what_paste_env_found_for_one_profile_is_not_offered_to_the_next() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    settled(&mut app);
    // What the clipboard holds, copied from a field.
    app.click("agents-field arguments");
    app.ask("command 21");
    app.ask("commit HTTPS_PROXY=http://proxy:3128");
    app.ask("command 21");
    app.ask("copy");
    send_key(&mut app, ESCAPE, 0);
    to_variables(&mut app);
    app.click("button agents-paste-env local.claude@work");
    see(&mut app, "\nbutton agents-paste-add ");
    app.click("agents-account local.claude");
    see(&mut app, "\nagents-detail local.claude ");
    assert!(!app.scene().contains("\nbutton agents-paste-add ") && !app.scene().contains("Found 1 variable"), "{}", app.scene());
    // Nor to a new one, by its form.
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    to_variables(&mut app);
    app.click("button agents-paste-env local.claude@work");
    see(&mut app, "\nbutton agents-paste-add ");
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    assert!(!app.scene().contains("\nbutton agents-paste-add "), "{}", app.scene());
}

/// The clipboard of Linux may answer late. What it holds is for the profile
/// that Paste .env… was pressed for, while that one shows.
#[cfg(target_os = "linux")]
#[test]
fn paste_env_waits_for_the_clipboard_and_takes_it_for_its_own_profile_alone() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    app.ask("paste-lines HTTPS_PROXY=http://proxy:3128\\nLANG=C");
    super::dropping::clipboard_waits(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    settled(&mut app);
    to_variables(&mut app);
    app.click("button agents-paste-env local.claude@work");
    assert!(!app.scene().contains("on the clipboard") && !app.scene().contains("The clipboard holds"), "{}", app.scene());
    super::dropping::clipboard_answers(&mut app);
    see(&mut app, " | Add 2 Variables");
    assert!(app.scene().contains(" | Found 2 variables on the clipboard, "), "{}", app.scene());
    // Asked again, and answered once another one shows.
    app.click("button agents-paste-env local.claude@work");
    app.click("agents-account local.claude");
    see(&mut app, "\nagents-detail local.claude ");
    super::dropping::clipboard_answers(&mut app);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!app.scene().contains("on the clipboard"), "{}", app.scene());
}

/// An answer about one profile that comes while another one's field is typed
/// in leaves that field as it is, with the keys: what had been typed there
/// went, as its computer answered late.
#[test]
fn what_is_typed_for_one_profile_stays_as_the_answer_about_another_comes() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    std::fs::write(host.0.join("config/profiles"), profiles_file(&host.0) + "\n[claude@home]\nname = Home\narguments = --verbose\n").unwrap();
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    settled(&mut app);
    app.click("agents-field arguments");
    app.ask("command 21");
    app.ask("commit --chrome --debug");
    let held = Held::core(&host);
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field arguments ", " sending");
    app.click("agents-account local.claude@home");
    see(&mut app, "\nagents-detail local.claude@home ");
    // Beside what it has, which is short: the caret is at its end.
    app.click("agents-field arguments");
    app.ask("commit  --mcp-debug");
    let typing = |app: &mut App| Some(line(app, "agents-field arguments ")).filter(|line| line.contains(" focused ") && line.ends_with(" | --verbose --mcp-debug"));
    assert!(typing(&mut app).is_some(), "{}", app.scene());
    drop(held);
    until(|| profiles_file(&host.0).contains("\narguments = --chrome --debug\n"));
    // The answer is in the window a moment later.
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(typing(&mut app).is_some(), "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\narguments = --verbose --mcp-debug\n"));
}

#[test]
fn the_popovers_refresh_asks_again_and_shows_the_new_reading_and_when_it_was_read() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    // What the plans had left, read three minutes before the window opens.
    let out = guarded(&mut host.command(&["usage", "claude", "claude@work", "codex"])).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let kept: Vec<_> = std::fs::read_dir(host.0.join("r/plans")).unwrap().flatten().map(|entry| entry.path()).filter(|path| path.extension().is_none()).collect();
    assert!(kept.len() >= 3, "{kept:?}");
    for file in kept {
        let text = std::fs::read_to_string(&file).unwrap();
        let (read, told) = text.split_once('\n').unwrap();
        std::fs::write(&file, format!("{}\n{told}", read.parse::<u64>().unwrap() - 180)).unwrap();
    }
    let asks = || std::fs::read_to_string(host.0.join("plans-asked")).unwrap_or_default().lines().count();
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_card(&mut app);
    holds(&mut app, "button usage-refresh ", "7 min ago");
    holds(&mut app, "usage-window local.claude ", " | Week | 12% left");
    // Personal has used half since.
    std::fs::write(host.0.join("used-now"), "50").unwrap();
    let asked = asks();
    app.click("button usage-refresh");
    holds(&mut app, "usage-window local.claude ", " | Week | 50% left");
    holds(&mut app, "button usage-refresh ", "4 min ago");
    assert!(asks() > asked, "{asked}");
    see(&mut app, "\nusage popover ");
}

#[test]
fn a_popover_of_more_accounts_than_fit_scrolls_and_opens_on_the_block_of_the_session_in_front() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut file = profiles_file(&host.0);
    for (name, used) in [("a", 30), ("b", 40), ("c", 50), ("d", 60), ("e", 70)] {
        file.push_str(&format!("\n[claude@{name}]\nname = {}\nenvironment = USED={used}\n", name.to_uppercase()));
    }
    std::fs::write(host.0.join("config/profiles"), file).unwrap();
    // A session of E in front, whose block is far down.
    let last = "local.claude@e".to_owned();
    let mut app = window(&host, now, (1360, 620));
    let out = guarded(&mut host.command(&["open", "--tab", "--", "claude@e"])).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    host.ok(&["focus", String::from_utf8(out.stdout).unwrap().trim()]);
    let deadline = patience();
    while !lines(&mut app, "foot-account local.claude@e ").iter().any(|_| true) {
        assert!(std::time::Instant::now() < deadline, "{}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    open_card(&mut app);
    until(|| lines(&mut app, "usage-block ").len() == 8);
    // Its block in sight, once all are there: the first out of it.
    let deadline = patience();
    loop {
        let blocks = lines(&mut app, "usage-block ");
        let pressed = blocks.iter().find(|block| block.contains(" pressed")).cloned().unwrap_or_default();
        if pressed.starts_with(&format!("usage-block {last} ")) && !pressed.contains(" hidden") && blocks[0].contains(" hidden") {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // The wheel goes through all of them.
    let [x, y, w, h] = place(&line(&mut app, "usage popover "));
    let (x, y) = (x + w / 2, y + h / 2);
    app.ask(&format!("wheel {x} {y} 40"));
    until(|| !lines(&mut app, "usage-block ")[0].contains(" hidden"));
    assert!(lines(&mut app, "usage-block ").last().unwrap().contains(" hidden"), "{}", app.scene());
    app.ask(&format!("wheel {x} {y} -40"));
    until(|| !lines(&mut app, "usage-block ").last().unwrap().contains(" hidden"));
    assert!(lines(&mut app, "usage-block ")[0].contains(" hidden"), "{}", app.scene());
}

/// Highlights the row of the picker that reads `words`, by the arrows.
#[track_caller]
fn highlight(app: &mut App, words: &str) {
    for _ in 0..12 {
        if app.scene().lines().any(|line| line.starts_with("pick ") && line.contains(" chosen ") && line.contains(words)) {
            return;
        }
        send_key(app, DOWN, 0);
    }
    panic!("no row of {words:?}: {}", app.scene());
}

#[test]
fn the_pickers_agents_opens_the_page_on_its_account_and_add_an_account_the_form_for_its_agent() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    // Work highlighted: Agents… opens the page on Work, the picker gone.
    app.new_tab();
    highlight(&mut app, "Work");
    app.click("button picker-agents");
    see(&mut app, "\nagents page ");
    holds(&mut app, "agents-account local.claude@work ", " chosen");
    assert!(!app.scene().contains("\nagent-picker "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    // New Profile… opens the form for the agent of the profile "+" opened
    // on, Claude Code, though Codex is highlighted when it is pressed; its
    // name typed next.
    app.new_tab();
    highlight(&mut app, "Codex");
    app.click("button picker-add");
    see(&mut app, "\nagents page ");
    holds(&mut app, "button agents-new-agent local.claude ", " chosen ");
    holds(&mut app, "agents-field add ", " focused");
    app.ask("commit Spare");
    holds(&mut app, "agents-field add ", " | Spare");
}

#[test]
fn the_door_of_what_an_account_starts_with_opens_its_arguments_with_the_caret_and_keeps_what_is_typed() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    // What the picker's token presses: the page on Work, the caret after
    // what it always starts with, nothing selected.
    app.ask("agents-arguments claude@work");
    see(&mut app, "\nagents page ");
    holds(&mut app, "agents-account local.claude@work ", " chosen");
    let field = line(&mut app, "agents-field arguments ");
    assert!(field.contains(" focused") && field.ends_with(" | --chrome") && !field.contains(" selected@") && !field.contains(" caret@"), "{}", app.scene());
    // What is typed goes after it, and Return keeps it on the computer.
    app.ask("commit  --verbose");
    holds(&mut app, "agents-field arguments ", " | --chrome --verbose");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\narguments = --chrome --verbose\n"));
    settled(&mut app);
    holds(&mut app, "agents-field arguments ", " | --chrome --verbose");
}

#[test]
fn the_pickers_doors_open_the_page_on_the_computer_its_account_is_of_where_another_has_one_of_that_id() {
    let pair = Pair::new();
    let now = clock();
    lab(&pair.here.0, now);
    // studio has a Claude Code of the same id as this Mac's.
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    read_lab(&mut app);
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    until(|| app.new_tab().iter().any(|row| row == "Claude Code"));
    highlight(&mut app, "Claude Code");
    app.click("button picker-agents");
    see(&mut app, "\nagents page ");
    holds(&mut app, "agents-tab studio ", " chosen ");
    holds(&mut app, "agents-account studio.claude ", " chosen");
    assert!(!app.scene().contains("\nagents-account local."), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    app.new_tab();
    highlight(&mut app, "Claude Code");
    app.click("button picker-add");
    see(&mut app, "\nagents-form add studio ");
    holds(&mut app, "button agents-new-agent studio.claude ", " chosen ");
}

#[test]
fn a_profiles_program_and_each_of_its_variables_are_changed_alone_on_its_computer_and_the_page_shows_its_answer() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    // Another program for it: a Claude Code of another version.
    let next = host.0.join("nightly/claude-next");
    program(&next, &format!("#!/bin/sh\n[ \"$1\" = --version ] && {{ echo '2.2.0 (Claude Code)'; exit 0; }}\nexec /bin/sh '{}' \"$@\"\n", host.0.join("plan.sh").display()));
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    holds(&mut app, "agents-caption local.claude@work ", " | Profile");
    // Its path, its start left out where it is too long, as a lab's is.
    holds(&mut app, "agents-says local.claude@work ", "/bin/claude");
    holds(&mut app, "agents-version local.claude@work ", " | 2.1.352 | ");
    // A program that is not there is refused under its field, in the
    // computer's words, and nothing is written.
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    holds(&mut app, "agents-field program ", " focused");
    app.ask("commit /nowhere/claude");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-refused local.claude@work ", " | Nothing to run at /nowhere/claude");
    // In the place of the sentence under it.
    assert!(!app.scene().contains("Empty runs the one installed."), "{}", app.scene());
    assert!(!profiles_file(&host.0).contains("program"), "{}", profiles_file(&host.0));
    // One that is there: the row shows it, and the version follows it.
    app.ask("command 21");
    app.ask(&format!("commit {}", next.display()));
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains(&format!("\nprogram = {}\n", next.display())));
    holds(&mut app, "agents-says local.claude@work ", "nightly/claude-next");
    holds(&mut app, "agents-version local.claude@work ", " | 2.2.0 | ");
    assert!(!app.scene().contains("\nagents-field program "), "{}", app.scene());
    // Esc leaves the field as it was; emptied, the one installed runs again.
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    holds(&mut app, "agents-field program ", "nightly/claude-next");
    app.ask("command 21");
    app.ask("commit /else");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-field program "));
    assert!(app.scene().contains("\nagents page ") && profiles_file(&host.0).contains("nightly/claude-next"), "{}", app.scene());
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    app.ask("command 21");
    send_key(&mut app, DELETE, 0);
    send_key(&mut app, RETURN, 0);
    until(|| !profiles_file(&host.0).contains("program = "));
    holds(&mut app, "agents-version local.claude@work ", " | 2.1.352 | ");

    // Its variables, a row each with its name and its value (since 0.28;
    // a chip with its name alone before).
    holds(&mut app, "agents-field env-value USED ", " | 19");
    // Another, in the empty row at the end: Tab goes from its name to its
    // value, and Return sets it.
    to_variables(&mut app);
    app.click("agents-field env-name +");
    holds(&mut app, "agents-field env-name + ", " focused");
    // In the detail's view, above the page's end: a profile has no foot,
    // its Duplicate… and Remove… stand in its head.
    let number = |line: &str, at: usize| line.split(' ').nth(at).and_then(|n| n.parse::<i32>().ok()).unwrap();
    let field = line(&mut app, "agents-field env-name + ");
    let page = place(&line(&mut app, "agents page "));
    assert!(number(&field, 4) + number(&field, 6) + 16 <= page[1] + page[3], "{field} {page:?}");
    app.ask("commit HTTPS_PROXY");
    send_key(&mut app, TAB, 0);
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " focused");
    app.ask("commit http://proxy:3128");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=19 HTTPS_PROXY=http://proxy:3128\n"));
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    // A value is corrected where it stands.
    settled(&mut app);
    app.click("agents-field env-value USED");
    app.ask("command 21");
    app.ask("commit 20");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=20 HTTPS_PROXY=http://proxy:3128\n"));
    // The × of one that is no key asks nothing and takes it away.
    settled(&mut app);
    app.click("button agents-unset local.claude@work HTTPS_PROXY");
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=20\n"));
    until(|| !app.scene().contains("agents-field env-name HTTPS_PROXY "));
    // What the computer refuses stands under the row, in its words.
    settled(&mut app);
    app.click("agents-field env-name +");
    app.ask("commit TERM");
    send_key(&mut app, TAB, 0);
    app.ask("commit dumb");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-refused local.claude@work ", "TERM is the Terminal's own");
    assert!(profiles_file(&host.0).contains("\nenvironment = USED=20\n"), "{}", profiles_file(&host.0));
    app.click("button agents-unset local.claude@work +TERM");
    until(|| !app.scene().contains("+TERM"));
    // The profile's head: Duplicate… then Remove…, on the name's line.
    let (duplicate, remove) = (line(&mut app, "button agents-duplicate local.claude@work "), line(&mut app, "button agents-remove local.claude@work "));
    assert!(duplicate.ends_with(" | Duplicate…") && remove.ends_with(" | Remove…"), "{}", app.scene());
    let at = |line: &str, n: usize| line.split(' ').nth(n).unwrap().parse::<i32>().unwrap();
    assert!(at(&duplicate, 3) < at(&remove, 3) && at(&duplicate, 4) == at(&remove, 4), "{duplicate} {remove}");
}

#[test]
fn a_computer_of_before_shows_a_profiles_program_and_the_names_of_its_variables_and_offers_no_change_of_them() {
    let pair = Pair::earlier("0.26");
    let now = clock();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\nenvironment = HTTPS_PROXY=x\n").unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude@work ", " | Claude Code · Work | ");
    app.click("agents-account studio.claude@work");
    see(&mut app, "\nagents-detail studio.claude@work ");
    // Its name, its value dotted, as since 0.28 the rows show one.
    holds(&mut app, "agents-variable studio.claude@work HTTPS_PROXY ", " dotted | HTTPS_PROXY");
    holds(&mut app, "button agents-remove studio.claude@work ", " | Remove…");
    let scene = app.scene();
    for offered in ["button agents-change-program", "agents-field env-", "button agents-eye", "button agents-unset", "button agents-duplicate"] {
        assert!(!scene.contains(offered), "{offered}: {scene}");
    }
}

#[test]
fn a_new_profile_is_made_whole_in_one_request_and_what_its_computer_refuses_marks_its_field() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    settled(&mut app);
    // Nothing typed, Esc leaves it silently.
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add local ");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-form add "));
    assert!(app.scene().contains("\nagents page "), "{}", app.scene());
    // For the agent of the row chosen, its name first; the row it makes
    // stands under the agent's last.
    app.click("button agents-add local");
    holds(&mut app, "button agents-new-agent local.claude ", " chosen ");
    holds(&mut app, "agents-field add ", " focused");
    let y = |line: &str, at: usize| line.split(' ').nth(at).and_then(|n| n.parse::<i32>().ok()).unwrap();
    let (work, new, codex) = (line(&mut app, "agents-account local.claude@work "), line(&mut app, "agents-new local.claude "), line(&mut app, "agents-account local.codex "));
    assert!(y(&work, 3) < y(&new, 3) && y(&new, 3) < y(&codex, 3) && new.ends_with(" chosen | Claude Code | New profile"), "{}", app.scene());
    app.ask("commit Nightly");
    holds(&mut app, "agents-new local.claude ", " | Claude Code · Nightly | New profile");
    // Whose sign-in: each of the agent's by the profile it is of, the
    // first chosen, then its own, then a folder; each says what it does.
    let signs: Vec<String> = lines(&mut app, "button agents-new-sign-in ").iter().map(|line| line.split(" | ").nth(1).unwrap_or_default().to_owned()).collect();
    assert_eq!(signs, ["Share Personal's sign-in", "Share Work's sign-in", "Sign in separately", "Use a folder that is signed in already…"], "{}", app.scene());
    holds(&mut app, "button agents-new-sign-in local.claude ", " chosen | Share Personal's sign-in | The same account and plan as Personal. Nothing to sign in.");
    holds(&mut app, "button agents-form-add local", " | Add Profile");
    // Where it is kept; all of the sentence where it fits, as on a Mac.
    let kept = if cfg!(target_os = "macos") { " | Kept on this Mac: every window and phone starts it the same." } else { " | Kept on this computer" };
    holds(&mut app, "agents-says local.claude@work ", kept);
    app.click("button agents-new-sign-in local.own");
    holds(&mut app, "button agents-new-sign-in local.own ", " chosen | Sign in separately | An account and a plan of its own: Add and Sign In… opens it in a Terminal to sign in.");
    holds(&mut app, "button agents-form-add local", " | Add and Sign In…");
    app.click("button agents-new-sign-in local.claude@work");
    holds(&mut app, "button agents-new-sign-in local.claude@work ", " chosen | Share Work's sign-in | ");
    // Tab goes through it in the order it is drawn, and Shift-Tab back.
    app.click("agents-field add");
    let mut order = vec![focus_of(&mut app)];
    for _ in 0..15 {
        send_key(&mut app, TAB, 0);
        order.push(focus_of(&mut app));
    }
    let drawn = [
        "agents-field add",
        "agents-new-sign-in local.claude",
        "agents-new-sign-in local.claude@work",
        "agents-new-sign-in local.own",
        "agents-new-sign-in local.folder",
        "agents-field new-program",
        "agents-choose-program local.claude@work",
        "agents-select new-model",
        "agents-select new-access",
        "agents-field new-arguments",
        "agents-field env-name",
        "agents-field env-value",
        "agents-add-variable local.claude@work",
        "agents-paste-env local.claude@work",
        "agents-form-cancel local.claude@work",
        "agents-form-add local.claude@work",
    ];
    assert_eq!(order, drawn, "{}", app.scene());
    send_key(&mut app, TAB, 0x20000);
    assert_eq!(focus_of(&mut app), "agents-form-cancel local.claude@work", "{}", app.scene());
    // An arrow with the keys on a button leaves the form as it stands:
    // only Esc puts it away, and asks first.
    for arrow in [DOWN, UP] {
        send_key(&mut app, arrow, 0);
        assert!(app.scene().contains("\nagents-form add "), "{}", app.scene());
        assert_eq!(focus_of(&mut app), "agents-form-cancel local.claude@work", "{}", app.scene());
    }
    // Before the name, the agents: the form taller since 0.30 by + Add
    // Variable's line, its top is scrolled back into sight first.
    wheel_detail(&mut app, 40);
    app.click("agents-field add");
    send_key(&mut app, TAB, 0x20000);
    assert_eq!(focus_of(&mut app), "agents-new-agent local.agy", "{}", app.scene());
    // Return goes on: the program, then its arguments.
    app.click("agents-field add");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field new-program ", " focused");
    // The one installed is its placeholder, from ~, and said once.
    reads(&mut app, "agents-hint new-program ", " | ~/.local/bin/claude");
    see(&mut app, "\nagents-says local.claude@work | Empty runs the one installed.\n");
    assert!(!lines(&mut app, "agents-says ").iter().any(|said| said.contains("/bin/")), "{}", app.scene());
    // Arguments and variables say what they are for; an example is no
    // value.
    reads(&mut app, "agents-hint new-arguments ", " | e.g. --chrome");
    see(&mut app, "\nagents-says local.claude@work | Added to every start of this profile.\n");
    let kept = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    let said: Vec<String> = lines(&mut app, "agents-says local.claude@work ").iter().map(|line| line.rsplit(" | ").next().unwrap_or_default().to_owned()).collect();
    let _ = kept;
    assert!(said.join(" ").contains("API keys, base URLs and other settings for every start of this profile."), "{}", app.scene());
    // One filled button in sight: the form's.
    reads(&mut app, "button agents-update-all local ", " plain | Update 1 Agent");
    app.ask("commit /nowhere/claude");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field new-arguments ", " focused");
    app.ask("commit --verbose");
    // A variable, in the empty row, which Tab comes to next: Return in its
    // name goes to its value, and in its value keeps it in the form, which
    // shows it.
    send_key(&mut app, TAB, 0);
    holds(&mut app, "agents-field env-name + ", " focused");
    app.ask("commit HTTPS_PROXY");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " focused");
    app.ask("commit http://proxy:3128");
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " | http://proxy:3128");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    holds(&mut app, "agents-field env-name + ", " focused");
    // A model by the picker's rules.
    app.click("agents-select new-model");
    assert_eq!(app.menu(), ["Default", "Opus 5.5", "Sonnet 5"], "{}", app.scene());
    app.choose("Sonnet 5");
    holds(&mut app, "agents-select new-model ", " | Sonnet 5");
    // ⌘Return adds from any field, as a keyboard sends it: a program that
    // is not there is refused under its field in the computer's words,
    // and nothing was made.
    let arguments = place(&line(&mut app, "agents-field new-arguments "));
    app.ask(COMMAND_RETURN);
    holds(&mut app, "agents-refused local.claude@work ", " | Nothing to run at /nowhere/claude");
    // In the sentence's place: no row moved.
    assert_eq!(place(&line(&mut app, "agents-field new-arguments ")), arguments, "{}", app.scene());
    assert!(!app.scene().contains("Empty runs the one installed."), "{}", app.scene());
    // The field it is about takes the keys.
    holds(&mut app, "agents-field new-program ", " focused");
    // Under the program's field.
    let scene = app.scene();
    let order: Vec<&str> = scene.lines().filter(|line| line.starts_with("agents-field new-program ") || line.starts_with("agents-refused ")).collect();
    assert!(order.len() == 2 && order[0].starts_with("agents-field new-program "), "{scene}");
    assert!(!profiles_file(&host.0).contains("nightly"), "{}", profiles_file(&host.0));
    app.click("agents-field new-program");
    app.ask("command 21");
    send_key(&mut app, DELETE, 0);
    send_key(&mut app, RETURN, 0);
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-account local.claude@nightly ", " chosen | Claude Code · Nightly | ");
    // The form gone, Update is the filled button again.
    assert!(!line(&mut app, "button agents-update-all local ").contains(" plain"), "{}", app.scene());
    let file = profiles_file(&host.0);
    assert!(file.ends_with("\n[claude@nightly]\nname = Nightly\nhome = ~/.config/moonship/homes/claude-work\nmodel = claude-sonnet-5\narguments = --verbose\nenvironment = HTTPS_PROXY=http://proxy:3128\n"), "{file}");
    assert!(!app.scene().contains("\nagents-form add ") && !app.scene().contains("\nagents-new "), "{}", app.scene());

    // Something typed, Esc asks once, and leaves the second time.
    app.click("button agents-add local");
    app.ask("commit Spare");
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-says local.claude@nightly ", " | Esc again leaves it, and what was typed.");
    assert!(app.scene().contains("\nagents-form add "), "{}", app.scene());
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-form add "));
    assert!(!profiles_file(&host.0).contains("Spare"), "{}", profiles_file(&host.0));

    // Duplicate…: all of it, its name with " 2"; a variable taken away
    // there is not made.
    settled(&mut app);
    app.click("button agents-duplicate local.claude@nightly");
    holds(&mut app, "agents-field add ", " | Nightly 2");
    holds(&mut app, "button agents-new-sign-in local.claude@work ", " chosen | Share Work's sign-in | ");
    holds(&mut app, "agents-select new-model ", " | Sonnet 5");
    holds(&mut app, "agents-field new-arguments ", " | --verbose");
    // Its variables by their names, their values not known here: dotted.
    holds(&mut app, "agents-variable local.claude@nightly HTTPS_PROXY ", " | HTTPS_PROXY");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " dotted | ");
    to_variables(&mut app);
    app.click("button agents-unset local.claude@nightly HTTPS_PROXY");
    until(|| !app.scene().contains("agents-variable local.claude@nightly HTTPS_PROXY"));
    app.click("button agents-form-add local.claude@nightly");
    holds(&mut app, "agents-account local.claude@nightly-2 ", " chosen | Claude Code · Nightly 2 | ");
    let file = profiles_file(&host.0);
    assert!(file.ends_with("\n[claude@nightly-2]\nname = Nightly 2\nhome = ~/.config/moonship/homes/claude-work\narguments = --verbose\nmodel = claude-sonnet-5\n"), "{file}");

    // Its own sign-in: added, then signed in to as Sign in… does, and the
    // page goes.
    settled(&mut app);
    app.click("button agents-add local");
    app.ask("commit Solo");
    app.click("button agents-new-sign-in local.own");
    let before = tabs(&host);
    holds(&mut app, "button agents-form-add local.claude@nightly-2 ", " | Add and Sign In…");
    app.click("button agents-form-add local.claude@nightly-2");
    until(|| tabs(&host).len() == before.len() + 1);
    until(|| !app.scene().contains("\nagents page "));
    assert!(profiles_file(&host.0).ends_with("\n[claude@solo]\nname = Solo\nhome = ~/.config/moonship/homes/claude-solo\n"), "{}", profiles_file(&host.0));
}

#[test]
fn a_folder_that_is_there_already_becomes_a_profiles_sign_in_typed_or_chosen_in_the_panel_and_nothing_signs_in() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    holds(&mut app, "agents-account local.claude ", " | Claude Code · Personal | ");
    settled(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-new ");
    app.ask("commit Hand");
    // The last entry of the sign-in: a field for the folder under it, and
    // Choose… beside it on this computer.
    app.click("button agents-new-sign-in local.folder");
    // Since 0.28 its row says what it is for, the folder field under it.
    holds(&mut app, "button agents-new-sign-in local.folder ", " chosen | Use a folder that is signed in already… | For a setup you made yourself, such as ~/.claude-work.");
    holds(&mut app, "agents-field new-home ", " focused");
    reads(&mut app, "agents-hint new-home ", " | ~/.claude-work");
    see(&mut app, "\nbutton agents-choose-folder local");
    reads(&mut app, "button agents-form-add local", " | Add Profile");
    // None given: said at its field, nothing asked.
    app.ask(COMMAND_RETURN);
    holds(&mut app, "agents-refused local.claude ", " | Give the folder it signs in with, as ~/.claude-work.");
    holds(&mut app, "agents-field new-home ", " focused");
    assert!(!profiles_file(&host.0).contains("Hand"), "{}", profiles_file(&host.0));
    // Typed from ~, Return goes on to the program; added, it is that
    // folder's, and nothing signs in: it says it is not signed in there.
    app.ask("commit ~/.claude-hand");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field new-program ", " focused");
    let before = tabs(&host);
    app.ask(COMMAND_RETURN);
    holds(&mut app, "agents-account local.claude@hand ", " chosen | Claude Code · Hand | ");
    assert!(profiles_file(&host.0).ends_with("\n[claude@hand]\nname = Hand\nhome = ~/.claude-hand\n"), "{}", profiles_file(&host.0));
    see(&mut app, "\nbutton agents-sign-in local.claude@hand ");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(tabs(&host).len(), before.len(), "{}", app.scene());
    // Chosen in the panel: written from ~, and that folder being Work's, it
    // is Work's sign-in. No project opens for it.
    settled(&mut app);
    app.click("button agents-add local");
    app.ask("commit Desk");
    app.click("button agents-new-sign-in local.folder");
    app.click("button agents-choose-folder local.claude@hand");
    let work = host.0.join(".config/moonship/homes/claude-work");
    std::fs::create_dir_all(&work).unwrap();
    app.ask(&format!("agents-folder {}", work.display()));
    reads(&mut app, "agents-field new-home ", " | ~/.config/moonship/homes/claude-work");
    app.click("button agents-form-add local.claude@hand");
    holds(&mut app, "agents-account local.claude@desk ", " chosen | Claude Code · Desk | ");
    assert!(profiles_file(&host.0).ends_with("\n[claude@desk]\nname = Desk\nhome = ~/.config/moonship/homes/claude-work\n"), "{}", profiles_file(&host.0));
    holds(&mut app, "agents-says local.claude@desk ", " | Shares Work's sign-in");
    assert!(app.scene().contains("\nagents page ") && app.row("local.claude-work").is_none(), "{}", app.scene());
    // An answer the page did not ask for is not the page's.
    app.ask(&format!("agents-folder {}", host.0.display()));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(!app.scene().contains("\nagents-field new-home "), "{}", app.scene());
}

#[test]
fn a_computer_of_before_has_the_same_form_without_what_it_cannot_take_and_says_so_in_its_foot() {
    let pair = Pair::earlier("0.26");
    let now = clock();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude ", " | Claude Code | ");
    app.click("button agents-add studio");
    see(&mut app, "\nagents-form add studio ");
    // The same form, without what it cannot take: its agent and name, and
    // a sign-in of the agent's usual or its own, which it is.
    holds(&mut app, "button agents-new-agent studio.claude ", " chosen ");
    see(&mut app, "\nagents-new studio.claude ");
    let entries: Vec<String> = lines(&mut app, "button agents-new-sign-in ").iter().map(|line| line.split(" | ").nth(1).unwrap_or_default().to_owned()).collect();
    assert_eq!(entries, ["Share Claude Code's sign-in", "Sign in separately"], "{}", app.scene());
    holds(&mut app, "button agents-new-sign-in studio.own ", " chosen");
    for left in ["agents-field new-program", "agents-field new-arguments", "agents-select new-model", "agents-field env-", "agents-field new-home"] {
        assert!(!app.scene().contains(left), "{left}: {}", app.scene());
    }
    // In the foot, where "Kept on" stands, that it is of before; then
    // Cancel and the one main button, which signs in nothing.
    let says = lines(&mut app, "agents-says studio.claude ").iter().map(|line| line.rsplit(" | ").next().unwrap_or_default().to_owned()).collect::<Vec<_>>().join(" ");
    assert!(says.contains("studio runs an older Moonship · update it to set a program, arguments and variables here"), "{says}");
    assert!(!says.contains("Kept on"), "{says}");
    holds(&mut app, "button agents-form-add studio.claude ", " | Add Profile");
    see(&mut app, "\nbutton agents-form-cancel ");
    // Return adds there as ever, with a sign-in of its own.
    app.ask("commit Remote");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-account studio.claude@remote ", " | Claude Code · Remote | ");
    let there = std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap();
    assert!(there.contains("[claude@remote]\nname = Remote\nhome = ~/.config/moonship/homes/claude-remote\n"), "{there}");
}

/// Scrolls the detail to its end, where the variables are, as a wheel
/// over it does.
fn to_variables(app: &mut App) {
    wheel_detail(app, -40);
}

/// Turns the wheel over the detail by `lines`, down where less than none, and
/// waits until the page stands.
fn wheel_detail(app: &mut App, lines: i32) {
    wheel_at_once(app, lines);
    settled(app);
}

fn wheel_at_once(app: &mut App, lines: i32) {
    // Over the form, just above its foot; over a profile, which has no
    // foot, just above the page's end at its right.
    let (x, y) = if app.scene().contains("\nbutton agents-form-cancel ") {
        let at = place(&line(app, "button agents-form-cancel "));
        (at[0] + 200, at[1] - 100)
    } else {
        let page = place(&line(app, "agents page "));
        (page[0] + page[2] - 300, page[1] + page[3] - 100)
    };
    app.ask(&format!("wheel {x} {y} {lines}"));
}

/// The lab, Work with a proxy and a key besides what its plan reads.
fn with_variables(home: &Path) {
    let file = profiles_file(home).replace("environment = USED=19\n", "environment = USED=19 HTTPS_PROXY=http://proxy:3128 ANTHROPIC_API_KEY=sk-ant-lab-0000\n");
    std::fs::write(home.join("config/profiles"), file).unwrap();
}

/// The page on Work's detail, its variables read and in sight.
fn on_work(host: &Client, now: u64) -> App {
    let mut app = window(host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nagents-detail local.claude@work ");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    to_variables(&mut app);
    app
}

/// Types `typed` with the key `code` as a Turkish Q keyboard sends it,
/// with `held` keys and what the key says without them.
fn turkish(app: &mut App, code: u16, held: usize, typed: &str, base: &str) {
    let hex = |s: &str| s.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} {code:x} {held:x} {} {} {}", hex(typed), hex(base), hex(base)));
    }
}

#[test]
fn a_variable_is_typed_in_the_empty_row_with_tab_and_return_and_its_value_is_corrected_where_it_stands() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    with_variables(&host.0);
    let mut app = on_work(&host, now);
    // A row each, its name and its value; a key's dotted, with an eye.
    holds(&mut app, "agents-field env-value USED ", " | 19");
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " dotted | ••••••••••••");
    see(&mut app, "\nbutton agents-eye local.claude@work ANTHROPIC_API_KEY ");
    assert!(!app.scene().contains("agents-eye local.claude@work HTTPS_PROXY") && !app.scene().contains("sk-ant-lab"), "{}", app.scene());
    // Under the captions, the rows' fields line up, and the empty row is last.
    let (name, value) = (place(&line(&mut app, "agents-field env-name USED ")), place(&line(&mut app, "agents-field env-value USED ")));
    let (empty_name, empty_value) = (place(&line(&mut app, "agents-field env-name + ")), place(&line(&mut app, "agents-field env-value + ")));
    assert!(name[0] == empty_name[0] && value[0] == empty_value[0] && value[2] == empty_value[2] && empty_name[1] > name[1], "{}", app.scene());
    reads(&mut app, "agents-hint env-name + ", " | NAME");
    reads(&mut app, "agents-hint env-value + ", " | value");
    let said = lines(&mut app, "agents-says local.claude@work ").iter().map(|line| line.rsplit(" | ").next().unwrap_or_default().to_owned()).collect::<Vec<_>>().join(" ");
    assert!(said.contains("API keys, base URLs and other settings for every start of this profile."), "{said}");
    // Typed in the empty row, _ as a Turkish Q keyboard sends it: Tab goes
    // to its value, another empty row stands under it, and while the value
    // is typed it says Return saves.
    app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
    app.click("agents-field env-name +");
    app.ask("commit OPENAI");
    turkish(&mut app, 0x1b, SHIFT, "_", "-");
    app.ask("commit BASE");
    turkish(&mut app, 0x1b, SHIFT, "_", "-");
    app.ask("commit URL");
    holds(&mut app, "agents-field env-name +OPENAI_BASE_URL ", " | OPENAI_BASE_URL");
    send_key(&mut app, TAB, 0);
    holds(&mut app, "agents-field env-value +OPENAI_BASE_URL ", " focused");
    see(&mut app, "\nagents-field env-name + ");
    // Shift-Tab back to its name, and Tab again.
    send_key(&mut app, TAB, SHIFT);
    holds(&mut app, "agents-field env-name +OPENAI_BASE_URL ", " focused");
    send_key(&mut app, TAB, 0);
    app.ask("commit https://gw.example/v1");
    holds(&mut app, "agents-field env-value +OPENAI_BASE_URL ", " return-saves");
    // Return sets it, and the keys go to the empty row's name.
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains(" OPENAI_BASE_URL=https://gw.example/v1\n"));
    holds(&mut app, "agents-field env-value OPENAI_BASE_URL ", " | https://gw.example/v1");
    holds(&mut app, "agents-field env-name + ", " focused");
    // A value corrected where it stands.
    settled(&mut app);
    app.click("agents-field env-value HTTPS_PROXY");
    app.ask("command 21");
    app.ask("commit http://proxy:8080");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " return-saves");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=19 HTTPS_PROXY=http://proxy:8080 ANTHROPIC_API_KEY=sk-ant-lab-0000 OPENAI_BASE_URL=https://gw.example/v1\n"));
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:8080");
    // The list every window and phone reads still names them alone.
    let listed = host.ok(&["profiles", "--json"]);
    assert!(listed.contains(r#""environment":["USED","HTTPS_PROXY","ANTHROPIC_API_KEY","OPENAI_BASE_URL"]"#) && !listed.contains("proxy:8080") && !listed.contains("sk-ant"), "{listed}");
}

#[test]
fn a_keys_eye_shows_its_value_asked_alone_and_its_cross_asks_once_where_another_goes_at_once() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    with_variables(&host.0);
    let mut app = on_work(&host, now);
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " dotted | ");
    // A press on its eye shows it; another hides it.
    app.click("button agents-eye local.claude@work ANTHROPIC_API_KEY");
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " | sk-ant-lab-0000");
    holds(&mut app, "button agents-eye local.claude@work ANTHROPIC_API_KEY ", " open | Hide");
    app.click("button agents-eye local.claude@work ANTHROPIC_API_KEY");
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " dotted | ");
    assert!(!app.scene().contains("sk-ant-lab"), "{}", app.scene());
    // Its × asks in its row: Keep leaves it.
    app.click("button agents-unset local.claude@work ANTHROPIC_API_KEY");
    holds(&mut app, "agents-question remove-variable local.claude@work ANTHROPIC_API_KEY ", " | Remove this key?");
    see(&mut app, "\nbutton agents-key-remove local.claude@work ");
    assert!(profiles_file(&host.0).contains("ANTHROPIC_API_KEY=sk-ant-lab-0000"), "{}", profiles_file(&host.0));
    app.click("button agents-key-keep local.claude@work");
    until(|| !app.scene().contains("\nagents-question remove-variable "));
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(profiles_file(&host.0).contains("ANTHROPIC_API_KEY=sk-ant-lab-0000"), "{}", profiles_file(&host.0));
    // Asked again, Remove takes it away.
    app.click("button agents-unset local.claude@work ANTHROPIC_API_KEY");
    see(&mut app, "\nagents-question remove-variable ");
    app.click("button agents-key-remove local.claude@work");
    until(|| !profiles_file(&host.0).contains("ANTHROPIC_API_KEY"));
    until(|| !app.scene().contains("env-name ANTHROPIC_API_KEY "));
    // One that is no key goes at once.
    settled(&mut app);
    app.click("button agents-unset local.claude@work HTTPS_PROXY");
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=19\n"));
    assert!(!app.scene().contains("\nagents-question "), "{}", app.scene());
}

#[test]
fn a_variable_is_called_anew_where_it_stands_and_what_is_refused_stands_under_its_row_with_its_field_marked() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    with_variables(&host.0);
    let mut app = on_work(&host, now);
    // Its name changed: Return goes to its value, and the line keeps its place.
    app.click("agents-field env-name HTTPS_PROXY");
    app.ask("command 21");
    app.ask("commit HTTP_PROXY");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=19 HTTP_PROXY=http://proxy:3128 ANTHROPIC_API_KEY=sk-ant-lab-0000\n"));
    holds(&mut app, "agents-field env-value HTTP_PROXY ", " focused");
    holds(&mut app, "agents-saved local.claude@work env-name HTTP_PROXY ", " | Saved");
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-field env-value HTTP_PROXY ", " | http://proxy:3128");
    // Called like a key, its value is dotted, and its eye shows it.
    settled(&mut app);
    app.click("agents-field env-name HTTP_PROXY");
    app.ask("command 21");
    app.ask("commit PROXY_TOKEN");
    send_key(&mut app, RETURN, 0);
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-field env-value PROXY_TOKEN ", " dotted | ");
    app.click("button agents-eye local.claude@work PROXY_TOKEN");
    holds(&mut app, "agents-field env-value PROXY_TOKEN ", " | http://proxy:3128");
    // A name that is Moonship's own: under its row in its computer's words,
    // the field marked and holding what was typed; nothing written.
    settled(&mut app);
    let before = profiles_file(&host.0);
    app.click("agents-field env-name USED");
    app.ask("command 21");
    app.ask("commit MOONSHIP_HOME");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-refused local.claude@work ", " | MOONSHIP_HOME is Moonship's own");
    holds(&mut app, "agents-field env-name USED ", " refused | MOONSHIP_HOME");
    let scene = app.scene();
    let at = |start: &str| scene.lines().position(|line| line.starts_with(start)).unwrap();
    assert!(at("agents-field env-value USED ") < at("agents-refused local.claude@work ") && at("agents-refused local.claude@work ") < at("agents-field env-name PROXY_TOKEN "), "{scene}");
    assert_eq!(profiles_file(&host.0), before);
    // Esc gives back what it held.
    app.click("agents-field env-name USED");
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-field env-name USED ", " | USED");
    assert!(!app.scene().contains("\nagents-refused "), "{}", app.scene());
    // A name that is no name, typed in the empty row: said what a name is.
    settled(&mut app);
    app.click("agents-field env-name +");
    app.ask("commit 9LIVES");
    send_key(&mut app, TAB, 0);
    app.ask("commit y");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-field env-name +9LIVES ", " refused | 9LIVES");
    let said: Vec<String> = lines(&mut app, "agents-refused local.claude@work ").iter().map(|line| line.split_once(" | ").map_or("", |(_, said)| said).to_owned()).collect();
    assert_eq!(said.join(" "), "\"9LIVES\" is not a name: a name is letters, digits and _, and does not begin with a digit", "{}", app.scene());
    assert!(!line(&mut app, "agents-field env-value +9LIVES ").contains(" refused"), "{}", app.scene());
    assert_eq!(profiles_file(&host.0), before);
}

#[test]
fn a_whole_env_file_pasted_into_a_name_makes_a_row_each_and_those_refused_stay_marked() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-field env-value USED ", " | 19");
    to_variables(&mut app);
    // NAME=value into a name fills both of its fields.
    app.click("agents-field env-name +");
    app.ask("paste HTTPS_PROXY=http://proxy:3128");
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " focused");
    holds(&mut app, "agents-field env-value +HTTPS_PROXY ", " | http://proxy:3128");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=19 HTTPS_PROXY=http://proxy:3128\n"));
    // A whole file: a row each, set; the one refused stays, marked.
    settled(&mut app);
    app.click("agents-field env-name +");
    app.ask(r#"paste-lines # the lab's\nexport OPENAI_BASE_URL="https://gw.example/v1"\n\nMOONSHIP_X=1\nNOTE='a b'"#);
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=19 HTTPS_PROXY=http://proxy:3128 OPENAI_BASE_URL=https://gw.example/v1 'NOTE=a b'\n"));
    holds(&mut app, "agents-field env-value NOTE ", " | a b");
    holds(&mut app, "agents-refused local.claude@work ", " | MOONSHIP_X is Moonship's own");
    holds(&mut app, "agents-field env-name +MOONSHIP_X ", " refused | MOONSHIP_X");
}

#[test]
fn a_field_of_the_detail_is_kept_when_it_is_left_says_saved_a_moment_and_esc_gives_back_what_it_held() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let next = host.0.join("nightly/claude-next");
    program(&next, &format!("#!/bin/sh\n[ \"$1\" = --version ] && {{ echo '2.2.0 (Claude Code)'; exit 0; }}\nexec /bin/sh '{}' \"$@\"\n", host.0.join("plan.sh").display()));
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-field env-value USED ", " | 19");
    to_variables(&mut app);
    // A value left for another field is kept, and says Saved by it.
    app.click("agents-field env-value USED");
    app.ask("command 21");
    app.ask("commit 23");
    app.click("agents-field arguments");
    until(|| profiles_file(&host.0).contains("\nenvironment = USED=23\n"));
    holds(&mut app, "agents-saved local.claude@work env-value USED ", " | Saved");
    // Esc gives back what it held.
    settled(&mut app);
    app.click("agents-field env-value USED");
    app.ask("command 21");
    app.ask("commit 99");
    send_key(&mut app, ESCAPE, 0);
    holds(&mut app, "agents-field env-value USED ", " | 23");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(profiles_file(&host.0).contains("\nenvironment = USED=23\n"), "{}", profiles_file(&host.0));
    // The name, left: kept, Saved beside it, gone after two seconds.
    wheel_detail(&mut app, 40);
    app.click("agents-field name");
    app.ask("command 21");
    app.ask("commit Office");
    app.click("agents-field arguments");
    until(|| profiles_file(&host.0).contains("\nname = Office\n"));
    holds(&mut app, "agents-saved local.claude@work name ", " | Saved");
    let saved = std::time::Instant::now();
    until(|| !app.scene().contains("\nagents-saved local.claude@work name "));
    assert!(saved.elapsed() > std::time::Duration::from_millis(1200), "{:?}", saved.elapsed());
    // A program typed and left is kept too, with Choose… beside its field.
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    see(&mut app, "\nbutton agents-choose-program local.claude@work ");
    app.ask("command 21");
    app.ask(&format!("commit {}", next.display()));
    app.click("agents-field arguments");
    until(|| profiles_file(&host.0).contains(&format!("\nprogram = {}\n", next.display())));
    holds(&mut app, "agents-saved local.claude@work program ", " | Saved");
    // Then the row says what it found there.
    holds(&mut app, "agents-says local.claude@work ", " | Claude Code 2.2.0");
    // Chosen in the system's panel: set as it is chosen.
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    app.click("button agents-choose-program local.claude@work");
    let installed = host.0.join(".local/bin/claude");
    app.ask(&format!("agents-program {}", installed.display()));
    until(|| profiles_file(&host.0).contains("\nprogram = ~/.local/bin/claude\n"));
    // Esc in it gives back what it held, and nothing is written.
    settled(&mut app);
    app.click("button agents-change-program local.claude@work");
    app.ask("command 21");
    app.ask("commit /else");
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents-field program "));
    assert!(profiles_file(&host.0).contains("\nprogram = ~/.local/bin/claude\n"), "{}", profiles_file(&host.0));
}

#[test]
fn the_ways_to_sign_in_are_rows_in_words_chosen_by_a_press_or_by_the_arrows_and_space() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("button agents-add local");
    holds(&mut app, "agents-field add ", " focused");
    app.ask("commit Nightly");
    // A row each, its title and what it does, one under the other.
    let said: Vec<String> = lines(&mut app, "button agents-new-sign-in ").iter().map(|line| line.split(" | ").skip(1).collect::<Vec<_>>().join(" | ")).collect();
    assert_eq!(
        said,
        [
            "Share Personal's sign-in | The same account and plan as Personal. Nothing to sign in.",
            "Share Work's sign-in | The same account and plan as Work. Nothing to sign in.",
            "Sign in separately | An account and a plan of its own: Add and Sign In… opens it in a Terminal to sign in.",
            "Use a folder that is signed in already… | For a setup you made yourself, such as ~/.claude-work."
        ],
        "{}",
        app.scene()
    );
    let rows: Vec<[i32; 4]> = lines(&mut app, "button agents-new-sign-in ").iter().map(|line| place(line)).collect();
    assert!(rows.windows(2).all(|two| two[0][0] == two[1][0] && two[0][1] + two[0][3] <= two[1][1]), "{rows:?}");
    // A press chooses.
    app.click("button agents-new-sign-in local.own");
    holds(&mut app, "button agents-new-sign-in local.own ", " chosen | ");
    holds(&mut app, "button agents-form-add local", " | Add and Sign In…");
    // Tab comes to the first; Down and Up go between them; Space chooses.
    app.click("agents-field add");
    send_key(&mut app, TAB, 0);
    assert_eq!(focus_of(&mut app), "agents-new-sign-in local.claude", "{}", app.scene());
    send_key(&mut app, UP, 0);
    assert_eq!(focus_of(&mut app), "agents-new-sign-in local.claude", "{}", app.scene());
    send_key(&mut app, DOWN, 0);
    assert_eq!(focus_of(&mut app), "agents-new-sign-in local.claude@work", "{}", app.scene());
    app.ask("key down 31 0 20 20 20");
    holds(&mut app, "button agents-new-sign-in local.claude@work ", " chosen focused | ");
    holds(&mut app, "button agents-form-add local", " | Add Profile");
    // Return chooses too: the folder, whose field takes the keys under it.
    send_key(&mut app, DOWN, 0);
    send_key(&mut app, DOWN, 0);
    assert_eq!(focus_of(&mut app), "agents-new-sign-in local.folder", "{}", app.scene());
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "button agents-new-sign-in local.folder ", " chosen ");
    holds(&mut app, "agents-field new-home ", " focused");
    let (folder, field) = (place(&line(&mut app, "button agents-new-sign-in local.folder ")), place(&line(&mut app, "agents-field new-home ")));
    assert!(field[1] >= folder[1] + folder[3], "{folder:?} {field:?}");
    leave_form(&mut app);
    // The detail says it in the same words.
    app.click("agents-account local.claude");
    holds(&mut app, "button agents-own-login local.claude ", " | Sign In Separately…");
}

#[test]
fn values_come_over_a_bridge_and_a_computer_of_before_tells_none_its_rows_dotted_without_an_eye() {
    // One of this version, over a bridge: as here.
    let pair = Pair::new();
    let now = clock();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\nenvironment = HTTPS_PROXY=x ANTHROPIC_API_KEY=y\n").unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude@work ", " | Claude Code · Work | ");
    app.click("agents-account studio.claude@work");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | x");
    to_variables(&mut app);
    app.click("button agents-eye studio.claude@work ANTHROPIC_API_KEY");
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " | y");
    drop(app);
    drop(pair);
    // One of 0.27 does not know the question: every row dotted, no eye, its
    // name no field; a value typed replaces it as before.
    let pair = Pair::earlier("0.27");
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\nenvironment = HTTPS_PROXY=x ANTHROPIC_API_KEY=y\n").unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude@work ", " | Claude Code · Work | ");
    app.click("agents-account studio.claude@work");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " dotted | ");
    to_variables(&mut app);
    holds(&mut app, "agents-variable studio.claude@work HTTPS_PROXY ", " | HTTPS_PROXY");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let scene = app.scene();
    assert!(!scene.contains("button agents-eye") && !scene.contains("agents-field env-name HTTPS_PROXY") && !scene.contains("| x\n"), "{scene}");
    settled(&mut app);
    app.click("agents-field env-value HTTPS_PROXY");
    app.ask("commit z");
    send_key(&mut app, RETURN, 0);
    until(|| std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap_or_default().contains("environment = HTTPS_PROXY=z ANTHROPIC_API_KEY=y"));
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " dotted | ");
}

/// The pictures of a profile's environment, its sign-in in words and Saved,
/// in the theme `AGENTS_THEME` names, into the folder `AGENTS_PICTURES`
/// names: none in a suite.
#[test]
#[ignore]
fn pictures_of_a_profiles_environment_its_ways_to_sign_in_and_saved() {
    let dir = std::path::PathBuf::from(std::env::var("AGENTS_PICTURES").expect("AGENTS_PICTURES"));
    let theme = std::env::var("AGENTS_THEME").unwrap_or_else(|_| "oled".into());
    std::fs::create_dir_all(&dir).unwrap();
    let named = |name: &str| format!("{theme}-{name}");
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    with_variables(&host.0);
    std::fs::write(host.0.join("config/settings"), format!("theme = {theme}\n")).unwrap();
    let mut app = window(&host, now, (1360, 850));
    read_lab(&mut app);
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    to_variables(&mut app);
    // Three variables, one a key, and the empty row.
    picture(&mut app, &dir, &named("env-detail"));
    // Its eye pressed.
    app.click("button agents-eye local.claude@work ANTHROPIC_API_KEY");
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " | sk-ant-lab-0000");
    picture(&mut app, &dir, &named("env-eye"));
    app.click("button agents-eye local.claude@work ANTHROPIC_API_KEY");
    // A row being typed: its value says Return saves.
    app.click("agents-field env-name +");
    app.ask("commit OPENAI_BASE_URL");
    send_key(&mut app, TAB, 0);
    app.ask("commit https://gw.example/v1");
    holds(&mut app, "agents-field env-value +OPENAI_BASE_URL ", " return-saves");
    picture(&mut app, &dir, &named("env-typing"));
    // Saved by it, once kept.
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-saved local.claude@work env-value OPENAI_BASE_URL ", " | Saved");
    picture(&mut app, &dir, &named("env-saved"));
    // A refusal under its row.
    app.click("agents-field env-name USED");
    app.ask("command 21");
    app.ask("commit MOONSHIP_HOME");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-refused local.claude@work ", " | MOONSHIP_HOME is Moonship's own");
    picture(&mut app, &dir, &named("env-refused"));
    app.click("agents-field env-name USED");
    send_key(&mut app, ESCAPE, 0);
    // The × of a key asks in its row.
    app.click("button agents-unset local.claude@work ANTHROPIC_API_KEY");
    see(&mut app, "\nagents-question remove-variable ");
    picture(&mut app, &dir, &named("env-question"));
    app.click("button agents-key-keep local.claude@work");
    // The name kept, Saved beside it; the detail's sign-in in words.
    wheel_detail(&mut app, 40);
    app.click("agents-field name");
    app.ask("command 21");
    app.ask("commit Office");
    send_key(&mut app, RETURN, 0);
    holds(&mut app, "agents-saved local.claude@work name ", " | Saved");
    picture(&mut app, &dir, &named("saved-name"));
    // The form, its ways to sign in a row each.
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    app.ask("commit Nightly");
    picture(&mut app, &dir, &named("form-sign-in"));
    app.click("button agents-new-sign-in local.folder");
    holds(&mut app, "agents-field new-home ", " focused");
    picture(&mut app, &dir, &named("form-folder"));
    to_variables(&mut app);
    picture(&mut app, &dir, &named("form-environment"));
    leave_form(&mut app);
    // 700 points wide.
    send_key(&mut app, ESCAPE, 0);
    until(|| !app.scene().contains("\nagents page "));
    app.ask("resize 700 850");
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    app.click("agents-account local.claude@work");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | http://proxy:3128");
    to_variables(&mut app);
    picture(&mut app, &dir, &named("env-700"));
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    app.ask("commit Nightly");
    picture(&mut app, &dir, &named("form-700"));
    leave_form(&mut app);
    drop(app);
    // A computer of 0.27: every value dotted, no eye.
    let pair = Pair::earlier("0.27");
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), "[claude@work]\nname = Work\nenvironment = HTTPS_PROXY=http://proxy:3128 ANTHROPIC_API_KEY=sk-ant-lab-0000\n").unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), format!("theme = {theme}\n")).unwrap();
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude@work ", " | Claude Code · Work | ");
    app.click("agents-account studio.claude@work");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " dotted | ");
    to_variables(&mut app);
    picture(&mut app, &dir, &named("env-earlier"));
}

#[test]
fn a_value_that_looks_like_an_issued_key_is_dotted_once_it_is_kept_and_so_is_one_a_name_like_a_keys_holds() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let file = profiles_file(&host.0).replace("environment = USED=19\n", "environment = USED=19 HTTPS_PROXY=http://proxy:3128 NPM_AUTHTOKEN=npm-1\n");
    std::fs::write(host.0.join("config/profiles"), file).unwrap();
    let mut app = on_work(&host, now);
    // A name with a key's word in a part of it.
    holds(&mut app, "agents-field env-value NPM_AUTHTOKEN ", " dotted | ");
    see(&mut app, "\nbutton agents-eye local.claude@work NPM_AUTHTOKEN ");
    // A value typed as an issued key begins is shown while it is typed,
    // and dotted behind an eye once it is kept, whatever its name.
    app.click("agents-field env-name +");
    app.ask("commit SERVICE_URL");
    send_key(&mut app, TAB, 0);
    app.ask("commit sk-live-123");
    holds(&mut app, "agents-field env-value +SERVICE_URL ", " | sk-live-123");
    send_key(&mut app, RETURN, 0);
    until(|| profiles_file(&host.0).contains(" SERVICE_URL=sk-live-123\n"));
    holds(&mut app, "agents-field env-value SERVICE_URL ", " dotted | ");
    see(&mut app, "\nbutton agents-eye local.claude@work SERVICE_URL ");
    assert!(!app.scene().contains("sk-live-123") && !app.scene().contains("npm-1"), "{}", app.scene());
    // Its eye shows it.
    app.click("button agents-eye local.claude@work SERVICE_URL");
    holds(&mut app, "agents-field env-value SERVICE_URL ", " | sk-live-123");
}

#[test]
fn a_profile_that_signs_in_separately_is_given_a_folder_that_is_not_on_the_disk_already() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    // The folders profiles removed since left, perhaps signed in as someone
    // else.
    for left in ["claude-solo", "claude-nightly"] {
        std::fs::create_dir_all(host.0.join(".config/moonship/homes").join(left)).unwrap();
    }
    std::fs::write(host.0.join("config/profiles"), format!("{}\n[claude@nightly]\nname = Nightly\n", profiles_file(&host.0))).unwrap();
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@work ");
    // Made in the form.
    app.click("button agents-add local");
    see(&mut app, "\nagents-new ");
    app.ask("commit Solo");
    app.click("button agents-new-sign-in local.own");
    holds(&mut app, "button agents-form-add ", " | Add and Sign In…");
    let add = line(&mut app, "button agents-form-add ");
    app.click(&add.split(' ').take(3).collect::<Vec<_>>().join(" "));
    until(|| profiles_file(&host.0).contains("\n[claude@solo]\nname = Solo\nhome = ~/.config/moonship/homes/claude-solo-2\n"));
    until(|| !app.scene().contains("\nagents page "));
    // And from a profile's detail.
    open_page(&mut app);
    holds(&mut app, "agents-account local.claude@nightly ", " | Claude Code · Nightly | ");
    app.click("agents-account local.claude@nightly");
    see(&mut app, "\nbutton agents-own-login local.claude@nightly ");
    settled(&mut app);
    app.click("button agents-own-login local.claude@nightly");
    until(|| profiles_file(&host.0).contains("\n[claude@nightly]\nname = Nightly\nhome = ~/.config/moonship/homes/claude-nightly-2\n"));
}

#[test]
fn a_sign_in_a_variable_of_the_environment_moves_says_so_with_its_folder_and_offers_no_way_that_would_not_change_it() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let more = "\n[claude@moved]\nname = Moved\nenvironment = CLAUDE_CONFIG_DIR=/srv/moved\n\n[claude@shell]\nname = Shell\nenvironment = HOME=/srv/shell\n\n[claude@both]\nname = Both\nhome = ~/.config/moonship/homes/claude-both\nenvironment = HOME=/srv/both\n";
    std::fs::write(host.0.join("config/profiles"), format!("{}{more}", profiles_file(&host.0))).unwrap();
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    see(&mut app, "\nagents-account local.claude@both ");
    let ways = |app: &mut App, id: &str| lines(app, &format!("button agents-own-login local.{id} ")).len() + lines(app, &format!("button agents-shared-login local.{id} ")).len();
    // Its agent's variable comes after the home: it signs in where that
    // says, apart, and a home would change nothing.
    app.click("agents-account local.claude@moved");
    holds(&mut app, "agents-says local.claude@moved ", " | Signs in separately");
    holds(&mut app, "agents-says local.claude@moved ", " | Set by CLAUDE_CONFIG_DIR in its environment ·");
    holds(&mut app, "agents-says local.claude@moved ", " | /srv/moved");
    see(&mut app, "\nbutton agents-sign-in local.claude@moved ");
    assert_eq!(ways(&mut app, "claude@moved"), 0, "{}", app.scene());
    // HOME moves it where it has no home of its own.
    app.click("agents-account local.claude@shell");
    holds(&mut app, "agents-says local.claude@shell ", " | Signs in separately");
    holds(&mut app, "agents-says local.claude@shell ", " | Set by HOME in its environment ·");
    holds(&mut app, "agents-says local.claude@shell ", " | /srv/shell/.claude");
    assert_eq!(ways(&mut app, "claude@shell"), 0, "{}", app.scene());
    // Where it has one, the home is where it signs in; back to the usual
    // one it would not go, as HOME would move it then.
    app.click("agents-account local.claude@both");
    holds(&mut app, "agents-says local.claude@both ", " | Signs in separately");
    holds(&mut app, "agents-says local.claude@both ", "/claude-both");
    assert!(!app.scene().contains("Set by HOME"), "{}", app.scene());
    assert_eq!(ways(&mut app, "claude@both"), 0, "{}", app.scene());
    // One that only shares keeps its way to its own sign-in.
    app.click("agents-account local.claude");
    see(&mut app, "\nbutton agents-own-login local.claude ");
}

#[test]
fn a_whole_env_file_with_names_the_rows_have_or_lines_that_name_nothing_makes_a_row_a_name_and_ends_nothing() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    with_variables(&host.0);
    let mut app = on_work(&host, now);
    // A profile's rows: lines that are only = are none.
    to_variables(&mut app);
    app.click("agents-field env-name +");
    app.ask(r"paste-lines A=1\n=\n=\nB=2");
    until(|| profiles_file(&host.0).contains(" ANTHROPIC_API_KEY=sk-ant-lab-0000 A=1 B=2\n"));
    settled(&mut app);
    holds(&mut app, "agents-field env-value B ", " | 2");
    assert!(!app.scene().contains("A variable needs a name"), "{}", app.scene());
    // The form of a profile like Work, which has USED: said again, and
    // twice, it is one row with the last value.
    app.click("button agents-duplicate local.claude@work");
    see(&mut app, "\nagents-form add ");
    to_variables(&mut app);
    app.click("agents-field env-name +");
    app.ask(r"paste-lines USED=1\nUSED=2\nC=3");
    holds(&mut app, "agents-field env-value USED ", " | 2");
    holds(&mut app, "agents-field env-value C ", " | 3");
    assert_eq!(lines(&mut app, "agents-field env-name USED ").len(), 1, "{}", app.scene());
    leave_form(&mut app);
    // A new one's: one name four times and one after it.
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    to_variables(&mut app);
    app.click("agents-field env-name +");
    app.ask(r"paste-lines D=1\nD=2\nD=3\nD=4\nE=5");
    holds(&mut app, "agents-field env-value D ", " | 4");
    holds(&mut app, "agents-field env-value E ", " | 5");
    assert_eq!(lines(&mut app, "agents-field env-name D ").len(), 1, "{}", app.scene());
}

/// A computer over a Bridge whose answers come a third of a second late,
/// as a far one's do, and two seconds late while `slower` says so:
/// Work's variables, and a terminal there in front.
fn far_work(environment: &str) -> (Pair, App) {
    let there = Client::new();
    let late = format!(
        r#" | /usr/bin/perl -e 'binmode STDIN; binmode STDOUT; $| = 1; while (sysread(STDIN, my $b, 65536)) {{ select(undef, undef, undef, -e "{}" ? 2 : 0.35); syswrite(STDOUT, $b) }}'"#,
        there.0.join("slower").display()
    );
    let pair = Pair::through_to(there, "", &late);
    let now = clock();
    install_in(&pair.there, ".local/bin/claude", include_str!("../usage/claude.sh"));
    std::fs::create_dir_all(pair.there.0.join("config")).unwrap();
    std::fs::write(pair.there.0.join("config/profiles"), format!("[claude@work]\nname = Work\nenvironment = {environment}\n")).unwrap();
    terminal_in(&pair.there, "Ingest", "Shell");
    let mut app = window(&pair.here, now, (1360, 850));
    until(|| app.row("studio.Ingest").is_some());
    app.back_to("studio.Ingest");
    see(&mut app, "active-computer studio ");
    open_page(&mut app);
    holds(&mut app, "agents-account studio.claude@work ", " | Claude Code · Work | ");
    // How its agents are set up is told late too, and is a row of each.
    see(&mut app, "\nagents-not-set-up ");
    (pair, app)
}

#[test]
fn a_name_and_value_pasted_over_a_variable_of_a_far_computer_is_that_one_called_anew_with_that_value() {
    let (pair, mut app) = far_work("HTTPS_PROXY=x ANTHROPIC_API_KEY=y");
    app.click("agents-account studio.claude@work");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | x");
    see(&mut app, "\nbutton agents-eye studio.claude@work ANTHROPIC_API_KEY ");
    to_variables(&mut app);
    app.click("agents-field env-name HTTPS_PROXY");
    app.ask("paste ALL_PROXY=http://other:8080");
    send_key(&mut app, RETURN, 0);
    let file = || std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap_or_default();
    until(|| file().contains("\nenvironment = ALL_PROXY=http://other:8080 ANTHROPIC_API_KEY=y\n"));
    std::thread::sleep(std::time::Duration::from_secs(2));
    assert!(!file().contains("HTTPS_PROXY"), "{}", file());
}

#[test]
fn a_value_entered_before_its_far_computer_told_it_and_left_untouched_changes_nothing() {
    let (pair, mut app) = far_work("HTTPS_PROXY=x ANTHROPIC_API_KEY=y");
    // Into the value at once, before it is told: in sight, whether what is left
    // of the plan is told above it by then or not.
    app.click("agents-account studio.claude@work");
    see(&mut app, "\nagents-field env-value HTTPS_PROXY ");
    wheel_at_once(&mut app, -40);
    app.click("agents-field env-value HTTPS_PROXY");
    see(&mut app, "\nbutton agents-eye studio.claude@work ANTHROPIC_API_KEY ");
    app.click("agents-field arguments");
    holds(&mut app, "agents-field env-value HTTPS_PROXY ", " | x");
    // A key's eye pressed, and its value entered while it is asked.
    to_variables(&mut app);
    app.click("button agents-eye studio.claude@work ANTHROPIC_API_KEY");
    app.click("agents-field env-value ANTHROPIC_API_KEY");
    holds(&mut app, "button agents-eye studio.claude@work ANTHROPIC_API_KEY ", " open");
    app.click("agents-field arguments");
    holds(&mut app, "agents-field env-value ANTHROPIC_API_KEY ", " | y");
    std::thread::sleep(std::time::Duration::from_secs(2));
    let file = std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap();
    assert!(file.contains("\nenvironment = HTTPS_PROXY=x ANTHROPIC_API_KEY=y\n"), "{file}");
}

/// Answers of the far computer come later from now on, or as before.
fn slower(pair: &Pair, slower: bool) {
    let flag = pair.there.0.join("slower");
    match slower {
        true => std::fs::write(flag, "").unwrap(),
        false => std::fs::remove_file(flag).unwrap(),
    }
}

#[test]
fn a_key_typed_pasted_or_refused_is_dotted_once_its_field_has_not_the_keys() {
    let (pair, mut app) = far_work("HTTPS_PROXY=x ANTHROPIC_API_KEY=y");
    app.click("agents-account studio.claude@work");
    see(&mut app, "\nbutton agents-eye studio.claude@work ANTHROPIC_API_KEY ");
    to_variables(&mut app);
    // Typed and kept: dots while it is on its way.
    app.click("agents-field env-name +");
    app.ask("commit DEPLOY");
    send_key(&mut app, TAB, 0);
    app.ask("commit ghp_lab0000");
    slower(&pair, true);
    send_key(&mut app, RETURN, 0);
    let typed = line(&mut app, "agents-field env-value +DEPLOY ");
    assert!(typed.contains(" dotted | "), "{typed}");
    assert!(!app.scene().contains("ghp_lab0000"), "{}", app.scene());
    slower(&pair, false);
    holds(&mut app, "agents-field env-value DEPLOY ", " dotted | ");
    // Refused, by its name: dotted, and said so.
    app.click("agents-field env-name +");
    app.ask(r"paste-lines MOONSHIP_KEY=sk-live-1\nPLAIN=seen");
    holds(&mut app, "agents-field env-name +MOONSHIP_KEY ", " refused | MOONSHIP_KEY");
    let file = || std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap_or_default();
    until(|| file().contains(" PLAIN=seen\n"));
    settled(&mut app);
    holds(&mut app, "agents-field env-value +MOONSHIP_KEY ", " dotted | ");
    assert!(!app.scene().contains("sk-live-1"), "{}", app.scene());
    // Its field with the keys shows it, to be put right.
    app.click("agents-field env-value +MOONSHIP_KEY");
    holds(&mut app, "agents-field env-value +MOONSHIP_KEY ", " | sk-live-1");
}

/// Return with Command as a keyboard sends it, with what it types: a Mac's
/// view takes a key held with Command by its characters, as AppKit does. On
/// Linux Ctrl+Return, as every form there saves with it.
const COMMAND_RETURN: &str = if cfg!(target_os = "linux") { "key down 24 40000 0d 0d 0d" } else { "key down 24 100000 0d 0d 0d" };

#[test]
fn command_return_in_the_form_keeps_the_row_being_typed_first_and_adds_nothing_where_it_is_refused() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    settled(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    app.ask("commit Keyed");
    to_variables(&mut app);
    // Refused: nothing is added, and the row says why.
    app.click("agents-field env-name +");
    app.ask("commit MOONSHIP_X");
    send_key(&mut app, TAB, 0);
    app.ask("commit 1");
    app.ask(COMMAND_RETURN);
    holds(&mut app, "agents-field env-name +MOONSHIP_X ", " refused");
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(!profiles_file(&host.0).contains("[claude@keyed]"), "{}", profiles_file(&host.0));
    // Put right: added with it.
    app.click("agents-field env-name +MOONSHIP_X");
    app.ask("command 21");
    app.ask("commit ANTHROPIC_API_KEY");
    send_key(&mut app, TAB, 0);
    app.ask("command 21");
    app.ask("commit sk-ant-typed");
    app.ask(COMMAND_RETURN);
    until(|| profiles_file(&host.0).contains("\n[claude@keyed]\nname = Keyed\nenvironment = ANTHROPIC_API_KEY=sk-ant-typed\n"));
}

#[test]
fn what_was_typed_for_a_profile_removed_elsewhere_is_not_kept_on_the_next_one() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    with_variables(&host.0);
    let mut app = on_work(&host, now);
    to_variables(&mut app);
    // A row begun, which leaving keeps typed till it has a value.
    app.click("agents-field env-name +");
    app.ask("commit CARRIED");
    host.ok(&["profiles", "remove", "claude@work"]);
    app.click("button agents-refresh");
    holds(&mut app, "agents-account local.claude ", " chosen ");
    settled(&mut app);
    assert!(!app.scene().contains("CARRIED"), "{}", app.scene());
}

#[test]
fn a_paste_of_more_lines_than_rows_take_at_once_says_what_it_left_out_and_each_field_takes_what_a_typed_one_does() {
    let host = Client::new();
    let now = clock();
    lab(&host.0, now);
    let mut app = window(&host, now, (1360, 850));
    open_page(&mut app);
    settled(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    to_variables(&mut app);
    app.click("agents-field env-name +");
    let many: Vec<String> = (0..250).map(|n| format!("V{n}=x")).collect();
    app.ask(&format!("paste-lines {}", many.join(r"\n")));
    holds(&mut app, "agents-refused ", " | The paste's other 50 lines were left out: 200 at most at once.");
    assert_eq!(lines(&mut app, "agents-field env-name V").len(), 200);
    // A value goes in whole, and cleaned as one pasted.
    leave_form(&mut app);
    app.click("button agents-add local");
    see(&mut app, "\nagents-form add ");
    to_variables(&mut app);
    app.click("agents-field env-name +");
    app.ask(&format!("paste-lines LONG={}\\nTABBED=a\tb", "y".repeat(5000)));
    holds(&mut app, "agents-field env-value TABBED ", " | a b");
    let long = line(&mut app, "agents-field env-value LONG ");
    assert_eq!(long.split(" | ").nth(1).map(str::len), Some(5000), "{}", long.len());
    // One of several lines does not lose all but the first: JSON is written
    // in one, and anything else stays out, with why.
    let says = |app: &mut App| lines(app, "agents-refused ").iter().map(|line| line.split_once(" | ").map_or("", |(_, said)| said).to_owned()).collect::<Vec<_>>().join(" ");
    app.click("agents-field env-value TABBED");
    app.ask("select-all");
    app.ask(r"paste-lines -----BEGIN KEY-----\nMIIE\n-----END KEY-----");
    until(|| says(&mut app) == "A value is one line, and what you pasted has several.");
    holds(&mut app, "agents-field env-value TABBED ", " | a b");
    app.ask(r#"paste-lines {\n  "id": 12345678901234567890,\n  "key": "a  b"\n}\n"#);
    holds(&mut app, "agents-field env-value TABBED ", r#" | {"id":12345678901234567890,"key":"a  b"}"#);
    until(|| says(&mut app).is_empty());
}
