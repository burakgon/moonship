//! A start whose account's plan is used up goes to that account's fallback
//! and says so over its Terminal, wherever it is made: from "+", from
//! Search and on the new-work page. Stand-ins tell what each plan has left.
use super::foot::{computer, plan, started, window};
use super::new_tab::{column_is, press_value, widen_on};
use super::*;

const RETURN: u16 = 0x24;

/// Work, whose plan is used up and whose fallback is Personal, which has
/// most of its own left; a window with a session of Work in front, once it
/// knows both plans.
fn used_up(host: &Client) -> App {
    let work = plan(host, "work", "Work", 100);
    computer(host, &(work.trim_end().to_owned() + "\nfallback = claude@personal\n\n" + &plan(host, "personal", "Personal", 10)));
    started(host, "claude@work");
    let mut app = window(host, true);
    until(|| app.scene().contains("\nfoot-can-work local.claude@personal "));
    app
}

/// What the stand-ins were started with since, each with how much of its
/// plan is used: 100 for Work, 10 for Personal.
fn starts(host: &Client) -> Vec<String> {
    let all = std::fs::read_to_string(host.0.join("plans-started")).unwrap_or_default();
    all.lines().skip(1).map(|line| line.trim().to_owned()).collect()
}

/// Waits for what the window says over the Terminal in front.
#[track_caller]
fn says(app: &mut App) {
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
    until(|| !starts(&host).is_empty());
    assert_eq!(starts(&host), ["10"]);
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
    until(|| !starts(&host).is_empty());
    assert_eq!(starts(&host), ["10 --model claude-haiku-5-5"]);
    says(&mut app);
}
