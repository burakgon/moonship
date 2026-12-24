//! A start whose account's plan is used up goes to that account's fallback
//! and says so over its Terminal, wherever it is made: from "+", from
//! Search, on the new-work page, on a pull request's branch and for notes
//! that a new agent gets. Stand-ins tell what each plan has left.
use super::foot::{computer, plan, started, window};
use super::handing::note;
use super::new_tab::{column_is, press_value, widen_on};
use super::pull_page::{pulls_of_orbit, with_its_branch};
use super::*;

const RETURN: u16 = 0x24;

/// Work, whose plan is used up and whose fallback is Personal, which has
/// most of its own left.
fn two(host: &Client) {
    let work = plan(host, "work", "Work", 100);
    computer(host, &(work.trim_end().to_owned() + "\nfallback = claude@personal\n\n" + &plan(host, "personal", "Personal", 10)));
}

/// The two, and a window with a session of Work in front, once it knows
/// both plans.
pub(super) fn used_up(host: &Client) -> App {
    two(host);
    started(host, "claude@work");
    let mut app = window(host, true);
    until(|| app.scene().contains("\nfoot-can-work local.claude@personal "));
    app
}

/// What the stand-ins were started with, each with how much of its plan is
/// used: 100 for Work, 10 for Personal.
pub(super) fn starts(host: &Client) -> Vec<String> {
    let all = std::fs::read_to_string(host.0.join("plans-started")).unwrap_or_default();
    all.lines().map(|line| line.trim().to_owned()).collect()
}

/// A workspace on a pull request's branch opens on the account new work
/// does, with the others a press away.
#[test]
fn a_workspace_on_a_pull_requests_branch_starts_the_default_accounts_fallback_and_says_so() {
    let host = Client::new();
    two(&host);
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
    let mut app = pulls_of_orbit(&host);
    with_its_branch(&host);
    until(|| app.scene().contains("\nfoot-can-work local.claude@personal "));
    app.click("pulls row #119");
    app.click("pulls action Start a Workspace on This Branch");
    see(&mut app, "\npulls start-go ");
    let chosen = |app: &mut App| app.scene().lines().find_map(|line| line.strip_prefix("pulls start-agent ")).and_then(|line| line.rsplit(' ').next()).unwrap_or_default().to_owned();
    assert_eq!(chosen(&mut app), "agent:claude@work");
    let offered = app.menu_from("pulls start-agent");
    assert!(offered.contains(&"Claude Code · Personal".to_owned()) && offered.contains(&"Terminal Only".to_owned()), "{offered:?}");
    app.choose("Claude Code · Work");
    assert_eq!(chosen(&mut app), "agent:claude@work");
    app.click("pulls start-go");
    until(|| app.row("local.Review:_Bump_the_renderer").is_some_and(|row| row.front));
    until(|| !starts(&host).is_empty());
    let all = starts(&host);
    assert!(all.len() == 1 && all[0].starts_with("10 ") && all[0].contains("Look at pull request #119 of Orbit"), "{all:?}");
    says(&mut app);
}

/// Waits for what the window says over the Terminal in front.
#[track_caller]
pub(super) fn says(app: &mut App) {
    see(app, "\nprofiles fallen ");
    let scene = app.scene();
    let said = scene.lines().find_map(|line| line.strip_prefix("profiles fallen ")?.split_once(" | ")).unwrap().1.to_owned();
    assert!(said.starts_with("Work's plan is used up until ") && said.ends_with(": started with Personal."), "{said}");
}

#[test]
fn an_account_found_by_search_whose_plan_is_used_up_starts_its_fallback_and_says_so() {
    let host = Client::new();
    let mut app = used_up(&host);
    app.ask("go-to-terminal");
    see(&mut app, "\nsearch everything ");
    app.ask("commit work in a terminal");
    until(|| app.picks().iter().any(|row| row.starts_with("*Claude Code · Work in a Terminal")));
    send_key(&mut app, RETURN, 0);
    until(|| starts(&host).len() > 1);
    assert_eq!(starts(&host)[1..], ["10"]);
    says(&mut app);
}

#[test]
fn from_plus_the_fallback_starts_with_the_model_chosen_for_that_start() {
    let host = Client::new();
    let mut app = used_up(&host);
    app.new_tab();
    widen_on(&mut app, "Claude Code · Work");
    column_is(&mut app, "model", &["*Default", "Haiku 5.5"]);
    press_value(&mut app, "model", "Haiku 5.5");
    send_key(&mut app, RETURN, 0);
    until(|| starts(&host).len() > 1);
    assert_eq!(starts(&host)[1..], ["10 --model claude-haiku-5-5"]);
    says(&mut app);
}

/// It is said until it is put away: at the foot of a chat it lay over the
/// model, the mode and Send all that time.
#[test]
fn what_is_said_of_a_fallback_that_started_as_a_chat_lies_over_nothing_of_its_field() {
    let host = Client::new();
    two(&host);
    install_in(&host, "chat", include_str!("../chat/claude.pl"));
    let plan = std::fs::read_to_string(host.0.join("plan")).unwrap();
    // Asked for its plan it is the one before; else it is a chat.
    let chats = format!("case \" $* \" in *' --no-session-persistence '*) ;; *) exec '{}' \"$@\";; esac\n[ \"$1\" = -p ] ||", host.0.join("chat").display());
    install_in(&host, "plan", &plan.replacen("[ \"$1\" = -p ] ||", &chats, 1));
    let orbit = host.0.join("Orbit").canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.display())).unwrap();
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
    let mut app = window(&host, true);
    until(|| app.scene().contains("\nfoot-can-work local.claude@personal "));
    until(|| app.new_tab().iter().any(|row| row == "Claude Code · Work"));
    app.click("picker-open-as chat");
    until(|| app.scene().lines().any(|line| line.starts_with("picker-open-as chat ") && line.ends_with(" chosen")));
    app.pick("Claude Code · Work");
    see(&mut app, "\ntalk-composer ");
    says(&mut app);
    app.ask("commit hello");
    send_key(&mut app, RETURN, 0);
    until(|| app.scene().contains("\ntalk-text "));
    app.still();
    let mut high = vec![];
    for size in ["1280 800", "700 500"] {
        app.ask(&format!("resize {size}"));
        app.still();
        let scene = app.scene();
        let place = |of: &str, skip: usize| -> [i32; 4] {
            let line = scene.lines().find_map(|line| line.strip_prefix(of)).unwrap_or_else(|| panic!("no {of}: {scene}"));
            let all: Vec<i32> = line.split(' ').skip(skip).take(4).map(|n| n.parse().unwrap()).collect();
            all.try_into().unwrap()
        };
        let (said, field) = (place("profiles fallen ", 1), place("talk-composer ", 1));
        assert!(said[1] > 0 && said[1] + said[3] < field[1], "{size}: {said:?} {field:?}");
        high.push(said[3]);
    }
    // In the narrow one its end, which says what started, is on a second line.
    assert!(high[1] > high[0], "{high:?}");
}

/// Notes for a new agent go to the account new work starts with, which the
/// menu names, and not to the agent's own.
#[test]
fn notes_for_a_new_agent_start_the_default_accounts_fallback_and_say_so() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    let made = Command::new("git").args(["init", "-b", "main"]).current_dir(host.0.join("Orbit")).env("HOME", &host.0).env("GIT_CONFIG_NOSYSTEM", "1").output().unwrap();
    assert!(made.status.success(), "{made:?}");
    std::fs::write(host.0.join("Orbit/notes.txt"), "First\nSecond\nThird\n").unwrap();
    two(&host);
    // As the real one it says how it goes and takes a paste in brackets, and
    // here it keeps it.
    let plan = std::fs::read_to_string(host.0.join("plan")).unwrap();
    let kept = r#"stty raw -echo; printf '\033]7501;state=idle:app=claude\007\033[?2004h'; exec cat > "$HOME/given"; }"#;
    install_in(&host, "plan", &plan.replace("exec cat; }", kept));
    std::fs::write(host.0.join("config/settings"), "new-work-agent = claude@work\n").unwrap();
    let mut app = window(&host, true);
    until(|| app.scene().contains("\nfoot-can-work local.claude@personal "));
    note(&mut app, "Start here");
    assert_eq!(app.menu_from("notes-head send"), ["New Terminal with Claude Code · Work", "New Terminal with Codex", "Copy Notes as Text"]);
    app.choose("New Terminal with Claude Code · Work");
    until(|| std::fs::read_to_string(host.0.join("given")).is_ok_and(|given| given.contains("Start here")));
    assert_eq!(starts(&host), ["10"]);
    says(&mut app);
}
